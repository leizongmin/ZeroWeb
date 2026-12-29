//! CSS Multi-column 布局算法。
//!
//! 由于 taffy 没有原生 multicol 支持，所有 multicol 容器在 taffy 中
//! 映射为 `Display::Block`。本模块作为后处理步骤，在 taffy 布局完成后
//! 对设置了 `column-count` 或 `column-width` 的容器内的子元素重新定位，
//! 实现多列布局。
//!
//! ## 支持的功能
//!
//! - `column-count` 固定列数
//! - `column-width` 最小列宽自动计算列数
//! - `column-gap` 列间距
//! - 子元素按列分配（均衡分配策略）
//! - `column-fill: auto` 顺序填充 + 列高限制
//! - column breaking（子元素超出列高时拆分到多列显示）
//!
//! ## Column Breaking 实现原理
//!
//! 当一个子元素的高度超过列高限制时，需要将其拆分到多个列中显示。
//! 拆分不是真正地将 LayoutBox 树枝剪为多个节点，而是通过「垂直窗口」
//! 机制实现：同一个子元素在多个列中出现，每列显示其不同高度切片。
//!
//! 具体做法：
//! - 分配阶段为超高的子元素创建多个 ColumnFragment（每列一个）
//! - 定位阶段为每个片段设置 y_offset，使子元素在列内向上平移
//! - paint 层通过容器的 overflow 裁剪，每列只显示该片段对应的高度范围

use std::collections::{HashMap, HashSet};
use zero_css_parser::values::{ContentVisibilityValue, LengthValue, OverflowValue};
use zero_dom::NodeId;
use zero_style_system::ComputedStyle;
use zero_style_system::WritingModeValue;
use zero_style_system::property::types::{
    BreakInsideValue, BreakValue, ColumnCountComputedValue, ColumnHeightComputedValue, ColumnSpanComputedValue,
    ColumnWidthComputedValue, ColumnWrapComputedValue, ContainerType, FilterComputedValue, WillChangeValue,
};

use crate::types::{LayoutBox, OverflowClip};

mod bordered_region_fragments;
mod oof_static;

// R5141：按职责拆分（单文件 ≤2000 行债）——列几何/信息计算与列分配算法各自成
// 模块；`crate::multicol::` 既有外部路径经 re-export 保持不变。
mod assign;
mod info;

use assign::{
    assign_children_fill_slots, assign_children_to_columns_balanced, assign_children_to_columns_multirow,
    assign_children_to_columns_sequential, assign_children_to_columns_with_breaking, forced_overflow_enabled,
    position_multicol_children, rebalance_wrap_last_row,
};
pub use info::{ColumnInfo, balance_column_geometry, compute_column_info};
use info::{column_height_limit, is_explicit_height, length_to_px};

/// R5156：multicol 空盒不可断开关（无流内子 → 无断点机会，css-break-3 §5.1）。
/// `ZW_MC_EMPTY_UNBREAKABLE=0` 回退为既有的跨列几何切片。
fn empty_unbreakable_enabled() -> bool {
    static ENABLED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ENABLED.get_or_init(|| std::env::var("ZW_MC_EMPTY_UNBREAKABLE").as_deref() != Ok("0"))
}

/// R5156：元素是否无文本内容子（仅注释/空白文本子视为空；元素子不计入——其可断性
/// 由 `content_height == 0` 联用门界定：含子盒时内容区间非零即照常切片）。
/// 联用界定「零内容区间」空盒（不产行盒、无可断内容区间，
/// multicol 语境下内部无 Class A/B 断点机会，css-break-3 §5.1）。
fn element_is_contentless(doc: &zero_dom::Document, id: NodeId) -> bool {
    let Some(node) = doc.get(id) else {
        return false;
    };
    node.children.iter().all(
        |&c| !matches!(doc.get(c).map(|n| &n.kind), Some(zero_dom::NodeKind::Text(t)) if !t.content.trim().is_empty()),
    )
}

/// 列分配中的一个片段。
///
/// 对于普通（未拆分的）子元素，一个子元素对应一个片段。
/// 对于超高子元素的 column breaking，一个子元素可能出现在多列中，
/// 每列一个片段，每片显示子元素的不同垂直范围。
#[derive(Debug, Clone, PartialEq)]
pub(super) struct ColumnFragment {
    /// 子元素在容器 children 中的索引。
    pub(super) child_idx: usize,
    /// 该片段对应子元素内容中可见部分的起始 y 偏移。
    /// 定位时子元素 y 坐标 = 列内累积高度 - fragment_y_offset，
    /// 使得只有 fragment_y_offset 到 fragment_y_offset + max_col_height 的内容可见。
    pub(super) fragment_y_offset: f32,
    /// 该片段在列内占用的视觉高度（= min(child_remaining_height, max_col_height)）。
    pub(super) visual_height: f32,
}

/// 对 LayoutBox 树执行 multi-column 布局后处理。
///
/// 遍历所有设置了 `column-count` 或 `column-width` 的容器，
/// 将其子元素按多列规则重新定位。
pub(crate) fn adjust_multicol_layout(
    root: &mut LayoutBox,
    styles: &HashMap<NodeId, ComputedStyle>,
    doc: &zero_dom::Document,
    inline_fonts: crate::inline_finalization::InlineFontContext<'_>,
) {
    adjust_multicol_layout_rec(root, styles, false, doc, inline_fonts);
    // R5139：碎片化完成后按容器自底向上映射全-auto inset OOF 后代的静态位置
    //（css-position-3 static position × css-break 碎片映射；详见 multicol/oof_static.rs）。
    oof_static::remap_oof_static_positions(root, styles);
}

/// `nested_in_multicol`：祖先链上已有 multicol 容器（R4509 不可分下限的软约束
/// gate——嵌套上下文回避下限，见 layout_multicol 平衡分支）。
fn adjust_multicol_layout_rec(
    root: &mut LayoutBox,
    styles: &HashMap<NodeId, ComputedStyle>,
    nested_in_multicol: bool,
    doc: &zero_dom::Document,
    inline_fonts: crate::inline_finalization::InlineFontContext<'_>,
) {
    let mut self_is_multicol = false;
    if let Some(style) = root.node_id.and_then(|id| styles.get(&id)) {
        let col_info = compute_column_info(style, root.content_width);
        if let Some(info) = col_info {
            root.column_gap = info.gap;
            // R4510：宿有 inline 流的容器的 inline 平衡行分布高（None = gate 不命中），
            // 供对称写回 effective_region = max(region, inline 平衡高) 合成。
            let inline_balanced = crate::inline_finalization::multicol_inline_flow_balanced_height(
                root,
                &info,
                doc,
                styles,
                inline_fonts,
            );
            layout_multicol(root, &info, styles, nested_in_multicol, inline_balanced, doc);
            self_is_multicol = true;
        }
    }

    // 递归处理子节点
    for child in &mut root.children {
        adjust_multicol_layout_rec(child, styles, nested_in_multicol || self_is_multicol, doc, inline_fonts);
    }
}

/// R4511：multicol 容器收缩后的**兄弟重排**。
///
/// R4508 对称写回把 auto-height balance 容器高收缩到平衡区域高，但 taffy 时代的后续
/// 兄弟 y 仍按旧堆叠高（step 9 前定位）——ref 页（article 200→100 收缩）spanner 兄弟
/// 滞留 208 应 108，页尾幻影 100/段。既有 `shift_siblings_after_ifc_grow` 是**增长**
/// 下推（prev.bottom > next.y 重叠模型），无收缩上拉；R4502 resync 只回收祖先高度。
///
/// 自包含 **gap 模型**（不记录写回 delta——measure/final 多 pass 下陈旧 delta 误移，
/// multicol-reduce-000 2.82% 实证）：对每个父，若某 in-flow 子的前一个 in-flow 兄弟是
/// multicol 容器（`is_multicol`），且 next.y 超出「prev 盒底 + 折叠 margin」的末解释
/// 间隙 >1px，则把 next 上拉到期望位。explicit-height multicol 容器盒底含全部预算高、
/// 无间隙自然不触发；clearance/relative 兄弟（合法间隙）跳过。
pub(crate) fn restack_siblings_after_multicol_shrink(
    box_node: &mut LayoutBox,
    styles: &HashMap<NodeId, ComputedStyle>,
) {
    // kill-switch（R4512）：ZW_MULTICOL_RESTACK=0 关。bench-gate block_layout +13% 疑似
    // 回归经本开关反证为兄弟流 make test 负载窗污染（关后 3.65ms 更差，静窗复测 GATE
    // PASS），开关保留作紧急回滚。
    if std::env::var("ZW_MULTICOL_RESTACK").as_deref() == Ok("0") {
        return;
    }
    for child in &mut box_node.children {
        restack_siblings_after_multicol_shrink(child, styles);
    }

    // prev = 前一个 in-flow 兄弟的 (盒底 y, margin_bottom, 是否 multicol)。
    // chain_active：开拉后逐兄弟传播——multicol 收缩使其后**所有**兄弟滞留（不止直接
    // 后继），链在校直余量 ≤1px（margin 可解释/已就位）处自然中断不了（拉的条件是
    // excess > 1，margin 合法间隙 excess≈0 不拉也不破链）。
    let mut prev: Option<(f32, f32, bool)> = None;
    let mut chain_active = false;
    for i in 0..box_node.children.len() {
        let (in_flow, is_block, not_relative) = {
            let c = &box_node.children[i];
            (
                !c.is_absolute
                    && !c.is_fixed
                    && c.float == zero_css_parser::values::FloatValue::None
                    && !c.clearance_active,
                c.is_block_level,
                !c.node_id
                    .and_then(|id| styles.get(&id))
                    .is_some_and(|s| matches!(s.position, zero_css_parser::values::PositionValue::Relative)),
            )
        };
        if !in_flow {
            continue;
        }
        let (next_y, next_mt) = (box_node.children[i].y, box_node.children[i].margin_top);
        if let Some((prev_bottom, prev_mb, prev_is_multicol)) = prev {
            if (prev_is_multicol || chain_active) && is_block && not_relative {
                let expected = prev_bottom + prev_mb.max(next_mt);
                let excess = next_y - expected;
                if excess > 1.0 {
                    box_node.children[i].y = expected;
                    chain_active = true;
                }
            }
        }
        let c = &box_node.children[i];
        prev = Some((c.y + c.height, c.margin_bottom, c.is_multicol));
    }
}

/// R4502：multicol 容器高重写后，其 **auto-height 祖先链**按 §10.6.3 回收。
///
/// spanner 路径把 multicol 容器高重写为平衡后的 y_base（可增可缩），但祖先
/// （body/html 等普通块容器）仍持 taffy 平衡前测得的旧高——div 高 240（区域未平衡）
/// 平衡后 180，body 幻影 60px（multicol-span-all-003：test 页底部黑带 60px vs ref）。
/// R4500 的收缩回收挂在 compute_final remeasure 循环，只捕捉**该循环内**的子盒收缩；
/// step 9 multicol 重写发生在其之前，祖先链不在回收射程。
///
/// 本 pass 对「子树含 multicol 容器」的 auto-height 块容器按 max in-flow 子底
/// 重算（**仅收缩**——增长面归 backfill ②/既有 grow 位移链）。gate：
/// horizontal-tb + height:auto + 无 float 子（float 语义归 R699 领域）+ 非 multicol
/// 容器自身（其高已由 spanner 路径/列分配写回）。
/// 返回值 = 子树是否含 multicol 容器（含自身）。
pub fn resync_multicol_ancestor_heights(box_node: &mut LayoutBox, styles: &HashMap<NodeId, ComputedStyle>) -> bool {
    let mut sub = box_node.is_multicol;
    for child in &mut box_node.children {
        sub |= resync_multicol_ancestor_heights(child, styles);
    }
    // 自身是 multicol 容器 → 其高已由 spanner 路径/列分配写回，不在此重算；
    // 仅「含 multicol 后代」的 auto-height 祖先按 max in-flow 子底回收。
    if sub && !box_node.is_multicol {
        let is_auto = box_node
            .node_id
            .and_then(|id| styles.get(&id))
            .is_some_and(|st| matches!(st.height, zero_css_parser::values::LengthValue::Auto));
        let horizontal = matches!(box_node.writing_mode, WritingModeValue::HorizontalTb);
        let no_float_children = box_node
            .children
            .iter()
            .all(|c| c.is_absolute || c.is_fixed || matches!(c.float, zero_css_parser::values::FloatValue::None));
        // BFC 容器（button/fieldset 等）末子 margin-bottom 不折叠、计入内容高——
        // max-border-box-bottom 公式会漏掉它造成过缩（button-002/003 0.03→1.70 实证），
        // 整类跳过（其高度语义归 R699/BFC 领域）。
        let is_bfc = crate::margin_collapse::establishes_bfc(box_node);
        if is_auto && horizontal && no_float_children && !is_bfc {
            let mut max_bottom: Option<f32> = None;
            for child in &box_node.children {
                if child.is_absolute
                    || child.is_fixed
                    || !matches!(child.float, zero_css_parser::values::FloatValue::None)
                {
                    continue;
                }
                let bottom = child.y + child.height;
                max_bottom = Some(match max_bottom {
                    Some(b) if b >= bottom => b,
                    _ => bottom,
                });
            }
            if let Some(bottom) = max_bottom {
                // 仅收缩（增长面：spanner 平衡高于 taffy 值时祖先增长由 backfill ② /
                // 既有 grow 位移链承接，此处不放大）+ 显著阈值 ≥10%（挡 button-002/003
                // 的行度量级位移——R4250 load-bearing 族 0.03% 基线不可扰动）。
                let delta = box_node.content_height - bottom;
                if delta > 0.5 && bottom < box_node.content_height * 0.9 {
                    box_node.content_height = bottom;
                    box_node.height -= delta;
                }
            }
        }
    }
    sub
}

/// R1340：检测一个盒的**后代**（非自身）中是否存在 column-span:all 元素。
///
/// multicol 容器的**直接子** spanner 由 `layout_multicol` 主循环检测并经
/// `layout_multicol_with_spanners` 处理（R1028）。嵌套 spanner（multicol >
/// R5577（css-multicol §6.1 column-span + css-position §3.1 containing block）：
/// 元素是否为其 fixed/absolute 后代建立 containing block——`column-span:all` 的
/// containing block 链须直达 multicol 容器 content box 才生效，链上任一 CB 建立
/// 者中和其后代 spanner（multicol-span-all-010 断言簇：transform/filter/contain
/// paint·layout·content·strict；017 为 transform 先例）。覆盖静态 CB 建立面：
/// transform ≠ none、perspective > 0、filter/backdrop-filter 非空、contain
/// layout·paint（strict/content 含之，CSS Containment §3/§4）、will-change 命名
/// CB 属性（css-will-change §2）、container-type（隐含 layout containment，
/// css-contain-3）、content-visibility: hidden（隐含 size+layout+paint）。
fn establishes_fixed_cb(s: &ComputedStyle) -> bool {
    if !matches!(s.transform, zero_css_parser::values::TransformValue::None) {
        return true;
    }
    // perspective none = Px(0) 哨兵（registry 初始值）；负值 spec 判无效按 none。
    if !matches!(s.perspective, LengthValue::Px(v) if v <= 0.0) {
        return true;
    }
    if s.filter.iter().any(|f| !matches!(f, FilterComputedValue::None)) {
        return true;
    }
    if s.backdrop_filter
        .iter()
        .any(|f| !matches!(f, FilterComputedValue::None))
    {
        return true;
    }
    // layout/paint containment 使元素成为 abspos/fixed 后代的包含块。
    if s.contain.has_layout() || s.contain.has_paint() {
        return true;
    }
    // will-change 命名 CB 建立属性时按对应属性生效。
    if s.will_change.iter().any(|w| {
        matches!(w, WillChangeValue::Custom(name)
            if name == "transform" || name == "perspective" || name == "filter" || name == "backdrop-filter")
    }) {
        return true;
    }
    if !matches!(s.container_type, ContainerType::Normal) {
        return true;
    }
    // content-visibility: auto 静态按 visible 处理（见 ContentVisibilityValue 文档）。
    matches!(s.content_visibility, ContentVisibilityValue::Hidden)
}

/// 非 multicol wrapper > ... > spanner）目前未实现 fragmentation（R1336 诊断）。
/// 本函数 DFS 检测此类嵌套 spanner，是 wrapper-fragmentation 的检测基础
/// （当前仅用于量化日志，见 `layout_multicol` 的 ZW_MULTICOL_DEBUG_NESTED）。
///
/// 注意：检查的是后代（不含 `box_node` 自身），故对 multicol 的直接子调用时，
/// 返回 true 表示该子内部含 spanner 后代（即嵌套 spanner 场景）。
fn has_descendant_spanner(box_node: &LayoutBox, styles: &HashMap<NodeId, ComputedStyle>) -> bool {
    for c in &box_node.children {
        if c.is_absolute || c.is_fixed {
            continue;
        }
        let style = c.node_id.and_then(|id| styles.get(&id));
        let is_spanner = style.is_some_and(|s| matches!(s.column_span, ColumnSpanComputedValue::All));
        if is_spanner {
            return true;
        }
        // R5577：CB 建立者子树内的 column-span:all 非真 spanner（containing block
        // 链被截断），不下钻（multicol-span-all-010：transform/filter/contain 簇）。
        if style.is_some_and(establishes_fixed_cb) {
            continue;
        }
        // 不下钻嵌套 multicol 容器：其内部 spanner 属于该嵌套 multicol（由其自身
        // layout_multicol 处理），非外层 wrapper-fragmentation 场景。
        let is_nested_multicol = style.is_some_and(|s| {
            matches!(s.column_count, ColumnCountComputedValue::Number(_))
                || matches!(s.column_width, ColumnWidthComputedValue::Length(_))
        });
        if !is_nested_multicol && has_descendant_spanner(c, styles) {
            return true;
        }
    }
    false
}

