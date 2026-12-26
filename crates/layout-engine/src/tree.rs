//! 从 DOM 树和计算样式构建 taffy 布局树。
//!
//! 提供将 DOM 元素节点与 taffy 节点关联的功能，
//! 跳过文本节点、注释节点和 display:none 的元素。

use std::collections::{HashMap, HashSet};
use std::sync::OnceLock;
use taffy::prelude::*;
use zero_css_parser::values::{
    BoxSizingValue, ClearValue, DisplayValue, FlexDirectionValue, FlexWrapValue, FloatValue, LengthValue,
    OverflowValue, PositionValue,
};
use zero_dom::{Document, NodeId, NodeKind};
use zero_style_system::{ComputedStyle, WritingModeValue};

use crate::converter::{GridAreaMap, computed_style_to_taffy, parse_grid_template_areas};
use crate::inline_block_split::{
    InlineBlockSegment, block_container_has_mixed_content, block_flow_contents_unbox_on, compute_block_container_split,
    compute_inline_block_split, inline_has_block_child, is_whitespace_only_inline_segment,
};
use runtime_flags::TreeRuntimeFlags;
use style_borrow::computed_style_for_layout;

mod runtime_flags;
mod style_borrow;

/// BFC-INLINE-MARGIN face 判别字面（电池 FM 门 rodata 探针，`#[used]` 防链接
/// 裁除——先例 GLBREAK_FACE_MARKER / CHMETRIC_FACE_MARKER）。
#[used]
static BFC_INLINE_MARGIN_FACE_MARKER: &str = "BFC-INLINE-MARGIN inline-block isolation";

/// R1311b：判断 `<br>` 元素是否处于「纯 inline 上下文」——br 且无 block-level in-flow
/// 同胞。此类 br 由父容器 IFC 作 InlineItem::Br 处理（inline/mod.rs:1122），不需要独立
/// taffy 节点。display 判定与 R1285 一致。
fn br_is_inline_only(doc: &Document, styles: &HashMap<NodeId, ComputedStyle>, id: NodeId) -> bool {
    let is_br = doc
        .get(id)
        .is_some_and(|n| matches!(&n.kind, NodeKind::Element(e) if e.local_name().eq_ignore_ascii_case("br")));
    if !is_br {
        return false;
    }
    let Some(pid) = doc.parent_node(id) else {
        return true;
    };
    !doc.child_nodes(pid).iter().any(|&s| {
        s != id
            && styles.get(&s).is_some_and(|st| {
                matches!(
                    st.display,
                    DisplayValue::Block
                        | DisplayValue::Flex
                        | DisplayValue::Grid
                        | DisplayValue::Table
                        | DisplayValue::ListItem
                        | DisplayValue::FlowRoot
                )
            })
    })
}

/// R1311b：判断 br 的父块在其容器中是否有「后续 **in-flow** 元素兄弟」——即 br 父块
/// 不是其容器的最后一个 in-flow 子元素。这是 br-as-taffy-node 致父块测 0 高、后续
/// 兄弟错位重叠 bug 的**精确触发条件**（末子 br 父块无后续兄弟可错位）。仅在此时跳过
/// br 的 taffy 节点（让父块成 leaf 由 IFC 测高修正兄弟定位），可避免对末子 br 父块
/// 做 leaf 转换引发容器高度连锁重排（welcome p.tagline 是末子 → 豁免 → welcome 字节
/// 一致）。OOF（abspos/fixed）后续兄弟不算（它们不参与常规流，不被父块 0 高错位）。
fn br_parent_has_following_inflow_sibling(
    doc: &Document,
    styles: &HashMap<NodeId, ComputedStyle>,
    br_id: NodeId,
) -> bool {
    let pid = match doc.parent_node(br_id) {
        Some(p) => p,
        None => return false,
    };
    let gpid = match doc.parent_node(pid) {
        Some(gp) => gp,
        None => return false,
    };
    let mut after = false;
    for &s in &doc.child_nodes(gpid) {
        if s == pid {
            after = true;
            continue;
        }
        if !after {
            continue;
        }
        if let Some(node) = doc.get(s)
            && matches!(&node.kind, NodeKind::Element(_))
            && let Some(st) = styles.get(&s)
        {
            if matches!(st.display, DisplayValue::None | DisplayValue::Contents) {
                continue;
            }
            // in-flow = 非 abspos/fixed（OOF 兄弟不被父块 0 高错位，不算触发条件）
            if !matches!(st.position, PositionValue::Absolute | PositionValue::Fixed) {
                return true;
            }
        }
    }
    false
}

fn has_non_whitespace_text_child(doc: &Document, dom_id: NodeId) -> bool {
    doc.child_nodes(dom_id).iter().any(|&child| {
        doc.get(child)
            .is_some_and(|node| matches!(&node.kind, NodeKind::Text(text) if !text.content.trim().is_empty()))
    })
}

fn is_html_list_item(doc: &Document, dom_id: NodeId) -> bool {
    doc.get(dom_id).is_some_and(
        |node| matches!(&node.kind, NodeKind::Element(elem) if elem.local_name().eq_ignore_ascii_case("li")),
    )
}

pub(crate) fn resolve_tree_definite_real_length(value: &LengthValue, style: &ComputedStyle) -> Option<f32> {
    match value {
        // R5512（css-sizing-4 §5.2 stretch-fit）：stretch 非 definite——used 值期对 CB
        // 解析（converter percent(1.0) + postprocess stretch 臂承担），树期不得返回
        // 定值（resolve_length(Stretch)=0 会以伪 definite 污染 transferred/R4163 等臂）。
        LengthValue::Auto
        | LengthValue::Percentage(_)
        | LengthValue::MinContent
        | LengthValue::MaxContent
        | LengthValue::FitContent(_)
        | LengthValue::Stretch => None,
        LengthValue::Px(v) if *v == f64::INFINITY => None,
        other => {
            let font_size_px = zero_style_system::computed::resolve_length(&style.font_size, 16.0, None, None);
            let px = zero_style_system::computed::resolve_length(other, font_size_px, None, None);
            px.is_finite().then_some(px.max(0.0) as f32)
        }
    }
}

/// R5346：quirks 模式 % 高解析开关（进程级单读，R5108 教训——per-node env::var 进
/// bench 热路径致微基准超预算）。IFC 侧消费见 inline/collect_items R5346 臂。
pub(crate) fn quirks_pct_height_enabled() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| std::env::var("ZW_QUIRK_PCT_HEIGHT").as_deref() != Ok("0"))
}

/// R5467 缺陷 2¹²：正交链交换帧 % 尺寸轴映射预解析开关（进程级单读，R5346 同款——
/// per-node env::var 违 bench 热路径预算教训，R5108）。消费点 build_subtree 交换前。
pub(crate) fn orthog_pct_axis_enabled() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| std::env::var("ZW_ORTHO_PCT_AXIS").as_deref() != Ok("0"))
}

/// R5346：quirks 模式百分比高的解析基准——自 `start` 的父链向上找最近「可解析确定
/// 高」祖先：height 定值（Px/Em…）→ 即基准；height 百分比 → 对其父链递归同规则解析
/// 再按比乘；auto/关键字 → 跳过继续向上（quirks height quirk：auto 高 CB 不阻断百分
/// 比解析，taffy 块级同域臂见 engine/sizing.rs `quirks_nearest_definite`）。
/// 穿 table 域返回 None（单元格高度模型不同，FIXME 语境语义另案）；无确定祖先返回
/// None（ICB/视口兜底不实现——FIXME，无确定祖先维持自然尺寸回退零扰动）。
pub(crate) fn quirks_pct_height_basis(
    doc: &Document,
    styles: &HashMap<NodeId, ComputedStyle>,
    start: NodeId,
    depth: usize,
) -> Option<f32> {
    if depth > 32 {
        return None;
    }
    let mut cur = start;
    while let Some(p) = doc.parent_node(cur) {
        cur = p;
        if let Some(node) = doc.get(p)
            && let NodeKind::Element(e) = &node.kind
            && matches!(
                e.local_name(),
                "table" | "td" | "th" | "tr" | "thead" | "tbody" | "tfoot"
            )
        {
            return None;
        }
        let Some(s) = styles.get(&p) else { continue };
        if let LengthValue::Percentage(pct) = &s.height {
            let basis = quirks_pct_height_basis(doc, styles, p, depth + 1)?;
            return Some(basis * (*pct as f32) / 100.0);
        }
        if let Some(px) = resolve_tree_definite_real_length(&s.height, s) {
            return Some(px);
        }
    }
    None
}

/// 刀k531：替换元素百分比 height 的包含块高度定值判定（CSS2 §10.5 严格语义）。
///
/// 从最近祖先向上爬：height 定值（`resolve_tree_definite_real_length` Some）→ 定值；
/// height 百分比 → 对其父链递归同规则；height auto/关键字 → **立即不定值**（CSS2
/// §10.5「containing block height depends on content」——与 R5346 quirks walk 的
/// 「auto 高 CB 不阻断解析」是两种语义，勿复用）；穿 table 域返回 false（单元格
/// 高度模型不同，% 高在表域维持既有行为零扰动）。
fn replaced_cb_height_definite(doc: &Document, styles: &HashMap<NodeId, ComputedStyle>, start: NodeId) -> bool {
    fn walk(doc: &Document, styles: &HashMap<NodeId, ComputedStyle>, start: NodeId, depth: usize) -> Option<bool> {
        if depth > 32 {
            return Some(false);
        }
        let mut cur = start;
        while let Some(p) = doc.parent_node(cur) {
            cur = p;
            if let Some(node) = doc.get(p)
                && let NodeKind::Element(e) = &node.kind
                && matches!(
                    e.local_name(),
                    "table" | "td" | "th" | "tr" | "thead" | "tbody" | "tfoot"
                )
            {
                return Some(false);
            }
            let Some(s) = styles.get(&p) else { continue };
            if let LengthValue::Percentage(_) = &s.height {
                return walk(doc, styles, p, depth + 1);
            }
            if resolve_tree_definite_real_length(&s.height, s).is_some() {
                return Some(true);
            }
            return Some(false);
        }
        Some(false)
    }
    walk(doc, styles, start, 0).unwrap_or(false)
}

/// R4163：computed 样式的水平 frame（左右 border + padding）——border-box 解析宽扣减
/// content 宽用。CSS2 §8 box model；replaced ratio 配对维度修正（replaced-element-031）。
/// R5332：sizing.rs flex stretch 目标（容器 content box cross）同用。
pub(crate) fn frame_width(computed: &ComputedStyle) -> f32 {
    frame_size(computed).0
}

/// R4165：computed 样式的水平/垂直 frame（border + padding，border-style none/hidden
/// 时 width 按 CSS §8.5.3 归零，converter 同规）。
pub(crate) fn frame_size(computed: &ComputedStyle) -> (f32, f32) {
    use zero_style_system::property::types::BorderStyleValue;
    fn pxv(v: &LengthValue) -> f32 {
        match v {
            LengthValue::Px(p) if p.is_finite() => *p as f32,
            _ => 0.0,
        }
    }
    let border_px = |w: &LengthValue, st: &BorderStyleValue| -> f32 {
        if matches!(st, BorderStyleValue::None | BorderStyleValue::Hidden) {
            0.0
        } else {
            pxv(w)
        }
    };
    let fw = border_px(&computed.border_left_width, &computed.border_left_style)
        + border_px(&computed.border_right_width, &computed.border_right_style)
        + pxv(&computed.padding_left)
        + pxv(&computed.padding_right);
    let fh = border_px(&computed.border_top_width, &computed.border_top_style)
        + border_px(&computed.border_bottom_width, &computed.border_bottom_style)
        + pxv(&computed.padding_top)
        + pxv(&computed.padding_bottom);
    (fw, fh)
}

/// R109 §9.2.1.1 生产端接线（匿名块生成 + fragment border）默认**启用**——经全量
/// reftest（+2 零回归：inline-box-001 / block-in-inline-align-001）+ 全量 make test
/// 验证。设 `R109_WIRE=0` 可关闭（回退到旧 inline→block 行为，仅用于对比/调试）。
fn r109_wired() -> bool {
    std::env::var("R109_WIRE").ok().as_deref() != Some("0")
}

/// R2160 Phase A slice 2：判定某子节点是否为「childless plain inline」——display:inline +
/// 非 ooflow（abspos/fixed）+ 非 line-break 元素（br/wbr）+ 无 Element 子（仅文本后代）+
/// 子树无 ooflow 后代。此类 inline 在多 inline block 容器中可跳过 taffy 节点
///（orphan → painter R639 part2 per-fragment 绘 bg/border），消除 a/i/b 块级栈列。
/// 子树无 ooflow 守卫 ≡ R2156（保 abspos CB）。
pub(crate) fn phasea_multi_inline_eligible(
    doc: &Document,
    styles: &HashMap<NodeId, ComputedStyle>,
    child_id: NodeId,
) -> bool {
    let Some(node) = doc.get(child_id) else {
        return false;
    };
    let is_line_break_el = matches!(
        &node.kind,
        NodeKind::Element(e) if e.local_name().eq_ignore_ascii_case("br") || e.local_name().eq_ignore_ascii_case("wbr")
    );
    if is_line_break_el {
        // br/wbr 是换行/换行机会元素，须保留 taffy 节点维持 line-break 语义（跳过会丢强制换行，
        // 致 line-break-*/white-space 簇回归——R2161 gate-tighten 实测定位）。
        return false;
    }
    if !matches!(&node.kind, NodeKind::Element(_)) {
        return false;
    }
    let Some(s) = styles.get(&child_id) else {
        return false;
    };
    if !matches!(s.display, DisplayValue::Inline) {
        return false;
    }
    // R3987/R4489（CSS Display 3 §2.4）：display:inline 的 replaced 类元素是 atomic
    // inline，不是可跳过的纯文本 inline 包裹层。canvas 的 attr 固有回退（R57）与
    // min/max-width content 关键字 transferred 臂（R5178）都在 taffy 盒路径承接
    //（canvas UA 默认原为 inline-block，s24 翻转 t-fup-s24-flip-red 后 CSSOM 报
    // inline 而布局仍需盒）——跳过会让其丢失 taffy 节点 → LayoutBox 整盒消失
    //（r5346 replaced_without_definite_ancestor_stays_attr_intrinsic 收 0 盒）。
    // svg 及其余 replaced 类维持既有 skip 路径（svg 默认即 inline，IFC R3987/R4000
    // 语义在其上验证在案，本切片不改其行为）。
    // https://www.w3.org/TR/CSS22/visuren.html#inline-boxes
    if doc
        .get(child_id)
        .is_some_and(|n| matches!(&n.kind, NodeKind::Element(e) if e.local_name().eq_ignore_ascii_case("canvas")))
    {
        return false;
    }
    if matches!(s.position, PositionValue::Absolute | PositionValue::Fixed) {
        return false;
    }
    // childless：无 Element 子（仅文本后代）。含 Element 子的 inline（如 <a><img></a>）由
    // R2156（嵌套 atomic）或须保留 taffy（嵌套 block/abspos）处理，不入此路径。
    let has_elem_child = doc
        .child_nodes(child_id)
        .iter()
        .any(|&gc| doc.get(gc).is_some_and(|gn| matches!(&gn.kind, NodeKind::Element(_))));
    if has_elem_child {
        return false;
    }
    // 子树无 ooflow 后代守卫（childless 已无 Element 子，理论上无后代可 ooflow；保留以防边界）。
    !crate::inline::InlineFormattingContext::inline_subtree_has_ooflow_descendant(doc, styles, child_id)
}

/// slice19：收集 inline 元素子树内的**原子行内级后代**（DOM 序，供 R2156 skip 路径
/// 提升为容器 taffy 子树）。
///
/// 背景：`inline_box_model_coherence`（R2156）把「含嵌套 atomic inline 后代」的 inline
/// 子节点从 taffy 树整体跳过（父 IFC 经 R1576 递归收集文本 + 后代原子项单次行排）。
/// skip 后原子后代既无 taffy 子树也无 LayoutBox——gBCR/命中面/绘制三方真值全失
///（活体 baidu `#kw`/`#su` 0×0 + 最小静态页 `div>div>span>input` 盒缺席实证）。
/// 本谓词给出须提升的节点集：与 [`crate::inline::InlineFormattingContext::inline_elem_has_nested_inline_block`]
/// 的下探边界一致（inline-level 逐层深入；block-level 后代停止 = R109 另路径）。
///
/// 收集判据（与 collect_items 的 IFC 原子项臂同源）：
/// - inline-block 家族（InlineBlock/InlineFlex/InlineGrid/InlineTable）；
/// - 计算 display:inline 的替换元素（R4489：input/select/textarea/button 及
///   img/svg/canvas 等八类，[`crate::inline_block_split::is_replaced_element`]）——
///   IFC 侧按原子行内级盒收集、需独立盒子；
/// - `display:contents` 穿透（子项归入祖先流）。
///
/// https://www.w3.org/TR/CSS22/visuren.html#inline-boxes
/// https://www.w3.org/TR/CSS22/visuren.html#box-generation
pub(crate) fn collect_atomic_inline_descendants(
    doc: &Document,
    styles: &HashMap<NodeId, ComputedStyle>,
    inline_id: NodeId,
    out: &mut Vec<NodeId>,
) {
    for child in doc.child_nodes(inline_id) {
        let Some(node) = doc.get(child) else {
            continue;
        };
        let NodeKind::Element(_) = &node.kind else {
            continue;
        };
        let Some(s) = styles.get(&child) else {
            continue;
        };
        match s.display {
            DisplayValue::None => continue,
            DisplayValue::Contents => collect_atomic_inline_descendants(doc, styles, child, out),
            DisplayValue::Inline => {
                if crate::inline_block_split::is_replaced_element(&child, doc) {
                    out.push(child);
                } else {
                    collect_atomic_inline_descendants(doc, styles, child, out);
                }
            }
            DisplayValue::InlineBlock
            | DisplayValue::InlineFlex
            | DisplayValue::InlineGrid
            | DisplayValue::InlineTable => {
                out.push(child);
            }
            // block-level 后代不入本路径（R109 split 域；与 skip 谓词下探边界一致）。
            _ => {}
        }
    }
}

/// R3991（CSS Display 3 §2.3 run-in box）：判定 run-in 元素是否满足「并入后继块」
/// 条件，通过时返回**后继 in-flow 块级兄弟**的 DOM NodeId。
///
/// spec 条件：run-in 与后继块之间无任何 in-flow 内容（文本/inline/块级兄弟均阻断，
/// CSS2 §9.2.4 run-in boxes「if it is followed by an in-flow block-level sibling」；
/// abspos/fixed 中间层不算内容——run-in-abspos/fixedpos-between-00x 三案均期望并入）；
/// 前驱不得有 in-flow 块级兄弟（有的话 run-in 降级普通块盒，run-in-basic-014/015/016/017
/// 形态）。inline 中间层阻断（run-in-inline-between-00x）；float 中间层阻断
///（run-in-float-between-003）；run-in 子含块级子 → run-in 自身降级块盒
///（run-in-contains-block-001 / run-in-run-in-between-001）。
/// 不满足时返回 `None`，run-in 降级为普通块盒（spec fallback）。
pub(crate) fn run_in_following_block_sibling(
    doc: &Document,
    styles: &HashMap<NodeId, ComputedStyle>,
    run_in_id: NodeId,
) -> Option<NodeId> {
    let parent_id = doc.parent_node(run_in_id)?;
    // R5096（CSS2.1 §9.2.2/§9.7 块级判定）：InlineTable 是**行内级**盒（行内级 table
    // wrapper），不触发「run-in 含块级子 → becomes block」降级、不作块级兄弟
    //（run-in-contains-inline-table-001：inline-table 子不应阻止 run-in 并入，3.43%；
    // run-in-inline-table-between-001/002：inline-table 中间层 = 行内中间层阻断并入，
    // 3.40%——旧实现列入块级使前者降级、后者被误判并入目标）。
    let is_block_level_display = |s: &ComputedStyle| {
        matches!(
            s.display,
            DisplayValue::Block
                | DisplayValue::FlowRoot
                | DisplayValue::ListItem
                | DisplayValue::Flex
                | DisplayValue::Grid
                | DisplayValue::Table
        )
    };
    // R5096（CSS2.1 §9.2.4）：并入目标 = **块容器**（Block/Flow/FlowRoot/ListItem——
    // run-in 成为该块的首个行内盒）。Table/Flex/Grid 块级但非行内格式化容器，
    // Gecko 语义不并入（run-in-table-between-001/002 断言「don't run in」3.40%——
    // 旧实现把 table 兄弟作并入目标，run-in header 被并进表格/后续块致重叠）。
    let is_block_container_display = |s: &ComputedStyle| {
        matches!(
            s.display,
            DisplayValue::Block | DisplayValue::FlowRoot | DisplayValue::ListItem
        )
    };
    let is_oof = |id: NodeId| {
        styles.get(&id).is_some_and(|s| {
            matches!(s.position, PositionValue::Absolute | PositionValue::Fixed) || !matches!(s.float, FloatValue::None)
        })
    };
    // run-in 自身含块级子 → spec「run-in becomes block」降级（不并入）。display:run-in
    // 子同样阻断（run-in-contains-run-in-00x：.run-in div{display:run-in} 期望不并入；
    // run-in 的 run-in 子按 spec 先行块化处理，此处保守视为阻断）。
    // R3993：块级子可嵌在 inline 子树的任意深度（run-in-contains-block-inside-inline-001：
    // `<span><div></div></span>`——inline 子盒不阻断 run-in 判定，其内块级后代同样触发
    // 「becomes block」降级），故递归下探 inline 级子树；遇块级/run-in 即阻断，OOF/none
    // 子跳过，文本子不阻断。
    fn subtree_has_block_descendant(
        doc: &Document,
        styles: &HashMap<NodeId, ComputedStyle>,
        id: NodeId,
        is_block_level_display: &dyn Fn(&ComputedStyle) -> bool,
        is_oof: &dyn Fn(NodeId) -> bool,
    ) -> bool {
        for &c in doc.child_nodes(id).iter() {
            let Some(style) = styles.get(&c) else {
                continue;
            };
            if matches!(style.display, DisplayValue::None) || is_oof(c) {
                continue;
            }
            if is_block_level_display(style) || matches!(style.display, DisplayValue::RunIn) {
                return true;
            }
            if doc.get(c).is_some_and(|n| matches!(&n.kind, NodeKind::Element(_)))
                && subtree_has_block_descendant(doc, styles, c, is_block_level_display, is_oof)
            {
                return true;
            }
        }
        false
    }
    let has_block_child = doc.child_nodes(run_in_id).iter().any(|&c| {
        doc.get(c).is_some_and(|n| matches!(&n.kind, NodeKind::Element(_)))
            && styles.get(&c).is_some_and(|s| {
                (is_block_level_display(s) || matches!(s.display, DisplayValue::RunIn))
                    && !is_oof(c)
                    && !matches!(s.display, DisplayValue::None)
            })
    }) || doc.child_nodes(run_in_id).iter().any(|&c| {
        doc.get(c).is_some_and(|n| matches!(&n.kind, NodeKind::Element(_)))
            && styles.get(&c).is_some_and(|s| {
                !is_block_level_display(s)
                    && !matches!(s.display, DisplayValue::RunIn)
                    && !is_oof(c)
                    && !matches!(s.display, DisplayValue::None)
            })
            && subtree_has_block_descendant(doc, styles, c, &is_block_level_display, &is_oof)
    });
    if has_block_child {
        return None;
    }
    let mut seen_run_in = false;
    for &sib in doc.child_nodes(parent_id).iter() {
        if sib == run_in_id {
            seen_run_in = true;
            continue;
        }
        // 文本兄弟：**纯空白**不阻断（CSS2.1 §9.2.4：run-in 与后继块之间「anonymous
        // inline boxes consisting entirely of white space」被忽略——run-in-basic-002/003
        // 形态：div 间的换行/缩进文本节点不阻断并入）；含非空白字符的文本阻断
        //（run-in-text-between-001..005）。**容器 white-space 保留态**（pre/pre-wrap）下
        // 空白 significant，阻断并入（run-in-basic-014..017）。
        if let Some(node) = doc.get(sib)
            && !matches!(&node.kind, NodeKind::Element(_))
        {
            if seen_run_in {
                // 注释/处理指令等非元素非文本节点不产生盒，不阻断并入
                //（run-in-basic-003：run-in 与 target 间的 HTML 注释曾按「非空白」
                // 处理阻断并入——CSS2.1 §9.2.4 忽略的是全部 anonymous inline
                // boxes，注释节点同样不渲染）。
                if matches!(&node.kind, NodeKind::Comment(_)) {
                    continue;
                }
                let ws_preserved = styles.get(&parent_id).is_some_and(|s| {
                    matches!(
                        s.white_space,
                        zero_style_system::WhiteSpaceValue::Pre | zero_style_system::WhiteSpaceValue::PreWrap
                    )
                });
                let is_ws_only = matches!(&node.kind, NodeKind::Text(t) if t.content.trim().is_empty());
                if !is_ws_only || ws_preserved {
                    return None;
                }
            }
            continue;
        }
        if is_oof(sib) {
            // abspos/fixed 中间层不阻断（不产生 in-flow 内容），继续看下一个兄弟。
            continue;
        }
        // R4209：display:none 中间层不阻断（CSS2.1 §9.2.4——不生成盒的元素不产生
        // in-flow 内容）。run-in 与后继块之间的 display:none 兄弟（script 强制 flush、
        // `.none{display:none}` 占位 div 等）旧实现落入 sib_is_block=false → 视为
        // 「inline 中间层阻断并入」→ run-in 降级块盒独立成行（run-in-basic-010、
        // run-in-display-none-between-001/002 簇 3.86% 根因）。
        if styles
            .get(&sib)
            .is_some_and(|s| matches!(s.display, DisplayValue::None))
        {
            continue;
        }
        let sib_is_block = styles
            .get(&sib)
            .is_some_and(|s| is_block_level_display(s) && !matches!(s.display, DisplayValue::None));
        if seen_run_in {
            // 后继：须为 in-flow **块容器**才并入（R5096，kill-switch
            // `ZW_RUN_IN_MERGE_BLOCK_CONTAINER=0` 恢复「任意块级并入」旧行为）；
            // inline/inline-block/inline-table 等行内级中间层阻断。
            let merge_gate = std::env::var("ZW_RUN_IN_MERGE_BLOCK_CONTAINER").as_deref() != Ok("0");
            return if sib_is_block && (!merge_gate || styles.get(&sib).is_some_and(is_block_container_display)) {
                Some(sib)
            } else {
                None
            };
        }
        if sib_is_block {
            // 有前驱 in-flow 块级兄弟 → 不并入（spec fallback 块盒）。
            return None;
        }
    }
    // 无后继块兄弟 → 不并入（run-in-basic-011 单 run-in 形态）。
    None
}

/// R2161 Phase A slice 2 gate-tighten：判定容器 `dom_id` 是否处于 multicol 列流上下文
///（自身或任一祖先是 multicol 容器，即 column-count / column-width 非 Auto）。multicol 列流
/// 依赖 taffy 对 inline 内容的精确测量以决定列宽 / 列高 / 断列；multi-inline skip-taffy probe
/// 改变该测量会破坏列几何（multicol-width-large / multicol-gap-large / multicol-clip 簇：R2161
/// 实测 css-multicol −5 全为真几何 damage，0.00%→1.7-2.4%，非阈值噪声）。故容器在 multicol 上下文
/// 时抑制 probe。含 `dom_id` 自身：multicol-width-large-* 的 multicol 容器直接含 ≥2 inline 子，
/// probe 即在该容器触发（须查自身，非仅祖先）。
pub(crate) fn container_in_multicol_context(
    doc: &Document,
    styles: &HashMap<NodeId, ComputedStyle>,
    dom_id: NodeId,
) -> bool {
    use zero_style_system::property::types::{ColumnCountComputedValue, ColumnWidthComputedValue};
    let mut cur = Some(dom_id);
    while let Some(id) = cur {
        if let Some(s) = styles.get(&id) {
            if !matches!(s.column_count, ColumnCountComputedValue::Auto)
                || !matches!(s.column_width, ColumnWidthComputedValue::Auto)
            {
                return true;
            }
        }
        cur = doc.parent_node(id);
    }
    false
}

/// R2161 Phase A slice 2 gate-tighten：容器 `dom_id` 的 text-wrap 为「均衡 / 美观 / 稳定」模式
///（Balance/Pretty/Stable，非默认 Wrap / Nowrap）时抑制 probe。这些 CSS Text 4 模式的行分配
/// 算法非贪心换行，probe 改 inline 测量会偏移其结果——即便 ZW 当前未实现 balancing（text-wrap 仅
/// 在 paint resolve_text_wrap 消费 Nowrap，layout 不 balance），test 仍对比 chromium 的 balancing
/// ref（text-wrap-balance-003：OFF 4.97% 已是 ZW 不 balance 的输出，probe 推过 5% 阈值→5.39%
/// = 阈值噪声但严格违「零 delta」）。legacy 页（HTML 3.2/4）不用 CSS Text 4 text-wrap，故此 guard
/// 不影响 19-testpage / 20-mixed-legacy 产品增益。
pub(crate) fn container_has_balancing_text_wrap(styles: &HashMap<NodeId, ComputedStyle>, dom_id: NodeId) -> bool {
    use zero_style_system::property::types::TextWrapComputedValue;
    matches!(
        styles.get(&dom_id).map(|s| &s.text_wrap),
        Some(TextWrapComputedValue::Balance | TextWrapComputedValue::Pretty | TextWrapComputedValue::Stable)
    )
}

/// R109 §9.2.1.1 生产端接线产物（仅 env `R109_WIRE=1` 时非空）。
///
/// - `fragment_registry`：匿名块片段 taffy 节点 → 该片段包含的 DOM 子节点，
///   供 extract_layout 写入 LayoutBox.fragment_node_ids。
/// - `split_parents`：被拆分的 inline 元素 DOM NodeId 集合，
///   供 extract_layout 标记 LayoutBox.is_r109_split（抑制其自身 paint IFC）。
/// - `first_inline_fragments` / `last_inline_fragments`：每个 split inline 的
///   匿名块片段序列中，首/末 **Inline** 片段的 anon taffy 节点。供 extract_layout
///   标记 LayoutBox.r109_first/last_fragment——fragment border 边选择（首片段开放
///   右分裂边 border_right=0，末片段开放左边 border_left=0）。
#[derive(Default)]
pub(crate) struct R109Wiring {
    pub fragment_registry: HashMap<taffy::NodeId, Vec<NodeId>>,
    pub split_parents: HashSet<NodeId>,
    /// R3893：block 容器混合内容拆分（§9.2.1.1 ②）的宿主容器集合。与 split_parents
    /// 分立——inline 拆分的宿主（split_parents）paint 侧同时抑制盒装饰（匿名块片段
    /// 继承宿主盒模型）；block-mixed 宿主的片段是 plain Block（不继承盒模型），宿主
    /// 的 bg/border 仍由自身绘制，仅文本绘制须抑制（其直接文本已由 Inline 匿名块
    /// 片段渲染，宿主自身 paint_text 重跑 IFC 会以空 styles 吸收 block 子树文本）。
    pub block_mixed_parents: HashSet<NodeId>,
    pub first_inline_fragments: HashSet<taffy::NodeId>,
    pub last_inline_fragments: HashSet<taffy::NodeId>,
    /// R3991（CSS Display 3 §2.3）：run-in 并入注册表——**后继块** DOM NodeId →
    /// 并入其首行的 run-in 元素 DOM NodeId。build_subtree 判定通过时登记（run-in
    /// 自身跳过 taffy 子树收集，后继块照常建子树）；extract_layout 据此写入
    /// LayoutBox.run_in_prepended；inline_finalization / paint 重跑 IFC 时经
    /// `IFC::set_run_in_prepended` 把 run-in 的 inline 内容前置到首行收集序列。
    pub run_in_prepended: HashMap<NodeId, NodeId>,
}

/// 构建上下文 — 跟踪 DOM 节点与 taffy 节点的映射。
struct BuildContext {
    /// taffy 布局树。
    taffy: TaffyTree<NodeId>,
    /// 旧 DOM → taffy 诊断映射；无消费方，默认不记录。
    node_map: Option<HashMap<NodeId, taffy::NodeId>>,
    /// taffy NodeId → DOM NodeId 反向映射。
    taffy_to_dom: HashMap<taffy::NodeId, NodeId>,
    /// `<img>` 元素的解码固有尺寸（DOM NodeId → (width, height)）。
    /// 由调用方（engine pipeline，持有 image_sizes + simple_hash）从解码后的
    /// ImageCache 预解析得到；当 `<img>` 无 width/height 属性时作为固有尺寸回退。
    img_intrinsic_sizes: HashMap<NodeId, (f32, f32)>,
    /// `<img>` 元素的 ratio-only 信号（DOM NodeId → width/height 比，CSS §10.3.2）。
    /// 仅 %-dim / viewBox-only SVG 出现：这些图像无确定固有尺寸，仅有 viewBox 宽高比。
    /// 当 `<img>` 无 width/height 属性且无确定固有尺寸时，仅设 aspect_ratio（不设 size）。
    img_intrinsic_ratios: HashMap<NodeId, f32>,
    /// `<img>` 元素的 no-ratio 信号（DOM NodeId → (真实固有宽, 真实固有高)，各 Option）。
    /// 仅 no-ratio SVG 出现（CSS §10.3.2）：width/height 非双绝对且无 viewBox，既无确定
    /// 固有尺寸也无固有宽高比。值为真实固有维（仅 abs 属性存在的维，缺失维 None）；
    /// 当 `<img>` 无 width/height 属性时按 default object size sizing（不设 aspect_ratio）。
    img_intrinsic_no_ratio: HashMap<NodeId, (Option<f32>, Option<f32>)>,
    /// R109 接线产物（仅 R109_WIRE=1 时填充）。
    r109: R109Wiring,
    flags: TreeRuntimeFlags,
    /// R3808：float 元素集合（构树期一次预计算，O(styles)）——float-then-clear 容器
    /// 抑制判定的廉价位测（替代逐子 HashMap styles 查询，1000 元素页微基准敏感）。
    r3808_float_nodes: HashSet<NodeId>,
    /// R4325：float 节点的 DFS 序（文档序）升序表 + 全节点 DFS 序映射。
    /// flow-root BFC margin 隔离臂的 gate 由 R4251 的「文档无 float」收窄为
    /// 「**文档序先于本元素**无 float」——float 只影响其后的同 BFC 域内容
    /// （CSS2 §9.5），后置/子内 float 与本盒无交互；R3755 float-adjacent
    /// 负交互案（bfc-next-to-float-2 / replaced-next-to-float-2）的 float 均
    /// 前置于 flow-root，gate 语义保持排除，而 display-flow-root-001 等
    /// 「前段无 float 的 BFC 用例」得以启用。
    float_dfs_order: Vec<u32>,
    /// R4325：(NodeId, DFS 序) 全节点表——push-only Vec + 线性扫（float_precedes
    /// 仅对 display:flow-root 节点调用，频次 ≈ flow-root 数/页；HashMap 的
    /// SipHash 插入 ×500 节点在 wide_tree 微基准实测 ~47µs 级开销，故弃用）。
    dfs_order: Vec<(NodeId, u32)>,
    /// R3808：带 clear 的块级元素集合（同上预计算）。
    r3808_cleared_block_nodes: HashSet<NodeId>,
    /// R4452：根元素 DOM id（first element，通常 html）。
    root_dom: Option<NodeId>,
    /// R4452：根元素的有效帧 wm（R5498 根帧转置＋R4450 principal 传播后的
    /// root_cb_wm）。根帧转置使根元素的 taffy 子树同帧（R5497 缺陷 4：混合帧
    /// 对使 body 行内 fill 消费错轴），而根元素 computed wm 可仍为 htb
    ///（body 显式 vertical 传播为 ICB 帧、html 自身值不参与裁决）——递归传
    /// 子代帧时根元素须按 effective wm，按 computed 传会使 body 及其子代与
    /// 根异帧：taffy 把首子列 gap margin 错折进物理 y（探针 zz_probe4452 Q1
    /// body y=16/chrome 8，Q4 html 显式 vertical 同形全转置帧则正确）。
    root_effective_wm: WritingModeValue,
}

impl BuildContext {
    /// 创建空的构建上下文。
    fn new() -> Self {
        let flags = TreeRuntimeFlags::from_env();
        Self {
            taffy: TaffyTree::new(),
            node_map: flags.record_node_map().then(HashMap::new),
            taffy_to_dom: HashMap::new(),
            img_intrinsic_sizes: HashMap::new(),
            img_intrinsic_ratios: HashMap::new(),
            img_intrinsic_no_ratio: HashMap::new(),
            r109: R109Wiring::default(),
            flags,
            r3808_float_nodes: HashSet::new(),
            r3808_cleared_block_nodes: HashSet::new(),
            float_dfs_order: Vec::new(),
            dfs_order: Vec::new(),
            root_dom: None,
            root_effective_wm: WritingModeValue::HorizontalTb,
        }
    }

    /// R4325：DFS（文档序）遍历赋序——全节点统一单调递增序；float 节点序入表。
    fn assign_dfs_order(
        doc: &Document,
        node: NodeId,
        counter: &mut u32,
        styles: &HashMap<NodeId, ComputedStyle>,
        order: &mut Vec<(NodeId, u32)>,
        float_idx: &mut Vec<u32>,
    ) {
        let my = *counter;
        *counter += 1;
        order.push((node, my));
        if styles
            .get(&node)
            .is_some_and(|cs| !matches!(cs.float, FloatValue::None))
        {
            float_idx.push(my);
        }
        for child in doc.child_nodes(node) {
            Self::assign_dfs_order(doc, child, counter, styles, order, float_idx);
        }
    }

    /// R4325：文档序是否存在**先于** `dom_id` 的 float 元素（CSS2 §9.5：float 只
    /// 影响其后的同 BFC 域内容——后置 float / 自身子树 float 与本盒无交互）。
    fn float_precedes(&self, dom_id: NodeId) -> bool {
        match self.dfs_order.iter().find(|(id, _)| *id == dom_id) {
            Some(&(_, my)) => self.float_dfs_order.partition_point(|&f| f < my) > 0,
            None => true, // 无序号（罕见）→ 保守视为有 float 前置（保持旧行为）
        }
    }

    /// R3808：构树入口处一次性预计算 float / cleared-block 节点集合（O(styles)），
    /// 供 float-then-clear 容器抑制判定的位测查询（避免逐容器逐子 HashMap 查询）。
    fn precompute_r3808_sets(&mut self, doc: &Document, styles: &HashMap<NodeId, ComputedStyle>) {
        // R4325：DFS（文档）序映射 + float 节点序表。flow-root BFC 隔离臂的
        // 「先于本元素无 float」gate 消费（float 集合通常极小，二分 O(logF)）。
        self.dfs_order.clear();
        self.float_dfs_order.clear();
        let mut counter: u32 = 0;
        Self::assign_dfs_order(
            doc,
            doc.root(),
            &mut counter,
            styles,
            &mut self.dfs_order,
            &mut self.float_dfs_order,
        );
        self.float_dfs_order.sort_unstable();
        static GUARD_ON: OnceLock<bool> = OnceLock::new();
        let on = *GUARD_ON.get_or_init(|| std::env::var("ZW_CLEAR_MT_TAFFY_GUARD").as_deref() != Ok("0"));
        if !on {
            return;
        }
        for (&id, cs) in styles {
            if !matches!(cs.float, FloatValue::None) {
                self.r3808_float_nodes.insert(id);
            } else if !matches!(cs.display, DisplayValue::Inline) && !matches!(cs.clear, ClearValue::None) {
                self.r3808_cleared_block_nodes.insert(id);
            }
        }
    }
}

/// 从 DOM 树和计算样式构建 taffy 树。
///
/// # 参数
///
/// - `doc` — DOM 文档
/// - `styles` — 元素 NodeId → ComputedStyle 映射
/// - `_viewport_width` — 视口宽度（预留，暂未使用）
/// - `_viewport_height` — 视口高度（预留，暂未使用）
///
/// # 返回值
///
/// 返回 (taffy 树, 根节点 ID, taffy→DOM 映射)
pub fn build_layout_tree(
    doc: &Document,
    styles: &HashMap<NodeId, ComputedStyle>,
    viewport_width: f32,
    viewport_height: f32,
    img_intrinsic_sizes: HashMap<NodeId, (f32, f32)>,
    img_intrinsic_ratios: HashMap<NodeId, f32>,
) -> (TaffyTree<NodeId>, taffy::NodeId, HashMap<taffy::NodeId, NodeId>) {
    let (taffy, root_id, taffy_to_dom, _r109) = build_layout_tree_with_r109(
        doc,
        styles,
        viewport_width,
        viewport_height,
        img_intrinsic_sizes,
        img_intrinsic_ratios,
        HashMap::new(),
    );
    (taffy, root_id, taffy_to_dom)
}

/// 与 `build_layout_tree` 相同，但额外返回 R109 接线产物（fragment 注册表 +
/// split 父集合），供 extract_layout 写入 LayoutBox.fragment_node_ids / is_r109_split。
pub(crate) fn build_layout_tree_with_r109(
    doc: &Document,
    styles: &HashMap<NodeId, ComputedStyle>,
    viewport_width: f32,
    viewport_height: f32,
    img_intrinsic_sizes: HashMap<NodeId, (f32, f32)>,
    img_intrinsic_ratios: HashMap<NodeId, f32>,
    img_intrinsic_no_ratio: HashMap<NodeId, (Option<f32>, Option<f32>)>,
) -> (
    TaffyTree<NodeId>,
    taffy::NodeId,
    HashMap<taffy::NodeId, NodeId>,
    R109Wiring,
) {
    let mut ctx = BuildContext::new();
    ctx.img_intrinsic_sizes = img_intrinsic_sizes;
    ctx.img_intrinsic_ratios = img_intrinsic_ratios;
    ctx.img_intrinsic_no_ratio = img_intrinsic_no_ratio;
    ctx.precompute_r3808_sets(doc, styles);

    // 找到第一个元素节点作为根（通常是 document > html）
    let root = doc.root();
    let first_element = find_first_element(doc, root);

    // R5498 根帧转置：根元素 vertical 时其 CB（ICB）书写模式随根传播为 vertical
    //（css-writing-modes-3 §7.1）——根节点亦交换进 taffy，与 body 及以下同帧
    //（R5497 缺陷 4：混合帧对使 body 行内 fill 消费 ICB 物理宽而非行内轴）。
    let root_cb_wm = root_cb_writing_mode(doc, styles);
    // R4452：根元素 effective 帧记入 ctx，递归传子代帧时按此（见字段注）。
    ctx.root_dom = Some(first_element);
    ctx.root_effective_wm = root_cb_wm.clone();

    let root_taffy_id = build_subtree(
        &mut ctx,
        doc,
        styles,
        first_element,
        None,
        false,
        root_cb_wm,
        false,
        viewport_width,
        viewport_height,
    );

    (ctx.taffy, root_taffy_id, ctx.taffy_to_dom, ctx.r109)
}

/// R1024：dom_id 的父元素是否为 flex/grid 容器（即 dom_id 是 flex/grid item）。
fn is_flex_grid_item(doc: &Document, styles: &HashMap<NodeId, ComputedStyle>, dom_id: NodeId) -> bool {
    doc.parent_node(dom_id)
        .and_then(|pid| styles.get(&pid))
        .is_some_and(|s| {
            matches!(
                s.display,
                DisplayValue::Flex | DisplayValue::InlineFlex | DisplayValue::Grid | DisplayValue::InlineGrid
            )
        })
}

/// R5024：dom_id 是否处于 content-sized 子树内——祖先链上有 flex/grid 容器（即位于某
/// flex/grid item 子树内）、inline-block 或 float 祖先。
///
/// 依据 css-flexbox-1 §9.9.1（item 的固有主轴尺寸由其内容的 max-content 馈入）与
/// css-sizing-3 §5（固有尺寸沿嵌套块向根传播）：item 内部的 block 链（item → block →
/// inline）上任一「文本 + inline 元素」混合级都在该传播路径上。这些级若不走 R1024
/// leaf 路径，「仅处理元素子节点」会把 inline 文本兄弟丢出 taffy 树，item 的 flex base
/// size 只聚合到元素子段的宽度（baidu SERP 标题 h3 → a → span → em+text：span 级丢
/// 文本 → h3 量得 em 段 94px 而非全文 433px，paint 侧 IFC 仍按 94px 折成 5 行 120px 高
/// 叠压下方摘要；Chrome 单行 433px）。
///
/// 与 R1494 已证伪的 plain-block 全量 leaf 扩展不同：本判定只对 content-sized 祖先
/// 子树内的容器放行，fill-width 普通块流不受影响。
/// kill-switch：`ZW_FLEX_SUBTREE_INLINE_LEAF=0` 回退 R1024 原语境。
fn in_content_sized_subtree(doc: &Document, styles: &HashMap<NodeId, ComputedStyle>, dom_id: NodeId) -> bool {
    if std::env::var("ZW_FLEX_SUBTREE_INLINE_LEAF").as_deref() == Ok("0") {
        return false;
    }
    let mut cur = doc.parent_node(dom_id);
    while let Some(pid) = cur {
        if let Some(s) = styles.get(&pid) {
            if matches!(
                s.display,
                DisplayValue::Flex
                    | DisplayValue::InlineFlex
                    | DisplayValue::Grid
                    | DisplayValue::InlineGrid
                    | DisplayValue::InlineBlock
            ) || !matches!(s.float, FloatValue::None)
            {
                return true;
            }
        }
        cur = doc.parent_node(pid);
    }
    false
}

/// 标签级 replaced 判定（CSS2 §10.3.2 语义域）。与 engine.rs 构盒时的 is_replaced 同表：
/// img/video/iframe/embed/object/svg/canvas/applet。用于 converter 之外的独立 replaced
/// 语境判定（R4054 inline 垂直 padding 恢复）。
pub(crate) fn is_replaced_element_tag(doc: &Document, dom_id: NodeId) -> bool {
    doc.get(dom_id).is_some_and(|n| match &n.kind {
        NodeKind::Element(elem) => matches!(
            elem.local_name(),
            "img" | "video" | "iframe" | "embed" | "object" | "svg" | "canvas" | "applet"
        ),
        _ => false,
    })
}

/// 查找指定节点子树中的第一个元素节点。
fn find_first_element(doc: &Document, node: NodeId) -> NodeId {
    let node_data = match doc.get(node) {
        Some(n) => n,
        None => return node,
    };

    if matches!(&node_data.kind, NodeKind::Element(_)) {
        return node;
    }

    // 深度优先搜索子节点
    for &child in &node_data.children {
        let found = find_first_element(doc, child);
        let child_data = doc.get(found);
        if child_data.is_some_and(|n| matches!(&n.kind, NodeKind::Element(_))) {
            return found;
        }
    }

    node
}

/// R5498（css-writing-modes-3 §7.1 根元素书写模式传播）：根元素的有效 CB（ICB）
/// 书写模式——根元素书写模式为 vertical 时传播至视口/ICB，根的包含块同为
/// vertical 帧。此前根节点按父=视口 htb 不交换进 taffy（轴交换 gate=父书写模式），
/// html→body 形成混合帧对：taffy 把根 auto 物理宽拉伸到 ICB 宽，body（交换帧）
/// auto 行内消费该物理宽而非 ICB 行内轴（物理高）——viv 根链行内 fill 全走错轴
///（R5497 缺陷 4 定谳：探针 V1 body=784=800−16 随 ICB 宽、V3 随视口宽不随高；
/// chromium fresh oracle vrl-007 全链 fill ICB 高链）。返回根自身 wm（根节点随
/// 之交换进 taffy，available space 由消费方转置）；根 horizontal 或开关关闭时
/// 返回 HorizontalTb（旧行为零变化）。
/// kill-switch `ZW_ROOT_FRAME_TRANSPOSE=0`（冷路径单读，构建/计算每 pass 一次）。
pub(crate) fn root_cb_writing_mode(doc: &Document, styles: &HashMap<NodeId, ComputedStyle>) -> WritingModeValue {
    if std::env::var("ZW_ROOT_FRAME_TRANSPOSE").as_deref() == Ok("0") {
        return WritingModeValue::HorizontalTb;
    }
    let root = find_first_element(doc, doc.root());
    // R4450（css-writing-modes-3 §8 #principal-flow）：根元素有第一个 body
    // element 子时 principal writing mode 无条件取其 writing-mode（html 自身
    // 值不参与裁决——chrome oracle /tmp/zw-p4443/../p4450 双案：html 无声明与
    // 显式 horizontal-tb 均传播，body 自身布局保持不变 BODY 100x395）。ZW 支持
    // 域即 is_vertical_block_flow（R1785 sideways-* parse 时已规范化），非支持
    // 域回落根元素臂零扰。
    let mut cur = doc.first_child(root);
    while let Some(child) = cur {
        let is_body = doc
            .get(child)
            .is_some_and(|n| matches!(&n.kind, zero_dom::NodeKind::Element(e) if e.local_name() == "body"));
        if is_body {
            if let Some(s) = styles.get(&child) {
                if s.writing_mode.is_vertical_block_flow() {
                    return s.writing_mode.clone();
                }
            }
            break;
        }
        cur = doc.next_sibling(child);
    }
    styles
        .get(&root)
        .map(|s| s.writing_mode.clone())
        .filter(|wm| wm.is_vertical_block_flow())
        .unwrap_or(WritingModeValue::HorizontalTb)
}

/// 递归构建 DOM 子树对应的 taffy 子树。
///
/// 返回创建的 taffy 节点 ID。如果元素为 display:none 则不创建节点。
/// `parent_grid_areas` 为父级 grid 容器的区域映射（如果有），
/// 用于解析子元素的 grid-area 命名引用。
/// `in_shadow` 为 true 时表示当前节点处于 shadow 树内部，需要将 <slot>
/// 元素替换为已分配的 light DOM 节点。
/// 为替换元素（img、video、canvas、iframe）注入固有尺寸。
///
/// CSS 规范中，替换元素有 intrinsic size（自然宽高）。
/// 当 CSS width/height 为 auto 时，使用 HTML 属性值作为固有尺寸。
/// 对于 `<img>` 元素，从 `width`/`height` HTML 属性读取尺寸，
/// 并通过 taffy 的 `aspect_ratio` 和尺寸约束传递给布局引擎。
#[allow(clippy::too_many_arguments)]
fn apply_replaced_element_sizing(
    taffy_style: &mut taffy::Style,
    computed: &ComputedStyle,
    doc: &Document,
    styles: &HashMap<NodeId, ComputedStyle>,
    dom_id: NodeId,
    img_intrinsic_sizes: &HashMap<NodeId, (f32, f32)>,
    img_intrinsic_ratios: &HashMap<NodeId, f32>,
    img_intrinsic_no_ratio: &HashMap<NodeId, (Option<f32>, Option<f32>)>,
) {
    // R1363：判定本替换元素是否为 flex 容器的直接子（flex item），及主轴方向。
    // 用于 cross-size 推导门控（见下方 width 显式/height auto 分支）。仅水平书写模式
    //（vertical 模式主/交叉轴互换，aspect-ratio 推导不同，跳过会致 vert-lr 回归）。
    use zero_css_parser::values::{DisplayValue, FlexDirectionValue};
    use zero_style_system::property::types::WritingModeValue;
    // R3800：no-ratio 分支是否触发（其 size 来自 default object size 回退，非真实比）。
    let mut no_ratio_fired = false;
    // R3801：存储 size 是否确为 content 固有（attr 双属性 / decoded both-abs 写入）。
    let mut stored_is_content_intrinsic = false;
    let (is_flex_row_item, is_flex_col_item) = match doc.parent_node(dom_id).and_then(|p| styles.get(&p)) {
        Some(ps)
            if matches!(ps.display, DisplayValue::Flex | DisplayValue::InlineFlex)
                && matches!(ps.writing_mode, WritingModeValue::HorizontalTb) =>
        {
            let row = matches!(
                ps.flex_direction,
                FlexDirectionValue::Row | FlexDirectionValue::RowReverse
            );
            (row, !row)
        }
        _ => (false, false),
    };

    // 刀k531（CSS2 §10.5 visudet#propdef-height）：包含块高度由内容决定时，百分比
    // height 计算为 auto。此前 converter 把 hint `height:100%` 原样写 taffy
    // percent(1.0)，taffy 对 auto 高父（不定值）解析不出 → 替换叶盒落 content 尺寸
    //（usvg 伪位图 100×100 / 0），固有尺寸链（intrinsic 150 / 比传送 / default
    // object size）整体旁路——svg-in-img-percentage 70F 即此形（cssH=Percentage
    // + 容器 auto 高）。折算 auto 后既有 auto 侧链路接管；后续各臂的 height-auto
    // 判定按 `height_pct_auto` 并入（下方逐一接线）。范围门：非绝对/固定定位
    //（§10.5 明文排除 abs-pos，R4018 abspos % hint 面不动）；非 flex/grid item
    //（flexbox/grid 有自身 % cross 语义与 R4996/R4163 面，taffy 域不动）；表域
    // 链不分摊（helper 返 false）。kill-switch `ZW_REPLACED_PCT_H_AUTO=0`。
    let parent_display_flex_grid = doc.parent_node(dom_id).and_then(|p| styles.get(&p)).is_some_and(|ps| {
        matches!(
            ps.display,
            DisplayValue::Flex | DisplayValue::InlineFlex | DisplayValue::Grid | DisplayValue::InlineGrid
        )
    });
    let height_pct_auto = std::env::var("ZW_REPLACED_PCT_H_AUTO").as_deref() != Ok("0")
        && matches!(computed.height, LengthValue::Percentage(_))
        && !matches!(computed.position, PositionValue::Absolute | PositionValue::Fixed)
        && !parent_display_flex_grid
        && !replaced_cb_height_definite(doc, styles, dom_id);
    if height_pct_auto {
        taffy_style.size.height = taffy::style::Dimension::auto();
    }

    // 仅处理有 DOM 关联的元素
    let node_data = match doc.get(dom_id) {
        Some(n) => n,
        None => return,
    };

    let elem = match &node_data.kind {
        NodeKind::Element(e) => e,
        _ => return,
    };

    let tag = elem.local_name();

    // 处理 <img> 和 <canvas>：都是替换元素，HTML width/height 属性给出固有尺寸
    // （canvas 的 bitmap 大小）。R784：canvas 此前未处理→被当普通 block 拉伸填满父宽
    // （aspect-ratio-intrinsic-size 簇 canvas 渲染 784px）。
    // media-playback M1b：+ <video>——解码首帧尺寸经 img_intrinsic_sizes 注入
    //（NodeId → 解码 (w,h)，仅当解码像素已就位时非空；无解码时 map 无 entry，video
    // 两侧 auto 落默认行为零回归）。iframe 等暂无 driving reftest，不处理。
    // 注：<svg> 替换元素 sizing（CSS §10.3.2 默认 300px）经实测对 driving reftest 0-effect
    // （inline-replaced-width 簇依赖 inline SVG 形状渲染，goal line 118 out of scope），暂不处理。
    // R1683：+ <embed>/<object>/<applet>（同为替换元素，HTML width/height 属性定 viewport 固有
    // 尺寸）。此前三者走早返回 → embed 渲成 784×0、object/applet 按 fallback 内容宽。仅当元素
    // 显式带 width/height 属性时应用（无属性回落原行为，避免默认 300×150 改动 ripple）。
    use crate::svg_default_size::SVG_DEFAULT_W as SVG_DEFAULT_W_SENTINEL;

    /// % 宽且无比时 dh 哨兵 = -150（= -SVG_DEFAULT_H）：清 aspect_ratio。
    fn svg_ratio_cleared(dh: f32) -> bool {
        (dh + crate::svg_default_size::SVG_DEFAULT_H).abs() < 0.5
    }
    // R4000（css-sizing-3 §intrinsic-sizes + csswg #1801581）：inline `<svg>` 的
    // default object size 三件套 used size——width auto + viewBox/CSS-ar-only → 隐式 100%；
    // width auto 无来源 → R4090 统一规则（w=min(bbox_w,300)，h=显式||min(bbox_h,150)）；
    // width % → height 150 且不与比复合（% 宽交 taffy 对 CB 解析）。attr/CSS abs 值仍走
    // 下方既有路径（R3935 警告：默认尺寸不走 attr 双 Some definite 路径，挡 abspos inset
    // 方程）。kill-switch `ZW_SVG_DEFAULT_SIZE=0`。
    if tag == "svg"
        && let Some(elem) = doc.get(dom_id).and_then(|n| match &n.kind {
            NodeKind::Element(e) => Some(e),
            _ => None,
        })
    {
        // R4161：`aspect-ratio: auto <ratio>` 的 auto 优先 inline `<svg>` 的自然比
        //（viewBox，css-sizing-4 §aspect-ratio）——与 R4160 的 replaced 路径同语义。
        // converter 已把显式 <ratio> 写 taffy aspect_ratio；此处 auto + viewBox 比时
        // 覆盖为自然比（replaced-element-015：viewBox 1:1 + `auto 5/1` + width:100px
        // 应 100×100，旧按显式 5/1 渲 100×20）。svg_default_used_size 的 css-abs
        // 早退 None 使本臂在其前执行；viewBox 直取不经 svg_ratio_value（后者优先
        // DECLARED style.aspect_ratio，auto 语义下声明比不得遮蔽自然比）。
        if computed.aspect_ratio_auto
            && let Some(vb) = elem.get_attribute("viewBox").or_else(|| elem.get_attribute("viewbox"))
        {
            let nums: Vec<&str> = vb.split([' ', ',']).filter(|t| !t.is_empty()).collect();
            if nums.len() == 4
                && let (Ok(vw), Ok(vh)) = (nums[2].parse::<f32>(), nums[3].parse::<f32>())
                && vh > 0.0
                && vw > 0.0
            {
                taffy_style.aspect_ratio = Some(vw / vh);
            }
        }
        // R4090：content bbox = 直接子形状元素几何并集（attr 泄漏为 SVG 用户单位；
        // 子级含 g/text/path 等不可计算形状 → None，svg_default_used_size 内退 default）。
        let shape_children: Vec<(&str, &zero_dom::ElementData)> = doc
            .child_nodes(dom_id)
            .iter()
            .filter_map(|child| doc.get(*child))
            .filter_map(|n| match &n.kind {
                NodeKind::Element(e) => Some((e.local_name(), e)),
                _ => None,
            })
            .collect();
        let bbox = crate::svg_default_size::svg_content_bbox(&shape_children);
        if let Some((dw_raw, dh_raw)) = crate::svg_default_size::svg_default_used_size(elem, computed, bbox) {
            let svg_zoom = if zero_style_system::zoom::is_zoomed(computed.effective_zoom) {
                computed.effective_zoom
            } else {
                1.0
            };
            // CSS Viewport 1 §4.2: 正像素固有/默认尺寸按 effective_zoom 缩放（负值为比例哨兵，不缩放）。
            let dw = dw_raw.map(|w| if w > 0.0 { w * svg_zoom } else { w });
            let dh = if dh_raw > 0.0 { dh_raw * svg_zoom } else { dh_raw };
            // R5047（css-sizing-4 §4.4 + css-sizing-3 §5.1 + CSS2 §10.3.2）：块轴
            // definite（CSS height Px / 可解析 %）+ 比信号（dh<0，宽 auto/%）→ 内联
            // 轴 = 块 × 比定值写入，内联 min/max 不参与——replaced-aspect-ratio-stretch
            // -fit-003：svg viewBox 1:1 + height:100% + min-width:max-content +
            // max-width:50px 在 100×100 容器应 100×100，旧 % 宽被 max-width 钳 50 后
            // 比推高塌 50×50。依据：intrinsic sizing 在「该轴无 min/max」下求值
            //（css-sizing-3 §5.1 开篇），definite 块经比转移的内联值不被内联约束钳
            //（§4.4 note：definite 尺寸完全不受 transferred 约束影响）。块轴 min/max
            // **照常参与**（001/002 语义：stretch-fit 的块轴钳制）——height auto +
            // min-height 驱动形态不走本臂（R4007 径保持）。哨兵 dh=-150（% 无比）
            // 排除。-dh = svg_default_used_size 编码的有效比（与既有 aspect_ratio
            // 写入同源）。kill-switch `ZW_SVG_DEF_BLOCK_TRANSFER=0`。
            if dh < 0.0
                && dw.is_none()
                && !svg_ratio_cleared(dh)
                && std::env::var("ZW_SVG_DEF_BLOCK_TRANSFER").as_deref() != Ok("0")
                && let Some(block_css_px) = match &computed.height {
                    LengthValue::Px(h) if h.is_finite() && *h > 0.0 => Some(*h as f32),
                    LengthValue::Percentage(p) => {
                        doc.parent_node(dom_id)
                            .and_then(|par| styles.get(&par))
                            .and_then(|ps| match ps.height {
                                LengthValue::Px(ph) if ph.is_finite() && ph > 0.0 => {
                                    Some(ph as f32 * *p as f32 / 100.0)
                                }
                                _ => None,
                            })
                    }
                    _ => None,
                }
            {
                let mut block_used = block_css_px;
                if let LengthValue::Px(mn) = computed.min_height
                    && mn.is_finite()
                    && mn > 0.0
                {
                    block_used = block_used.max(mn as f32);
                }
                if let LengthValue::Px(mx) = computed.max_height
                    && mx.is_finite()
                    && mx > 0.0
                {
                    block_used = block_used.min(mx as f32);
                }
                let r = -dh;
                if r > 0.0 && block_used > 0.5 {
                    taffy_style.size.width = taffy::style::Dimension::length(block_used * r);
                    taffy_style.size.height = taffy::style::Dimension::length(block_used);
                    taffy_style.aspect_ratio = None;
                    // 内联 min/max 不参与（css-sizing-3 §5.1 max-content 求值无 min/max）。
                    taffy_style.min_size.width = taffy::style::Dimension::auto();
                    taffy_style.max_size.width = taffy::style::Dimension::auto();
                    return;
                }
            }
            taffy_style.size.width = match dw {
                Some(w) => taffy::style::Dimension::length(w),
                // width %（含 ratio-only 隐式 100%）：taffy 对 CB 解析（definite 块宽
                // → fill；max-content 语境 → 0）；高度由比随解析宽推。
                // R4007：taffy percent 量纲 = 分数 [0.0, 1.0]（converter:541 同款 /100），
                // 旧 percent(100.0) = 10000%（svg 790×398、display:block 塌 78400 宽实证）。
                None => taffy::style::Dimension::percent(1.0),
            };
            // R4007（css-sizing-3 §5.2.1 stretch-fit min/max constraint + 比回传）：
            // % 宽 + 比信号（dh<0）+ definite 块 CB + Px min-height 时，taffy 不会做
            // 「min-height 钳高 → 比回传扩宽」链（width % 解析 50 → 高 25 → 钳 100 后宽
            // 停在 50），chromium 按 stretch-fit 算法回传（001：50→25→100→200→max-width
            // 钳 100；002：50→50→100→100）。此处显式回传：w = min(mh×ratio, max_width)，
            // 宽高以 definite 写入（仅在可完整解析时替换 % + auto 输入）。
            if dh < 0.0
                && let Some(ratio) = crate::svg_default_size::svg_ratio_value(elem, computed)
                && let LengthValue::Px(mh) = computed.min_height
                && mh.is_finite()
                && mh > 0.0
                && doc
                    .parent_node(dom_id)
                    .and_then(|p| styles.get(&p))
                    .is_some_and(|ps| matches!(ps.width, LengthValue::Px(cw) if cw.is_finite() && cw > 0.0))
            {
                let transferred_w = (mh * f64::from(ratio)) as f32;
                let max_w = match &computed.max_width {
                    LengthValue::Px(mw) if mw.is_finite() && *mw > 0.0 => *mw as f32,
                    _ => f32::INFINITY,
                };
                let w = transferred_w.min(max_w);
                if w > 0.0 {
                    taffy_style.size.width = taffy::style::Dimension::length(w);
                    taffy_style.size.height = taffy::style::Dimension::length(mh as f32);
                    taffy_style.aspect_ratio = None;
                }
            }
            // 负 dh = 比信号（width % + viewBox/ar）：保留 aspect_ratio 让 taffy 由解析宽
            // 推高；正 dh = definite 高（default / 无比）。
            taffy_style.size.height = if dh < 0.0 {
                // R4290：viewBox **自然比**（无 CSS aspect-ratio 声明）时补设 taffy 比——
                // R4161 臂仅覆盖 CSS `aspect-ratio: auto <ratio>` 声明（aspect_ratio_auto
                // 标志），svg 无声明时 svg_ratio_value 回落 viewBox 但 R4161 不执行 →
                // height auto 无比可推 → taffy 内容高 0（fecolormatrix-negative 的
                // viewBox-only svg 784×0 实证；chromium 按自然比推 784×784）。
                // 例外：**嵌套 svg**（父为 svg viewport）height:auto = 父 viewport 高的
                // 100%（SVG2 §7.1），宽高各自 % 解析、比不相干（view-box-viewbox-nested
                // 回归实证：400×200 viewport 内层 svg 被比推成 400×400）。
                let nested_in_svg = doc.parent_node(dom_id).is_some_and(|p| {
                    doc.get(p)
                        .is_some_and(|n| matches!(&n.kind, NodeKind::Element(e) if e.local_name() == "svg"))
                });
                if taffy_style.aspect_ratio.is_none() && !nested_in_svg && !svg_ratio_cleared(dh) {
                    taffy_style.aspect_ratio = Some(-dh);
                }
                // R5197（SVG2 §7.2 attr % → CSS % hint）：无比哨兵面（-150）不再盲写
                // auto——hint 化后 `height="100%"` 的 computed height 是**存在声明**
                //（%），交 taffy 按语境解析（definite CB → 定值：transform-percent-010
                // 容器 200×200 → svg 200 高；indefinite → 同 auto）。computed 非 %（含
                // Auto）仍 auto；Px 面已被 svg_default_used_size 的 css_abs 早退拦在
                // 门外（不会以哨兵形态到达此处）。
                match &computed.height {
                    LengthValue::Percentage(p) if p.is_finite() && *p >= 0.0 => {
                        taffy::style::Dimension::percent((*p as f32) / 100.0)
                    }
                    _ => taffy::style::Dimension::auto(),
                }
            } else if is_flex_row_item
                && std::env::var("ZW_SVG_FLEX_CROSS_AUTO").as_deref() != Ok("0")
                && elem.get_attribute("width").is_none()
                && elem.get_attribute("height").is_none()
                && matches!(computed.width, LengthValue::Auto)
                && matches!(computed.height, LengthValue::Auto)
            {
                // R5380（css-flexbox-1 §9.6 algo-stretch + §8.3 单行 definite 容器
                // line cross + §4.5 automatic minimum size + SVG2 §7.2 UA
                // overflow:hidden）：default 尺寸臂（宽高 attr/CSS 全无来源）的 content
                // 派生高作 **definite** 写入时，行向 flex item 交叉轴永非 auto →
                // stretch 被跳过（display-flex-svg-overflow-default：row flex 容器
                // 100×100 + flex-grow:1 svg，主轴 shrink 至 100 后交叉仍 150；
                // chromium 交叉 = line cross（容器 inner cross 100）经 stretch +
                // overflow:hidden → automatic min 0 → 100×100）。行向 flex item 且
                // 宽高均无来源时交叉轴保 auto——line cross 交 §8.3、钳制交显式
                // min/max。显式高（R4091）、width-abs（R5367）、column 主轴、attr 形态
                // 维持 definite 不动。kill-switch `ZW_SVG_FLEX_CROSS_AUTO=0`。
                taffy::style::Dimension::auto()
            } else {
                taffy::style::Dimension::length(dh)
            };
            // default（无来源）路径不与 viewBox 比复合（chromium 006：300×150 非 300×300）。
            // % + 比路径保留比；% 无比（dh=-150 哨兵）路径清比防 150×ratio 膨胀。
            let svg_no_ratio =
                dw == Some(SVG_DEFAULT_W_SENTINEL) || (dw.is_none() && dh < 0.0 && svg_ratio_cleared(dh));
            if svg_no_ratio {
                taffy_style.aspect_ratio = None;
            }
            let svg_eff_ratio = if svg_no_ratio {
                computed.aspect_ratio.filter(|r| r.is_finite() && *r > 0.0)
            } else {
                taffy_style
                    .aspect_ratio
                    .or_else(|| crate::svg_default_size::svg_ratio_value(elem, computed))
            };
            apply_grid_replaced_stretch_override(taffy_style, computed, doc, styles, dom_id, svg_eff_ratio);
            return;
        }
        // R5106（css-sizing-4 §4.1 + csswg #623）：svg 带 HTML width/height attr 且 CSS
        // width:auto + height definite(Px) → 显式写入 transferred 宽（= height × 固有比），
        // 避免 auto 宽在父级 flex/缩紧容器 max-content base 测量中被 indefinite/0 CB
        // 塌成 0（google 首页 logo `.ESTs9d{width:auto;max-height:100%;...}` 渲 272×92
        // 实测 0 宽；attr 272×92 + width:auto + height:92 应 272）。max-width 仍留 taffy
        // 节点，flow 下照常钳制（写 definite 不取消 max-width 语义）。
        if matches!(computed.width, LengthValue::Auto)
            && let LengthValue::Px(dh) = computed.height
            && dh.is_finite()
            && dh > 0.0
        {
            let ratio = computed
                .aspect_ratio
                .or_else(|| crate::svg_default_size::svg_ratio_value(elem, computed));
            if let Some(r) = ratio
                && r.is_finite()
                && r > 0.0
            {
                taffy_style.size.width = taffy::style::Dimension::length((dh as f32 * r).max(0.5));
            }
        }
    }
    // R5001：+ audio（无固有尺寸替换元素，CSS aspect-ratio 走 default object size 臂）
    // R5078：+ iframe（无固有尺寸替换元素，default object size 300×150 + height attr
    // % 相对 CB 高解析——旧在此早退，784×0 border 带，inline-block-replaced-height-004/005/007）
    if tag != "img"
        && tag != "canvas"
        && tag != "video"
        && tag != "embed"
        && tag != "object"
        && tag != "applet"
        && tag != "audio"
        && tag != "iframe"
    {
        return;
    }

    // css-grid-1 §6.6：replaced 元素参与 grid automatic minimum 的 size suggestion
    // 钳制（taffy item_is_replaced / is_compressible_replaced）。此前引擎从未置位，
    // taffy grid 的 size suggestion 钳与 replaced 指定 % 贡献钳（track_sizing clamp）
    // 对 img 均不生效——width:100% img 在 200px auto 轨道贡献 500 而非
    // min(200, 500) = 200（grid-minimum-size-grid-items-021）。
    // k38407（CSS2 §10.3.2）：旗标扩为全替换元素置位（原仅 img）——taffy block
    // 行内级叶盒 shrink-to-fit 豁免（k38407 门②）须排除替换元素：width:auto =
    // 固有尺寸链（本函数下游写入定值），非内容收缩适配（§10.3.9 限 non-replaced）。
    taffy_style.item_is_replaced = true;

    // R4005 Slice 1（css-flexbox §9.9.1.1 specified size suggestion + §9.9.2
    // automatic minimum）：replaced flex item 的 CSS main/cross size 为**可解析
    // 百分比**（flex 容器同轴尺寸 definite Px）时，specified size suggestion =
    // % × 容器宽，作为 automatic minimum floor 写入 taffy min_size——否则 converter
    // 把 % 交给 taffy 后 flex base（flex-basis 定值）不受该 specified 约束
    //（flex-aspect-ratio-img-row-017：width:100% + flex:0 0 10px → base 10 应被
    // min floor 抬到 100）。内容 size suggestion（replaced min-content ≈ 固有宽）
    // ≥ specified 时 floor = specified（§9.9.2 min(specified, content)）——此处
    // 以 specified 近似（min-content 精确测量为 RFC 域）。仅行方向（row）主轴与
    // 列方向（column）交叉轴的 **width** 面（height % 的 CB 链归 §9.9 深域）。
    // kill-switch `ZW_FLEX_SPECIFIED_SUGGESTION=0`。
    if (is_flex_row_item || is_flex_col_item)
        && std::env::var("ZW_FLEX_SPECIFIED_SUGGESTION").as_deref() != Ok("0")
        && matches!(computed.writing_mode, WritingModeValue::HorizontalTb)
        && let Some(LengthValue::Percentage(pct)) = Some(&computed.width)
        && let Some(parent_id) = doc.parent_node(dom_id)
        && let Some(ps) = styles.get(&parent_id)
        && let LengthValue::Px(cw) = ps.width
        && cw.is_finite()
        && cw > 0.0
    {
        let specified = (*pct as f32 / 100.0) * cw as f32;
        if specified > 0.0 {
            taffy_style.min_size.width = taffy::style::Dimension::length(specified);
        }
    }

    // R4055（css-contain-1 §containment-size + HTML §attributes-for-embedded-content-and-images）：
    // contain:size 只抑制 **content-based**（auto）尺寸；attr 双值齐备时 HTML dimension
    // attributes 经 `aspect-ratio: auto w/h` 提供 **transferred（spec suggested）比例**，
    // 非 content 尺度，不折叠（007：img 60×60 + `width:100px; height:auto; contain:size`
    // 应 100×100，h 折 0 错）。布局层窄臂：仅在 contain:size + CSS 宽 definite Px + CSS 高
    // auto 三门齐备时，把 definite 宽 × attr 比写为 definite 高——**不经 computed
    // aspect_ratio**（R4055-N 教训：hint 注入会全链激活 R3997/R4006/tree.rs 比消费方）。
    // 其余 contain:size 路径维持 R2429 早返回（013 无 attr，不受影响）。
    // R5153：+ canvas——HTML §attributes-for-embedded-content-and-images：canvas 的
    // width/height 属性**只**映射 aspect ratio（不映射 CSS 宽高，canvas-contain-size
    // assert 即此语义），本臂只消费比值，语义恰合（20×20 attrs + width:100px +
    // contain:size 应 100×100）。
    // kill-switch `ZW_CONTAIN_ATTR_RATIO=0`。
    if computed.contain.has_size()
        && std::env::var("ZW_CONTAIN_ATTR_RATIO").as_deref() != Ok("0")
        && (tag == "img" || tag == "canvas")
        && matches!(computed.width, LengthValue::Px(w) if w.is_finite() && w > 0.0)
        && matches!(computed.height, LengthValue::Auto)
        && let (Some(aw), Some(ah)) = (
            elem.get_attribute("width")
                .and_then(|v| v.parse::<f32>().ok().filter(|n| n.is_finite() && *n > 0.0)),
            elem.get_attribute("height")
                .and_then(|v| v.parse::<f32>().ok().filter(|n| n.is_finite() && *n > 0.0)),
        )
        && let LengthValue::Px(css_w) = computed.width
    {
        let transferred_h = css_w as f32 * (aw / ah);
        if transferred_h.is_finite() && transferred_h > 0.0 {
            taffy_style.size.width = taffy::style::Dimension::length(css_w as f32);
            taffy_style.size.height = taffy::style::Dimension::length(transferred_h.max(0.5));
            return;
        }
    }
    // R2429：`contain: size`（CSS Containment 1）——元素按「无内容」sized，替换元素固有尺寸
    // 须忽略（intrinsic size → 0）。converter（mod.rs:123 `contain.has_size()`）已把 auto 尺寸
    // 解析为 0（含 contain-intrinsic-size 覆盖），此处若再用固有尺寸覆盖会把 0 拉回 intrinsic，
    // 破坏 size containment（driving：css-contain/contain-size-013 `<img contain:size padding:50>`
    // 固有 60×60 应按 padding-only=100×100，非 160×160）。故 size containment 时早返回，让
    // converter 的 contain:size 处理（含 CIS）生效。
    if computed.contain.has_size() {
        return;
    }
    // R2440：`aspect-ratio: auto <ratio>` —— `auto` 优先 replaced 元素的固有比（CSS Sizing 4
    // §aspect-ratio），显式 <ratio> 仅在无固有比时 fallback。converter 已把显式 ratio 写入
    // taffy_style.aspect_ratio；此处 auto + 有 decoded 固有尺寸时覆盖为固有比（如 img 固有 1:1
    // + `auto 10/1` 应按 1:1 而非 10/1）。无固有尺寸（img_intrinsic_sizes 缺失）则保留显式 ratio。
    // R4160：固有比来源扩展到 ratio-only（viewBox 比，img_intrinsic_ratios）——`auto` 的
    // 「自然宽高比」含无确定固有维的 replaced 元素（replaced-element-020：object data=SVG
    // viewBox 1:1 + `auto 5/1` + width:100px 应 100×100，旧按显式 5/1 渲 100×20）。ratios
    // 优先于 sizes（更具体的自然比；sizes 分支 iw/ih 与 ratios 一致时不敏感）。
    if std::env::var("ZW_ASPECT_AUTO").as_deref() != Ok("0") && computed.aspect_ratio_auto {
        if let Some(&ratio) = img_intrinsic_ratios.get(&dom_id)
            && ratio > 0.0
        {
            taffy_style.aspect_ratio = Some(ratio);
        } else if let Some(&(iw, ih)) = img_intrinsic_sizes.get(&dom_id)
            && ih > 0.0
            // R5411（CSS Sizing 4 §4.1 natural aspect ratio）：no-ratio SVG 无自然比
            //（CSS §10.3.2）——bogus 解码 pixmap（usvg 100×100 默认）与 no_ratio 并存
            // 时不得作比注入（flex-start item w 300 × ar 1 → h 300，应 300×150）。
            // kill-switch 同 R5411 包 `ZW_FLEX_NO_RATIO_ITEM=0`。
            && (std::env::var("ZW_FLEX_NO_RATIO_ITEM").as_deref() == Ok("0")
                || !img_intrinsic_no_ratio.contains_key(&dom_id))
        {
            taffy_style.aspect_ratio = Some(iw / ih);
        }
    }
    let is_attr_only_replaced = tag == "embed" || tag == "object" || tag == "applet";

    // https://html.spec.whatwg.org/multipage/embedded-content.html#dimension-attributes
    // CSS Viewport 1 §4.2: HTML width/height 固有像素尺寸随 effective_zoom 缩放。
    let attr_zoom = if zero_style_system::zoom::is_zoomed(computed.effective_zoom) {
        computed.effective_zoom
    } else {
        1.0
    };
    let attr_w = elem
        .get_attribute("width")
        .and_then(|v| v.parse::<f32>().ok().filter(|n| n.is_finite()))
        .map(|w| w * attr_zoom);
    let attr_h = elem
        .get_attribute("height")
        .and_then(|v| v.parse::<f32>().ok().filter(|n| n.is_finite()))
        .map(|h| h * attr_zoom);

    // R1683：embed/object/applet 仅消费 HTML width/height 属性；无属性时保持原行为。
    // img/canvas 走 SVG data URI 回退填补缺失侧。
    // R4159：无属性但有解码固有尺寸信号（img_intrinsic_sizes/no_ratio 任一已注入，
    // pipeline build_img_intrinsic_all 的 object/embed/applet 臂）时不早退——下落 _ =>
    // 分支按真实解码信号 sizing（HTML §4.8 replaced sizing：固有尺寸语义与 img 同）。
    // 仍无解码信号时保持 R1683 早退（无 300×150 默认 ripple，零回归）。
    let (attr_w, attr_h) = if is_attr_only_replaced {
        match (attr_w, attr_h) {
            (Some(w), Some(h)) if w > 0.0 && h > 0.0 => (attr_w, attr_h),
            _ if img_intrinsic_sizes.contains_key(&dom_id) || img_intrinsic_no_ratio.contains_key(&dom_id) => {
                (None, None)
            }
            _ => return,
        }
    } else {
        match (attr_w, attr_h) {
            (Some(w), Some(h)) => (Some(w), Some(h)),
            _ => {
                let (svg_w, svg_h) = extract_svg_data_uri_size(elem);
                (attr_w.or(svg_w), attr_h.or(svg_h))
            }
        }
    };

    // R5539：CSS 指定比折算旗（见 R3800 表调用后的清比臂）。
    let mut r5538_ar_folded = false;
    // k213：scoped 传递已写终值旗（R3800 表跳过——表把存储 size 当 content 固有
    // 折 frame ＋按残留比重推，会对本臂 border-box 终值双重计数改写）。
    let mut k213_handled = false;
    match (attr_w, attr_h) {
        (Some(w), Some(h)) if w > 0.0 && h > 0.0 => {
            // 两个属性都有：设置固有尺寸（当 CSS 为 auto 时）
            let w = w.max(1.0);
            let h = h.max(1.0);

            // 设置 aspect_ratio（如果 CSS 没有显式设置）。R325：仅当至少一侧 CSS 尺寸为
            // auto 时才设（两侧都显式时 taffy 会强制比例覆盖显式 height，见 _ 分支注释）。
            // R3796：intrinsic 关键字（min/max/fit-content）与 auto 同类（R3794 语义一致）。
            let is_w_autoish = |v: &LengthValue| {
                matches!(
                    v,
                    LengthValue::Auto | LengthValue::MinContent | LengthValue::MaxContent | LengthValue::FitContent(_)
                )
            };
            let css_w_auto = is_w_autoish(&computed.width);
            // k531：height % 经 §10.5 auto 折算（height_pct_auto）与关键字同类——
            // 双 auto 固有尺寸臂按 auto 侧接管。
            let css_h_auto = is_w_autoish(&computed.height) || height_pct_auto;
            if computed.aspect_ratio.is_none() && (css_w_auto || css_h_auto) {
                taffy_style.aspect_ratio = Some(w / h);
            }

            // k213（css-sizing-4 §4.1 preferred aspect ratio scope + §4.2 automatic
            // sizes + §4.4 min/max transfers）：CSS 声明比（裸 <ratio> 或 auto <ratio>）
            // 的 img、恰一轴 CSS definite（含 hint；双 auto 时恰一轴 definite max）——
            // 该轴为 ratio-determining：传递操作数 = used border-box（box-sizing 折算
            // ＋min/max 钳＋content floor max(0, box−frame)）；ratio-dependent 轴按比
            // 传递后各自 floor。scope：裸 <ratio> 传递随 box-sizing 指定盒（border-box
            // → border 单位），auto <ratio> 恒 content 单位（spec「content box
            // dimensions always」）。操作数取 floor 后 used 尺寸（Chrome headless 16/16
            // oracle 钉死：squashed #2 h20→used 40→w 40×2=80、#6 attr 20→used 40→
            // h 80；dimensions #2 border-box h=100/2=50、#3/#4 content 100×2.5+40=290）。
            // 下方 s283/R3796/R4165 近似臂对已处理形跳过（R4165 attr_h+frame 恰在
            // frame_x=0 且属性比=传递比时同值）。kill-switch `ZW_K213=0`。
            // https://drafts.csswg.org/css-sizing-4/#aspect-ratio
            if std::env::var("ZW_K213").as_deref() != Ok("0") && tag == "img" && computed.aspect_ratio.is_some() {
                let css_w_def = resolve_tree_definite_real_length(&computed.width, computed);
                let css_h_def = resolve_tree_definite_real_length(&computed.height, computed);
                let max_w_def = resolve_tree_definite_real_length(&computed.max_width, computed);
                let max_h_def = resolve_tree_definite_real_length(&computed.max_height, computed);
                let w_plain_auto = matches!(computed.width, LengthValue::Auto);
                let h_plain_auto = matches!(computed.height, LengthValue::Auto);
                // 驱动轴 = 有 CSS 指定的轴（双 auto 时有 definite max 的轴，属性值供
                // 指定值）；driven 轴须 plain Auto——关键字尺寸属 R3796/R5048 域不接。
                let driver_is_h = match (&css_w_def, &css_h_def) {
                    (Some(_), None) if h_plain_auto => Some(false),
                    (None, Some(_)) if w_plain_auto => Some(true),
                    (None, None) if w_plain_auto && h_plain_auto => match (&max_w_def, &max_h_def) {
                        (Some(_), None) => Some(false),
                        (None, Some(_)) => Some(true),
                        _ => None,
                    },
                    _ => None,
                };
                if let Some(driver_is_h) = driver_is_h
                    && let Some(ratio) = if computed.aspect_ratio_auto {
                        // auto <ratio>：R2440 已换自然比（无解码时为 converter 指定比）
                        taffy_style.aspect_ratio
                    } else {
                        computed.aspect_ratio
                    }
                    .filter(|&r| r > 0.0)
                {
                    let (fx, fy) = frame_size(computed);
                    let border_of = |v: f32, f: f32| match computed.box_sizing {
                        zero_style_system::property::types::BoxSizingValue::BorderBox => v,
                        _ => v + f,
                    };
                    // determined 轴：CSS 指定值（双 auto max 形回落 attr CSS 值）→
                    // 钳 min/max → floor content≥0（border ≥ frame）。
                    let (drv_border, drv_frame, drn_frame, driven_is_w) = if driver_is_h {
                        let mut b = border_of(css_h_def.unwrap_or(h).max(0.0), fy);
                        if let Some(mn) = resolve_tree_definite_real_length(&computed.min_height, computed) {
                            b = b.max(border_of(mn, fy));
                        }
                        if let Some(mx) = max_h_def {
                            b = b.min(border_of(mx, fy));
                        }
                        (b.max(fy), fy, fx, true)
                    } else {
                        let mut b = border_of(css_w_def.unwrap_or(w).max(0.0), fx);
                        if let Some(mn) = resolve_tree_definite_real_length(&computed.min_width, computed) {
                            b = b.max(border_of(mn, fx));
                        }
                        if let Some(mx) = max_w_def {
                            b = b.min(border_of(mx, fx));
                        }
                        (b.max(fx), fx, fy, false)
                    };
                    let content_scope = computed.aspect_ratio_auto;
                    let mut drn_border = if content_scope {
                        let drv_content = (drv_border - drv_frame).max(0.0);
                        let drn_content = if driven_is_w {
                            drv_content * ratio
                        } else {
                            drv_content / ratio
                        };
                        drn_content + drn_frame
                    } else {
                        match computed.box_sizing {
                            zero_style_system::property::types::BoxSizingValue::BorderBox => {
                                if driven_is_w {
                                    drv_border * ratio
                                } else {
                                    drv_border / ratio
                                }
                            }
                            _ => {
                                let drv_content = (drv_border - drv_frame).max(0.0);
                                let drn_content = if driven_is_w {
                                    drv_content * ratio
                                } else {
                                    drv_content / ratio
                                };
                                drn_content + drn_frame
                            }
                        }
                    };
                    {
                        let (mn, mx, f) = if driven_is_w {
                            (
                                resolve_tree_definite_real_length(&computed.min_width, computed),
                                max_w_def,
                                fx,
                            )
                        } else {
                            (
                                resolve_tree_definite_real_length(&computed.min_height, computed),
                                max_h_def,
                                fy,
                            )
                        };
                        if let Some(mn) = mn {
                            drn_border = drn_border.max(border_of(mn, f));
                        }
                        if let Some(mx) = mx {
                            drn_border = drn_border.min(border_of(mx, f));
                        }
                    }
                    drn_border = drn_border.max(drn_frame);
                    let to_css = |v: f32, f: f32| match computed.box_sizing {
                        zero_style_system::property::types::BoxSizingValue::BorderBox => v,
                        _ => (v - f).max(0.0),
                    };
                    if driven_is_w {
                        taffy_style.size.width = taffy::style::Dimension::length(to_css(drn_border, fx));
                        taffy_style.size.height = taffy::style::Dimension::length(to_css(drv_border, fy));
                    } else {
                        taffy_style.size.width = taffy::style::Dimension::length(to_css(drv_border, fx));
                        taffy_style.size.height = taffy::style::Dimension::length(to_css(drn_border, fy));
                    }
                    // 双轴已 definite：清 taffy 残留比（R5539 同语义，防 leaf.rs 比强制
                    // 线以 border 单位再推导）。
                    taffy_style.aspect_ratio = None;
                    k213_handled = true;
                }
            }

            // CSS §10 替换元素尺寸：auto 侧从显式侧按固有宽高比推导（而非直接用 HTML
            // 绝对值）。仅当两侧 CSS 都 auto 时用 HTML 固有尺寸；一侧显式（可为 %）时，
            // auto 侧由 taffy 按 aspect_ratio 从显式侧解析后推导。R784：旧实现 auto 侧
            // 无条件设为 HTML 属性值，致 <canvas width=10 height=10 style="height:100%">
            // 的 width 仍为 HTML 值 10（应按 1:1 比例从 height 100px 推导为 100px）。
            if !k213_handled && css_w_auto && css_h_auto {
                // s283（html-semantics M2）：img 免 attr 直写 definite——width/height
                // 属性已按 HTML dimension attributes 映射 presentational hint
                //（style-system img 臂，author origin (0,0,0)）进级联，可被作者规则
                // 覆盖；computed 双 auto = hint 被作者覆盖（img{width:auto} 场景），
                // attr 直写会压回被覆盖值（implicit-sizes-ignores-width：
                // img{width:auto} 与 inline style="width:auto" 均被二次入场压回
                // attr 400 实证——规范语义 attrs 只经 hint + aspect-ratio 两通道，
                // 绝不直写 used size）。auto 态改注入密度折算固有尺寸（与无属性
                // `_` 臂 img_intrinsic_sizes 同通道；无固有信号保持 auto = 容器宽
                // 回落）。无作者覆盖时 computed 即 hint Px，本臂不达（taffy definite
                // 同值零回归）；canvas/embed/object 等无 hint 通道，维持 attr 直写。
                // https://html.spec.whatwg.org/multipage/rendering.html#dimension-attributes
                if tag != "img" {
                    stored_is_content_intrinsic = true;
                    // R5538（css-sizing-4 §4.1）：CSS 指定 aspect-ratio（非 `auto <ratio>`，
                    // R2429 域已由上方臂改写 taffy ar）时双 auto 轴按指定比推导 used 高
                    // h = w/r——attr 只供自然比；双 definite attr 值会压住 taffy 比传送
                    //（canvas 15×15 + aspect-ratio:2 应 15×7.5，旧写 15×15）。
                    let css_ar = if computed.aspect_ratio_auto {
                        None
                    } else {
                        computed.aspect_ratio.filter(|&r| r > 0.0)
                    };
                    if let Some(r) = css_ar {
                        // R5539：指定比已折算进 definite 双轴，置旗清 taffy 残留比
                        //（R3800 表调用后清比臂；不清则 taffy 比再推导踩表解，043 B/C 群）。
                        r5538_ar_folded = true;
                        taffy_style.size.width = taffy::style::Dimension::length(w);
                        // R5539b：比推导高写整（cssom-view §offsetWidth/Height 返回取整尺寸）。
                        // 旧链 taffy 残留比再推导自身整化（无约束臂 round→15/2=7.5 传 8.00，
                        // 带 max 臂 floor→7.00，043 R 群 7/8 分岔根因）；R5539 清残留比后
                        // 7.5 直落 DOM 几何 floor 层＝14 案 P2F。写入即 round(0.5 up) 保旧
                        // 整化语义且方向恒一；B/C 群表解全整不受扰，pC/pD 由 Z 车道另行挂账。
                        // FIXME(cssom-view): 几何层应统一 round 而非 floor，整化宜后置。
                        taffy_style.size.height = taffy::style::Dimension::length((w / r).round().max(0.5));
                    } else {
                        taffy_style.size.width = taffy::style::Dimension::length(w);
                        taffy_style.size.height = taffy::style::Dimension::length(h);
                    }
                } else if let Some(&(iw, ih)) = img_intrinsic_sizes.get(&dom_id) {
                    stored_is_content_intrinsic = true;
                    taffy_style.size.width = taffy::style::Dimension::length(iw.max(1.0));
                    taffy_style.size.height = taffy::style::Dimension::length(ih.max(1.0));
                }
            } else if css_w_auto && !css_h_auto {
                // R3796（css-sizing-3 §5.2 + csswg #12333）：width content 关键字 + height
                // 显式 + max-height content 关键字——max-content 高 = 固有宽 / 属性比
                //（replaced-element-048：canvas 100×50 + width:max-content + height:500 +
                // max-height:max-content → max-content 高 = 100/(100/50)=50？ar:1 覆盖 →
                // eff_ratio 用 CSS ar 1 → 100。钳 500→100，width=100×1）。eff_ratio 在此
                // 作用域为属性比 w/h；CSS aspect-ratio 已设 taffy_style.aspect_ratio，
                // taffy 再按其从 width 反推——故此处 width 设固有宽 100，height 设钳后值。
                let max_height_kw = matches!(
                    computed.max_height,
                    LengthValue::MinContent | LengthValue::MaxContent | LengthValue::FitContent(_)
                );
                // R5048（css-sizing-4 §4.1 + csswg #12333）：min-height content 关键字 =
                // max-content 传送值**地板**——与 max_height_kw 的钳制对称（CSS2 §10.4 min
                // 胜 max）。converter 把 min-height:max-content 映射 length(0)（地板全丢，
                // replaced-element-047：canvas 100×50 + width:max-content + height:0 +
                // min-height:max-content + ar 1 应 100×100，旧 100×0 红透）：传送值 =
                // 固有宽 / 比，height 取 max(definite, 传送值)，width 设固有宽。
                let min_height_kw = matches!(
                    computed.min_height,
                    LengthValue::MinContent | LengthValue::MaxContent | LengthValue::FitContent(_)
                );
                if max_height_kw || min_height_kw {
                    let css_ar = computed.aspect_ratio.unwrap_or(w / h);
                    let max_content_h = w / css_ar;
                    let used_h = if min_height_kw {
                        resolve_tree_definite_real_length(&computed.height, computed)
                            .unwrap_or(0.0)
                            .max(max_content_h)
                    } else {
                        max_content_h
                            .min(resolve_tree_definite_real_length(&computed.height, computed).unwrap_or(f32::INFINITY))
                    };
                    taffy_style.size.height = taffy::style::Dimension::length(used_h.max(0.5));
                    taffy_style.size.width = taffy::style::Dimension::length(w.max(0.5));
                }
            } else if !k213_handled
                && css_h_auto
                && matches!(
                    computed.box_sizing,
                    zero_style_system::property::types::BoxSizingValue::BorderBox
                )
            {
                // R4165（css-sizing-4 §5.3.1 + HTML dimension attributes）：属性尺寸 =
                // natural（content）尺寸，box-sizing:border-box 不改写自然尺寸——
                // height auto 时 used content 高 = 属性自然高（attr 比从 width 推导），
                // taffy border-box 高须补垂直 frame（replaced-element-037：attr 200×100 +
                // border-box + padding-top 50 应 content 200×100 / 总高 150；旧按 border-box
                // 100 → content 50 压扁）。仅垂直 frame 存在时需要平移（无 frame 时
                // border-box == 自然维，写不写同值）。
                let fh = frame_size(computed).1;
                if fh > 0.5 {
                    taffy_style.size.width = taffy::style::Dimension::length(w);
                    taffy_style.size.height = taffy::style::Dimension::length(h + fh);
                    taffy_style.aspect_ratio = None;
                }
            }
            // 一侧 auto、一侧显式：不设 auto 侧尺寸，taffy 按 aspect_ratio 推导
        }
        (Some(w), None) if w > 0.0 => {
            // 仅有 width：设置宽度，高度由 aspect_ratio 推导
            // R5421（html-semantics M2 s292 + CSS Sizing 4 §4.1 natural aspect ratio）：
            // no-ratio img（SVG 无 viewBox、仅单位 width attr）无自然比——bogus 解码
            // pixmap（usvg attr 默认尺寸）不得作比注入（density-vs-zoom "intrinsic width
            // only: baseline"：width=60 SVG 应 60×150，bogus 比 60/100 → 60×100）。
            // 同 R5411 形态，独立 kill-switch `ZW_NORATIO_ATTR_GUARD=0`。
            let noratio_img = tag == "img"
                && img_intrinsic_no_ratio.contains_key(&dom_id)
                && std::env::var("ZW_NORATIO_ATTR_GUARD").as_deref() != Ok("0");
            if computed.aspect_ratio.is_none() {
                // R2172：SVG data URI unitless width attr（`extract_svg_data_uri_size` 解析
                // '200' 命中此分支，区别于 '50px' 解析失败落 img_intrinsic_sizes 分支）须补设
                // aspect_ratio（从 decoded intrinsic 比），否则替换元素 cross 维 = 0（img-row-010
                // 200×0；img-row-011 等）。仅 CSS aspect-ratio 未设 + 至少一侧 auto + decoded
                // intrinsic 可用时。kill-switch ZW_SVG_ATTR_AR=0。
                // k531：height % 经 §10.5 auto 折算入本条件；比源缺 sizes（ratio-only SVG
                // 无确定固有维，svg-in-img-percentage viewBox 形）时落 img_intrinsic_ratios
                //（CSS §10.3.2 ratio-only 信号）——D 案 taffy 比传送 h = w/r = 200。
                if (matches!(computed.width, LengthValue::Auto)
                    || matches!(computed.height, LengthValue::Auto)
                    || height_pct_auto)
                    && !noratio_img
                    && std::env::var("ZW_SVG_ATTR_AR").as_deref() != Ok("0")
                {
                    let decoded_ratio = match img_intrinsic_sizes.get(&dom_id) {
                        Some(&(iw, ih)) if ih > 0.0 => Some(iw / ih),
                        _ => img_intrinsic_ratios.get(&dom_id).copied().filter(|&r| r > 0.0),
                    };
                    if let Some(r) = decoded_ratio {
                        taffy_style.aspect_ratio = Some(r);
                    }
                }
                // s283：img 免 attr 直写——width 属性经 presentational hint 进级联，
                // computed Auto = 作者已覆盖；auto 态改注入固有宽（同 `_` 臂
                // img_intrinsic_sizes 通道，密度折算固有 = spec replaced auto
                // sizing），无固有信号保持 auto；R2172 aspect_ratio 注入保留 =
                // attrs 只喂比例的规范语义半边。canvas 等无 hint 通道维持 attr 直写。
                // https://html.spec.whatwg.org/multipage/rendering.html#dimension-attributes
                if matches!(computed.width, LengthValue::Auto) {
                    if tag != "img" {
                        taffy_style.size.width = taffy::style::Dimension::length(w.max(1.0));
                    } else if noratio_img
                        && let Some(&(nw, _)) = img_intrinsic_no_ratio.get(&dom_id)
                        && let Some(nw) = nw
                        && nw > 0.0
                    {
                        // s292 L1：no-ratio img 固有宽取 no_ratio 真维——sizes 表此形态
                        // 存 bogus pixmap（R3760 零维 viewBox 早退 1×1 / usvg attr 默认
                        // 尺寸），sizes 注入把 SVG width 60 压成 1（naturalWidth 语料
                        // vb0w 面实证 1×150；no_ratio 维已密度折算，同通道口径）。
                        taffy_style.size.width = taffy::style::Dimension::length(nw.max(1.0));
                    } else if let Some(&(iw, _)) = img_intrinsic_sizes.get(&dom_id)
                        && iw > 0.0
                    {
                        taffy_style.size.width = taffy::style::Dimension::length(iw.max(1.0));
                    }
                }
                // R5421：no-ratio img 缺轴（CSS auto）落 default object size 对应轴
                //（SVG 无比不传送：width-only → 高 150，同 shim natural dims w-only
                // → (w,150) 口径；https://html.spec.whatwg.org/multipage/rendering.html#
                // replaced-elements 的 default object size 300×150 另半轴）。
                // k531：height % 经 §10.5 auto 折算同入本臂（height:100% + 容器 auto 高
                // → height auto → 无比不传送 → default 150）。no_ratio 真维高优先
                //（svg height attr 200 abs → NoRatio{None,Some(200)} → 高 200；对称臂
                // s292 L1 同口径——sizes 表此形态的 usvg pixmap 高不得经 default 压扁）。
                if noratio_img && (matches!(computed.height, LengthValue::Auto) || height_pct_auto) {
                    let noratio_h = img_intrinsic_no_ratio
                        .get(&dom_id)
                        .and_then(|&(_, nh)| nh)
                        .filter(|&h| h > 0.0);
                    taffy_style.size.height =
                        taffy::style::Dimension::length(noratio_h.unwrap_or(crate::svg_default_size::SVG_DEFAULT_H));
                }
            } else if matches!(computed.width, LengthValue::Auto) {
                if tag != "img" {
                    taffy_style.size.width = taffy::style::Dimension::length(w.max(1.0));
                } else if let Some(&(iw, _)) = img_intrinsic_sizes.get(&dom_id)
                    && iw > 0.0
                {
                    taffy_style.size.width = taffy::style::Dimension::length(iw.max(1.0));
                }
            }
        }
        (None, Some(h)) if h > 0.0 => {
            // 仅有 height：设置高度，宽度由 aspect_ratio 推导
            // R5421：no-ratio img 对称臂（见上分支注记）——kill-switch 同
            // `ZW_NORATIO_ATTR_GUARD=0`。
            let noratio_img = tag == "img"
                && img_intrinsic_no_ratio.contains_key(&dom_id)
                && std::env::var("ZW_NORATIO_ATTR_GUARD").as_deref() != Ok("0");
            if computed.aspect_ratio.is_none() {
                // R2172：对称——SVG unitless height attr 须补设 aspect_ratio（见上分支注释）。
                // k531：比源缺 sizes 时落 img_intrinsic_ratios（同上分支注记）。
                if (matches!(computed.width, LengthValue::Auto)
                    || matches!(computed.height, LengthValue::Auto)
                    || height_pct_auto)
                    && !noratio_img
                    && std::env::var("ZW_SVG_ATTR_AR").as_deref() != Ok("0")
                {
                    let decoded_ratio = match img_intrinsic_sizes.get(&dom_id) {
                        Some(&(iw, ih)) if ih > 0.0 => Some(iw / ih),
                        _ => img_intrinsic_ratios.get(&dom_id).copied().filter(|&r| r > 0.0),
                    };
                    if let Some(r) = decoded_ratio {
                        taffy_style.aspect_ratio = Some(r);
                    }
                }
                // s283：img 免 attr 直写——height 属性经 presentational hint 进级联，
                // computed Auto = 作者已覆盖；auto 态改注入固有高（同上臂注记）。
                // https://html.spec.whatwg.org/multipage/rendering.html#dimension-attributes
                // k531：height % auto 折算同入。
                if matches!(computed.height, LengthValue::Auto) || height_pct_auto {
                    if tag != "img" {
                        taffy_style.size.height = taffy::style::Dimension::length(h.max(1.0));
                    } else if noratio_img
                        && let Some(&(_, nh)) = img_intrinsic_no_ratio.get(&dom_id)
                        && let Some(nh) = nh
                        && nh > 0.0
                    {
                        // s292 L1：对称臂 no_ratio 真维优先（见上分支注记——sizes 表
                        // bogus pixmap 不得经 s283 注入压扁真高）。
                        taffy_style.size.height = taffy::style::Dimension::length(nh.max(1.0));
                    } else if let Some(&(_, ih)) = img_intrinsic_sizes.get(&dom_id)
                        && ih > 0.0
                    {
                        taffy_style.size.height = taffy::style::Dimension::length(ih.max(1.0));
                    }
                }
                // R5421：no-ratio img 对称缺轴（CSS auto）→ 宽落 default object size 宽 300。
                if noratio_img && matches!(computed.width, LengthValue::Auto) {
                    taffy_style.size.width = taffy::style::Dimension::length(crate::svg_default_size::SVG_DEFAULT_W);
                }
            } else if matches!(computed.height, LengthValue::Auto) || height_pct_auto {
                if tag != "img" {
                    taffy_style.size.height = taffy::style::Dimension::length(h.max(1.0));
                } else if let Some(&(_, ih)) = img_intrinsic_sizes.get(&dom_id)
                    && ih > 0.0
                {
                    taffy_style.size.height = taffy::style::Dimension::length(ih.max(1.0));
                }
            }
        }
        _ => {
            // R5001（css-sizing-4 §4.1 + HTML media natural size）：audio 的控件自然尺寸
            //（chromium 300×54 系）在 natural dims 存在时赢过 CSS aspect-ratio——Mozilla
            // 上游 035 正是验证 ar 对 audio 无传递（ref 页无 ar 与 test 页有 ar 须同渲；
            // chromium 探针实测 300×54/100×54/300×100 双页同值）。ZW 无控件 UI：剥 ar
            // 使 test 与 ref 走同一条无 ar sizing 链（035 曾因 taffy ar 对内容 0 高传递
            // 致 test① h=784 ≠ ref 0 → 红）。
            if tag == "audio" {
                taffy_style.aspect_ratio = None;
            }
            // 无 HTML 属性：按解码信号分派。no-ratio / both-abs-sizes / ratio-only 三者互斥
            //（一张图只命中其一；no-ratio 图虽也留在 image_sizes 供背景图读 pixmap 尺寸，
            // 但此处先命中 no_ratio 即跳过 sizes 的 aspect_ratio 逻辑）。
            //
            // no-ratio SVG（CSS §10.3.2）：既无确定固有尺寸也无固有宽高比（width/height
            // 非双绝对且无 viewBox）。usvg 对缺失维的默认值非真实固有尺寸，故**不设
            // aspect_ratio**——auto 侧用真实固有维（若有），否则 default object size
            //（宽 300 / 高 150）。显式 CSS 侧由 converter 处理，min/max 由 taffy 钳制。
            // 驱动案：visudet replaced-elements-{height-20,width-40,max-height-20,max-width-40}。
            if let Some(&(w_opt, h_opt)) = img_intrinsic_no_ratio.get(&dom_id) {
                no_ratio_fired = true;
                let width_auto = matches!(computed.width, LengthValue::Auto);
                // k531：height % 经 §10.5 auto 折算与 auto 同类——双 auto default
                // object size 臂接管（svg-in-img-percentage A/C/F 形）。
                let height_auto = matches!(computed.height, LengthValue::Auto) || height_pct_auto;
                // 不设 aspect_ratio（no-ratio）
                if width_auto && height_auto {
                    // R5411（css-flexbox §9.4 align-stretch + CSS2 §10.3.2）：flex item 的
                    // default object size 只入主轴（flex base 语义）；交叉轴仅在 align-stretch
                    // 确将生效（stretchy + 容器 cross definite——与 sizes 臂 cross_stretch_definite
                    // 同判据）时留 auto 让位 stretch（column item 宽 300 写死阻断 stretch 到容器
                    // 150——flex-svg-no-intrinsic-column-001），非 stretch 形态保持 default
                    // 300/150（CSS2 §10.3.2，align:flex-start 不塌 0）。块流（非 flex item）
                    // 双维 default 不变。kill-switch `ZW_FLEX_NO_RATIO_ITEM=0`。
                    let switch_on = std::env::var("ZW_FLEX_NO_RATIO_ITEM").as_deref() != Ok("0");
                    let cross_is_width = if is_flex_row_item {
                        Some(false)
                    } else if is_flex_col_item {
                        Some(true)
                    } else {
                        None
                    };
                    if switch_on && let Some(cross_width) = cross_is_width {
                        // 交叉轴让位判定：align stretchy（self Stretch / Auto + 容器
                        // Auto/Normal/Stretch）∧ 容器 cross definite（§9.4 stretch 前提）。
                        let cross_will_stretch =
                            doc.parent_node(dom_id).and_then(|p| styles.get(&p)).is_some_and(|ps| {
                                use zero_css_parser::values::AlignmentValue;
                                let stretchy = match computed.align_self {
                                    AlignmentValue::Stretch => true,
                                    AlignmentValue::Auto => matches!(
                                        ps.align_items,
                                        AlignmentValue::Auto | AlignmentValue::Normal | AlignmentValue::Stretch
                                    ),
                                    _ => false,
                                };
                                let container_cross_definite = if cross_width {
                                    resolve_tree_definite_real_length(&ps.width, ps)
                                } else {
                                    resolve_tree_definite_real_length(&ps.height, ps)
                                };
                                stretchy && container_cross_definite.is_some()
                            });
                        // 主轴 default（flex base 语义，flex 算法掌 shrink/stretch）。
                        if cross_width {
                            taffy_style.size.height = taffy::style::Dimension::length(h_opt.unwrap_or(150.0).max(0.5));
                        } else {
                            taffy_style.size.width = taffy::style::Dimension::length(w_opt.unwrap_or(300.0).max(0.5));
                        }
                        if !cross_will_stretch {
                            if cross_width {
                                taffy_style.size.width =
                                    taffy::style::Dimension::length(w_opt.unwrap_or(300.0).max(0.5));
                            } else {
                                taffy_style.size.height =
                                    taffy::style::Dimension::length(h_opt.unwrap_or(150.0).max(0.5));
                            }
                        }
                    } else {
                        // R5418（css-ui-3 §box-sizing + CSS2 §10.3.2/§10.6.2 replaced sizing）：
                        // box-sizing:border-box 只改写**显式声明** width/height 的解释盒；
                        // auto 尺寸（固有维/default object size）恒 content-box 语义（used
                        // width = intrinsic width，即 content 区）。本臂注入的 (w_opt, h_opt)
                        // 是 content 语义（真实固有维或 default 300/150），节点 taffy
                        // box_sizing 已被作者 CSS 设为 BorderBox 时直写会被 taffy 按
                        // border-box 扣 padding/border（box-sizing-008：img border-box +
                        // padding-left 20 + 固有宽 100 → chromium border box 120/content
                        // 100，旧径注入 100 扣成 content 80；t02 padding-bottom 20 +
                        // default 高 150 → chromium bb 170，旧径 130 致第二行整体上移
                        // 20px）。折算 bb = content + frame（frame_size 与 R4165 同源）。
                        // R3801 bb 折算臂不达此处——no-ratio 因 min/max 表假比污染被
                        // 2105 门整体跳表，frame 折算与之无关，就地补齐。显式侧
                        //（width:120 等）converter 已按 bb 语义写入不触碰；flex both-auto
                        // 臂（R5411 主轴/交叉轴让位语义）无驱动案不触碰。
                        // kill-switch `ZW_REPLACED_NORATIO_BB_FOLD=0`。
                        let (base_w, base_h) = (w_opt.unwrap_or(300.0).max(0.5), h_opt.unwrap_or(150.0).max(0.5));
                        if matches!(
                            computed.box_sizing,
                            zero_style_system::property::types::BoxSizingValue::BorderBox
                        ) && std::env::var("ZW_REPLACED_NORATIO_BB_FOLD").as_deref() != Ok("0")
                        {
                            let (fx, fy) = frame_size(computed);
                            taffy_style.size.width = taffy::style::Dimension::length((base_w + fx).max(0.5));
                            taffy_style.size.height = taffy::style::Dimension::length((base_h + fy).max(0.5));
                        } else {
                            taffy_style.size.width = taffy::style::Dimension::length(base_w);
                            taffy_style.size.height = taffy::style::Dimension::length(base_h);
                        }
                    }
                } else if !width_auto && height_auto {
                    // width 显式，height auto → 用真实固有高或 default 150
                    taffy_style.size.height = taffy::style::Dimension::length(h_opt.unwrap_or(150.0).max(0.5));
                } else if width_auto && !height_auto {
                    // R5048（css-sizing-4 §4.1-4.2 + css-sizing-3 §5.1）：height content
                    // 关键字（min/max-content）+ CSS ratio + border-box + 内联 frame>0 +
                    // 自然宽已知——块轴关键字值 = 内联 min/max-content 经比传送，而
                    // border-box 口径的内联关键字值 = 自然宽 + frame（replaced-element-034：
                    // svg 自然宽 50 + padding-left 50 + ar 1/1 + height:min-content 应
                    // 100×100，旧落本臂写宽 50 由 taffy content 口径传送 50×50）。传送高 =
                    // (自然宽 + frame) / ratio，宽 = definite 高传送；清 ratio 防 taffy 按
                    // 自然宽二次传送。content-box / 无 frame / 无自然宽形态保持旧径
                    //（taffy 比传送即 content 口径正确值）。kill-switch
                    // `ZW_REPLACED_KW_BORDER_BOX=0`。
                    let height_kw = matches!(
                        computed.height,
                        LengthValue::MinContent | LengthValue::MaxContent | LengthValue::FitContent(_)
                    );
                    let border_box = matches!(
                        computed.box_sizing,
                        zero_style_system::property::types::BoxSizingValue::BorderBox
                    );
                    let frame_inline = frame_size(computed).0;
                    let kw_ratio = computed.aspect_ratio.filter(|&r| r > 0.0);
                    let h_bb = match (w_opt, kw_ratio) {
                        (Some(nw), Some(r)) => (nw + frame_inline) / r,
                        _ => 0.0,
                    };
                    if height_kw
                        && border_box
                        && frame_inline > 0.5
                        && std::env::var("ZW_REPLACED_KW_BORDER_BOX").as_deref() != Ok("0")
                        && h_bb.is_finite()
                        && h_bb > 0.5
                    {
                        taffy_style.size.height = taffy::style::Dimension::length(h_bb);
                        taffy_style.size.width = taffy::style::Dimension::length(h_bb * kw_ratio.unwrap());
                        taffy_style.aspect_ratio = None;
                    } else {
                        // height 显式，width auto → 用真实固有宽或 default 300
                        taffy_style.size.width = taffy::style::Dimension::length(w_opt.unwrap_or(300.0).max(0.5));
                    }
                }
                // 两侧都显式：由 converter 处理，不干预
            } else if let Some(&(w, h)) = img_intrinsic_sizes.get(&dom_id) {
                stored_is_content_intrinsic = true;
                // both-abs SVG / PNG / JPEG：真固有尺寸（pixmap w/h 有效）。CSS 规范：
                // 替换元素无显式尺寸时使用固有尺寸（intrinsic size）。
                let w = w.max(1.0);
                let h = h.max(1.0);
                // R3794：`width:min-content/max-content/fit-content`（intrinsic 尺寸关键字）
                // 与 auto 同类——均为 content-based sizing。converter 把关键字映射 length(0)
                //（converter:526），旧代码此处 `width_auto` 只认 Auto，关键字落入「两侧都显式」
                // 分支不干预 → img 宽塌缩 0（intrinsic-size-020..025：img height:100px +
                // width:min-content + 固有 1:1，应 transferred 100px，旧渲 0×100；父
                // `width:min/max-content` 收缩测 0 回退满宽）。css-sizing-4 §4.1：transferred
                // size = definite height × 固有比，min/max-content 关键字按 transferred 解析。
                let width_auto = matches!(
                    computed.width,
                    LengthValue::Auto | LengthValue::MinContent | LengthValue::MaxContent | LengthValue::FitContent(_)
                );
                let height_auto = matches!(
                    computed.height,
                    LengthValue::Auto | LengthValue::MinContent | LengthValue::MaxContent | LengthValue::FitContent(_)
                ) || height_pct_auto;
                // R325：CSS §10 替换元素——仅当【恰好一侧为 auto】时才用固有宽高比推导该 auto 侧。
                // 两侧都显式时【不得】设 aspect_ratio，否则 taffy 会强制比例，把显式 height
                // 拉到 width 比例（如 <img style="width:200px;height:50px"> 渲染成 200×200
                // 而非 200×50）。object-fit 控制内容如何填充 box，box 尺寸由两侧显式值决定。
                // R2428：两侧都 auto 时下方会把 size.width/height 都设为固有值（等同两侧显式）。
                // 此时若【父非 flex/grid 容器】也不得设 aspect_ratio——taffy 会把 ratio 作用到
                // border-box 宽（含 padding）覆盖显式 height（如 <img padding-right:40> 固有 60×60
                // 渲染成 100×100 非 100×60，css-box/margin-trim replaced 簇）。flex/grid 容器的
                // both-auto 仍需 aspect_ratio 推 main-from-cross（R1366 flex-aspect-ratio-img-row-006）。
                let parent_is_flex_grid = doc.parent_node(dom_id).and_then(|p| styles.get(&p)).is_some_and(|ps| {
                    matches!(
                        ps.display,
                        DisplayValue::Flex | DisplayValue::InlineFlex | DisplayValue::Grid | DisplayValue::InlineGrid
                    )
                });
                let needs_ar = (width_auto ^ height_auto) || (width_auto && height_auto && parent_is_flex_grid);
                if computed.aspect_ratio.is_none() && needs_ar {
                    taffy_style.aspect_ratio = Some(w / h);
                }
                // R4996（css-flexbox §9.2.1 + css-sizing-4 §4.1）：flex item 主轴 % 对 indefinite
                // 容器主轴不可解析 → 按 auto（content-based）处理；taffy §9.2.3.B 需 aspect_ratio
                // 才能由 definite cross 传递 flex base。chromium flex-aspect-ratio-img-column-004：
                // column 容器 height auto（min-height:500）+ img width:100%; height:100% 固有 2:1
                // → h=50（旧无 ar → base=measure 0 → 高塌 0）。
                // 仅 flex 语境 + CSS 比未设 + 固有维有效；% cross 对 definite 容器轴照常解析。
                if computed.aspect_ratio.is_none()
                    && w > 0.0
                    && h > 0.0
                    && let Some(parent_style) = doc
                        .parent_node(dom_id)
                        .and_then(|p| styles.get(&p))
                        .filter(|ps| matches!(ps.display, DisplayValue::Flex | DisplayValue::InlineFlex))
                {
                    let parent_is_column = matches!(
                        parent_style.flex_direction,
                        FlexDirectionValue::Column | FlexDirectionValue::ColumnReverse
                    );
                    let main_unresolvable = if parent_is_column {
                        matches!(computed.height, LengthValue::Percentage(_))
                            && resolve_tree_definite_real_length(&parent_style.height, parent_style).is_none()
                    } else {
                        matches!(computed.width, LengthValue::Percentage(_))
                            && resolve_tree_definite_real_length(&parent_style.width, parent_style).is_none()
                    };
                    if main_unresolvable {
                        taffy_style.aspect_ratio = Some(w / h);
                    }
                }
                // CSS §10.3/§10.6 替换元素：一侧显式、另一侧 auto 时，auto 侧按
                // 固有宽高比从显式侧推导（而非用固有绝对值）。旧实现把 auto 侧直接设为
                // 固有绝对值（如 width:80px 的正方形 SVG 渲染成 80×441 而非 80×80），
                // 致真实页面 logo（仅设 width 或 height）严重变形（wintertc logo 巨高）。
                //
                // R976：CSS `aspect-ratio` 优先于固有宽高比（css-sizing-4 §4）。auto 侧须按
                // **有效比例**（CSS aspect-ratio 若设，否则固有 w/h）推导。旧实现恒用固有
                // w/h，致 `<img style="block-size:55vw;aspect-ratio:2/1">`（固有 8×16）的 width
                // 被算成 440×(8/16)=220 而非 440×2=880（nested-grid-item-block-size-001 64% diff）。
                // R2441：aspect-ratio `auto <ratio>` 组合（CSS Sizing 4 §aspect-ratio）——`auto`
                // 优先 replaced 固有比。本分支已有 decoded 固有 (w,h)（外层 img_intrinsic_sizes.get），
                // 故 auto 时 eff_ratio=w/h（固有），显式 <ratio> 仅在无固有比时 fallback（本分支不达）。
                // 否则沿用显式 aspect_ratio（R976 优先于固有比）或回落固有。
                let eff_ratio = if computed.aspect_ratio_auto {
                    w / h
                } else {
                    computed.aspect_ratio.unwrap_or(w / h)
                }; // width/height
                // R3794：width 关键字纳入 auto 类后，both-auto 分支的 raw intrinsic (1×1)
                // 会抢先于 min-size 传输语义。replaced-aspect-ratio-intrinsic-size-001
                //（img 1×1 + min-height:100 + width:max-content 应 100×100）：CSS §4.1——height
                // 不确定时 transferred size 由 definite min block size 传输。min 是**地板**：
                // 只抬不降（replaced-elements-min-height-20：SVG 固有 50×25 + min-height:20
                // 地板 no-op，保持 50×25——floor 低于固有不得缩）。taffy 0.7 对 replaced 关键字宽
                // length(0) 不做此推导。
                let transferred = [
                    resolve_tree_definite_real_length(&computed.min_height, computed).map(|mh| (mh, mh * eff_ratio)),
                    resolve_tree_definite_real_length(&computed.min_width, computed).map(|mw| (mw / eff_ratio, mw)),
                ]
                .into_iter()
                .flatten()
                .max_by(|a, b| a.0.total_cmp(&b.0));
                if width_auto && height_auto {
                    // R3794：flex item 判定不依赖上面的 HorizontalTb 门（vertical-lr 容器也走
                    // 此臂——col-008：vertical-lr flex 容器的 img 若落 min-transfer 臂会误传
                    // 输）。
                    let parent_is_flex_item_ctx = doc
                        .parent_node(dom_id)
                        .and_then(|p| styles.get(&p))
                        .is_some_and(|ps| matches!(ps.display, DisplayValue::Flex | DisplayValue::InlineFlex));
                    if is_flex_row_item || is_flex_col_item || parent_is_flex_item_ctx {
                        // flex item 保留旧行为：both-auto 直接设 raw intrinsic（flex base 语义
                        // 由 flex 算法处理；不写 definite 会让 flex-aspect-ratio-img-row-003 类
                        // item 塌 h=0）。min transfer 不做——min-width/min-height 是 flex base
                        // 的 floor 非 base 本身（row-007：写 definite 会把 base 抬到 min，
                        // flex:1 grow 越过 floor，img 150 应 100）。
                        // R4996（css-sizing-4 §4.1 ratio 作用于 content box）：替换 item 带
                        // padding/border（frame>0）时，taffy 把 aspect_ratio 施于 **border-box**
                        //（leaf `height = max(h, w/ratio)` + flex 传递均按 bb）→ 内容比失真：
                        // img-column-013（border-top 50 + 固有 100×50，taffy 传递 bb cross 100 →
                        // main 200，chromium 100）、img-row-009（border-left 50 + min.main 地板
                        // 100 → leaf 反推 cross 200，chromium 100×100）。修：frame 折入显式
                        // border-box 尺寸（main = iw+frame_h / cross = ih+frame_v）并清 ratio，
                        // 传递语义由显式尺寸承载。无 frame 时 ratio 语义自洽，维持原路径。
                        let frame_px =
                            |p: &LengthValue,
                             bd_w: &LengthValue,
                             bd_s: &zero_style_system::property::types::BorderStyleValue| {
                                let bd = if matches!(
                                    bd_s,
                                    zero_style_system::property::types::BorderStyleValue::None
                                        | zero_style_system::property::types::BorderStyleValue::Hidden
                                ) {
                                    0.0
                                } else {
                                    resolve_tree_definite_real_length(bd_w, computed).unwrap_or(0.0)
                                };
                                resolve_tree_definite_real_length(p, computed).unwrap_or(0.0) + bd
                            };
                        let frame_h = frame_px(
                            &computed.padding_left,
                            &computed.border_left_width,
                            &computed.border_left_style,
                        ) + frame_px(
                            &computed.padding_right,
                            &computed.border_right_width,
                            &computed.border_right_style,
                        );
                        let frame_v = frame_px(
                            &computed.padding_top,
                            &computed.border_top_width,
                            &computed.border_top_style,
                        ) + frame_px(
                            &computed.padding_bottom,
                            &computed.border_bottom_width,
                            &computed.border_bottom_style,
                        );
                        // k38447：stretch 前提判定（align-stretchy ∧ 容器交叉轴 definite）
                        // 提升到 frame 检查外——双 auto 交付门（下方）同用此谓词。
                        let parent_style_for_stretch = doc.parent_node(dom_id).and_then(|p| styles.get(&p));
                        let cross_stretch_definite = parent_style_for_stretch.is_some_and(|ps| {
                            use zero_css_parser::values::AlignmentValue;
                            let stretchy = match computed.align_self {
                                AlignmentValue::Stretch => true,
                                AlignmentValue::Auto => matches!(
                                    ps.align_items,
                                    AlignmentValue::Auto | AlignmentValue::Normal | AlignmentValue::Stretch
                                ),
                                _ => false,
                            };
                            let container_cross_definite = if is_flex_col_item {
                                resolve_tree_definite_real_length(&ps.width, ps)
                            } else {
                                resolve_tree_definite_real_length(&ps.height, ps)
                            };
                            stretchy && container_cross_definite.is_some()
                        });
                        // k38447（css-flexbox-1 §9.2.2.B + §9.4 + css-sizing-4 §aspect-ratio
                        // -size-transfers）：htb flex item 双 auto + 比（固有或 CSS）+
                        // align-stretch + 容器交叉轴 definite + 单行（nowrap）——size 双轴留
                        // auto、仅保留比：stretch 由 taffy §9.4 落交叉，flex base 由 刀⑱
                        // §9.2.2.B 自注入交叉传递（image-as-flexitem-size 003/004 全族：
                        // 40×40 容器 16×16 img 应 40×40）。旧径双轴写 definite 16×16 阻断
                        // stretch/传递，靠引擎 R1364 兜底臂按容器交叉补偿——min/max 通道被
                        // 容器值顶穿（003 max-height:10 应 10×10 渲 40×10）；taffy 原生钳链
                        //（hypothetical main min/max、stretch 钳、刀⑱ 交叉钳）逐通道规范
                        // 对位。flex-start 域不交付：§10.4 联立表解析（001 img7 min{30,34}
                        // 应 34×34）靠旧 definite 写路径承载，taffy 原生通道缺 preferred
                        // 联立传送（实测 001/002 扩展净红）。wrap 多线容器拉伸目标=线交叉
                        // 非容器交叉，同维持旧 definite 路径。kill-switch `ZW_FLEX_AR_STRETCH=0`。
                        let ar_stretch_handoff = cross_stretch_definite
                            && (is_flex_row_item || is_flex_col_item)
                            && taffy_style.aspect_ratio.is_some()
                            && parent_style_for_stretch.is_some_and(|ps| {
                                matches!(ps.flex_wrap, zero_css_parser::values::FlexWrapValue::Nowrap)
                            })
                            && std::env::var("ZW_FLEX_AR_STRETCH").as_deref() != Ok("0");
                        if !ar_stretch_handoff {
                            if frame_h > 0.5 || frame_v > 0.5 {
                                // size 保持 content-box 固有维（taffy ContentBox 下 bb = content + frame）；
                                // 仅剥 ratio——传递语义由 min.main 内容建议（set_replaced_content_suggestion_min）
                                // 承载。例外：cross 轴将被**拉伸到 definite 容器 cross**（align-stretchy +
                                // 容器 cross definite）时保留 ratio——R1364 的 cross 替换 / taffy stretch
                                // 依赖它写 used cross 与 main 传递（flex-minimum-height-flex-items-022：
                                // column 容器 width:100 + border-bottom 99 img，剥 ratio 会让 R1364 缺席、
                                // cross 停在固有宽 1；chromium 拉伸到 100）。
                                if !cross_stretch_definite {
                                    taffy_style.aspect_ratio = None;
                                }
                            }
                            taffy_style.size.width = taffy::style::Dimension::length(w);
                            taffy_style.size.height = taffy::style::Dimension::length(h);
                            // k38447（css2 §10.4 + css-sizing-4 §5.6）：一轴 max definite +
                            // 对轴 max auto → 对轴落传送 max（物理轴向；比值 CSS aspect-ratio
                            // 优先，否则固有）。flex 语境下 taffy 构造期 pre_ar 被本分支的
                            // definite size 写污染，taffy 比传送门（cand.1067）会把 CSS-auto
                            // 轴误判 definite 漏钳（001 img9 max-width:10 → 交叉应随比钳 10，
                            // 渲 16）；此处以 CSS 真值补写。非 flex 语境走 R3800 约束表不接。
                            if is_flex_row_item || is_flex_col_item {
                                let max_w = match &computed.max_width {
                                    LengthValue::Px(mw) if mw.is_finite() && *mw > 0.0 => *mw as f32,
                                    _ => f32::INFINITY,
                                };
                                let max_h = match &computed.max_height {
                                    LengthValue::Px(mh) if mh.is_finite() && *mh > 0.0 => *mh as f32,
                                    _ => f32::INFINITY,
                                };
                                let xfer_ratio = computed
                                    .aspect_ratio
                                    .filter(|r| r.is_finite() && *r > 0.0)
                                    .unwrap_or(w / h);
                                if max_w.is_finite() && !max_h.is_finite() {
                                    taffy_style.max_size.height = taffy::style::Dimension::length(max_w / xfer_ratio);
                                } else if max_h.is_finite() && !max_w.is_finite() {
                                    taffy_style.max_size.width = taffy::style::Dimension::length(max_h * xfer_ratio);
                                }
                            }
                        }
                    } else {
                        // R3794：min transfer——min 是**地板**只抬不降
                        //（replaced-elements-min-height-20：固有 50×25 + min-height:20 保持
                        // 50×25；replaced-aspect-ratio-intrinsic-size-001：1×1 + min-height:100
                        // → 100×100）。
                        // R3801：border-box 跳过 min-transfer——bb 固有 + frame 折算与
                        // min/max 解析由 §10.4 约束表统一处理（transfer 先写约束值会让表
                        // 把 transferred 当固有再叠 frame 双重计数：002 img1 80→100 实证）。
                        let border_box_defer = matches!(
                            computed.box_sizing,
                            zero_style_system::property::types::BoxSizingValue::BorderBox
                        );
                        match transferred {
                            Some((th, tw)) if !border_box_defer && (th > h || tw > w) => {
                                taffy_style.size.height = taffy::style::Dimension::length(th.max(0.5));
                                taffy_style.size.width = taffy::style::Dimension::length(tw.max(0.5));
                            }
                            _ => {
                                taffy_style.size.width = taffy::style::Dimension::length(w);
                                taffy_style.size.height = taffy::style::Dimension::length(h);
                            }
                        }
                    }
                } else if !width_auto
                    && height_auto
                    && let Some(cw) = resolve_tree_definite_real_length(&computed.width, computed)
                {
                    // width 显式，height auto：height = cw / eff_ratio
                    // R1363：flex row item 的 main(width) 可能被 min-size:auto 钳制（如
                    // flex-minimum-width-flex-items-013：width:999 → min 钳到 100）。此处用未钳制
                    // 的 cw(999) 预推 height=500 会设为 definite，致 taffy 不再按钳制后 main 重推，
                    // 且不 stretch 到容器 cross。跳过（留 height auto + aspect_ratio），让 taffy 按
                    // 最终（钳制后）main 推 cross（100/2=50）。仅 flex row + 有 aspect_ratio 时跳过。
                    taffy_style.size.width = taffy::style::Dimension::length(cw);
                    let skip_for_flex_row = is_flex_row_item && taffy_style.aspect_ratio.is_some();
                    // R4163 门：flex item（row 已 skip，column/父 flex 语境同退旧路径——
                    // taffy AR 驱动 transferred-min/cross 推导，清 AR 会断
                    // flex-minimum-height ×4 / img-column-005）；带 definite min/max 约束时
                    // 约束表/taffy 需 AR 重推导（inline-replaced-height-011 min-width 钳宽
                    // 后按比重推高），同样退旧路径。仅无约束非 flex 替换元素走新配对。
                    let has_definite_constraint = [
                        &computed.min_width,
                        &computed.max_width,
                        &computed.min_height,
                        &computed.max_height,
                    ]
                    .iter()
                    .any(|v| resolve_tree_definite_real_length(v, computed).is_some());
                    let parent_is_flex = doc
                        .parent_node(dom_id)
                        .and_then(|p| styles.get(&p))
                        .is_some_and(|ps| matches!(ps.display, DisplayValue::Flex | DisplayValue::InlineFlex));
                    let frame_w = frame_width(computed);
                    // R4165：垂直 frame（037 padding-top）单独存在时同样需要新配对。
                    let frame_h_v = frame_size(computed).1;
                    if !skip_for_flex_row
                        && !(is_flex_row_item || is_flex_col_item || parent_is_flex)
                        && !has_definite_constraint
                        && (frame_w > 0.5 || frame_h_v > 0.5)
                    {
                        // R4163（css-sizing-4 §aspect-ratio + §box-sizing 交互）：
                        // ① `auto <ratio>`（自然比参与）时 ratio 恒按 **content box** 维度配对
                        //（replaced-element-031 1st 注释「aspect-ratio works with content-box
                        // dimensions always」）——cw 为 border-box 解析值时扣减左右
                        // border+padding 得 content 宽（031 1st：50-10=40 → h=40/0.4=100，
                        // 旧按 50 → 125）。
                        // ② 显式 ratio 时按 box-sizing 指定盒配对（css-sizing-4 §4）：
                        // content-box → content 宽（031 2nd：10/0.1=100）；border-box →
                        // border 宽（031 3rd：25/0.25=100）。
                        // ③ 两侧已 definite 后清除 taffy aspect_ratio——taffy 的 ratio 推导
                        // 按 **border dims** 配对（031 2nd 实证：definite (10,100) 仍被
                        // 25/0.1=250 覆写），与上述语义冲突；显式对写定后 AR 无消费。
                        // 配对宽度：border-box 解析宽扣 frame 得 content 宽（仅 auto 语义；
                        // content-box 的 cw 本就是 content 宽，border-box 显式 ratio 直接用
                        // cw 作 border 配对）。
                        // R4165：width 来自 **presentational hint**（HTML width 属性，computed
                        // 宽 == 属性解析值）时 ratio = 自然比 → 恒 content 配对 + taffy
                        // border-box 高补垂直 frame——css-sizing-4 §5.3.1 属性尺寸是
                        // natural（content）尺寸，box-sizing 不改写（037：attr 200×100 +
                        // border-box + padding-top 50 应 content 200×100 / 总高 150，旧按
                        // border 配对 content 压成 50）。attr 缺失或值不等（author CSS）走
                        // 上述 R4163 语义。
                        let attr_natural_pair = {
                            let hint_w = elem
                                .get_attribute("width")
                                .and_then(|v| v.trim().strip_suffix("px").unwrap_or(v.trim()).parse::<f32>().ok())
                                .is_some_and(|aw| aw.is_finite() && (aw - cw).abs() < 0.5);
                            let hint_h = elem.get_attribute("height").is_some();
                            hint_w && hint_h
                        };
                        let auto_content_pair = computed.aspect_ratio_auto
                            && matches!(
                                computed.box_sizing,
                                zero_style_system::property::types::BoxSizingValue::BorderBox
                            );
                        let (_, frame_h_v) = frame_size(computed);
                        if attr_natural_pair {
                            let content_w = if matches!(
                                computed.box_sizing,
                                zero_style_system::property::types::BoxSizingValue::BorderBox
                            ) {
                                (cw - frame_w).max(0.5)
                            } else {
                                cw
                            };
                            let content_h = (content_w / eff_ratio).max(0.5);
                            let derived_h = if matches!(
                                computed.box_sizing,
                                zero_style_system::property::types::BoxSizingValue::BorderBox
                            ) {
                                content_h + frame_h_v
                            } else {
                                content_h
                            };
                            taffy_style.size.height = taffy::style::Dimension::length(derived_h);
                            taffy_style.aspect_ratio = None;
                        } else {
                            let ratio_w = if auto_content_pair { (cw - frame_w).max(0.5) } else { cw };
                            let derived_h = (ratio_w / eff_ratio).max(0.5);
                            taffy_style.size.height = taffy::style::Dimension::length(derived_h);
                            taffy_style.aspect_ratio = None;
                        }
                    }
                } else if width_auto
                    && !height_auto
                    && let Some(ch) = resolve_tree_definite_real_length(&computed.height, computed)
                {
                    // R3796（css-sizing-3 §5.2 + csswg #12333）：height 显式 + max-height 为
                    // content 关键字（max-height:max-content）——max-content 高度 = 固有宽 /
                    // 有效比（width:max-content = 固有宽 100，ar 1 → max-content 高 100）。
                    // definite height 500 先钳到 100，再 transferred width = 100 × 1 = 100
                    //（replaced-element-048：旧无 max-height 解析 → 500×500 红满屏，应
                    // 100×100 绿方块）。仅 width 也为 content 关键字时（该链才有 max-content
                    // 宽 = 固有宽）；flex column item 跳过同 R1363。
                    let max_height_kw = matches!(
                        computed.max_height,
                        LengthValue::MinContent | LengthValue::MaxContent | LengthValue::FitContent(_)
                    );
                    let width_kw = matches!(
                        computed.width,
                        LengthValue::MinContent | LengthValue::MaxContent | LengthValue::FitContent(_)
                    );
                    let used_h = if max_height_kw && width_kw {
                        (w / eff_ratio).min(ch)
                    } else {
                        ch
                    };
                    taffy_style.size.height = taffy::style::Dimension::length(used_h);
                    let skip_for_flex_col = is_flex_col_item && taffy_style.aspect_ratio.is_some();
                    if !skip_for_flex_col {
                        taffy_style.size.width = taffy::style::Dimension::length((used_h * eff_ratio).max(0.5));
                    }
                }
                // 两侧都显式：由 converter 从 CSS 处理，不干预
            }
            // ratio-only / computed-intrinsic SVG（viewBox 宽高比，无确定固有尺寸）。
            // ★ chromium 实测（2026-07-15，visudet replaced-elements 4 变体 + css-flexbox
            // aspect-ratio-intrinsic-007）：viewBox 宽高比 **仅 FLEX transferred-size 用**；
            // **INLINE `<img>`**（CSS2 §10.3.2）不应用 viewBox 比，按 default object size 300×150
            // sizing（height-25-ratio-2.svg 配 width:40 → 40×150，非 40×20）。故按上下文分派：
            if let Some(&ratio) = img_intrinsic_ratios.get(&dom_id)
                && ratio > 0.0
            {
                let width_auto = matches!(computed.width, LengthValue::Auto);
                let height_auto = matches!(computed.height, LengthValue::Auto);
                // R2062：replaced 元素的 max-content/min-content 关键字（CSS §10.6.2/§10.3.2
                // 固有尺寸）。converter 把 MinContent|MaxContent→length(0)，但 ratio-only SVG
                //（仅有 viewBox 比，无确定固有维）+ 另一侧 definite 时，content-keyword 侧应按
                // 固有比从 definite 侧推导（chromium position-absolute-replaced-no-intrinsic-size：
                // img width:100 + height:max-content + viewBox 1:1 → 100×100，非 100×0）。
                // k203：width 裸 fit-content（apply 层映射 FitContent(100%)）承 R1018
                // 塌缩时代 MaxContent admission——替换元素 fit-content ≡ intrinsic
                //（W_min=W_max，公式塌 intrinsic），比×definite 侧 transferred 推导同
                // max-content 行（intrinsic-percent-replaced-033 canvas fit-content 行
                // expected 100/200/50 实证）。height 槽不映射（apply 块轴别名不动）
                // 无需对称收编；显式 fit-content(arg) 非 100% 形不触（R3925 定长域）。
                let width_content_kw = matches!(computed.width, LengthValue::MaxContent | LengthValue::MinContent)
                    || matches!(
                        &computed.width,
                        LengthValue::FitContent(inner)
                            if matches!(
                                inner.as_ref(),
                                LengthValue::Percentage(p) if (*p - 100.0).abs() < f64::EPSILON
                            )
                    );
                let height_content_kw = matches!(computed.height, LengthValue::MaxContent | LengthValue::MinContent);
                if is_flex_row_item || is_flex_col_item {
                    // FLEX：保留 ratio 供 transferred-size（aspect-ratio-intrinsic-007：flex column
                    // → 784×392，cross stretch + main=width/ratio）。★ 不设确定 size——definite size
                    // 阻止 taffy transferred-size ratio-derivation（R980/R991/R992 三证）。
                    if computed.aspect_ratio.is_none() && (width_auto || height_auto) {
                        taffy_style.aspect_ratio = Some(ratio);
                    }
                    let eff_ratio = computed.aspect_ratio.unwrap_or(ratio);
                    if !width_auto
                        && height_auto
                        && let Some(cw) = resolve_tree_definite_real_length(&computed.width, computed)
                    {
                        taffy_style.size.width = taffy::style::Dimension::length(cw);
                        taffy_style.size.height = taffy::style::Dimension::length((cw / eff_ratio).max(0.5));
                    } else if width_auto
                        && !height_auto
                        && let Some(ch) = resolve_tree_definite_real_length(&computed.height, computed)
                    {
                        taffy_style.size.height = taffy::style::Dimension::length(ch);
                        taffy_style.size.width = taffy::style::Dimension::length((ch * eff_ratio).max(0.5));
                    }
                    // both-auto flex：不设确定 size，仅 aspect_ratio（transferred-size 由 taffy 推）。
                } else {
                    // INLINE（非 flex）：R2054 实测 chromium visudet width-40 ref——img6
                    //（RatioOnly ratio=2）配 width:40 → 40×20 = width/ratio，**应用 viewBox 比**
                    //（纠正 decode_svg_bytes / 旧注释「INLINE 不应用比」误判，该误判仅对
                    // ComputedIntrinsic 显式宽度成立但被 R2054 Fix B 推翻）。设 aspect_ratio 让
                    // taffy 从显式侧推 auto 侧；auto+auto 用 default object size 300×150（ratio=2
                    // 时自洽，其他 ratio 仍 300×150——auto+auto ratio-only 的 chromium 精确 size
                    // 如 container-width×ratio 属 §10.3.2 "should" 未定义，此处保守 default）。
                    // k531：height % 经 §10.5 auto 折算入注入门（CSS §10.3.2 固有比传送：
                    // width % 定宽 + 折算 auto 高 → 高 = w/ratio，svg-in-img-percentage
                    // face A；width attr 定值形已由 (Some,None) 臂 R2172 同条件覆盖）。
                    if computed.aspect_ratio.is_none() && (width_auto || height_auto || height_pct_auto) {
                        taffy_style.aspect_ratio = Some(ratio);
                    }
                    if width_auto && height_auto {
                        // R2054 C2：ratio-only auto+auto——chromium visudet all-auto 实测 img6
                        //（ratio-2.svg 无 w/h）在 div width:200 内渲染 200×100 = **父 Px 宽 ×
                        // ratio**（§10.3.2 "should" undefined 的 chromium 非标准行为；default object
                        // size 300×150 会溢出父盒，chromium 收束到父宽）。仅父有 Px 宽时用之
                        //（限 blast radius——auto 父或无父回落 default 300，避免普遍撑满父宽）。
                        // R5421（html-semantics M2 s292 + CSS2 §10.3.4 块级替换元素约束方程）：
                        // used content 宽 = CB content 宽 − 自身水平 frame（margin+border+padding，
                        // margin-box = CB 宽解方程；margin auto used = 0，% margin 相对 CB 宽；
                        // border/padding 复用 frame_size，style none 归零）。naturalWidth
                        // -naturalHeight-width-height SVG viewBox-only 群（740 容器 + 5px
                        // border/margin img → content 720×240，chromium 同值）实证；无 frame
                        // 形态（R2054 C2）逐字节不变。CB 不可解析（fallback 300 default
                        // object size）不减——default 非约束方程解。kill-switch
                        // `ZW_RATIO_CONSTRAINT_FRAME=0`。
                        let container_w = doc
                            .parent_node(dom_id)
                            .and_then(|p| styles.get(&p))
                            .and_then(|s| resolve_tree_definite_real_length(&s.width, s));
                        let mut w = container_w.unwrap_or(300.0);
                        if container_w.is_some() && std::env::var("ZW_RATIO_CONSTRAINT_FRAME").as_deref() != Ok("0") {
                            let margin_px = |m: &LengthValue| -> f32 {
                                match m {
                                    LengthValue::Auto => 0.0,
                                    LengthValue::Percentage(p) => container_w.unwrap_or(0.0) * (*p as f32) / 100.0,
                                    other => resolve_tree_definite_real_length(other, computed).unwrap_or(0.0),
                                }
                            };
                            let (fw, _) = frame_size(computed);
                            w = (w - margin_px(&computed.margin_left) - margin_px(&computed.margin_right) - fw)
                                .max(0.0);
                        }
                        taffy_style.size.width = taffy::style::Dimension::length(w);
                        taffy_style.size.height = taffy::style::Dimension::length((w / ratio).max(0.5));
                    } else if height_content_kw
                        && let Some(cw) = resolve_tree_definite_real_length(&computed.width, computed)
                    {
                        // R2062：height:max-content/min-content + 定宽 + 比 → height = width/ratio
                        //（converter 把 max-content→length(0)，此处显式覆写定高，使 abspos
                        // margin:auto 居中等下游用 definite 高度）。对称分支见下。
                        let r = computed.aspect_ratio.unwrap_or(ratio);
                        taffy_style.size.width = taffy::style::Dimension::length(cw);
                        taffy_style.size.height = taffy::style::Dimension::length((cw / r).max(0.5));
                    } else if width_content_kw
                        && let Some(ch) = resolve_tree_definite_real_length(&computed.height, computed)
                    {
                        // R2062 对称：width:max-content/min-content + 定高 + 比 → width = height*ratio
                        let r = computed.aspect_ratio.unwrap_or(ratio);
                        taffy_style.size.height = taffy::style::Dimension::length(ch);
                        taffy_style.size.width = taffy::style::Dimension::length((ch * r).max(0.5));
                    }
                    // 显式 width + auto height / 显式 height + auto width：不设 auto 侧 default，
                    // taffy 按 aspect_ratio 从显式侧推导（与 image_sizes BothAbs 路径一致）。
                }
            }
        }
    }

    // R5078（CSS2 §10.3.2 + §10.6.2 replaced sizing；HTML iframe default 300×150）：
    // iframe 无固有尺寸——CSS auto 侧走 default object size（300×150）+ HTML
    // width/height 属性：attr px → 定值；attr %（height）相对 CB 高 **可解**（父
    // computed height definite）→ %×CB 高；不可解或无 attr → default 150。CSS 显式
    // 侧不干预；attr 双 px 形态保持旧径（R1683 同门）。
    // driving: inline-block-replaced-height-004（无 attr → 300×150）/ 005（50%×2in
    // =96）/ 007（父高 auto 不可解 → 150）。旧「iframe 等暂无 driving reftest，
    // 不处理」注记由本轮三案清偿。kill-switch `ZW_IFRAME_DEFAULT_SIZE=0`。
    if tag == "iframe" && std::env::var("ZW_IFRAME_DEFAULT_SIZE").as_deref() != Ok("0") {
        let autoish = |v: &LengthValue| {
            matches!(
                v,
                LengthValue::Auto | LengthValue::MinContent | LengthValue::MaxContent | LengthValue::FitContent(_)
            )
        };
        let attr_both_px = attr_w.is_some_and(|w| w > 0.0) && attr_h.is_some_and(|h| h > 0.0);
        if autoish(&computed.width) && autoish(&computed.height) && !attr_both_px {
            let parent_definite_h = doc
                .parent_node(dom_id)
                .and_then(|p| styles.get(&p))
                .and_then(|ps| resolve_tree_definite_real_length(&ps.height, ps));
            let attr_h_raw = elem
                .get_attribute("height")
                .map(|v| v.trim().to_string())
                .filter(|s| !s.is_empty());
            let used_h = if let Some(pct) = attr_h_raw.as_deref().and_then(|s| s.strip_suffix('%')) {
                // % 相对 CB 高：可解 → %×CB；不可解 → default（§10.6.2 → computed auto）
                pct.parse::<f32>()
                    .ok()
                    .filter(|n| n.is_finite() && *n >= 0.0)
                    .zip(parent_definite_h)
                    .map(|(p, cb)| cb * p / 100.0)
            } else {
                attr_h_raw
                    .as_deref()
                    .and_then(|s| s.parse::<f32>().ok())
                    .filter(|n| n.is_finite() && *n > 0.0)
            }
            .unwrap_or(150.0);
            // width attr % 不解析（§10.3.2 % 宽相对 CB 宽；driving 案无此形态，窄门不收）
            let used_w = attr_w.filter(|&w| w.is_finite() && w > 0.0).unwrap_or(300.0);
            // flex item：default size 只入**主轴**（flex base 语义），交叉轴留 auto 保
            // align stretch（行 flex 破坏 stretch 的对比案 = flexbox-iframe-intrinsic-
            // size-001：双 iframe flex:1 stretch 400 高，definite 150 → 40.83% 新红；
            // 「default iframe size 不隐含 aspect ratio/definite cross」正是该案断言）。
            if is_flex_row_item {
                taffy_style.size.width = taffy::style::Dimension::length(used_w.max(0.5));
            } else if is_flex_col_item {
                taffy_style.size.height = taffy::style::Dimension::length(used_h.max(0.5));
            } else {
                taffy_style.size.width = taffy::style::Dimension::length(used_w.max(0.5));
                taffy_style.size.height = taffy::style::Dimension::length(used_h.max(0.5));
            }
            // default object size 回退语义同 no-ratio SVG（R3800：假比会污染 min/max 表）
            no_ratio_fired = true;
        }
    }

    // R3800/R3801（CSS2 §10.4）：min/max 约束违反解析表（ratio 保持重推导）——置于
    // R3794 min-transfer **之前**：以纯净属性/解码固有尺寸起手（transfer 会先用约束改写
    // size，再叠加 frame 折算会双重计数——002 img1 80×80→100×100 实证）。表运行后 size
    // 已合规（≥min ≤max），R3794 的 floor 条件自然 no-op。
    // no-ratio SVG 跳过——其 size 来自 default object size 回退（w0/h0 非真实比，
    // 以假比推导会污染：min-width-80 的 width-50-no-ratio 80×150 被推成 80×240）。
    // flex item 亦跳过——min/max 是 flex base 的钳制非 base 本身，flex 算法（taffy）
    // 语义优先（R3794/R3796 同款边界；row-007 min-width 写 definite 会抬 flex base）。
    let parent_is_flex_ctx = doc
        .parent_node(dom_id)
        .and_then(|p| styles.get(&p))
        .is_some_and(|ps| matches!(ps.display, DisplayValue::Flex | DisplayValue::InlineFlex));
    if !no_ratio_fired && !parent_is_flex_ctx && !k213_handled {
        // k213 已按 box-sizing 口径产出双轴 definite 终值并自行钳过 min/max；表以
        // content 固有起手会双重加 frame ＋按被清比重推，故跳过。
        apply_replaced_min_max_constraint_table(taffy_style, computed, stored_is_content_intrinsic, r5538_ar_folded);
    }
    // R5539（css-sizing-4 §4.1 + CSS2 §10.4）：CSS 指定比已在 R5538 域折算进 definite
    // 双轴（size=(w, w/r)），R3800 表又按指定比解出约束合规 (w2, h1)——taffy style
    // 残留 aspect_ratio（converter R632 直通 CSS 声明）会让 taffy 以钳制轴为基做比
    // 再推导、无视对轴 max（css-sizing-4 §5.1 transferred 约束须按轴钳；CSS2 §10.4
    // 违反表不做比保持重推导）：canvas ar:2 + minw:20/maxh:5 表解 (20,5) 被重推
    // (20,10)（maxh 失咬）、maxw:10/minh:10 表解 (10,10) 被重推 (20,10)（maxw 失咬）
    // 实证。清残留比后 taffy 逐轴独立钳制（表解已合规＝钳制 no-op）。
    // 仅清 CSS ar 折算域：自然比域（R2172/R4161 注入，R5408 回传修正链的绿区）不动。
    if r5538_ar_folded {
        taffy_style.aspect_ratio = None;
    }
    // CSS Flexbox §4.5 / csswg #5663：替换元素 flex item 的 min-size:auto。
    // taffy 0.7 把 leaf flex item 的 auto-min 当作其 definite 主尺寸（width:999→min 999），
    // 致替换 flex item 无法 flex-shrink（flex-minimum-width-flex-items-013 82% diff：
    // img 999×500 溢出 flex width:0 容器，应被 min-width:auto=100 floor 后收缩到 100）。
    // spec：auto-min = min(content suggestion, transferred suggestion)，transferred =
    // 明确 cross size × 固有比。此处仅当父是 flex 容器且有明确 cross size 时计算
    // transferred 并设 min_size.main（row + column 对称，仅水平书写模式）。
    apply_flex_transferred_min_size(
        taffy_style,
        computed,
        doc,
        styles,
        dom_id,
        img_intrinsic_sizes,
        img_intrinsic_no_ratio,
    );
    let grid_eff_ratio = if no_ratio_fired {
        computed.aspect_ratio.filter(|r| r.is_finite() && *r > 0.0)
    } else {
        taffy_style
            .aspect_ratio
            .or_else(|| computed.aspect_ratio.filter(|r| r.is_finite() && *r > 0.0))
            .or_else(|| {
                img_intrinsic_ratios
                    .get(&dom_id)
                    .copied()
                    .filter(|r| r.is_finite() && *r > 0.0)
            })
            .or_else(|| {
                img_intrinsic_sizes
                    .get(&dom_id)
                    .and_then(|&(iw, ih)| (iw > 0.0 && ih > 0.0).then_some(iw / ih))
            })
            .or_else(|| {
                attr_w
                    .zip(attr_h)
                    .and_then(|(aw, ah)| (aw > 0.0 && ah > 0.0).then_some(aw / ah))
            })
    };
    apply_grid_replaced_stretch_override(taffy_style, computed, doc, styles, dom_id, grid_eff_ratio);
}

/// CSS Grid 1 §6.6 / §11.7 + CSS Box Alignment 3 §6.1 + CSSWG #5713
/// (https://drafts.csswg.org/css-grid-1/#grid-item-sizing, https://github.com/w3c/csswg-drafts/issues/5713):
/// 替换元素作为 grid item 且显式声明 `stretch` 对齐时，保留拉伸轴为 `auto` 让 taffy 拉伸填满网格区域：
/// - 双轴显式 stretch（均无 auto margin）：双轴置 `auto` 且清除 `aspect_ratio`（按 CSSWG #5713 忽略纵横比）。
/// - 单轴显式 stretch：拉伸轴置 `auto`；若存在有效纵横比（非 no-ratio），另一 `auto` 轴也置 `auto` 由
///   taffy 按比从拉伸轴推导，并把未显式指定（auto/normal）的对轴对齐设为 `Start`（替换元素 `normal`
///   表现为 `start` 而非 `stretch`）；若无纵横比，另一轴保持固有/默认定值。
fn apply_grid_replaced_stretch_override(
    taffy_style: &mut taffy::Style,
    computed: &ComputedStyle,
    doc: &Document,
    styles: &HashMap<NodeId, ComputedStyle>,
    dom_id: NodeId,
    effective_ratio: Option<f32>,
) {
    use zero_css_parser::values::{AlignmentValue, DisplayValue};
    use zero_style_system::property::types::{JustifyItemsValue, JustifySelfValue};

    if matches!(computed.position, PositionValue::Absolute | PositionValue::Fixed) || computed.contain.has_size() {
        return;
    }
    let Some(parent_style) = doc.parent_node(dom_id).and_then(|p| styles.get(&p)) else {
        return;
    };
    if !matches!(parent_style.display, DisplayValue::Grid | DisplayValue::InlineGrid)
        || parent_style.writing_mode.is_vertical_block_flow()
    {
        return;
    }

    let explicit_justify_stretch = match computed.justify_self {
        JustifySelfValue::Stretch => true,
        JustifySelfValue::Auto => matches!(parent_style.justify_items, JustifyItemsValue::Stretch),
        _ => false,
    };
    let explicit_align_stretch = match computed.align_self {
        AlignmentValue::Stretch => true,
        AlignmentValue::Auto => parent_style.align_items_explicit_stretch,
        _ => false,
    };
    let horiz_no_auto_margin =
        !matches!(computed.margin_left, LengthValue::Auto) && !matches!(computed.margin_right, LengthValue::Auto);
    let vert_no_auto_margin =
        !matches!(computed.margin_top, LengthValue::Auto) && !matches!(computed.margin_bottom, LengthValue::Auto);

    let stretch_w = explicit_justify_stretch && matches!(computed.width, LengthValue::Auto) && horiz_no_auto_margin;
    let stretch_h = explicit_align_stretch && matches!(computed.height, LengthValue::Auto) && vert_no_auto_margin;
    if !stretch_w && !stretch_h {
        return;
    }

    if stretch_w && stretch_h {
        taffy_style.size.width = taffy::style::Dimension::auto();
        taffy_style.size.height = taffy::style::Dimension::auto();
        taffy_style.aspect_ratio = None;
        taffy_style.justify_self = Some(taffy::style::AlignSelf::STRETCH);
        taffy_style.align_self = Some(taffy::style::AlignSelf::STRETCH);
    } else if stretch_w {
        taffy_style.size.width = taffy::style::Dimension::auto();
        taffy_style.justify_self = Some(taffy::style::AlignSelf::STRETCH);
        let align_is_normal_like = match computed.align_self {
            AlignmentValue::Normal => true,
            AlignmentValue::Auto => {
                !parent_style.align_items_explicit_stretch
                    && matches!(
                        parent_style.align_items,
                        AlignmentValue::Auto | AlignmentValue::Normal | AlignmentValue::Stretch
                    )
            }
            _ => false,
        };
        if align_is_normal_like || !vert_no_auto_margin {
            taffy_style.align_self = Some(taffy::style::AlignSelf::START);
        }
        if matches!(computed.height, LengthValue::Auto)
            && let Some(r) = effective_ratio.filter(|r| r.is_finite() && *r > 0.0)
        {
            taffy_style.size.height = taffy::style::Dimension::auto();
            taffy_style.aspect_ratio = Some(r);
        }
    } else {
        taffy_style.size.height = taffy::style::Dimension::auto();
        taffy_style.align_self = Some(taffy::style::AlignSelf::STRETCH);
        let justify_is_normal_like = match computed.justify_self {
            JustifySelfValue::Normal => true,
            JustifySelfValue::Auto => matches!(
                parent_style.justify_items,
                JustifyItemsValue::Auto | JustifyItemsValue::Normal
            ),
            _ => false,
        };
        if justify_is_normal_like || !horiz_no_auto_margin {
            taffy_style.justify_self = Some(taffy::style::AlignSelf::START);
        }
        if matches!(computed.width, LengthValue::Auto)
            && let Some(r) = effective_ratio.filter(|r| r.is_finite() && *r > 0.0)
        {
            taffy_style.size.width = taffy::style::Dimension::auto();
            taffy_style.aspect_ratio = Some(r);
        }
    }
}

/// R3800（CSS2 §10.4）：替换元素 min/max 约束违反解析表。
///
/// taffy 逐轴独立钳制 min/max，不做 ratio 保持重推导（box-sizing-replaced-003 img6：
/// 150×150 + min-w60 max-h75 → taffy 150×75，应 h=75 后 ratio 重推 w=75 → 75×75）。
/// spec：definite min/max 与固有尺寸起手——
///   ① 逐轴钳制（w=clamp(w,minw,maxw)、h 同）；
///   ② 单轴变更时按固有比重推另一轴（w 变 → h=w/r；h 变 → w=h×r）；
///   ③ 重钳另一轴；
///   ④ 组合违反终判（spec 表）：`w>maxw ∧ h<minh → w=maxw, h=minh`；
///      `w<minw ∧ h>maxh → w=minw, h=maxh`。
///
/// 仅 content-box（border-box 约束作用于 border-box 尺寸，需折算 frame——002 簇后续切片）。
/// 仅当至少一轴有 definite 约束时运行；结果设回 taffy size（definite），taffy 钳制成为
/// no-op（结果已合规）。box-sizing-replaced-003 全 20 变体均应收敛 75×75。
fn apply_replaced_min_max_constraint_table(
    taffy_style: &mut taffy::Style,
    computed: &ComputedStyle,
    stored_is_content_intrinsic: bool,
    ar_folded: bool,
) {
    use zero_css_parser::values::LengthValue;
    // 提取 definite min/max（Auto/百分比/关键字/stretch → None）。
    // R5512（css-sizing-4 §5.2 stretch-fit）：stretch 不是 definite 长度——used 值期
    // 对 CB 可用空间解析（converter R4224/R4237 映射 percent(1.0) 交 taffy 钳制 +
    // postprocess stretch 臂做 CB 感知修正）。此处若按 definite 处理会落 other_px
    // 归 0，把替换元素 size 钳到 0.5 地板（canvas/img max-inline-size:stretch 塌
    // 0.5×0.5→11×11 实证）。
    let resolve = |v: &LengthValue| -> Option<f32> {
        match v {
            LengthValue::Auto
            | LengthValue::Percentage(_)
            | LengthValue::MinContent
            | LengthValue::MaxContent
            | LengthValue::FitContent(_)
            | LengthValue::Stretch => None,
            LengthValue::Px(p) if *p == f64::INFINITY => None,
            other => zero_style_system::computed::resolve_length(other, 16.0, None, None)
                .is_finite()
                .then_some(other_px(other)),
        }
    };
    fn other_px(v: &LengthValue) -> f32 {
        match v {
            LengthValue::Px(p) => *p as f32,
            LengthValue::Em(e) => *e as f32 * 16.0,
            LengthValue::Rem(r) => *r as f32 * 16.0,
            LengthValue::Ch(c) => *c as f32 * 8.0,
            _ => 0.0,
        }
    }
    let minw = resolve(&computed.min_width);
    let maxw = resolve(&computed.max_width);
    let minh = resolve(&computed.min_height);
    let maxh = resolve(&computed.max_height);
    let border_box = matches!(
        computed.box_sizing,
        zero_style_system::property::types::BoxSizingValue::BorderBox
    );
    // R3801：border-box 无约束也要做 bb 折算——存储的 content 固有值在 taffy BorderBox
    // 语义下被误当 bb（img0 无约束：content 75 渲成 bb 75 → content 55，应 bb 95）。
    // 仅 width/height CSS 均 Auto（纯固有路径，存储值确为 content 尺寸）——显式 CSS 尺寸
    //（corner-shape-img-border width:200 border-box + border 20）已是 bb 语义，加 frame
    // 会双重计数（240 实证）。
    if minw.is_none() && maxw.is_none() && minh.is_none() && maxh.is_none() {
        let css_dims_auto = matches!(computed.width, LengthValue::Auto) && matches!(computed.height, LengthValue::Auto);
        // stored_is_content_intrinsic：存储 size 须确为 content 固有（attr 双属性或 decoded
        // both-abs）——ratio-only SVG 的 R2054-C2 size 来自容器宽（bb 语义），加 frame 双重
        // 计数（intrinsic-ratio-replaced-box-sizing 100→120 实证）。
        if border_box && css_dims_auto && stored_is_content_intrinsic {
            use zero_style_system::property::types::BorderStyleValue;
            // border 宽度仅计入非 none 边——UA 默认 border-width:medium(3px) +
            // border-style:none 不渲染（001 img0：pad 10 + 假 border 12 → bb 91 应 85）。
            let px = |v: &LengthValue| -> f32 { other_px(v) };
            let bw = |w: &LengthValue, s: &BorderStyleValue| -> f32 {
                if matches!(s, BorderStyleValue::None | BorderStyleValue::Hidden) {
                    0.0
                } else {
                    px(w)
                }
            };
            let fx = px(&computed.padding_left)
                + px(&computed.padding_right)
                + bw(&computed.border_left_width, &computed.border_left_style)
                + bw(&computed.border_right_width, &computed.border_right_style);
            let fy = px(&computed.padding_top)
                + px(&computed.padding_bottom)
                + bw(&computed.border_top_width, &computed.border_top_style)
                + bw(&computed.border_bottom_width, &computed.border_bottom_style);
            if let (Some(iw0), Some(ih0)) = (
                taffy_style.size.width.into_option(),
                taffy_style.size.height.into_option(),
            ) {
                let (bw, bh) = (iw0 + fx, ih0 + fy);
                if (bw, bh) != (iw0, ih0) {
                    taffy_style.size.width = taffy::style::Dimension::length(bw.max(0.5));
                    taffy_style.size.height = taffy::style::Dimension::length(bh.max(0.5));
                }
            }
        }
        return;
    }
    // 起手固有尺寸（内容盒）：此前分支写入的 size（属性/解码固有值）。
    let (Some(iw), Some(ih)) = (
        taffy_style.size.width.into_option(),
        taffy_style.size.height.into_option(),
    ) else {
        return;
    };
    let r = taffy_style.aspect_ratio.unwrap_or(iw / ih);
    if !r.is_finite() || r <= 0.0 {
        return;
    }
    // R3800 算法（CSS2 §10.4 + blink ResolveWidthAndHeight 实践，w→h→w 链式定点）：
    //   w1 = clamp(iw, minw, maxw)
    //   h1 = clamp(w1 / r, minh, maxh)     —— ratio 保持推导，钳入高度约束
    //   w2 = clamp(h1 × r, minw, maxw)     —— 高度钳制破坏 ratio 时宽度随之约束收敛
    // 约束冲突时约束胜过 ratio（blink 同款）；box-sizing-replaced-003 全 20 变体
    // 经该链逐一验算收敛 75×75（img10 300×375 minw75 maxw150 maxh75：
    // w1=150 → h1=187.5→75 → w2=clamp(60,75,150)=75 ✓）。
    //
    // R3801（border-box）：约束作用于 border-box 尺寸（CSS Sizing §5.3 box-sizing）——
    // 固有内容尺寸折算 border-box（+ frame），以 border-box 比走同一链条，结果直接是
    // taffy BorderBox 语义下的 size。box-sizing-replaced-002（pad 5 + border 5 → frame
    // 20/轴；内容 75×75 → bb 95×95，全部 20 约束区间含 95 → 95×95，content 75×75 与
    // ref content-box 75×75 像素一致）。
    let border_box = matches!(
        computed.box_sizing,
        zero_style_system::property::types::BoxSizingValue::BorderBox
    );
    let (iw_used, ih_used, r) = if border_box {
        use zero_style_system::property::types::BorderStyleValue;
        let px = |v: &LengthValue| -> f32 { resolve(v).unwrap_or(0.0) };
        // border 宽度仅计入非 none 边（同上——UA medium/none 不渲染）。
        let bw = |w: &LengthValue, s: &BorderStyleValue| -> f32 {
            if matches!(s, BorderStyleValue::None | BorderStyleValue::Hidden) {
                0.0
            } else {
                px(w)
            }
        };
        let fx = px(&computed.padding_left)
            + px(&computed.padding_right)
            + bw(&computed.border_left_width, &computed.border_left_style)
            + bw(&computed.border_right_width, &computed.border_right_style);
        let fy = px(&computed.padding_top)
            + px(&computed.padding_bottom)
            + bw(&computed.border_top_width, &computed.border_top_style)
            + bw(&computed.border_bottom_width, &computed.border_bottom_style);
        let bb_w = iw + fx;
        let bb_h = ih + fy;
        (bb_w, bb_h, taffy_style.aspect_ratio.unwrap_or(bb_w / bb_h))
    } else {
        (iw, ih, r)
    };
    if !r.is_finite() || r <= 0.0 {
        return;
    }
    let clamp = |v: f32, lo: Option<f32>, hi: Option<f32>| v.min(hi.unwrap_or(f32::INFINITY)).max(lo.unwrap_or(0.0));
    // R5539c（css-sizing-4 §5.1 transferred 约束按轴钳 + CSSOM-View §offsetWidth/Height
    // 取整回显）：折算域（R5538 指定比折算 + R5539b 整高）从折算对 (w_f, h_f) 逐轴钳
    // 出发，仅当某轴钳制**实际改变**该轴时才做对轴比修正（咬合才传导）——旧链
    // w→h→w 无条件比重推（h1 = w1/r）会把折算整高重化为小数（canvas 15×15 ar:2
    // maxw 非咬合形 h 8→7.5，043 表格胞道 floor 7＝P2F 14 案实证）。钳咬合形
    //（B/C 群、maxh/minh 咬合）逐案与旧链同解（整数钳界验算见 claim）；
    // 自然比域维持旧链零扰动。
    let (w, h) = if ar_folded {
        let mut w1 = clamp(iw_used, minw, maxw);
        let mut h1 = clamp(ih_used, minh, maxh);
        if w1 != iw_used {
            // 宽钳咬合：高按比重推（transferred）。宽重传导仅当高约束**咬住传导值**
            //（h1 ≠ w1/r）——不能比 ih_used：折算域 ih_used 已是 R5539b 整高折算值
            //（＝round(iw/r)），传导高与其相等不代表未咬合（042 canvas 2：存储
            // content (50,50)＋bb ih_used=50，宽钳 100→70 后传导高钳 70→50 恰等
            // ih_used → 旧判据漏传导 → 宽悬空 70＝P2F）。
            h1 = clamp(w1 / r, minh, maxh);
            if h1 != w1 / r {
                // 高约束咬住传导值（约束冲突约束胜）：宽按最终比重推
                w1 = clamp(h1 * r, minw, maxw);
            }
        } else if h1 != ih_used {
            // 宽未咬而高钳咬折算对：宽按比重推（约束胜）
            w1 = clamp(h1 * r, minw, maxw);
        }
        (w1, h1)
    } else {
        let w1 = clamp(iw_used, minw, maxw);
        let h1 = clamp(w1 / r, minh, maxh);
        let w2 = clamp(h1 * r, minw, maxw);
        (w2, h1)
    };
    if (w, h) != (iw, ih) {
        // 变更判定对照**存储值**（iw,ih，content 尺寸）：border-box 时 bb 固有
        //（iw_used = content+frame）经折算本就不同于存储值——即使约束链无钳制也要写回
        // bb（taffy BorderBox 语义下存储的 content 值会被误当 bb：img1 约束链无钳制
        // (95,95)==iw_used 相等跳写 → 渲染保持 content 75 实证）。
        taffy_style.size.width = taffy::style::Dimension::length(w.max(0.5));
        taffy_style.size.height = taffy::style::Dimension::length(h.max(0.5));
    }
}

/// R4996（css-flexbox §4.5 content size suggestion）：replaced flex item 的 auto-min
/// 内容建议 = 固有主尺寸（content 级；taffy 对 flex item min_size 自行叠加主轴 frame）。
///
/// chromium flex-aspect-ratio-img-row-009：img 内容宽 50 + border-left 50 → min-width:auto
/// 外沿地板 100（溢出 50 容器不收缩）；旧实现缺席此臂 → taffy 以内容 50 作 auto-min，
/// border 被收缩吃掉（w=50，chromium 100）。仅 min/main 双 auto（显式 min 不覆盖）；无解码
/// 固有维或非 replaced 元素维持旧行为。调用方：cross 不明确分支 + 无 ratio 分支（ratio 已被
/// frame-fold 臂剥离，本臂不依赖 ratio）。
fn set_replaced_content_suggestion_min(
    taffy_style: &mut taffy::Style,
    computed: &ComputedStyle,
    doc: &Document,
    dom_id: NodeId,
    img_intrinsic_sizes: &HashMap<NodeId, (f32, f32)>,
    img_intrinsic_no_ratio: &HashMap<NodeId, (Option<f32>, Option<f32>)>,
    is_column: bool,
) {
    use zero_css_parser::values::LengthValue;
    let is_replaced = doc.get(dom_id).is_some_and(|n| {
        matches!(&n.kind, NodeKind::Element(e)
            if matches!(e.local_name(), "img" | "canvas" | "video"))
    });
    let (min_main_auto, main_auto) = if is_column {
        (
            matches!(computed.min_height, LengthValue::Auto),
            matches!(computed.height, LengthValue::Auto),
        )
    } else {
        (
            matches!(computed.min_width, LengthValue::Auto),
            matches!(computed.width, LengthValue::Auto),
        )
    };
    if !(is_replaced && min_main_auto && main_auto) {
        return;
    }
    // R5411（css-flexbox §4.5 content size suggestion + css-sizing-3 §5.1.1 default
    // object size）：no-ratio SVG 既无确定固有尺寸也无固有比（CSS §10.3.2）——其
    // min-content 主轴维 = default object size 主轴维（宽 300 / 高 150），非 usvg
    // 解码 pixmap 默认值（100×100 bogus，flex-svg-no-intrinsic-column-001 旧塌 100）。
    // kill-switch 同交叉轴纪律 `ZW_FLEX_NO_RATIO_ITEM=0`。
    let (intrinsic_main, intrinsic_ratio) = if std::env::var("ZW_FLEX_NO_RATIO_ITEM").as_deref() != Ok("0")
        && let Some(&(w_opt, h_opt)) = img_intrinsic_no_ratio.get(&dom_id)
    {
        let dim = if is_column { h_opt } else { w_opt };
        let default_main = if is_column { 150.0 } else { 300.0 };
        ((dim.unwrap_or(default_main).max(0.5)), None)
    } else if let Some(&(iw, ih)) = img_intrinsic_sizes.get(&dom_id) {
        ((if is_column { ih } else { iw }), Some(iw / ih))
    } else {
        return;
    };
    // §4.5：content size suggestion 由 definite max 钳制——含 transferred max（definite
    // max cross × ratio）。flex-aspect-ratio-img-row-010/011：固有 200 + max-height:100
    // → transferred max main = 100 → auto-min 地板 100（非 200），max 钳制不被 min 顶穿。
    let eff_ratio = intrinsic_ratio.map(|r| taffy_style.aspect_ratio.filter(|r| *r > 0.0).unwrap_or(r)); // w/h 比（row: transferred = max_h × r；column: max_w / r；no-ratio 无比跳 transferred 钳）
    let max_main = if is_column {
        resolve_tree_definite_real_length(&computed.max_height, computed)
    } else {
        resolve_tree_definite_real_length(&computed.max_width, computed)
    };
    let max_cross = if is_column {
        resolve_tree_definite_real_length(&computed.max_width, computed)
    } else {
        resolve_tree_definite_real_length(&computed.max_height, computed)
    };
    let transferred_max_main = eff_ratio.map(|r| {
        max_cross
            .map(|mc| if is_column { mc / r } else { mc * r })
            .unwrap_or(f32::INFINITY)
    });
    let mut auto_min = intrinsic_main;
    if let Some(t) = transferred_max_main {
        auto_min = auto_min.min(t);
    }
    if let Some(mm) = max_main {
        auto_min = auto_min.min(mm);
    }
    // 内容建议为 content 级——taffy 对 flex item min_size 自行叠加 box_sizing_adjustment
    //（generate_anonymous_flex_items `min_size...maybe_add(box_sizing_adjustment)`），
    // 此处再叠 frame 会双计（009：min 100 + border 50 → outer 150，chromium 100）。
    if auto_min > 0.0 && auto_min.is_finite() {
        if is_column {
            taffy_style.min_size.height = taffy::style::Dimension::length(auto_min);
        } else {
            taffy_style.min_size.width = taffy::style::Dimension::length(auto_min);
        }
    }
}

/// 替换元素 flex item 的 min-size:auto transferred-size-suggestion（CSS Flexbox §4.5 / csswg #5663）。
///
/// taffy 0.7 把 leaf（替换元素）flex item 的自动最小尺寸当作其 definite 主尺寸本身
/// （如 `width:999px` → min-width 999），导致替换 flex item 无法被 flex-shrink 收缩。
/// 规范要求自动最小 = min(content size suggestion, transferred size suggestion)，
/// 其中 transferred = flex item 的「明确 cross size」× 固有宽高比。当 cross 明确时
/// content suggestion 也是 cross 推导（= transferred），故 auto_min = transferred。
/// 例如 `<img 固有 300×150>` 在 `display:flex;height:50px` 容器内：cross(height)=50，
/// transferred main(width) = 50 × 300/150 = 100px。
///
/// 仅当父是 flex/inline-flex 容器、有明确 cross size、子有 aspect_ratio、且
/// 子在水平书写模式下、cross-margin 非 auto、align-self 为 Auto/Stretch（cross 被拉伸）
/// 时计算并设置 `min_size.main = transferred`（再被 specified main 钳制）。
/// 其余情况保持 taffy 默认，避免回归。
fn apply_flex_transferred_min_size(
    taffy_style: &mut taffy::Style,
    computed: &ComputedStyle,
    doc: &Document,
    styles: &HashMap<NodeId, ComputedStyle>,
    dom_id: NodeId,
    img_intrinsic_sizes: &HashMap<NodeId, (f32, f32)>,
    img_intrinsic_no_ratio: &HashMap<NodeId, (Option<f32>, Option<f32>)>,
) {
    use zero_css_parser::values::{DisplayValue, FlexDirectionValue, LengthValue};

    // 仅水平书写模式（保守；垂直书写模式轴映射需额外处理）
    if !matches!(computed.writing_mode, WritingModeValue::HorizontalTb) {
        return;
    }
    // 父须是 flex 容器
    let Some(parent_id) = doc.parent_node(dom_id) else {
        return;
    };
    let Some(parent_style) = styles.get(&parent_id) else {
        return;
    };
    if !matches!(parent_style.display, DisplayValue::Flex | DisplayValue::InlineFlex) {
        return;
    }
    // 主/交叉轴：column → main=height/cross=width；row(含 reverse) → main=width/cross=height。
    let is_column = matches!(
        parent_style.flex_direction,
        FlexDirectionValue::Column | FlexDirectionValue::ColumnReverse
    );
    // 子须有 aspect_ratio（由上方 sizing 设好，或 CSS aspect-ratio）——R4996 后移：
    // replaced 内容建议臂（下方 cross 缺失分支）不依赖 ratio（taffy ratio 已被
    // frame-fold 臂剥离），须在其之前放行。
    let ratio = match taffy_style.aspect_ratio {
        Some(r) if r > 0.0 => r,
        _ => {
            // 无 ratio：仅 replaced 内容建议臂可用，其余路径终止。
            set_replaced_content_suggestion_min(
                taffy_style,
                computed,
                doc,
                dom_id,
                img_intrinsic_sizes,
                img_intrinsic_no_ratio,
                is_column,
            );
            return;
        }
    };
    // k38447（css-flexbox-1 §4.5）：automatic minimum 仅 min main 为 **auto** 时适用——
    // 作者显式 min-width/min-height（含 0）禁用自动最小（"disabled automatic minimum
    // size"）。旧实现缺此门：image-as-flexitem-size-003 全族 `min-width:0` 意在关闭
    // 自动最小以隔离后续通道，min.main 仍被写容器传递 40 → clamp(base,40) 顶穿
    // flex-basis/max 钳（flexbox violation 规则 min 胜 max）→ 满屏 40×N 假宽。
    let min_main_is_auto = if is_column {
        matches!(computed.min_height, LengthValue::Auto)
    } else {
        matches!(computed.min_width, LengthValue::Auto)
    };
    if !min_main_is_auto {
        return;
    }
    // §4.5 transferred-size-suggestion 需 item 有明确 cross size。两种来源（容器优先，最小化回归）：
    //  (a) 容器明确 cross（Px）+ item align-stretch → item cross = 容器 cross（原有逻辑）。
    //  (b) item 自身明确 cross（img height:50px）——0.8.3 taffy 不再原生兜底 auto-cross 容器
    //      case（width:0 / auto-height 容器，#819 leaf available_space 变化），须 ZW 覆盖。
    //      cross 须取 min/max 钳制后的 used size（flex-minimum-width-flex-items-012：
    //      height:2000 + max-height:50 → used cross=50，transferred=100，非 2000×ratio）。
    // R5332（css-flexbox-1 §4.5 transferred size suggestion）：item computed cross =
    // 容器 **content box** cross——box-sizing:border-box 容器的 CSS 尺寸含 frame，原值
    // 直取会把 min 建在容器 outer cross 上（flex-cross-size-border-box-001：容器
    // height:200 border-box + border 10，img 固有 1×1 被 min 钳到 200×200，应 stretch
    // 180×180）。content-box 原值即 content 零变化；%/不可解析形态（None）不受影响。
    // kill-switch `ZW_FLEX_TRANSFERRED_CONTENT_CROSS=0` 回退。
    let transferred_content_cross_enabled = std::env::var("ZW_FLEX_TRANSFERRED_CONTENT_CROSS").as_deref() != Ok("0");
    let container_cross_raw = if is_column {
        resolve_tree_definite_real_length(&parent_style.width, parent_style)
    } else {
        resolve_tree_definite_real_length(&parent_style.height, parent_style)
    };
    let container_cross = container_cross_raw.map(|v| {
        if transferred_content_cross_enabled
            && matches!(
                parent_style.box_sizing,
                zero_style_system::property::types::BoxSizingValue::BorderBox
            )
        {
            let frame = if is_column {
                frame_width(parent_style)
            } else {
                frame_size(parent_style).1
            };
            (v - frame).max(0.0)
        } else {
            v
        }
    });
    let (cross, from_item_cross) = match container_cross {
        Some(c) if c > 0.0 => (c, false),
        _ => {
            let item_cross_specified = if is_column {
                resolve_tree_definite_real_length(&computed.width, computed)
            } else {
                resolve_tree_definite_real_length(&computed.height, computed)
            };
            let item_max_cross = if is_column {
                resolve_tree_definite_real_length(&computed.max_width, computed)
            } else {
                resolve_tree_definite_real_length(&computed.max_height, computed)
            };
            // used cross = min(specified, max)（§4.5 transferred 基于 used cross，非 specified）
            let item_cross = match (item_cross_specified, item_max_cross) {
                (Some(spec), Some(max)) => Some(spec.min(max)),
                (spec, None) => spec,
                _ => None,
            };
            match item_cross {
                Some(c) if c > 0.0 => (c, true),
                _ => {
                    set_replaced_content_suggestion_min(
                        taffy_style,
                        computed,
                        doc,
                        dom_id,
                        img_intrinsic_sizes,
                        img_intrinsic_no_ratio,
                        is_column,
                    );
                    return;
                }
            }
        }
    };
    // 仅 case (a)（容器 cross 来源）须确认 item 被 align-stretch（cross = 容器 cross）。
    // case (b) item 自身 cross 已明确，align-self 不影响其 cross size，跳过 stretch 校验。
    if !from_item_cross {
        // item 有 auto cross-margin（margin:auto 居中而非拉伸）或显式非 stretch align-self
        // 时 cross size ≠ 容器 cross → 跳过（auto-margins-002 / flex-aspect-ratio-img-column-012）。
        // row cross=height→margin-top/bottom；column cross=width→margin-left/right。
        let (cross_margin_a, cross_margin_b) = if is_column {
            (&computed.margin_left, &computed.margin_right)
        } else {
            (&computed.margin_top, &computed.margin_bottom)
        };
        if matches!(cross_margin_a, LengthValue::Auto) || matches!(cross_margin_b, LengthValue::Auto) {
            return;
        }
        use zero_css_parser::values::AlignmentValue;
        match computed.align_self {
            // Stretch → item 被拉伸，cross size = 容器 cross
            AlignmentValue::Stretch => {}
            // R4996（css-flexbox §9.4 align-self）：`auto` = 容器 align-items 的计算值，
            // 仅容器值为 auto/normal/stretch（均拉伸）时 cross = 容器 cross。旧实现把
            // auto 一律当 stretch——容器 `align-items: flex-start` 的 item 未拉伸、cross
            // 为内容高，transferred min 被按容器 cross 高估（flex-aspect-ratio-img-column-013：
            // min-width 误传 50×2=200 → item 200 宽溢出 100 容器，chromium 期望 100）。
            AlignmentValue::Auto => match parent_style.align_items {
                AlignmentValue::Auto | AlignmentValue::Normal | AlignmentValue::Stretch => {}
                _ => return,
            },
            // 显式 center/flex-start/flex-end/baseline/start/end/space-* → 不拉伸，跳过
            _ => return,
        }
    }
    // transferred main size：row → cross_h × ratio(w/h)；column → cross_w / ratio。
    // transferred 须基于 item 的 **content-box** cross size（扣除 item cross 方向 padding），
    // 非 border-box（flex-aspect-ratio-intrinsic-padding-001：img padding:20，cross 240 border-box
    // → content 200 → transferred height = 200/ratio=100，非 240/ratio=120）。无 padding 时
    // item_cross_padding=0，不影响（driving/007/022 均无 padding）。仅扣 padding 不扣 border：
    // ZW 默认 border-width=medium=3px（即使 border-style:none），扣 border 会污染无 border 项。
    let px = |lv: &LengthValue| resolve_tree_definite_real_length(lv, computed).unwrap_or(0.0);
    let item_cross_padding = if is_column {
        px(&computed.padding_left) + px(&computed.padding_right)
    } else {
        px(&computed.padding_top) + px(&computed.padding_bottom)
    };
    let content_cross = (cross - item_cross_padding).max(0.0);
    if content_cross <= 0.0 {
        return;
    }
    let transferred = if is_column {
        content_cross / ratio
    } else {
        content_cross * ratio
    };
    // §4.5 + csswg #5663：当 cross size 明确时，content size suggestion 也是从 cross 推导
    // （= transferred），而非 raw 固有主尺寸。故 auto_min = transferred（非 min(intrinsic, transferred)）。
    // flex-minimum-height-flex-items-007：img 固有 60×60，column cross(width)=100，transferred=100；
    // 旧 min(intrinsic=60, transferred=100)=60 错（应 100），致回归。现直接用 transferred。
    let mut auto_min = transferred;
    // §4.5：auto-min 由 specified size suggestion（子元素明确主尺寸）钳制（auto-min ≤ specified）。
    // 例：img 显式 width:50（< transferred 160）时，auto-min 须 ≤50，否则会错误 floor 到 160，
    // 把本应 50px 的 img 撑大（flex-item-transferred-sizes-padding-* 回归）。
    let specified_main = if is_column {
        resolve_tree_definite_real_length(&computed.height, computed)
    } else {
        resolve_tree_definite_real_length(&computed.width, computed)
    };
    if let Some(spec) = specified_main {
        auto_min = auto_min.min(spec);
    }
    if auto_min > 0.0 && auto_min.is_finite() {
        if is_column {
            taffy_style.min_size.height = taffy::style::Dimension::length(auto_min);
        } else {
            taffy_style.min_size.width = taffy::style::Dimension::length(auto_min);
        }
    }
}
/// 仅解析简单的内联 SVG（非 base64 编码），提取 `<svg ... width="..." height="...">` 中的数值。
fn extract_svg_data_uri_size(elem: &zero_dom::ElementData) -> (Option<f32>, Option<f32>) {
    let src = match elem.get_attribute("src") {
        Some(s) if s.starts_with("data:image/svg+xml") => s,
        _ => return (None, None),
    };

    // 解码 data URI：去掉 "data:image/svg+xml," 前缀
    let comma_pos = match src.find(',') {
        Some(p) => p,
        None => return (None, None),
    };
    let svg_content = &src[comma_pos + 1..];

    // URL 解码（%xx → 字符）
    let decoded = percent_decode(svg_content);

    // 从 <svg> 开始标签中提取 width/height
    // 查找 <svg ... > 标签
    let svg_start = match decoded.find("<svg") {
        Some(p) => p,
        None => return (None, None),
    };
    let tag_end = match decoded[svg_start..].find('>') {
        Some(p) => svg_start + p,
        None => return (None, None),
    };
    let tag_content = &decoded[svg_start..tag_end];

    let w = extract_attr_float(tag_content, "width");
    let h = extract_attr_float(tag_content, "height");

    (w, h)
}

/// 简易 percent-decode（处理 %xx 转义）。
fn percent_decode(input: &str) -> String {
    let mut result = String::with_capacity(input.len());
    let mut chars = input.chars();
    while let Some(c) = chars.next() {
        if c == '%' {
            let hex: String = chars.by_ref().take(2).collect();
            if let Ok(byte) = u8::from_str_radix(&hex, 16) {
                result.push(byte as char);
            } else {
                result.push('%');
                result.push_str(&hex);
            }
        } else {
            result.push(c);
        }
    }
    result
}

/// 从 XML 标签属性字符串中提取指定属性名对应的浮点数值。
/// 支持单引号和双引号。
fn extract_attr_float(tag: &str, attr: &str) -> Option<f32> {
    // 查找 attr= 模式（前面是空白或标签名）
    let prefix = format!("{}=", attr);
    let pos = tag.find(&prefix)?;
    let value_start = pos + prefix.len();
    let rest = &tag[value_start..];

    // 跳过引号
    let (quote, content_start) = if rest.starts_with('"') {
        ('"', 1)
    } else if rest.starts_with('\'') {
        ('\'', 1)
    } else {
        return None;
    };

    let value_str = &rest[content_start..];
    let end = value_str.find(quote)?;
    value_str[..end]
        .parse::<f32>()
        .ok()
        .filter(|&v| v.is_finite() && v > 0.0)
}

/// R1684：`<details>` 是否处于闭合态（无 `open` 属性）。
///
/// HTML 渲染规范：`<details>` 无 `open` boolean 属性时，仅 `<summary>` 子可见，其余子
/// 按 UA `details:not([open]) > *:not(summary) { display: none }` 隐藏。ZW 无 UA CSS 父
/// 条件选择器，故在 layout-tree 构建期用此谓词过滤直接子。
fn is_closed_details(doc: &Document, id: NodeId) -> bool {
    let Some(node) = doc.get(id) else {
        return false;
    };
    if !matches!(&node.kind, NodeKind::Element(e) if e.local_name().eq_ignore_ascii_case("details")) {
        return false;
    }
    // `open` 是 HTML boolean attribute（出现即开启，无论值）。缺失 = 闭合态。
    doc.get_attribute(id, "open").is_none()
}

/// R1684：节点是否为 `<summary>` 元素（details 的 disclosure summary）。
fn is_summary_element(doc: &Document, id: NodeId) -> bool {
    doc.get(id)
        .is_some_and(|n| matches!(&n.kind, NodeKind::Element(e) if e.local_name().eq_ignore_ascii_case("summary")))
}

/// select 盒面抑制（whatwg/html#3748 收敛语义，build_subtree 汇聚点消费）：
/// select 内 option/optgroup 元素判定——自身为 option/optgroup 且祖先链含
/// `<select>`（option 经 optgroup 间接嵌套两形态均命中）。select 之外的 option
///（datalist 等无语料钉面）不在本谓词内。
/// s428 listbox 形态 carve-out：上游 picker-none 子树包裹仅 closed 下拉形态——
/// `<select multiple>` / `size>1` 恒以 inline listbox 渲染 option 行（HTML 渲染
/// 规范 https://html.spec.whatwg.org/multipage/rendering.html#the-select-element-2
/// ），不落入本谓词（kill-switch `ZW_SELECT_LISTBOX_FORM=0` 回退形态盲抑制）。
fn is_suppressed_select_control_child(doc: &Document, id: NodeId) -> bool {
    let is_control_tag = doc.get(id).is_some_and(|n| {
        matches!(&n.kind, NodeKind::Element(e) if {
            let name = e.local_name();
            name.eq_ignore_ascii_case("option") || name.eq_ignore_ascii_case("optgroup")
        })
    });
    if !is_control_tag {
        return false;
    }
    let mut cur = doc.parent_node(id);
    while let Some(pid) = cur {
        if doc
            .get(pid)
            .is_some_and(|n| matches!(&n.kind, NodeKind::Element(e) if e.local_name().eq_ignore_ascii_case("select")))
        {
            // listbox 形态（multiple/size>1）不抑制：option 行由盒面/IFC 正常承载。
            if select_listbox_render_enabled(doc, pid) {
                return false;
            }
            return true;
        }
        cur = doc.parent_node(pid);
    }
    false
}

/// select 盒面抑制 kill-switch（R5346 纪律：OnceLock 进程级单读，env::var 不入
/// per-node 热路径）。与 R1679 option UA 抑制同 gate。
fn select_options_suppress_enabled() -> bool {
    static ENABLED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ENABLED.get_or_init(|| std::env::var("ZW_SELECT_SUPPRESS_OPTIONS").as_deref() != Ok("0"))
}

/// R4465 竖排百分比基臂 kill-switch（同 OnceLock 纪律）：包含块竖排时子
/// margin/padding 百分比按 §7.2 换物理高基；=0 回退 htb 宽基（taffy flag 不置位）。
/// pub(crate)：vertical_block_flow 的 pct-margin restack 闸复用（闸放开的前提
/// 就是基已修，`ZW_VM_PCT_INLINE_BASE=0` 同时回退整链，避免旧基＋开闸的
/// 放大错值组合——percent-margin-vrl-004/006 +8pp 旧账）。
pub(crate) fn vm_pct_inline_base_enabled() -> bool {
    static ENABLED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ENABLED.get_or_init(|| std::env::var("ZW_VM_PCT_INLINE_BASE").as_deref() != Ok("0"))
}

/// R5468 件 A kill-switch：竖排容器块轴 margin 不与子代折叠（taffy flag
/// `block_margins_stay_inside` 置位）；`ZW_VM_MARGIN_INSIDE=0` 回退（flag 不置
/// 位即精确旧径）。OnceLock 纪律同 R5346（env::var 不入 per-node 热路径）。
fn vm_margin_inside_enabled() -> bool {
    static ENABLED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ENABLED.get_or_init(|| std::env::var("ZW_VM_MARGIN_INSIDE").as_deref() != Ok("0"))
}

/// select listbox 形态判定（HTML 渲染规范 §the-select-element-2）：listbox =
/// `multiple` 属性在场，或 `size` 属性解析值 > 1；`size` 缺席或非 "valid
/// non-negative integer"（trim 后全 ASCII 数字）按默认 1 计。driving: WPT
/// select-listbox-touch.optional / select-multiple-resize（s388 判例①面）。
pub fn select_is_listbox_form(doc: &Document, select_id: NodeId) -> bool {
    if !doc
        .get(select_id)
        .is_some_and(|n| matches!(&n.kind, NodeKind::Element(e) if e.local_name().eq_ignore_ascii_case("select")))
    {
        return false;
    }
    if doc.get_attribute(select_id, "multiple").is_some() {
        return true;
    }
    doc.get_attribute(select_id, "size")
        .and_then(|v| v.trim().parse::<u32>().ok())
        .is_some_and(|size| size > 1)
}

/// listbox 形态渲染臂激活判定（gate 合入版，供 collect_items 谓词与 engine paint
/// 侧复用——runtime_flags 为 pub(super) 不可跨 crate）：`ZW_SELECT_LISTBOX_FORM`
/// gate-on 且 select 为 listbox 形态。R5346 纪律：OnceLock 进程级单读。
pub fn select_listbox_render_enabled(doc: &Document, select_id: NodeId) -> bool {
    static ENABLED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    let enabled = *ENABLED.get_or_init(|| std::env::var("ZW_SELECT_LISTBOX_FORM").as_deref() != Ok("0"));
    enabled && select_is_listbox_form(doc, select_id)
}

/// R2439：元素 `content` 属性是否为 `url()`（element-replacement，CSS Content §content-property）。
/// content:url() 的普通元素应**自身**变 replaced（element-becomes-replaced）：抑制其全部真实
/// 子节点（含匿名文本），元素盒自身按 image 固有尺寸 sizing + paint 渲染图片（绕 R109 IFC
/// 不测 inline replaced 的阻塞，见 R2438 child-injection 证伪）。kill-switch `ZW_CONTENT_REPLACE=0`。
/// R57（M3）：replaced 元素（canvas/video/audio/iframe/embed/object/applet）受支持时
/// 抑制 fallback 子内容参与布局（HTML §4.8.10）。display 判定 Block | InlineBlock |
/// Inline——任意 display 下 fallback 都不应建盒；标签集无 svg，Inline 路径仅 replaced
/// 族自身可达，非 replaced 同 display 元素不受影响。
pub(crate) fn is_replaced_with_fallback(computed: &ComputedStyle, doc: &Document, dom_id: NodeId) -> bool {
    // R57（M3）：display 匹配放宽 InlineBlock → Block | InlineBlock——canvas-grid
    // reftest 的 .grid-cell-content { display: block } 使 canvas 为 block，旧条件
    // 下 fallback 子（<p class="fallback">）仍建盒（撑高 span → grid 行高错——
    // composite.grid 对角线布局 12.86% 之一）。HTML §4.8.10：fallback 仅在元素
    // 不支持时显示——canvas 渲染时任何 display 都应排除 fallback 子。
    // t-fup-s24-flip-red：UA 表 canvas 默认已翻 Inline（非 InlineBlock），display
    // 判据继续漏 Inline → fallback 子泄漏建盒（fallback margin-collapse 顶移 body、
    // ghost 盒入 gBCR/hit-testing）。补 Inline 后任意 display 均排 fallback；标签集
    // 无 svg，Inline 臂仅 replaced 族自身可达。
    matches!(
        computed.display,
        DisplayValue::Block | DisplayValue::InlineBlock | DisplayValue::Inline
    ) && doc.get(dom_id).is_some_and(|n| match &n.kind {
        NodeKind::Element(e) => matches!(
            e.local_name(),
            "canvas" | "video" | "audio" | "iframe" | "embed" | "object" | "applet"
        ),
        _ => false,
    })
}

fn is_content_url_element(computed: &ComputedStyle) -> bool {
    // g46/R5596：image-set() 内容同 element-becomes-replaced（css-content-3
    // #content-property：content 接受 <image>，image-set() 是 <image>——
    // https://drafts.csswg.org/css-images-4/#image-set-notation）。
    matches!(
        computed.content,
        zero_style_system::property::types::ContentComputedValue::Url(_)
            | zero_style_system::property::types::ContentComputedValue::ImageSet(_)
    )
}

/// margin-trim 首末子判定：元素是否为参与块格式化上下文的 in-flow block-level 子。
/// 排除 display:none、inline/contents 级（垂直 margin 不参与块轴）、abspos/fixed（脱流）。
/// display 谓词与 R1285 `br_is_inline_only` 的 block-level 判定一致。
pub(crate) fn is_block_level_in_flow(display: &DisplayValue, position: &PositionValue) -> bool {
    matches!(
        display,
        DisplayValue::Block
            | DisplayValue::FlowRoot
            | DisplayValue::ListItem
            | DisplayValue::Flex
            | DisplayValue::Grid
            | DisplayValue::Table
    ) && !matches!(position, PositionValue::Absolute | PositionValue::Fixed)
}

/// R4251（css-box-4 §margin-trim × CSS2 §9.2.1.1）：元素的有效块容器——直接 DOM 父，
/// 或向上打穿**纯 inline** 祖先链后的最近非 inline 祖先。块容器的匿名块切分视角下，
/// 藏在纯 inline 链后的 in-flow block-level 子就是该容器的直接块级子。原子 inline
/// （inline-block 等）建立独立格式化上下文，不打穿（返回该原子盒自身，由调用方
/// display gate 拒绝）。
fn effective_block_container(doc: &Document, styles: &HashMap<NodeId, ComputedStyle>, id: NodeId) -> Option<NodeId> {
    let mut cur = doc.parent_node(id)?;
    while styles
        .get(&cur)
        .is_some_and(|st| matches!(st.display, DisplayValue::Inline))
    {
        cur = doc.parent_node(cur)?;
    }
    Some(cur)
}

/// R4251：容器有效 in-flow block-level 子（按文档序）——直接块级子 + 纯 inline 子树
/// 内的块级后代（匿名块扁平化视角，见 `effective_block_container`）。打穿仅发生在
/// 纯 inline 节点；block-level 子的子树归属其自身不入集；原子 inline / abspos /
/// display:none / 文本不入集也不下钻。
fn collect_effective_block_children(
    doc: &Document,
    styles: &HashMap<NodeId, ComputedStyle>,
    container_id: NodeId,
) -> Vec<NodeId> {
    fn walk(doc: &Document, styles: &HashMap<NodeId, ComputedStyle>, id: NodeId, out: &mut Vec<NodeId>) {
        for child in doc.child_nodes(id) {
            let Some(st) = styles.get(&child) else {
                continue; // 文本等无样式节点
            };
            if matches!(st.display, DisplayValue::Inline) {
                walk(doc, styles, child, out);
            } else if is_block_level_in_flow(&st.display, &st.position) {
                out.push(child);
            }
        }
    }
    let mut out = Vec::new();
    walk(doc, styles, container_id, &mut out);
    out
}

/// R4252（css-box-4 §3.3.2）：wrap 多行 flex 容器的 line 归属拟合——按 item 假想主轴
/// 外尺寸（margin box：margin+border+padding+content，CSS Flexbox §9.3.1 hypothetical
/// main size）对容器主轴 content 尺寸贪心装行。拟合贡献剔除 line 首 item 的 start
/// margin（对应 trim 开启时）与任一 item 的 end margin（对应 trim 开启时）——与归零后
/// taffy 自身折行同口径，保证 line 归属一致。FIXME 乐观口径：mid-line item 的 end
/// margin 实际不裁（只有 line 末 item 被裁），首行贴边的极端配置可能比 chromium 少折
/// 一行；driving 案（等宽 item、贴边 margin）无影响。容器主轴 content 尺寸或任一 item
/// 外尺寸不可解析（auto/% 容器、auto item 主尺寸、非 Px 盒边）→ None（调用方退化
/// R4240 单行臂语义）。
fn flex_wrap_lines(
    styles: &HashMap<NodeId, ComputedStyle>,
    items: &[NodeId],
    ps: &ComputedStyle,
    row: bool,
) -> Option<Vec<Vec<usize>>> {
    // 容器主轴 content 尺寸（content-box：width 即 content；border-box：width −
    // padding − border）。% 宽相对 CB 不可静态解析 → None。
    let container =
        |main: &LengthValue, p1: &LengthValue, p2: &LengthValue, b1: &LengthValue, b2: &LengthValue| -> Option<f32> {
            let mut inner = match main {
                LengthValue::Px(v) => *v as f32,
                _ => return None,
            };
            if matches!(ps.box_sizing, zero_css_parser::values::BoxSizingValue::BorderBox) {
                for v in [p1, p2, b1, b2] {
                    match v {
                        LengthValue::Px(x) => inner -= *x as f32,
                        _ => return None,
                    }
                }
            }
            Some(inner.max(0.0))
        };
    let inner = if row {
        container(
            &ps.width,
            &ps.padding_left,
            &ps.padding_right,
            &ps.border_left_width,
            &ps.border_right_width,
        )
    } else {
        container(
            &ps.height,
            &ps.padding_top,
            &ps.padding_bottom,
            &ps.border_top_width,
            &ps.border_bottom_width,
        )
    }?;
    // item 主轴外尺寸：margin box。content 取 Px（% 相对容器 inner 近似解析）；盒边
    // 取 Px；margin 取 Px。auto/fill 等 content → None。
    let outer = |st: &ComputedStyle| -> Option<f32> {
        let (m1, m2, p1, p2, b1, b2, content) = if row {
            (
                &st.margin_left,
                &st.margin_right,
                &st.padding_left,
                &st.padding_right,
                &st.border_left_width,
                &st.border_right_width,
                &st.width,
            )
        } else {
            (
                &st.margin_top,
                &st.margin_bottom,
                &st.padding_top,
                &st.padding_bottom,
                &st.border_top_width,
                &st.border_bottom_width,
                &st.height,
            )
        };
        let mut o = 0.0_f32;
        // border 宽度仅在对应 border-style 非 none/hidden 时计入（同 converter bw()
        // 口径——`border-*-width` 计算值在 style:none 时仍是 medium 3px，不占空间）。
        let bs = [
            &st.border_left_style,
            &st.border_right_style,
            &st.border_top_style,
            &st.border_bottom_style,
        ];
        use zero_style_system::property::types::BorderStyleValue as Bsv;
        let borders_live = if row {
            [
                !matches!(bs[0], Bsv::None | Bsv::Hidden),
                !matches!(bs[1], Bsv::None | Bsv::Hidden),
            ]
        } else {
            [
                !matches!(bs[2], Bsv::None | Bsv::Hidden),
                !matches!(bs[3], Bsv::None | Bsv::Hidden),
            ]
        };
        let edges = [m1, m2, p1, p2, b1, b2];
        for (k, v) in edges.iter().enumerate() {
            match v {
                LengthValue::Px(x) => {
                    // k=4/5 为 border 侧：style none/hidden → 0
                    if k >= 4 && !borders_live[k - 4] {
                        continue;
                    }
                    o += *x as f32;
                }
                _ => return None,
            }
        }
        match content {
            LengthValue::Px(x) => o += *x as f32,
            LengthValue::Percentage(p) => o += (*p as f32) * inner / 100.0,
            _ => return None,
        }
        Some(o)
    };
    let start_trim = if row {
        ps.margin_trim.inline_start
    } else {
        ps.margin_trim.block_start
    };
    let end_trim = if row {
        ps.margin_trim.inline_end
    } else {
        ps.margin_trim.block_end
    };
    let mut lines: Vec<Vec<usize>> = vec![Vec::new()];
    let mut acc = 0.0_f32;
    for (i, id) in items.iter().enumerate() {
        let st = styles.get(id)?;
        let full = outer(st)?;
        let line_empty = lines.last().is_some_and(|l| l.is_empty());
        // 贡献：line 首 item 剔除 start margin；任一 item 剔除 end margin（乐观口径）。
        let mut c = full;
        if line_empty && start_trim {
            c -= axis_margin(st, row, true);
        }
        if end_trim {
            c -= axis_margin(st, row, false);
        }
        if !line_empty && acc + c > inner {
            lines.push(Vec::new());
            acc = c - if start_trim { axis_margin(st, row, true) } else { 0.0 };
        } else {
            acc += c;
        }
        lines.last_mut().expect("line 非空").push(i);
    }
    Some(lines)
}

/// R4252：item 在主轴上的 start（`true`）/end（`false`）margin 值（Px，非 Px 记 0——
/// 仅用于拟合贡献的剔除量，外尺寸解析已在 `flex_wrap_lines::outer` 完成 Px gate）。
/// R4252/R4253：显式（非 auto-fit）模板的 grid track adjacency——首/末 col/row 判定。
/// placement：显式 Line() 行号 honor，否则 auto-flow row 行主序近似（列数 =
/// grid-template-columns 空白计数；repeat()/逗号形态不可空白计数 → 单列退化 bounded）。
fn grid_track_adjacency_explicit(
    styles: &HashMap<NodeId, ComputedStyle>,
    items: &[NodeId],
    ps: &ComputedStyle,
    idx: usize,
) -> (bool, bool, bool, bool) {
    let cols = ps
        .grid_template_columns
        .as_deref()
        .and_then(|t| {
            let t = t.trim();
            if t.is_empty() || t.contains('(') || t.contains(',') {
                None
            } else {
                Some(t.split_whitespace().count())
            }
        })
        .unwrap_or(1);
    let col_of = |i: usize| -> usize {
        styles
            .get(&items[i])
            .and_then(|st| match st.grid_column_start {
                zero_style_system::property::types::GridLineValue::Line { line: n, .. } if n >= 1 => {
                    Some((n as usize) - 1)
                }
                _ => None,
            })
            .unwrap_or(i % cols)
    };
    let row_of = |i: usize| -> usize {
        styles
            .get(&items[i])
            .and_then(|st| match st.grid_row_start {
                zero_style_system::property::types::GridLineValue::Line { line: n, .. } if n >= 1 => {
                    Some((n as usize) - 1)
                }
                _ => None,
            })
            .unwrap_or(i / cols)
    };
    let max_col = (0..items.len()).map(col_of).max().unwrap_or(0);
    let max_row = (0..items.len()).map(row_of).max().unwrap_or(0);
    (
        col_of(idx) == 0,
        col_of(idx) == max_col,
        row_of(idx) == 0,
        row_of(idx) == max_row,
    )
}

fn axis_margin(st: &ComputedStyle, row: bool, start: bool) -> f32 {
    let v = match (row, start) {
        (true, true) => &st.margin_left,
        (true, false) => &st.margin_right,
        (false, true) => &st.margin_top,
        (false, false) => &st.margin_bottom,
    };
    match v {
        LengthValue::Px(x) => *x as f32,
        _ => 0.0,
    }
}

/// R4421（css-ruby-1 #formatting-context）：ruby 结构内 rt/rtc 子树中的 float 元素
/// 收集——按规范它们脱离 ruby 结构、以 ruby 的兄弟身份参与父格式化上下文。ZW 现状：
/// rt display:none 子树整体无盒（build_subtree 早退臂），float 从未渲染。
/// OVERHANG gate（`ZW_RUBY_OVERHANG_MODEL=1`）scoped。
fn rt_float_descendants(doc: &Document, styles: &HashMap<NodeId, ComputedStyle>, ruby_id: NodeId) -> Vec<NodeId> {
    fn walk_annotation(
        doc: &Document,
        styles: &HashMap<NodeId, ComputedStyle>,
        node: NodeId,
        out: &mut Vec<NodeId>,
        top: bool,
    ) {
        for child in doc.child_nodes(node) {
            let Some(cs) = styles.get(&child) else { continue };
            // 注音容器内层（嵌套 rt/rtc）继续下探；float 元素即候选（其自身子树由
            // build_subtree 正常构建）。
            if !matches!(cs.float, FloatValue::None) {
                out.push(child);
                continue;
            }
            let is_container = doc.get(child).is_some_and(|n| {
                matches!(n.kind, NodeKind::Element(ref e) if {
                    let ln = e.local_name();
                    top && (ln.eq_ignore_ascii_case("rt") || ln.eq_ignore_ascii_case("rtc"))
                })
            });
            if is_container || !top {
                walk_annotation(doc, styles, child, out, false);
            }
        }
    }
    let mut out = Vec::new();
    for child in doc.child_nodes(ruby_id) {
        let is_annot = doc.get(child).is_some_and(|n| {
            matches!(n.kind, NodeKind::Element(ref e) if {
                let ln = e.local_name();
                ln.eq_ignore_ascii_case("rt") || ln.eq_ignore_ascii_case("rtc")
            })
        });
        if is_annot {
            walk_annotation(doc, styles, child, &mut out, true);
        }
    }
    out
}

/// R5154 kill-switch 读取：`ZW_GRID_LAST_BASELINE_END=0` 回退 grid item
/// `align-self: last baseline` 的 fallback-end 接入（css-align-3 §4.2）。
fn grid_last_baseline_end_enabled() -> bool {
    static ENABLED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ENABLED.get_or_init(|| std::env::var("ZW_GRID_LAST_BASELINE_END").as_deref() != Ok("0"))
}

/// R5401 kill-switch 读取：`ZW_WEBKIT_BOX_ALIGN_SELF_IGNORE=0` 回退 legacy
/// `-webkit-box` 容器对 item `align-self` 的抑制（css-flexbox-safe-overflow-position-006）。
fn webkit_box_align_self_ignore_enabled() -> bool {
    static ENABLED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ENABLED.get_or_init(|| std::env::var("ZW_WEBKIT_BOX_ALIGN_SELF_IGNORE").as_deref() != Ok("0"))
}

/// R5484 kill-switch 读取：`ZW_INLINE_CB_PCT_WIDTH=0` 回退 inline 中间层百分比宽的
/// taffy 物化层解算（物化层 fill 宽 = 块容器 − inline margin，chromium 偏离域）。
fn inline_cb_pct_width_enabled() -> bool {
    static ENABLED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ENABLED.get_or_init(|| std::env::var("ZW_INLINE_CB_PCT_WIDTH").as_deref() != Ok("0"))
}

/// R5491（CSS2 §10.3.3 × §10.1/§10.2）：`width:auto` 普通流块容器的 content 宽上溯
/// 解析——R5484 预解算臂沿链找到的块容器宽非显式 Px 时，按普通流块级盒 fill 语义
/// 递归求 used content 宽：包含块 content 宽 − 自身横向非 auto margin − 横向 frame
///（auto margin 记 0，§10.3.3 差式）。包含块＝最近块容器祖先（§10.1），static
/// inline 中间层不建立包含块（§10.2，跳过）；链至文档根（无样式节点）包含块＝初始
/// 包含块（viewport 宽，§10.1）。守卫（不定解即 None，维持 taffy percent 旧径）：
/// 链上祖先 float/定位非 static（float/abspos 建立 CB 且宽走收缩适配
/// §10.3.5/§10.3.7）、display 非 Block/FlowRoot（flex/grid/table 族 item 宽走各自
/// 算法）、竖排、multicol、margin/padding 百分比（分母即待求值域）；depth 限界防
/// 病态深链。缺陷 Y：floats-149 形 `.block`（无宽）内 span 50% 旧径相对物化层
/// 760（blk 800 − inline ml 40）解 380（chromium 400）→ nested 级联 fit 判定
/// `380<=380` 边界翻转并排重叠。
fn resolve_auto_block_cb_content_width(
    doc: &Document,
    styles: &HashMap<NodeId, ComputedStyle>,
    id: NodeId,
    viewport_w: f32,
    depth: u32,
) -> Option<f32> {
    use zero_style_system::property::types::ColumnCountComputedValue;
    if depth > 12 {
        return None;
    }
    // fill 可解算节点：普通流块级块容器，水平书写，非 multicol。
    let fill_resolvable = |s: &ComputedStyle| -> bool {
        matches!(s.display, DisplayValue::Block | DisplayValue::FlowRoot)
            && matches!(s.position, PositionValue::Static)
            && matches!(s.float, FloatValue::None)
            && matches!(s.writing_mode, WritingModeValue::HorizontalTb)
            && matches!(s.column_count, ColumnCountComputedValue::Auto)
    };
    let ps = styles.get(&id)?;
    if !fill_resolvable(ps) {
        return None;
    }
    // 横向 margin：Px 计值（含负值），auto 记 0（§10.3.3 差式），百分比不可解
    //（分母即本函数待求值域，循环依赖）。
    let px_margin = |v: &LengthValue| -> Option<f32> {
        match v {
            LengthValue::Px(p) if p.is_finite() => Some(*p as f32),
            LengthValue::Auto => Some(0.0),
            _ => None,
        }
    };
    // 横向 padding 百分比不可解（frame_width 对非 Px 静默归零会错算 frame）。
    if !matches!(ps.padding_left, LengthValue::Px(_)) || !matches!(ps.padding_right, LengthValue::Px(_)) {
        return None;
    }
    // 包含块：最近块容器祖先；static inline 中间层跳过（§10.2）；文档根边界＝viewport。
    let mut cur = doc.parent_node(id);
    let mut cb: Option<(NodeId, &ComputedStyle)> = None;
    while let Some(pid) = cur {
        let Some(pps) = styles.get(&pid) else {
            break; // 文档/根边界：初始包含块
        };
        if matches!(pps.display, DisplayValue::Inline)
            && matches!(pps.position, PositionValue::Static)
            && matches!(pps.float, FloatValue::None)
        {
            cur = doc.parent_node(pid);
            continue;
        }
        cb = Some((pid, pps));
        break;
    }
    let cb_content = match cb {
        None => viewport_w,
        Some((pid, pps)) => {
            if !fill_resolvable(pps) {
                return None;
            }
            match &pps.width {
                LengthValue::Px(cw) if cw.is_finite() && *cw > 0.0 => {
                    if matches!(pps.box_sizing, BoxSizingValue::BorderBox) {
                        (*cw as f32 - frame_width(pps)).max(0.0)
                    } else {
                        *cw as f32
                    }
                }
                LengthValue::Auto => resolve_auto_block_cb_content_width(doc, styles, pid, viewport_w, depth + 1)?,
                _ => return None,
            }
        }
    };
    let horiz_margin = px_margin(&ps.margin_left)? + px_margin(&ps.margin_right)?;
    Some((cb_content - horiz_margin - frame_width(ps)).max(0.0))
}

/// R5158 kill-switch 读取：`ZW_BODY_OVERFLOW_VISIBLE=0` 回退 body→viewport overflow
/// 传播的 taffy 半边（css-overflow-3 §3.3）。
fn body_overflow_visible_enabled() -> bool {
    static ENABLED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ENABLED.get_or_init(|| std::env::var("ZW_BODY_OVERFLOW_VISIBLE").as_deref() != Ok("0"))
}

/// R5243 kill-switch 读取：`ZW_TABLE_ROW_TEXT_ANON=0` 回退 table-row 直接裸文本子的
/// 丢弃行为（pre-R5243：非 flex 分支「仅处理元素子」循环无 Text 臂）。
fn table_row_text_anon_enabled() -> bool {
    static ENABLED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ENABLED.get_or_init(|| std::env::var("ZW_TABLE_ROW_TEXT_ANON").as_deref() != Ok("0"))
}

/// R5243：table-row 是否处于真表上下文（DOM 祖先链含 table/inline-table 容器）——
/// 直接裸文本盒化仅限真表行（合成 cell 由表管线网格消费）；孤儿 row（body 直系
/// run-in 后继、flex item 伪元素）维持行级直绘（flexbox-with-pseudo-elements-003
/// 0.03→2.92% 翻红实证，R5169 同款回归面；run-in-table-row-between 祖先=body 同门）。
fn row_in_table_context(doc: &Document, styles: &HashMap<NodeId, ComputedStyle>, row_dom: NodeId) -> bool {
    let mut cur = doc.parent_node(row_dom);
    while let Some(p) = cur {
        if styles
            .get(&p)
            .is_some_and(|s| matches!(s.display, DisplayValue::Table | DisplayValue::InlineTable))
        {
            return true;
        }
        cur = doc.parent_node(p);
    }
    false
}

/// §17.4 匿名 cell margin 抑制 kill-switch 读取：`ZW_IMPLICIT_CELL_MARGIN_SUPPRESS=0`
/// 回退（table-row 块级子 margin 恢复入账）。
fn implicit_cell_margin_suppress_enabled() -> bool {
    static ENABLED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ENABLED.get_or_init(|| std::env::var("ZW_IMPLICIT_CELL_MARGIN_SUPPRESS").as_deref() != Ok("0"))
}

#[allow(clippy::too_many_arguments)]
fn build_subtree(
    ctx: &mut BuildContext,
    doc: &Document,
    styles: &HashMap<NodeId, ComputedStyle>,
    dom_id: NodeId,
    parent_grid_areas: Option<&GridAreaMap>,
    in_shadow: bool,
    parent_writing_mode: WritingModeValue,
    parent_in_r6922_zone: bool,
    viewport_w: f32,
    viewport_h: f32,
) -> taffy::NodeId {
    // LAY-08: 先检查 display:none 再克隆，避免对隐藏元素做不必要的堆分配
    if styles.get(&dom_id).is_some_and(|s| s.display == DisplayValue::None) {
        let hidden_style = taffy::Style {
            display: taffy::style::Display::None,
            ..taffy::Style::default()
        };
        return ctx
            .taffy
            .new_leaf(hidden_style)
            .unwrap_or_else(|_| ctx.taffy.new_leaf(taffy::Style::default()).unwrap());
    }

    // whatwg/html#3748 / bugzil.la/2028130 收敛语义（盒面）：closed select 的
    // option/optgroup 在上游位於 display:none 的 picker shadow 子树——无论 author
    // display 声明为何都不生成盒。ZW 无 picker 物化（customizable-select A2 簇
    // 立项面），R1679 的 UA `display:none`（`ua_default_display`）仅覆盖无 author
    // 声明形态；author 声明（如 `display:inherit` → computed contents）覆盖 UA
    // 后盒重新物化。此处按 build_subtree 汇聚点把 select 内 option/optgroup 摘出
    // 盒面（镜像上游 picker-none 面）；computed display 面不受影响（gCS 仍报
    // 级联胜者，style-system 9.2 调整负责 inherit→contents）。与 R1679 抑制同
    // gate（ZW_SELECT_SUPPRESS_OPTIONS=0 回退）。driving: WPT
    // select-option-display-inherit 子测 3（closed 单选 option 零 gBCR）。
    if select_options_suppress_enabled() && is_suppressed_select_control_child(doc, dom_id) {
        let hidden_style = taffy::Style {
            display: taffy::style::Display::None,
            ..taffy::Style::default()
        };
        return ctx
            .taffy
            .new_leaf(hidden_style)
            .unwrap_or_else(|_| ctx.taffy.new_leaf(taffy::Style::default()).unwrap());
    }

    // 获取计算样式（或使用默认值）
    let computed = computed_style_for_layout(styles, dom_id);

    // 解析此元素的 grid-template-areas（如果有）
    let grid_areas = computed
        .grid_template_areas
        .as_ref()
        .map(|s| parse_grid_template_areas(s));

    // 转换为 taffy 样式（传入父级区域映射）
    let mut taffy_style = computed_style_to_taffy(&computed, parent_grid_areas, viewport_w, viewport_h);

    // 刀㉑（css-flexbox-1 §7.2.2 flex-basis:content + §9.2.2.B）：content 基 item 的
    // 主轴 size property 视为 auto，flex base size 取内容尺寸——声明 width（column
    // 时 height）不钉主轴。converter 把 Content 映射 auto（taffy 无 content
    // keyword）丢语义，此处补：taffy 帧清主轴 size 槽，flex_basis 与 main size 双
    // auto → determine_flex_base_size 的 `flex_basis.or(main_size)` 双 None，落
    // §9.2.2.E max-content 测量。R4991 AR 叶臂在 sizing 预扫以 transferred definite
    // basis 覆写（§9.2.2.A definite 基优先），不被本槽清除影响。min/max 主轴钳保留
    //（§9.2.2 尾注：base 求解本就忽略 item min/max main，taffy 同——R5063）。
    // 域门 htb 父容器：竖排 flex 走交换帧（apply_vertical_writing_mode 换
    // flex_direction），content 基无竖排驱动案，暂不触及 R6922 帧模型 FIXME。
    {
        use zero_style_system::FlexBasisValue;
        let parent_css = doc.parent_node(dom_id).and_then(|p| styles.get(&p));
        let parent_htb_flex = parent_css.is_some_and(|ps| {
            matches!(ps.display, DisplayValue::Flex | DisplayValue::InlineFlex)
                && !parent_writing_mode.is_vertical_block_flow()
        });
        if matches!(computed.flex_basis, FlexBasisValue::Content) && parent_htb_flex {
            let is_column = parent_css.is_some_and(|ps| {
                matches!(
                    ps.flex_direction,
                    FlexDirectionValue::Column | FlexDirectionValue::ColumnReverse
                )
            });
            if is_column {
                taffy_style.size.height = taffy::style::Dimension::auto();
            } else {
                taffy_style.size.width = taffy::style::Dimension::auto();
            }
        }
    }

    // R4465（css-writing-modes-3 §7.2 / css-logical-1 §5.1）：包含块为竖排时
    // margin/padding 百分比基 = CB content-box 物理高（chrome oracle
    // /tmp/zw-p4443/pmprobe/：vrl outer height:160 内 mt/ml/pt 25% 全解 40 而非
    // 40×5=200 的 ICB 宽基）。taffy 侧 block compute 按该 flag 换基；杀臂
    // `ZW_VM_PCT_INLINE_BASE=0` 回退 htb 宽基。注：split-inline 匿名块（R109
    // 路径）与 select 虚拟盒（margin/padding 清零面）不置位——前者子为 inline
    // 片段、后者无盒模型，均无百分比基消费面（FIXME: 有驱动案再补）。
    if vm_pct_inline_base_enabled() {
        taffy_style.pct_base_inline_is_height = doc.parent_node(dom_id).is_some_and(|p| {
            styles
                .get(&p)
                .is_some_and(|ps| ps.writing_mode.is_vertical_block_flow())
        });
    }

    // R5468 件 A（chrome vrl 块流塌穿模型）：自身书写模式为竖排的块容器，其块轴
    // margin 不与子代折叠——首子 start-margin 与末子 end-margin 留容器 extent 内、
    // 容器向父链输出的塌穿集仅含自身声明值（旧径首子块轴 margin 经转置塌穿泄入
    // 未换轴 htb 祖先链成物理位移：mlpx 探针 body/outer mt=40 幻影，chrome 零位
    // 移）。
    // R5468 精化（chrome fcv-007 定谳 probe-fcv-min4~8）：塌穿只在**同书写模式
    // 链**内传播——混合链（自身竖排 ∧ 父链 htb）置位（留内防泄漏）；同竖排链
    //（自身 ∧ 父链竖排）＝转置帧内自洽，taffy 默认 CSS2 机械原样（chrome r 探针
    // mid border=max(own,空子)＝16 并入、t 探针内容首子同并入、s 探针末子
    // end-margin max 并入 outer 278；若同链也 blanket 则 mid 停 8 反证）。混合
    // 链边界即泄漏通道（n 探针：容器 0、空子留内 16），根元素父＝视口 htb 置位。
    // 杀臂 `ZW_VM_MARGIN_INSIDE=0` 回退。
    if vm_margin_inside_enabled() {
        let parent_vertical = doc.parent_node(dom_id).is_some_and(|p| {
            styles
                .get(&p)
                .is_some_and(|ps| ps.writing_mode.is_vertical_block_flow())
        });
        taffy_style.block_margins_stay_inside = computed.writing_mode.is_vertical_block_flow() && !parent_vertical;
    }

    // CSS2 §17.4 margin applies-to：table-row 的块级子按**匿名 table-cell** 入表
    // 网格（§17.2.1 匿名盒规则；build_row 按列位收编，盒 display 仍 Block），
    // margin 不应用。converter 的 is_margin_suppressed 按自身 display=TableCell
    // 判，匿名 cell 旁路之：margin 全额入账（taffy 撑高 cell/行、首 cell
    // margin-top 塌至表顶——anonymous-table-cell-margin-collapsing 表 150×109.6，
    // 应 100×100）。taffy 输入源头清零与显式 cell 同口径；padding 不动（§17.5
    // cell padding 始终应用）。仅限真表上下文内的行（R5243 row_in_table_context
    // 同门，孤儿 row 子维持自身盒路径）；OOF（abspos margin 参与 §10.3.7 方程）
    // 与 float 子（build_row 不收编、走 float 路径）不触发。
    // kill-switch `ZW_IMPLICIT_CELL_MARGIN_SUPPRESS=0` 回退。
    if implicit_cell_margin_suppress_enabled()
        && matches!(computed.position, PositionValue::Static)
        && matches!(computed.float, FloatValue::None)
        && doc.parent_node(dom_id).is_some_and(|p| {
            styles
                .get(&p)
                .is_some_and(|ps| matches!(ps.display, DisplayValue::TableRow) && row_in_table_context(doc, styles, p))
        })
    {
        taffy_style.margin = taffy::geometry::Rect::zero();
        // R5281 同口径：cell 立独立格式化上下文（子 margin 不与 cell 折叠）。
        // 匿名 cell（display 仍 Block）旁路 converter 的 item_margins_isolated
        // 臂：内层子 margin 塌穿 cell→row→table（首 cell margin 塌至表顶 +
        // cell 高塌 0 → 行高分配错摊）。隔离后子 margin 定位留盒内，残差
        // （taffy 盒高漏末子 margin-bottom）由 position_cells 的分配输入
        // aware floor 对齐（table.rs content_row_heights R5516 注）。
        taffy_style.item_margins_isolated = true;
    }

    // R5154（css-align-3 §4.2 baseline fall-back）：grid item 的 align-self: last
    // baseline 在基线共享不可行时按 fallback alignment 定位——last baseline →
    // safe self-end（first baseline → safe self-start 恰为 taffy grid 对 Baseline
    // 的现行为，无需改写）。taffy-local 未实现 grid 基线共享（compute/grid/
    // alignment.rs TODO），sole participant 全靠回退值定位，不改写则贴行首与
    // Chromium 不符（contain-size-grid-indefinite-height-min-height-flex-row）。
    // 仅父为 grid 容器时生效；converter 无父 display 可判。kill-switch
    // `ZW_GRID_LAST_BASELINE_END=0`（default-on）。
    if grid_last_baseline_end_enabled()
        && matches!(
            computed.align_self,
            zero_css_parser::values::AlignmentValue::LastBaseline
        )
        && doc.parent_node(dom_id).is_some_and(|pid| {
            styles
                .get(&pid)
                .is_some_and(|ps| matches!(ps.display, DisplayValue::Grid | DisplayValue::InlineGrid))
        })
    {
        taffy_style.align_self = Some(taffy::style::AlignSelf::END);
    }

    // R5401（css-align-3 legacy box 适用性）：`display:-webkit-box` 水平语义容器
    // （cascade R3798 映射 flex + 胜者溯源 `legacy_webkit_box_flex`，R5401）忽略 item 的
    // `align-self`——flexbox-safe-overflow-position-006 assert「align-self:safe has no
    // effect on -webkit-box」：chromium legacy box 的 item 对齐只由 `-webkit-box-align`
    // 控制（cascade 已映射为 align-items），R5401 起 `align-self: safe center` 可解析，
    // 不抑制则旧解析失败态（回退 auto → 容器 align-items）被改写为 safe-center 溢出
    // 回退 start，✗0.00%→0.42% 回归实证。align_self 置 None（auto）→ 回落容器
    // align_items，与 legacy box 语义一致。kill-switch
    // `ZW_WEBKIT_BOX_ALIGN_SELF_IGNORE=0`（default-on）。
    if webkit_box_align_self_ignore_enabled()
        && doc
            .parent_node(dom_id)
            .is_some_and(|pid| styles.get(&pid).is_some_and(|ps| ps.legacy_webkit_box_flex))
    {
        taffy_style.align_self = None;
    }

    // R5484（CSS2 §10.2 包含块定义 × §9.2.1.1）：position:static 的 display:inline 盒
    // **不建立包含块**，其子元素百分比宽应相对最近**块容器**祖先的 content 宽解算
    // （chromium 同）。taffy 物化把 inline 中间层表示为 fill 剩余宽的块状节点
    // （blk 400 − inline ml 40 = 360），percent 留给 taffy 即相对物化层 360 解算——
    // floats-149 形 span width:50% 得 180（chromium 200）。此处把「DOM 父为
    // display:inline 且 position:static」的节点百分比宽预解算为 definite：沿祖先
    // 链找首个块容器（display ≠ Inline）的 definite Px 宽（border-box 扣 frame），
    // auto 宽按 §10.3.3 fill 语义上溯解析（R5491
    // resolve_auto_block_cb_content_width：文档根＝viewport），定位 inline 祖先建立
    // 包含块即停（其宽未知，不定解）；祖先宽不定解（非 Px/Auto）或链断维持
    // taffy percent。height/min/max 百分比另一域不涉。
    // 节点自身 absolute/fixed 不入臂：§10.2 其包含块为最近定位祖先 padding box
    //（taffy 定位 CB 已按此解析，预解算会用错误分母覆写正确值）。
    // kill-switch `ZW_INLINE_CB_PCT_WIDTH=0`。
    if inline_cb_pct_width_enabled()
        && let LengthValue::Percentage(pct) = &computed.width
        && pct.is_finite()
        && *pct >= 0.0
        && !matches!(computed.position, PositionValue::Absolute | PositionValue::Fixed)
        && doc.parent_node(dom_id).is_some_and(|pid| {
            styles.get(&pid).is_some_and(|ps| {
                matches!(ps.display, DisplayValue::Inline) && matches!(ps.position, PositionValue::Static)
            })
        })
    {
        let mut cur = doc.parent_node(dom_id);
        let mut cb_w: Option<f32> = None;
        while let Some(id) = cur {
            let Some(ps) = styles.get(&id) else { break };
            if !matches!(ps.display, DisplayValue::Inline) {
                match ps.width {
                    LengthValue::Px(cw) if cw.is_finite() && cw > 0.0 => {
                        let content = if matches!(ps.box_sizing, BoxSizingValue::BorderBox) {
                            (cw as f32 - frame_width(ps)).max(0.0)
                        } else {
                            cw as f32
                        };
                        if content > 0.0 {
                            cb_w = Some(content);
                        }
                    }
                    // R5491：块容器 width:auto → §10.3.3 fill 上溯解析（文档根＝
                    // viewport）。旧径在此留 taffy percent 相对物化层（inline 中间层
                    // fill 宽）解算——floats-149 形 50%×(blk 800 − inline ml 40)
                    // = 380，chromium 相对块容器 800 解 400 → nested 级联 fit 判定
                    // `380<=380` 边界翻转并排重叠（缺陷 Y）。
                    LengthValue::Auto => {
                        cb_w = resolve_auto_block_cb_content_width(doc, styles, id, viewport_w, 0);
                    }
                    _ => {}
                }
                break;
            }
            if !matches!(ps.position, PositionValue::Static) {
                break;
            }
            cur = doc.parent_node(id);
        }
        if let Some(w) = cb_w {
            taffy_style.size.width = taffy::style::Dimension::length(w * (*pct as f32) / 100.0);
        }
    }

    // R4073（css-position-3 §abspos-auto-size）：abspos 元素按 content-based 尺寸
    //（width/height 为 fit-content/max-content/min-content 或 auto shrink-to-fit）度量时，
    // 其子树的百分比 margin/padding 在度量过程中相对**零**解析（indefinite containing block
    // 下百分比不可解析；mozilla bug 1936450 assert "abspos elements with fit-content sizing
    // disallows percent-size resolution in its children"）。taffy 对 abspos 容器的 auto 宽
    // 用 CB 宽解析子百分比 margin → -50% 变 -50px 参与收缩（abspos-auto-sizing-fit-content-
    // percentage-001..004：abs w=50 应 100，child 绿块盖不满红容器；003/004 为 padding-left:
    // 50% 变体）。此处对**父为 abspos 且 width 为 auto/intrinsic** 的节点把百分比
    // margin/padding 归零（Px/Calc 无百分比不涉；更深 abspos 祖先链由递归各自覆盖）。
    {
        let has_pct_box_side = matches!(computed.margin_left, LengthValue::Percentage(_))
            || matches!(computed.margin_right, LengthValue::Percentage(_))
            || matches!(computed.margin_top, LengthValue::Percentage(_))
            || matches!(computed.margin_bottom, LengthValue::Percentage(_))
            || matches!(computed.padding_left, LengthValue::Percentage(_))
            || matches!(computed.padding_right, LengthValue::Percentage(_))
            || matches!(computed.padding_top, LengthValue::Percentage(_))
            || matches!(computed.padding_bottom, LengthValue::Percentage(_));
        if has_pct_box_side
            && doc.parent_node(dom_id).is_some_and(|pid| {
                styles.get(&pid).is_some_and(|ps| {
                    matches!(ps.position, PositionValue::Absolute | PositionValue::Fixed)
                        && matches!(
                            ps.width,
                            LengthValue::Auto
                                | LengthValue::FitContent(_)
                                | LengthValue::MaxContent
                                | LengthValue::MinContent
                        )
                })
            })
        {
            let zero = taffy::style::LengthPercentageAuto::length(0.0_f32);
            let zero_lp = taffy::style::LengthPercentage::length(0.0_f32);
            if matches!(computed.margin_left, LengthValue::Percentage(_)) {
                taffy_style.margin.left = zero;
            }
            if matches!(computed.margin_right, LengthValue::Percentage(_)) {
                taffy_style.margin.right = zero;
            }
            if matches!(computed.margin_top, LengthValue::Percentage(_)) {
                taffy_style.margin.top = zero;
            }
            if matches!(computed.margin_bottom, LengthValue::Percentage(_)) {
                taffy_style.margin.bottom = zero;
            }
            if matches!(computed.padding_left, LengthValue::Percentage(_)) {
                taffy_style.padding.left = zero_lp;
            }
            if matches!(computed.padding_right, LengthValue::Percentage(_)) {
                taffy_style.padding.right = zero_lp;
            }
            if matches!(computed.padding_top, LengthValue::Percentage(_)) {
                taffy_style.padding.top = zero_lp;
            }
            if matches!(computed.padding_bottom, LengthValue::Percentage(_)) {
                taffy_style.padding.bottom = zero_lp;
            }
        }
    }

    // R4008（css-sizing-4 §intrinsic-size-override × Flexbox §9.4 stretch 交互）：converter
    // 的 contain:size 路径把 auto height 写成 CIS definite（R2256 used-size 近似，块流正确），
    // 但 flex item 的 cross stretch 是**非 content-based** used size——definite 高压制
    // stretch（016：item CIS 11/22/33 高应 stretch 到容器 100）。此处对 flex/grid item 恢复
    // auto（CIS 仍经 measure 参与 intrinsic/base-size 面）。
    if computed.contain.has_size()
        && matches!(computed.height, LengthValue::Auto)
        && computed.contain_intrinsic_height.is_some()
        && is_flex_grid_item(doc, styles, dom_id)
    {
        taffy_style.size.height = taffy::style::Dimension::auto();
    }

    // R4054（CSS2 §10.8.1）：converter 的 inline 垂直 padding 归零 gate 语义是「**非替换**
    // inline 元素的垂直 padding 不影响 line box 高度」——替换 inline 元素（svg 等 UA 表未
    // 映射 InlineBlock 的 replaced 标签）的 margin-box 参与行盒高度计算，垂直 padding 有效
    //（contain-size-replaced-002：`svg { padding: 50px 0; contain: size }` 50px 上下 padding
    // 被清零 → svg 高塌 0 全消失）。converter 无 DOM 语境判 replaced，此处按 engine 层同一
    // 标签表恢复（tree.rs 是唯一有 doc 的 computed_style_to_taffy 主调用点；匿名块两处
    // 调用点按定义非替换，无需处理）。
    if matches!(computed.display, DisplayValue::Inline) && is_replaced_element_tag(doc, dom_id) {
        taffy_style.padding.top = crate::converter::convert_length_to_lp(&computed.padding_top, viewport_w, viewport_h);
        taffy_style.padding.bottom =
            crate::converter::convert_length_to_lp(&computed.padding_bottom, viewport_w, viewport_h);
    }

    // margin-trim（css-box-4 §margin-trim）：块容器声明 margin-trim 的 block / block-start /
    // block-end 时，归零首/末 in-flow 子的边缘 margin。在 taffy 布局前修改 taffy_style.margin，
    // 使整个流正确重算（trim 到 0 即移除参与折叠的 margin，对 collapsing / non-collapsing 案
    // 均正确）。bounded scope：仅水平书写模式（horizontal-tb）；inline 轴 trim 对块级子无效
    // （block-container-inline-001 实证：`margin-trim: inline` 不裁剪块级子的 inline 边距）；
    // flex/grid/multicol 容器有独立语义（defer）。kill-switch `ZW_MARGIN_TRIM=0`（default-on）。
    // driving: css/css-box/margin-trim/block-container-block-001 等。
    //
    // R4251（css-box-4 §margin-trim × CSS2 §9.2.1.1 匿名块扁平化）：in-flow block-level 子与
    // trim 容器之间的**纯 inline 祖先链**（`<span>` 等非原子 inline）对 trim 透明——块容器
    // 视角这些子经匿名块切分就是它的直接块级子。此前 gate 只看直接 DOM 父（span=Inline →
    // 不入 Block/FlowRoot/ListItem），整簇 block-in-inline-002..007 完全不 trim。此处向上爬过
    // 纯 inline 祖先找有效块容器；原子 inline（inline-block 等）与块级容器不打穿。
    if ctx.flags.margin_trim()
        && matches!(computed.writing_mode, WritingModeValue::HorizontalTb)
        && let Some(container_id) = effective_block_container(doc, styles, dom_id)
        && let Some(ps) = styles.get(&container_id)
        && matches!(
            ps.display,
            DisplayValue::Block | DisplayValue::FlowRoot | DisplayValue::ListItem
        )
        && (ps.margin_trim.block_start || ps.margin_trim.block_end)
        && is_block_level_in_flow(&computed.display, &computed.position)
    {
        // 有效容器 in-flow block-level 子（按文档序，打穿纯 inline 链），定位当前子的序位。
        let in_flow_block = collect_effective_block_children(doc, styles, container_id);
        if let Some(idx) = in_flow_block.iter().position(|&s| s == dom_id) {
            let zero = taffy::style::LengthPercentageAuto::length(0.0_f32);
            // R3872：自折叠子（css-box-4：h=0 且无 border/padding → mt/mb 折叠穿透合一）
            // 的**穿透合计 margin** 才是与容器边缘折叠的对象——trim 须两侧同归零，仅归零
            // edge 侧会留下另一侧穿透 margin。bounded：height 指定 Px(0) 或 auto 空元素；
            // 有 border/padding 不折叠。
            // R4191（css-box-4 §margin-trim × CSS2 §8.3.1）：补 **height:auto 空元素**自折叠
            // 臂——CSS2 §8.3.1：无 border/padding 且自身无内容（in-flow 流内容为零）的元素
            // 其 mt/mb 自行折叠穿透（outline 非 border 不阻折叠）。判定：height Auto +
            // 无 border/padding + **无子节点**（有子则内容非空不折叠；文本子亦算内容——
            // child_nodes 含文本）。
            let self_collapsing = |id: NodeId| -> bool {
                styles.get(&id).is_some_and(|st| {
                    let no_box_edges = matches!(
                        st.border_top_style,
                        zero_style_system::property::types::BorderStyleValue::None
                    ) && matches!(
                        st.border_bottom_style,
                        zero_style_system::property::types::BorderStyleValue::None
                    ) && matches!(st.padding_top, LengthValue::Px(v) if v == 0.0)
                        && matches!(st.padding_bottom, LengthValue::Px(v) if v == 0.0);
                    no_box_edges
                        && (matches!(st.height, LengthValue::Px(v) if v == 0.0)
                            || (matches!(st.height, LengthValue::Auto) && doc.child_nodes(id).is_empty()))
                })
            };
            // R4251（css-box-4 §margin-trim 自折叠走查）：block-start trim 归零的是首个**非
            // 自折叠** in-flow 子的 block-start margin；其前连续自折叠子的穿透 margin 两侧
            // 全归零（R3872 单首子臂推广为连续链走查——链上任一未归零都会把穿透 margin
            // 留在容器边缘）。block-end 对称（自末子反向走查）。driving:
            // block-container-block-end-self-collapsing-and-border（末尾两个空 mt:222 子）、
            // block-in-inline-003/004/006/007（span 内自折叠链）。
            let walk_start = ps.margin_trim.block_start && in_flow_block[..idx].iter().all(|&s| self_collapsing(s));
            let walk_end = ps.margin_trim.block_end && in_flow_block[idx + 1..].iter().all(|&s| self_collapsing(s));
            if walk_start {
                taffy_style.margin.top = zero;
                if self_collapsing(dom_id) {
                    taffy_style.margin.bottom = zero;
                }
            }
            if walk_end {
                taffy_style.margin.bottom = zero;
                if self_collapsing(dom_id) {
                    taffy_style.margin.top = zero;
                }
            }
        }
    }

    // margin-trim（css-box-4 §3.3.2/§3.3.3）— flex/grid 容器（horizontal-tb）。
    // R4240 单行臂通用化（R4252）：flex 容器「主轴平行边」（row 的 block-start/end、
    // column 的 inline-start/end）裁**最靠近该边的 flex line 上全部 item** 的对应 margin；
    // 「cross 轴平行边」（row 的 inline-start/end、column 的 block-start/end）裁**每条
    // flex line 的首/末 item**。单行退化为全局首/末（cross 臂 = R4240 既有行为；主轴臂
    // 为本轮新增的单行全覆盖）。多行（flex-wrap:wrap）按 item 假想主轴外尺寸（margin
    // box）贪心拟合 line 归属；容器主轴 content 尺寸或任一 item 外尺寸不可解析时退化
    // R4240 行为（仅 cross 臂全局首/末）。拟合口径：line 首 item 的 start margin（对应
    // trim 开启时）与任一 item 的 end margin（对应 trim 开启时）从贡献中剔除——FIXME
    // 乐观口径：mid-line item 的 end margin 实际不裁，首行贴边的极端配置可能比 chromium
    // 少折一行（driving 案等宽 item 无影响；归零后 taffy 自身折行同口径 → line 一致）。
    // grid（§3.3.3）：裁「与该边相邻 track 上每个 grid item」的对应 margin——bounded：
    // grid-template-columns 空白计数为列数、auto-flow row 行主序近似 placement（显式
    // Line() 行号 honor；span/named/dense/auto-fit collapsed tracks 的 adjacency 不建模
    // ——grid-trim-ignores-collapsed-tracks defer）。
    // bounded defer：row/column-reverse（物理首末反向）、RTL、wrap-reverse（line 序反转）、
    // vertical writing mode、flex item blockify 前的 inline-level 子（沿用
    // is_block_level_in_flow 过滤）。kill-switch 同 block 分支 `ZW_MARGIN_TRIM=0`
    // （default-on）。driving: flex-row-block-multiline / flex-row-inline-multiline /
    // flex-column-block-multiline、grid-block / grid-inline（R4252）；flex-row-grow 等
    // 单行案（R4240）。
    if ctx.flags.margin_trim()
        && matches!(computed.writing_mode, WritingModeValue::HorizontalTb)
        && let Some(parent_id) = doc.parent_node(dom_id)
        && let Some(ps) = styles.get(&parent_id)
        && matches!(
            ps.display,
            DisplayValue::Flex | DisplayValue::InlineFlex | DisplayValue::Grid | DisplayValue::InlineGrid
        )
        && is_block_level_in_flow(&computed.display, &computed.position)
    {
        let in_flow_flex: Vec<NodeId> = doc
            .child_nodes(parent_id)
            .iter()
            .copied()
            .filter(|&s| {
                styles
                    .get(&s)
                    .is_some_and(|st| is_block_level_in_flow(&st.display, &st.position))
            })
            .collect();
        if let Some(idx) = in_flow_flex.iter().position(|&s| s == dom_id) {
            let zero = taffy::style::LengthPercentageAuto::length(0.0_f32);
            let is_grid = matches!(ps.display, DisplayValue::Grid | DisplayValue::InlineGrid);
            // (line 内首/末, 首/末 line) 判定。flex：line = flex line；grid：相邻 track
            // 臂映射——row ↔ line 序（block 臂）、col ↔ line 内序（inline 臂）。
            let (is_line_first, is_line_last, is_first_line, is_last_line) = if is_grid {
                let cols_tpl = ps.grid_template_columns.as_deref().unwrap_or("");
                let rows_tpl = ps.grid_template_rows.as_deref().unwrap_or("");
                // R4254（css-box-4 §3.3.3 adjacency + CSS Grid §7.2.3.2 repeat-to-fill）：
                // auto-fit 重复中无 item 的轨**坍缩**（零尺寸），margin-trim adjacency
                // 「ignores collapsed tracks」——item 与某边相邻 ⇔ 该边与其占用线号之间
                // 无其他**占用**轨。bounded：仅显式 Line() 定位的 item 参与 occupancy
                // （auto-flow item 在 auto-fit 下的坍缩 placement 不建模 → 不裁）。
                let col_autofit = cols_tpl.contains("auto-fit");
                let row_autofit = rows_tpl.contains("auto-fit");
                if col_autofit || row_autofit {
                    let explicit_line = |v: &zero_style_system::property::types::GridLineValue| -> Option<usize> {
                        match v {
                            zero_style_system::property::types::GridLineValue::Line { line: n, .. } if *n >= 1 => {
                                Some((*n as usize) - 1)
                            }
                            _ => None,
                        }
                    };
                    let all_explicit = (0..in_flow_flex.len()).all(|i| {
                        styles.get(&in_flow_flex[i]).is_some_and(|st| {
                            explicit_line(&st.grid_column_start).is_some()
                                && explicit_line(&st.grid_row_start).is_some()
                        })
                    });
                    if all_explicit && idx < in_flow_flex.len() {
                        let occ_col = |i: usize| -> usize {
                            explicit_line(
                                &styles
                                    .get(&in_flow_flex[i])
                                    .expect("all_explicit 已查")
                                    .grid_column_start,
                            )
                            .unwrap_or(0)
                        };
                        let occ_row = |i: usize| -> usize {
                            explicit_line(&styles.get(&in_flow_flex[i]).expect("all_explicit 已查").grid_row_start)
                                .unwrap_or(0)
                        };
                        let my_col = occ_col(idx);
                        let my_row = occ_row(idx);
                        (
                            !(0..in_flow_flex.len()).any(|i| occ_col(i) < my_col),
                            !(0..in_flow_flex.len()).any(|i| occ_col(i) > my_col),
                            !(0..in_flow_flex.len()).any(|i| occ_row(i) < my_row),
                            !(0..in_flow_flex.len()).any(|i| occ_row(i) > my_row),
                        )
                    } else {
                        // 含 auto-flow item（坍缩 placement 未建模）→ 不裁（保守）
                        (false, false, false, false)
                    }
                } else {
                    grid_track_adjacency_explicit(styles, &in_flow_flex, ps, idx)
                }
            } else {
                let row = matches!(ps.flex_direction, FlexDirectionValue::Row);
                let wrapping = matches!(ps.flex_wrap, FlexWrapValue::Wrap);
                let lines: Option<Vec<Vec<usize>>> = if !wrapping {
                    Some(vec![(0..in_flow_flex.len()).collect()])
                } else {
                    flex_wrap_lines(styles, &in_flow_flex, ps, row)
                };
                match lines {
                    Some(lines) => {
                        let my = lines.iter().position(|l| l.contains(&idx));
                        match my {
                            Some(my) => (
                                lines[my].first() == Some(&idx),
                                lines[my].last() == Some(&idx),
                                my == 0,
                                my + 1 == lines.len(),
                            ),
                            // 拟合异常（空 line）→ 不裁
                            None => (false, false, false, false),
                        }
                    }
                    // 拟合失败（尺寸不可解析）→ 退化 R4240：仅 cross 臂全局首/末
                    None => (idx == 0, idx + 1 == in_flow_flex.len(), false, false),
                }
            };
            // 臂映射（horizontal-tb）：row 容器 cross 臂裁每 line 首/末 item、主轴臂裁
            // 首/末 line 全部 item；column 容器镜像。
            // grid：col ↔ line 内序、row ↔ line 序（block_start/end → 首/末 row 全部、
            // inline_start/end → 首/末 col 全部）。
            if is_grid {
                if is_line_first && ps.margin_trim.inline_start {
                    taffy_style.margin.left = zero;
                }
                if is_line_last && ps.margin_trim.inline_end {
                    taffy_style.margin.right = zero;
                }
                if is_first_line && ps.margin_trim.block_start {
                    taffy_style.margin.top = zero;
                }
                if is_last_line && ps.margin_trim.block_end {
                    taffy_style.margin.bottom = zero;
                }
            } else {
                match ps.flex_direction {
                    FlexDirectionValue::Row => {
                        // cross 轴平行边（inline-start/end）：每 line 首/末 item
                        if is_line_first && ps.margin_trim.inline_start {
                            taffy_style.margin.left = zero;
                        }
                        if is_line_last && ps.margin_trim.inline_end {
                            taffy_style.margin.right = zero;
                        }
                        // 主轴平行边（block-start/end）：首/末 line 全部 item
                        if is_first_line && ps.margin_trim.block_start {
                            taffy_style.margin.top = zero;
                        }
                        if is_last_line && ps.margin_trim.block_end {
                            taffy_style.margin.bottom = zero;
                        }
                    }
                    FlexDirectionValue::Column => {
                        // cross 轴平行边（block-start/end）：每 column 首/末 item
                        if is_line_first && ps.margin_trim.block_start {
                            taffy_style.margin.top = zero;
                        }
                        if is_line_last && ps.margin_trim.block_end {
                            taffy_style.margin.bottom = zero;
                        }
                        // 主轴平行边（inline-start/end）：首/末 column 全部 item
                        if is_first_line && ps.margin_trim.inline_start {
                            taffy_style.margin.left = zero;
                        }
                        if is_last_line && ps.margin_trim.inline_end {
                            taffy_style.margin.right = zero;
                        }
                    }
                    _ => {}
                }
            }
        }
    }

    // R1284：`<br>` 经 convert_display 映射为 taffy Block leaf（无内容 → height 0）。
    // 当 br 处于 block 兄弟之间（如 `<div/><br><div/>`），它作为 direct block 子渲染
    // 0px 高（chromium ~line-height），致后续块累积垂直错位（table-cell-width-0 等）。
    // CSS §10.8.1：空 line box 仍含 strut（容器 line-height）。给 br 的 taffy min-height
    // 设 line-height strut，使其占一行高。
    // **仅当 br 有 block-level in-flow 同胞时应用**——否则 br 在 inline 内容中（如
    // `<p>a<br>b</p>`）由父 IFC 的 InlineItem::Br 处理，加 min-height 会双计（taffy 子 +
    // IFC 行）致回归（css-text -7 实证）。kill-switch `ZW_BR_LINEHEIGHT=0`（default-on）。
    if ctx.flags.br_lineheight()
        && doc
            .get(dom_id)
            .is_some_and(|n| matches!(&n.kind, NodeKind::Element(e) if e.local_name().eq_ignore_ascii_case("br")))
        && doc.parent_node(dom_id).is_some_and(|pid| {
            doc.child_nodes(pid).iter().any(|&s| {
                use zero_css_parser::values::DisplayValue;
                s != dom_id
                    && styles.get(&s).is_some_and(|st| {
                        matches!(
                            st.display,
                            DisplayValue::Block
                                | DisplayValue::Flex
                                | DisplayValue::Grid
                                | DisplayValue::Table
                                | DisplayValue::ListItem
                                | DisplayValue::FlowRoot
                        )
                    })
            })
        })
    {
        let (_fs, lh) = crate::inline::resolve_font_metrics(Some(&computed));
        if lh > 0.0 {
            taffy_style.min_size.height = taffy::style::Dimension::length(lh);
        }
    }

    // 替换元素固有尺寸：检测 <img> 元素并注入 HTML 属性中的 width/height，
    // 无属性时回退到解码后的固有尺寸（img_intrinsic_sizes）
    apply_replaced_element_sizing(
        &mut taffy_style,
        &computed,
        doc,
        styles,
        dom_id,
        &ctx.img_intrinsic_sizes,
        &ctx.img_intrinsic_ratios,
        &ctx.img_intrinsic_no_ratio,
    );

    // R3912：记录**原始** box_sizing（R3854 会把 BorderBox auto <ratio> 转 ContentBox
    // 输入，转后 taffy_style.box_sizing 不再反映作者声明；R3912 pass 以此为 gate）。
    let original_box_sizing = taffy_style.box_sizing;

    // R5042（css-sizing-4 §4.1）：aspect-ratio 不适用于内部表盒（table-internal boxes
    // 明示排除）——converter 源头清零（R5041）只挡 taffy_style.aspect_ratio 通路，本
    // R3854/R3912 两 pass 直读 computed.aspect_ratio 写 transferred 尺寸（table-element-
    // 001 th width:100 + ratio 1/1 → 高 100 应行高 50），须同源排除。表元素自身
    //（display:Table）不排除（ratio 适用，017 第二表 ✓）。
    let is_table_internal = matches!(
        computed.display,
        DisplayValue::TableRow
            | DisplayValue::TableRowGroup
            | DisplayValue::TableHeaderGroup
            | DisplayValue::TableFooterGroup
            | DisplayValue::TableCell
            | DisplayValue::TableCaption
            | DisplayValue::TableColumn
            | DisplayValue::TableColumnGroup
    );

    // R3854：CSS Sizing 4 §3.1 `aspect-ratio: auto && <ratio>` 的 ratio 恒作用于 **content box**
    //（裸 `<ratio>` 作用于 box-sizing 指定的盒；两值语义 spec 明文分立）。apply 层剥掉 auto 只留
    // ratio float，taffy 在 box_sizing=BorderBox 时把 ratio 施于 border-box → `auto <ratio>` +
    // border-box + padding/border 时 transferred 尺寸错误（block-aspect-ratio-004：ratio auto 1/1
    // + width:100 + pl:50 应 content 50/1=50，旧按 bb 100/1=100）。修：非替换元素（替换元素走
    // apply_replaced_element_sizing 固有比覆盖，032 实证不可同路）+ auto-flag + BorderBox + 单侧
    // Px/auto + min/max unset 时，taffy 输入降为 content-box 语义——Px 侧减 padding+border、
    // box_sizing 改 ContentBox（taffy 按 content-box 施 ratio，bb = content + pb 还原正确 bb）。
    // 仅水平书写模式（垂直轴交换在 apply_vertical_writing_mode 处理，语义正交）。
    {
        let is_replaced_tag = doc.get(dom_id).is_some_and(|n| {
            matches!(&n.kind, NodeKind::Element(e)
                if matches!(e.local_name(), "img" | "canvas" | "video" | "embed" | "object" | "applet" | "iframe" | "svg"
                    // R5001：audio 控件自然尺寸赢过 CSS ar（035，两处 R3854/R3912 门同步）
                    | "audio"))
        });
        let max_w_unset = matches!(computed.max_width, LengthValue::Auto)
            || matches!(computed.max_width, LengthValue::Px(v) if v.is_infinite());
        let max_h_unset = matches!(computed.max_height, LengthValue::Auto)
            || matches!(computed.max_height, LengthValue::Px(v) if v.is_infinite());
        if computed.aspect_ratio_auto
            && computed.aspect_ratio.is_some()
            && !is_replaced_tag
            && !is_table_internal
            && taffy_style.box_sizing == taffy::style::BoxSizing::BorderBox
            && matches!(computed.writing_mode, WritingModeValue::HorizontalTb)
            && !computed.contain.has_size()
            && matches!(computed.min_width, LengthValue::Auto)
            && matches!(computed.min_height, LengthValue::Auto)
            && max_w_unset
            && max_h_unset
        {
            let fs = zero_style_system::computed::resolve_length(&computed.font_size, 16.0, None, None);
            let px = |l: &LengthValue| -> f64 {
                match l {
                    LengthValue::Auto => 0.0,
                    other => zero_style_system::computed::resolve_length(other, fs, None, None),
                }
            };
            let pbw = px(&computed.padding_left)
                + px(&computed.padding_right)
                + px(&computed.border_left_width)
                + px(&computed.border_right_width);
            let pbh = px(&computed.padding_top)
                + px(&computed.padding_bottom)
                + px(&computed.border_top_width)
                + px(&computed.border_bottom_width);
            match (&computed.width, &computed.height) {
                (LengthValue::Px(w), LengthValue::Auto) => {
                    taffy_style.size.width = taffy::style::Dimension::length((*w - pbw).max(0.0) as f32);
                    taffy_style.box_sizing = taffy::style::BoxSizing::ContentBox;
                }
                (LengthValue::Auto, LengthValue::Px(h)) => {
                    taffy_style.size.height = taffy::style::Dimension::length((*h - pbh).max(0.0) as f32);
                    taffy_style.box_sizing = taffy::style::BoxSizing::ContentBox;
                }
                _ => {}
            }
        }
    }

    // R3912：taffy 0.12 的 aspect_ratio 恒作用于 **border-box**（无视 box_sizing）——
    // box-sizing:content-box 的非替换盒（CSS 默认）一侧显式时，taffy 以 border-box 维
    // 推导 auto 侧（block-aspect-ratio-005：width:50 content + pl:50 → bb 宽 100 → 高
    // 100，应 content 50/1=50），且显式侧被 min/max 钳制后 taffy 还会反推显式侧
    //（block-aspect-ratio-049：height:100 显式 + ratio 1/2 + min-width:100 → taffy 由
    // 钳后宽 100 反推高 200，应保持显式 100）。修（content-box 侧；BorderBox 侧归
    // R3854，其 Px 语义为 border-box 须减 pb）：非替换 + 非 flex/grid item + 水平书写
    // + 恰一侧显式 Px 且另一侧纯 Auto 时，**清除 taffy aspect_ratio 并显式设 auto 侧**
    //（content-box：specified Px 即 content 维；transferred = **min/max 钳后**显式侧
    // ×/÷ ratio，css-sizing-4 §4.1/§4.2——033 width:300+max-width:100 应按 100 传高）。
    // content-box 下 bare <ratio> 与 `auto <ratio>` 同为 content-box 语义（§3.1 前者按
    // box-sizing 指定盒=content box，后者恒 content box），统一处理。Min/Max/FitContent
    // 关键字侧归 R3794 系 intrinsic 解析；带 in-flow 子盒的 width 侧跳过（csswg #6071：
    // transferred max-width 不钳 content-based minimum，043 子宽 100 应撑开——taffy
    // aspect_ratio 路径既有行为恰已通过）。flex item 跳过（flex-line cross 交互）。
    // 替换元素归 apply_replaced_element_sizing（固有比覆盖路径不同）。
    {
        let is_replaced_tag = doc.get(dom_id).is_some_and(|n| {
            matches!(&n.kind, NodeKind::Element(e)
                if matches!(e.local_name(), "img" | "canvas" | "video" | "embed" | "object" | "applet" | "iframe" | "svg"
                    // R5001：audio 控件自然尺寸赢过 CSS ar（035，两处 R3854/R3912 门同步）
                    | "audio"))
        });
        let parent_is_flex_grid = doc.parent_node(dom_id).and_then(|p| styles.get(&p)).is_some_and(|ps| {
            matches!(
                ps.display,
                DisplayValue::Flex | DisplayValue::InlineFlex | DisplayValue::Grid | DisplayValue::InlineGrid
            )
        });
        let is_abspos = !matches!(computed.position, PositionValue::Static);
        let is_auto = |v: &LengthValue| matches!(v, LengthValue::Auto);
        if std::env::var("ZW_AR_CONTENT_TRANSFER").as_deref() != Ok("0")
            && let Some(ratio) = computed.aspect_ratio
            && !is_replaced_tag
            && !is_table_internal
            && !parent_is_flex_grid
            && !is_abspos
            && matches!(computed.writing_mode, WritingModeValue::HorizontalTb)
            && !computed.contain.has_size()
            && original_box_sizing == taffy::style::BoxSizing::ContentBox
        {
            let ratio = f64::from(ratio);
            // content-box：specified Px = content 维；min/max Px 同为 content 维直接钳制。
            let clamp_dim = |v: f64, min_v: &LengthValue, max_v: &LengthValue| -> f64 {
                let mut v = v;
                if let LengthValue::Px(mx) = max_v {
                    if mx.is_finite() {
                        v = v.min(*mx);
                    }
                }
                if let LengthValue::Px(mn) = min_v {
                    v = v.max(*mn);
                }
                v.max(0.0)
            };
            match (&computed.width, &computed.height) {
                (LengthValue::Px(w), h) if *w > 0.0 && is_auto(h) => {
                    let content_w = clamp_dim(*w, &computed.min_width, &computed.max_width);
                    taffy_style.aspect_ratio = None;
                    taffy_style.size.height = taffy::style::Dimension::length((content_w / ratio) as f32);
                }
                (w, LengthValue::Px(h)) if *h > 0.0 && is_auto(w) => {
                    // width 侧：transferred = 钳后 h × ratio；**automatic content minimum
                    // 不被 transferred 钳**（css-sizing-4 §4.1/043 assert「The transferred
                    // maximum width does not clamp the automatic content-based minimum
                    // width」）——in-flow 块级子的 definite Px content 宽是其 min-content
                    // 贡献的常见形态（043/015：子宽 100 → 宽 100；无块级子时纯 transferred）。
                    // 旧实现遇 element 子整体跳过（taffy ar 路径宽 50 塌，015/043 1.05%）。
                    let content_min_child = doc
                        .child_nodes(dom_id)
                        .iter()
                        .filter_map(|&c| {
                            let cs = styles.get(&c)?;
                            if !matches!(cs.display, DisplayValue::Block | DisplayValue::FlowRoot)
                                || !matches!(cs.width, LengthValue::Px(v) if v > 0.0)
                                || !matches!(cs.position, PositionValue::Static)
                            {
                                return None;
                            }
                            match &cs.width {
                                LengthValue::Px(v) => {
                                    let frame = resolve_tree_definite_real_length(&cs.padding_left, cs).unwrap_or(0.0)
                                        + resolve_tree_definite_real_length(&cs.padding_right, cs).unwrap_or(0.0)
                                        + resolve_tree_definite_real_length(&cs.border_left_width, cs).unwrap_or(0.0)
                                        + resolve_tree_definite_real_length(&cs.border_right_width, cs).unwrap_or(0.0);
                                    Some(*v as f32 + frame)
                                }
                                _ => None,
                            }
                        })
                        .fold(0.0_f32, f32::max);
                    let content_h = clamp_dim(*h, &computed.min_height, &computed.max_height);
                    let transferred = (content_h * ratio) as f32;
                    taffy_style.aspect_ratio = None;
                    taffy_style.size.width =
                        taffy::style::Dimension::length(transferred.max(content_min_child).max(0.5));
                }
                _ => {}
            }
        }
    }

    // R1365：flex item 的 flex-basis 为百分比且容器 main 尺寸不明确时，item 的 main-size
    // 属性（height/width）不应被当 definite（CSS-Flexbox §9 + §7.1：百分比 flex-basis 对不明确
    // 容器回退到 content，显式 main-size 属性被忽略）。converter 已从 main-size 属性设了 definite
    // size.main，致 taffy 优先用它（如 flex-basis-010：height:500 被用，应回退 content 100）。
    // 修复：百分比 flex-basis + 容器 main 不明确（auto）→ 把 item 的 size.main 改 auto。
    // 仅水平书写模式（vertical 主/交叉轴互换）。
    {
        use zero_css_parser::values::{DisplayValue, FlexDirectionValue};
        use zero_style_system::property::types::{FlexBasisValue, WritingModeValue};
        if matches!(computed.writing_mode, WritingModeValue::HorizontalTb)
            && let Some(parent_id) = doc.parent_node(dom_id)
            && let Some(ps) = styles.get(&parent_id)
            && matches!(ps.display, DisplayValue::Flex | DisplayValue::InlineFlex)
        {
            let is_column = matches!(
                ps.flex_direction,
                FlexDirectionValue::Column | FlexDirectionValue::ColumnReverse
            );
            let basis_is_percentage = matches!(computed.flex_basis, FlexBasisValue::Length(LengthValue::Percentage(_)));
            // 容器 main 尺寸不明确：column→height auto，row→width auto。
            let parent_main_indefinite = if is_column {
                matches!(ps.height, LengthValue::Auto)
            } else {
                matches!(ps.width, LengthValue::Auto)
            };
            if basis_is_percentage && parent_main_indefinite {
                if is_column {
                    taffy_style.size.height = taffy::style::Dimension::auto();
                } else {
                    taffy_style.size.width = taffy::style::Dimension::auto();
                }
            }
        }
    }

    // 多列容器：设置 overflow: Hidden 阻止 taffy 内部的父子 margin 折叠。
    // CSS Multi-column Layout Module §2 规定多列容器建立 BFC。
    // taffy 的 is_scroll_container() 仅对 Hidden/Scroll 返回 true，Clip 不会阻止折叠。
    // 此处仅影响 taffy 的 margin 折叠行为，不影响视觉裁剪
    // （paint 层使用 LayoutBox.overflow_x/y 做裁剪，不依赖 taffy overflow）。
    {
        use zero_style_system::property::types::{ColumnCountComputedValue, ColumnWidthComputedValue};
        let is_multicol = !matches!(computed.column_count, ColumnCountComputedValue::Auto)
            || !matches!(computed.column_width, ColumnWidthComputedValue::Auto);
        if is_multicol {
            taffy_style.overflow.x = taffy::style::Overflow::Hidden;
            taffy_style.overflow.y = taffy::style::Overflow::Hidden;
        }
    }

    // 刀 k383㉘ R6928（css-overflow-4 §line-clamp × css-align-3 §4.2 last
    // baseline）：line-clamp Count(n) 行预算入 taffy 样式——块基线链 last 记账
    // 切片到预算内行（预算外行 postprocess 期收缩隐藏；flex-align-baseline-
    // line-clamp-001 判例）。Auto 由块尺寸约束驱动（布局期才可知），converter
    // 不预演。
    if let zero_style_system::property::types::LineClampComputedValue::Count(n) = computed.line_clamp {
        taffy_style.line_clamp_max_lines = Some(n);
    }

    // R5158（CSS Overflow 3 §3.3 body→viewport 传播的 taffy 半边）：html 两轴 visible
    // 且 body 非 visible 时，body 的 used overflow = visible（R3923 已在 engine.rs 落实
    // LayoutBox 层——裁剪与 postprocess BFC 判定归位），但 taffy 样式仍按 computed
    // Hidden 建 is_scroll_container → taffy 父子 margin 折叠被抑制：body{overflow:hidden}
    // 的首子 `<p>` margin 不与 body 塌缩，内容整体 +8px（contain-size-grid-002 残差
    // 0.62% 实证，chromium 侧塌缩照常）。此处把传播同步到 taffy 样式，使 taffy 折叠
    // 行为与 used value 一致。传播条件与 engine.rs R3923 同源（body 亲父 html + html
    // 两轴 visible + body 任一轴非 visible + 双方无 containment）；视口消费半边仍为
    // no-op（ZW 无视口滚动，R3923 注记）。仅影响 taffy 折叠，不影响视觉裁剪。
    // kill-switch `ZW_BODY_OVERFLOW_VISIBLE=0`。
    // driving: css/css-contain/contain-size-grid-002（残差）。
    if body_overflow_visible_enabled()
        && (computed.overflow_x != OverflowValue::Visible || computed.overflow_y != OverflowValue::Visible)
        && matches!(
            computed.contain,
            zero_style_system::property::types::ContainComputedValue::None
        )
        && doc
            .get(dom_id)
            .is_some_and(|n| matches!(&n.kind, zero_dom::NodeKind::Element(e) if e.local_name() == "body"))
        && doc.parent_node(dom_id).is_some_and(|pid| {
            matches!(
                doc.get(pid).map(|n| &n.kind),
                Some(zero_dom::NodeKind::Element(pe)) if pe.local_name() == "html"
            ) && styles.get(&pid).is_some_and(|ps| {
                ps.overflow_x == OverflowValue::Visible
                    && ps.overflow_y == OverflowValue::Visible
                    && matches!(
                        ps.contain,
                        zero_style_system::property::types::ContainComputedValue::None
                    )
            })
        })
    {
        taffy_style.overflow.x = taffy::style::Overflow::Visible;
        taffy_style.overflow.y = taffy::style::Overflow::Visible;
    }

    // R3755（CSS 2.1 §9.4.1 + CSS Containment §3/§4）：建立 BFC 的元素——display:flow-root、
    // display:inline-block（原子 inline-level）、contain:layout|paint（content = layout+paint
    // 含之）——同样设置 taffy overflow: Hidden 阻止 taffy 内部的父子 margin 折叠与
    // collapse-through。谓词与 engine.rs is_flow_root（后置 LayoutBox 旗标）同源；仅影响
    // taffy margin 折叠行为，不影响视觉裁剪（同上 multicol 模式）。
    // driving: css/css-contain/contain-content-002（嵌套 contain:content 链，子 mt 被折叠
    // 出父盒 → 三层背景同 y 重叠，19.6% 离散 fail）。
    {
        // 注：inline-block / flow-root 虽按 CSS 亦建立 BFC，但其 float 环绕/收缩几何
        //（floats-wrap-bfc-* 左表案、css-sizing bfc-next-to-float-2、margin-trim
        // block-in-inline-005）与 ZW 既有 float-avoidance 路径交互 net 负（flow-root arm
        // 单独 -2：bfc-next-to-float-2 + replaced-next-to-float-2，margin-trim-005 亦
        // flow-root），本轮仅纳入 contain 系（net +2 contain independent-formatting-context
        // 翻绿 + contain-content-002 19.60→14.70），flow-root/inline-block float-adjacent
        // BFC narrowing 留待 float_positioning 深路径专项。
        // R3814：table-caption 同样抑制 taffy 内部父子 margin 折叠（CSS2 §17.4.1
        // caption 建立独立格式化上下文——margin-collapsing-in-table-caption-002：caption
        // 内 div mt 100 应 contained 为 caption 内部空间（chromium caption 100×100），
        // taffy 折叠后 caption h=0）。
        // BFC-INLINE-MARGIN face 判别字面在模块顶层（BFC_INLINE_MARGIN_FACE_MARKER）。
        let establishes_bfc = matches!(computed.display, DisplayValue::TableCaption)
            // R4251（CSS2 §9.4.1）：display:flow-root 建立 BFC——taffy overflow:Hidden
            // 阻止父子 margin 折叠穿透。R3755 曾因 float-adjacent 负交互（bfc-next-to-
            // float-2 / replaced-next-to-float-2 / margin-trim-005 均含 float 或相邻
            // float 几何）收窄；本轮仅**无 float 文档**启用（ctx.has_any_float 位测）——
            // float-avoidance 几何无从交互，负回归面被 gate 整体排除。driving:
            // css/css-box/margin-trim/block-in-inline-002..007、block-end-self-collapsing-
            // block-start-margin ×2（trim 后余 margin 穿透 flow-root → 方块整体下移）。
            || (matches!(computed.display, DisplayValue::FlowRoot) && !ctx.float_precedes(dom_id))
            // BFC-INLINE-MARGIN（CSS2 §9.4.1 + §8.3.1）：display:inline-block 原子
            // inline-level 盒建立独立 BFC——与流内子的 margin 不折叠，容器高度须含
            // 首子 margin-box。taffy 0.12 在容器无 border/padding-top 时把首个流内
            // 块子的 margin-top 折叠进容器自身 margin（§8.3.1 parent-child collapse），
            // 容器高度丢 mt（css-values calc-size-height-box-sizing 容器断言期望
            // 22＝19 border-box＋2 mt＋1 mb，got 20＝mt 被折出）。R3755 曾因
            // float-adjacent 负交互（floats-wrap-bfc-* 左表案 / css-sizing
            // bfc-next-to-float-2 / margin-trim block-in-inline-005，均含前置 float）
            // 排除 inline-block；沿用 R4251 flow-root 同款 float_precedes gate 收窄
            // 复启——无前置 float 时负回归面整体不存在。
            // 另一 gate：父为 flex/grid 容器时本臂不 firing——flex/grid 项的 margin
            // 本不与容器折叠（抑制无收益），而 taffy 将 overflow:Hidden 项按
            // scroll container 处理（style::Overflow::is_scroll_container 含 Hidden），
            // 自动最小尺寸被钳 0（flexbox §4.5 / grid §6.6，flexbox.rs:870 与
            // track_sizing.rs:598 消费点）→ 项可缩到内容以下，纯下行风险。
            || (matches!(computed.display, DisplayValue::InlineBlock)
                && !ctx.float_precedes(dom_id)
                && !doc.parent_node(dom_id).is_some_and(|pid| {
                    styles.get(&pid).is_some_and(|ps| {
                        matches!(
                            ps.display,
                            DisplayValue::Flex
                                | DisplayValue::InlineFlex
                                | DisplayValue::Grid
                                | DisplayValue::InlineGrid
                        )
                    })
                }))
            // R4251（CSS Overflow 4 §line-clamp）：line-clamp 非 none 的块容器建立独立
            // 格式化上下文——同臂抑制 taffy 父子 margin 折叠穿透。R4251 flow-root 臂使
            // line-clamp-auto-030..032 的 **ref 页**（display:flow-root）margin 转为
            // contained 而 test 页（line-clamp: auto）仍穿透 → 差异暴露；补本臂使两侧
            // 同语义（029-ref 同域 ref 基础设施案）。driving: line-clamp-auto-030..032。
            || (!matches!(
                computed.line_clamp,
                zero_style_system::property::types::LineClampComputedValue::None
            ) && !matches!(
                computed.display,
                DisplayValue::Inline | DisplayValue::Contents | DisplayValue::None
            ))
            || ((computed.contain.has_layout() || computed.contain.has_paint())
                && !matches!(
                    computed.display,
                    DisplayValue::Inline | DisplayValue::Contents | DisplayValue::None
                ));
        if establishes_bfc && !matches!(taffy_style.overflow.y, taffy::style::Overflow::Scroll) {
            taffy_style.overflow.x = taffy::style::Overflow::Hidden;
            taffy_style.overflow.y = taffy::style::Overflow::Hidden;
        }
    }

    // CSS Box Alignment 3 §8.3 / CSS Grid 1 §11.1 (https://www.w3.org/TR/css-align-3/#gaps):
    // 混合长度+百分比的 `gap: calc(20px + 5%)` 经 taffy linear_calcs 精确传递给轨道定尺与
    // 不定尺寸二次解析，避免 convert_length_to_lp 丢失定长项（grid-gutters-009..012）。
    if matches!(
        computed.display,
        DisplayValue::Grid | DisplayValue::InlineGrid | DisplayValue::Flex | DisplayValue::InlineFlex
    ) {
        let eval_linear_gap = |v: &LengthValue, fallback: &LengthValue| -> Option<(f32, f32)> {
            let effective = if matches!(v, LengthValue::Px(x) if *x == 0.0) {
                fallback
            } else {
                v
            };
            let LengthValue::Calc(expr) = effective else {
                return None;
            };
            let font_px = match computed.font_size {
                LengthValue::Px(f) if f.is_finite() && f > 0.0 => f,
                _ => 16.0,
            };
            let eval_at = |basis: f64| -> Option<f64> {
                let cctx = zero_css_parser::values::CalcContext {
                    parent_length: Some(basis),
                    font_size: Some(font_px),
                    viewport_width: Some(f64::from(viewport_w)),
                    viewport_height: Some(f64::from(viewport_h)),
                    ..Default::default()
                };
                zero_css_parser::values::eval_calc_with_context(expr, &cctx).filter(|x| x.is_finite())
            };
            let v0 = eval_at(0.0)?;
            let v100 = eval_at(100.0)?;
            let v200 = eval_at(200.0)?;
            if ((v200 - v100) - (v100 - v0)).abs() > 1e-3 {
                return None;
            }
            Some((v0 as f32, ((v100 - v0) / 100.0) as f32))
        };
        if let Some((px, pct)) = eval_linear_gap(&computed.column_gap, &computed.gap) {
            taffy_style.gap.width = if pct.abs() < 1e-6 {
                taffy::style::LengthPercentage::length(px.max(0.0))
            } else {
                taffy::style::LengthPercentage::calc(ctx.taffy.register_linear_calc(px, pct))
            };
        }
        if let Some((px, pct)) = eval_linear_gap(&computed.row_gap, &computed.gap) {
            taffy_style.gap.height = if pct.abs() < 1e-6 {
                taffy::style::LengthPercentage::length(px.max(0.0))
            } else {
                taffy::style::LengthPercentage::calc(ctx.taffy.register_linear_calc(px, pct))
            };
        }
    }

    // 垂直书写模式轴交换
    // CSS Writing Modes §7.1：在垂直书写模式中，水平/垂直维度互换。
    // 当父元素（即当前元素的 containing block）具有 vertical writing mode 时，
    // 交换盒模型属性使 taffy 以「水平=行内」模型计算布局，
    // 然后在提取结果时交换坐标还原视觉位置。
    //
    // 注意：此轴交换仅影响布局盒的几何位置。文本字符的垂直排列（逐字竖排）
    // 和字符旋转由 paint 层的 GlyphPrimitive.rotation 字段控制。
    let is_vertical = parent_writing_mode.is_vertical_block_flow();
    // 刀 k38391（css-writing-modes-3 §7.1）：own-vertical grid 物理帧空间转置门。
    // 父横排（本节点未进 converter 交换帧，taffy 空间槽＝物理轴）＋自身竖排＋
    // grid 容器＋非 R6922 免交换域：taffy grid compute 内部做空间轴转置（行/块
    // 轴读物理宽槽）并在输出侧逆转置——否则行轴自由空间吃物理高槽（vertical-lr
    // space-between 第二行 offsetLeft 260 应 360）。R6922 zone 内子树物理 CSS 直入
    // taffy（免交换臂），转置门抑制保持既有帧；竖排父交换帧内的 grid 已转置一致
    // （converter 交换），同样不置位。
    taffy_style.grid_space_transpose = !parent_writing_mode.is_vertical_block_flow()
        && !parent_in_r6922_zone
        && computed.writing_mode.is_vertical_block_flow()
        && matches!(computed.display, DisplayValue::Grid | DisplayValue::InlineGrid);
    // R6922（css-flexbox-1 §5.1 + css-writing-modes-3 §7.1）：正交 flex 根物理帧域——
    // 根已按物理帧翻译方向（下方 R6922 臂），其 **整棵 item 子树** 保持物理 CSS 直接
    // 进 taffy（honest column 帧）：域旗随 build 递归传播（读 build 父链，contents
    // 包装等 build 父≠DOM 父的边界与 parent_writing_mode 既有口径一致），item 内层
    // 孙代不再交换——否则孙代交换帧尺寸会污染 item 的 taffy 内容尺寸（wmvert-001
    // b(width:auto) 内 fixedSizeChild 实证：孙 w30 交换成 taffy w10 → b intrinsic
    // 30→10 → 行 stretch 分布全错）。与 engine.rs extract_layout 的 R6922 免
    // un-transpose 域同构，两处须同步修改。
    if is_vertical && !parent_in_r6922_zone {
        // R5467 缺陷 2¹²（css-sizing-3 §5.2.2 + css-writing-modes-3 §7.3 正交链）：
        // 交换帧 % 尺寸解析基址错位——taffy 把子 % 对父 taffy 槽可用空间解析，而
        // 竖排容器的 taffy 槽是交换帧 junk（探针 2026-12-04：img height:50% 竖排
        // auto p → 400＝50%×ICB 宽 800；definite CB 200 也不对父行内轴）。按轴映射
        // 预解析：物理高（竖排行内轴）% 对 CB 行内尺寸（父 CSS height Px 定值）、
        // 物理宽（竖排块轴）% 对 CB 块尺寸（父 CSS width Px 定值）；indefinite →
        // 0（% 对 auto 高解析 auto，css-sizing §5.2.2——replaced 无固有/attr 信号
        // → 用值 0，chrome oracle img 40×0；taffy auto 路径实测塌向可用空间 800
        // 非 0，故直写 0。attr 不参与：CSS height 存在时 attr presentational hint
        // 已被覆盖，img height=30 + height:50% oracle 亦 40×0。min/max % 钳 FIXME）。
        // kill-switch `ZW_ORTHO_PCT_AXIS=0`（进程级单读，orthog_pct_axis_enabled）。
        if orthog_pct_axis_enabled()
            && let Some(ps) = doc.parent_node(dom_id).and_then(|p| styles.get(&p))
        {
            // Dimension 是 CompactLength 新类型（tag+value，% 为 [0,1] 分数）；
            // calc() 值 tag 不同、此处不解析（FIXME）。
            if taffy_style.size.height.tag() == taffy::style::CompactLength::PERCENT_TAG {
                let frac = taffy_style.size.height.value();
                taffy_style.size.height = match ps.height {
                    LengthValue::Px(v) if v.is_finite() && v > 0.0 => taffy::style::Dimension::length(frac * v as f32),
                    // indefinite → auto → replaced 无固有/attr 信号 → 用值 0；
                    // taffy auto 在交换帧塌向可用空间（探针实测 800 非 0），
                    // 故直写 0。非 replaced 的内容高语义 FIXME。
                    _ => taffy::style::Dimension::length(0.0),
                };
            }
            if taffy_style.size.width.tag() == taffy::style::CompactLength::PERCENT_TAG {
                let frac = taffy_style.size.width.value();
                taffy_style.size.width = match ps.width {
                    LengthValue::Px(v) if v.is_finite() && v > 0.0 => taffy::style::Dimension::length(frac * v as f32),
                    _ => taffy::style::Dimension::length(0.0),
                };
            }
        }
        crate::converter::apply_vertical_writing_mode(&mut taffy_style);
        // R5468 探针定谳（2026-12-05 pmprobe4 A/B）：此处**不**做 rl 向 margin 槽位
        // 再镜像——通用交换的槽位与 un-transpose 位置通道自洽（五探针 px/% ml/mr/
        // 多列全 chrome 精确），rl 向镜像反而把 kid x 全翻（mlpx 40→0）。病灶仅在
        // 塌穿通道（件 A：容器块轴 margin 不与子代折叠）。
    } else if is_vertical {
        // R6922G16B（css-flexbox-1 §8.5 + css-writing-modes-3 §7.1）：zone 内
        // **嵌套**竖排 flex 容器的 item（父亦竖排 flex、且父非已翻译的正交根）
        // taffy 帧是转置帧——CSS row 主轴 = 行内轴落在 taffy X、交叉轴 = 块轴
        // 落在 taffy Y（engine.rs 链公式 parenth−(y+h) 镜像同约定）。item 物理
        // margin 槽按自身写向映射：块轴 margin（vrl: right=block-start /
        // left=block-end；vlr 反之）→ taffy 交叉槽（top/bottom，镜像下 top =
        // 物理 block-start），行内轴 margin（物理 top/bottom）→ taffy 主槽
        //（left/right）。根 item 帧已随 R6922 根翻译（X=cross=物理水平），块
        // 容器子（链 G12/KV3 旧口径）帧同物理槽位——两者不动：taffy 在这两帧
        // 不落块轴 margin 位移，由链 −mbs 项按样式回补（r6922g12kv4/g13 mbs、
        // g14/g15 根 item 钉测守护）。flex-004 wrap 分区实证：margin-block 留
        // 主槽时 item 占主轴外延（fs30 主轴外延 30+20 → 3 行分区），移交叉槽
        // 后 §8.5 两行分区闭合 8/8 want。padding/border 不对称变体无失败键
        // 驱动 FIXME(R6922)。
        let parent_style = doc.parent_node(dom_id).and_then(|p| styles.get(&p));
        let parent_is_flex =
            parent_style.is_some_and(|ps| matches!(ps.display, DisplayValue::Flex | DisplayValue::InlineFlex));
        // 父是否已翻译正交根：父竖排 flex 且祖代 htb（或无祖代，body 直下）。
        let parent_gp_htb = doc
            .parent_node(dom_id)
            .and_then(|p| doc.parent_node(p))
            .map(|gp| {
                styles
                    .get(&gp)
                    .map(|gs| !gs.writing_mode.is_vertical_block_flow())
                    .unwrap_or(true)
            })
            .unwrap_or(true);
        let parent_is_translated_root = parent_is_flex && parent_writing_mode.is_vertical_block_flow() && parent_gp_htb;
        if parent_is_flex && !parent_is_translated_root {
            let old = taffy_style.margin;
            let (block_start, block_end) = if matches!(computed.writing_mode, WritingModeValue::VerticalRl) {
                (old.right, old.left)
            } else {
                (old.left, old.right)
            };
            taffy_style.margin.top = block_start;
            taffy_style.margin.bottom = block_end;
            taffy_style.margin.left = old.top;
            taffy_style.margin.right = old.bottom;
        }
    }
    // R6922（css-flexbox-1 §5.1/§9 + css-writing-modes-3 §7.1）：正交 flex 根方向
    // 翻译臂。vertical 写向 flex 容器（父 htb）的 row 主轴 = 行内轴 = 物理竖直 =
    // taffy column——容器**不**进交换帧（物理足迹保留：body 内兄弟堆叠/页高不变，
    // offset-y 断言依赖），仅按写向翻译 flex-direction 并把 gap w↔h 换槽，taffy 以
    // htb 同款 flex 行算法在物理帧内计算（wrap/align-content/align-items/stretch
    // 全走 taffy 原生——探针 D/H/H2 与 htb column 容器逐位同构实证）。item 由上方
    // 免交换臂接力；输出侧见 engine.rs extract_layout（免 un-transpose + content-box
    // rebasing + RL 行序镜像）。block 容器正交根不在此臂（12.7 vertical_block_flow
    // 通道负责）；sideways 变体 parse 时已归一（R1785）。
    let is_r6922_flex_root = !is_vertical
        && matches!(parent_writing_mode, WritingModeValue::HorizontalTb)
        && computed.writing_mode.is_vertical_block_flow()
        && matches!(computed.display, DisplayValue::Flex | DisplayValue::InlineFlex);
    if is_r6922_flex_root {
        // 方向翻译：row 族主轴 = 行内轴（vertical 两写向均物理上→下；sideways-lr
        // 行内反向，R4443 臂 inline_up 携带）→ taffy column 族；
        // column 族主轴 = 块轴——LR 块流左→右 = taffy row，RL 右→左 = taffy
        // row-reverse（RL 的反向在 taffy 主轴吸收，物理镜像只在输出侧行序一处）。
        // direction:rtl（css-writing-modes-3 §2 行内基向）翻行内轴：row 族主轴随
        // 之翻边（css-flexbox-1 §5.1 vrl+rtl+row 主起点 = 物理底——R6915 pin
        // in-flow vrl rtl row (40,10) 实证），映射在 column 族内翻 Row↔RowReverse。
        // taffy Direction 在本根**中性化为 Ltr**：converter R3931 按 CSS direction
        // 接线 taffy Direction，而 taffy 的 rtl 语义轴属 taffy 帧（Row 翻主、Column
        // 翻交叉，flexbox.rs:2065/:2247）——翻译后 css row→taffy column 使 rtl 的
        // taffy 交叉翻边落错轴（RL row+rtl 双翻：taffy 已右锚、镜像再翻回 0，
        // 探针实证 taffy loc x=40→extract 0），LR row+rtl 则 taffy 交叉翻边把 css
        // 块轴交叉（rtl 不触及）错翻。方向语义全部由本映射（主轴翻边）＋输出侧
        // RL 镜像（交叉翻边）表达，taffy 侧必须中性。column 族翻**交叉**（行内）
        // 轴——rtl/slr 行内基向反转的对齐侧——k38446 起由输出侧行内镜像臂统一
        // 表达（engine.rs extract_layout，negative-overflow oracle 驱动）。
        let rtl = matches!(computed.direction, zero_style_system::DirectionValue::Rtl);
        taffy_style.flex_direction = match computed.writing_mode {
            WritingModeValue::VerticalRl => match taffy_style.flex_direction {
                taffy::style::FlexDirection::Row if rtl => taffy::style::FlexDirection::ColumnReverse,
                taffy::style::FlexDirection::RowReverse if rtl => taffy::style::FlexDirection::Column,
                taffy::style::FlexDirection::Row => taffy::style::FlexDirection::Column,
                taffy::style::FlexDirection::RowReverse => taffy::style::FlexDirection::ColumnReverse,
                taffy::style::FlexDirection::Column => taffy::style::FlexDirection::RowReverse,
                taffy::style::FlexDirection::ColumnReverse => taffy::style::FlexDirection::Row,
            },
            _ => {
                // R4443 sideways-lr 行内基向翻边：slr 与 vertical-lr 块流同向（左→右），
                // 行内轴反向（css-writing-modes-3 §5 sideways-lr 行内自底向上；R1785
                // 归一为 VerticalLr 后由旁路旗标携带该语义，sideways-rl 布局等价
                // vertical-rl 不入本臂）。row 族主起点 = 行内基向起点：inline_up =
                // slr XOR rtl 为真 → taffy ColumnReverse（物理自底起），否则 Column
                //（自顶起，vertical-lr 原口径——slr=false 时条件退化为 rtl，逐位恒等）。
                // flexbox-writing-mode-slr（ltr row 首项贴底）/slr-rtl（rtl row 首项
                // 贴顶）双 ref 实证。
                let inline_up = computed.writing_mode_sideways_lr != rtl;
                match taffy_style.flex_direction {
                    taffy::style::FlexDirection::Row if inline_up => taffy::style::FlexDirection::ColumnReverse,
                    taffy::style::FlexDirection::RowReverse if inline_up => taffy::style::FlexDirection::Column,
                    taffy::style::FlexDirection::Row => taffy::style::FlexDirection::Column,
                    taffy::style::FlexDirection::RowReverse => taffy::style::FlexDirection::ColumnReverse,
                    taffy::style::FlexDirection::Column => taffy::style::FlexDirection::Row,
                    taffy::style::FlexDirection::ColumnReverse => taffy::style::FlexDirection::RowReverse,
                }
            }
        };
        // k38446：slr column 族线堆叠／rtl（vlr）线堆翻边不再在 taffy 输入侧表达
        //（原 R4443 Wrap↔WrapReverse 换槽只覆盖线堆、漏行内对齐侧，且 wrap-reverse
        // 换槽连带翻行内项对齐与 CSS 语义不合）——翻译后 CSS column 族（taffy
        // Row 族，cross = 物理竖直）的行内轴翻边统一由输出侧镜像臂表达（engine.rs
        // extract_layout，`rtl != writing_mode_sideways_lr` 门，negative-overflow
        // oracle 16 臂 + slr ref 驱动）。taffy 输入侧保持 neutral-Ltr 原口径。
        taffy_style.direction = taffy::style::Direction::Ltr;
        // R6922（css-align-3 §5.3）：justify-content 物理 left/right 随方向翻译
        // 重映射为 flex 相对——taffy 对 Left/Right 无物理分化（alignment.rs
        // compute_alignment_offset 与 Start 同 offset 0；探针 RL/LR left/right
        // 四变体全落 x=0），而翻译帧 Row/RowReverse 的 FlexStart/FlexEnd 物理
        // 正确（探针 RL flex-start x=50/flex-end x=0 实证，wmvert-002 RL+right
        // want 50 got 0 同源）。taffy Row（CSS column LR，块流左→右）left=主
        // 起点/right=主终点；RowReverse（CSS column RL，块流右→左）right=主
        // 起点/left=主终点。CSS row 族（翻译后 taffy Column 族）主轴物理竖直，
        // left/right 按 css-align 竖轴 ≡ start 维持 taffy 原值 FIXME(R6922)
        //（无语料驱动）；flex-start/end/center/space-* 流相对，不动。
        if matches!(
            taffy_style.flex_direction,
            taffy::style::FlexDirection::Row | taffy::style::FlexDirection::RowReverse
        ) {
            taffy_style.justify_content = taffy_style.justify_content.map(|jc| match jc.keyword {
                kw @ (taffy::style::AlignContentKeyword::Left | taffy::style::AlignContentKeyword::Right) => {
                    let to_start = matches!(
                        (kw, taffy_style.flex_direction),
                        (
                            taffy::style::AlignContentKeyword::Left,
                            taffy::style::FlexDirection::Row
                        ) | (
                            taffy::style::AlignContentKeyword::Right,
                            taffy::style::FlexDirection::RowReverse
                        )
                    );
                    taffy::style::JustifyContent {
                        keyword: if to_start {
                            taffy::style::AlignContentKeyword::FlexStart
                        } else {
                            taffy::style::AlignContentKeyword::FlexEnd
                        },
                        safety: jc.safety,
                    }
                }
                _ => jc,
            });
        }
        // R6922G5（css-flexbox-1 §9.4 + css-align-3 §9.2）：zone row 族根 baseline
        // 容器的参与项 content-sized——基线参与项免 cross stretch（§9.4 假想/内容
        // 尺寸口径），容器级 last baseline 在 zone 内归一映射 taffy BASELINE（刀
        // k383⑱ 起 converter 直接映射 LAST_BASELINE 参与；taffy 对 Column 的
        // baseline = start 回退且免 stretch，LAST_BASELINE 同参与形态，此处保 zone
        // extract 组臂 GEN5 模型（chrome 四探针勘形）消费的 BASELINE 关键字形态）。
        // 域外 last baseline 参与通道＝刀 k383⑱ converter LAST_BASELINE 直映
        //（r5154_flex_last_baseline_joins_share_group pin 守护参与形态）。
        if matches!(
            computed.align_items,
            zero_css_parser::values::AlignmentValue::Baseline | zero_css_parser::values::AlignmentValue::LastBaseline
        ) {
            taffy_style.align_items = Some(taffy::style::AlignItems::BASELINE);
            // 刀 k383㉗（css-align-3 §4.2 baseline-position flavor）：归一吞掉了
            // first/last flavor，并行旗保真——flex 基线消费/组拆分按此把继承项
            // 归入 last 组（flex-align-baseline-006/007 判例：zone 根
            // align-items: last baseline 的项须消费 last 基线通道）。
            taffy_style.zone_align_baseline_last = matches!(
                computed.align_items,
                zero_css_parser::values::AlignmentValue::LastBaseline
            );
        }
        // 正交根标记（css-writing-modes-3 §5.2）：taffy 块布局不把父 stretch 宽当
        // known 传下——正交子盒块轴 extent = fit-content，column 族翻译后主轴
        // （物理横）indefinite 使 percent flex-basis 走 content 臂（taffy 主尺寸
        // auto → basis percent 不解析，容器/item 同步内容内收；definite 784 →
        // 0%×784=0 塌 0，flex-one-sets-flex-basis-to-zero-px want 14 got 0 实证）。
        // 显式 width 仍走 style size known，不受此旗影响。
        taffy_style.orthogonal_flex_root = true;
        // gap 换槽（css-flexbox-1 §8：row 容器主轴 gap = column-gap、column 容器
        // 主轴 gap = row-gap；翻译恒翻 row↔column 族，故两写向统一 w↔h）。
        std::mem::swap(&mut taffy_style.gap.width, &mut taffy_style.gap.height);
    }
    // R6922 物理帧域传播：根开启域，域内子树保持物理帧（上方免交换臂消费）。
    let r6922_zone_for_children = parent_in_r6922_zone || is_r6922_flex_root;

    // 记录此元素的 writing mode，用于子元素轴交换判断
    let own_writing_mode = computed.writing_mode.clone();

    // 收集需要创建 taffy 节点的子元素
    // 当元素有 ShadowRoot 时，遍历 shadow 树而非 light DOM 子节点；
    // shadow 树中的 <slot> 元素替换为已分配的 light DOM 节点（或回退内容）。
    let mut child_taffy_ids: Vec<taffy::NodeId> = Vec::new();

    // R4331：并入态 run-in 旗标（合并分派臂内置位）——建 taffy 节点前清零自身
    // border/padding（见节点创建处注释）。
    let mut run_in_merged = false;

    // R2251 content-visibility:hidden（CSS Containment Module Level 2；kill-switch
    // `ZW_CONTENT_VISIBILITY`，default-on；`=0` 关闭回旧「不解析」等价行为）。
    // 元素自身盒（背景/边框）仍经 paint_node 绘制，但其整个子树被跳过：不收集任何
    // taffy 子节点 → 子元素无 layout box（不绘制）、亦不贡献尺寸（→ size containment：
    // auto 尺寸取 padding/border，content=0）。元素直属文本的尺寸抑制与绘制跳过分别在
    // measure_text_content（inline_finalization.rs）与 painter paint_text 门控处理。
    // driving: css/css-contain/content-visibility/content-visibility-001/003/005.. 等。
    let content_visibility_hidden = ctx.flags.content_visibility() && computed.content_visibility_hidden_effective();

    if content_visibility_hidden {
        // 跳过子树收集：child_taffy_ids 保持空 → 元素作 leaf 创建（见下方 new_leaf_with_context）。
    } else if let Some(shadow_id) = doc.shadow_root(dom_id) {
        // 有 ShadowRoot → 遍历 shadow 树，slot 解析在任意深度生效
        collect_shadow_children(
            ctx,
            doc,
            styles,
            shadow_id,
            grid_areas.as_ref(),
            &mut child_taffy_ids,
            &own_writing_mode,
            r6922_zone_for_children,
            viewport_w,
            viewport_h,
        );
        // 注意：未分配到任何 slot 的 light DOM 子节点不会出现在布局树中
    } else if in_shadow {
        // 在 shadow 树内部，需要检查子元素是否为 <slot> 以进行替换
        collect_shadow_slot_children(
            ctx,
            doc,
            styles,
            dom_id,
            grid_areas.as_ref(),
            &mut child_taffy_ids,
            &own_writing_mode,
            r6922_zone_for_children,
            viewport_w,
            viewport_h,
        );
    } else {
        // 无 ShadowRoot，不在 shadow 树中 → 正常遍历 light DOM 子节点
        let node_data = doc.get(dom_id);
        let children_dom: Vec<NodeId> = node_data.map(|n| n.children.clone()).unwrap_or_default();
        // R1684：`<details>` 无 `open` 属性（闭合态 disclosure）时，仅 `<summary>` 子渲染，
        // 其余子隐藏（HTML 渲染规范 `details:not([open]) > *:not(summary) { display: none }`）。
        // ZW 无 UA CSS 父条件选择器，故在 layout-tree 构建期按 details 状态过滤直接子。
        // 仅保留 summary 元素子（闭合态非 summary 内容不建 layout box → 不渲染）。
        //
        // R2439：`content:url()` 普通元素（element-becomes-replaced）→ 抑制**全部**真实子节点
        //（含匿名文本）；元素盒自身渲染图片（pipeline pre-layout sizing + paint_img_element
        // 扩展，绕 R109 IFC，见 R2438）。kill-switch `ZW_CONTENT_REPLACE=0`。
        // R57（M3）：canvas/video/audio/iframe/embed/object/applet（replaced + fallback 内容）
        // 受支持时不布局 fallback 子——HTML §4.8.10 fallback 仅在元素不支持时显示；子盒会
        // 引入 margin collapse（fallback `<p>` 的 16px 上边距塌穿 canvas → canvas 盒下移 16px）
        // 与多余盒（painter 曾叠绘 "FAIL (fallback content)" 文本）。canvas-grid reftest
        // 2d.gradient.colorInterpolationMethod 的格子 38px 偏移即此（oracle A/B）。
        let mut children_dom: Vec<NodeId> = if (ctx.flags.content_replace() && is_content_url_element(&computed))
            || is_replaced_with_fallback(&computed, doc, dom_id)
        {
            Vec::new()
        } else if is_closed_details(doc, dom_id) {
            children_dom
                .into_iter()
                .filter(|&c| is_summary_element(doc, c))
                .collect()
        } else {
            children_dom
        };

        // R3991（CSS Display 3 §2.3 run-in box）：run-in 元素并入后继块首行时，自身
        // 不生成独立块盒（converter 已映射 taffy Inline；此处跳过子树收集使其成 0 内容
        // leaf，占位高度为空），并把「后继块 → run-in」注册进 r109.run_in_prepended，
        // 供后继块的 IFC（layout finalization + paint Path B）前置收集 run-in 的
        // inline 内容。不满足并入条件（后继非块 / 有前驱块）时维持保守块盒
        //（spec fallback），零行为变化。kill-switch `ZW_RUN_IN=0`。
        // 限 horizontal-tb（vertical = R1043 域，run-in 域无 driving 案，维持保守块盒）。
        if ctx.flags.run_in()
            && matches!(computed.display, DisplayValue::RunIn)
            && matches!(parent_writing_mode, WritingModeValue::HorizontalTb)
            && let Some(following) = run_in_following_block_sibling(doc, styles, dom_id)
        {
            ctx.r109.run_in_prepended.insert(following, dom_id);
            children_dom.clear();
            run_in_merged = true;
        }

        // 检测是否为 flex/grid 容器 — 在这些容器中，文本节点成为匿名 flex/grid 项
        let is_flex_or_grid = matches!(
            computed.display,
            DisplayValue::Flex | DisplayValue::InlineFlex | DisplayValue::Grid | DisplayValue::InlineGrid
        );

        if is_flex_or_grid {
            // Flex/Grid 容器：文本节点成为匿名 flex/grid 项参与布局。
            // CSS Flexbox §4：每个连续的文本运行生成一个匿名 flex item。
            // 收集所有子节点（元素 + 文本），为文本节点创建匿名 taffy 节点。
            //
            // R3845：`display: contents` 子级穿透（CSS Display 3 §2.3）——contents
            // 元素自身不生成盒（不是 flex item），其子级提升为容器的直接 flex item；
            // 嵌套 contents 递归展开。此前 contents 元素被 build_subtree 当普通子树
            // 建 taffy 节点占一个 item 位（converter 映射 Display::Block），flex 布局
            // 中产生多余 item 与错位（driving: display-contents-flex-003 1.10%、
            // dynamic-flex ×2；flex-001/002 因 contents 盒恰不敏感而通过）。
            let mut children_with_order: Vec<(NodeId, i32)> = Vec::new();

            // 穿透展开：contents 元素 → 递归压入其子级；非 contents → 压入自身。
            fn collect_items(
                doc: &Document,
                styles: &HashMap<NodeId, ComputedStyle>,
                dom_id: NodeId,
                out: &mut Vec<(NodeId, i32)>,
            ) {
                let node_data = doc.get(dom_id);
                let Some(data) = node_data else {
                    return;
                };
                match &data.kind {
                    NodeKind::Text(text_data) => {
                        if !text_data.content.trim().is_empty() {
                            // 匿名 flex item 的 order 默认为 0
                            out.push((dom_id, 0));
                        }
                    }
                    NodeKind::Element(_) => {
                        let is_contents = styles
                            .get(&dom_id)
                            .is_some_and(|s| matches!(s.display, DisplayValue::Contents));
                        if is_contents {
                            for &grandchild in &data.children {
                                collect_items(doc, styles, grandchild, out);
                            }
                        } else {
                            let order = styles.get(&dom_id).map_or(0, |s| {
                                // CSS Flexbox §8.1：`order` 只重排 in-flow flex item。
                                // abspos（position:absolute/fixed）不是 flex item，其
                                // 绘制顺序遵循 DOM 顺序（CSS Appendix E step 6），不受
                                // `order` 影响（flexbox-paint-ordering-003）。用 0 作排序键
                                // → stable sort 保持 abspos 的 DOM 相对顺序。
                                if matches!(
                                    s.position,
                                    zero_style_system::property::types::PositionValue::Absolute
                                        | zero_style_system::property::types::PositionValue::Fixed
                                ) {
                                    0
                                } else {
                                    s.order
                                }
                            });
                            out.push((dom_id, order));
                        }
                    }
                    _ => {}
                }
            }

            for &child_dom in &children_dom {
                collect_items(doc, styles, child_dom, &mut children_with_order);
            }

            // 按 order 稳定排序（相同 order 保持 DOM 顺序）
            children_with_order.sort_by_key(|(_, order)| *order);

            for &(child_dom, _) in &children_with_order {
                let child_data = doc.get(child_dom);
                let is_text = child_data.is_some_and(|n| matches!(&n.kind, NodeKind::Text(_)));

                if is_text {
                    // 文本节点：创建匿名 taffy leaf 节点
                    // 使用文本 NodeId 作为 context，使测量回调能识别文本内容
                    let anon_style = taffy::Style {
                        display: taffy::style::Display::Block,
                        ..taffy::Style::default()
                    };
                    let anon_taffy = ctx
                        .taffy
                        .new_leaf_with_context(anon_style, child_dom)
                        .unwrap_or_else(|_| ctx.taffy.new_leaf(taffy::Style::default()).unwrap());
                    if let Some(node_map) = &mut ctx.node_map {
                        node_map.insert(child_dom, anon_taffy);
                    }
                    ctx.taffy_to_dom.insert(anon_taffy, child_dom);
                    child_taffy_ids.push(anon_taffy);
                } else {
                    // 元素节点：正常递归构建
                    // R4452：根元素的子代帧取传播后 effective wm——principal
                    // 传播（R4450）使根帧转置时根 computed 仍可为 htb，按
                    // computed 传会使 body 与根异帧（混合帧对，见
                    // root_effective_wm 字段注）。
                    let child_frame_wm = if ctx.root_dom == Some(dom_id) {
                        ctx.root_effective_wm.clone()
                    } else {
                        own_writing_mode.clone()
                    };
                    let child_taffy = build_subtree(
                        ctx,
                        doc,
                        styles,
                        child_dom,
                        grid_areas.as_ref(),
                        false,
                        child_frame_wm,
                        r6922_zone_for_children,
                        viewport_w,
                        viewport_h,
                    );
                    child_taffy_ids.push(child_taffy);
                }
            }
        } else {
            // 非 flex/grid 容器
            // R109 §9.2.1.1（env R109_WIRE=1）：
            // ① inline 元素含 in-flow block-level 子元素 → inline 被拆分为匿名块盒序列
            // ② block 容器含混合 inline+block 子元素 → inline 子元素被匿名块盒包裹
            //
            // t-fup-s24-flip-red：fallback 抑制（is_replaced_with_fallback，上方
            // children_dom 已清空）的元素不得成为 R109 拆分宿主——inline_has_block_child
            // 直读 DOM，会复活已抑制的 fallback 子（盒溶解 + fallback 提升建盒）。翻转前
            // UA canvas 是 InlineBlock，inline 判据（仅 Inline）天然不中；翻转后 UA canvas
            // 为 Inline，此门缺位使带 fallback 的 inline canvas 整盒消失（HTML §4.8.10：
            // fallback 仅在元素不支持时显示，任意 display 下都不参与布局）。
            let fallback_suppressed = is_replaced_with_fallback(&computed, doc, dom_id);
            let is_inline_r109 = r109_wired() && !fallback_suppressed && inline_has_block_child(doc, styles, dom_id);
            let is_block_mixed = r109_wired() && block_container_has_mixed_content(doc, styles, dom_id);
            let r109_segments = if is_inline_r109 {
                ctx.r109.split_parents.insert(dom_id);
                compute_inline_block_split(doc, styles, dom_id)
            } else if is_block_mixed {
                // R3893：登记 block-mixed 宿主，paint 侧抑制宿主自身文本绘制（见
                // R109Wiring.block_mixed_parents 文档）。
                ctx.r109.block_mixed_parents.insert(dom_id);
                compute_block_container_split(doc, styles, dom_id)
            } else {
                None
            };

            if let Some(segments) = r109_segments {
                // CSS2 §9.2.1.1：split inline 自身 position:relative 时，relative inset
                // 作用于其片段内容——Inline 片段直接保留（下方清零例外臂），Block 段由
                // 下方 wrapper 外套承载（块子自身 inset 不动）。仅 Relative（sticky 的
                // taffy inset 是滚动宿主层消费语义，不保留）。block 段仍嵌于 shell 的
                // IFC 标记位而非容器块流—— Weaver 放置残差属 R4482「混排容器 anonymous
                // block 几何合成」切片，本轮只落位移轴。
                // 仅 split-INLINE（is_inline_r109）：block-mixed 容器自身 inset 由 taffy
                // 施加于容器盒一次，片段/wrapper 再承即双重（floats-placement-vertical
                // -004-ref2 容器 left:100 + H/block 子实返：H/blue 全 200）。R5054/R5225
                // 「inline 保留 taffy inset」契约的载体面是 display:inline 宿主。
                let rel_parent_inset = if is_inline_r109 && matches!(computed.position, PositionValue::Relative) {
                    Some(computed_style_to_taffy(&computed, parent_grid_areas, viewport_w, viewport_h).inset)
                } else {
                    None
                };
                // 收集本 split inline 的 Inline 片段 anon taffy ID（按片段顺序），
                // 循环后标记首/末，供 fragment border 边选择。
                let mut inline_anon_ids: Vec<taffy::NodeId> = Vec::new();
                for seg in segments {
                    match seg {
                        InlineBlockSegment::Inline { item_node_ids } => {
                            // block 容器：跳过纯空白 inline 片段保 collapse-through 语义
                            if is_block_mixed && is_whitespace_only_inline_segment(doc, &item_node_ids) {
                                continue;
                            }
                            // 取片段首个文本节点作为 measure context（单文本片段精确；
                            // 多节点片段仅按首节点近似尺寸，已知限制）。
                            // R4489：片段项无直接 Text 子时（element-only 片段，如
                            // insert-block-in-blocks-n-inlines-* 的 [span] 夹 block），回落
                            // dom_id（宿主容器）会按**整容器**文本内容测高（单 span 片段
                            // 实测 40px = 宿主 2 行），后续块整体下移一行。回落片段项的
                            // **首个 Text 后代**（childless inline 的文本子，单行语义精确）。
                            let ctx_node = item_node_ids
                                .iter()
                                .copied()
                                .find(|&nid| doc.get(nid).is_some_and(|n| matches!(n.kind, NodeKind::Text(_))))
                                .or_else(|| {
                                    item_node_ids.iter().copied().find_map(|item| {
                                        doc.child_nodes(item).into_iter().find(|&gc| {
                                            doc.get(gc).is_some_and(|g| matches!(g.kind, NodeKind::Text(_)))
                                        })
                                    })
                                })
                                .unwrap_or(dom_id);
                            // R57（M3）：片段内非纯 inline display 的元素（img/canvas/
                            // inline-block 等原子行内级）建独立 taffy 子树作为匿名块子盒
                            // ——否则原子 inline 无 LayoutBox，painter 无法绘制（canvas-grid
                            // reftest `<span><div>srgb</div><canvas></canvas></span>` 的 canvas
                            // 曾无盒 → 格子全空白，2d.gradient.colorInterpolationMethod
                            // oracle A/B 10.7%）。纯 inline 元素与文本仍走 IFC（fragment
                            // 收集），此处只补需要盒子的原子项。
                            let mut atomic_children: Vec<taffy::NodeId> = item_node_ids
                                .iter()
                                .copied()
                                .filter(|&nid| {
                                    doc.get(nid).is_some_and(|n| {
                                        matches!(&n.kind, NodeKind::Element(_))
                                            && styles.get(&nid).is_some_and(|s| {
                                                !matches!(s.display, DisplayValue::Inline)
                                                    // R4489：替换元素即便计算 display:inline
                                                    //（svg 无 UA display 规则）也须独立 taffy
                                                    // 子树（原子行内级盒），否则入片段后无盒
                                                    //（R4108 mixed span+svg 形态实证）。
                                                    || crate::inline_block_split::is_replaced_element(&nid, doc)
                                            })
                                    })
                                })
                                .map(|nid| {
                                    build_subtree(
                                        ctx,
                                        doc,
                                        styles,
                                        nid,
                                        grid_areas.as_ref(),
                                        false,
                                        own_writing_mode.clone(),
                                        r6922_zone_for_children,
                                        viewport_w,
                                        viewport_h,
                                    )
                                })
                                .collect();
                            // R4944：嵌套原子行内级后代下降收集——R4941 谓词扩宽后，
                            // 「inline 含嵌套原子」的 run 进入片段路径；其原子后代
                            // （child3>img 的 img）不在 item_node_ids 直属面（R4489 过滤
                            // 只看直属项），须按 collect_atomic_inline_descendants 同判据
                            // 下降提升为片段 taffy 子槽。片段 IFC 行（唯一行）与子槽同高
                            //（单原子行槽=行）无双计；提升原子的 gBCR/命中/绘制真值由
                            // 片段子盒承担。
                            let mut nested_atomic: Vec<taffy::NodeId> = Vec::new();
                            for &nid in item_node_ids.iter() {
                                let is_plain_inline = styles.get(&nid).is_some_and(|s| {
                                    matches!(s.display, DisplayValue::Inline)
                                        && !crate::inline_block_split::is_replaced_element(&nid, doc)
                                });
                                if is_plain_inline
                                    && crate::inline::InlineFormattingContext::inline_elem_has_nested_inline_block(
                                        doc, styles, nid,
                                    )
                                {
                                    let mut hoisted = Vec::new();
                                    collect_atomic_inline_descendants(doc, styles, nid, &mut hoisted);
                                    for atomic_id in hoisted {
                                        let t = build_subtree(
                                            ctx,
                                            doc,
                                            styles,
                                            atomic_id,
                                            grid_areas.as_ref(),
                                            false,
                                            own_writing_mode.clone(),
                                            r6922_zone_for_children,
                                            viewport_w,
                                            viewport_h,
                                        );
                                        nested_atomic.push(t);
                                    }
                                }
                            }
                            atomic_children.extend(nested_atomic);
                            let anon_style = if is_block_mixed {
                                // block 容器匿名块：plain Block（不继承容器盒模型，容器
                                // 自身的 bg/border/padding 仍由容器盒绘制）。
                                taffy::Style {
                                    display: taffy::style::Display::Block,
                                    ..taffy::Style::default()
                                }
                            } else {
                                // inline 元素匿名块：继承 split inline 的盒模型（border/
                                // padding/background），使其 border/background 经 shrink
                                // 落在文本宽（§9.2.1.1：被拆分 inline 的 border/background
                                // 在 inline 级=各匿名块绘制）。
                                let mut anon_style =
                                    computed_style_to_taffy(&computed, parent_grid_areas, viewport_w, viewport_h);
                                anon_style.display = taffy::style::Display::Block;
                                // R5336：CSS2 §10.8.1 切片片段盒模型——被拆分 inline 的
                                // 垂直 border/padding 在 inline 级只绘制不占块轴空间
                                //（chromium 对照实验：insert-010 slice 匿名块全为 18px
                                // strut 行，边框溢出行盒 −3/+1.5px 不撑高；ZW 旧继承
                                // 盒模型按块级语义计 3+3 进块轴 → 24px，3 slice 累计
                                // +18px 页高，insert 家族剩余挂案共性主因）。水平框保留
                                // （R5248 border advance 落账 / R5335 壳 frame 剥离依赖）。
                                // kill-switch `ZW_R109_SLICE_VFRAME_OVERFLOW=0`。
                                if ctx.flags.r109_slice_vframe_overflow() {
                                    anon_style.border.top = taffy::style::LengthPercentage::length(0.0_f32);
                                    anon_style.border.bottom = taffy::style::LengthPercentage::length(0.0_f32);
                                    anon_style.padding.top = taffy::style::LengthPercentage::length(0.0_f32);
                                    anon_style.padding.bottom = taffy::style::LengthPercentage::length(0.0_f32);
                                }
                                // 清零 inset：匿名块片段不应继承 split inline 的 position 偏移。
                                // 例外（CSS2 §9.2.1.1「When such an inline box is affected by
                                // relative positioning, the relative positioning also affects
                                // the block-level box contained in the inline box」）：split
                                // inline 自身 position:relative 时，relative inset 即匿名块
                                // 片段的位移——R5054/R5225「split inline 族按 taffy 单次施加」
                                // 契约经由本 inset 兑现（block-in-inline-relpos-002：relpos
                                // inline 的文本/block/float 全体随 left 位移）。sticky 仍清零
                                //（taffy inset 由滚动宿主层消费，非位移语义）。
                                if let Some(inset) = &rel_parent_inset {
                                    anon_style.inset = *inset;
                                } else {
                                    anon_style.inset = taffy::geometry::Rect {
                                        left: taffy::style::LengthPercentageAuto::AUTO,
                                        right: taffy::style::LengthPercentageAuto::AUTO,
                                        top: taffy::style::LengthPercentageAuto::AUTO,
                                        bottom: taffy::style::LengthPercentageAuto::AUTO,
                                    };
                                }
                                anon_style
                            };
                            let anon_taffy = if atomic_children.is_empty() {
                                ctx.taffy
                                    .new_leaf_with_context(anon_style, ctx_node)
                                    .unwrap_or_else(|_| ctx.taffy.new_leaf(taffy::Style::default()).unwrap())
                            } else {
                                let node = ctx
                                    .taffy
                                    .new_with_children(anon_style, &atomic_children)
                                    .unwrap_or_else(|_| ctx.taffy.new_leaf(taffy::Style::default()).unwrap());
                                let _ = ctx.taffy.set_node_context(node, Some(ctx_node));
                                node
                            };
                            ctx.taffy_to_dom.insert(anon_taffy, dom_id);
                            ctx.r109.fragment_registry.insert(anon_taffy, item_node_ids);
                            inline_anon_ids.push(anon_taffy);
                            child_taffy_ids.push(anon_taffy);
                        }
                        InlineBlockSegment::Block { node_id } => {
                            let child_taffy = build_subtree(
                                ctx,
                                doc,
                                styles,
                                node_id,
                                grid_areas.as_ref(),
                                false,
                                own_writing_mode.clone(),
                                r6922_zone_for_children,
                                viewport_w,
                                viewport_h,
                            );
                            // §9.2.1.1 relative 随动：block 段外套匿名块 wrapper 承载
                            // rel_parent_inset，块子保自身 inset——chrome oracle 实证
                            // 两层 inset 均施加（R1044 形 +100/−100 净 0；R5225 形
                            // span 片段与 block 段同受 −100）。直接注入会覆写块子
                            // 自身 inset（R1044 top:−100% 被冲实例），wrapper 不然。
                            // sticky 无随动（rel_parent_inset 为 None 走原样 push）。
                            match rel_parent_inset {
                                Some(inset) => {
                                    let wrapper_style = taffy::Style {
                                        display: taffy::style::Display::Block,
                                        inset,
                                        ..taffy::Style::default()
                                    };
                                    let wrapper = ctx
                                        .taffy
                                        .new_with_children(wrapper_style, &[child_taffy])
                                        .unwrap_or_else(|_| ctx.taffy.new_leaf(taffy::Style::default()).unwrap());
                                    child_taffy_ids.push(wrapper);
                                }
                                None => child_taffy_ids.push(child_taffy),
                            }
                        }
                    }
                }
                // 标记首/末 Inline 片段（fragment border 边选择）。
                if let Some(&first) = inline_anon_ids.first() {
                    ctx.r109.first_inline_fragments.insert(first);
                }
                // R5335：单片段（首末合一）同样登记 last——边选择据此判定
                // 「首末合一保留全边」（旧 len>1 条件使单片段被当 first 清 right）。
                if let Some(&last) = inline_anon_ids.last() {
                    ctx.r109.last_inline_fragments.insert(last);
                }
            } else {
                // 非 flex/grid 容器
                // R1024：block 容器的子若**全部**是 inline 级（文本 + display:Inline 元素如 br/span/a，
                // 无 block/inline-block/img 等需独立 taffy 子树的子），整容器作 **leaf**（context=dom_id），
                // 让 measure 回调经 has_inline_content 把全部 inline 文本作为一个 IFC 单位测量——
                // 否则容器成 new_with_children（仅 Element 子）非 leaf，measure 不触发，intrinsic 宽不含文本
                //（flex/grid item 含文本+br 时塌缩 w=0；rootpos 4 案 body 驱动）。inline 元素的样式由
                // paint IFC 读 DOM 处理（与纯文本块一致），不需要独立 LayoutBox。
                let has_text_child = children_dom
                    .iter()
                    .any(|&c| doc.get(c).is_some_and(|n| matches!(&n.kind, NodeKind::Text(_))));
                let has_element_child = children_dom
                    .iter()
                    .any(|&c| doc.get(c).is_some_and(|n| matches!(&n.kind, NodeKind::Element(_))));
                let all_inline = children_dom.iter().all(|&c| {
                    let Some(n) = doc.get(c) else {
                        return true;
                    };
                    match &n.kind {
                        NodeKind::Text(_) => true,
                        NodeKind::Element(_) => {
                            // R1024：inline 元素还须「无 Element 子」——含 Element 后代（如 span 内
                            // 嵌 abspos/block）的 inline 须保留 taffy 子树，否则其后代被丢出 taffy 树
                            //（abspos-in-inline 簇 regression：span 内 abspos 失去 CB）。
                            // R1492：**自身** position:absolute/fixed 的 inline 元素亦须保留 taffy 节点
                            //（OO-flow 定位，不能流入父 IFC）——否则 leaf-path 把它丢出 taffy 树
                            //（hit_test_absolute_positioned_link 回归：div 内 abspos <a> 被 leaf 吞）。
                            let cs = styles.get(&c);
                            let is_inline = cs.is_some_and(|s| matches!(s.display, DisplayValue::Inline));
                            // R3987（CSS Display 3 §2.4 / CSS2 §9.2.1.1）：display:inline 的
                            // canvas 是 atomic inline，非纯 inline 包裹层——s24 翻转
                            //（t-fup-s24-flip-red）把 canvas UA 默认从 inline-block 翻为 inline
                            // 后，若仍计入 all_inline，flex item/inline-block 等内容尺寸容器会
                            // 走 leaf-measure 路径把整棵子树吞进 IFC 测量（无子 taffy 节点），
                            // canvas 丢 LayoutBox（r5346
                            // replaced_without_definite_ancestor_stays_attr_intrinsic 收 0 盒）。
                            // canvas 的 R57 attr 回退/R5178 transferred 臂在 taffy 盒路径承接。
                            // svg 及其余 replaced 类不计（svg 默认即 inline，维持既有行为）。
                            let not_canvas_atomic = !doc.get(c).is_some_and(|n| {
                                matches!(&n.kind, NodeKind::Element(e) if e.local_name().eq_ignore_ascii_case("canvas"))
                            });
                            let not_ooflow = cs
                                .is_some_and(|s| !matches!(s.position, PositionValue::Absolute | PositionValue::Fixed));
                            let no_elem_child = !doc
                                .child_nodes(c)
                                .iter()
                                .any(|&gc| doc.get(gc).is_some_and(|gn| matches!(&gn.kind, NodeKind::Element(_))));
                            is_inline && not_canvas_atomic && not_ooflow && no_elem_child
                        }
                        _ => true,
                    }
                });
                // R1492/R1494：plain-block leaf-path 扩展（Phase-4 inline-ownership）已证伪并 revert。
                // 实测 ZW_PLAIN_INLINE_LEAF=1 borders oracle 411→401（-10），inline 子回流父 IFC 比
                // R1480 shrink（inline→独立 box 收缩）更偏离 chromium——Phase 4 非 R1492 正解。
                // R1492（plain block + inline 子 → measure 低估 → 兄弟重叠）须 measure/post-process 侧
                // 修（保 inline 子为独立 box，修正容器高 + 移后续兄弟），见 master.md R1494 forward。
                if has_text_child
                    && has_element_child
                    && all_inline
                    && (is_flex_grid_item(doc, styles, dom_id)
                        || matches!(computed.display, DisplayValue::InlineBlock)
                        || !matches!(computed.float, FloatValue::None)
                        || in_content_sized_subtree(doc, styles, dom_id))
                {
                    // R1024/R1025：content-sized block（flex/grid item / inline-block / float）的全 inline 子
                    // 作 leaf——让 measure 经 has_inline_content 把全部 inline 文本作一个 IFC 单位测量，
                    // 修 flex/grid item 含文本+br 塌缩 w=0 + inline-block/float 含文本+br 误填满父宽
                    //（w=800，应 shrink-to-fit）。fill-width block（multicol 容器、普通 div/table-cell）
                    // 不入此路径（multicol -6 回归、table auto-layout 独立、welcome 非必需）。
                    // inline Element 须无 Element 子（abspos-in-inline 簇的 span 内 abspos 须保留 CB）。
                    // R5024：语境扩至 content-sized 祖先子树内的混合 inline 级（css-flexbox-1
                    // §9.9.1 + css-sizing-3 §5 固有尺寸传播）——item 内 block 链（如 SERP 标题
                    // span > em+text）若仍走「仅元素子」路径，inline 文本被丢出 taffy 树，item 的
                    // flex base size 只聚到元素段宽（94px），paint 侧 IFC 却按该宽折 5 行叠压下方
                    // 内容。`ZW_FLEX_SUBTREE_INLINE_LEAF=0` 回退。
                } else {
                    // 仅处理元素子节点（原有行为）
                    //
                    // R2160 Phase A slice 2（env `ZW_PHASEA_MULTI_INLINE`，**R2198 default-on**；`=0`
                    // kill-switch）：多 inline Element 子 block 容器中，**childless plain inline**（display:
                    // inline + 无 Element 子 + 非 ooflow + 子树无 ooflow 后代）的 taffy 节点跳过——让其
                    // 文本流入父 IFC（消除 a/i/b 块级栈列）。orphan 信号（inline_heights 无条目 =
                    // owner_h=0）驱动 painter R639 part2 对 orphan 触发 per-fragment bg/border 绘制
                    //（part1+part2 经 orphan 信号耦合，单行非 orphan 不触发=无双绘，避 R1492）。
                    // gate 仅容器有 ≥2 个合格 inline Element 子时生效（精确触发 multi-inline 栈列
                    // bug；单 inline 子仍走 LayoutBox=R1492-safe，缩 blast radius）。限 horizontal-tb。
                    // ★ R2161 gate-tighten（br/wbr tag 排除 + multicol-context + text-wrap balance 守卫）
                    //   使 self-source 由 net −20 拉回 net +2。**R2163 曾 REVERT default-on → default-off**
                    //   （orphan 丢 LayoutBox 破 hit-test + struct item-tag:0）；**R2197 slice 3 external-set**
                    //   （orphan LayoutBox 回填 + paint_skip）修 hit-test/struct，**R2198 struct-check
                    //   paint_skip-aware**（修窄屏 multi-line `<a>` 假阳性）后 default-on 复开。
                    let phasea_multi_inline_on = ctx.flags.phasea_multi_inline()
                        && matches!(own_writing_mode, WritingModeValue::HorizontalTb)
                        && !container_in_multicol_context(doc, styles, dom_id)
                        && !container_has_balancing_text_wrap(styles, dom_id);
                    let eligible_inline_count = if phasea_multi_inline_on {
                        children_dom
                            .iter()
                            .filter(|&&c| phasea_multi_inline_eligible(doc, styles, c))
                            .count()
                    } else {
                        0
                    };
                    // R2197 atomicity：若容器含**非 eligible 的 inline Element 子**（如含嵌套元素
                    // 子节点的 inline，典型 syntax-highlight `<span class=hljs-function><span
                    // class=hljs-title>…</span></span>`），部分 orphan（仅 eligible 子跳 taffy）
                    // 会扭曲剩余 taffy inline 的几何——移除 eligible 兄弟后，非 eligible inline 被
                    // taffy 当唯一 inline 子撑到全宽（morning-work 代码块 hljs-function 620×42 实测），
                    // 致 sibling-overlap 假阳性。要求 inline 子**全部** eligible 或 br/wbr（零宽换行
                    // 元素混排安全），否则整容器不 orphan（all-or-nothing 保几何一致）。
                    let has_non_eligible_inline = phasea_multi_inline_on
                        && children_dom.iter().any(|&c| {
                            let Some(node) = doc.get(c) else {
                                return false;
                            };
                            let NodeKind::Element(e) = &node.kind else {
                                return false;
                            };
                            if e.local_name().eq_ignore_ascii_case("br") || e.local_name().eq_ignore_ascii_case("wbr") {
                                return false;
                            }
                            styles.get(&c).is_some_and(|s| {
                                matches!(s.display, DisplayValue::Inline)
                                    && !phasea_multi_inline_eligible(doc, styles, c)
                            })
                        });
                    let multi_inline_block_skip =
                        phasea_multi_inline_on && eligible_inline_count >= 2 && !has_non_eligible_inline;

                    // R3846：`display: contents` 子级穿透展开（CSS Display 3 §2.3）——
                    // block 流同 R3845 flex/grid 分支模式：contents 元素自身不生成盒，
                    // 其子级提升为容器的直接布局子（嵌套 contents 递归穿透；文本子不生成
                    // 盒，照旧经父 IFC 从 DOM 收集）。此前 contents 元素在此循环被当普通
                    // 元素子 build_subtree（converter 映射 Display::Block），其 border/
                    // background 被误绘（driving: display-contents-block-001 3.41%、
                    // inline-001 3.55%、first-letter-002 2.93% 的红边/红底即 contents 盒）。
                    // **bounded gate**：容器有直接文本子时抑制展开——contents 提升的文本子
                    // 不生成盒，但 IFC 文本收集/折叠归属按 DOM 直属链走，展开后 pre/nowrap
                    // 文本的行归属变化（text-inherit 的 pre 折行、white-space-applies-to-text
                    // 的匿名块拆分链 A/B 实测 net 负）。R109 mixed（inline+block 混排）同样
                    // 抑制：inline_block_split 层旧已跳过 contents，提升的 block 子不会出现在
                    // 拆分序列 → 提升反而丢子。纯元素子容器（contents 族主形态）照常展开。
                    // R3847：谓词抽为 `block_flow_contents_unbox_on` 共享——IFC 收集
                    // （collect_inline_items）与 paint 探测（has_direct_paintable_text）对同一
                    // 容器用同一判定，保证 contents 子「无盒」⇔「内容归容器 IFC」判定一致
                    //（不一致 = 双绘或丢绘，R3846 试验 +9/-3 的 linebox-022/text-only-001/
                    // suppression-dynamic-001 翻红根因即两处判定分叉）。
                    let contents_expand_on = block_flow_contents_unbox_on(doc, styles, dom_id);
                    // R3848：文本子提升（env `ZW_CONTENTS_TEXT_HOIST`，default-on；`=0` 关闭回
                    // R3846 行为）——容器过 unbox gate 时，contents 穿透途中遇到的**文本子**提升
                    // 为容器的匿名 taffy leaf（context = 文本节点 id，flex/grid 分支 R3845 同构），
                    // 使其参与 taffy 堆叠（占位）并经 anonymous text item 路径绘制。此前这些文本
                    // 被直接丢弃（无盒无绘制）：display-contents-text-inherit 的 "Two\nlines" 与
                    // white-space-applies-to-text-001 的六个左列文本整体消失（均 <1% 阈值假通过）。
                    // 已知限制（probe 记录）：anon leaf 的 measure/paint（paint_anonymous_text_item）
                    // 按 trim 后单行处理——pre/换行文本（text-inherit 的 `\n`）折行语义不完整，
                    // 本 probe 只回收「文本整体消失」，行断归属仍归后续切片。
                    let text_hoist_on =
                        contents_expand_on && std::env::var("ZW_CONTENTS_TEXT_HOIST").as_deref() != Ok("0");
                    let mut layout_children: Vec<NodeId> = Vec::new();
                    // R3848：提升项（文档序，与元素子交错）。Element = 非 contents 元素子
                    //（R3846 语义原样）；Text = contents 穿透途中的散文本节点；VirtualBox =
                    // text-only contents 元素（整体作虚拟匿名块，context = contents 元素 id，
                    // measure/paint 走完整 IFC，pre 折行正确）。
                    // (child_index, k)：child_index = children_dom 下标（元素子与提升项同一
                    // 排序键保 DOM 交错序），k = 同一 contents 子内收集序。
                    enum HoistedItem {
                        Element(NodeId),
                        Text(NodeId),
                        VirtualBox(NodeId),
                    }
                    fn collect_block_flow_items(
                        doc: &Document,
                        styles: &HashMap<NodeId, ComputedStyle>,
                        dom_id: NodeId,
                        out: &mut Vec<HoistedItem>,
                        text_hoist: bool,
                    ) {
                        let Some(data) = doc.get(dom_id) else {
                            return;
                        };
                        match &data.kind {
                            NodeKind::Text(t) => {
                                if text_hoist && !t.content.trim().is_empty() {
                                    out.push(HoistedItem::Text(dom_id));
                                }
                            }
                            NodeKind::Element(_) => {
                                let is_contents = styles
                                    .get(&dom_id)
                                    .is_some_and(|s| matches!(s.display, DisplayValue::Contents));
                                if is_contents {
                                    let all_text_children = !data.children.is_empty()
                                        && data.children.iter().all(|&gc| {
                                            doc.get(gc).is_some_and(|gn| matches!(&gn.kind, NodeKind::Text(_)))
                                        });
                                    if text_hoist && all_text_children {
                                        // 虚拟盒：整个 contents 元素作为一个匿名块（其全部文本
                                        // 子经 context=contents 元素的完整 IFC 布局/绘制）。
                                        out.push(HoistedItem::VirtualBox(dom_id));
                                        return;
                                    }
                                    for &grandchild in &data.children {
                                        collect_block_flow_items(doc, styles, grandchild, out, text_hoist);
                                    }
                                } else {
                                    out.push(HoistedItem::Element(dom_id));
                                }
                            }
                            _ => {}
                        }
                    }
                    let mut hoisted_items: Vec<(usize, HoistedItem)> = Vec::new();
                    for (child_index, &child_dom) in children_dom.iter().enumerate() {
                        let is_contents_el = styles
                            .get(&child_dom)
                            .is_some_and(|s| matches!(s.display, DisplayValue::Contents));
                        if contents_expand_on && is_contents_el {
                            let mut items: Vec<HoistedItem> = Vec::new();
                            collect_block_flow_items(doc, styles, child_dom, &mut items, text_hoist_on);
                            // 所有提升项（含 Element）都携带 contents 子的下标序（child_index
                            // *1000 + 收集序 k）——提升元素不在 children_dom 中，下方 per-child
                            // 循环的 position() 查不到它们（unwrap_or(0) 会错排到最前，CV 案
                            // content-visibility-on-display-contents 的方盒先于 p 即此因）。
                            for (k, it) in items.into_iter().enumerate() {
                                hoisted_items.push((child_index * 1000 + k, it));
                            }
                        } else {
                            layout_children.push(child_dom);
                        }
                    }

                    let mut children_with_order: Vec<(NodeId, i32, usize, bool)> = Vec::new();
                    for &child_dom in &layout_children {
                        let child_data = doc.get(child_dom);
                        if child_data.is_some_and(|n| matches!(&n.kind, NodeKind::Element(_))) {
                            // R1311b：纯 inline 上下文的 `<br>`（无 block 同胞）且其父块有后续
                            // in-flow 兄弟（即重叠 bug 的精确触发条件）时，跳过 br 的 taffy 节点
                            // 让父 IFC 作 InlineItem::Br 处理。否则 br 作 0 高 Block leaf 使父块成
                            // new_with_children，taffy 按子 br=0 定父高、忽略 IFC measure 回调，
                            // 后续兄弟 margin-collapse-through 落父顶重叠（anonymous-boxes-001b /
                            // position-absolute-percentage-inherit-001）。末子 br 父块无后续兄弟，
                            // 跳过无益反引发容器高度连锁重排（welcome p.tagline），故要求「有后续
                            // in-flow 兄弟」精确 gate。br-between-blocks（R1285 strut）仍建节点。
                            // kill-switch ZW_BR_INLINE_NO_NODE=0 关闭（重建 br 节点=旧行为）。
                            // R4567：垂直父放开「末子 br」臂——非 HorizontalTb 容器中 br-as-node
                            // 使纯 inline 父块成 new_with_children（taffy 按子 br=0 定尺寸且
                            // **measure 回调永不触发**），块轴 extent 塌 0（vert-block-size-1-ref
                            // 末子叶 6 案全塌 4px=仅边框实证）；水平父维持原 gate（末子 br 父块
                            // 0 高由 compute_final/backfill 修复链兜底，welcome p.tagline 字节
                            // 一致豁免维持）。kill-switch ZW_BR_VERT_LAST_CHILD_SKIP=0。
                            if ctx.flags.br_inline_no_node()
                                && br_is_inline_only(doc, styles, child_dom)
                                && (br_parent_has_following_inflow_sibling(doc, styles, child_dom)
                                    || (ctx.flags.br_vert_last_child_skip()
                                        && !matches!(own_writing_mode, WritingModeValue::HorizontalTb)))
                            {
                                continue;
                            }
                            // R2156 Phase A inline-box-model coherence（env
                            // `ZW_INLINE_BOX_MODEL_COHERENCE`，default-on；`=0` kill）：当子元素
                            // display:inline 且含嵌套 atomic inline 后代（R1576 判定），不把其 taffy
                            // 节点作为块级子附加——让父 IFC 经 R1576 递归整体收集（文本 + 后代
                            // atomic inline），由 IFC 单次布局定位。解 37-form-controls
                            // `<p><label>text <input></label></p>`：label 被建为块级 taffy 子致兄弟
                            // label 盒重叠 + 父 IFC 又吸收其文本致串联（R109 inline-ownership 分裂）。
                            // ★ 三态 A/B 实测 net-positive（非净负）：全 10 目录 self-source reftest
                            // 零 delta（CSS2 5612=5612 / css-text 1742=1742 / writing-modes 631=631
                            // 等）+ css-position chromium-oracle 66=66 零漂移 + 37-form-controls oracle
                            // 4.33%→3.85% 结构 FAIL→PASS + welcome 字节一致 + legacy 套件 1→0 struct
                            // FAIL。故 default-on（kill-switch 保留）。
                            // ★ ooflow 守卫（关键）：若 inline 子树含 position:absolute/fixed 后代，
                            // 必须保留 taffy 子树供其 CB——否则 abspos 后代丢 CB（nested-inline-
                            // abspos-child 簇：`<div class=inline-content>` 同时 inline-block + absolute，
                            // 跳过外层 span 会把整棵子树丢出 taffy）。gate ON 无守卫 css-position -2；
                            // 加守卫后 83=83 零回归。限 horizontal-tb（vertical = R109-blocked）。
                            if ctx.flags.inline_box_model_coherence()
                                && matches!(own_writing_mode, WritingModeValue::HorizontalTb)
                                && styles.get(&child_dom).is_some_and(|s| {
                                    matches!(s.display, DisplayValue::Inline)
                                        && !matches!(s.position, PositionValue::Absolute | PositionValue::Fixed)
                                })
                                && crate::inline::InlineFormattingContext::inline_elem_has_nested_inline_block(
                                    doc, styles, child_dom,
                                )
                                && !crate::inline::InlineFormattingContext::inline_subtree_has_ooflow_descendant(
                                    doc, styles, child_dom,
                                )
                                // R57（M3）：含 in-flow block-level 子元素的 inline 不跳过——
                                // 该 inline 须经 R109 §9.2.1.1 拆分（block 子独立 taffy 子树）。
                                // canvas-grid reftest 的 `<span><div>srgb</div><canvas></canvas></span>`
                                // 曾整棵被丢出 taffy 树（canvas 盒缺失 → 格子全空白，
                                // 2d.gradient.colorInterpolationMethod oracle A/B 10.7%）。
                                && !doc.child_nodes(child_dom).iter().any(|&gc| {
                                    doc.get(gc).is_some_and(|gn| {
                                        matches!(&gn.kind, NodeKind::Element(_))
                                            && styles.get(&gc).is_some_and(|gs| is_block_level_in_flow(&gs.display, &gs.position))
                                    })
                                })
                            {
                                // slice19：skip 不再整棵丢弃原子行内级后代——提升为容器
                                // taffy 子树（DOM 序入同一排序流），使其保有 LayoutBox
                                //（gBCR/命中面/绘制共同真值源；活体 baidu #kw/#su 0×0 与
                                // 最小静态页 span>input 盒缺席根因）。文本仍走父 IFC
                                //（collect_items R1576 递归收集），行位由
                                // sync_inline_block_positions_from_ifc 对齐（s10 热榜机制）。
                                // CSS2 §9.2.1.1 inline formatting；随
                                // ZW_INLINE_BOX_MODEL_COHERENCE kill-switch 同关断。
                                let skip_index = children_dom.iter().position(|&c| c == child_dom).unwrap_or(0);
                                let mut hoisted_atomic = Vec::new();
                                collect_atomic_inline_descendants(doc, styles, child_dom, &mut hoisted_atomic);
                                for atomic_id in hoisted_atomic {
                                    let atomic_order = styles.get(&atomic_id).map_or(0, |s| s.order);
                                    children_with_order.push((atomic_id, atomic_order, skip_index * 1000, true));
                                }
                                continue;
                            }
                            // R2160 part1：multi-inline block 容器中 childless plain inline 跳过
                            // taffy 节点（orphan → owner_h=0 → painter R639 part2 per-fragment 绘 bg/border）。
                            if multi_inline_block_skip && phasea_multi_inline_eligible(doc, styles, child_dom) {
                                continue;
                            }
                            let order = styles.get(&child_dom).map_or(0, |s| s.order);
                            // 排序键 = (order, child_index)：直接元素子以自身 children_dom
                            // 下标作稳定序。
                            let child_index = children_dom.iter().position(|&c| c == child_dom).unwrap_or(0);
                            children_with_order.push((child_dom, order, child_index * 1000, false));
                        } else if table_row_text_anon_enabled()
                            && matches!(computed.display, DisplayValue::TableRow)
                            && row_in_table_context(doc, styles, dom_id)
                            // R5243 回归收窄：合成 cell 的行/列 extent 与 drain 绘制链只对
                            // 水平行进验证过——垂直表（inline-table-alignment-002~005，基线
                            // 全绿）盒化后 5~7% 翻红，维持 R1043 已知垂直缺口不动。
                            && matches!(computed.writing_mode, WritingModeValue::HorizontalTb)
                            && child_data.is_some_and(
                                |n| matches!(&n.kind, NodeKind::Text(t) if !t.content.trim().is_empty()),
                            )
                        {
                            // R5243（CSS2 §17.2.1 匿名 cell 级联）：table-row 的直接裸文本
                            // 子入布局序列——下方建子树循环的 `is_text_node` 臂（R3848 同构）
                            // 建匿名 taffy leaf（context=文本 id）→ LayoutBox 树出现
                            // is_anonymous_text_item 盒 → R5168 盒级 drain 吞入合成 cell
                            //（cell 高=文本盒高、列宽=子盒宽、绘制走 cell IFC/Path B，088
                            // 已验证链）。此前该循环对 Text 无 else 静默丢弃 → row 无盒可
                            // drain、R5169 DOM 级纯文本 run 又被排除 → build_row 零 cell
                            // 表塌 0×0（table-vertical-align-baseline-009 实证 ✗1.56%；
                            // row 的 taffy ch 虽含文本度量但 LayoutBox 树无盒）。
                            // kill-switch `ZW_TABLE_ROW_TEXT_ANON=0` 回退丢弃行为。
                            let child_index = children_dom.iter().position(|&c| c == child_dom).unwrap_or(0);
                            children_with_order.push((child_dom, 0, child_index * 1000, false));
                        }
                    }
                    // R3848：提升项（Element/Text/VirtualBox）携 contents 子下标序入同一排序流。
                    // 提升元素同样经过下方 per-child skip gate（br-inline/R2156/R2160）。
                    for (seq, item) in hoisted_items {
                        let node_id = match &item {
                            HoistedItem::Element(id) | HoistedItem::Text(id) | HoistedItem::VirtualBox(id) => *id,
                        };
                        if let HoistedItem::Element(_) = item {
                            let is_el = doc
                                .get(node_id)
                                .is_some_and(|n| matches!(&n.kind, NodeKind::Element(_)));
                            if is_el {
                                // br-inline gate：hoisted br 语义同直接 br（跳盒让 IFC 处理）。
                                // R4567：垂直父末子 br 放开同上（非 htb 容器 br-as-node 丢
                                // measure 回调致父块塌 0）。
                                if ctx.flags.br_inline_no_node()
                                    && br_is_inline_only(doc, styles, node_id)
                                    && (br_parent_has_following_inflow_sibling(doc, styles, node_id)
                                        || (ctx.flags.br_vert_last_child_skip()
                                            && !matches!(own_writing_mode, WritingModeValue::HorizontalTb)))
                                {
                                    continue;
                                }
                                // R2156 coherence：nested-atomic inline 提升后同样跳 taffy 节点
                                if ctx.flags.inline_box_model_coherence()
                                    && matches!(own_writing_mode, WritingModeValue::HorizontalTb)
                                    && styles.get(&node_id).is_some_and(|s| {
                                        matches!(s.display, DisplayValue::Inline)
                                            && !matches!(s.position, PositionValue::Absolute | PositionValue::Fixed)
                                    })
                                    && crate::inline::InlineFormattingContext::inline_elem_has_nested_inline_block(
                                        doc, styles, node_id,
                                    )
                                    && !crate::inline::InlineFormattingContext::inline_subtree_has_ooflow_descendant(
                                        doc, styles, node_id,
                                    )
                                {
                                    // slice19：同直接子路径——原子行内级后代提升（DOM 序，
                                    // 同 seq 槽稳定排序保序），不再整棵丢弃盒子。
                                    let mut hoisted_atomic = Vec::new();
                                    collect_atomic_inline_descendants(doc, styles, node_id, &mut hoisted_atomic);
                                    for atomic_id in hoisted_atomic {
                                        let atomic_order = styles.get(&atomic_id).map_or(0, |s| s.order);
                                        children_with_order.push((atomic_id, atomic_order, seq, true));
                                    }
                                    continue;
                                }
                                if multi_inline_block_skip && phasea_multi_inline_eligible(doc, styles, node_id) {
                                    continue;
                                }
                            }
                        }
                        let order = styles.get(&node_id).map_or(0, |s| s.order);
                        children_with_order.push((node_id, order, seq, false));
                    }

                    // 按 (order, seq) 稳定排序（相同 order 保持 DOM 顺序）
                    children_with_order.sort_by_key(|&(_, order, seq, _)| (order, seq));

                    for &(child_dom, _, _, hoisted) in &children_with_order {
                        // s387：select 抑制臂（同 build_subtree 汇聚点谓词/gate）——
                        // author display 声明覆盖 R1679 UA none 后，contents 形态 option
                        // 经下方 R3848 虚拟盒臂物化元素键控 taffy 盒（上游 closed select
                        // 位於 display:none picker 子树，无论 author 声明为何都无盒）。
                        // driving: WPT select-option-display-inherit 子测 3。
                        if select_options_suppress_enabled() && is_suppressed_select_control_child(doc, child_dom) {
                            continue;
                        }
                        // R3848：提升文本类 → 匿名 taffy leaf。虚拟盒（contents 元素）装饰清零
                        //（contents 无 principal box 装饰）且 context=元素 id（完整 IFC，pre
                        // 折行正确）；散文本 context=文本节点 id（flex/grid 同构，单行 trim）。
                        let is_virtual_box = styles
                            .get(&child_dom)
                            .is_some_and(|s| matches!(s.display, DisplayValue::Contents));
                        let is_text_node = doc.get(child_dom).is_some_and(|n| matches!(&n.kind, NodeKind::Text(_)));
                        if is_virtual_box || is_text_node {
                            let anon_style = if is_virtual_box {
                                let mut virtual_style = computed_style_to_taffy(
                                    &computed_style_for_layout(styles, child_dom),
                                    None,
                                    viewport_w,
                                    viewport_h,
                                );
                                virtual_style.display = taffy::style::Display::Block;
                                virtual_style.border = taffy::geometry::Rect::zero();
                                virtual_style.padding = taffy::geometry::Rect::zero();
                                virtual_style.margin = taffy::geometry::Rect::zero();
                                virtual_style
                            } else {
                                taffy::Style {
                                    display: taffy::style::Display::Block,
                                    ..taffy::Style::default()
                                }
                            };
                            let anon_taffy = ctx
                                .taffy
                                .new_leaf_with_context(anon_style, child_dom)
                                .unwrap_or_else(|_| ctx.taffy.new_leaf(taffy::Style::default()).unwrap());
                            if let Some(node_map) = &mut ctx.node_map {
                                node_map.insert(child_dom, anon_taffy);
                            }
                            ctx.taffy_to_dom.insert(anon_taffy, child_dom);
                            child_taffy_ids.push(anon_taffy);
                            continue;
                        }
                        // R4421（css-ruby-1 #formatting-context）：ruby 的 rt/rtc 子树内
                        // float 元素按 ruby 前兄弟 hoist——rt display:none 子树原本整体
                        // 无盒，float 从未渲染（ruby-float-handling-001）。OVERHANG gate
                        // scoped；hoisted 子树由 build_subtree 正常构建，float 定位/排除
                        // 复用既有 box-float 管线（float_positioning + IFC exclusions）。
                        if std::env::var("ZW_RUBY_OVERHANG_MODEL").as_deref() != Ok("0")
                            && doc.get(child_dom).is_some_and(|n| {
                                matches!(n.kind, NodeKind::Element(ref e) if e.local_name().eq_ignore_ascii_case("ruby"))
                            })
                        {
                            for fdom in rt_float_descendants(doc, styles, child_dom) {
                                let f_taffy = build_subtree(
                                    ctx,
                                    doc,
                                    styles,
                                    fdom,
                                    grid_areas.as_ref(),
                                    false,
                                    own_writing_mode.clone(),
                                    r6922_zone_for_children,
                                    viewport_w,
                                    viewport_h,
                                );
                                child_taffy_ids.push(f_taffy);
                            }
                        }
                        let child_taffy = build_subtree(
                            ctx,
                            doc,
                            styles,
                            child_dom,
                            grid_areas.as_ref(),
                            false,
                            own_writing_mode.clone(),
                            r6922_zone_for_children,
                            viewport_w,
                            viewport_h,
                        );
                        if hoisted {
                            // R4941：提升原子行内级盒为 taffy **绝对定位**节点——不占容器
                            // 块级 flex 槽（CSS2 §9.2.1.1 原子行内是行内级盒；占槽曾把
                            // visufx/overflow-applies-to-001 的块级兄弟整体推移 + legacy
                            // 37-form-controls 的 IFC 文本所有权撕裂——R109 拼接签名回归）。
                            // 盒仍存在（gBCR/命中/绘制真值源，slice19 目标不变），行位由
                            // inline_finalization sync_hoisted_atomic_positions_from_ifc
                            // 对齐（R4234 IFC 片段同步同源）。
                            if let Ok(mut s) = ctx.taffy.style(child_taffy).cloned() {
                                s.position = taffy::style::Position::Absolute;
                                let _ = ctx.taffy.set_style(child_taffy, s);
                            }
                        }
                        child_taffy_ids.push(child_taffy);
                    }
                }
            }
        }
    }

    // https://drafts.csswg.org/css-lists-3/#list-style-position-property
    // An inside marker is part of the list item's first line box. Empty list
    // items therefore still need a strut so successive marker-only items do
    // not collapse onto the same baseline.
    if (matches!(computed.display, DisplayValue::ListItem) || is_html_list_item(doc, dom_id))
        && matches!(
            computed.list_style_position,
            zero_css_parser::values::ListStylePositionValue::Inside
        )
        && !matches!(
            computed.list_style_type,
            zero_css_parser::values::ListStyleTypeValue::None
        )
        && matches!(computed.height, LengthValue::Auto)
        && child_taffy_ids.is_empty()
        && !has_non_whitespace_text_child(doc, dom_id)
    {
        let (_fs, lh) = crate::inline::resolve_font_metrics(Some(&computed));
        if lh > 0.0 {
            taffy_style.min_size.height = taffy::style::Dimension::length(lh);
        }
    }

    // R3808：float-then-clear 容器的 taffy 父子 margin 折叠抑制。
    // taffy 0.12 在容器无 border/padding-top 时把「首个流内块子的 margin-top」折叠进
    // 容器自身 margin（§8.3.1 parent-child collapse）。当该子带 clear 且前面有 float
    // 时，clearance 会吸收该 margin（CSS §9.5.2：clearance 打断折叠链）——折叠本不应
    // 发生；taffy 折叠后容器被多推下一段（margin-collapse-142：td 内 container 被
    // .clear 的 4em mt 推下 64px 露 td 红底；chromium container 顶在 cell content 顶）。
    // 沿 R3755 先例：对命中「float 前置 + 后随 cleared 块子」的普通块容器设 taffy
    // overflow:Hidden 抑制 taffy 内部父子折叠。仅 taffy 输入层——LayoutBox 的
    // overflow 旗标仍来自 computed style（engine.rs），ZW 自身的 BFC 判定与裁剪
    // 路径不受影响。kill-switch `ZW_CLEAR_MT_TAFFY_GUARD=0`。
    // OPTIMIZATION：kill-switch 经 OnceLock 缓存（每节点调 std::env 会锁 environ 表，
    // 1000 元素页实测 block_layout 微基准 1.5-1.9× 膨胀）；且仅在「元素子数 ≥2」时才做
    // DOM 子扫描（float + 后随 cleared 块子的最低结构要求）。
    static CLEAR_MT_GUARD_ON: OnceLock<bool> = OnceLock::new();
    let guard_env_on =
        *CLEAR_MT_GUARD_ON.get_or_init(|| std::env::var("ZW_CLEAR_MT_TAFFY_GUARD").as_deref() != Ok("0"));
    if guard_env_on
        && child_taffy_ids.len() >= 2
        && matches!(own_writing_mode, WritingModeValue::HorizontalTb)
        && matches!(computed.display, DisplayValue::Block)
        && matches!(computed.float, FloatValue::None)
        && matches!(computed.overflow_x, OverflowValue::Visible)
        && matches!(computed.overflow_y, OverflowValue::Visible)
        // 仅「margin 可与首子折叠」的容器（无 border-top/padding-top）——
        // 有 border/padding-top 时 taffy 不发生父子折叠，无需抑制
        //（R1318 margin-collapse-clear-012 的 #parent 带 border-top:1px，抑制会改变
        // taffy 浮动包含语义致其 containment 回归 -19）。
        && matches!(computed.border_top_width, LengthValue::Px(v) if v == 0.0)
        && matches!(computed.padding_top, LengthValue::Px(v) if v == 0.0)
    {
        let mut saw_float = false;
        let mut has_cleared_after_float = false;
        if let Some(node_data) = doc.get(dom_id) {
            for &c in node_data.children.iter() {
                if ctx.r3808_float_nodes.contains(&c) {
                    saw_float = true;
                } else if saw_float && ctx.r3808_cleared_block_nodes.contains(&c) {
                    has_cleared_after_float = true;
                    break;
                }
            }
        }
        if has_cleared_after_float {
            taffy_style.overflow.x = taffy::style::Overflow::Hidden;
            taffy_style.overflow.y = taffy::style::Overflow::Hidden;
        }
    }

    // 创建 taffy 节点
    // R4331（CSS Display 3 §2.3 run-in box）：并入态 run-in 自身 border/padding 不占
    // 流位——run-in 并入后继块后自身不生成块盒，边框载荷移入后继块首行 inline 片段
    //（R4330 载荷已折入 IFC 前缀 run）。此前 children_dom.clear() 只清内容，leaf 仍按
    // computed border 撑出空边框盒高度（run-in-breaking-001：5px border → 10px 空盒把
    // 后继块整体推下 10px，ref 侧无此盒）。
    if run_in_merged {
        taffy_style.border = taffy::geometry::Rect::zero();
        taffy_style.padding = taffy::geometry::Rect::zero();
        // R4336：并入态 run-in 自盒高度显式钳 0——R4331 清零 border/padding 后 taffy
        // 对该 leaf 仍可能给出幻影高度（run-in-basic-009：measure 返 0、leaf 数学为 0，
        // taffy final h=15，后继块整体下移 15px）。显式 Definite(0) 在尺寸解析源头钳制，
        // 绕过任何缓存/拉伸路径。
        taffy_style.size.height = taffy::style::Dimension::length(0.0);
    }
    // R5336：CSS2 §10.8.1——inline 级盒的垂直 border/padding 只绘制不占块轴空间。
    // taffy 无 inline 显示，被提升为 taffy 项的 inline 继承的盒模型按块级语义把竖向
    // 框计入块轴（insert-010 实测：壳 3+3、anon 片段 18+6，3 slice 累计 +18px 页高；
    // chromium 对照：slice 匿名块全为 18px strut 行，边框溢出行盒 −3/+1.5px）。
    // R5352：谓词从「切片链」（自身含块级子 ∨ taffy 子含 split parent）放宽到全部
    // inline taffy 项——膨胀只发生在 inline 成为 taffy 项的场合（R109 混合容器匿名块
    // 内的普通 inline span 同样中招：insert-010-nosplit-ref 蓝壳 3+18+3=24px 占流、
    // 页高 164 vs chromium 142，与切片页网格错位 6px/行）。纯 inline 页（无块级子）
    // 的 span 不生成 taffy 项（容器 IFC 直管），本臂本就不触及。水平框保留（R5248
    // border advance 落账 / R5335 壳 frame 剥离依赖）。块化语境（float / flex|grid
    // item / OOF）豁免——display:inline 在这些语境块化，竖框照常占位。替换元素
    //（img/svg 等，contain-size-replaced-002 回归实证：inline replaced 竖向 padding
    // 计入尺寸，§10.8.1 只限非替换盒）豁免。kill-switch 同 anon 片段臂
    // `ZW_R109_SLICE_VFRAME_OVERFLOW=0`。
    if ctx.flags.r109_slice_vframe_overflow()
        && matches!(computed.display, DisplayValue::Inline)
        && matches!(computed.float, FloatValue::None)
        && matches!(computed.position, PositionValue::Static | PositionValue::Relative)
        && !is_flex_grid_item(doc, styles, dom_id)
        && !is_replaced_element_tag(doc, dom_id)
    {
        taffy_style.border.top = taffy::style::LengthPercentage::length(0.0_f32);
        taffy_style.border.bottom = taffy::style::LengthPercentage::length(0.0_f32);
        taffy_style.padding.top = taffy::style::LengthPercentage::length(0.0_f32);
        taffy_style.padding.bottom = taffy::style::LengthPercentage::length(0.0_f32);
    }
    // R5512（CSS2 §9.2.1.1 + css-position-3 §6.3）：split inline 自身 position:relative
    // 时，relative inset 的载体从 shell 移到片段——Inline 匿名块片段臂保留 inset、
    // Block 段由 wrapper 外套承载（上方两臂）——shell 与片段双载体会在无容器 IFC
    // 重写路径双重施加（R5225 split 锚实证）。shell 清零后位移单次施加：片段内文本
    // 随行，wrapper 内块段随行且自身 inset 独立叠加（chromium both-apply 语义）。
    // 纯块子无片段形态（R1044：span 无 inline 内容）不触发清零，shell 仍承 inset
    // 转递块子——与 chromium green 面 (0,0) 一致。sticky 不在此列（taffy inset 为
    // 滚动宿主层消费语义，片段/wrapper 臂均未保留 sticky inset，shell 口径维持
    // R5225 既有）。
    if ctx.r109.split_parents.contains(&dom_id)
        && child_taffy_ids
            .iter()
            .any(|&cid| ctx.r109.fragment_registry.contains_key(&cid))
        && matches!(computed.position, PositionValue::Relative)
    {
        taffy_style.inset = taffy::geometry::Rect {
            left: taffy::style::LengthPercentageAuto::AUTO,
            right: taffy::style::LengthPercentageAuto::AUTO,
            top: taffy::style::LengthPercentageAuto::AUTO,
            bottom: taffy::style::LengthPercentageAuto::AUTO,
        };
    }
    let taffy_id = if child_taffy_ids.is_empty() {
        ctx.taffy.new_leaf_with_context(taffy_style.clone(), dom_id).unwrap()
    } else {
        let id = ctx
            .taffy
            .new_with_children(taffy_style.clone(), &child_taffy_ids)
            .unwrap();
        ctx.taffy.set_node_context(id, Some(dom_id)).unwrap();
        id
    };

    // 记录映射
    if let Some(node_map) = &mut ctx.node_map {
        node_map.insert(dom_id, taffy_id);
    }
    ctx.taffy_to_dom.insert(taffy_id, dom_id);

    taffy_id
}

/// 45 号 shadow-dom-rendering M3（R4）：shadow 树内文本节点的匿名 taffy 叶——
/// flex/grid 匿名文本项同款构造（`new_leaf_with_context` + node_map/taffy_to_dom
/// 登记，测量回调按 text NodeId 取内容）。`collect_shadow_children` /
/// `collect_shadow_slot_children` 此前只收 Element 子：shadow 根直挂文本、slot
/// 回退文本、被分配到默认 slot 的 light 文本全部无布局盒（slot-fallback-content-004
/// 回退行恒空、css-scoping nested 系列缺行根因）。纯空白文本跳过（与 flex 匿名项
/// 同口径——块流空白折叠后不产盒）。https://dom.spec.whatwg.org/#slotting
///
/// 挂 `ZW_SHADOW_TEXT_BOX` 开关（默认开，`=0` 杀）：taffy 侧布局已验证；R4 第二臂
/// （inline_finalization `remeasure_inline_only_containers` 的 shadow 匿名叶 gate，
/// 修 slot-fallback-content-004 host 高被 IFC 重测清 0 的根因）落地后翻默认，
/// 门控矩阵逐批不回落见 M3 R4 evidence。
fn push_shadow_text_leaf(ctx: &mut BuildContext, text_id: NodeId, output: &mut Vec<taffy::NodeId>) {
    let anon_style = taffy::Style {
        display: taffy::style::Display::Block,
        ..taffy::Style::default()
    };
    let anon_taffy = ctx
        .taffy
        .new_leaf_with_context(anon_style, text_id)
        .unwrap_or_else(|_| ctx.taffy.new_leaf(taffy::Style::default()).unwrap());
    if let Some(node_map) = &mut ctx.node_map {
        node_map.insert(text_id, anon_taffy);
    }
    ctx.taffy_to_dom.insert(anon_taffy, text_id);
    output.push(anon_taffy);
}

/// slot 是否住 shadow 树内（parent 链穿 ShadowRoot）——嵌套 slot 判定
/// （zero-dom `collect_flattened_slottables` step2/step5 同口径：根为 shadow
/// root 的 slot 才展平递归；light DOM slot 是普通 slottable，照常建盒）。
fn is_shadow_living_slot(doc: &Document, id: NodeId) -> bool {
    let node = match doc.get(id) {
        Some(n) => n,
        None => return false,
    };
    let is_slot = match &node.kind {
        NodeKind::Element(elem) => elem.local_name().eq_ignore_ascii_case("slot"),
        _ => false,
    };
    if !is_slot {
        return false;
    }
    let mut cur = node.parent;
    while let Some(p) = cur {
        match doc.get(p).map(|n| &n.kind) {
            Some(NodeKind::ShadowRoot(_)) => return true,
            Some(_) => cur = doc.get(p).and_then(|n| n.parent),
            None => return false,
        }
    }
    false
}

/// slot 的展平 slottables 发射（刀k512b：嵌套 slot 链递归展平）。
///
/// spec finding flattened slottables（DOM §4.2.2.3）：slot 分配序列非空取分配
/// 序列、空取 fallback slottable 子；序列中「根为 shadow root 的 slot」递归
/// 展平，其余照常发射。旧实现对「分配序列本身是嵌套 slot」直接 `build_subtree`
/// 建空 slot 盒、其 assigned 节点全数无盒（两层 slot 页 offsetParent 族根因：
/// slotted 目标 rect 恒空，getter rect 门 `!rp → null` 拦截；ol 页 nested
/// 多影根 target3 offsetTop 0 同源）。zero-dom
/// [`Document::get_flattened_slottables`]（k138）同语义，但本处需要按来源区分
/// `in_shadow`（assigned＝宿主 light 子 false、fallback＝shadow 树内 true，
/// 影响其后代的 slot 解析语境），故就地递归而非整表替换。
/// depth 预算 32（collect_flattened_slottables 同款）防恶意深嵌/环。
/// https://dom.spec.whatwg.org/#finding-flattened-slotables
#[allow(clippy::too_many_arguments)]
fn emit_slot_slottables(
    ctx: &mut BuildContext,
    doc: &Document,
    styles: &HashMap<NodeId, ComputedStyle>,
    slot_id: NodeId,
    depth: usize,
    parent_grid_areas: Option<&GridAreaMap>,
    output: &mut Vec<taffy::NodeId>,
    writing_mode: &WritingModeValue,
    in_r6922_zone: bool,
    viewport_w: f32,
    viewport_h: f32,
) {
    let assigned = doc.get_assigned_nodes(slot_id);
    if !assigned.is_empty() {
        for &assigned_id in &assigned {
            // 嵌套 slot（住 shadow 树）：递归展平其 assigned/fallback，不建 slot 盒。
            if depth < 32 && is_shadow_living_slot(doc, assigned_id) {
                emit_slot_slottables(
                    ctx,
                    doc,
                    styles,
                    assigned_id,
                    depth + 1,
                    parent_grid_areas,
                    output,
                    writing_mode,
                    in_r6922_zone,
                    viewport_w,
                    viewport_h,
                );
                continue;
            }
            match doc.get(assigned_id).map(|n| &n.kind) {
                Some(NodeKind::Element(_)) => {
                    let taffy_id = build_subtree(
                        ctx,
                        doc,
                        styles,
                        assigned_id,
                        parent_grid_areas,
                        false,
                        writing_mode.clone(),
                        in_r6922_zone,
                        viewport_w,
                        viewport_h,
                    );
                    output.push(taffy_id);
                }
                // R4：被分配的 light 文本（默认 slot 接文本 slottable）→ 匿名叶。
                Some(NodeKind::Text(t)) if ctx.flags.shadow_text_box() && !t.content.trim().is_empty() => {
                    push_shadow_text_leaf(ctx, assigned_id, output);
                }
                _ => {}
            }
        }
    } else {
        // 无分配 → 使用 slot 的回退内容（slot 自身的子元素）
        let slot_children = doc.get(slot_id).map(|n| n.children.clone()).unwrap_or_default();
        for &fallback_id in &slot_children {
            match doc.get(fallback_id).map(|n| &n.kind) {
                Some(NodeKind::Element(_)) => {
                    let taffy_id = build_subtree(
                        ctx,
                        doc,
                        styles,
                        fallback_id,
                        parent_grid_areas,
                        true,
                        writing_mode.clone(),
                        in_r6922_zone,
                        viewport_w,
                        viewport_h,
                    );
                    output.push(taffy_id);
                }
                // R4：回退文本子（slot-fallback-content-004 回退行）→ 匿名叶。
                Some(NodeKind::Text(t)) if ctx.flags.shadow_text_box() && !t.content.trim().is_empty() => {
                    push_shadow_text_leaf(ctx, fallback_id, output);
                }
                _ => {}
            }
        }
    }
}

/// 递归遍历 shadow 树，收集 taffy 子节点。
///
/// 遇到 `<slot>` 元素时：
/// - 有已分配节点 → 用分配的 light DOM 节点替换
/// - 无已分配节点 → 使用 slot 的回退子元素
///
/// 非 slot 元素正常递归调用 `build_subtree`（该元素自身可能有嵌套 shadow root）。
#[allow(clippy::too_many_arguments)]
fn collect_shadow_children(
    ctx: &mut BuildContext,
    doc: &Document,
    styles: &HashMap<NodeId, ComputedStyle>,
    shadow_root_id: NodeId,
    parent_grid_areas: Option<&GridAreaMap>,
    output: &mut Vec<taffy::NodeId>,
    writing_mode: &WritingModeValue,
    in_r6922_zone: bool,
    viewport_w: f32,
    viewport_h: f32,
) {
    let children = doc.get(shadow_root_id).map(|n| n.children.clone()).unwrap_or_default();
    for &child_id in &children {
        let child_data = match doc.get(child_id) {
            Some(d) => d,
            None => continue,
        };

        // R4：文本子建匿名叶（shadow 根直挂文本此前无布局盒）；其余非元素跳过。
        let elem_data = match &child_data.kind {
            NodeKind::Element(elem) => elem,
            NodeKind::Text(t) => {
                if ctx.flags.shadow_text_box() && !t.content.trim().is_empty() {
                    push_shadow_text_leaf(ctx, child_id, output);
                }
                continue;
            }
            _ => continue,
        };

        // 检查是否为 <slot> 元素（刀k512b：发射走展平 slottables——嵌套 slot
        // 链递归，见 [`emit_slot_slottables`]）
        if elem_data.local_name() == "slot" {
            emit_slot_slottables(
                ctx,
                doc,
                styles,
                child_id,
                0,
                parent_grid_areas,
                output,
                writing_mode,
                in_r6922_zone,
                viewport_w,
                viewport_h,
            );
        } else {
            // 非 slot 元素，递归进入 shadow 树子节点（in_shadow=true）
            let taffy_id = build_subtree(
                ctx,
                doc,
                styles,
                child_id,
                parent_grid_areas,
                true,
                writing_mode.clone(),
                in_r6922_zone,
                viewport_w,
                viewport_h,
            );
            output.push(taffy_id);
        }
    }
}

/// 在 shadow 树内部遍历元素的子节点，处理 <slot> 替换。
///
/// 与 `collect_shadow_children` 类似，但起点是普通元素（非 ShadowRoot）。
/// 用于 shadow 树内部嵌套元素遍历其子节点时检查是否有 <slot> 需要替换。
#[allow(clippy::too_many_arguments)]
fn collect_shadow_slot_children(
    ctx: &mut BuildContext,
    doc: &Document,
    styles: &HashMap<NodeId, ComputedStyle>,
    parent_id: NodeId,
    parent_grid_areas: Option<&GridAreaMap>,
    output: &mut Vec<taffy::NodeId>,
    writing_mode: &WritingModeValue,
    in_r6922_zone: bool,
    viewport_w: f32,
    viewport_h: f32,
) {
    let children = doc.get(parent_id).map(|n| n.children.clone()).unwrap_or_default();
    for &child_id in &children {
        let child_data = match doc.get(child_id) {
            Some(d) => d,
            None => continue,
        };

        // R4：文本子建匿名叶（shadow 内层元素直挂文本此前无布局盒）；其余非元素跳过。
        let elem_data = match &child_data.kind {
            NodeKind::Element(elem) => elem,
            NodeKind::Text(t) => {
                if ctx.flags.shadow_text_box() && !t.content.trim().is_empty() {
                    push_shadow_text_leaf(ctx, child_id, output);
                }
                continue;
            }
            _ => continue,
        };

        // 检查是否为 <slot> 元素（刀k512b：发射走展平 slottables——嵌套 slot
        // 链递归，见 [`emit_slot_slottables`]）
        if elem_data.local_name() == "slot" {
            emit_slot_slottables(
                ctx,
                doc,
                styles,
                child_id,
                0,
                parent_grid_areas,
                output,
                writing_mode,
                in_r6922_zone,
                viewport_w,
                viewport_h,
            );
        } else {
            // 非 slot 元素，继续在 shadow 树中递归
            let taffy_id = build_subtree(
                ctx,
                doc,
                styles,
                child_id,
                parent_grid_areas,
                true,
                writing_mode.clone(),
                in_r6922_zone,
                viewport_w,
                viewport_h,
            );
            output.push(taffy_id);
        }
    }
}

#[cfg(test)]
mod tests;