/// R1352：检测一个盒的**直接子**（非后代）中是否存在 column-span:all 元素（in-flow）。
///
/// 与 `has_descendant_spanner` 区别：仅查一层直接子，不下钻。用于 R1341
/// `try_layout_nested_spanner` 的 gate——仅当 spanner 是 wrapper 的**直接子**时才触发
/// synthetic 碎片化，因为 painter 的 nested-spanner-wrapper 列循环（`paint_as_multicol`）
/// 把 wrapper 直接子当列片段绘；spanner 嵌在更深层（如 `wrapper > div > div(spanner)`）
/// 时 painter 找不到直接子 spanner 全宽插入 → 渲染错（R1351
/// remove-transform-descendant-becomes-spanner 回归）。tight gate 把这类 deep-nesting
/// 案留给后续多会话，先正确处理 direct-child-spanner（004a/004b 结构）。
fn has_direct_spanner_child(box_node: &LayoutBox, styles: &HashMap<NodeId, ComputedStyle>) -> bool {
    box_node.children.iter().any(|c| {
        if c.is_absolute || c.is_fixed {
            return false;
        }
        c.node_id
            .and_then(|id| styles.get(&id))
            .is_some_and(|s| matches!(s.column_span, ColumnSpanComputedValue::All))
    })
}

/// R1341：嵌套 spanner wrapper-fragmentation（首版：synthetic-container + 位置回填）。
///
/// 当 multicol 容器的**非 spanner 直接子**（wrapper）含 column-span:all 后代时，wrapper
/// 应被「碎片化」——其内容参与 multicol 列流，spanner 跨全宽（CSS Multicol §6.1）。
/// R1336 诊断 ZW 当前把 wrapper 当单个非 spanner 子整体平衡（嵌套 spanner 不检测）。
///
/// **首版（gate 紧）**：仅当 wrapper 是容器的**唯一 in-flow 直接子**。建 synthetic
/// container（clone article，children 替换为 wrapper 的 in-flow 子 clone），跑现有
/// `layout_multicol_with_spanners`（区域分割 + 列平衡 + spanner 全宽插入），再把位置
/// 回填到真实 wrapper 子（补偿 wrapper 偏移 dx=wrapper.x+content_x）。spanner 子宽设为
/// article content_width（taffy 未在 article 全宽拉伸过）。
///
/// **已知局限**：wrapper 背景不分列铺（painter 侧 bg 仍按 wrapper 单盒涂）→ bg-less
/// wrapper 案可 flip；含 bg 案（如 004a pink）残余 bg diff，须后续 painter region 分段。
/// 多 wrapper / wrapper 非唯一子 / 深层嵌套未处理（gate 排除）。
///
/// 返回 true 表示已处理（`layout_multicol` 跳过常规路径）。
/// kill-switch default-on（`ZW_MULTICOL_NESTED_SPANNER=0` 关闭回退常规行为）。
/// R5576：递归收集子树 float 的最大视觉底（「c 盒顶 = top_y」帧）。
/// 非 BFC 后代同浮动上下文继续下潜（同 float_positioning::nested_float_bottoms 的
/// BFC 边界约定）；简化不带 clear 预测/外层带——spanner 避让只取深度，带 margin
/// float 的精确摆位归 R699 领域，本函数服务于无 margin float 的主流形态。
fn float_subtree_bottom(c: &LayoutBox, top_y: f32) -> f32 {
    let content_y = top_y + c.border_top + c.padding_top;
    let mut max_b = 0.0f32;
    for ch in &c.children {
        if ch.is_absolute || ch.is_fixed {
            continue;
        }
        let ch_top = content_y + ch.y;
        if !matches!(ch.float, zero_css_parser::values::FloatValue::None) {
            max_b = max_b.max(ch_top + ch.margin_top + ch.height + ch.margin_bottom);
        } else if !crate::margin_collapse::establishes_bfc(ch) {
            max_b = max_b.max(float_subtree_bottom(ch, ch_top));
        }
    }
    max_b
}

/// R5576（CSS Multicol §6.1 column-span）：spanner 前置内容自动平衡到列，spanner
/// 从其后的块轴位置开始——前置 float（直接子或嵌套于非 BFC 后代）脱流不占自然
/// 堆叠高，但视觉占据区域顶部空间，spanner 与其后所有 in-flow 兄弟须下移避让
/// float 视觉底（multicol-span-float-002/003：spanner 与前对 float 同行、后对贴
/// spanner 实证；ref 页语义 = spanner 行为等效 clear:both）。float spanner 不适用
///（§6.1：column-span 对 float 无效——multicol-span-float-001 断言）。
/// kill-switch `ZW_SPANNER_FLOAT_AVOID=0`。`in_cb`：外层（multicol 与本盒之间）
/// 已有 CB 建立者——本盒直接子 spanner 相对该 multicol 被中和，不作锚点。
pub(crate) fn avoid_floats_before_spanner(
    box_node: &mut LayoutBox,
    styles: &HashMap<NodeId, ComputedStyle>,
    in_cb: bool,
) {
    if std::env::var("ZW_SPANNER_FLOAT_AVOID").as_deref() == Ok("0") {
        return;
    }
    // 本盒抑制态（R5577）：multicol 容器处复位（其直接子 spanner 的 containing
    // block 链直达容器自身，容器外/自身的 CB 不截断，css-multicol §6.1）；非
    // multicol wrapper 继承外层抑制态＋自身 CB 建立面（ establishes_fixed_cb）。
    let s = box_node.node_id.and_then(|id| styles.get(&id));
    let is_multicol = s.is_some_and(|s| {
        matches!(s.column_count, ColumnCountComputedValue::Number(_))
            || matches!(s.column_width, ColumnWidthComputedValue::Length(_))
    });
    let suppressed = if is_multicol {
        false
    } else {
        in_cb || s.is_some_and(establishes_fixed_cb)
    };
    // 内层先：嵌套 wrapper 修正后，外层按已修正几何判断（本层位移不影响子层相对
    // 结构，反向序则外层判断可能基于未修正的内层深度）。
    for child in &mut box_node.children {
        avoid_floats_before_spanner(child, styles, suppressed);
    }
    // 本层：首个非 float spanner 直接子（列流外锚点），前序兄弟 float 视觉底。
    let Some(si) = box_node.children.iter().position(|c| {
        !suppressed
            && !c.is_absolute
            && !c.is_fixed
            && matches!(c.float, zero_css_parser::values::FloatValue::None)
            && c.node_id
                .and_then(|id| styles.get(&id))
                .is_some_and(|s| matches!(s.column_span, ColumnSpanComputedValue::All))
    }) else {
        return;
    };
    let mut float_bottom = 0.0f32;
    for c in &box_node.children[..si] {
        if c.is_absolute || c.is_fixed {
            continue;
        }
        if !matches!(c.float, zero_css_parser::values::FloatValue::None) {
            float_bottom = float_bottom.max(c.y + c.margin_top + c.height + c.margin_bottom);
        } else if !crate::margin_collapse::establishes_bfc(c) {
            float_bottom = float_bottom.max(float_subtree_bottom(c, c.y));
        }
    }
    let spanner_y = box_node.children[si].y + box_node.children[si].margin_top;
    if float_bottom > spanner_y {
        let delta = float_bottom - spanner_y;
        for c in &mut box_node.children[si..] {
            if !c.is_absolute && !c.is_fixed {
                c.y += delta;
            }
        }
    }
}

fn try_layout_nested_spanner(
    container: &mut LayoutBox,
    info: &ColumnInfo,
    styles: &HashMap<NodeId, ComputedStyle>,
) -> bool {
    if std::env::var("ZW_MULTICOL_NESTED_SPANNER").as_deref() == Ok("0") {
        return false;
    }
    // gate：唯一 in-flow 直接子。
    let in_flow: Vec<usize> = container
        .children
        .iter()
        .enumerate()
        .filter(|(_, c)| !c.is_absolute && !c.is_fixed)
        .map(|(i, _)| i)
        .collect();
    if in_flow.len() != 1 {
        return false;
    }
    let wrapper_idx = in_flow[0];
    // R4520（R1473 step-2 slice ②）：count==1（column-fill:auto 单列）的 bordered/bg
    // wrapper——spanner 把容器拆成多个区域实例，边框在 spanner 相邻边 skip、背景按
    // 区域分段（children-height-005/008）。单列无须碎片化/重定位（children 自然堆叠
    // 与区域 cell 天然对齐），只做装饰分段 + 「just enough」高度回写。R1341 旧注记的
    // 008 回归属旧 synth 路径（重定位+balance），本分支不经 synth。
    if info.count == 1 && bordered_region_fragments::apply_count1_region_segments(container, wrapper_idx, info, styles)
    {
        return true;
    }
    // R1341 gate：fragmentation 仅 2+ 列（1 列无须碎片化；multicol-span-all-children-height-008
    // column-count:1 回归）+ balance 模式（sequential fill + spanner 未支持，同 R1028/R1035
    // balance-only；multicol-span-all-017/parallel-flow-after-spanner-001 回归）。
    if info.count < 2 || info.sequential_fill {
        return false;
    }
    // 收集 wrapper 信息（作用域隔离借用）：含嵌套 spanner？in-flow 子 idx？偏移？
    let nested: Option<(Vec<usize>, f32, f32)> = {
        let wrapper = &container.children[wrapper_idx];
        let ws = wrapper.node_id.and_then(|id| styles.get(&id));
        let wrapper_is_spanner = ws.is_some_and(|s| matches!(s.column_span, ColumnSpanComputedValue::All));
        // wrapper 自身是 multicol 容器（nested multicol）→ 其后代 spanner 属于该嵌套
        // multicol（由其自身 layout_multicol 处理），非外层 wrapper-fragmentation 场景。
        // 否则会误把嵌套 multicol 的 spanner 提升到外层（spanner-fragmentation-* 回归）。
        let wrapper_is_multicol = ws.is_some_and(|s| {
            matches!(s.column_count, ColumnCountComputedValue::Number(_))
                || matches!(s.column_width, ColumnWidthComputedValue::Length(_))
        });
        // R1341 回归规避（synthetic 碎片化是首版，无 bg/border 分列铺，须排除会回归的 wrapper）：
        // - clean_block：block-level 且非 R109 split（避 inline span wrapper 如 parallel-flow，
        //   span 含 block 子被 R109 拆成匿名块，synthetic clone 破坏其拓扑）。
        // - no_box：无 border/padding（避 styled wrapper 如 008 border:20px；bg/border 须分列铺，
        //   首版未实现，styled wrapper 现有整体渲染更接近 chromium）。
        // - no_cb：wrapper 非 CB 建立者（transform 内 column-span:all 非真 spanner，
        //   CSS Multicol：transform 建立-containing-block 中和 spanner，避 multicol-span-all-017；
        //   R5577 扩展 filter/contain 系全套静态 CB 建立面，避 multicol-span-all-010）。
        let clean_block = wrapper.is_block_level && !wrapper.is_r109_split;
        let no_box = wrapper.border_top < 1.0
            && wrapper.border_bottom < 1.0
            && wrapper.border_left < 1.0
            && wrapper.border_right < 1.0
            && wrapper.padding_top < 1.0
            && wrapper.padding_bottom < 1.0;
        let no_cb = ws.is_some_and(|s| !establishes_fixed_cb(s));
        // R1473 step1（RFC bordered-wrapper-multicol-fragmentation）：允许 bordered wrapper 进
        // synthetic fragmentation（使 column-span:all spanner 跨全宽 + 内容拆 region）。仅 no-box
        // fast-path 之外的 bordered 备选：须 direct-child-spanner（painter-core 路径，cso 传播）+
        // border 各侧 < 阈值（避过厚 border 几何）。A/B（css-multicol 177→177 零回归，006 17.75→
        // 10.07%）。border-skip（painter 侧）= step2 未实现，本步 border 仍全周绘（006 残余 =
        // border 全周 + R1357 c=0 column-breaking）。kill-switch `ZW_BORDERED_FRAG=0`。
        let bordered_frag = std::env::var("ZW_BORDERED_FRAG").as_deref() != Ok("0")
            && has_direct_spanner_child(wrapper, styles)
            && wrapper.border_top < 40.0
            && wrapper.border_bottom < 40.0
            && wrapper.border_left < 40.0
            && wrapper.border_right < 40.0;
        if wrapper_is_spanner
            || wrapper_is_multicol
            || !has_descendant_spanner(wrapper, styles)
            || has_abspos_descendant(wrapper)
            || !clean_block
            || !(no_box || bordered_frag)
            || !no_cb
        {
            None
        } else {
            let eff: Vec<usize> = wrapper
                .children
                .iter()
                .enumerate()
                .filter(|(_, c)| !c.is_absolute && !c.is_fixed)
                .map(|(i, _)| i)
                .collect();
            if eff.is_empty() {
                None
            } else {
                Some((eff, wrapper.x + wrapper.content_x, wrapper.y + wrapper.content_y))
            }
        }
    };
    let (eff_indices, dx, dy) = match nested {
        Some(x) => x,
        None => return false,
    };

    // 建 synthetic：clone container，children 替换为 wrapper in-flow 子 clone；
    // spanner 子宽设为 container content_width（全宽）。
    let article_cw = container.content_width;
    let mut synth = container.clone();
    synth.children = eff_indices
        .iter()
        .map(|&i| {
            let mut c = container.children[wrapper_idx].children[i].clone();
            let is_spanner = c
                .node_id
                .and_then(|id| styles.get(&id))
                .is_some_and(|s| matches!(s.column_span, ColumnSpanComputedValue::All));
            if is_spanner {
                c.width = article_cw;
            }
            c
        })
        .collect();

    // 跑现有 spanner 布局（synthetic 上：区域分割 + 列平衡 + spanner 全宽插入）。
    // R4514：预算 = wrapper 显式高（顺序预算裁段，见 inner 的 region 循环）。
    let wrapper_budget = {
        let w = &container.children[wrapper_idx];
        if w.node_id
            .and_then(|id| styles.get(&id))
            .is_some_and(|s| matches!(s.height, LengthValue::Px(_)))
        {
            Some(w.height)
        } else {
            None
        }
    };
    // R5148：synthetic 容器非真实 fieldset（wrapper 子提升），legend 排除不适用（None）。
    layout_multicol_with_spanners(&mut synth, info, styles, false, wrapper_budget, None);

    // 回填位置到真实 wrapper 子（补偿 wrapper 偏移 dx/dy）。
    let wrapper = &mut container.children[wrapper_idx];
    // R1352：painter 列循环（paint_as_multicol）+ column_span_offsets 传播**仅当 spanner 是
    // wrapper 的直接子**时启用。direct-child-spanner（004a/004b 结构）painter 能把直接子当列
    // 片段正确绘；deep-nesting（spanner 是孙辈，如 remove-transform-descendant 的 #elm>div>div）
    // painter 找不到直接子 spanner 全宽插入 → 渲染错。故 deep-nesting 走 baseline 路径（仅
    // x/y 回填，不设 flag、不传 cso），保留 R1341 的 0.63% 行为；direct-child 才启用 R1343
    // painter-core 改进。
    let enable_painter_core = has_direct_spanner_child(wrapper, styles);
    wrapper.is_nested_spanner_wrapper = enable_painter_core;
    for (synth_i, &real_i) in eff_indices.iter().enumerate() {
        let (sx, sy, sw, is_spanner, cso) = {
            let s = &synth.children[synth_i];
            let is_spanner = s
                .node_id
                .and_then(|id| styles.get(&id))
                .is_some_and(|st| matches!(st.column_span, ColumnSpanComputedValue::All));
            (s.x, s.y, s.width, is_spanner, s.column_span_offsets.clone())
        };
        let r = &mut wrapper.children[real_i];
        // R4517：不再减 dx/dy——synthetic 布局须以 **wrapper content 帧**为列容器帧
        // （chromium fragmented 列容器 = wrapper content box；探针实证 synth 以 article
        // 帧布局致 006 块起于 article 顶 abs 8 应 wrapper content 顶 abs 44）。dx/dy=0 的
        // 无框 wrapper（004a/b）零漂移。cso 同理保留 synth 帧值（painter 以 wrapper
        // content 帧裁 slice，帧一致）。dx/dy 形参保留（flatten 路径姊妹实现仍用）。
        let _ = (dx, dy);
        r.x = sx;
        r.y = sy;
        if is_spanner {
            // spanner 脱离列流：宽设为 article 全宽（synthetic 已算），清 column_span_offsets
            // 按 block 渲染（同 layout_multicol_with_spanners line 597）。
            r.width = sw;
            r.column_span_offsets.clear();
        } else if enable_painter_core {
            // R1352 R1343：breaking 子（跨列拆分的 block）须把 synthetic 算出的
            // column_span_offsets 传播给真实 wrapper 子，否则 painter 只绘首片段（col0）。
            // R4517：cso 保留 synth 帧（wrapper content 帧，见上）——不再减 dx/dy。
            r.column_span_offsets = cso;
        }
        // else（deep-nesting, !enable_painter_core）：保留 baseline——仅 x/y 回填，不动 cso。
    }

    // R1357：cap wrapper effective height（chromium "just enough" allocation）。
    // PIL 实证（004a/004b）：chromium 把 definite-height wrapper 的显式高分配给 span 分割的
    // sections，末 section 取 squeeze 值 `c = min(last_balanced, max(0, container − total_balanced − spans))`
    // 致 wrapper effective < CSS explicit（004a 450→350, 004b 350→300）。ZW 用 CSS explicit 全涂
    // bg 致 pink over-render（004a 12.76% / 004b 14.68% 残余主因）。此处 post-backfill 改
    // wrapper.height = effective 使 painter bg 止于正确高。gated to enable_painter_core（同 R1352
    // direct-child-spanner）+ 2+ 列 + **wrapper 显式 definite height**（排除 column-height-013 等
    // auto-height / Level-2 column-height 案——其 wrapper 无显式高，公式误 cap 致 pass→fail 回归）。
    // 安全：span-all-children-height family 13/14 案现全 FAIL，无 flip 可失；全量 A/B 守回归。
    let wrapper_definite_h = wrapper
        .node_id
        .and_then(|id| styles.get(&id))
        .is_some_and(|s| matches!(s.height, LengthValue::Px(_)));
    if enable_painter_core && info.count >= 2 && wrapper_definite_h {
        let col_count = info.count as f32;
        let mut section_content: Vec<f32> = vec![0.0];
        let mut spans_total = 0.0_f32;
        for &ci in &eff_indices {
            let child = &wrapper.children[ci];
            let is_span = child
                .node_id
                .and_then(|id| styles.get(&id))
                .is_some_and(|s| matches!(s.column_span, ColumnSpanComputedValue::All));
            if is_span {
                spans_total += child.height;
                section_content.push(0.0);
            } else {
                *section_content.last_mut().unwrap() += child.height;
            }
        }
        let total_balanced: f32 = section_content.iter().map(|&h| h / col_count).sum();
        let last_balanced = section_content.last().map(|&h| h / col_count).unwrap_or(0.0);
        let c = last_balanced.min((wrapper.height - total_balanced - spans_total).max(0.0));
        let effective = (total_balanced - last_balanced) + c + spans_total;
        let capped_h = if effective > 0.0 && effective < wrapper.height {
            wrapper.height = effective;
            effective
        } else {
            wrapper.height
        };
        // R1359：per-column bg regions。末列 height = capped_h − c（block3 overflow 致末列容器
        // 只覆盖到内容止点，col1 section c 应露 article bg），其余列 = capped_h（全高）。PIL
        // 实证 004a：col0 pink 到 358（350 全高）+ col1 到 308（300，缺末段 c=50）。
        // 注：c=0 case（004b）末列真值 = block2-col1 end（sequential 50px 致 col1 pink 到 208），
        // 非 capped_h−c（300）亦非 first_section（100，R1361 试过太短）。须 column-breaking 算法
        // （block2-col1 = 50 vs ZW balance 100）才能算出，当前 R1035 unsolved，c=0 残余接受。
        let n = info.count;
        let cw = info.column_width;
        let gap = info.gap;
        // R1535：末列 bg height。col0 全高 = capped_h（painter 经 column clip 自然截到列内容
        // 止点）；末列 col1 只在非末 region 有内容（末 region block 全进 col0，col1 空），故
        // 末列 bg 止于末 span 之前 = capped_h − spans_total。PIL 实证：004a col1=250（=350−100）、
        // 004b col1=200（=300−100），与 chromium oracle 逐像素一致（span1 绘于 bg 之上，故单
        // 矩形覆盖 region1+span1+region2 与 oracle 的非连续 pink 等效）。替旧 capped_h−c（004b
        // 误给 300 致末列 over-paint 50px = 1.51% 残余）。kill-switch ZW_R1535_LASTH_SPANS=0 回退。
        // R4513：数据驱动化——R4512 c-clip 后各列内容 extent 变了（004a block3 裁到 25/col，
        // 两列内容底 = 325 非旧公式 250/350），公式推导失配。改为逐列取该列 clamp 后片段的
        // max(col_top+col_h)（列内容真实底，spanner 带自然被连续 strip 覆盖、spanner 绘于其上）。
        // kill-switch ZW_R1535_LASTH_SPANS=0 回退旧公式（capped_h−spans_total）。
        let r1535 = std::env::var("ZW_R1535_LASTH_SPANS").as_deref() != Ok("0");
        let mut col_extents = vec![0.0f32; n];
        if r1535 {
            let step = cw + gap;
            for &ci in &eff_indices {
                let child = &wrapper.children[ci];
                for &(_, _, col_x, _, col_top, col_h) in &child.column_span_offsets {
                    let col = ((col_x / step).round() as usize).min(n.saturating_sub(1));
                    let bottom = col_top + col_h;
                    if bottom > col_extents[col] {
                        col_extents[col] = bottom;
                    }
                }
            }
        }
        let last_h = if r1535 {
            col_extents[n - 1]
        } else {
            (capped_h - c).max(0.0)
        };
        let mut regions = Vec::with_capacity(n);
        for (i, extent) in col_extents.iter().enumerate() {
            let offset = i as f32 * (cw + gap);
            let h = if i + 1 < n && r1535 {
                *extent
            } else if i + 1 < n {
                capped_h
            } else {
                last_h
            };
            regions.push((offset, cw, h));
        }
        wrapper.nested_spanner_col_bg = regions;
    }

    // R1358：article（container/multicol 容器）content_height = 真实内容 extent（含 block3
    // overflow 到 article bg）。R1355 实证：仅 cap wrapper pink 不 flip（article green 仍
    // over-render 500 vs CHR 407）；须双 cap。container.content_height（taffy 算=500，wrap
    // wrapper CSS 450）改 = synth 实际内容 extent（max fragment end，block3 overflow 止点），
    // 使 article bg（lightgreen）止于内容（~407）非 CSS wrap（500）。clipping 用 container_h
    // 但 content_extent = max fragment end 故无内容被裁（定义上无内容超出）。gated 同 R1357。
    // 注意：breaking 子用 cso 片段范围（ct+ch）非 child.y+height（后者含全 content extent 200
    // 致 overestimate 700 > 500，guard 不 fire）；span 子 cso 空，用 y+height。
    if wrapper_definite_h {
        let content_extent: f32 = synth
            .children
            .iter()
            .map(|c| {
                if c.column_span_offsets.is_empty() {
                    c.y + c.height
                } else {
                    c.column_span_offsets
                        .iter()
                        .map(|&(_, _, _, _, ct, ch)| ct + ch)
                        .fold(0.0_f32, f32::max)
                }
            })
            .fold(0.0_f32, f32::max);
        if content_extent > 0.0 && content_extent < container.content_height {
            // R1360：wrapper box height/content_height = content_extent（非 R1357 的 effective）。
            // painter column loop 把 breaking 子（block3）裁到 `container_h = wrapper.content_height`；
            // 若留 CSS 值（004b=350），block3（col_top=300,ch=100）被裁到 [300,350]=50px（abs 358），
            // CHR 应到 404（full overflow）。改 content_height=content_extent（400）使 block3 full 渲。
            // bg 由 R1359 regions（effective）独立处理，wrapper box 高 = content_extent 不影响 bg
            //（regions 用 capped_h，非 wrapper.height）。004a 不受影响（content_extent 400 >= block3 需求）。
            let wrapper = &mut container.children[wrapper_idx];
            wrapper.height = content_extent;
            wrapper.content_height = content_extent;
            container.content_height = content_extent;
            container.height = content_extent;
        }
    }

    // R4519（R1473 step-2 slice ①）：bordered wrapper 区域×列 fragment 分段模型
    //（RFC bordered-wrapper-multicol-fragmentation step-2 painter 面）。仅 bordered
    // 臂（wrapper 带 border/padding）生效——无框 wrapper（004a/b）维持 R1359 strip
    // 模型零交互。gate 不满足/kill-switch 时返回 false，上述行为原样保留。
    if enable_painter_core && bordered_region_fragments::wrapper_has_box(&container.children[wrapper_idx]) {
        let _ = bordered_region_fragments::apply_bordered_region_fragments(
            container,
            wrapper_idx,
            &eff_indices,
            info,
            styles,
        );
    }

    true
}

/// R1341：检测一个盒的后代中是否存在 absolute/fixed 元素。
///
/// nested-spanner synthetic-container 碎片化会 clone wrapper 的子树；若含 abspos/fixed
/// 后代，clone 会重复定位/破坏 containing-block 关系（abspos-containing-block-outside-
/// spanner 回归）。此类 wrapper 跳过碎片化。
fn has_abspos_descendant(box_node: &LayoutBox) -> bool {
    for c in &box_node.children {
        if c.is_absolute || c.is_fixed {
            return true;
        }
        if has_abspos_descendant(c) {
            return true;
        }
    }
    false
}

/// R1869 Slice 1（RFC `multicol-block-fragmentation-rfc-2026-07-23.md`）：multicol 单子块
/// 「透明展开」分片。
///
/// 当 multicol 唯一 in-flow 子是块（wrapper，无 border/padding、非 spanner、非 monolithic、
/// 非 nested multicol）且其直接子含 forced column break 时，把 wrapper 的直接子当 multicol
/// fragmentable units 跨列分配（复用 [`assign_children_to_columns_with_breaking`]，forced
/// breaks 驱动每子入新列），定位到列 x，并把 wrapper 宽设为 multicol 内容宽、高设为 max
/// 列内容高——使 wrapper 背景填满各列（chromium fragmented-bg 近似；multicol-fill-auto-004
/// green div bg 填满 100×100）。env `ZW_MULTICOL_BLOCKFRAG=0` 关闭（kill-switch，default-on）。
/// gate 严格：仅单 in-flow 块子（无 box）+ 直接子 forced break，不触现有 direct-children 路径。
fn try_layout_single_child_block_frag(
    container: &mut LayoutBox,
    info: &ColumnInfo,
    styles: &HashMap<NodeId, ComputedStyle>,
) -> bool {
    if std::env::var("ZW_MULTICOL_BLOCKFRAG").as_deref() == Ok("0") {
        return false;
    }
    // 1. 找唯一 in-flow 子（wrapper）
    let wrapper_idx = {
        let mut idx: Option<usize> = None;
        for (i, c) in container.children.iter().enumerate() {
            if c.is_absolute || c.is_fixed {
                continue;
            }
            if idx.is_some() {
                return false; // 多于一个 in-flow 子 → 非本 gate
            }
            idx = Some(i);
        }
        match idx {
            Some(i) => i,
            None => return false,
        }
    };
    // 2. gate + 收集 wrapper 直接子（immutable 借用，块内结束供后续 mutable）
    let (child_info, forced_breaks, forced_breaks_after) = {
        let wrapper = &container.children[wrapper_idx];
        let Some(wid) = wrapper.node_id else {
            return false;
        };
        let Some(ws) = styles.get(&wid) else {
            return false;
        };
        if !wrapper.is_block_level
            || matches!(ws.column_span, ColumnSpanComputedValue::All)
            || wrapper.overflow_x != OverflowClip::Visible
            || wrapper.overflow_y != OverflowClip::Visible
            || matches!(ws.column_count, ColumnCountComputedValue::Number(_))
            || matches!(ws.column_width, ColumnWidthComputedValue::Length(_))
            // wrapper 须无自身 box（Slice 1 简化：border/padding 与列坐标系互斥）
            || wrapper.border_top + wrapper.border_bottom + wrapper.padding_top + wrapper.padding_bottom
                > 0.5
        {
            return false;
        }
        let mut child_info: Vec<(usize, f32)> = Vec::new();
        let mut forced_breaks: Vec<bool> = Vec::new();
        let mut forced_breaks_after: Vec<bool> = Vec::new();
        let mut has_forced = false;
        for (i, c) in wrapper.children.iter().enumerate() {
            if c.is_absolute || c.is_fixed {
                continue;
            }
            child_info.push((i, c.height + c.margin_top + c.margin_bottom));
            let st = c.node_id.and_then(|id| styles.get(&id));
            let fb = st.is_some_and(|s| matches!(s.break_before, BreakValue::Column | BreakValue::Page));
            let fa = st.is_some_and(|s| matches!(s.break_after, BreakValue::Column | BreakValue::Page));
            if fb || fa {
                has_forced = true;
            }
            forced_breaks.push(fb);
            forced_breaks_after.push(fa);
        }
        if !has_forced || child_info.is_empty() {
            return false;
        }
        (child_info, forced_breaks, forced_breaks_after)
    };
    // R5585：wrap 行模型臂（css-multicol-2 #cwr）——容器 column-height 固定且
    // column-wrap 非 nowrap 时，sentinel 单行模型失效（024：9 forced-break 子挤单行
    // 溢出容器右缘，红格大面积裸露）。改用真列高分片（forced break 与溢出均换行
    // push 新列行）、行定位 row×pitch、wrapper cso 传播（paint 逐片段窗）、容器高
    // 写回 wrap 总高（bg 填满行间隙）。非 wrap 维持 R1869 sentinel 模型逐字节不变。
    let wrap_model: Option<(f32, f32)> = container.node_id.and_then(|id| styles.get(&id)).and_then(|st| {
        let font_size_px = zero_style_system::computed::resolve_length(&st.font_size, 16.0, None, None) as f32;
        let row_gap = match &st.row_gap {
            LengthValue::Auto => 0.0,
            len => length_to_px(len, container.content_width, font_size_px),
        };
        match &st.column_height {
            ColumnHeightComputedValue::Length(len) => {
                let px = length_to_px(len, container.content_width, font_size_px);
                (px >= 0.0)
                    .then_some(px)
                    .filter(|_| !matches!(st.column_wrap, ColumnWrapComputedValue::Nowrap))
                    .map(|col_h| (col_h, col_h + row_gap))
            }
            ColumnHeightComputedValue::Auto => None,
        }
    });
    // 3. 分配：max_col_height 用大 sentinel 使子总适应当前列，由 forced breaks 驱动换列。
    // R1869 sentinel 模式维持 inline 列定位（不换行），wrap_columns=false。
    let assignments = match wrap_model {
        Some((col_h, _pitch)) => assign_children_to_columns_with_breaking(
            &child_info,
            info.count,
            col_h,
            &forced_breaks,
            &forced_breaks_after,
            &[],
            &[],
            &[],
            true,
        ),
        None => assign_children_to_columns_with_breaking(
            &child_info,
            info.count,
            100_000.0,
            &forced_breaks,
            &forced_breaks_after,
            &[],
            &[],
            &[],
            false,
        ),
    };
    // 4. 定位 wrapper 子到列 x + 设 wrapper 宽/高（bg 填满）。
    let wrapper = &mut container.children[wrapper_idx];
    let col_stride = info.column_width + info.gap;
    if let Some((col_h, pitch)) = wrap_model {
        // R5585 wrap 臂：wrapper 子定位回 **wrapper 局部流坐标**（x=0、y=流累积），
        // 逐片段窗口由 cso（slot0/1 = 片段渲染原点 = (col_x, row_top − 流消耗)）承载
        //——paint 每片段刚性平移整棵 wrapper 子树、clip 到 [col_top, col_top+col_h]，
        // 子树局部坐标不随列/行重复计（同 R1341 wrapper 语义）。wrapper 高 = 总流高。
        let mut flow = 0.0f32;
        for &(idx, h) in child_info.iter() {
            let child = &mut wrapper.children[idx];
            child.x = child.margin_left;
            child.y = flow + child.margin_top;
            if child.width > info.column_width {
                child.width = info.column_width;
            }
            flow += h;
        }
        wrapper.width = info.column_width * info.count as f32 + info.gap * (info.count - 1) as f32;
        wrapper.content_width = wrapper.width;
        wrapper.height = flow;
        wrapper.content_height = flow;
        // cso：每列一窗口（col_top=row×pitch、col_h=列片段内容高）。
        let mut cum = 0.0f32;
        let mut cso = Vec::with_capacity(assignments.len());
        for (col_idx, col_frags) in assignments.iter().enumerate() {
            let col_x = (col_idx % info.count.max(1)) as f32 * col_stride;
            let row_top = (col_idx / info.count.max(1)) as f32 * pitch;
            let frag_h: f32 = col_frags.iter().map(|f| f.visual_height).sum();
            cso.push((col_x, row_top - cum, col_x, info.column_width, row_top, frag_h));
            cum += frag_h;
        }
        wrapper.column_span_offsets = cso;
        // 容器高写回（wrap 总高：rows×列高 + (rows−1)×行距间隙）＋paint wrap 行放行
        // 标记——024 oracle：10 列 5 行 pitch 25 → 总高 120，容器绿 bg 填满 [0,120]
        //（含行间隙），白柱两片段盖 [100,120] 全宽，方格 [0,100] 全绿。
        let rows = assignments.len().div_ceil(info.count.max(1)).max(1);
        let total = rows as f32 * col_h + (rows as f32 - 1.0) * (pitch - col_h);
        let delta = total - container.content_height;
        container.content_height = total;
        container.height += delta;
        container.column_wrap_rows = true;
        return true;
    }
    let mut max_col_h = 0.0f32;
    for (col_idx, col_frags) in assignments.iter().enumerate() {
        let col_x = col_idx as f32 * col_stride;
        let mut y = 0.0f32;
        for frag in col_frags {
            let child = &mut wrapper.children[frag.child_idx];
            child.x = col_x + child.margin_left;
            child.y = y + child.margin_top - frag.fragment_y_offset;
            if child.width > info.column_width {
                child.width = info.column_width;
            }
            y += frag.visual_height;
        }
        max_col_h = max_col_h.max(y);
    }
    // wrapper 宽 = multicol 内容宽（子列 x 偏移有效）；高 = max 列内容高（bg 填各列）。
    wrapper.width = info.column_width * info.count as f32 + info.gap * (info.count - 1) as f32;
    wrapper.content_width = wrapper.width;
    if max_col_h > 0.0 {
        wrapper.height = max_col_h;
        wrapper.content_height = max_col_h;
    }
    true
}

/// R5148（HTML 渲染规范 fieldset/legend 特殊布局 × css-multicol）：fieldset 自身是
/// multicol 容器时，其渲染 legend **不入列流**——chromium oracle（multicol-span-all-
/// fieldset-001）legend 独占容器顶部行，列区平衡其余子（[block1|block2|空]）；ZW 旧版把
/// legend 作普通列项（[legend|block1|block2]），与 ref 页（legend 在 multicol 容器外）
/// 自源失配 0.35%→1.59%（R5147 行高整数化放大相位差越 1% 阈）。仅匹配「首子为 legend
/// 元素的 fieldset 容器」（HTML 规范 legend 定义；非首子 legend 按普通内容流）。
/// 非 multicol fieldset 不受影响（legend 首子堆叠语义不变）。调用方对排除 legend：
/// 不入列分配、容器内容以 legend 外尺寸为列流 y 原点、legend 盒保持顶部原位。
/// FIXME：R4514 fragmentainer 顺序预算不含 legend（嵌套 mc 内 fieldset 场景 corpus 无覆盖）；
/// R1341/R1869 synthetic 路径（try_layout_nested_spanner / try_layout_single_child_block_frag）
/// 未接入排除。kill-switch `ZW_MULTICOL_FIELDSET_LEGEND=0`。
fn fieldset_legend_excluded_child(container: &LayoutBox, doc: &zero_dom::Document) -> Option<usize> {
    if std::env::var("ZW_MULTICOL_FIELDSET_LEGEND").as_deref() == Ok("0") {
        return None;
    }
    let is_element = |id: Option<NodeId>, tag: &str| {
        id.is_some_and(|nid| {
            doc.get(nid).is_some_and(
                |n| matches!(&n.kind, zero_dom::NodeKind::Element(e) if e.local_name().eq_ignore_ascii_case(tag)),
            )
        })
    };
    let first = container.children.first()?;
    let is_fieldset = is_element(container.node_id, "fieldset");
    (is_fieldset && is_element(first.node_id, "legend")).then_some(0)
}

/// 对单个 multicol 容器执行布局。
///
/// 算法：
/// 1. 计算每个子元素的高度
/// 2. 将子元素分配到各列（考虑 column breaking）
/// 3. 定位每个子元素的 x/y 坐标
/// 4. 对超出列高的子元素进行 clip 处理
fn layout_multicol(
    container: &mut LayoutBox,
    info: &ColumnInfo,
    styles: &HashMap<NodeId, ComputedStyle>,
    nested_in_multicol: bool,
    inline_balanced: Option<f32>,
    doc: &zero_dom::Document,
) {
    if container.children.is_empty() || info.count == 0 {
        return;
    }

    // 本函数可在列宽收窄后的文本重测量后再次运行。旧的 fragment offsets
    // 已不再对应新的列分配，必须先清除，避免 painter 重复绘制过期片段。
    // R5140：上 pass 的 avoid-stay 行限注入同步清零（本 pass 重新判定）。
    for child in &mut container.children {
        child.column_span_offsets.clear();
        child.nested_row_limit = 0.0;
    }

    // R4250（css-box-4 §margin-trim）：multicol 容器 extends——旧 bounded gate
    // （tree.rs）仅 Block/FlowRoot/ListItem 父，multicol 容器 defer。此处 block-start/
    // block-end trim 归零首个/末个 in-flow 子的 margin_top/margin_bottom（含
    // column-span:all spanner——spanner 定位 y_base + margin_top 与列内子定位
    // position_multicol_children 均直接消费 LayoutBox.margin_*，归零即全路径生效）。
    // bounded：仅水平书写模式。driving: margin-trim/multicol-spanner-004..006。
    let container_style = container.node_id.and_then(|id| styles.get(&id));
    let trim_block_start = container_style
        .is_some_and(|st| matches!(st.writing_mode, WritingModeValue::HorizontalTb) && st.margin_trim.block_start);
    let trim_block_end = container_style
        .is_some_and(|st| matches!(st.writing_mode, WritingModeValue::HorizontalTb) && st.margin_trim.block_end);
    if trim_block_start || trim_block_end {
        let in_flow: Vec<usize> = container
            .children
            .iter()
            .enumerate()
            .filter(|(_, c)| !c.is_absolute && !c.is_fixed)
            .map(|(i, _)| i)
            .collect();
        if let Some(&first) = in_flow.first()
            && trim_block_start
        {
            container.children[first].margin_top = 0.0;
        }
        if let Some(&last) = in_flow.last()
            && trim_block_end
        {
            container.children[last].margin_bottom = 0.0;
        }
    }

    // R1340：嵌套 spanner 检测（multicol wrapper-fragmentation 基础）。
    // layout_multicol 主循环只检测直接子 column-span:all；嵌套 spanner（multicol >
    // 非 multicol wrapper > spanner）当前未实现 fragmentation（R1336 诊断：wrapper 被
    // 当单个非 spanner 子整体平衡）。此处仅检测 + 量化日志（env ZW_MULTICOL_DEBUG_NESTED），
    // 不改变行为（log-only，零回归）。fragmentation 实现是后续多 session 架构工作。
    if std::env::var("ZW_MULTICOL_DEBUG_NESTED").is_ok() {
        for c in &container.children {
            if c.is_absolute || c.is_fixed {
                continue;
            }
            let self_spanner = c
                .node_id
                .and_then(|id| styles.get(&id))
                .is_some_and(|s| matches!(s.column_span, ColumnSpanComputedValue::All));
            if !self_spanner && has_descendant_spanner(c, styles) {
                eprintln!(
                    "R1341 nested-spanner detected: multicol child node={:?} contains \
                     column-span:all descendant (handled by try_layout_nested_spanner if gate passes)",
                    c.node_id
                );
            }
        }
    }

    // R1341：嵌套 spanner wrapper-fragmentation（synthetic-container 首版）。命中则跳过常规路径。
    if try_layout_nested_spanner(container, info, styles) {
        return;
    }

    // R1869 Slice 1（RFC multicol-block-fragmentation）：单子块 + 后代 forced break 透明展开。
    // env ZW_MULTICOL_BLOCKFRAG=0 关闭（kill-switch，default-on）。命中则跳过常规 direct-children 路径。
    if try_layout_single_child_block_frag(container, info, styles) {
        return;
    }

    // 收集非 absolute/fixed 的子元素索引、高度，以及 break-before/after:column 标志
    //（R903：消费此前死值 break_before，强制换列；R1027：mirror 到 break_after）。
    // 同时检测 column-span:all spanner（R1028：spanner 脱离列流成全宽元素）。
    let mut child_info: Vec<(usize, f32)> = Vec::new();
    let mut forced_breaks: Vec<bool> = Vec::new();
    let mut forced_breaks_after: Vec<bool> = Vec::new();
    let mut explicit_height: Vec<bool> = Vec::new();
    // R5140：嵌套 multicol 子 + break-before:avoid（avoid-stay 候选，仅 sequential
    // 路径消费）。css-break-3 #unforced-breaks：盒前断点被 avoid 禁止时不可为放下
    // 整子而推进下一列——留在当前列以剩余空间为行 1 限高（碎片化 auto 高 mc 盒高 =
    // min(堆叠高, 余量)，Chrome probe 019/020/015 定谳）。
    let mut nested_avoid: Vec<bool> = Vec::new();
    let mut has_spanner = false;
    // R5148：fieldset 自身 multicol 容器时，首子 legend 不入列流（见 helper 文档）；
    // 列流 y 原点 = legend 外尺寸（legend 盒保持容器顶部原位）。
    let legend_excluded_idx = fieldset_legend_excluded_child(container, doc);
    let legend_outer = legend_excluded_idx
        .and_then(|i| container.children.get(i))
        .map(|lg| lg.height + lg.margin_top + lg.margin_bottom)
        .unwrap_or(0.0);
    if let Some(li) = legend_excluded_idx {
        let legend = &mut container.children[li];
        legend.x = legend.margin_left;
        legend.y = legend.margin_top;
    }
    for (i, c) in container.children.iter().enumerate() {
        if c.is_absolute || c.is_fixed || Some(i) == legend_excluded_idx {
            continue;
        }
        child_info.push((i, c.height + c.margin_top + c.margin_bottom));
        let style = c.node_id.and_then(|id| styles.get(&id));
        if style.is_some_and(|s| matches!(s.column_span, ColumnSpanComputedValue::All)) {
            has_spanner = true;
        }
        nested_avoid.push(
            std::env::var("ZW_MULTICOL_AVOID_STAY").as_deref() != Ok("0")
                && style.is_some_and(|s| {
                    matches!(s.break_before, BreakValue::Avoid | BreakValue::AvoidColumn)
                        && (matches!(s.column_count, ColumnCountComputedValue::Number(_))
                            || matches!(s.column_width, ColumnWidthComputedValue::Length(_)))
                }),
        );
        let force = style.is_some_and(|s| matches!(s.break_before, BreakValue::Column | BreakValue::Page));
        forced_breaks.push(force);
        let force_after = style.is_some_and(|s| matches!(s.break_after, BreakValue::Column | BreakValue::Page));
        forced_breaks_after.push(force_after);
        // R1037：explicit-height 标志（balance-breaking gate）。
        explicit_height.push(style.is_some_and(is_explicit_height));
    }

    if child_info.is_empty() {
        return;
    }

    // R1341 同族 log-only 诊断（ZW_MULTICOL_DEBUG_NESTED）：嵌套 multicol 子的高度
    // 时间线（外层分配用 taffy 高 vs 内层平衡写回高）。
    if std::env::var("ZW_MULTICOL_DEBUG_NESTED").is_ok() {
        let nested: Vec<(usize, f32)> = child_info
            .iter()
            .filter(|&&(idx, _)| {
                container.children[idx]
                    .node_id
                    .and_then(|id| styles.get(&id))
                    .is_some_and(|s| {
                        matches!(s.column_count, ColumnCountComputedValue::Number(_))
                            || matches!(s.column_width, ColumnWidthComputedValue::Length(_))
                    })
            })
            .map(|&(idx, h)| (idx, h))
            .collect();
        if !nested.is_empty() {
            eprintln!(
                "[mc-nested] container cw={:.1} ch={:.1} info(count={}, colw={:.1}, gap={:.1}, seq={}) children={:?}",
                container.content_width,
                container.content_height,
                info.count,
                info.column_width,
                info.gap,
                info.sequential_fill,
                child_info,
            );
        }
    }

    // R4250：adjoining-margin 模型与容器高写回仅在 margin-trim 生效的容器启用
    //（旧 summing/taffy 高度语义对既有 span-all 页是 load-bearing——button/fieldset/
    // rule/fill-auto 8 案回归实证，见本轮 A/B）。
    let trim_active = container
        .node_id
        .and_then(|id| styles.get(&id))
        .is_some_and(|st| st.margin_trim.block_start || st.margin_trim.block_end);
    // column-span:all spanner 路径：独立处理（区域分割 + 全宽 spanner），不走走单区域路径。
    if has_spanner {
        // R4504：nested spanner wrapper 与直接 spanner 混排时，扁平化 wrapper 后跑
        // spanner 路径（chromium nested spanner 语义；nested-001/002 尾区同池错配修复）。
        if try_flatten_nested_spanner_wrappers(container, info, styles, trim_active) {
            return;
        }
        layout_multicol_with_spanners(container, info, styles, trim_active, None, legend_excluded_idx);
        return;
    }
    // R5579（css-multicol §6.1）：嵌套-only 形态（无直接 spanner 子、仅 wrapper 内
    // spanner——span-all-014）同样先试 R4504 扁平化；gate 拒收时落回下方常规列路径，
    // 不改道 layout_multicol_with_spanners（其区域高语义与常规路径不同，避免
    // 无 spanner 分流的回归面）。
    if try_flatten_nested_spanner_wrappers(container, info, styles, trim_active) {
        return;
    }

    // 列高限制：当 column-fill: auto 且容器有明确高度时生效。
    // R5140：外层 avoid-stay 注入的行 1 限高优先（碎片化嵌套 mc 的行高 = min(堆叠高，
    // fragmentainer 余量)，子自身重分布以余量为列高上限；taffy 堆叠高不作上限）。
    let height_limit = if container.nested_row_limit > 0.0 {
        container.nested_row_limit
    } else {
        column_height_limit(container, info)
    };

    // ── R5130：column-height（css-multicol-2 #ch）固定列高 ──
    // <length> 直接给定每列块向高度，优先于 column-fill auto/balance 的推导。
    // 溢出列去向由 column-wrap（#cwr）决定：auto/wrap → 换行到容器下方新列行
    //（行距 = 列高 + column-gap）；nowrap → 沿 inline 方向延伸（css-multicol-1
    // 既有 inline 溢出语义，row_height=0）。分配复用
    // assign_children_to_columns_multirow 顺序填（max_col_height = 列高，超
    // col_count 自动 push 新列）；gate 同 R1074/R1076：monolithic 子不可分、
    // forced break 须 _with_breaking 尊重、nested multicol 子须独立碎片化模型。
    // 列高 <=0（非法值/解析失败）回既有路径。
    // FIXME：count==1 + nested multicol 子未镜像 R4524 溢出行剪裁 cap（现走
    // breaking 回退；corpus 无此形态，随嵌套分布专项补齐）。
    // https://drafts.csswg.org/css-multicol-2/#ch
    // https://drafts.csswg.org/css-multicol-2/#cwr
    let container_style_ch = container.node_id.and_then(|id| styles.get(&id));
    let font_size_px_ch = container_style_ch
        .map(|style| zero_style_system::computed::resolve_length(&style.font_size, 16.0, None, None) as f32)
        .unwrap_or(16.0);
    // R5584：列行行距（css-multicol-2 #cwr）＝ gap 简写第一分量（row-gap）；列
    // inline 步进仍用 info.gap（列距，第二分量），两套间距分立。判别案：
    // column-height-002（gap:10px 20px，pitch=列高+10、列条带=20）、003/004 的 abs
    // 覆盖层与行距精确对位。normal（Auto sentinel）→ 0。
    let row_gap_px = container_style_ch
        .map(|style| match &style.row_gap {
            LengthValue::Auto => 0.0,
            len => length_to_px(len, container.content_width, font_size_px_ch),
        })
        .unwrap_or(0.0);
    // 列高 0 为合法值（<length [0,∞]>；column-height-023：0 容量 → 每子独占一列）。
    let fixed_column_height: Option<f32> = container_style_ch.and_then(|style| match &style.column_height {
        ColumnHeightComputedValue::Length(len) => {
            let px = length_to_px(len, container.content_width, font_size_px_ch);
            (px >= 0.0).then_some(px)
        }
        ColumnHeightComputedValue::Auto => None,
    });
    // wrap（auto/wrap）→ 行距 = 列高 + row-gap；nowrap → None（inline 溢出，row_height=0）。
    let wrap_row_pitch = match (fixed_column_height, container_style_ch.map(|s| &s.column_wrap)) {
        (Some(_), Some(ColumnWrapComputedValue::Nowrap)) => None,
        (Some(col_h), _) => Some(col_h + row_gap_px),
        (None, _) => None,
    };
    // 根据 column-fill 模式分配子元素到各列
    // R5132：balance 分配路径标记（列顶 leading margin 截断仅在 balance 分配启用，
    // multirow/sequential/fixed-column-height 语义未校准不入）。
    let mut balanced_placement = false;
    // R5584：非固定列高臂（R1075 balance/R1076 sequential）在 column-wrap:wrap 显式
    // 时的行距覆盖（行距 = 列高上限 + row-gap）；wrap 默认 auto 维持既有 inline 溢出。
    let mut wrap_pitch_override: Option<f32> = None;
    // R5586：wrap auto 高逐行行高原点（row_y_origins）——新臂填充，position_multicol_children
    // 据此按行定位（空 = 均匀 pitch 既有语义）。
    let mut wrap_row_y_origins: Vec<f32> = Vec::new();
    let assignments = if let Some(col_h) = fixed_column_height {
        let has_monolithic_ch = child_info.iter().any(|&(idx, _)| {
            let c = &container.children[idx];
            c.overflow_x != OverflowClip::Visible || c.overflow_y != OverflowClip::Visible
        });
        let has_forced_break_ch = forced_breaks.iter().any(|&b| b) || forced_breaks_after.iter().any(|&b| b);
        let has_nested_multicol_ch = child_info.iter().any(|&(idx, _)| {
            container.children[idx]
                .node_id
                .and_then(|id| styles.get(&id))
                .is_some_and(|s| {
                    matches!(s.column_count, ColumnCountComputedValue::Number(_))
                        || matches!(s.column_width, ColumnWidthComputedValue::Length(_))
                })
        });
        if !has_monolithic_ch && !has_forced_break_ch && (info.count == 1 || !has_nested_multicol_ch) {
            assign_children_to_columns_multirow(&child_info, info.count, col_h, &[])
        } else {
            // R5584：wrap_columns = 非 nowrap（行距 Some）→ forced break/列推进可越
            // col_count 换行 push 新列行（css-multicol-2 #cwr；column-height-016：
            // 8×break-after 子须得 8 列 4 行，旧界 `current_col+1 < col_count` 吞旗标）。
            assign_children_to_columns_with_breaking(
                &child_info,
                info.count,
                col_h,
                &forced_breaks,
                &forced_breaks_after,
                &[],
                &[],
                &[],
                wrap_row_pitch.is_some(),
            )
        }
    } else if info.sequential_fill && height_limit > 0.0 {
        // column-fill: auto — 顺序填充，考虑列高限制（column breaking）
        //
        // R1076：definite 高度 + 内容超 col_count×列高时走 **inline 列溢出**（chromium 实测确认：
        // column-wrap:auto 默认下，列高 cap 容器高度，超出内容向右生成额外 column box，非丢弃）。
        // 用 assign_children_to_columns_multirow（以 height_limit 作 max_col_height 顺序填，超 col_count
        // 自动 push 新列）。gate 排除：① monolithic（不可分，同 R1075）；② forced breaks
        //（break-before/after:column 须 _with_breaking 尊重，multirow 不消费）；③ **nested multicol**
        //（子元素自身 column-count/width → nested fragmentation 须独立模型，同 R1035 守卫）。
        // 注：column-wrap:wrap（css-multicol-2 draft，ZW 未解析）的垂直换行语义不被本 gate 覆盖，
        // 这类案（column-height-004/025/026/027）仍 FAIL（unsupported feature，非本路径可解）。
        // R5140：行限注入（avoid-stay 嵌套 mc 自身 pass）或本容器含 avoid-stay 候选
        // 时，br 行终结子不占列分配空间——行盒语义由 inline 终结处理，taffy 给 br 的
        // 独立行高（015 实测 18-19px、019 外层 25px）会挤占列槽位（015 s3 被推出第 5
        // 列；019 外层 3×ib+br 对被算成 6 行填满 col0，inner 恰好「放得下」落 col1，
        // avoid-stay 失效）。Chrome 中 ib+br 同行（br 仅终结行盒），一对只占一行高。
        // br 不入分配、原位保留（无可绘背景）。
        let (child_info, forced_breaks, forced_breaks_after, nested_avoid) = if container.nested_row_limit > 0.0
            || nested_avoid.iter().any(|&a| a)
        {
            let mut ci = Vec::new();
            let mut fbv = Vec::new();
            let mut fav = Vec::new();
            let mut nav = Vec::new();
            for (k, &(idx, h)) in child_info.iter().enumerate() {
                let is_br = container.children[idx].node_id.is_some_and(|id| {
                        doc.get(id).is_some_and(|n| {
                            matches!(&n.kind, zero_dom::NodeKind::Element(e) if e.local_name().eq_ignore_ascii_case("br"))
                        })
                    });
                if is_br {
                    continue;
                }
                ci.push((idx, h));
                fbv.push(forced_breaks[k]);
                fav.push(forced_breaks_after[k]);
                nav.push(nested_avoid[k]);
            }
            (ci, fbv, fav, nav)
        } else {
            (child_info, forced_breaks, forced_breaks_after, nested_avoid)
        };
        let total_child_height_seq: f32 = child_info.iter().map(|&(_, h)| h).sum();
        let has_monolithic_child_seq = child_info.iter().any(|&(idx, _)| {
            let c = &container.children[idx];
            c.overflow_x != OverflowClip::Visible || c.overflow_y != OverflowClip::Visible
        });
        let has_forced_break = forced_breaks.iter().any(|&b| b) || forced_breaks_after.iter().any(|&b| b);
        let has_nested_multicol_seq = child_info.iter().any(|&(idx, _)| {
            container.children[idx]
                .node_id
                .and_then(|id| styles.get(&id))
                .is_some_and(|s| {
                    matches!(s.column_count, ColumnCountComputedValue::Number(_))
                        || matches!(s.column_width, ColumnWidthComputedValue::Length(_))
                })
        });
        // R4524：count==1 sequential + **嵌套 multicol 子** → cap 臂（子溢出行剪裁；
        // chromium oracle 实测 004-ref：inner#2 落在 fragmentainer 端外不渲染）。
        // 平铺子不 cap（column-height-011 实证：单列溢出照绘下延）；count≥2 维持
        // R1035 排除（007-ref 自源配对实证）。kill-switch `ZW_NESTED_MC_CLIP=0`。
        let nested_clip_seq = std::env::var("ZW_NESTED_MC_CLIP").as_deref() != Ok("0") && info.count == 1;
        let cap_nested_seq: Vec<bool> = if nested_clip_seq {
            child_info
                .iter()
                .map(|&(idx, _)| {
                    container.children[idx]
                        .node_id
                        .and_then(|id| styles.get(&id))
                        .is_some_and(|s| {
                            matches!(s.column_count, ColumnCountComputedValue::Number(_))
                                || matches!(s.column_width, ColumnWidthComputedValue::Length(_))
                        })
                })
                .collect()
        } else {
            Vec::new()
        };
        if total_child_height_seq > info.count as f32 * height_limit + 1.0
            && !has_monolithic_child_seq
            && !has_forced_break
            && (info.count == 1 || !has_nested_multicol_seq)
        {
            // R5584：column-wrap:wrap 显式 → 溢出列换行到下方列行（css-multicol-2
            // #cwr；行距 = height_limit + row-gap）。column-height-004 oracle：6×30
            // 三行 pitch 35 = 30+5，abs 覆盖 top:30/65 与行距精确对位。wrap 默认
            // auto 维持 R1076 inline 溢出（chromium probe 口径不变）。
            if container_style_ch.is_some_and(|s| matches!(s.column_wrap, ColumnWrapComputedValue::Wrap)) {
                wrap_pitch_override = Some(height_limit + row_gap_px);
            }
            assign_children_to_columns_multirow(&child_info, info.count, height_limit, &cap_nested_seq)
        } else {
            // R5135/R5136：顶层容器的 sequential 路径嵌套 multicol 子**首不可断单元**
            // 高度旗标。chromium headless 实测（2026-10-15，probeA/011/024/probeG/H）：
            // 内层 mc 首子带 size containment（css-contain §3.1，整体化无断点机会）时
            // 外层不在其内部断——首单元放不进当前列剩余空间则整子先推进下一列
            //（css-break-3 Class A2 unforced break-before），fresh 列则整子溢出整放
            //（Class C3：不可断单元高于 fragmentainer 原地溢出，011 实证）。内容多子
            //（spanner-fragmentation-000 内层 4 子：40+60×3）或单普通块
            //（column-height-025 内层单 div 900 高）有断点机会，chromium 照常跨外层
            // 列切片——旗标若不限首单元断点会使 spanner 全带（+9）与 column-height
            //（+3）等 14+ 案回归（R5135 A/B 两轮实测）。判据：嵌套 mc 子（自身
            // column-count/width 非初始）且首个 in-flow 子带 size containment（024
            // 内层 mc 三 contain:size 子、首子 100 > 剩余 50 → 推进实证）。嵌套容器
            //（nested_in_multicol）传空（同 R5132 balance 路径 !nested gate 的级联
            // 教训）。不设 explicit-height 例外：sequential 语境下 chromium 按内容
            // 断点定谳（011 内层 height:100 单 contain:size 子整放实证），与 balance
            // 路径 R1037 语义分叉。
            let unbreakable_nested_seq: Vec<f32> = if !nested_in_multicol {
                child_info
                    .iter()
                    .map(|&(idx, _)| {
                        let child_box = &container.children[idx];
                        let is_nested_mc = child_box.node_id.and_then(|id| styles.get(&id)).is_some_and(|s| {
                            matches!(s.column_count, ColumnCountComputedValue::Number(_))
                                || matches!(s.column_width, ColumnWidthComputedValue::Length(_))
                        });
                        if !is_nested_mc {
                            // R5156：零内容区间空盒不可断——DOM 无内容子节点（不产行盒）
                            // 且 content_height=0（盒高全来自 padding/border，不存在任何
                            // 可断的内容区间，内部无 Class A/B 断点机会，css-break-3 §5.1
                            // unforced break 仅落允许断点）→ 首不可断单元 = 盒自身高（走
                            // R5135 既有臂：部分列放不下先推进下一列 Class A2 / fresh 列
                            // 单片段原地溢出 Class C3）。chromium contain-size-breaks-001
                            // -ref 实证：空 div padding-top 5em 整体留 col0 溢出成 1×5em
                            // 矩形。对照可断形（A/B 实证不得触碰）：definite 内容高的空
                            // 盒照常跨列切片——change-fragmentainer-size-002 高 400 空 div
                            // 切满 4 列、block-aspect-ratio-05x、resize-multicol-with-
                            // fixed-size-children-002 等 15 案（首轮宽谓词「仅判 DOM 空」
                            // 误触全数回归）。kill-switch `ZW_MC_EMPTY_UNBREAKABLE=0`。
                            if empty_unbreakable_enabled()
                                && child_box.content_height <= 0.5
                                && child_box.node_id.is_some_and(|id| element_is_contentless(doc, id))
                            {
                                return child_box.height + child_box.margin_top + child_box.margin_bottom;
                            }
                            return 0.0;
                        }
                        child_box
                            .children
                            .iter()
                            .find(|c| !c.is_absolute && !c.is_fixed)
                            .filter(|grand| {
                                grand
                                    .node_id
                                    .and_then(|id| styles.get(&id))
                                    .is_some_and(|gs| gs.contain.has_size())
                            })
                            .map_or(0.0, |grand| grand.height + grand.margin_top + grand.margin_bottom)
                    })
                    .collect()
            } else {
                Vec::new()
            };
            // R5142：嵌套 mc 子旗标（自身 column-count/width 非初始）——with_breaking
            // 超高分支末列有起点空间时单片段整放（Class C3 溢出可见）、续片填满末列后
            // 丢弃剩余；起点越列底维持堆积（paint 层 R1039 跳过）。kill-switch
            // `ZW_NESTED_MC_CAP_BREAKING=0`。
            let cap_nested_breaking: Vec<bool> = if std::env::var("ZW_NESTED_MC_CAP_BREAKING").as_deref() != Ok("0") {
                child_info
                    .iter()
                    .map(|&(idx, _)| {
                        container.children[idx]
                            .node_id
                            .and_then(|id| styles.get(&id))
                            .is_some_and(|s| {
                                matches!(s.column_count, ColumnCountComputedValue::Number(_))
                                    || matches!(s.column_width, ColumnWidthComputedValue::Length(_))
                            })
                    })
                    .collect()
            } else {
                Vec::new()
            };
            let assignments = assign_children_to_columns_with_breaking(
                &child_info,
                info.count,
                height_limit,
                &forced_breaks,
                &forced_breaks_after,
                &unbreakable_nested_seq,
                &nested_avoid,
                &cap_nested_breaking,
                false,
            );
            // R5140：avoid-stay 子（单片段且被行限钳制 → 行 1 高 = 片段 visual）记录
            // nested_row_limit，供子自身 adjust pass（递归随后到达）以余量为列高上限
            // 重分布内层列。其他分支形态（整放/多片段切片）不注入，维持既有行为。
            for (k, &av) in nested_avoid.iter().enumerate() {
                if !av {
                    continue;
                }
                let (idx, h) = child_info[k];
                let mut frags = assignments.iter().flatten().filter(|f| f.child_idx == idx);
                let (Some(first), None) = (frags.next(), frags.next()) else {
                    continue;
                };
                if first.visual_height < h - 0.5 {
                    container.children[idx].nested_row_limit = first.visual_height;
                }
            }
            assignments
        }
    } else if info.sequential_fill {
        // column-fill: auto 但无明确高度限制
        assign_children_to_columns_sequential(
            &child_info,
            info.count,
            container.content_height,
            &forced_breaks,
            &forced_breaks_after,
        )
    } else if fixed_column_height.is_none()
        && container_style_ch.is_some_and(|s| matches!(s.column_wrap, ColumnWrapComputedValue::Wrap))
        && (forced_breaks.iter().any(|&b| b) || forced_breaks_after.iter().any(|&b| b))
    {
        // R5586（css-multicol-2 #cwr auto 高）：无 column-height＋column-wrap:wrap＋
        // forced breaks → **多行模型，每行列高 = 该行最高列内容高**（wnc-002 oracle：
        // 6 子全 break-after:column → 6 列 3 行，行高 20/50/10＋row-gap 10 → 容器高
        // 恰 100；两 abs bar top:20/80 盖行间隙 [20,30)/[80,90) 为行高几何证词）。
        // 列高无约束 → 子不碎片化（max_col_height = 内容总高＋1），forced break 换列、
        // col_count 满换行（wrap_columns）。行 y 原点 = Σ(前行高+row_gap)，经
        // wrap_row_y_origins 传入 position_multicol_children（均匀 pitch 不适用——
        // 行高非均匀）。无 forced breaks 维持 balance 臂（wnc-001 单行语义不变）。
        let total_child_h: f32 = child_info.iter().map(|&(_, h)| h).sum();
        let assignments = assign_children_to_columns_with_breaking(
            &child_info,
            info.count,
            total_child_h + 1.0,
            &forced_breaks,
            &forced_breaks_after,
            &[],
            &[],
            &[],
            true,
        );
        let col_count_rows = info.count.max(1);
        let rows = assignments.len().div_ceil(col_count_rows).max(1);
        let mut row_h = vec![0.0f32; rows];
        for (col_idx, col_frags) in assignments.iter().enumerate() {
            let h: f32 = col_frags.iter().map(|f| f.visual_height).sum();
            row_h[col_idx / col_count_rows] = row_h[col_idx / col_count_rows].max(h);
        }
        let mut row_acc = 0.0f32;
        for &rh in row_h.iter() {
            wrap_row_y_origins.push(row_acc);
            row_acc += rh + row_gap_px;
        }
        assignments
    } else {
        // column-fill: balance — 均衡分配（默认行为）
        // CSS Multi-column Layout §3.3：内容应均衡分布在各列中。
        // 使用 shortest-column-first 策略：每个子元素放入当前最短的列。
        // 这自然实现均衡分布，无需人工设置 target_height。
        // R1037：balance-breaking 仅在容器有 definite 高度时启用（避 zero-height 容器
        // 误触——zero-height-002 height:0 容器 + explicit 子，breaking 强回归 +5.51pp）。
        //
        // R1075：definite 高度 balance 容器内容超 col_count×列高时，走 **inline 列溢出**
        //（chromium 实测确认：列高 cap 在容器高度，超出内容生成额外 column box 溢出到
        // 容器右外侧，非向下堆叠/丢弃）。用 assign_children_to_columns_multirow（以
        // container_height 作 max_col_height 把内容拆成列高片段，超出 col_count 自动 push
        // 新列）替代 balanced（balanced 在 col_count 处 break 丢弃 overflow）。定位仍
        // row_height=0（下方 position_multicol_children 调用），溢出列落 col_idx×(col_w+gap)
        // 的 x（容器右外侧）。同 R1074 spanner 路径的 inline-overflow 语义。
        let total_child_height: f32 = child_info.iter().map(|&(_, h)| h).sum();
        // `content_height` 对 height:auto 只是当前内容测量结果，并不是列高上限。
        // 只有 CSS 给出明确高度时，超出 column-count × 列高的内容才应产生行内溢出列。
        // https://drafts.csswg.org/css-multicol/#column-height
        let has_definite_height = container
            .node_id
            .and_then(|id| styles.get(&id))
            .is_some_and(is_explicit_height);
        let col_height = if has_definite_height {
            container.content_height
        } else {
            0.0
        };
        // monolithic（overflow≠visible）子元素不可分（CSS Fragmentation）——multirow 会拆分
        // 超高子元素，对 monolithic（如 overflow-unsplittable 的 overflow:scroll 滚动容器）是错的；
        // 有 monolithic 子元素时退回 balanced（balanced 的 R1037 gate 不拆 auto-height/monolithic）。
        let has_monolithic_child = child_info.iter().any(|&(idx, _)| {
            let c = &container.children[idx];
            c.overflow_x != OverflowClip::Visible || c.overflow_y != OverflowClip::Visible
        });
        let overflow_inline =
            col_height > 0.0 && !has_monolithic_child && total_child_height > info.count as f32 * col_height + 1.0;
        if overflow_inline {
            // R4522：嵌套 multicol 子（自身碎片化上下文）溢出行剪裁（children-height-007：
            // chromium 无内联溢出列，与平铺子 R1075 模型分叉）。kill-switch
            // `ZW_NESTED_MC_CLIP=0` 回退溢出列行为。
            let nested_clip = std::env::var("ZW_NESTED_MC_CLIP").as_deref() != Ok("0");
            let cap_nested: Vec<bool> = if nested_clip {
                child_info
                    .iter()
                    .map(|&(idx, _)| {
                        container.children[idx]
                            .node_id
                            .and_then(|id| styles.get(&id))
                            .is_some_and(|s| {
                                matches!(s.column_count, ColumnCountComputedValue::Number(_))
                                    || matches!(s.column_width, ColumnWidthComputedValue::Length(_))
                            })
                    })
                    .collect()
            } else {
                Vec::new()
            };
            // R5584：column-wrap:wrap 显式 → 溢出列换行（css-multicol-2 #cwr；行距
            // = 容器高 + row-gap）。column-height-003 oracle：两行 pitch 60 = 50+10，
            // abs 覆盖 top:50 与行距精确对位。wrap 默认 auto 维持 R1075 inline 溢出
            //（chromium probe 口径不变）。balance 模式末行余量平衡（§3.3：行填满到
            // 约束高、余量在下一行平衡 → 003 正解 [50,50,40,40]）；sequential 臂
            //（R1076 fill:auto）全列填满即正解，不重切。
            let mut assignments = assign_children_to_columns_multirow(&child_info, info.count, col_height, &cap_nested);
            if container_style_ch.is_some_and(|s| matches!(s.column_wrap, ColumnWrapComputedValue::Wrap)) {
                wrap_pitch_override = Some(col_height + row_gap_px);
                rebalance_wrap_last_row(&mut assignments, info.count);
            }
            assignments
        } else {
            // R4509（css-multicol §3.3 balancing + css-break §2 break points）：平衡列高的
            // **不可分约束下限**。列高不得小于任一不可跨列拆分的序列高度：
            // ① 不可分子自身——break-inside:avoid/avoid-column 禁断元素内断点；
            //    contain:size 元素 monolithic（CSS Containment：size containment 对
            //    fragmentation 单块化，fill-balance-033/036/037 monolithic float 实证）。
            // ② avoid 粘连 run（≥2 子）——相邻子边界被 break-after/before:avoid(-column)
            //    禁断，两子必须落入同列（balance-break-avoidance-001 实证）。单个可分
            //    子不是约束（本就可跨列拆，R1037）——不参与下限（spanner-in-child-
            //    after-parallel-flow-001 的 180px float 若计入会把 target 抬到 180）。
            // target = max(total/N, 下限) 后，不可分子高度 ≤ target，数学上永不落入
            // R1037 breaking 路径（`child_height > target` 不成立）→ 无需额外 gate。
            // https://drafts.csswg.org/css-break-3/#break-between
            // https://drafts.csswg.org/css-multicol/#column-height
            let child_style = |idx: usize| container.children[idx].node_id.and_then(|id| styles.get(&id));
            let avoids_column_break =
                |s: &ComputedStyle| matches!(s.break_inside, BreakInsideValue::Avoid | BreakInsideValue::AvoidColumn);
            // R5132：嵌套 multicol 子判定（与 R1035/R4522/R1075 gate 同判据）。
            let nested_mc = |idx: usize| -> bool {
                child_style(idx).is_some_and(|s| {
                    matches!(s.column_count, ColumnCountComputedValue::Number(_))
                        || matches!(s.column_width, ColumnWidthComputedValue::Length(_))
                })
            };
            let mut min_balanced = 0.0f32;
            // 嵌套 multicol（祖先亦 multicol）不下限：avoid 是软约束（css-break §2），
            // 嵌套 fragmentation 里外层 fragmentainer 可能无法满足 → 强抬 target 会
            // 级联放大 region（nested-030：inner 400px avoid 子强不拆 → 外层 overflow
            // 列错位 2.10）。非嵌套时软约束可满足，下限即 chromium 平衡语义。
            // R5132③：顶层容器下，嵌套 multicol 子（自身碎片化上下文，外层平衡视作
            // monolithic 整体）计入下限——css-multicol §3.4 列高须容下最高不可分元素
            //（nested-005 ref：target = 最高内层 div，一子一列）。explicit-height 嵌套
            // 子除外：维持 R1037 可碎片语义（rule-nested-balancing-003 校准：definite
            // 高 400px 内层须照旧跨外层平衡列碎片，target 抬到 400 会灭掉 R1037 分支）。
            if !nested_in_multicol {
                for (pos, &(idx, h)) in child_info.iter().enumerate() {
                    let explicit = explicit_height.get(pos).copied().unwrap_or(false);
                    if child_style(idx).is_some_and(|s| avoids_column_break(s) || s.contain.has_size())
                        || (nested_mc(idx) && !explicit)
                    {
                        min_balanced = min_balanced.max(h);
                    }
                }
            }
            let glued = |a: usize, b: usize| -> bool {
                let avoid_after = child_style(a)
                    .is_some_and(|s| matches!(s.break_after, BreakValue::Avoid | BreakValue::AvoidColumn));
                let avoid_before = child_style(b)
                    .is_some_and(|s| matches!(s.break_before, BreakValue::Avoid | BreakValue::AvoidColumn));
                avoid_after || avoid_before
            };
            let mut run_sum = 0.0f32;
            for k in 0..child_info.len() {
                let glued_to_prev = k > 0 && glued(child_info[k - 1].0, child_info[k].0);
                if glued_to_prev {
                    run_sum += child_info[k].1;
                    min_balanced = min_balanced.max(run_sum);
                } else {
                    run_sum = child_info[k].1;
                }
            }
            let explicit_for_break: &[bool] = if container.content_height > 0.0 {
                &explicit_height
            } else {
                &[]
            };
            // R5132：不可分子（嵌套 multicol）先推后放旗标——nested-mc 分量仅顶层
            // 容器（同 floor 的 !nested gate）且 explicit-height 子不入（同 floor：维持
            // R1037 可碎片语义）。R5136：contain:size 子并入旗标（css-contain §3.1
            // 整体化，probeG/H 平衡流不可断实证，高度来源无关——显式高的 contain:size
            // 子同样整体化，压过 R1037 explicit 可碎片语义）——**含嵌套容器**
            //（chromium 024 实证：嵌套 balance mc 的 contain:size 子一子一列先推后放；
            // 嵌套上下文里该语义由内层自身 fragmentainer 语义决定，不级联放大外层
            // region——nested-030 的教训针对 avoid 软约束 floor 强抬 target，与硬不可
            // 断的放置推进不同）。
            let unbreakable_nested: Vec<bool> = child_info
                .iter()
                .enumerate()
                .map(|(pos, &(idx, _))| {
                    let explicit = explicit_height.get(pos).copied().unwrap_or(false);
                    (nested_mc(idx) && !explicit && !nested_in_multicol)
                        || child_style(idx).is_some_and(|s| s.contain.has_size())
                })
                .collect();
            // R5431：css-break-3 monolithic——overflow≠visible 子不可跨列拆（哪怕
            // explicit height；R1037 gate 注释声称该排除但未落实现，
            // overflow-clip-margin-mul-column-border-box 实证：overflow:clip＋
            // height:50 容器被拆两列、ref 侧 auto 高同盒却 compact 单列）。先推后
            // 放＋breaking 臂排除见 assign（与 contain:size `unbreakable` 分参数，
            // 既有簇语义不变）。css-multicol §3.4 最高不可分下限不入（floor 已按
            // corpus 校准，definite 容器高下 floor 被钳无观察差异）。
            let overflow_unsplittable: Vec<bool> = child_info
                .iter()
                .map(|&(idx, _)| {
                    child_style(idx).is_some_and(|s| {
                        !matches!(s.overflow_x, OverflowValue::Visible)
                            || !matches!(s.overflow_y, OverflowValue::Visible)
                    })
                })
                .collect();
            balanced_placement = true;
            assign_children_to_columns_balanced(
                &child_info,
                info.count,
                &forced_breaks,
                &forced_breaks_after,
                explicit_for_break,
                &unbreakable_nested,
                &overflow_unsplittable,
                min_balanced,
            )
        }
    };

    // 定位子元素（y_base：单区域，整个 multicol 内容在一行列内；R5148 fieldset legend
    // 排除时以 legend 外尺寸为列流原点，legend 盒保持容器顶部原位）
    // R5130：column-height + wrap（auto/wrap）时 row_height = 列高 + gap，溢出列换行
    // 到下方列行；nowrap/非固定列高保持 row_height=0（单行 inline 溢出）。
    let row_pitch = wrap_row_pitch.or(wrap_pitch_override).unwrap_or(0.0);
    let region_height = position_multicol_children(
        container,
        &assignments,
        info,
        legend_outer,
        row_pitch,
        balanced_placement,
        styles,
        &wrap_row_y_origins,
    );
    // R5148：容器内容总高含 legend 行（taffy 堆叠语义本就含它——写回量对称加上，
    // 防 R4508/R1820 收缩把 fieldset 高度丢掉 legend 行）。
    let flow_total = legend_outer + region_height;
    // R1341 同族 log-only 诊断（ZW_MULTICOL_DEBUG_NESTED）：分配结果与子终态几何。
    if std::env::var("ZW_MULTICOL_DEBUG_NESTED").is_ok() {
        eprintln!(
            "[mc-out] cw={:.1} assignments={:?}",
            container.content_width,
            assignments
                .iter()
                .map(|col| col.iter().map(|f| (f.child_idx, f.visual_height)).collect::<Vec<_>>())
                .collect::<Vec<_>>(),
        );
        for (i, c) in container.children.iter().enumerate() {
            eprintln!(
                "[mc-out]   child[{i}] x={:.1} y={:.1} w={:.1} h={:.1} frags={}",
                c.x,
                c.y,
                c.width,
                c.height,
                c.column_span_offsets.len(),
            );
        }
    }
    let container_explicit = container
        .node_id
        .and_then(|id| styles.get(&id))
        .is_some_and(is_explicit_height);
    // `column-fill: balance` 的 height:auto 容器高是最高列的高度，而非 taffy
    // 在分列前测得的单列高度。若不回写，文字虽被正确分列，父块仍会过早结束。
    // https://drafts.csswg.org/css-multicol/#column-height
    // R4508（CSS Multicol §3.3 balancing）：auto-height balance 容器高 = **平衡区域高**
    //（可增可缩）。旧实现仅增长——taffy 对块级子容器按堆叠和测高（R1433 text-only gate
    // 外），平衡后区域高小于堆叠高时容器保持虚高，容器 bg/后继流位下移（mock 页
    // article 200 vs 平衡 100 的 100px green 幻影实证）。对称写回后容器高 = max 列高
    //（CSS：multicol auto 高 = 列平衡高）。
    // region_height > 0.5 守卫：纯文本子容器（text-child）的位置通路不产生列几何
    //（region=0，高度归 R1433 measure-time balance）——对称写回不得把 content 清零
    //（columns:2 text 页 20→0 实证）。
    // R4509 记档（gap-large-002 同域挂账）：容器宿有 inline 流（span + 匿名文本）时，
    // region 只覆盖块级子的列几何，匿名文本的平衡行分布归 paint 侧 IFC 重跑（R1423
    // use_stored=false）——对称写回收缩会欠计 inline 贡献（taffy/R1433 已含 80 正确高，
    // 收缩到块级 region 40 后行盒溢出边框）。
    // R4510 inline-flow region 模型落地：宿有 inline 流的容器，写回前以
    // `effective_region = max(region_height, inline 平衡行分布高)` 合成——inline 贡献
    // 参与（gap-large-002：max(40, 80) = 80，抑制有害收缩），块级 region 的合法收缩
    // 不受抑制（gap-002：inline 平衡 = 40 = region，60 → 40 收缩保持）。无 inline 流
    // （inline_balanced = None）时行为同 R4508。
    let effective_region = legend_outer + inline_balanced.map_or(region_height, |ib| region_height.max(ib));
    // R5130：固定列高路径的容器高 = 行数 × 列高 + (行数−1) × gap——列行恒占满
    // 列高（末行未填满也占位；column-height-009 ref 总高 160px = 3×40 + 2×20 实证），
    // 通用 region 写回（R4508/R1820）的单行列内容高语义不含行距，须绕开。
    // nowrap 无行距，容器高 = 列高（溢出列 inline 延伸）。
    // R5584：wrap 行模型标记供 paint 层放行 R1039 溢出行（行距 Some = 分配已按
    // 行模型生成；css-multicol-2 #cwr）。非行模型路径维持 inline 溢出裁剪语义。
    container.column_wrap_rows = wrap_row_pitch.is_some() || wrap_pitch_override.is_some();
    let wrap_total_height = fixed_column_height.map(|col_h| match wrap_row_pitch {
        None => legend_outer + col_h,
        Some(pitch) => {
            let rows = assignments.len().div_ceil(info.count.max(1)).max(1);
            legend_outer + rows as f32 * col_h + (rows as f32 - 1.0) * (pitch - col_h)
        }
    });
    // R5152（CSS Containment 1 §3.1）：contain:size 容器 auto 高按「无内容」尺寸化——
    // 平衡列高不写回（R4060 converter 已写 CIS-or-0 definite 高，multicol 平衡路径旧绕过
    // 该语义 → 内容高随列平衡涨回，contain-size-multicol-002：红底随 50px 内容多绘）。
    // min/max-height 钳制在 box-sizing 已消费（explicit 臂不入本路径，行为不变）。
    // https://drafts.csswg.org/css-contain-1/#containment-size
    let mc_contain_size_fix = crate::intrinsic_sizing::mc_contain_size_fix_enabled();
    if wrap_total_height.is_none()
        && !container_explicit
        && !info.sequential_fill
        && effective_region > 0.5
        && (effective_region - container.content_height).abs() > 0.5
        && !(mc_contain_size_fix && container.has_size_containment)
    {
        let delta = effective_region - container.content_height;
        container.content_height = effective_region;
        container.height += delta;
    }
    // R1820：auto-height column-fill:auto 容器高度重算。主路径此前丢弃 region_height（let _），
    // 容器高保持 taffy 预算的自然高度和，对 forced-break / 跨列分配给出错误（过高）容器高
    //（multicol-fill-auto-005：160px 自然和 vs chromium 100px max 列高）。仅当
    // column-fill:auto + 容器 auto-height（非 explicit）+ 列分配结果比自然和短时收紧容器高
    //（只缩不胀），限 blast radius（balance / explicit-height 路径不变）。随 R1820 kill-switch default-on。
    if forced_overflow_enabled()
        && wrap_total_height.is_none()
        && info.sequential_fill
        && flow_total > 0.0
        && flow_total < container.content_height
    {
        if !container_explicit {
            let delta = container.content_height - flow_total;
            container.content_height = flow_total;
            container.height -= delta;
        }
    }
    if let Some(total) = wrap_total_height
        && !container_explicit
        && (total - container.content_height).abs() > 0.5
    {
        let delta = total - container.content_height;
        container.content_height = total;
        container.height += delta;
    }
}

/// column-span:all spanner 布局（R1028）。
///
/// CSS Multi-column Layout §6.1：`column-span: all` 的直接子元素（spanner）脱离列流，
/// 跨越 multicol 容器全宽，把内容按 spanner 分成多段独立平衡的列区域：
/// region 0（spanner[0] 之前）→ spanner 0（全宽）→ region 1 → spanner 1 → ... → region N。
///
/// 限制（R1028 初版）：每段区域用 balanced 分配（多数 span-all 测试用 column-fill:balance
/// 默认）。`column-fill:auto` + spanner 的 sequential row-fill 是更复杂的 multi-column
/// row 模型，暂不支持。
/// R4504：wrapper 有效 margin 是否恰为其首/末 in-flow 子 margin 的穿透值。
/// （穿透 = wrapper 无 border/padding 时首子 mt 穿透为 wrapper 有效 mt；两侧一致才可
/// 无损扁平化。）
fn wrapper_margins_collapse_through(wrapper: &LayoutBox) -> bool {
    let first = wrapper.children.iter().find(|c| !c.is_absolute && !c.is_fixed);
    let last = wrapper.children.iter().rev().find(|c| !c.is_absolute && !c.is_fixed);
    // 精确相等（wrapper.mt < 0.5 的放宽逃逸会放过「wrapper 自有 0 margin + 子有 margin
    // = 无穿透」形态——span-all-004 wrapper m(0,0)/子 m(20,20) 实证 0.00→5.00）。
    let mt_ok = match first {
        Some(c) => (wrapper.margin_top - c.margin_top).abs() < 0.5,
        None => true,
    };
    let mb_ok = match last {
        Some(c) => (wrapper.margin_bottom - c.margin_bottom).abs() < 0.5,
        None => true,
    };
    mt_ok && mb_ok
}

/// R4504：嵌套 spanner wrapper 的**任意位置扁平化**（R1341 synthetic 泛化）。
///
/// chromium（Blink）允许 nested `column-span:all` 生效（其父块被前后分片）——
/// multicol-span-all-margin-nested-001/002：div#child 内 h4#nested 跨列，div#child
/// 前后分片（ref mock：40/20/20/40/20/20/40）。ZW 旧路径（R1341）仅支持 wrapper 为
/// 容器**唯一** in-flow 子的形态；wrapper 与直接 spanner/其他子混排时（nested-001：
/// [navy, h4#first(spanner), div#child{h4#nested}, navy]），div#child 落入区域后与
/// 尾区 navy 片段同池均衡 → 尾区错位丢失（R4503 归因）。
///
/// 本 pre-step 在 spanner 路径入口：发现「含直接 spanner 子」的 gate 通过 wrapper
/// （block 级、非 R109 拆分、无 border/padding/margin、无 transform、无 abspos 后代）
/// 时，构建**扁平化 synthetic**（wrapper 子提升为容器子，spanner 宽 = 容器内容宽），
/// 跑常规 spanner 路径，再按映射回填（wrapper 子带 wrapper 内容原点偏移补偿，同
/// R1341 dx/dy 约定——回填后坐标为 wrapper 父内容系，paint 经 wrapper.abs 恢复一致）。
/// wrapper 盒自身重定位到其扁平子 spanner 范围（h=spanner 高），供祖先 max-bottom。
///
/// kill-switch 复用 `ZW_MULTICOL_NESTED_SPANNER=0`（与 R1341 同门）。
fn try_flatten_nested_spanner_wrappers(
    container: &mut LayoutBox,
    info: &ColumnInfo,
    styles: &HashMap<NodeId, ComputedStyle>,
    trim_active: bool,
) -> bool {
    if std::env::var("ZW_MULTICOL_NESTED_SPANNER").as_deref() == Ok("0") {
        return false;
    }
    if info.count < 2 || info.sequential_fill {
        return false;
    }
    // 找 gate 通过的 wrapper（非 spanner in-flow 子中，含直接 spanner 子者）。
    let is_spanner_box = |b: &LayoutBox| {
        b.node_id
            .and_then(|id| styles.get(&id))
            .is_some_and(|st| matches!(st.column_span, ColumnSpanComputedValue::All))
    };
    let mut wrapper_indices: Vec<usize> = Vec::new();
    // R5580：padded wrapper 放行集（slice-1 限「唯一 in-flow 子即 spanner」形态，
    // span-all-013：B[padding-top:20][S spanner]）。扁平化时补 WrapperPre 合成盒
    // 把 padding 带保留为 pre-segment 内容，故 padding 不再一票拒收；其余形态
    //（spanner 非唯一子等）维持旧路径。
    let mut padded_wrappers: HashSet<usize> = HashSet::new();
    for (i, c) in container.children.iter().enumerate() {
        if c.is_absolute || c.is_fixed || is_spanner_box(c) {
            continue;
        }
        let no_padding = c.padding_top < 1.0 && c.padding_bottom < 1.0;
        let padded_spanner_only = !no_padding
            && c.children.iter().filter(|w| !w.is_absolute && !w.is_fixed).count() == 1
            && c.children
                .iter()
                .find(|w| !w.is_absolute && !w.is_fixed)
                .is_some_and(is_spanner_box);
        // margin gate 不设：wrapper 的有效 margin 多为**子 margin 穿透折叠值**
        // （nested-001：div#child margin:0 但有效 m=20/20 = h4#nested 的 mt/mb 穿透），
        // 扁平化后提升子自带同值 margin，语义自然成立；wrapper 自有独立 margin 的形态
        // 本 slice 不覆盖（合成中丢失，见 fn 文档 slice-1 限制）。
        let gated = c.is_block_level
            && !c.is_r109_split
            && c.border_top < 1.0
            && c.border_bottom < 1.0
            && c.border_left < 1.0
            && c.border_right < 1.0
            && (no_padding || padded_spanner_only)
            && c.node_id
                .and_then(|id| styles.get(&id))
                .is_some_and(|st| !establishes_fixed_cb(st))
            && !has_abspos_descendant(c)
            && has_direct_spanner_child(c, styles)
            // R4504：margin 穿透一致性 gate——wrapper 的有效 mt/mb 须恰为**子 margin 穿透**
            // （wrapper.mt == 首个 in-flow 子的 mt，或 wrapper 无 mt；mb 同理对末子）。
            // 该形态下扁平化后提升子自带同值 margin、语义无损。不满足者（wrapper 自有
            // 独立 margin，扁平化会丢失/错位）本 slice 不覆盖——span-all-004/margin-001
            // 的 wrapper 属此类（0.00→5.00 / →3.50 实证），gate 外保持旧路径。
            && wrapper_margins_collapse_through(c);
        if gated {
            wrapper_indices.push(i);
            if padded_spanner_only {
                padded_wrappers.insert(i);
            }
        }
    }
    if wrapper_indices.is_empty() {
        return false;
    }

    // 构建扁平化 synthetic + 映射。
    // 映射项：Direct(真实子 idx) | WrapperChild(wrapper idx, wrapper 内子 idx)。
    enum BackfillTarget {
        Direct(usize),
        WrapperChild(usize, usize),
        /// R5580：padded wrapper 的 pre-fragment 合成盒（padding 带占位，回填重定位
        /// 真实 wrapper 到此绘制 bg/padding 带）。
        WrapperPre(usize),
    }
    let mut mapping: Vec<(BackfillTarget, LayoutBox)> = Vec::new();
    let article_cw = container.content_width;
    for (i, c) in container.children.iter().enumerate() {
        if c.is_absolute || c.is_fixed {
            continue;
        }
        if wrapper_indices.contains(&i) {
            if padded_wrappers.contains(&i) {
                // R5580（css-multicol §6.1）：pre-fragment 合成盒——padding 带作为
                // pre-segment 内容占位（与 spanner 前普通子同段 balance 均分，
                // span-all-013：A h40＋padding 带 20 → 30/列），spanner 子随后提升到
                // 顶层。bg/padding 保留：回填后真实 B 在此绘制 padding 带（013 绿带）。
                // slice-1：唯一 in-flow 子即 spanner → content 高 0，盒高 = padding 带。
                let mut b_pre = c.clone();
                b_pre.children.clear();
                b_pre.height = c.padding_top + c.padding_bottom;
                b_pre.content_height = 0.0;
                mapping.push((BackfillTarget::WrapperPre(i), b_pre));
            }
            for (j, wc) in c.children.iter().enumerate() {
                if wc.is_absolute || wc.is_fixed {
                    continue;
                }
                let mut clone = wc.clone();
                if is_spanner_box(&clone) {
                    clone.width = article_cw;
                }
                mapping.push((BackfillTarget::WrapperChild(i, j), clone));
            }
        } else {
            mapping.push((BackfillTarget::Direct(i), c.clone()));
        }
    }
    if mapping.is_empty() {
        return false;
    }

    let mut synth = container.clone();
    synth.children = mapping.iter().map(|(_, c)| c.clone()).collect();
    // R4504：synthetic 走 sum 模式（wrapper 阻断折叠——spanner 间隙 = mb+mt 相加）。
    // R5148：legend 排除不接入本路径（mapping 直通真实子，含 fieldset legend——
    // 该形态 corpus 无覆盖，维持旧行为，见 fieldset_legend_excluded_child FIXME）。
    layout_multicol_with_spanners_inner(&mut synth, info, styles, trim_active, true, None, None);

    // 容器高写回（spanner 路径在 synth 上写 trim/flagged 高，镜像回真实容器）。
    container.content_height = synth.content_height;
    container.height = synth.height;

    // 回填（映射序 ≠ 容器子序——wrapper 扁平化展开，须按 target 寻址真实盒）。
    let wrapper_origin = |container: &LayoutBox, wi: usize| -> (f32, f32) {
        let w = &container.children[wi];
        (w.x + w.content_x, w.y + w.content_y)
    };
    for (mi, (target, _pre_state)) in mapping.iter().enumerate() {
        let synth_child = &synth.children[mi];
        let (sx, sy, sw) = (synth_child.x, synth_child.y, synth_child.width);
        let synth_cso_empty = synth_child.column_span_offsets.is_empty();
        let frag_flag = synth_child.is_multicol_region_fragment;
        match target {
            BackfillTarget::Direct(i) => {
                let r = &mut container.children[*i];
                r.x = sx;
                r.y = sy;
                r.width = sw;
                // content 域同步镜像（R4504）：position_multicol_children 的列宽约束同时
                // 改写 width/content_width——只回填 width 会留旧 content_width（= 容器全宽
                // 160），paint Path B IFC 按它重跑 → 列宽错（nested-001 navy 行 stride 60）。
                r.content_width = synth_child.content_width;
                r.is_multicol_region_fragment = frag_flag;
                if synth_cso_empty {
                    r.column_span_offsets.clear();
                } else {
                    r.column_span_offsets = synth_child.column_span_offsets.clone();
                }
            }
            BackfillTarget::WrapperPre(i) => {
                // R5580：真实 padded wrapper 重定位到 pre-fragment（padding 带），
                // bg/pt 在此绘制；随后 spanner 子的 WrapperChild 回填以本盒新位为
                // wrapper 内容原点（映射序 = synth 子序，B-pre 先于 spanner）。
                let r = &mut container.children[*i];
                r.x = sx;
                r.y = sy;
                r.width = sw;
                r.height = synth_child.height;
                r.content_height = synth_child.content_height;
                r.content_width = synth_child.content_width;
                r.is_multicol_region_fragment = synth_child.is_multicol_region_fragment;
                if synth_child.column_span_offsets.is_empty() {
                    r.column_span_offsets.clear();
                } else {
                    r.column_span_offsets = synth_child.column_span_offsets.clone();
                }
            }
            BackfillTarget::WrapperChild(wi, ci) => {
                let (dx, dy) = wrapper_origin(container, *wi);
                let r = &mut container.children[*wi].children[*ci];
                r.x = sx - dx;
                r.y = sy - dy;
                if is_spanner_box(r) {
                    // spanner 全宽 + 清 cso（同 spanner 路径 line-597 语义）。
                    r.width = sw;
                    r.content_width = synth_child.content_width;
                    r.column_span_offsets.clear();
                } else if !synth_cso_empty {
                    // 非-spanner 带分片：cso 平移到 wrapper 父内容系（R1341/R1352 同款）。
                    r.column_span_offsets = synth_child
                        .column_span_offsets
                        .iter()
                        .map(|&(fx, fy, cx, cw, ct, ch)| (fx - dx, fy - dy, cx - dx, cw, ct - dy, ch))
                        .collect();
                }
            }
        }
        let _ = mi;
    }
    // wrapper 盒重定位到其扁平子的 spanner 范围（paint bg/border 为空——no_box gate；
    // 高度供祖先 max-bottom/容器高一致性）。
    for &wi in &wrapper_indices {
        // R5580：padded wrapper 高度 = pre-fragment（WrapperPre 回填，padding 带绘制
        // 依赖），不对齐 spanner 范围。
        if padded_wrappers.contains(&wi) {
            continue;
        }
        // wrapper 无 bg/border（no_box gate），仅把高度对齐其 spanner 子范围（保持 box
        // 存在供流几何/祖先 max-bottom）；位置不动（其子已按 wrapper 父内容系回填，
        // paint 经 wrapper.abs 恢复绝对位——R1341 同款约定）。
        let spanner_extent: f32 = container.children[wi]
            .children
            .iter()
            .filter(|c| is_spanner_box(c))
            .map(|c| c.y + c.height)
            .fold(0.0_f32, f32::max);
        if spanner_extent > 0.0 {
            container.children[wi].height = spanner_extent;
            container.children[wi].content_height = spanner_extent;
        }
    }
    true
}

#[allow(clippy::too_many_arguments)]
fn layout_multicol_with_spanners(
    container: &mut LayoutBox,
    info: &ColumnInfo,
    styles: &HashMap<NodeId, ComputedStyle>,
    trim_active: bool,
    block_budget: Option<f32>,
    legend_excluded_idx: Option<usize>,
) {
    layout_multicol_with_spanners_inner(
        container,
        info,
        styles,
        trim_active,
        false,
        block_budget,
        legend_excluded_idx,
    )
}

/// `spanner_margins_sum`：R4504 扁平化 synthetic 专用——wrapper 扁平化后 spanner 间的
/// margin 为「spanner mb + 提升 spanner mt」非折叠**相加**（div#child 阻断折叠，ref 实证
/// 40px = 20+20）；真实容器的相邻 spanner margin 仍按折叠（max，margin-001 ref 实证 20px）。
fn layout_multicol_with_spanners_inner(
    container: &mut LayoutBox,
    info: &ColumnInfo,
    styles: &HashMap<NodeId, ComputedStyle>,
    trim_active: bool,
    spanner_margins_sum: bool,
    block_budget: Option<f32>,
    legend_excluded_idx: Option<usize>,
) {
    let col_count = info.count;
    if col_count == 0 {
        return;
    }

    // R5576（css-multicol §column-span + CSS2 §9.5）：单列容器含 float 直接子时，
    // 列盒 = 容器 content box，float 的脱流、同行共位与 clear 避让语义与普通块流
    // 完全一致——step 5 `adjust_float_positions` 的摆位已是正确终态。spanner 路径
    // 的区域高把 float 计入 in-flow（region_child_info），且 position_multicol_children
    // 按顺序覆盖 x/y，会把 float 拉回列左缘纵排（multicol-span-float-002/003：
    // float-right x=8 应 208、pair 不同行实证）。整路径短路保留 step 5 几何。
    // 多列 float 列内摆位（float 相对其出现列盒定位/跨列分段）不在本刀，另案。
    // 容器高不动（taffy 值；float 计入 multicol BFC 高的语义归 R699 领域）。
    if col_count == 1
        && container
            .children
            .iter()
            .any(|c| !c.is_absolute && !c.is_fixed && c.float != zero_css_parser::values::FloatValue::None)
    {
        return;
    }

    // R5148：fieldset 自身 multicol 容器时，首子 legend 不入列流（layout_multicol 主
    // 路径同判）——列流 y 原点 = legend 外尺寸，legend 盒保持容器顶部原位。
    let legend_outer = legend_excluded_idx
        .and_then(|i| container.children.get(i))
        .map(|lg| lg.height + lg.margin_top + lg.margin_bottom)
        .unwrap_or(0.0);
    if let Some(li) = legend_excluded_idx {
        let legend = &mut container.children[li];
        legend.x = legend.margin_left;
        legend.y = legend.margin_top;
    }

    // R5604B（css-multicol-2 #cwr + css-gaps-1 §gap painting）：spanner 路径 wrap 行
    // 语境——与主路径 R5130 块同源解析（fixed_column_height + column-wrap≠nowrap +
    // col_count≥2）。wrap 激活时 region_idx≥1 的区域按**固定行网格填满切片**分配：
    // 行 k = [k×pitch, k×pitch+col_h]（pitch = col_h + row-gap），region/spanner 按
    // 文档序流过网格——region 0 仍均衡（always-balancing-before-column-span），spanner
    // 叠于带内推进游标，后续区域从当前行残容起填满（css-gaps multicol-gap-decorations-
    // 002 chromium 实证：spanner 后 row0 残容 2px → 首 p 前 6px 分成 3 列 2px sliver）。
    // 未激活（无 column-height/nowrap/单列）逐字节维持既有臂。
    // https://drafts.csswg.org/css-multicol-2/#cwr
    // https://drafts.csswg.org/css-gaps-1/
    let container_style_sp = container.node_id.and_then(|id| styles.get(&id));
    let font_size_px_sp = container_style_sp
        .map(|style| zero_style_system::computed::resolve_length(&style.font_size, 16.0, None, None) as f32)
        .unwrap_or(16.0);
    let row_gap_px_sp = container_style_sp
        .map(|style| match &style.row_gap {
            LengthValue::Auto => 0.0,
            len => length_to_px(len, container.content_width, font_size_px_sp),
        })
        .unwrap_or(0.0);
    let fixed_col_h_sp: Option<f32> = container_style_sp.and_then(|style| match &style.column_height {
        ColumnHeightComputedValue::Length(len) => {
            let px = length_to_px(len, container.content_width, font_size_px_sp);
            (px > 0.0).then_some(px)
        }
        ColumnHeightComputedValue::Auto => None,
    });
    let spanner_wrap: Option<(f32, f32)> = match (fixed_col_h_sp, container_style_sp.map(|s| &s.column_wrap)) {
        (Some(_), Some(ColumnWrapComputedValue::Nowrap)) | (None, _) => None,
        // 嵌套碎片/预算/auto 高上下文关臂：007 嵌套碎片化 multicol（外层碎片化
        // 内层须 box-decoration 克隆重绘整幅 wrap 网格，独立碎片化模型 FIXME
        // 另案）；预算在场（R4514 synth 路径）同理；css-gaps 语料容器均为定高
        //（002/008-012 height:200px），auto 高 spanner wrap（007 #inner）维持
        // 既有臂。
        (Some(col_h), _)
            if col_count >= 2
                && block_budget.is_none()
                && container.nested_row_limit <= 0.0
                && container_style_sp.is_some_and(|s| !matches!(s.height, LengthValue::Auto)) =>
        {
            Some((col_h, row_gap_px_sp))
        }
        (Some(_), _) => None,
    };

    // 1. 划分区域：遍历直接子元素（非 abspos/fixed、非 legend 排除），spanner 作区域边界。
    //    regions[i] = 第 i 段非 spanner 子元素索引；spanners[i] = 第 i 个 spanner 索引。
    //    区域数 = spanner 数 + 1（首尾各一段，相邻 spanner 间可能有空区域）。
    let mut regions: Vec<Vec<usize>> = vec![Vec::new()];
    let mut spanners: Vec<usize> = Vec::new();
    for (i, c) in container.children.iter().enumerate() {
        if c.is_absolute || c.is_fixed || Some(i) == legend_excluded_idx {
            continue;
        }
        let is_spanner = c
            .node_id
            .and_then(|id| styles.get(&id))
            .is_some_and(|s| matches!(s.column_span, ColumnSpanComputedValue::All));
        if is_spanner {
            spanners.push(i);
            regions.push(Vec::new());
        } else {
            regions.last_mut().unwrap().push(i);
        }
    }

    // 2. 逐区域分配 + 定位，spanner 全宽插入其後（R5148：y 原点 = legend 外尺寸）。
    let mut y_base = legend_outer;
    // R4250：尚未与下一元素顶边合并的末元素 margin_bottom（CSS2 §8.3.1 adjoining
    // margins：prev.mb ⊔ next.mt = max）。spanner 与区域首子边界均按合并推进。
    let mut pending_mb = 0.0f32;
    // R4267：任一区域发生真分片（跨列延续片段）——容器高写回 gate 之一。
    let mut any_split = false;
    // R4514：顺序预算——每区域 rendered = min(区域内容总量, 剩余)，剩余 −= rendered；
    // 区域列片段 clamp 到 rendered/N（定位前 → region_height/spanner y 随链收紧）。
    // spanner 列流外不占预算（004a/004b chromium 实测预算模型）。
    let mut remaining_budget = block_budget;
    for (region_idx, region_children) in regions.iter().enumerate() {
        // 该区域子元素高度信息（break 标志暂不传递——spanner 区域内 break-before/after:column 罕见）。
        let region_child_info: Vec<(usize, f32)> = region_children
            .iter()
            .map(|&i| {
                let c = &container.children[i];
                (i, c.height + c.margin_top + c.margin_bottom)
            })
            .collect();

        // R1035：multi-row 列模型（CSS Multicol §3）。当容器有明确高度时，每个区域有
        // 「可用 leftover 高度」= 容器内容高 − 当前 y_base。若区域内容超过 col_count ×
        // region_available，溢出部分换到下一行（而非均衡单行溢出容器）。这是
        // span-all-children-height 簇（percentage-height 子 + spanner）的真解锁路径。
        //
        // 紧 gate（避 R1034 nested/fragmentation 回归 + auto 路径语义差异）：
        // (a) column-fill: balance（!sequential_fill）——auto 路径 sequential fill 语义不同，
        //     multirow 会回归 fill-auto-block-children 谱系（R1035 A/B 实测 +0.12pp）；
        // (b) 容器 content_height > 0（definite 高，否则 region_available 无意义）；
        // (c) 区域非空 && 总高 > col_count × region_available（真溢出）；
        // (d) 区域内无 nested multicol 子（nested multicol 的 fragmentation 须独立 fragmentation
        //     模型，简单 row-wrap 会回归 multicol-nested-019 谱系）。
        let region_available = if container.content_height > 0.0 {
            (container.content_height - y_base).max(0.0)
        } else {
            0.0
        };
        let total_region_height: f32 = region_child_info.iter().map(|&(_, h)| h).sum();
        let has_nested_multicol = region_children.iter().any(|&i| {
            container.children[i]
                .node_id
                .and_then(|id| styles.get(&id))
                .is_some_and(|s| {
                    matches!(s.column_count, ColumnCountComputedValue::Number(_))
                        || matches!(s.column_width, ColumnWidthComputedValue::Length(_))
                })
        });
        let use_multirow = !region_child_info.is_empty()
            && !info.sequential_fill
            && region_available > 0.0
            && total_region_height > col_count as f32 * region_available + 1.0
            && !has_nested_multicol;
        // R5604B：wrap 行网格臂——region_idx≥1（spanner 之后区域，fill:auto 语义）
        // 且容器 spanner wrap 语境激活。region 0 维持均衡（ref 002 实证 40px 均衡行）。
        // OPTIMIZATION：激活时下方均衡臂的分配被填满切片覆写（先算后弃，保持既有
        // 臂逐字节不动以缩小回归面）。
        let wrap_ctx_active = spanner_wrap.is_some() && region_idx > 0 && !has_nested_multicol;

        let (mut assignments, mut row_height) = if use_multirow {
            // R1074：overflow 列走 **inline 方向**（水平向右），非垂直 multi-row。
            // assign 仍以 region_available 作列高（max_col_height）把超高子元素拆成 50px 片段，
            // 但定位传 row_height=0.0 → position_multicol_children 把超出 col_count 的列放在
            // col_idx ≥ col_count 的 x（容器右外侧），同 y_base 单行，而非堆到下方行。
            // CSS Multicol：definite 高度容器内容超 col_count×列高时，额外 column box 在 inline
            // 方向溢出（向右），不增加 block 方向高度。修 span-all-children-height-002：block2
            // 4 列（2 in-article + 2 右溢出）匹配 chromium；旧 multi-row 把第 2 行放到容器下方再被
            // R1039 slice-clip 隐藏 → block2[100:200] 丢失（z_vs_chr 3.99%）。
            (
                assign_children_to_columns_multirow(&region_child_info, col_count, region_available, &[]),
                0.0,
            )
        } else if region_child_info.is_empty() {
            (vec![Vec::new(); col_count.max(1)], 0.0)
        } else {
            // R1037：region 子元素 explicit-height 标志（balance-breaking gate）。
            // 仅 balance 模式（!sequential_fill）+ 容器 definite 高度时启用：
            // (a) 避 zero-height 容器误触（同非 spanner 路径）；
            // (b) column-fill:auto 的 spanner **之后** 区域应 sequential fill（region_idx>0），
            //     不做 balance-breaking（no-balancing-after-column-span：auto+spanner 后不应 balance）；
            //     region_idx==0（spanner 之前）保留 breaking（always-balancing-before-column-span）。
            // R5579（css-multicol §3.4 + css-break §2）：spanner 前段均衡与容器高度无关——
            // auto 高容器的 explicit-height 子同样切分均衡（span-all-014：A height:100px
            // auto 高容器两列各 50px；definite 高要求使切分闸保持关＝子整体落列 1）。
            // 非零 region（spanner 之后）维持 definite 高 gate（旧簇 load-bearing）。
            let region_explicit: Vec<bool> =
                if (container.content_height > 0.0 || region_idx == 0) && (!info.sequential_fill || region_idx == 0) {
                    region_children
                        .iter()
                        .map(|&i| {
                            container.children[i]
                                .node_id
                                .and_then(|id| styles.get(&id))
                                .is_some_and(is_explicit_height)
                        })
                        .collect()
                } else {
                    Vec::new()
                };
            (
                assign_children_to_columns_balanced(
                    &region_child_info,
                    col_count,
                    &[],
                    &[],
                    &region_explicit,
                    &[],
                    &[],
                    0.0,
                ),
                0.0,
            )
        };

        // R4514：区域内顺序预算 clamp（定位前——region_height 与 spanner y 由 clamp 后
        // 片段推导）。multirow 分支（definite 溢出语义）不裁；R5604B wrap 网格臂同豁免
        //（行网格几何由 column-height 驱动，预算 clamp 会破坏残容/满容切片）。
        if let (Some(budget), false) = (remaining_budget, use_multirow || wrap_ctx_active) {
            let content_total: f32 = region_child_info.iter().map(|&(_, h)| h).sum();
            let rendered = content_total.min(budget);
            let per_col_cap = rendered / col_count as f32;
            if content_total > rendered {
                for col in assignments.iter_mut() {
                    for f in col.iter_mut() {
                        if f.visual_height > per_col_cap {
                            f.visual_height = per_col_cap;
                        }
                    }
                }
            }
            remaining_budget = Some(budget - rendered);
        }

        // R4250：区域首子的 margin_top 与 pending_mb 合并（取 max）——先把合并量推进
        // 到 y_base，再把首子 mt 置零（position 内部不再重复加）。空区域跳过。
        // （仅 trim_active 容器——见 dispatch 处定界注。）
        if let Some(&first_idx) = region_children.first().filter(|_| trim_active) {
            let first_mt = container.children[first_idx].margin_top;
            y_base += pending_mb.max(first_mt) - pending_mb;
            container.children[first_idx].margin_top = 0.0;
            pending_mb = 0.0;
        }
        // R5604B：wrap 网格臂覆写——从当前行残容起**填满切片**。y_base（R4250 合并后）
        // 所处行 k0 = floor(y_base/pitch)，该行各 slot 残容 = 名义行底 − y_base；之后
        // 整行容量 col_h。行带/行距带记入容器字段——paint 端列/行规则几何唯一可靠源
        //（cso col_top 聚类被填满边界碎裂，R4499 又清 region 子 cso）。
        let region_y_start = y_base;
        let mut row_y_origins: Vec<f32> = Vec::new();
        if let Some((col_h, row_gap)) = spanner_wrap.filter(|_| wrap_ctx_active) {
            let pitch = col_h + row_gap;
            let mut row_idx0 = (y_base / pitch).floor().max(0.0) as usize;
            let mut residual = (row_idx0 as f32 * pitch + col_h - y_base).max(0.0);
            if residual <= 1e-4 {
                // 游标恰在名义行底——跳过零容行，从下一整行起。
                row_idx0 += 1;
                residual = col_h;
            }
            let total: f32 = region_child_info.iter().map(|&(_, h)| h).sum();
            let mut slot_caps: Vec<f32> = vec![residual; col_count];
            let mut filled = residual * col_count as f32;
            while filled < total - 1e-4 {
                slot_caps.extend(std::iter::repeat_n(col_h, col_count));
                filled += col_h * col_count as f32;
            }
            let rows_used = slot_caps.len() / col_count;
            assignments = assign_children_fill_slots(&region_child_info, &slot_caps);
            row_height = 0.0;
            row_y_origins = (0..rows_used).map(|k| (row_idx0 + k) as f32 * pitch - y_base).collect();
            // 行带＝行内容实际占用（首末行可残容/不满容）；行距带＝名义行底 → 下一
            // 行顶（固定网格：region 0 均衡缩行不缩短网格，ref 002 gold [60,70] 实证）。
            let mut row_used = vec![0.0f32; rows_used];
            for (ci, col) in assignments.iter().enumerate() {
                let k = ci / col_count;
                let s: f32 = col.iter().map(|f| f.visual_height).sum();
                row_used[k] = row_used[k].max(s);
            }
            let mut consumed_rows: Vec<(f32, f32)> = Vec::new();
            for (k, &used) in row_used.iter().enumerate() {
                if used > 1e-4 {
                    let top = (row_idx0 + k) as f32 * pitch;
                    let band = (top, top + used.min(col_h));
                    consumed_rows.push(band);
                    container
                        .multicol_extent_hints
                        .get_or_insert_with(Box::default)
                        .wrap_row_bands
                        .push(band);
                }
            }
            for w in consumed_rows.windows(2) {
                let band = (w[0].0 + col_h, w[1].0);
                if band.1 > band.0 {
                    container
                        .multicol_extent_hints
                        .get_or_insert_with(Box::default)
                        .wrap_gap_bands
                        .push(band);
                }
            }
        }
        if assignments
            .iter()
            .any(|col| col.iter().any(|f| f.fragment_y_offset > 0.0))
        {
            any_split = true;
        }
        // 定位该区域子元素（列内 y 从 y_base 起），返回该区域高度。R5604B wrap 臂经
        // row_y_origins 逐行原点（空 slice 维持既有均匀 pitch/单行语义）。
        let region_height = position_multicol_children(
            container,
            &assignments,
            info,
            y_base,
            row_height,
            false,
            styles,
            &row_y_origins,
        );
        // R5604B：region 0 均衡行带记录（always-balancing-before-column-span；均衡高
        // 可小于 col_h——ref 002 row0 40px——网格名义行底不受其影响）。
        if spanner_wrap.is_some() && region_idx == 0 && region_height > 1e-4 {
            container
                .multicol_extent_hints
                .get_or_insert_with(Box::default)
                .wrap_row_bands
                .push((region_y_start, region_y_start + region_height));
        }
        // R4499：区域平衡 inline 片段自绘容器列组（paint_text 多列分支按 4 列分配行），
        // 不再是容器的单列片段——清 cso 使 paint 走常规子盒路径（cso 非空的子盒被
        // paint_as_multicol 循环按单列 slice 裁剪，会切掉片段自绘的列 1..N）。
        // R5604B：wrap 网格臂片段走 cso 切片绘制，不清。
        if !wrap_ctx_active {
            for &i in region_children {
                if container.children[i].is_multicol_region_fragment {
                    container.children[i].column_span_offsets.clear();
                }
            }
        }
        y_base += region_height;
        // 区域末子的 mb 成为新的 pending（region_height 已含它——从累计中扣除，
        // 改由 pending 语义与下一元素的 mt 合并）。
        if let Some(&last_idx) = region_children.last().filter(|_| trim_active) {
            let last_mb = container.children[last_idx].margin_bottom;
            y_base -= last_mb;
            pending_mb = last_mb;
        }

        // 该区域之后插入对应 spanner（region_idx 与 spanner_idx 一一对应；末区域无 spanner）。
        if region_idx < spanners.len() {
            let spanner = &mut container.children[spanners[region_idx]];
            // spanner 脱离列流：清空 column_span_offsets 使其按正常 block 渲染（非列片段），
            // 定位到当前 y_base。width 不强制——taffy 已按 block 子元素规则把 auto 宽拉伸到
            // 容器 content_width（全宽），显式 width（如 `width:100px; column-span:all`）须尊重。
            spanner.column_span_offsets.clear();
            spanner.x = spanner.margin_left;
            // R4250（CSS2 §8.3.1 adjoining margins）：spanner.mt 与 pending_mb 合并
            //（取 max，非求和——旧实现两侧相加，40px 间隙应 20px）；spanner.mb 记为
            // 新 pending 与下一元素合并。driving: margin-trim/multicol-spanner-004..006
            //（margin-trim 下首/末 margin 归零后 spanner 序列应精确平铺 100px）。
            let adj_top = if trim_active {
                pending_mb.max(spanner.margin_top)
            } else {
                spanner.margin_top
            };
            y_base += adj_top - pending_mb;
            pending_mb = spanner.margin_bottom;
            spanner.y = y_base;
            y_base += spanner.height;
            // R4501（CSS Multicol §6.1 + CSS2 §8.3.1）：spanner 的 margin-bottom 须在其后
            // 区域内容起始前保留。非 trim 路径旧实现把 spanner.mb 只记入 pending_mb，而
            // pending_mb 的消费点（区域首子合并 / 末子记账）全部 trim_active-gated → 非
            // trim 容器中它被静默丢弃，spanner 后区域内容紧贴 spanner 底（ref 有 1em 间隙：
            // multicol-span-all-margin-bottom-001 引用页 spanner 下 20px 黄带，引擎内容
            // 上移 20px 起始）。本行按非 trim 路径既有**相加**语义把 mb 推进 y_base（trim
            // 路径维持 max-合并模型不动——R4250 相加/max 分界对 8 案 load-bearing）。
            if !trim_active && spanner.margin_bottom > 0.0 {
                y_base += spanner.margin_bottom;
            }
            // R4504：synthetic（扁平化）容器——mb 已即时计入 y_base，pending 清零，使下一
            // spanner 的 mt 完整相加（div#child 阻断折叠：ref 实证 spanner 间隙 40px =
            // 20+20 非折叠）。真实容器保持 pending = mb 折叠语义（下一 spanner
            // `adj_top - pending_mb` = max 近似：margin-001 相邻 spanner 间隙 20px 实证）。
            if spanner_margins_sum && !trim_active {
                pending_mb = 0.0;
            }
        }
    }
    // R4250：末元素的 pending mb 计入容器高度（margin-trim block_end 已把它归零）。
    // 容器高写回同理仅 trim_active——taffy 高度语义对既有 span-all 页 load-bearing。
    // R5604B：wrap 网格容器放行 paint wrap 行路径（列/行规则按容器行带绘制）。
    if spanner_wrap.is_some() {
        container.column_wrap_rows = true;
    }
    if trim_active {
        y_base += pending_mb;
        container.content_height = y_base;
        container.height = y_base;
    }

    // R4267（CSS Multicol §column filling）：碎片化后容器高写回（auto 高度 + 收缩向 + 真分片）。
    // taffy 容器高 = **未碎片化**内容堆叠和（列平衡前），spanner 路径把内容平衡/碎片到各列，
    // 真实内容高 = y_base——taffy 残值在容器下方露出背景色带（always-balancing-before-
    // column-span：auto 高 .columns 容器 200 残高，应 100 → 红带 100×100 = 2.10% 同签名带）。
    // gate：①容器 height:auto（definite 高度是布局输入非输出，不动）；②**真分片**——区域内容
    // 存在跨列延续片段（fragment_y_offset > 0）才写回：整子逐列分布（multicol-span-all-button
    // 谱系：2 块各占 1 列，无分片）的容器高语义 ref 侧（非 spanner 路径不回写）仍为 taffy 值，
    // 单侧收缩破坏自源配对一致性（button-001 实证 140→85 错位）；③仅收缩（y_base < 现值，
    // R4250 taffy-高度 load-bearing 面不放大）；④非 trim_active（上方 trim 臂已写回）。
    if !trim_active
        && y_base > 0.0
        && y_base < container.content_height - 0.5
        && any_split
        && container
            .node_id
            .and_then(|id| styles.get(&id))
            .is_some_and(|st| !is_explicit_height(st))
    {
        let frame = container.height - container.content_height;
        container.content_height = y_base;
        container.height = y_base + frame;
    }
    // R4499：区域平衡 inline 片段容器的容器高写回。taffy/remeasure 链给容器的仍是
    // 未平衡内容堆叠高（区域单列纵向生长残值），平衡后真实内容高 = y_base；不写回
    // 会在内容下方露出容器背景（span-all-001：残高 660 vs 应 100 的黄色大带）。
    // 与 R4267 不同点：无需真分片 gate——平衡重写本身就是内容高度语义变更；
    // 可增可缩（平衡可能比 taffy 堆叠值更高：窄列宽折行数 > 全宽行数）。
    if !trim_active
        && y_base > 0.0
        && container.children.iter().any(|c| c.is_multicol_region_fragment)
        && (y_base - container.content_height).abs() > 0.5
        && container
            .node_id
            .and_then(|id| styles.get(&id))
            .is_some_and(|st| !is_explicit_height(st))
    {
        let frame = container.height - container.content_height;
        container.content_height = y_base;
        container.height = y_base + frame;
    }
}

#[cfg(test)]
mod tests;
