//! Taffy 布局完成后的后处理步骤（post-taffy post-processing）。
//!
//! 这些函数在 [`LayoutEngine::compute`](super::LayoutEngine) 的主 taffy 计算之后运行，
//! 对生成的 [`LayoutBox`] 树做相对定位、calc 尺寸调整、百分比高度钳制、float 高度排除、
//! R109 匿名块高度回填、min-height collapse-through 阻止等修正。
//!
//! R965：从 engine.rs 抽出（2000 行规则），纯移动，零行为变化。

use std::collections::HashMap;
use std::sync::OnceLock;

use zero_css_parser::values::{
    AlignmentValue, BoxSizingValue, DisplayValue, FlexDirectionValue, FlexWrapValue, FloatValue, LengthValue,
    OverflowValue, PositionValue,
};

use zero_dom::{Document, NodeId};

use zero_style_system::{ComputedStyle, WhiteSpaceValue, WritingModeValue};

use crate::NodeIdSet;
use crate::types::{LayoutBox, OverflowClip};

// R965：经 glob 引入 inline_finalization 的 resolve_text_align / store_font_sizes_from_ifc
// 等函数（与 engine.rs 的 `use crate::inline_finalization::*;` 保持一致）。
use crate::inline_finalization::*;

// OPTIMIZATION: These feature switches are stable during one layout pass. Snapshot
// them at each public postprocess entry while retaining a live rollback path.
fn postprocess_env_snapshot_enabled() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| std::env::var("ZW_POSTPROCESS_ENV_SNAPSHOT").as_deref() != Ok("0"))
}

fn resolve_postprocess_real_length(value: &LengthValue, style: &ComputedStyle) -> Option<f32> {
    match value {
        LengthValue::Auto
        | LengthValue::Percentage(_)
        | LengthValue::MinContent
        | LengthValue::MaxContent
        | LengthValue::FitContent(_) => None,
        LengthValue::Px(v) if *v == f64::INFINITY => None,
        other => {
            let font_size_px = zero_style_system::computed::resolve_length(&style.font_size, 16.0, None, None);
            let px = zero_style_system::computed::resolve_length(other, font_size_px, None, None);
            px.is_finite().then_some(px.max(0.0) as f32)
        }
    }
}

fn postprocess_raw_real_length_value(value: &LengthValue) -> Option<f32> {
    match value {
        LengthValue::Px(_) | LengthValue::Auto | LengthValue::Percentage(_) => None,
        LengthValue::Em(v)
        | LengthValue::Ex(v)
        | LengthValue::Rex(v)
        | LengthValue::Cap(v)
        | LengthValue::Rcap(v)
        | LengthValue::Rem(v)
        // g24：viewport 单位族 provenance 变体，处理面等价基类单位。
        | LengthValue::Svh(v)
        | LengthValue::Svw(v)
        | LengthValue::Svmin(v)
        | LengthValue::Svmax(v)
        | LengthValue::Svb(v)
        | LengthValue::Svi(v)
        | LengthValue::Lvh(v)
        | LengthValue::Lvw(v)
        | LengthValue::Lvmin(v)
        | LengthValue::Lvmax(v)
        | LengthValue::Lvb(v)
        | LengthValue::Lvi(v)
        | LengthValue::Dvh(v)
        | LengthValue::Dvw(v)
        | LengthValue::Dvmin(v)
        | LengthValue::Dvmax(v)
        | LengthValue::Dvb(v)
        | LengthValue::Dvi(v)
        | LengthValue::Vb(v)
        | LengthValue::Vi(v)
        | LengthValue::Vh(v)
        | LengthValue::Vw(v)
        | LengthValue::Vmin(v)
        | LengthValue::Vmax(v)
        | LengthValue::Ch(v)
        | LengthValue::Rch(v)
        | LengthValue::Ic(v)
        | LengthValue::Ric(v)
        | LengthValue::Lh(v)
        | LengthValue::Rlh(v)
        | LengthValue::Cqw(v)
        | LengthValue::Cqh(v)
        | LengthValue::Cqi(v)
        | LengthValue::Cqb(v)
        | LengthValue::Cqmin(v)
        | LengthValue::Cqmax(v) => v.is_finite().then_some((*v).max(0.0) as f32),
        LengthValue::Calc(_)
        | LengthValue::FitContent(_)
        | LengthValue::MinContent
        | LengthValue::MaxContent
        | LengthValue::Stretch => None,
    }
}

fn relative_real_length_delta(value: &LengthValue, style: &ComputedStyle) -> Option<f32> {
    let raw = postprocess_raw_real_length_value(value)?;
    let resolved = resolve_postprocess_real_length(value, style)?;
    Some(resolved - raw)
}

fn is_shiftable_in_flow_block(box_node: &LayoutBox) -> bool {
    box_node.is_block_level && matches!(box_node.float, FloatValue::None) && !box_node.is_absolute && !box_node.is_fixed
}

/// css-flexbox-1 §4（https://www.w3.org/TR/css-flexbox-1/#flex-items）：容器是否为
/// row 方向 flex——item 沿水平 main axis 排布、不参与块流垂直堆叠，块流式「子高
/// delta → 兄弟位移 + 父高增量」记账不适用（auto 交叉尺寸 = max in-flow item
/// bottom）。column 方向 main 轴即垂直，块流近似成立，不在此列。
/// css-flexbox-1 §9 writing-mode 与 flex 方向正交（css-writing-modes-3 §7.1 flex
/// 行内主轴随 writing-mode 旋转）：vertical writing mode 下 row 的 main 轴即垂直，
/// 块流近似同样成立，同样不在此列（本守卫的水平记账只适配 HorizontalTb；同文件
/// 1635 行 AR 臂的 HorizontalTb 门先例）。
fn is_row_flex_container(box_node: &LayoutBox, styles: &HashMap<NodeId, ComputedStyle>) -> bool {
    matches!(box_node.writing_mode, WritingModeValue::HorizontalTb)
        && box_node.node_id.and_then(|id| styles.get(&id)).is_some_and(|s| {
            matches!(s.display, DisplayValue::Flex | DisplayValue::InlineFlex)
                && matches!(
                    s.flex_direction,
                    FlexDirectionValue::Row | FlexDirectionValue::RowReverse
                )
        })
}

/// row flex 容器 auto 交叉尺寸重算：height = max(in-flow item bottom) + padding/border。
/// definite Px 高不动（taffy 已按定值定尺）。与 table.rs 同名语义共享同一判据。
fn recompute_row_flex_cross_size(box_node: &mut LayoutBox, styles: &HashMap<NodeId, ComputedStyle>) {
    let definite = box_node
        .node_id
        .and_then(|id| styles.get(&id))
        .is_some_and(|s| matches!(s.height, LengthValue::Px(_)));
    if definite {
        return;
    }
    let mut max_bottom = 0.0_f32;
    for c in &box_node.children {
        if c.is_absolute || c.is_fixed || !matches!(c.float, FloatValue::None) {
            continue;
        }
        max_bottom = max_bottom.max(c.y + c.height);
    }
    let padding_border = box_node.padding_top + box_node.padding_bottom + box_node.border_top + box_node.border_bottom;
    box_node.height = max_bottom + padding_border;
    box_node.content_height = max_bottom;
}

#[derive(Clone, Copy)]
struct PostprocessEnvFlag(Option<bool>);

impl PostprocessEnvFlag {
    fn new(snapshot_enabled: bool, read: impl FnOnce() -> bool) -> Self {
        Self(snapshot_enabled.then(read))
    }

    fn value(self, read: impl FnOnce() -> bool) -> bool {
        self.0.unwrap_or_else(read)
    }
}

/// 对 position:relative 元素应用视觉偏移。
///
/// CSS 2.1 §9.4.3：相对定位的元素在正常流中布局，然后根据 top/left/right/bottom
/// 值进行偏移。偏移不影响后续元素的布局位置。
///
/// 此函数在所有其他后处理（float、table、multicol）之后执行，
/// 仅修改元素自身的 x/y 坐标，不改变其布局尺寸或影响其他元素。
///
/// 注意：只偏移元素自身，不递归偏移子元素。因为 LayoutBox 的坐标系是相对的
/// 后处理：对包含 `display: inline-block` 子元素的容器，重新定位 inline-block 元素。
///
/// taffy 将 inline-block 映射为 Block，导致这些子元素垂直堆叠。
/// 此函数运行 InlineFormattingContext 获取正确的水平并排位置，
/// 然后将 inline-block 子元素的 LayoutBox 坐标更新为行内格式化结果。
///
/// 跳过 flex/grid/inline-flex/inline-grid 容器——它们的子元素由 flex/grid 布局定位。
/// R5243（CSS2 §17.5.1）：inline-table 的 IFC 基线合成 = **首行基线**——首行首 cell 的
/// 内容基线；空 cell 自其**内容盒下边缘**合成（table-vertical-align-baseline-008 的
/// 断言即此）；行/表皆空回退 None（调用方维持旧底边口径）。collect_items 原子构造点
/// 只有表盒 h 可用（布局树不可达，其 `_ => h` 臂为底边近似），本 helper 在 step 10 以
/// LayoutBox 子树几何合成：cell 内容顶 + strut ascent（(cell content 高 − fs)/2 +
/// fs×ratio，R4380/R990 口径；fs/字体取 cell 向上首个命中 styles 的盒——R5168 合成
/// cell 的 node_id = 宿主行，字体随行继承）。
/// 近似：多 cell 行取首 cell（CSS2 行基线 = 各 cell 基线 max，单基线行精确；
/// FIXME(R5243 后继)：行内多 cell 基线取 max）。
fn inline_table_first_row_baseline(
    table: &LayoutBox,
    doc: &Document,
    styles: &HashMap<NodeId, ComputedStyle>,
) -> Option<f32> {
    let style_of = |b: &LayoutBox| b.node_id.and_then(|id| styles.get(&id));
    let is_row = |b: &LayoutBox| style_of(b).is_some_and(|s| matches!(s.display, DisplayValue::TableRow));
    let is_group = |b: &LayoutBox| style_of(b).is_some_and(|s| matches!(s.display, DisplayValue::TableRowGroup));
    // 首行：table 直接 TableRow 子，或 row-group 的首个 TableRow 子（显式行结构；
    // 匿名行表 R5243 起亦有 row 盒）。无行结构（异常形态）→ None。
    let first_row = table.children.iter().find(|c| is_row(c)).or_else(|| {
        table
            .children
            .iter()
            .filter(|c| is_group(c))
            .find_map(|g| g.children.iter().find(|c| is_row(c)))
    })?;
    let cell = first_row.children.first()?;
    let cell_frame = cell.border_top + cell.padding_top;
    // cell 有内容（盒子树非空，或 DOM node 有子——R5168 合成 cell node_id=宿主行）→
    // strut 基线；空 cell → 内容盒下边缘合成。
    let has_content = !cell.children.is_empty() || cell.node_id.is_some_and(|id| doc.first_child(id).is_some());
    if !has_content {
        return Some(cell.y + cell_frame + cell.content_height);
    }
    // R5243 回归收窄（border-collapse-empty-row 实证）：strut 近似只对 **文本内容** cell
    // 可靠——纯原子内容（inline-block span 等）cell 的基线 = 内容基线（行盒/原子规则），
    // cell 字号 strut 会高估（该案基线全绿走旧底边口径，helper 一介入 0.91→1.24%）。
    // 文本叶判定 = 子树内首个无子非零高盒且 node_id 是 **Text 节点**（R5243 匿名文本盒
    // context=文本 id；元素叶如 span 排除）。无文本叶 → None（旧底边口径）。
    fn has_text_leaf(b: &LayoutBox, doc: &Document) -> bool {
        if b.children.is_empty()
            && b.height > 0.0
            && b.node_id.is_some_and(|id| {
                doc.get(id)
                    .is_some_and(|n| matches!(n.kind, zero_dom::NodeKind::Text(_)))
            })
        {
            return true;
        }
        b.children.iter().any(|c| has_text_leaf(c, doc))
    }
    if !has_text_leaf(cell, doc) {
        return None;
    }
    // fs/字体：cell 向上（cell → row → table）首个命中 styles 的盒。
    let styled = style_of(cell)
        .or_else(|| style_of(first_row))
        .or_else(|| style_of(table))?;
    let fs = crate::inline::resolve_inline_font_size_px(styled);
    let ratio = if styled
        .font_family
        .iter()
        .any(|f| f.trim_matches('"').eq_ignore_ascii_case("Ahem"))
    {
        0.8
    } else {
        0.928
    };
    let strut_ascent = ((cell.content_height - fs) / 2.0 + fs * ratio).max(0.0);
    Some(cell.y + cell_frame + strut_ascent)
}

pub(super) fn adjust_inline_block_positions(
    root: &mut LayoutBox,
    doc: &Document,
    styles: &HashMap<NodeId, ComputedStyle>,
    positioned_inline_blocks: &NodeIdSet,
    inline_fonts: crate::inline_finalization::InlineFontContext<'_>,
) {
    // 先递归处理子元素
    for child in &mut root.children {
        adjust_inline_block_positions(child, doc, styles, positioned_inline_blocks, inline_fonts);
    }

    let Some(container_node_id) = root.node_id else {
        return;
    };
    if positioned_inline_blocks.contains(&container_node_id) {
        return;
    }

    // 跳过 flex/grid 容器——它们的子元素由 flex/grid 布局定位
    // 跳过表格单元格——position_cells 已处理 vertical-align 定位，IFC 重新定位会覆盖
    if let Some(container_style) = styles.get(&container_node_id)
        && matches!(
            container_style.display,
            DisplayValue::Flex
                | DisplayValue::InlineFlex
                | DisplayValue::Grid
                | DisplayValue::InlineGrid
                | DisplayValue::TableCell
        )
    {
        return;
    }

    // 收集原子行内级子元素（inline-block / inline-flex / inline-grid / inline-table / img）的索引
    // 注意：绝对定位和 fixed 元素脱离正常流，不应由 IFC 重新定位
    let ib_indices: Vec<usize> = root
        .children
        .iter()
        .enumerate()
        .filter(|(_, child)| {
            // 绝对定位和 fixed 元素脱离正常流，不参与 IFC 布局
            if child.is_absolute || child.is_fixed {
                return false;
            }
            child.node_id.is_some_and(|id| {
                // <img> 替换元素始终作为原子行内级盒参与 IFC
                if let Some(node_data) = doc.get(id) {
                    if let zero_dom::NodeKind::Element(elem) = &node_data.kind {
                        if elem.local_name() == "img" {
                            return true;
                        }
                    }
                }
                styles.get(&id).is_some_and(|s| {
                    matches!(
                        s.display,
                        DisplayValue::InlineBlock
                            | DisplayValue::InlineFlex
                            | DisplayValue::InlineGrid
                            | DisplayValue::InlineTable
                    )
                })
            })
        })
        .map(|(i, _)| i)
        .collect();

    // 如果没有原子行内级子元素，无需处理
    if ib_indices.is_empty() {
        return;
    }

    // 构建 inline-block 子元素的 used border-box 尺寸映射。IFC 的原子盒推进与行盒高度
    // 均使用 border-box；computed width/height 可能是 content-box，不能替代最终布局尺寸。
    let ib_sizes: HashMap<NodeId, (f32, f32)> = ib_indices
        .iter()
        .filter_map(|&idx| {
            let child = &root.children[idx];
            let node_id = child.node_id?;
            Some((node_id, (child.width, child.height)))
        })
        .collect();

    // 为 inline-flex/inline-grid 元素计算基线覆盖
    // CSS Flexbox §8.5: 容器基线从第一个 flex line 中参与 baseline 对齐的项合成。
    // 优先使用 taffy 计算的 first_baselines（通过 cached_baselines 补丁获取），
    // 回退到从子元素布局位置近似。
    // 仅对水平方向 flex 容器应用（Row/RowReverse），因为垂直方向的基线合成逻辑不同。
    //
    // 算法：
    // 1. 优先使用 taffy 计算的 first_baseline（如果可用）
    // 2. 回退到从第一行子元素布局位置近似
    let baseline_overrides: HashMap<NodeId, f32> = ib_indices
        .iter()
        .filter_map(|&idx| {
            let child = &root.children[idx];
            let node_id = child.node_id?;
            let style = styles.get(&node_id)?;
            // 仅对 inline-flex/inline-grid 且水平方向的容器应用
            let is_horizontal_flex = matches!(style.display, DisplayValue::InlineFlex | DisplayValue::InlineGrid)
                && matches!(
                    style.flex_direction,
                    FlexDirectionValue::Row | FlexDirectionValue::RowReverse
                );
            if !is_horizontal_flex {
                return None;
            }

            // 优先使用 taffy 缓存的基线
            if let Some(taffy_bl) = child.taffy_baseline {
                if taffy_bl > 0.0 && taffy_bl < child.content_height {
                    return Some((node_id, taffy_bl));
                }
            }

            // 回退：从子元素布局位置近似，或按 CSS Writing Modes §4.4 合成基线。
            //
            // 空 inline-flex/inline-grid 容器（无子元素）无可用基线，按 §4.4 合成
            // alphabetic 基线 = 容器 margin-box 下沿（border-box 高 + margin-bottom）。
            // 此前此处 return None 会让 IFC 回退到 central（h/2），违反 §4.4——htb 行盒内
            // 须合成 alphabetic 非 central（见 grid-container-baseline-synthesized-001）。
            if child.children.is_empty() {
                let baseline = child.height + child.margin_bottom;
                if baseline > 0.0 {
                    return Some((node_id, baseline));
                }
                return None;
            }
            // 找到第一行：y 值最小的一组子元素
            let min_y = child.children.iter().map(|c| c.y).fold(f32::MAX, f32::min);
            let first_row: Vec<_> = child.children.iter().filter(|c| (c.y - min_y).abs() < 1.0).collect();

            // 检查容器是否全局设置 align-items: baseline
            let container_align_baseline = matches!(style.align_items, AlignmentValue::Baseline);

            // 收集第一行中参与 baseline 对齐的子元素的基线贡献
            let mut baseline_contributions: Vec<f32> = Vec::new();
            let mut first_item_bottom = 0.0f32;

            for (i, c) in first_row.iter().enumerate() {
                // 从子元素的样式获取 font-size 和 align-self
                let c_font_size: f32 = c
                    .node_id
                    .and_then(|id| styles.get(&id))
                    .map(|s| match &s.font_size {
                        LengthValue::Px(px) => *px as f32,
                        LengthValue::Em(em) => (em * 16.0) as f32,
                        LengthValue::Rem(rem) => (rem * 16.0) as f32,
                        LengthValue::Percentage(p) => (p * 16.0 / 100.0) as f32,
                        _ => 16.0,
                    })
                    .unwrap_or(c.content_height);

                // 子元素参与 baseline 对齐的条件：
                // align-self: baseline（显式），或 align-self: auto + 容器 align-items: baseline
                // align-self: stretch 是显式退出 baseline 对齐，不参与。
                let is_baseline_aligned = c
                    .node_id
                    .and_then(|id| styles.get(&id))
                    .map(|s| {
                        matches!(s.align_self, AlignmentValue::Baseline)
                            || (container_align_baseline && matches!(s.align_self, AlignmentValue::Auto))
                    })
                    .unwrap_or(false);

                // 记录第一个子元素的底边作为回退
                if i == 0 {
                    // CSS Writing Modes §4.4：首 item 无基线（空元素，无 DOM 子节点）时，
                    // 合成 alphabetic 基线 = 该 item 的 margin-box 下沿（border-box 高 +
                    // margin-bottom）；有内容的 item 保留既有 content-box 底边启发式。
                    let item_empty = c.node_id.is_some_and(|id| doc.first_child(id).is_none());
                    first_item_bottom = if item_empty {
                        c.y + c.height + c.margin_bottom
                    } else {
                        c.y + c.content_height
                    };
                }

                if is_baseline_aligned {
                    // 使用 font-size 近似文本基线位置
                    // 基线 = item.y + font_size（ascent 近似）
                    baseline_contributions.push(c.y + c_font_size);
                }
            }

            // 如果没有 baseline 对齐的子元素，使用第一个子元素的底边作为回退
            let baseline = if !baseline_contributions.is_empty() {
                baseline_contributions.into_iter().fold(0.0f32, f32::max)
            } else {
                first_item_bottom
            };

            // 合成基线可落在 content-box 之外（border-box 下沿或更低），上限用 margin-box
            // 下沿而非 content_height（否则 §4.4 合成的 margin-box 下沿基线会被误拒）。
            if baseline > 0.0 && baseline <= child.height + child.margin_bottom + 1.0 {
                Some((node_id, baseline))
            } else {
                None
            }
        })
        .collect();
    // R4380（CSS2 §10.8.1 inline-block 基线）：inline-block 子的最后行盒基线已由
    // `remeasure_inline_only_containers` 探针写入 `inline_block_baseline`——本定位 IFC
    // （taffy 高度取整致 6.5 reuse 拒路时由本 pass 接管 inline-block 定位）同样按
    // 基线对齐原子盒，而非底边。None（overflow 裁剪/无行盒/垂直模式）= 旧行为。
    let baseline_overrides: HashMap<NodeId, f32> = baseline_overrides
        .into_iter()
        .chain(ib_indices.iter().filter_map(|&idx| {
            let child = &root.children[idx];
            let node_id = child.node_id?;
            // R5243（CSS2 §17.5.1）：inline-table 基线 = 首行基线（几何合成见
            // [`inline_table_first_row_baseline`]；None 回退旧底边口径）。仅水平模式
            // ——垂直模式原子盒走 central baseline（R4469），基线语义不同。
            if !root.writing_mode.is_vertical_block_flow()
                && styles
                    .get(&node_id)
                    .is_some_and(|s| matches!(s.display, DisplayValue::InlineTable))
                && let Some(b) = inline_table_first_row_baseline(child, doc, styles)
                && b > 0.0
            {
                return Some((node_id, b));
            }
            child.inline_block_baseline.filter(|&b| b > 0.0).map(|b| (node_id, b))
        }))
        .collect();
    // 运行 InlineFormattingContext 获取行内布局坐标
    // R1099 同款 WM 感知（R4426）：vertical 下 IFC 的 max_depth = container_width 是
    // **inline 深度**（物理高度 content_height），水平 block 尺寸 content_width 是块轴
    // 跨度——旧恒取 content_width 致 vrl 容器 max_depth 虚大（240 vs 80），多列塌缩单列
    //（box-offsets-rel-pos-vrl-002：3 img 全落同列，relative 偏移再叠加 → 三盒同点位）。
    let is_vertical = root.writing_mode.is_vertical_block_flow();
    let is_vertical_rtl = root.writing_mode.is_block_flow_rl();
    let container_width = if is_vertical {
        root.content_height
    } else {
        root.content_width
    };
    let container_text_align = resolve_text_align(styles.get(&container_node_id));
    // white-space: nowrap/pre 禁止换行——inline-block 超出容器宽度时应溢出而非换行。
    // 此前未把容器的 white_space 传给 IFC（no_wrap 恒 false），致 nowrap 容器内的
    // inline-block 被错误换行（flexbox_flex-*-shrink REF：div nowrap 内 4 个 inline-block
    // 总宽>容器，第 4 个被换到第二行 → 与 flex test 单行溢出不一致）。
    let no_wrap = styles
        .get(&container_node_id)
        .is_some_and(|s| matches!(s.white_space, WhiteSpaceValue::Pre | WhiteSpaceValue::Nowrap));
    // R4234：float 排除——含 float 子的容器，原子行内盒的行位/行首 x 须避开 float 带
    //（c414-flt-fit-001：2×100 float 挡路 → 100px img 下移到第二行右槽；无排除 IFC 会把
    // img 定回首行起点与 float 重叠，覆盖 remeasure 的排除感知结果）。坐标 = root 内容盒
    // 相对（c.y 与 IFC 行 y 同系，与 remeasure/compute_final 的排除构建一致）。
    let float_exclusions: Vec<crate::inline::FloatExclusion> = root
        .children
        .iter()
        .filter(|c| !matches!(c.float, FloatValue::None))
        .filter_map(|c| {
            let rel_y = c.y;
            if rel_y < 0.0 || c.width <= 0.0 || c.height <= 0.0 {
                return None;
            }
            Some(crate::inline::FloatExclusion {
                // R5312：margin-box 口径（同 compute_final own_floats / remeasure——taffy
                // native float 下 c.x/c.y 为 border-box 位，`+margin` 双计致带右移/下移）。
                y: rel_y - c.margin_top,
                height: c.margin_top + c.height + c.margin_bottom,
                width: c.width + c.margin_left + c.margin_right,
                x: c.x - c.margin_left,
                is_left: matches!(c.float, FloatValue::Left),
            })
        })
        .collect();
    let inline_ctx = crate::inline::InlineFormattingContext::new(container_width)
        .with_vertical(is_vertical)
        .with_vertical_rtl(is_vertical_rtl)
        // R1122：vertical_rtl 列 x 从 block 轴右端递减——block_extent 须为物理块轴跨度
        //（content_width）。旧缺省 = container_width（修复后 = content_height，inline
        // 深度）→ 列 x 从错误起点递减，vrl 原子盒整列出视口（box-offsets-rel-pos-vrl-002
        // div3 列 x=894 > 800，绿块整缺）。
        .with_block_extent(if is_vertical {
            root.content_width
        } else {
            container_width
        })
        .with_text_align(container_text_align)
        .with_inline_block_sizes(ib_sizes)
        .with_baseline_overrides(baseline_overrides)
        .with_no_wrap(no_wrap)
        // R5325（css-text-4 §text-wrap-balance）：与主路径同源注入 balance——无 float
        // 排除带时规划面有效，避免本重测以贪心行形覆盖主路径断点。
        .with_balance(crate::inline_finalization::resolve_balance_for_ifc(
            styles.get(&container_node_id),
        ))
        .with_float_exclusions(float_exclusions);
    // t-p116（CSS2 §10.8 行盒度量同源）：本 IFC 决定原子行内盒的行位（同行续排 vs
    // 折行），文本 advance 必须与 intrinsic 测量/stored IFC 同源（configure_inline_fonts
    // 注入 advance source + resolver + overrides）——此前裸构造走 estimate_char_width
    // 启发式，容器宽由真实字体 intrinsic 测得时（如 monospace 每字符 0.5em < 字母启发
    // 0.55em）exact-fit 边界误折行（探针 minG：div=max-content 70，启发 22+50>70 折行，
    // 真实 20+50≤70 应单行）。vertical 维持 R1099 gate 口径（不启用 advance）。
    let mut inline_ctx = crate::inline_finalization::configure_inline_fonts(inline_ctx, inline_fonts, false);
    inline_ctx.layout(doc, container_node_id, styles);

    // 存储 IFC 片段中各文本节点的 font_size，供 paint 系统计算基线偏移
    store_font_sizes_from_ifc(&inline_ctx, root, doc, styles);

    // 将 fragment 坐标应用到 inline-block 子元素的 LayoutBox
    // 使用 all_fragments_with_line_y() 获取包含行盒 Y 偏移的绝对坐标
    let fragments = inline_ctx.all_fragments_with_line_y();
    // R5011（CSS2 §9.2.1.1 块混排行 y 锚定）：fresh IFC 从容器 content **原点**起排，
    // 无前驱块兄弟感知——容器含前驱 in-flow 块级子（transform-input-001：body 内
    // `<p>` 后继 inline-block input）时 fragment.y 整体偏小（input 被定到容器原点+
    // margin=10 而非流位 35，整栈上移 25px）。以**首个原子 inline 的 taffy 流位**为
    // 块偏移锚：offset = 首个匹配 fragment 的 (taffy y − fragment y)，加到全部原子
    // inline 的 fragment y 上（x 与行分配保持 IFC 结果）。
    // 门控 = 与 R4108 gate 同款「无非空白直接文本」：文本在场的容器其 IFC 行盒是
    // **真行盒**（baseline 对齐 y 正确、taffy 堆叠位才错），锚定会反把正确 y 拉向
    // 错误 taffy 位（inline-block-alignment/inline-table-alignment 族回归实证）；
    // 无文本的块混排容器 IFC 行盒是伪行（原点偏置），锚定即修复。
    let has_non_ws_dom_text = root.node_id.is_some_and(|id| {
        doc.child_nodes(id).iter().any(|c| {
            doc.get(*c).is_some_and(|n| match &n.kind {
                zero_dom::NodeKind::Text(t) => !t.content.trim().is_empty(),
                _ => false,
            })
        })
    });
    // 前驱 in-flow 块级子存在 = 原点偏置的必要条件（纯 inline 容器的 IFC 行盒本就
    // 从原点起排，无偏置；inline-replaced-width-012 的 p>img 双 img 页面回退实证）。
    // R5243：判据改 **display 基准**（与下方 R5215 `has_real_block_element_child`
    // 同款）——旧 `is_block_level` 盒旗标把 inline-table 的盒包装误判成块级子
    //（旗标在 R5215 已注证不可靠），纯 inline 容器（float 内 span + auto
    // inline-table，table-vertical-align-baseline-009）被误锚：锚 = 首原子
    // (taffy 堆叠位 − fragment y) = 表自身 50px 伪堆叠偏移，整行原子被拉到块流位。
    // kill-switch `ZW_ANCHOR_REALBLOCK_DISPLAY=0` 回退盒旗标判据（OnceLock 单读，
    // 稳定策略开关不进逐节点热路径——guidelines #9）。
    fn anchor_realblock_display_on() -> bool {
        static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
        *ON.get_or_init(|| std::env::var("ZW_ANCHOR_REALBLOCK_DISPLAY").as_deref() != Ok("0"))
    }
    let has_block_child = if anchor_realblock_display_on() {
        root.children.iter().any(|c| {
            !c.is_absolute
                && !c.is_fixed
                && matches!(c.float, FloatValue::None)
                && c.node_id.and_then(|id| styles.get(&id)).is_some_and(|s| {
                    matches!(
                        s.display,
                        DisplayValue::Block
                            | DisplayValue::FlowRoot
                            | DisplayValue::ListItem
                            | DisplayValue::Table
                            | DisplayValue::Flex
                            | DisplayValue::Grid
                    )
                })
        })
    } else {
        root.children
            .iter()
            .any(|c| c.is_block_level && !c.is_absolute && !c.is_fixed && matches!(c.float, FloatValue::None))
    };
    // 垂直书写模式块轴为 X（box-offsets-rel-pos-vrl-002 谱系）：y 锚定仅水平模式。
    let is_vertical_wm = root.writing_mode.is_vertical_block_flow();
    let anchor_path = !has_non_ws_dom_text && has_block_child && !is_vertical_wm;
    // R5215（CSS2 §9.2.1.1）：锚定按 **IFC 行盒**分组。旧实现取**首个**原子 inline 的
    // (taffy y − fragment y) 作全容器单一偏移——混排容器（块级子把 inline 内容分成
    // 多段）的后继伪行沿用首行偏移，行 y 停在 IFC 单一连续行流的伪位（floats-wrap-
    // top-below-002l-ref：span2 被定到 50 而非流位 150；随后 shift_siblings 的重叠
    // 模型把它推回 150 的同时给父高 +100 → 容器 306）。改为每个行盒独立锚定：行内
    // DOM 首个原子的 taffy 流位 − 该行 fragment y；同行原子保持 IFC 行内相对几何
    //（va 对齐不受影响——分组键用 LineBox.y 而非 fragment.y，同 va 行内各原子
    // fragment y 不同，后者会把 va 偏移误判成新行），跨行各取各的流位。单原子/单行
    // 容器与旧首行锚定等价（transform-input-001 谱系不变）。
    // 收窄（R5215）：分段者须为**块级 display 的元素子**。不能用盒的 is_block_level
    // 标志判定——inline-table 的盒包装带 block 标志（border-image-repeat-round-003
    // REF：[inline-table, inline-table, br, inline-table] 四子三个 block=true），而
    // `<br>` 载体盒反是 inline 级（§9.2.1.1 匿名块不因 br 分段，行盒仍由 IFC 权威
    // 装配）。仅 br/原子 inline 子的容器没有真分段：per-line 锚自引用（行内唯一原子
    // 以自身 taffy 位为锚 → div3 停在 taffy 伪堆叠位 448 而非 IFC 行流位 240），
    // 单一首行锚定才是对的。kill-switch `ZW_R5215_ATOMIC_FLOW=0` 回退旧单一锚定。
    let has_real_block_element_child = root.children.iter().any(|c| {
        !c.is_absolute
            && !c.is_fixed
            && matches!(c.float, FloatValue::None)
            && c.node_id.and_then(|id| styles.get(&id)).is_some_and(|s| {
                matches!(
                    s.display,
                    DisplayValue::Block
                        | DisplayValue::FlowRoot
                        | DisplayValue::ListItem
                        | DisplayValue::Table
                        | DisplayValue::Flex
                        | DisplayValue::Grid
                )
            })
    });
    let r5215_per_line_anchor =
        std::env::var("ZW_R5215_ATOMIC_FLOW").as_deref() != Ok("0") && has_real_block_element_child;
    let mut line_anchor: Vec<f32> = Vec::new();
    let mut node_line: HashMap<NodeId, usize> = HashMap::new();
    if anchor_path {
        // 原子 run（font_size==0 且非零宽）→ 所属行盒号（首次出现）。
        for (li, line) in inline_ctx.lines.iter().enumerate() {
            for run in &line.runs {
                if run.font_size == 0.0 && run.width > 0.0 {
                    node_line.entry(run.node_id).or_insert(li);
                }
            }
        }
        line_anchor = Vec::with_capacity(inline_ctx.lines.len());
        for line in &inline_ctx.lines {
            // 行内 DOM 首个原子作该行锚。
            let anchor = ib_indices.iter().find_map(|idx| {
                let child = &root.children[*idx];
                let child_node_id = child.node_id?;
                let run = line
                    .runs
                    .iter()
                    .find(|r| r.node_id == child_node_id && r.font_size == 0.0 && r.width > 0.0)?;
                let mut anchor = child.y - (run.y + line.y);
                // R5252（CSS2 §8.3.1 + §9.2.1.1）：块→匿名行盒边界的 collapse gap 修正。
                // taffy 把提升的原子 inline 当块级兄弟伪堆叠——锚原子的 margin-top 与
                // 前驱块级兄弟的 margin-bottom 参与块级 collapse（取 max）；真语义是
                // prev mb 与匿名块 mt=0 collapse 出段间隙，原子 margin-top 再在行盒内
                // 独立生效（inline 级盒 margin 不 collapse，§8.3.1）。锚 = taffy 位 −
                // frag 沿用伪堆叠位，吞掉 min(prev_mb, mt_a) 段间隙（margin-collapse-
                // 121/123 REF 页 p mb 1em + inline-table mt 1em 整栈上移 16px 实证）。
                // 仅锚原子**流内直接紧跟**块级兄弟（段首行）时补 min(prev_mb, mt_a)
                // ——匿名段内换行的后继行锚仍走 taffy 伪堆叠位（R5215 谱系不触）。
                // kill-switch `ZW_R5252_ANCHOR_GAP=0` 回退。
                if anchor_gap_fix_on()
                    && let Some((prev_mb, mt_a)) = preceding_block_margin_pair(root, styles, *idx)
                {
                    anchor += prev_mb.min(mt_a);
                }
                Some(anchor)
            });
            line_anchor.push(anchor.unwrap_or(0.0));
        }
    }
    // 旧口径（R5011）：首行偏移作用于全容器——kill-switch 回退路径保留。
    let block_offset_y = line_anchor.first().copied().unwrap_or(0.0);

    for idx in &ib_indices {
        let child = &mut root.children[*idx];
        let Some(child_node_id) = child.node_id else {
            continue;
        };

        // 查找匹配的 fragment（node_id 一致，font_size==0 表示 inline-block）
        if let Some(fragment) = fragments
            .iter()
            .find(|f| f.node_id == child_node_id && f.font_size == 0.0 && f.width > 0.0)
        {
            child.x = fragment.x;
            child.y = if r5215_per_line_anchor && anchor_path {
                let li = node_line.get(&child_node_id).copied().unwrap_or(0);
                fragment.y + line_anchor.get(li).copied().unwrap_or(0.0)
            } else {
                fragment.y + block_offset_y
            };
        }
    }
}

/// R5252 锚定 collapse gap 修正开关（OnceLock 单读，稳定策略开关不进逐节点热路径）。
fn anchor_gap_fix_on() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| std::env::var("ZW_R5252_ANCHOR_GAP").as_deref() != Ok("0"))
}

/// R5252：`root.children[idx]` 的原子盒在流内是否直接紧跟块级兄弟；是则返回
/// `(前驱块级兄弟 margin_bottom, 锚原子 margin_top)`。
///
/// 「直接紧跟」按 in-flow 判定——abspos/fixed/float 子脱离正常流（CSS2 §9.3.1，
/// 不阻断匿名块段），回溯时跳过；首个 in-flow 前驱非块级 display（原子/inline
/// 载体）即同段前行，无段边界 gap（R5215 匿名段内换行谱系，须回 None）。
/// 块级 display 判据与 `has_real_block_element_child` 同款（display 基准，
/// inline-table 盒包装的 block 旗标不可靠）。
fn preceding_block_margin_pair(
    root: &LayoutBox,
    styles: &HashMap<NodeId, ComputedStyle>,
    idx: usize,
) -> Option<(f32, f32)> {
    let mt_a = root.children[idx].margin_top;
    for child in root.children[..idx].iter().rev() {
        if child.is_absolute || child.is_fixed || !matches!(child.float, FloatValue::None) {
            continue;
        }
        let id = child.node_id?;
        let s = styles.get(&id)?;
        return if matches!(
            s.display,
            DisplayValue::Block
                | DisplayValue::FlowRoot
                | DisplayValue::ListItem
                | DisplayValue::Table
                | DisplayValue::Flex
                | DisplayValue::Grid
        ) {
            Some((child.margin_bottom, mt_a))
        } else {
            None
        };
    }
    None
}

/// 后处理：对 flex/grid 容器的子元素按 CSS `order` 属性排序。
///
/// CSS Flexbox §5.4: flex item 可以通过 `order` 属性改变视觉顺序。
/// taffy 0.7 不支持 CSS `order`，因此在后处理中对 flex/grid 容器的
/// 直接子元素按 `css_order` 字段排序。order 值小的排在前面。
/// order 相同时保持原始 DOM 顺序（使用原始索引作为稳定排序键）。
pub(super) fn sort_children_by_css_order(root: &mut LayoutBox, styles: &HashMap<NodeId, ComputedStyle>) {
    // 先递归处理子元素
    for child in &mut root.children {
        sort_children_by_css_order(child, styles);
    }

    // 仅对 flex 或 grid 容器排序
    let is_flex_or_grid = root.node_id.and_then(|id| styles.get(&id)).is_some_and(|s| {
        matches!(
            s.display,
            zero_style_system::property::types::DisplayValue::Flex
                | zero_style_system::property::types::DisplayValue::InlineFlex
                | zero_style_system::property::types::DisplayValue::Grid
                | zero_style_system::property::types::DisplayValue::InlineGrid
        )
    });

    if !is_flex_or_grid {
        return;
    }

    // 检查是否有任何 in-flow 子元素的 order 不为 0
    // （abspos 不受 `order` 重排，见 tree.rs 同源注释，不应触发排序）
    let has_non_zero_order = root.children.iter().any(|c| !c.is_absolute && c.css_order != 0);
    if !has_non_zero_order {
        return;
    }

    // 稳定排序：按 css_order 升序，order 相同时保持原始 DOM 顺序
    // 使用索引作为稳定排序键。abspos（is_absolute）强制 order=0 → stable sort
    // 保持其 DOM 相对顺序（CSS Flexbox §8.1：`order` 不重排 abspos，flexbox-paint-ordering-003）
    let mut indexed: Vec<(usize, i32)> = root
        .children
        .iter()
        .enumerate()
        .map(|(i, c)| (i, if c.is_absolute { 0 } else { c.css_order }))
        .collect();
    indexed.sort_by_key(|&(idx, order)| (order, idx as i32));

    // 按排序后的顺序重新排列子元素
    let sorted_indices: Vec<usize> = indexed.iter().map(|&(i, _)| i).collect();
    let original = std::mem::take(&mut root.children);
    root.children = sorted_indices.iter().map(|&i| original[i].clone()).collect();
}

/// 2. 查找 abs-pos 元素在文本流中的位置
/// 3. 仅当 taffy 给出的位置明显偏离 IFC 位置时才修正
pub(super) fn fix_vertical_mode_abs_pos(root: &mut LayoutBox, doc: &Document, styles: &HashMap<NodeId, ComputedStyle>) {
    // 先递归处理子元素
    for child in &mut root.children {
        fix_vertical_mode_abs_pos(child, doc, styles);
    }

    // 仅处理垂直书写模式的容器
    if !root.writing_mode.is_vertical_block_flow() {
        return;
    }

    // 查找有 OOF 子元素的容器（R6941：fixed 纳入——fixed-only 容器的块级 OOF
    // 静态位臂在下方；abs-only 门会把该域整体拦在 IFC 之前）。
    let has_oof_children = root.children.iter().any(|c| c.is_absolute || c.is_fixed);
    if !has_oof_children {
        return;
    }

    let Some(container_node_id) = root.node_id else {
        return;
    };

    // 仅处理作为 abs-pos 子元素 containing block 的容器。
    // CSS 2.1 §10.1：containing block 是最近的 position != static 的祖先。
    // 非 containing block 的祖先不应干预 abs-pos 元素的静态位置计算（IFC 臂
    // 坐标系=CB content box）——唯一例外：flex 容器（R6916，css-flexbox-1
    // §4.1 唯一 item 静态位是 flex 语义、与 CB 归属无关，012 形 grid 包裹）。
    let container_is_flex = styles
        .get(&container_node_id)
        .is_some_and(|s| matches!(s.display, DisplayValue::Flex | DisplayValue::InlineFlex));
    let is_containing_block = styles
        .get(&container_node_id)
        .is_some_and(|s| !matches!(s.position, PositionValue::Static));
    if !is_containing_block {
        if !container_is_flex {
            return;
        }
        // R6916（css-flexbox-1 §4.1）：非 CB 垂直 flex 容器（CB=更外层 positioned
        // 祖先，语料 position-absolute-012 形）的全 auto inset abspos 子仍按
        // 「唯一 flex item」合成静态位，坐标相对本容器 content box（树父帧累计
        // 到 CB 即含 flex 偏移，paint/offset 链自洽）。非 auto inset 子不接管
        //（taffy inset 方程对真 CB 解）。
        let Some(cs) = styles.get(&container_node_id) else {
            return;
        };
        let (cw, ch) = (root.content_width, root.content_height);
        let block_rl = root.writing_mode.is_block_flow_rl();
        for child in &mut root.children {
            if !child.is_absolute {
                continue;
            }
            let Some(child_node_id) = child.node_id else {
                continue;
            };
            let child_style = styles.get(&child_node_id);
            if let Some((x, y)) = vertical_flex_sole_item_static_pos(cw, ch, block_rl, child, cs, child_style) {
                // 坐标帧（CSS2 §10.1.4/§10.3.7）：helper 产值为容器 **content box**
                // 相对；R1398/R5378 在后（engine.rs 1646→1662）统一剥容器 border
                // 得 padding-frame 终值，故此处预加 border 补偿剥除量。
                child.x = x + root.border_left;
                child.y = y + root.border_top;
            }
        }
        return;
    }

    // 运行 IFC（垂直模式）获取所有片段坐标
    let is_vertical = true;
    let is_vertical_rtl = root.writing_mode.is_block_flow_rl();
    // 轴交换后：content_width = 视觉高度（行内方向），content_height = 视觉宽度（块方向）
    // IFC 的"行宽"是行内方向的可用尺寸 = 视觉高度 = content_width
    let container_width = root.content_width;
    if container_width <= 0.0 {
        return;
    }
    let container_text_align = resolve_text_align(styles.get(&container_node_id));
    let mut inline_ctx = crate::inline::InlineFormattingContext::new(container_width)
        .with_vertical(is_vertical)
        .with_vertical_rtl(is_vertical_rtl)
        .with_text_align(container_text_align);
    inline_ctx.layout(doc, container_node_id, styles);

    // 存储 IFC 片段中各文本节点的 font_size，供 paint 系统计算基线偏移
    store_font_sizes_from_ifc(&inline_ctx, root, doc, styles);

    // 将 IFC 片段坐标应用到 abs-pos 子元素
    let fragments = inline_ctx.all_fragments();
    for child in &mut root.children {
        if !child.is_absolute {
            continue;
        }
        let Some(child_node_id) = child.node_id else {
            continue;
        };

        // R6915/R6916（css-flexbox-1 §4.1 abspos items）：垂直书写模式 flex 容器的
        // 全 auto inset abspos 子静态位按「唯一 flex item」合成——轴映射/翻转/
        // margin 规则见 vertical_flex_sole_item_static_pos（R6916 起非 CB flex
        // 容器同臂接管，分流见上方 CB 门）。non-auto inset 与非 flex 容器走既有臂。
        let child_style = styles.get(&child_node_id);
        if container_is_flex
            && let Some(cs) = styles.get(&container_node_id)
            && let Some((x, y)) = vertical_flex_sole_item_static_pos(
                container_width,
                root.content_height,
                is_vertical_rtl,
                child,
                cs,
                child_style,
            )
        {
            // 坐标帧补偿同上方非 CB 臂：预加容器 border，R1398 剥除后落在
            // padding-frame 终值（vertWM-001 border+padding 容器探针实证）。
            child.x = x + root.border_left;
            child.y = y + root.border_top;
            continue;
        }

        // 查找匹配的 fragment（node_id 一致）
        let fragment_opt = fragments.iter().find(|f| f.node_id == child_node_id);
        // R4430 Fix C：**空白** abs-pos 子（无内容 fragment）的静态位合成 = **IFC 尾游标**
        //（CSS2 §10.3.7 静态位 ≈ 假想盒流位：紧随前驱 inline 内容续排——同列 x、末片段
        // inline 终点 y；abs-pos-non-replaced-vrl-066..194 簇 8 案：`<span></span>` 零
        // fragment → R1550/branch-1 无静态位可用，盒滞留 taffy 原点/静态 y=0）。
        // 容器无任何 inline 片段时维持 no-op（taffy 原点即空容器静态位）。
        let synth_pos = fragment_opt
            .map(|f| (f.x, f.y, f.y))
            .or_else(|| fragments.last().map(|last| (last.x, last.y + last.height, last.y)));
        // R4430：vrl **over-constrained**（left/right/width 全非 auto/pct）——§7.1 交换
        // 映射（right↔top、left↔bottom）下 §10.6.4 忽略 'bottom' = 忽略 **CSS left**
        //（chromium 实测 vrl-218 x=CB_right−right−width；taffy 交换帧保留
        // taffy.top=CSS left，方向反）。x := cb_w − right − width − margin_right
        //（附加修正，不排斥下方 branch-1/R1550 的 y/height 逻辑）。
        // vlr 映射（left↔top、right↔bottom）忽略 right = taffy 现行为，无需臂。
        // rk503c7 刀⑦：臂提升出 found-fragment 门——OOF 子（span 带内容）不产父
        // IFC fragment，走 synth 路径（vrl-214 实证 x 滞留静态列 160，正确解 80）。
        if is_vertical_rtl
            && child_style.is_some_and(|s| {
                !matches!(s.left, zero_css_parser::values::LengthValue::Auto)
                    && !matches!(s.right, zero_css_parser::values::LengthValue::Auto)
                    && !matches!(s.width, zero_css_parser::values::LengthValue::Auto)
                    && !matches!(s.width, zero_css_parser::values::LengthValue::Percentage(_))
            })
            && let Some(right_px) = child_style.and_then(|s| resolve_postprocess_real_length(&s.right, s))
        {
            let x = (container_width - right_px - child.width - child.margin_right).max(0.0);
            if (child.x - x).abs() > 0.01 {
                child.x = x;
            }
        }

        if let Some(fragment) = fragment_opt {
            let style = styles.get(&child_node_id);
            let all_inset_auto = style.is_some_and(|s| {
                matches!(s.top, zero_css_parser::values::LengthValue::Auto)
                    && matches!(s.bottom, zero_css_parser::values::LengthValue::Auto)
            });

            if all_inset_auto {
                // IFC 提供的静态位置比 taffy 的水平模型更准确。
                // 轴分工（R4425）：all_inset_auto 只保证 **top/bottom 均 auto**——
                //   - 物理 y = inline 轴：top/bottom auto → 静态位置是正确解，覆盖；
                //   - 物理 x = block 轴：仅 left/right **也**均 auto 时才用静态位置。
                //     任一 non-auto 时 taffy 的 inset 方程解（§7.1 交换后 taffy.top/bottom
                //     承载 CSS left/right）已是正确物理位，覆盖会把它打回静态列
                //     （vlr-155/163/203/211/219/227 簇：right:1em 被静态列 80 覆盖，
                //     正确解 160；R4425 探针实证 after-extract x=160 → 本 pass 改 80）。
                let dy = (child.y - fragment.y).abs();
                if dy > 0.01 {
                    child.y = fragment.y;
                }
                let left_right_auto = style.is_some_and(|s| {
                    matches!(s.left, zero_css_parser::values::LengthValue::Auto)
                        && matches!(s.right, zero_css_parser::values::LengthValue::Auto)
                });
                if left_right_auto {
                    let dx = (child.x - fragment.x).abs();
                    if dx > 0.01 {
                        child.x = fragment.x;
                    }
                }

                // CSS §10.3.7 + writing-modes §7.1：vertical-rl 下 abspos 的物理
                // height（= inline 轴跨度）在 height:auto 时应 shrink-to-fit 到内容
                // inline 跨度，而非填满 CB cross-axis。仅当 style.height 为 auto 时收缩。
                let height_auto = style.is_some_and(|s| matches!(s.height, zero_css_parser::values::LengthValue::Auto));
                if height_auto {
                    let content_h = fragment.width.max(fragment.font_size);
                    if (child.height - content_h).abs() > 0.01 && content_h > 0.0 {
                        child.height = content_h;
                        child.content_height = child.content_height.min(content_h).max(0.0);
                    }
                }

                // CSS §10.3.7 + writing-modes §7.1：direction:rtl 下 abspos 静态位置镜像。
                // container_width 在垂直模式 = CB 视觉高度（inline 可用尺寸）。
                // R5504（R5503 交互修正）：上方 IFC 尾镜像臂（para_base_rtl，R5503）已把
                // fragment 坐标烘成**视觉位**——flow 共享起点（run 与假想盒同 inline-start）
                // 经 y'=c−y−h 镜像后共享**视觉终点**，盒视觉起点 = fragment 视觉终点 −
                // 盒高（c 无关、逐列成立）。旧 flow 坐标镜像式在此会二次翻转
                //（R334 回归测试 164≠40 实证）；kill-switch（ZW_PARA_BIDI_BOX_LEVEL=0）
                // 下 para_base_rtl 恒 false，走原 flow 式回旧世界。
                let cb_direction_rtl = styles
                    .get(&container_node_id)
                    .is_some_and(|s| matches!(s.direction, zero_style_system::property::types::DirectionValue::Rtl));
                if cb_direction_rtl && inline_ctx.para_base_rtl {
                    child.y = (fragment.y + fragment.height - child.height).max(0.0);
                } else if cb_direction_rtl {
                    child.y = (container_width - child.y - child.height).max(0.0);
                }

                // R1548：font metrics 存子盒（供其 paint IFC）。
                store_abspos_child_font_metrics(child, doc, styles, child_node_id, fragment);
            } else {
                // R1550：非全 inset auto 但 left/right 均 auto（block 轴静态定位）的 abspos 子盒
                // ——典型为 top 非 auto（如 vrl-038 top:1em）+ left/right auto。此类盒：
                //   - inline 轴（物理 y）由 taffy 按 top/bottom 正确解析（top:1em → CB.y+1em），
                //     **不覆盖**；
                //   - block 轴（物理 x）须取 IFC 静态位置（旧 gated 在 all_inset_auto 内致 taffy
                //     给 CB 左缘 8 而非静态 168）；
                //   - inline-extent（物理 height）须 shrink-to-fit（旧致填满 CB 320 而非内容 80）；
                //   - font metrics 须存（R1549 gate 据此放开自身绘制）。
                // writing-modes §7.1 + §10.3.7 轴交换：vertical 下物理 left/right = block 轴。
                let left_right_auto = style.is_some_and(|s| {
                    matches!(s.left, zero_css_parser::values::LengthValue::Auto)
                        && matches!(s.right, zero_css_parser::values::LengthValue::Auto)
                });
                if left_right_auto {
                    let dx = (child.x - fragment.x).abs();
                    if dx > 0.01 {
                        child.x = fragment.x;
                    }
                    let height_auto =
                        style.is_some_and(|s| matches!(s.height, zero_css_parser::values::LengthValue::Auto));
                    if height_auto {
                        let content_h = fragment.width.max(fragment.font_size);
                        if (child.height - content_h).abs() > 0.01 && content_h > 0.0 {
                            child.height = content_h;
                            child.content_height = child.content_height.min(content_h).max(0.0);
                        }
                    }
                    store_abspos_child_font_metrics(child, doc, styles, child_node_id, fragment);
                }
            }
        } else if let Some((sx, sy, sy_start)) = synth_pos {
            // R4430 Fix C：合成静态位按 R4425 轴分工镜像应用（无 fragment → 无内容
            // 测量源，height shrink 用下方刀⑦子树自建 IFC 补齐；font-metrics 存储
            // 仍不适用，维持 taffy 解）。
            let style = styles.get(&child_node_id);
            let all_inset_auto = style.is_some_and(|s| {
                matches!(s.top, zero_css_parser::values::LengthValue::Auto)
                    && matches!(s.bottom, zero_css_parser::values::LengthValue::Auto)
            });
            let left_right_auto = style.is_some_and(|s| {
                matches!(s.left, zero_css_parser::values::LengthValue::Auto)
                    && matches!(s.right, zero_css_parser::values::LengthValue::Auto)
            });
            if all_inset_auto {
                // 物理 y（inline 轴）：top/bottom auto → 静态位覆盖。
                if (child.y - sy).abs() > 0.01 {
                    child.y = sy;
                }
                // rk503c7 刀⑦（CSS2 §10.3.7 + writing-modes-3 §7.1 交换帧）：OOF 子带
                // inline 内容但父 IFC 无其 fragment → height:auto 时按内容 shrink。
                // 收缩后下方 R5504 镜像式 sy_start − h 即正确视觉起点（vrl-008：
                // 160−80=80；未收缩 h=满槽 320 → 镜像塌 0）；ltr 域 y=sy 与 h 无关
                //（vrl-214 族由本收缩补 height based on content）。
                shrink_synth_abspos_inline_extent(child, doc, styles, child_node_id, container_width);
                // direction:rtl CB 的 inline 静态位镜像（与 found-fragment 路径同式：
                // rtl 在 vertical 模式反转 inline 基方向 → y 取镜像）。
                // R5504：para_base_rtl（R5503 尾镜像臂）激活时 fragment 坐标已是**视觉
                // 位**。空盒假想流位 = 前文流**终点** p（非 found 臂的共享流起点）——
                // 末片段流终点 b = c − 视觉起点 sy_start，故镜像视觉起点 = c − p − h
                // = sy_start − h（c 无关）。旧 flow 式（c − sy − h）把视觉终点当流
                // 坐标；本例末片段镜像对称（flow=视觉=[120..200]）使两式偶合，一般
                // 几何下不对称即二次翻转。kill-switch 下走原 flow 式。
                let cb_direction_rtl = styles
                    .get(&container_node_id)
                    .is_some_and(|s| matches!(s.direction, zero_style_system::property::types::DirectionValue::Rtl));
                if cb_direction_rtl && inline_ctx.para_base_rtl {
                    child.y = (sy_start - child.height).max(0.0);
                } else if cb_direction_rtl {
                    child.y = (container_width - child.y - child.height).max(0.0);
                }
                // 物理 x（block 轴）：仅 left/right 均 auto（R4425 轴分工）。
                if left_right_auto && (child.x - sx).abs() > 0.01 {
                    child.x = sx;
                }
            } else if left_right_auto {
                // R1550 同型：top/bottom 非 auto（taffy inset 解已定位 y），block 轴取静态列。
                if (child.x - sx).abs() > 0.01 {
                    child.x = sx;
                }
                // 刀⑦同款 shrink（found-fragment R1550 臂的 synth 孪生——vrl-044
                // top:1em + height:auto 簇：taffy 解 y 正确，物理 h 滞留 taffy 满槽）。
                shrink_synth_abspos_inline_extent(child, doc, styles, child_node_id, container_width);
            }
        }
    }

    // R6941（CSS2 §10.3.7 × css-display-3 §2.7 块化）：**块级 OOF fixed 子**的垂直
    // 静态位＝块流假想位。上方 abs 臂（R4430 尾游标合成）是「行内假想盒续排」语义
    //（y=末片段 inline 终点、x=同列）——对块化后的块级子是错轴混用（探针：v-lr
    // outer 内 YY 列宽 20，块级 fixed 子静态位应 (20,0)=参照臂流位，尾游标给
    // (0,40)、taffy 原点给 (0,0)）。k383⑭ 后 fixed 块级 OOF 的静态位全域留白
    //（本 pass 门 is_absolute-only、R4017 abs-only、R5166 锚 inline-level-only 三重
    // 排除），static-position 域 −5 回归根因。公式镜像 R4017（轴换，引擎竖排块推进
    // =+x 与参照臂同帧）：块轴（物理 x）＝前驱 in-flow 块级兄弟 margin-box 边
    //（max(前驱 margin 端, 自 margin 起) 折叠同 R4017），无前驱块级兄弟时＝容器
    // IFC 块游标（片段块边最大值，found-fragment 臂同帧）；inline 轴（物理 y）＝
    // inline 起点（首片段 y，参照臂实证）。abs 维持既有行内语义臂不动（R4430 簇在册）。
    // margin 非零不介入（R4017 同门轴换：taffy absolute 对 static margin 另有
    // 处理链）；direction:rtl CB 的 inline 镜像域不触（FIXME 有驱动案再收）。
    // kill-switch `ZW_VM_FIXED_STF=0`。
    if std::env::var("ZW_VM_FIXED_STF").as_deref() == Ok("0") {
        return;
    }
    use zero_css_parser::values::LengthValue as Lv;
    let mut fixes: Vec<(usize, f32, f32)> = Vec::new();
    for (idx, child) in root.children.iter().enumerate() {
        if !child.is_fixed || child.oof_static_mapped {
            continue;
        }
        let Some(style) = child.node_id.and_then(|id| styles.get(&id)) else {
            continue;
        };
        // 全 4 inset auto＝双轴静态位域（任一 explicit inset 交 taffy/viewport 通道，
        // R4425 轴分工同口径）。仅块级（§10.3.7 假想块盒域，⑭ 块化后 fixed 恒块级，
        // 显式判同 R5227）。
        if !child.is_block_level {
            continue;
        }
        if !matches!(style.top, Lv::Auto)
            || !matches!(style.bottom, Lv::Auto)
            || !matches!(style.left, Lv::Auto)
            || !matches!(style.right, Lv::Auto)
        {
            continue;
        }
        // margin 门（R4017 同门轴换）：x 写块轴（margin_left 起）、y 写 inline 轴
        //（margin_top 起），任一非零不介入。
        let my_ml = resolve_postprocess_real_length(&style.margin_left, style).unwrap_or(0.0);
        let my_mt = resolve_postprocess_real_length(&style.margin_top, style).unwrap_or(0.0);
        if my_ml.abs() > 0.5 || my_mt.abs() > 0.5 {
            continue;
        }
        // direction:rtl CB 域不触（行内镜像语义属上方臂，块流镜像 FIXME）。
        let cb_direction_rtl = styles
            .get(&container_node_id)
            .is_some_and(|s| matches!(s.direction, zero_style_system::property::types::DirectionValue::Rtl));
        if cb_direction_rtl {
            continue;
        }
        // 容器无任何 inline 片段时维持 no-op（taffy 原点即空容器静态位，R4430 同门）。
        let Some(first) = fragments.first() else {
            continue;
        };
        // DOM 序在流前驱门（R5227 同款）：无在流前驱的 fixed 子静态位＝块流原点
        //（taffy 已是），IFC 块游标会把它误推到前驱文本之后。
        let Some(container_id) = root.node_id else {
            continue;
        };
        let Some(fixed_id) = child.node_id else {
            continue;
        };
        let has_in_flow_pred = doc
            .child_nodes(container_id)
            .iter()
            .take_while(|&&sib| sib != fixed_id)
            .any(|&sib| match doc.get(sib).map(|n| &n.kind) {
                Some(zero_dom::NodeKind::Text(t)) => crate::inline::has_preserved_content(&t.content),
                Some(zero_dom::NodeKind::Element(_)) => styles.get(&sib).is_some_and(|s| {
                    !matches!(
                        s.display,
                        zero_css_parser::values::DisplayValue::None | zero_css_parser::values::DisplayValue::Contents
                    ) && !crate::inline_block_split::is_out_of_flow(s)
                }),
                _ => false,
            });
        if !has_in_flow_pred {
            continue;
        }
        // 块轴 x：前驱 in-flow 块级兄弟 margin-box 边（本容器坐标帧，与 R4017 同基）；
        // 无前驱块级兄弟 → IFC 块游标（片段块边最大值——与 found-fragment 臂同帧，
        // 免 padding 帧推猜；YY 单列 20 实证）。
        let x = root
            .children
            .iter()
            .take(idx)
            .rev()
            .find(|c| c.is_block_level && !c.is_absolute && !c.is_fixed)
            .map(|prev| {
                let prev_mr = prev
                    .node_id
                    .and_then(|id| styles.get(&id))
                    .and_then(|s| resolve_postprocess_real_length(&s.margin_right, s))
                    .unwrap_or(0.0);
                prev.x + prev.width + prev_mr.max(my_ml)
            })
            .unwrap_or_else(|| fragments.iter().map(|f| f.x + f.width).fold(f32::MIN, f32::max));
        fixes.push((idx, x, first.y));
    }
    for (idx, x, y) in fixes {
        let child = &mut root.children[idx];
        if (child.x - x).abs() > 0.01 {
            child.x = x;
        }
        if (child.y - y).abs() > 0.01 {
            child.y = y;
        }
    }
}
/// R6915/R6916（css-flexbox-1 §4.1 abspos items）：垂直书写模式 **flex** 容器的
/// 全 auto inset abspos 子静态位 = 按「唯一 flex item」求位——justify-content
/// 感知主轴、align-items 感知交叉轴。taffy 交换帧（水平=行内）的 abspos 臂只认
/// taffy Direction（R3931 按 CSS direction 映射，块方向 rl/lr 未编码——k341
/// 注释挂账），静态位恒失真（探针 r6914：C1/C2 x=0、C3 y=70＝交换帧容器宽
/// 误作垂直尺寸）；in-flow 子由垂直块流 restack 通道按块方向重排，abspos 子
/// 不走 restack——此处按 css-writing-modes-3 §2 轴映射物理合成：
/// - CSS row：主轴=行内轴（物理垂直；direction:rtl 反转为底→顶）
/// - CSS column：主轴=块轴（物理水平；vertical-rl 右→左 / vertical-lr 左→右）
/// - justify flex-start=主轴正向起点（row-reverse/column-reverse 对调）；
///   space-between/around/evenly 单项 ≡ flex-start（§4.1 唯一 item）
/// - align flex-start=交叉正向起点（row 交叉=块轴、column 交叉=行内轴）；
///   wrap-reverse 交叉轴翻转（cross-start/cross-end 对调）
/// - stretch/normal 静态位按 flex-start；baseline 回退 start（基线共享未建模）
/// - 静态位 auto margin = 0（CSS2 §10.3.7）
///
/// 坐标语义=相对容器 content box（本 pass 既有约定）；与 R4425 IFC 通道正交：
/// 仅 flex 容器父 + 全 inset auto 接管，non-auto inset 与非 flex 容器走既有臂。
/// 返回 None=不接管（容器空 content_width≤0 或子任一 inset 非 auto）。
fn vertical_flex_sole_item_static_pos(
    container_content_width: f32,
    container_content_height: f32,
    block_rl: bool,
    child: &LayoutBox,
    container_style: &ComputedStyle,
    child_style: Option<&ComputedStyle>,
) -> Option<(f32, f32)> {
    if container_content_width <= 0.0 {
        return None;
    }
    let child_insets_all_auto = child_style.is_some_and(|s| {
        matches!(s.top, LengthValue::Auto)
            && matches!(s.bottom, LengthValue::Auto)
            && matches!(s.left, LengthValue::Auto)
            && matches!(s.right, LengthValue::Auto)
    });
    if !child_insets_all_auto {
        return None;
    }
    // 静态位下 auto margin 记 0；非 auto 用 extract 还原后的视觉槽值。
    let mval = |auto: bool, cur: f32| if auto { 0.0 } else { cur };
    let (ml, mr, mt, mb) = (
        mval(
            child_style.is_some_and(|s| matches!(s.margin_left, LengthValue::Auto)),
            child.margin_left,
        ),
        mval(
            child_style.is_some_and(|s| matches!(s.margin_right, LengthValue::Auto)),
            child.margin_right,
        ),
        mval(
            child_style.is_some_and(|s| matches!(s.margin_top, LengthValue::Auto)),
            child.margin_top,
        ),
        mval(
            child_style.is_some_and(|s| matches!(s.margin_bottom, LengthValue::Auto)),
            child.margin_bottom,
        ),
    );
    let cw = container_content_width.max(0.0);
    let ch = container_content_height.max(0.0);
    let (w, h) = (child.width, child.height);
    // 主轴/交叉正向物理边（R6915 轴映射）。
    // Edge::Top/Bottom/Left/Right = 主轴或交叉起点落的物理边。
    #[derive(PartialEq, Clone, Copy)]
    enum Edge {
        Top,
        Bottom,
        Left,
        Right,
    }
    let inline_ltr = !matches!(
        container_style.direction,
        zero_style_system::property::types::DirectionValue::Rtl
    );
    let main_reversed = matches!(
        container_style.flex_direction,
        FlexDirectionValue::RowReverse | FlexDirectionValue::ColumnReverse
    );
    let main_is_vertical = matches!(
        container_style.flex_direction,
        FlexDirectionValue::Row | FlexDirectionValue::RowReverse
    );
    // 正向主轴起点：row=行内轴起点（ltr 顶 / rtl 底）；column=块轴起点
    //（vertical-rl 右 / vertical-lr 左）。
    let (main_fwd, main_bwd) = if main_is_vertical {
        if inline_ltr {
            (Edge::Top, Edge::Bottom)
        } else {
            (Edge::Bottom, Edge::Top)
        }
    } else if block_rl {
        (Edge::Right, Edge::Left)
    } else {
        (Edge::Left, Edge::Right)
    };
    let (main_start, main_end) = if main_reversed {
        (main_bwd, main_fwd)
    } else {
        (main_fwd, main_bwd)
    };
    // 正向交叉起点：row 交叉=块轴（rl 右 / lr 左）；column 交叉=行内轴
    //（ltr 顶 / rtl 底）。wrap-reverse 翻转交叉轴（css-flexbox-1 §2/§4.1：
    // cross-start/cross-end 对调，语料 013 wrap-reverse 带实证——翻转后
    // flex-start 锚物理交叉终点，语料全 288 vertical cell 模型核对）。
    let (mut cross_fwd, mut cross_bwd) = if main_is_vertical {
        if block_rl {
            (Edge::Right, Edge::Left)
        } else {
            (Edge::Left, Edge::Right)
        }
    } else if inline_ltr {
        (Edge::Top, Edge::Bottom)
    } else {
        (Edge::Bottom, Edge::Top)
    };
    // css-align-3 §5.3/§3.4：start/end/baseline（交叉轴）与 self-start/self-end
    // 为 flow/item-relative——**不随 wrap-reverse 翻边**（R6918 水平域语料
    // align-self-002/006 实证），故在 swap 前快照 flow 边。
    let (flow_cross_fwd, flow_cross_bwd) = (cross_fwd, cross_bwd);
    if matches!(
        container_style.flex_wrap,
        zero_css_parser::values::FlexWrapValue::WrapReverse
    ) {
        std::mem::swap(&mut cross_fwd, &mut cross_bwd);
    }
    // css-flexbox-1 §9.2 单 item 收缩：space-between→flex-start（默认臂已覆盖）、
    // space-around/space-evenly→center（半空隙/等空隙居中，justify-content-vertWM
    // 语料实证 offset-y 3）。stretch 同 flex-start（默认臂）。
    let main_center = matches!(
        container_style.justify_content,
        AlignmentValue::Center | AlignmentValue::SafeCenter | AlignmentValue::SpaceAround | AlignmentValue::SpaceEvenly
    );
    let main_at_end = matches!(
        container_style.justify_content,
        AlignmentValue::FlexEnd | AlignmentValue::End | AlignmentValue::SafeEnd | AlignmentValue::SafeFlexEnd
    );
    // css-align-3 §5.3：justify `left`/`right` 物理对齐。垂直主轴（vWM row，
    // 主轴=行内垂直）按 flow start/end 回退（justify-content-vertWM-001 语料
    // left→顶/right→底）；水平主轴（vWM column，主轴=块轴水平）按物理左/右
    // 边（vertWM-002 语料 left→左/right→右，与块向 rl/lr 无关）。
    let main_physical = match container_style.justify_content {
        AlignmentValue::Left => Some(if main_is_vertical { main_start } else { Edge::Left }),
        AlignmentValue::Right => Some(if main_is_vertical { main_end } else { Edge::Right }),
        _ => None,
    };
    // css-flexbox-1 §4.1：静态位交叉轴取子 **align-self**（非 auto 覆盖容器
    // align-items；auto = 继承容器值）。last baseline 按 fallback self-end
    //（css-align-3 §5.3 不可行回退；语料 vertWM-001 实证 baseline→start、
    // last baseline→end）；`left`/`right` 块轴对齐语境 parser 不受理（回落
    // auto→容器值，与语料 left/right→start 一致）。
    let effective_align = child_style
        .map(|s| s.align_self.clone())
        .filter(|a| !matches!(a, AlignmentValue::Auto))
        .unwrap_or_else(|| container_style.align_items.clone());
    let align_center = matches!(effective_align, AlignmentValue::Center | AlignmentValue::SafeCenter);
    let align_at_end = matches!(
        effective_align,
        AlignmentValue::FlexEnd
            | AlignmentValue::End
            | AlignmentValue::SafeEnd
            | AlignmentValue::SafeFlexEnd
            | AlignmentValue::LastBaseline
    );
    // css-align-3 §3.4：self-start/self-end 按**子元素自身**书写模式/方向求边
    // ——轴对应（§3.4）：对齐轴与子块轴平行→子块轴起点边；与子行内轴平行→
    // 子行内轴起点边。行内基方向（css-writing-modes-3 §6.1）：水平 WM 由
    // `direction` 决定（ltr 左→右/rtl 右→左）；垂直 WM 行内基方向恒上→下，
    // `direction: rtl` 反转为下→上（vertWM-004 子 vlr+rtl self-start→底实证）。
    // 块轴方向：horizontal-tb 恒上→下；vertical-rl 右→左 / vertical-lr 左→右。
    let child_self_edges = child_style.map(|s| {
        use zero_style_system::property::types::{DirectionValue, WritingModeValue};
        let child_rtl = matches!(s.direction, DirectionValue::Rtl);
        let self_start = match s.writing_mode {
            WritingModeValue::HorizontalTb => {
                if main_is_vertical {
                    // 交叉轴水平（vWM row）=子行内轴：direction 定左右。
                    if child_rtl { Edge::Right } else { Edge::Left }
                } else {
                    // 交叉轴垂直（vWM column）=子块轴：htb 块向恒上→下。
                    Edge::Top
                }
            }
            WritingModeValue::VerticalRl | WritingModeValue::VerticalLr => {
                if main_is_vertical {
                    // 交叉轴水平=子块轴：vertical-rl 右→左 / vertical-lr 左→右。
                    if matches!(s.writing_mode, WritingModeValue::VerticalRl) {
                        Edge::Right
                    } else {
                        Edge::Left
                    }
                } else {
                    // 交叉轴垂直=子行内轴：direction: rtl 反转为下→上（§6.1）。
                    if child_rtl { Edge::Bottom } else { Edge::Top }
                }
            }
        };
        let self_end = match self_start {
            Edge::Left => Edge::Right,
            Edge::Right => Edge::Left,
            Edge::Top => Edge::Bottom,
            Edge::Bottom => Edge::Top,
        };
        (self_start, self_end)
    });
    let main_edge = if let Some(edge) = main_physical {
        Some(edge)
    } else if main_center {
        None
    } else if main_at_end {
        Some(main_end)
    } else {
        Some(main_start)
    };
    let cross_edge = if matches!(effective_align, AlignmentValue::SelfStart) {
        Some(child_self_edges.map_or(flow_cross_fwd, |(start, _)| start))
    } else if matches!(effective_align, AlignmentValue::SelfEnd) {
        Some(child_self_edges.map_or(flow_cross_bwd, |(_, end)| end))
    } else if align_center {
        None
    } else if matches!(
        effective_align,
        AlignmentValue::Start | AlignmentValue::SafeStart | AlignmentValue::Baseline
    ) {
        // flow-relative 起点（含 baseline 不可行回退 start，css-align-3 §5.3）。
        Some(flow_cross_fwd)
    } else if matches!(
        effective_align,
        AlignmentValue::End | AlignmentValue::SafeEnd | AlignmentValue::LastBaseline
    ) {
        // flow-relative 终点（last baseline 回退 self-end，css-align-3 §5.3）。
        Some(flow_cross_bwd)
    } else if align_at_end {
        // flex-end 族：flex-relative（wrap-reverse 翻边，R6916 语料实证）。
        Some(cross_bwd)
    } else {
        // flex-start/stretch/normal/auto：flex-relative 起点（post-swap）。
        Some(cross_fwd)
    };
    let (mut x, mut y) = (0.0_f32, 0.0_f32);
    // 位置按**物理边**求解：Left/Top 边=margin 起点侧；Right/Bottom 边=
    // span−margin 终点−尺寸；None=居中（space-* 主轴单项已在 main_edge
    // 归 flex-start，None 仅 center）。
    let place = |edge: Option<Edge>, cur: &mut f32, span: f32, m0: f32, m1: f32, size: f32| match edge {
        Some(Edge::Left) | Some(Edge::Top) => *cur = m0,
        Some(Edge::Right) | Some(Edge::Bottom) => *cur = span - m1 - size,
        None => *cur = (span - size - m0 - m1) / 2.0 + m0,
    };
    // 主轴：row=物理 y、column=物理 x；交叉互换。
    if main_is_vertical {
        place(main_edge, &mut y, ch, mt, mb, h);
        place(cross_edge, &mut x, cw, ml, mr, w);
    } else {
        place(main_edge, &mut x, cw, ml, mr, w);
        place(cross_edge, &mut y, ch, mt, mb, h);
    }
    Some((x, y))
}

/// R5223（CSS2 §10.3.7）：水平书写模式静态位（全 inset auto）abspos 子盒的绘制度量存储
/// ——R1548 垂直臂的度量半臂同构。abspos 盒在 Final Inline Pass 时尚未挂入 children
/// （后处理链附加），其内部 IFC 度量无处存储；且水平 IFC collect 期 OOF 子被跳过
///（collect_items skip_oof 臂，vertical 例外），垂直臂的「CB IFC 片段回查」在水平域
/// 无片段可用。本臂直接以子盒布局结果（abspos shrink-to-fit 已按真实 styles 定尺寸，
/// vertical-align-sub/super-001 dump 实证 h=111 w=408 = 96px 真值）+ 子自身 computed
/// style 合成度量，按子盒直接文本节点存入 maps：paint Path B（空 styles）借此拿到
/// 继承字号（案面 "Filler Text" 1in→16px 实证）；非空 text_node_font_sizes 同时使
/// painter abspos_self_paint（R1548/R1549 安全类）放开去重。仅全 inset auto：非 auto
/// inset 盒 taffy inset 解已定位不干预（R4425 轴分工同则）。kill-switch
/// `ZW_STATIC_ABSPOS_METRICS=0`。
static STATIC_ABSPOS_METRICS_DISABLED: OnceLock<bool> = OnceLock::new();

pub(super) fn fix_horizontal_static_abspos_metrics(
    root: &mut LayoutBox,
    doc: &Document,
    styles: &HashMap<NodeId, ComputedStyle>,
) {
    // R5108 教训：kill-switch 进程级单读，不做每盒 env::var（热路径 O(n) 次系统调用级读）。
    if *STATIC_ABSPOS_METRICS_DISABLED.get_or_init(|| std::env::var("ZW_STATIC_ABSPOS_METRICS").as_deref() == Ok("0")) {
        return;
    }
    fix_horizontal_static_abspos_metrics_inner(root, doc, styles);
}

fn fix_horizontal_static_abspos_metrics_inner(
    root: &mut LayoutBox,
    doc: &Document,
    styles: &HashMap<NodeId, ComputedStyle>,
) {
    // 先递归处理子元素（与垂直臂同构）
    for child in &mut root.children {
        fix_horizontal_static_abspos_metrics_inner(child, doc, styles);
    }

    // 垂直书写模式由 fix_vertical_mode_abs_pos 管（避免双跑同臂）
    if root.writing_mode.is_vertical_block_flow() {
        return;
    }

    for child in &mut root.children {
        if !child.is_absolute {
            continue;
        }
        let Some(child_node_id) = child.node_id else {
            continue;
        };
        let Some(cs) = styles.get(&child_node_id) else {
            continue;
        };
        // 全 inset auto = 静态位盒；任一 non-auto 时 taffy inset 解已定位，不干预
        if !matches!(cs.top, LengthValue::Auto)
            || !matches!(cs.right, LengthValue::Auto)
            || !matches!(cs.bottom, LengthValue::Auto)
            || !matches!(cs.left, LengthValue::Auto)
        {
            continue;
        }
        // 度量真值 = 子盒自身 computed style（font_size 计算值已绝对化）+ 布局盒高
        //（单行文本盒高 = 行盒高；多行时与垂直臂 fragment.height 同粒度）。
        let font_size = match &cs.font_size {
            LengthValue::Px(v) => *v as f32,
            other => zero_style_system::computed::resolve_length(other, 16.0, None, None) as f32,
        };
        let is_ahem = cs
            .font_family
            .iter()
            .any(|f| f.trim_matches('"').eq_ignore_ascii_case("Ahem"));
        let letter_spacing = match &cs.letter_spacing {
            zero_style_system::property::types::LengthValue::Px(v) => *v as f32,
            zero_style_system::property::types::LengthValue::Percentage(p) => font_size * (*p as f32 / 100.0),
            other => zero_style_system::computed::resolve_length(other, font_size as f64, None, None) as f32,
        };
        let word_spacing = match &cs.word_spacing {
            zero_style_system::property::types::LengthValue::Px(v) => *v as f32,
            zero_style_system::property::types::LengthValue::Percentage(p) => font_size * (*p as f32 / 100.0),
            other => zero_style_system::computed::resolve_length(other, font_size as f64, None, None) as f32,
        };
        for tn in doc.child_nodes(child_node_id) {
            if doc
                .get(tn)
                .is_some_and(|n| matches!(n.kind, zero_dom::NodeKind::Text(_)))
            {
                child.text_node_font_sizes.insert(tn, font_size);
                child.text_node_line_heights.insert(tn, child.height);
                child.text_node_is_ahem.insert(tn, is_ahem);
                child.text_node_letter_spacing.insert(tn, letter_spacing);
                child.text_node_word_spacing.insert(tn, word_spacing);
                child.text_node_font_families.insert(tn, cs.font_family.clone());
                child.text_node_font_size_adjust.insert(tn, cs.font_size_adjust.clone());
            }
        }
    }
}

/// rk503c7 刀⑦：synth 路径（父 IFC 无 OOF 子 fragment）的 height:auto 收缩——
/// CSS2 §10.3.7 + writing-modes-3 §7.1 交换帧下 layout 'width' 承载于物理 height，
/// 全/半 auto 域按内容 shrink-to-fit。对 OOF 子树自建竖排 IFC 测**行内 extent**：
/// Σ fragment.height = 逐片段 inline advance 累计（rtl 镜像只动 y 不动 height，
/// vrl-008 簇父 IFC 实证），cap 到可用 inline 尺寸（min(max-content, available)）。
/// 空 IFC（R4430 066..194 空 span 簇）与 extent 0 不收缩，既有行为不变。
/// 纯文本叶域（kids=0）；元素子 OOF 子树重排 FIXME 不触（R5456 同界）。
fn shrink_synth_abspos_inline_extent(
    child: &mut LayoutBox,
    doc: &Document,
    styles: &HashMap<NodeId, ComputedStyle>,
    child_node_id: NodeId,
    available_inline: f32,
) {
    if !child.children.is_empty() {
        return;
    }
    let height_auto = styles
        .get(&child_node_id)
        .is_some_and(|s| matches!(s.height, zero_css_parser::values::LengthValue::Auto));
    if !height_auto {
        return;
    }
    let mut child_ctx = crate::inline::InlineFormattingContext::new(available_inline)
        .with_vertical(true)
        .with_vertical_rtl(child.writing_mode.is_block_flow_rl());
    child_ctx.layout(doc, child_node_id, styles);
    let child_frags = child_ctx.all_fragments();
    if child_frags.is_empty() {
        return;
    }
    let content_h = child_frags.iter().map(|f| f.height).sum::<f32>().min(available_inline);
    if content_h > 0.0 && (child.height - content_h).abs() > 0.01 {
        child.height = content_h;
        child.content_height = child.content_height.min(content_h).max(0.0);
    }
}

/// R1548/R1550：把 CB IFC 已测量的 fragment font metrics（font_size / line-height=height /
/// is_ahem / letter_spacing）按 abspos 子盒的直接文本节点重新键化存入子盒；font_family 取
/// 子盒自身 computed style。供子盒 paint_text 重跑 IFC（Path B 空 styles）时使用，避免默认
/// 16px 渲染。供 R1549 paint-gate（`!text_node_font_sizes.is_empty()`）放开自身绘制。
fn store_abspos_child_font_metrics(
    child: &mut LayoutBox,
    doc: &Document,
    styles: &HashMap<NodeId, ComputedStyle>,
    child_node_id: NodeId,
    fragment: &crate::inline::TextFragment,
) {
    for tn in doc.child_nodes(child_node_id) {
        if doc
            .get(tn)
            .is_some_and(|n| matches!(n.kind, zero_dom::NodeKind::Text(_)))
        {
            child.text_node_font_sizes.insert(tn, fragment.font_size);
            // R4440：vertical 帧宽高转置——line_height 槽取 frag.width（列宽），同
            // inline_metric_storage 同款修正（否则 paint 列高=advance，列 x 负值出盒）。
            let line_height_metric = if child.writing_mode.is_vertical_block_flow() {
                fragment.width
            } else {
                fragment.height
            };
            child.text_node_line_heights.insert(tn, line_height_metric);
            child.text_node_is_ahem.insert(tn, fragment.is_ahem);
            child.text_node_letter_spacing.insert(tn, fragment.letter_spacing);
            if let Some(cs) = styles.get(&child_node_id) {
                let word_spacing = match &cs.word_spacing {
                    zero_style_system::property::types::LengthValue::Px(v) => *v as f32,
                    zero_style_system::property::types::LengthValue::Percentage(p) => {
                        fragment.font_size * (*p as f32 / 100.0)
                    }
                    other => {
                        zero_style_system::computed::resolve_length(other, fragment.font_size as f64, None, None) as f32
                    }
                };
                child.text_node_word_spacing.insert(tn, word_spacing);
                child.text_node_font_families.insert(tn, cs.font_family.clone());
                child.text_node_font_size_adjust.insert(tn, cs.font_size_adjust.clone());
            }
        }
    }
}

/// 已禁用：taffy 0.7 已在 layout.location 中包含 position:relative 的 inset 偏移，
/// 不需要额外后处理。保留此函数供参考和潜在的未来使用。
#[allow(dead_code)]
/// 对 inline-level position:relative 元素应用视觉偏移。
///
/// taffy 已在 layout.location 中包含 block-level 元素的 relative inset，
/// 因此只需处理 inline-level 元素（如 <img>、<span> 等由 inline layout 定位的元素）。
/// 对 block-level 元素跳过，避免双重偏移。
pub(super) fn apply_relative_offsets_inline(root: &mut LayoutBox, styles: &HashMap<NodeId, ComputedStyle>) {
    let is_rel = root.node_id.is_some_and(|id| {
        styles
            .get(&id)
            .is_some_and(|s| matches!(s.position, PositionValue::Relative))
    });

    if is_rel {
        // 仅对真正的 inline-level 元素应用偏移
        // block-level 元素的 relative offset 已由 taffy 处理
        // table 内部元素（row-group/row/cell 等）由 table 布局算法处理
        let style = root.node_id.and_then(|id| styles.get(&id));
        let is_inline_level =
            style.is_some_and(|s| matches!(s.display, DisplayValue::Inline | DisplayValue::InlineBlock));
        if is_inline_level {
            // R5054：display:inline-block 的 relative 偏移以本臂为唯一施加点——converter
            // 已对其 Relative 清空 taffy inset（converter 把 inline-block 映射 taffy
            // Block，taffy 施加 + 本臂再施加 = 双重计数，highlight-z-index-001 位移
            // 2×60px 实证）。display:inline 保持 taffy 口径：split inline（R109）族按
            // taffy 单次施加，本臂照旧跳过（inline-box-002 守卫不变）。
            //
            // R5225（css-position-3 §relative-positioning）：display:inline 非替换盒的
            // inset 同样由 taffy 单次施加（converter 保留 inset），本臂再施加 = 双重计数
            // （abspos-inline-008 实测 span 位移 2×−100px；文本形态由 compute_final
            // 存储版 IFC 重写 x 遮蔽）。替换元素（img 等）由 inline layout 定位、taffy
            // inset 不被消费，仍以本臂为唯一施加点（R5054 撤臂 32 案翻红同一机理）。
            let needs_arm_apply =
                root.is_replaced || style.is_some_and(|s| matches!(s.display, DisplayValue::InlineBlock));
            if needs_arm_apply && !root.is_r109_split {
                let (dx, dy) = resolve_relative_inset(root, styles);
                if dx != 0.0 || dy != 0.0 {
                    root.x += dx;
                    root.y += dy;
                }
            }
        }
    }
    for child in &mut root.children {
        apply_relative_offsets_inline(child, styles);
    }
}

/// Final Inline Layout Pass（Phase A）。
///
/// k300 face 指纹（bin 字节锚——`#[used]` 防 release DCE；电池链 gen 门 grep
/// 消费）。css-values-5 §8 calc-size height 槽 used 值：R5117 后处理对 k187
/// 槽承载形让位（双写竞态根除——`calc-size(any, 31% + 12px)` auto 容器
/// 15.72→12px 实证）。
#[used]
#[allow(dead_code)]
static K300_CALCSIZE_HGT_FACE: [u8; 26] = *b"ZW-K300-CALCSIZE-HGT-FACE0";

/// 后处理：修正 `calc(P% ± Npx)` 计算的尺寸。
///
/// taffy 不支持 calc 表达式。converter 将 `calc(100% - 6px)` 近似为 `Percent(1.0)`，
/// taffy 按百分比计算出正确的基准尺寸，但缺少 px 偏移量的修正。
/// 此函数遍历布局树，对使用了 calc 的 width/height 属性施加 px 偏移量修正。
pub(super) fn apply_calc_size_adjustments(root: &mut LayoutBox, styles: &HashMap<NodeId, ComputedStyle>) {
    apply_calc_size_adjustments_inner(root, styles, None, None, None);
}

/// R5117（css-values-4 §8.5 + CSS2 §10.5）：calc(P% ± Npx) 的百分比基准 = **包含块**
/// 的 content 尺寸（width ↔ 包含块 content 宽、height ↔ content 高）。旧实现以
/// `root.width`（盒子自身布局宽——taffy 已把百分比部分解析进去）为基 → 百分比被
/// **二次应用**（calc(50%-10px) 于 300 容器：taffy 150 → 0.5×150−10=65，应 140；
/// box-sizing-content-box-002 float 对、普通块同病）。abspos/fixed 子的包含块为
/// 最近 positioned 祖先（本 walk 不可见）→ 保持旧基（root.width）不变。
/// kill-switch `ZW_CALC_CB_BASE=0`（default-on，OnceLock 进程级单读——R5108 教训）。
fn apply_calc_size_adjustments_inner(
    root: &mut LayoutBox,
    styles: &HashMap<NodeId, ComputedStyle>,
    cb_width: Option<f32>,
    cb_height: Option<f32>,
    parent_flex_main: Option<bool>,
) {
    static CB_BASE_ON: OnceLock<bool> = OnceLock::new();
    let cb_base_on = *CB_BASE_ON.get_or_init(|| std::env::var("ZW_CALC_CB_BASE").as_deref() != Ok("0"));

    // k38452（css-flexbox-1 §9.7 target main size）：父盒为 flex 容器时，其主轴上的
    // 本 item used main size 归 flex 算法所有——calc(P%±Npx) 的宽度声明只进 flex
    // base size、不落 used 值，按包含块重解的 R5117 盖章臂对主轴 item 豁免
    // （flex-item-compressible：calc 宽 input 被盖章回 440/300，flex 收缩结果被覆没）。
    // 交叉轴 item（§9.4 交叉尺寸仍按 width/height 声明）与非 flex 子盒不受扰。
    // `parent_flex_main` = 父容器主轴槽（Some(true)＝主轴为物理高）。
    static FLEX_MAIN_SKIP_ON: OnceLock<bool> = OnceLock::new();
    let flex_main_skip =
        if *FLEX_MAIN_SKIP_ON.get_or_init(|| std::env::var("ZW_FLEX_MAIN_CALC_SKIP").as_deref() != Ok("0")) {
            parent_flex_main
        } else {
            None
        };

    // 本盒为 flex 容器时给子 item 传主轴槽（豁免判据取父盒样式）。
    let child_flex_main = root
        .node_id
        .as_ref()
        .and_then(|nid| styles.get(nid))
        .filter(|s| matches!(s.display, DisplayValue::Flex | DisplayValue::InlineFlex))
        .map(|s| {
            // 物理主轴槽：horizontal-tb row→宽、column→高；竖排经
            // apply_vertical_writing_mode 转置（CSS row→taffy column）→ row→高、column→宽。
            match s.writing_mode {
                WritingModeValue::HorizontalTb => matches!(
                    s.flex_direction,
                    FlexDirectionValue::Column | FlexDirectionValue::ColumnReverse
                ),
                WritingModeValue::VerticalRl | WritingModeValue::VerticalLr => matches!(
                    s.flex_direction,
                    FlexDirectionValue::Row | FlexDirectionValue::RowReverse
                ),
            }
        });

    for child in &mut root.children {
        // 子的包含块 = 本盒（content 尺寸）——除非脱流（abspos/fixed 的包含块为
        // positioned 祖先，本 walk 不可见 → 不传基准）。
        let child_cb_w = if child.is_absolute || child.is_fixed {
            None
        } else {
            Some(root.content_width)
        };
        let child_cb_h = if child.is_absolute || child.is_fixed {
            None
        } else {
            Some(root.content_height)
        };
        apply_calc_size_adjustments_inner(child, styles, child_cb_w, child_cb_h, child_flex_main);
    }

    let Some(node_id) = root.node_id else { return };
    let Some(style) = styles.get(&node_id) else { return };

    // k300（css-values-5 §8）：calc-size 槽承载形（k187 声明原文槽）的 used
    // 值由 calc_size slot pass 布局期解析（indefinite 语境 % 项按 0——
    // `calc-size(any, 31% + 12px)` auto 容器期望 12px）；本 pass 按声明
    // Calc 形再写一遍会以首趟伪 CB 覆盖槽值（15.72 = 31%×12+12 实证）。
    // 槽在场即让位（width/height 两臂各按本轴槽判据；无槽的普通
    // calc(P%±Npx) 声明与 min/max 槽形不受扰）。
    let width_slot_present = style.calc_size_slots.as_ref().is_some_and(|sl| sl.width.is_some());
    let height_slot_present = style.calc_size_slots.as_ref().is_some_and(|sl| sl.height.is_some());

    // 检查 width 是否为 calc(P% ± Npx) 模式
    if let LengthValue::Calc(expr) = &style.width {
        if flex_main_skip != Some(false)
            && !width_slot_present
            && let Some((pct, px_offset)) = extract_calc_percentage_and_offset(expr)
        {
            // R5117：基准 = 包含块 content 宽（cb_base_on）；缺包含块基准
            //（abspos/根）→ 旧基 root.width（taffy 已解析的百分比部分）。
            let base_width = if cb_base_on {
                cb_width.unwrap_or(root.width) as f64
            } else {
                root.width as f64
            };
            let adjusted = (pct / 100.0 * base_width + px_offset).max(0.0) as f32;
            if (adjusted - root.width).abs() > 0.01 {
                // 帧感知（css-sizing-3 §4.1）：content-box 时 calc 值为 content 宽
                //（box-sizing-content-box-002：adjusted 140 应为 content，border-box
                // = 140 + padding/border 框架）；border-box 时 calc 值即 border-box。
                let content_box = matches!(
                    style.box_sizing,
                    zero_style_system::property::types::BoxSizingValue::ContentBox
                );
                if content_box {
                    let frame = (root.width - root.content_width).max(0.0);
                    root.content_width = adjusted;
                    root.width = adjusted + frame;
                } else {
                    let diff = adjusted - root.width;
                    root.width = adjusted;
                    root.content_width = (root.content_width + diff).max(0.0);
                }
            }
        }
    }

    // 检查 height 是否为 calc(P% ± Npx) 模式
    if let LengthValue::Calc(expr) = &style.height {
        if flex_main_skip != Some(true)
            && !height_slot_present
            && let Some((pct, px_offset)) = extract_calc_percentage_and_offset(expr)
        {
            let base_height = if cb_base_on {
                cb_height.unwrap_or(root.height) as f64
            } else {
                root.height as f64
            };
            let adjusted = (pct / 100.0 * base_height + px_offset).max(0.0) as f32;
            if (adjusted - root.height).abs() > 0.01 {
                let content_box = matches!(
                    style.box_sizing,
                    zero_style_system::property::types::BoxSizingValue::ContentBox
                );
                if content_box {
                    let frame = (root.height - root.content_height).max(0.0);
                    root.content_height = adjusted;
                    root.height = adjusted + frame;
                } else {
                    let diff = adjusted - root.height;
                    root.height = adjusted;
                    root.content_height = (root.content_height + diff).max(0.0);
                }
            }
        }
    }
}

/// R4224/R4237 返修（css-sizing-4 §7 #stretch-fit-sizing）：min/max 槽与 float
/// `stretch` 的 clamp/fill 值 = 包含块 content 尺寸 − 自身同轴 margin（stretch-fit
/// 恒等式：margin-box 填满 CB——WPT stretch-min/max-{inline,block}-size-001 系：
/// CB content 50 + 自身 margin 5 → 地板 border-box 45）。converter 层
/// stretch → percent(1.0) 由 taffy 按父 content 解析，margin 未扣——无 margin 页
///（min-width-1）恒等恰过，带 margin 页 clamp 偏大（got 60 vs 期望 45）。
/// 本 pass 布局后按最终 CB content 尺寸补差（与 [`apply_calc_size_adjustments`]
/// 的 calc(P%±Npx) 修正同型）。min/max floor/cap（R-k192）：converter
/// percent(1.0) 把 floor/cap 解析在 CB content（margin 未扣＝顶过头，border-box
/// 页基准同错）——min 臂按 size 槽 Px 声明恢复需求 border-box 后重钳到正确地板
///（taffy 已按错地板顶高，布局值不可反推需求），auto 需求保持 clamp 主导形
/// fix-down；max 臂无条件下钳。仅 Px 需求分支对 flex/grid item 让位（解析基是
/// flex line / grid track，容器 CB 口径会错修）；auto/max 分支无门（k189 对
/// flex/grid item 的修复是既有绿源，keyword-sizes-on-flex-item P2F=40 实证）。
/// float width:stretch 本体（R4237 percent fill）同公式修正。非 float
/// width:stretch 走 R4240 float 避让 walk，不动。
/// abspos/fixed 断链跳过（包含块 = positioned 祖先，本 walk 不可见；abspos
/// stretch 基为 padding-box − insets，公式不同，独立挂账）。垂直书写盒跳过
///（width 落块轴，R4197 同口径）。
/// 子级递归传播上下文：CB content 尺寸（abspos/fixed 或非 definite 为 None）、
/// 垂直 margin 计入旗、父 flex/grid 旗。
struct StretchChildCtx {
    idx: usize,
    cb_w: Option<f32>,
    cb_h: Option<f32>,
    margin_counted_y: bool,
    /// k225（css-sizing-4 §5.3 per-edge）：CB 物理顶边（border+padding > 0）或
    /// BFC root 时 top margin 计入；height:stretch 臂按端扣减（#11044/#13260：
    /// block-height-004 案 6 CB 仅 border-bottom → 只 bottom margin 计入）。
    counted_top: bool,
    /// k225：CB 物理底边装饰或 BFC root 时 bottom margin 计入（同上按端）。
    counted_bottom: bool,
    parent_is_flex_grid: bool,
    /// R-k219：父为 grid 容器（flex/grid 旗细分）——R-k193 max 臂「entry=decl
    /// ＝taffy 未钳形不介入」防线的域门：grid auto 轨 cap 循环不绑形保留防线
    /// （k193 P2F 定谳域），flex 域 cap 基 definite（CB 声明或 flex line）恒可
    /// 下钳（kw-flex cases 52-54：taffy auto 转化后 entry=decl 停 510 须钳 90）。
    parent_is_grid: bool,
    /// CB 块轴为物理水平且块轴尺寸 definite（vertical WM CB + 声明 px 宽）——
    /// 子 width:stretch 落 CB 块轴，走块轴填充臂。
    cb_block_axis_x: bool,
    /// CB 块流方向 rl（vertical-rl/sideways-rl；R1785 sideways 已规范化）——
    /// 块轴 start 端映射物理 right。
    cb_block_axis_rl: bool,
    /// CB 块轴 start 端（rl=物理 right / lr=物理 left）有 border/padding。
    cb_x_start_decorated: bool,
    /// CB 块轴 end 端有 border/padding。
    cb_x_end_decorated: bool,
    /// CB 是独立格式化上下文（BFC root）——视零失效、两端 margin 全计。
    cb_is_ifc: bool,
    /// R-k193：flex line / grid area 解析基（物理 X 轴）——flex/grid item 的
    /// stretch-fit 包含块不是容器 CB（css-sizing-4 §7：flex = 所在 flex line、
    /// grid = 所在 grid area）。None = 回落容器 CB 口径（row 主轴/auto 轨单线
    /// 形与 CB 同源）。
    fg_base_w: Option<f32>,
    /// R-k193：flex line / grid area 解析基（物理 Y 轴），语义同上。
    fg_base_h: Option<f32>,
    /// R-k205：cb_h 来自 flex 容器 max-height cap 回退（[`flex_cap_h`]）而非
    /// 容器 height 声明——max_height:stretch 臂「entry=decl＝taffy 未钳形不
    /// 介入」防线（R-k193 P2F 定谳）只对真 CB 声明基保持；cap 回退基下该形
    /// 是 cap 未生效（taffy percent 在 indefinite CB 塌），须按 fill cap 下调。
    cb_h_cap: bool,
    /// R-k205：父 flex 容器主轴为水平（row/row-reverse 形）——主轴 stretch 槽
    /// 判轴用（width 槽 row 形才是主轴、height 槽 column 形才是主轴；交叉槽归
    /// taffy align-stretch 域不碰）。垂直 WM 下声明向与物理轴错位，门按声明向
    /// 判（语料水平 WM 形，垂直形 FIXME 挂账——本盒修正域垂直 WM 已 return）。
    parent_flex_row_main: bool,
}

/// R-k193：grid-template-<axis> 单 definite Px 轨解析——「35px」形直读；多轨/
/// 百分比/auto/calc 保守 None（语料 stretch-min/max-001 系单轨 definite 形直证；
/// 多轨 item→area 归属未实现 FIXME）。
fn single_px_track(template: &Option<String>) -> Option<f32> {
    let t = template.as_deref()?.trim();
    let v = t.strip_suffix("px")?;
    v.trim().parse::<f32>().ok()
}

/// 仅测试侧入口（engine 内联测试用）：无替换元素固有表的既有臂形态。
/// lib build 不参与（dead_code）；终值臂接线走 [`apply_stretch_fit_adjustments_with_intrinsic`]。
#[cfg(test)]
pub(super) fn apply_stretch_fit_adjustments(root: &mut LayoutBox, styles: &HashMap<NodeId, ComputedStyle>) {
    apply_stretch_fit_adjustments_inner(
        root, styles, None, None, false, false, false, false, false, None, None, false, false, false, false, false,
        false, false, None,
    );
}

/// 刀 k218（css-sizing-3 §5.2 transferred size + css-sizing-4 §5.2 stretch-fit +
/// csswg #11006）：携带替换元素固有表的 stretch-fit 修正入口——末段 replaced
/// 关键字尺寸终值权威臂需要 attr 固有比/attr 兜底维（ WPT css-sizing/
/// keyword-sizes-on-replaced-element.html 35F 勘形驱动）。
pub(super) fn apply_stretch_fit_adjustments_with_intrinsic(
    root: &mut LayoutBox,
    styles: &HashMap<NodeId, ComputedStyle>,
    replaced_intrinsic: &HashMap<NodeId, (f32, f32)>,
) {
    apply_stretch_fit_adjustments_inner(
        root,
        styles,
        None,
        None,
        false,
        false,
        false,
        false,
        false,
        None,
        None,
        false,
        false,
        false,
        false,
        false,
        false,
        false,
        Some(replaced_intrinsic),
    );
}

#[allow(clippy::too_many_arguments)]
fn apply_stretch_fit_adjustments_inner(
    root: &mut LayoutBox,
    styles: &HashMap<NodeId, ComputedStyle>,
    cb_width: Option<f32>,
    cb_height: Option<f32>,
    // css-sizing-4 §5.3（WPT block-height-011 assert）：包含块无 border/padding 且
    // 非 BFC root 时 margin 视零（垂直 margin 折叠穿出——block-height-007/011 系
    // 期望 = CB 全量）；有轴装饰或是 BFC root（inline-block/float/abspos/table/
    // flex/grid）时 margin 计入（min/max-inline-size-001 系 .cb 有 padding+border
    // → 45 = CB content − margin）。width 轴水平 margin 恒不折叠，无此条件。
    cb_margin_counted_y: bool,
    // k225（css-sizing-4 §5.3 per-edge）：CB 物理顶/底边装饰或 BFC root 时对应
    // 端 margin 计入——height:stretch 臂按端扣减（#11044 block-height-004 案 6
    // 仅 border-bottom：mt 视零 mb 计入 → 期望 90）。
    counted_top: bool,
    counted_bottom: bool,
    // 父是否 flex/grid 容器——flex item 的 height:stretch 由 taffy flex 原生解析
    //（stretch-block-size-001 flex 行案期望 55 = flex line 语义），本 pass 不碰。
    parent_is_flex_grid: bool,
    // R-k219：父为 grid 容器（见 StretchChildCtx.parent_is_grid——R-k193 max 臂
    // 「entry=decl 不介入」防线的 grid auto 轨域门）。
    parent_is_grid: bool,
    // R-k193：flex line / grid area 解析基（X/Y 物理轴，None = 容器 CB 同源）。
    fg_base_w: Option<f32>,
    fg_base_h: Option<f32>,
    // R-k190 块轴上下文（传播端计算，见 StretchChildCtx 文档）。
    cb_block_axis_x: bool,
    cb_block_axis_rl: bool,
    cb_x_start_decorated: bool,
    cb_x_end_decorated: bool,
    cb_is_ifc: bool,
    // R-k205：cb_h 为 flex max-height cap 回退基（见 StretchChildCtx.cb_h_cap）。
    cb_h_cap: bool,
    // R-k205：父 flex 容器主轴水平（row 形）——主轴 stretch 臂判轴。
    parent_flex_row_main: bool,
    // k218：替换元素固有表（attr/decoded 固有维，(iw, ih) content 口径）——
    // 关键字尺寸终值臂的比源回退与 attr 兜底；None = 旧签名入口（臂哑火）。
    replaced_intrinsic: Option<&HashMap<NodeId, (f32, f32)>>,
) {
    // 子的包含块 = 本盒 content 尺寸；abspos/fixed 脱流断链（同 calc 修正口径）。
    // 传播前先取本盒（= 子的 CB）的轴装饰/BFC 判定——借 children 枚举只读一次。
    let children: Vec<StretchChildCtx> = root
        .children
        .iter()
        .enumerate()
        .map(|(i, child)| {
            if child.is_absolute || child.is_fixed {
                StretchChildCtx {
                    idx: i,
                    cb_w: None,
                    cb_h: None,
                    margin_counted_y: false,
                    counted_top: false,
                    counted_bottom: false,
                    parent_is_flex_grid: false,
                    parent_is_grid: false,
                    fg_base_w: None,
                    fg_base_h: None,
                    cb_block_axis_x: false,
                    cb_block_axis_rl: false,
                    cb_x_start_decorated: false,
                    cb_x_end_decorated: false,
                    cb_is_ifc: false,
                    cb_h_cap: false,
                    parent_flex_row_main: false,
                }
            } else {
                let cb_style = root.node_id.and_then(|id| styles.get(&id));
                // k225（css-sizing-4 §5.3 per-edge）：按端拆装饰——margin 视零条件
                // 按物理端判（#11044：CB 仅 border-bottom → top margin 折叠穿入视
                // 零、bottom 计入；block-height-004 案 6/7 期望 90 实证），聚合旗
                // margin_counted_y 保持既有 min/max 域语义（任一端装饰）。
                let deco_top = root.padding_top + root.border_top > 0.01;
                let deco_bottom = root.padding_bottom + root.border_bottom > 0.01;
                let deco_y = deco_top || deco_bottom;
                // k225：display:flow-root 是 BFC root（CSS2 §9.4.1 / display-3
                // flow-root 定义）——block-height-004 案 8（outer flow-root 下
                // stretch 子两端 margin 计入期望 80）实证旧判定漏该值。
                let bfc_root = root.is_absolute
                    || root.is_fixed
                    || !matches!(root.float, FloatValue::None)
                    || cb_style.is_some_and(|cs| {
                        matches!(
                            cs.display,
                            DisplayValue::InlineBlock
                                | DisplayValue::TableCell
                                | DisplayValue::Flex
                                | DisplayValue::InlineFlex
                                | DisplayValue::Grid
                                | DisplayValue::InlineGrid
                                | DisplayValue::FlowRoot
                        ) || !matches!(cs.overflow_x, OverflowValue::Visible)
                    });
                let flex_grid = cb_style.is_some_and(|cs| {
                    matches!(
                        cs.display,
                        DisplayValue::Flex | DisplayValue::InlineFlex | DisplayValue::Grid | DisplayValue::InlineGrid
                    )
                });
                // 垂直定值性门（css-sizing-3 §5）：仅声明 px 高度的 CB 高度 definite；
                // auto 高度盒布局后值依赖内容、不作 stretch 的 CB 高度——本引擎 float
                // containment 缺口下 auto 高 wrapper 布局值可能为 0（keyword-sizes-
                // on-floated indefinite 段 P2F 实证），一律 None 跳过 height 修正。
                let cb_h_definite = cb_style.is_some_and(|cs| matches!(cs.height, LengthValue::Px(_)));
                // R-k205（css-sizing-4 §6.2 + css-flexbox-1 §9.4.4 单线交叉定值化）：
                // flex 容器 height indefinite + definite max-height 槽且直子含 stretch
                // 高声明——stretch 填满后容器交叉可达 cap（上限自洽解：item = cap −
                // margin → line outer = cap → 容器 = cap；Chrome 直证
                // keyword-sizes-on-flex-item-001 definite-stretch 段 wrapper
                // `width:100px; max-height:100px` 子 min/max-height:stretch 期望 90 =
                // 100 − margin×2，taffy indefinite CB 下声明形 10/510 停留、旧 gate
                // cb_h=None 整段跳过直证）。CB 基 = cap 换算 content 形（border-box
                // 槽扣自身 frame）；垂直 WM 块轴非 height 不回退；无 stretch 高子盒
                // 容器（内容主导形，同页 fit-content 段期望 30）不回退防过度拉伸。
                let flex_cap_h = cb_style.and_then(|cs| {
                    // 主轴门（R-k205 P2F 定谳，keyword-sizes-on-flex-item-002）：column
                    // 容器 stretch 高声明落主轴（indefinite 主轴 → 内容主导即期望，
                    // 同页 30/50/50/10/510 段 b0 绿直证），cap 回退只对交叉轴（row 形
                    // 主轴）stretch 循环上限自洽解成立。
                    if matches!(cs.height, LengthValue::Px(_))
                        || !matches!(cs.display, DisplayValue::Flex | DisplayValue::InlineFlex)
                        || matches!(
                            cs.flex_direction,
                            FlexDirectionValue::Column | FlexDirectionValue::ColumnReverse
                        )
                        || cs.writing_mode.is_vertical_block_flow()
                    {
                        return None;
                    }
                    match cs.max_height {
                        LengthValue::Px(v) => {
                            let child_stretch_h = root.children.iter().any(|c| {
                                c.node_id.and_then(|id| styles.get(&id)).is_some_and(|s| {
                                    matches!(s.height, LengthValue::Stretch)
                                        || matches!(s.min_height, LengthValue::Stretch)
                                        || matches!(s.max_height, LengthValue::Stretch)
                                })
                            });
                            if !child_stretch_h {
                                return None;
                            }
                            let frame = (root.height - root.content_height).max(0.0);
                            let cap = if matches!(cs.box_sizing, BoxSizingValue::BorderBox) {
                                (v as f32 - frame).max(0.0)
                            } else {
                                v as f32
                            };
                            Some(cap)
                        }
                        _ => None,
                    }
                });
                let cb_h = cb_h_definite.then_some(root.content_height).or(flex_cap_h);
                // R-k190（css-sizing-4 §6.1）块轴上下文：CB 垂直 WM → 块轴 = 物理水平
                //（width 属性）；定值性门同 cb_h_definite（auto 块轴布局值依赖内容，
                // 不作 stretch 基——auto 高 CB P2F 教训同形）。start/end 物理边按块流
                // 方向映射（rl: start=right；lr: start=left；sideways-* 已规范化）。
                let cb_rl = cb_style.is_some_and(|cs| cs.writing_mode.is_block_flow_rl());
                let cb_block_axis_x = cb_style.is_some_and(|cs| cs.writing_mode.is_vertical_block_flow())
                    && cb_style.is_some_and(|cs| matches!(cs.width, LengthValue::Px(_)));
                let (cb_x_start_dec, cb_x_end_dec) = if cb_rl {
                    (
                        root.padding_right + root.border_right > 0.01,
                        root.padding_left + root.border_left > 0.01,
                    )
                } else {
                    (
                        root.padding_left + root.border_left > 0.01,
                        root.padding_right + root.border_right > 0.01,
                    )
                };
                // R-k193（css-sizing-4 §7 + css-flexbox-1 §9 flex line + css-grid-1
                // grid area）：flex/grid item 的 stretch-fit 包含块解析基。
                // - flex wrap 容器：槽轴为交叉轴时基 = 所在线交叉尺寸 = 线内 item
                //   外尺寸最大值（语料单线形：双子共线直证 stretch-min/max-001 系
                //   expected 55 = 线 60 − margin 5；多线线员归属未实现 FIXME）。
                //   单子回落 CB（align-content stretch 单线交叉 = 容器交叉同源）。
                //   主轴槽与 nowrap 形基 = 容器 CB（None）。
                // - grid：definite 单 Px 轨直读声明模板；auto 轨与容器 CB 同源
                //（auto 轨 = item 内容贡献，k192 收账「容器 CB 同源基」实证），
                // 多轨 area 归属未实现保守 None FIXME。
                let (fg_w, fg_h) = cb_style
                    .map(|cs| match cs.display {
                        DisplayValue::Flex | DisplayValue::InlineFlex
                            if !matches!(cs.flex_wrap, FlexWrapValue::Nowrap) =>
                        {
                            let column = matches!(
                                cs.flex_direction,
                                FlexDirectionValue::Column | FlexDirectionValue::ColumnReverse
                            );
                            if root.children.len() < 2 {
                                (None, None)
                            } else if column {
                                let line = root.children.iter().map(|c| c.width).fold(0.0_f32, f32::max);
                                (Some(line), None)
                            } else {
                                // R-k219（css-flexbox-1 §9.4.4 线交叉定值 × css-sizing-4
                                // §5.2 stretch 上限自洽）：本员 max-height:stretch 钳制不抬
                                // 自身线基——converter R-k219 auto 化后 taffy 未钳高抬线＝
                                // cap 自指（stretch-max-block-size-001 case 21：本员 65 抬
                                // 线 65 → 钳 60，应他员 60 锚线 → 钳 55＝60−margin）。
                                // 二迭代自洽：line1 全员 raw → 本员候选 cap1 = line1 − 自
                                // 垂直 margin；line2 = max(他员, min(本员, cap1))。仅
                                // max:stretch 本员换基（min 侧 floor 不自指不换；单员线
                                // len<2 上支 CB 同源不换；列向线基在 width 槽无关）。
                                let line1 = root.children.iter().map(|c| c.height).fold(0.0_f32, f32::max);
                                let self_stretch_max = child
                                    .node_id
                                    .and_then(|id| styles.get(&id))
                                    .is_some_and(|s| matches!(s.max_height, LengthValue::Stretch));
                                let line = if self_stretch_max {
                                    let others = root
                                        .children
                                        .iter()
                                        .enumerate()
                                        .filter(|(j, _)| *j != i)
                                        .map(|(_, c)| c.height)
                                        .fold(0.0_f32, f32::max);
                                    let cap1 = (line1 - child.margin_top - child.margin_bottom).max(0.0);
                                    others.max(child.height.min(cap1))
                                } else {
                                    line1
                                };
                                (None, Some(line))
                            }
                        }
                        DisplayValue::Grid | DisplayValue::InlineGrid => (
                            single_px_track(&cs.grid_template_columns),
                            single_px_track(&cs.grid_template_rows),
                        ),
                        _ => (None, None),
                    })
                    .unwrap_or((None, None));
                StretchChildCtx {
                    idx: i,
                    cb_w: Some(root.content_width),
                    cb_h,
                    margin_counted_y: deco_y || bfc_root,
                    counted_top: deco_top || bfc_root,
                    counted_bottom: deco_bottom || bfc_root,
                    parent_is_flex_grid: flex_grid,
                    parent_is_grid: cb_style
                        .is_some_and(|cs| matches!(cs.display, DisplayValue::Grid | DisplayValue::InlineGrid)),
                    fg_base_w: fg_w,
                    fg_base_h: fg_h,
                    cb_block_axis_x,
                    cb_block_axis_rl: cb_rl,
                    cb_x_start_decorated: cb_x_start_dec,
                    cb_x_end_decorated: cb_x_end_dec,
                    cb_is_ifc: bfc_root,
                    cb_h_cap: !cb_h_definite && flex_cap_h.is_some(),
                    parent_flex_row_main: flex_grid
                        && cb_style.is_some_and(|cs| {
                            matches!(
                                cs.flex_direction,
                                FlexDirectionValue::Row | FlexDirectionValue::RowReverse
                            )
                        }),
                }
            }
        })
        .collect();
    for ctx in children {
        if let Some(child) = root.children.get_mut(ctx.idx) {
            apply_stretch_fit_adjustments_inner(
                child,
                styles,
                ctx.cb_w,
                ctx.cb_h,
                ctx.margin_counted_y,
                ctx.counted_top,
                ctx.counted_bottom,
                ctx.parent_is_flex_grid,
                ctx.parent_is_grid,
                ctx.fg_base_w,
                ctx.fg_base_h,
                ctx.cb_block_axis_x,
                ctx.cb_block_axis_rl,
                ctx.cb_x_start_decorated,
                ctx.cb_x_end_decorated,
                ctx.cb_is_ifc,
                ctx.cb_h_cap,
                ctx.parent_flex_row_main,
                replaced_intrinsic,
            );
        }
    }

    let Some(node_id) = root.node_id else { return };
    let Some(style) = styles.get(&node_id) else { return };

    const EPS: f32 = 0.01;

    // R-k190（css-sizing-4 §6.1 stretch-fit，Issue 11044 改写）：CB 块轴为物理水平
    //（vertical WM 包含块）时，子 width:stretch = CB 块轴 content 的 margin-box
    // 填充——「block axis size」按 CB 轴判，正交子（horizontal-tb）与同 WM 子同式。
    // converter R4240 对该形 width:stretch → auto 回落 shrink-to-fit（WPT
    // block-height-008 got 11 = 文本固有宽），taffy 无正交块轴填充解析，需上调
    // 修正（只上调不下调：顶过头形 gate 不触发，不引 P2F）。块轴 start/end margin
    // 分别视零：CB 对应逻辑边无 border/padding 且 CB 非独立 FC → 该端 margin 视零
    //（模拟折叠穿出）；有装饰或 IFC → 计入（border-top 版期望 50 全零、border-right
    // 版 47 = 50 − start margin 3 实证）。flex/grid item 与 float 各归原生域；
    // min/max 块轴槽无证据页，挂账。声明直查 style.width——declared_width_stretch
    // 盒级 flag 仅水平 CB 置位（engine.rs R4086 门），垂直 CB 域不可依赖。
    if cb_block_axis_x {
        if let Some(cb_block) = cb_width {
            if matches!(style.width, LengthValue::Stretch)
                && matches!(root.float, FloatValue::None)
                && !parent_is_flex_grid
            {
                let (m_start, m_end) = if cb_block_axis_rl {
                    (root.margin_right, root.margin_left)
                } else {
                    (root.margin_left, root.margin_right)
                };
                let m_start = if !cb_is_ifc && !cb_x_start_decorated {
                    0.0
                } else {
                    m_start
                };
                let m_end = if !cb_is_ifc && !cb_x_end_decorated { 0.0 } else { m_end };
                let frame_w = (root.width - root.content_width).max(0.0);
                // content ≥ 0 防线同 width 侧（css-sizing-4 #stretch-negative）。
                let target = (cb_block - m_start - m_end).max(frame_w);
                if root.width < target - EPS {
                    root.width = target;
                    root.content_width = (target - frame_w).max(0.0);
                }
            }
        }
    }

    // k225（css-sizing-4 §5.2/§5.3）：竖排盒 height:stretch（物理高 = inline 轴）
    // 专用臂——垂直 WM 在下方 return（防 width 侧臂误触），但 height 属性恒指物理
    // 高、视零条件按 CB 物理顶/底边装饰判（csswg #11044/#13260：block-height-007
    // 竖排案 5/9/13/17 CB 仅 border-top → 期望 49 = 50 − mt，border-right 形
    // 50 已绿恰等）。参数物理轴语义与 WM 无关，公式同水平 decorated/视零两形；
    // flex/grid/float 各归原生域，min/max 竖排域无证据页不扩（FIXME 挂账）。
    if style.writing_mode.is_vertical_block_flow()
        && matches!(style.height, LengthValue::Stretch)
        && !parent_is_flex_grid
        && matches!(root.float, FloatValue::None)
    {
        if let Some(cb_h) = cb_height {
            let frame_h = (root.height - root.content_height).max(0.0);
            // 垂直 margin 用声明值（同 decorated 臂口径——taffy 折叠值可能放大）。
            let mt = if let LengthValue::Px(v) = style.margin_top {
                v as f32
            } else {
                root.margin_top
            };
            let mb = if let LengthValue::Px(v) = style.margin_bottom {
                v as f32
            } else {
                root.margin_bottom
            };
            let target = if cb_margin_counted_y {
                let mt_c = if counted_top { mt } else { 0.0 };
                let mb_c = if counted_bottom { mb } else { 0.0 };
                (cb_h - mt_c - mb_c).max(frame_h)
            } else {
                // 视零域：margin-box = CB content（border-box 目标 = cb_h）。
                cb_h.max(frame_h)
            };
            if root.height > target + EPS {
                root.height = target;
                root.content_height = (target - frame_h).max(0.0);
            }
        }
        return;
    }
    if style.writing_mode.is_vertical_block_flow() {
        return;
    }
    // 声明主导 gate：任一相关槽有 stretch 声明才入修正（无声明零开销）。
    // 不设盒级 flag 门（form control 盒 is_block_level/is_replaced 双 false，
    // WPT min/max-inline-size 页 input/textarea/button 与 canvas 并列同期望）。
    let has_stretch_decl = matches!(style.min_width, LengthValue::Stretch)
        || matches!(style.max_width, LengthValue::Stretch)
        || matches!(style.min_height, LengthValue::Stretch)
        || matches!(style.max_height, LengthValue::Stretch)
        // R-k204：float 的 width:stretch 不置 declared_width_stretch 盒级 flag
        //（R4237——标记 auto 会触发 R1015 shrink-to-fit 收缩），但修正域须覆盖
        //——改按声明直查（垂直 WM 已在上方 return，此处即水平域）。
        || matches!(style.width, LengthValue::Stretch)
        || matches!(style.height, LengthValue::Stretch)
        // k218（css-sizing-3 §5.2）：替换元素 content 关键字尺寸域放行——末段终值
        // 权威臂域（MinContent/MaxContent/FitContent 任一尺寸槽）。既有臂全 per-slot
        // Stretch 门控，关键字盒无 stretch 声明自然哑火不受扰。
        || (root.is_replaced
            && (matches!(style.width, LengthValue::MinContent | LengthValue::MaxContent | LengthValue::FitContent(_))
                || matches!(style.min_width, LengthValue::MinContent | LengthValue::MaxContent | LengthValue::FitContent(_))
                || matches!(style.max_width, LengthValue::MinContent | LengthValue::MaxContent | LengthValue::FitContent(_))
                || matches!(style.height, LengthValue::MinContent | LengthValue::MaxContent | LengthValue::FitContent(_))
                || matches!(style.min_height, LengthValue::MinContent | LengthValue::MaxContent | LengthValue::FitContent(_))
                || matches!(style.max_height, LengthValue::MinContent | LengthValue::MaxContent | LengthValue::FitContent(_))));
    if !has_stretch_decl {
        return;
    }

    // R-k208（csswg #11006）：column flex 主轴 indefinite 形 min:stretch 解析 0 且
    // 不触发 auto-min——converter R4237 min 侧 percent(1.0) 对 indefinite 容器高被
    // taffy 退化为内容地板（indefinite-4 got 18＝lorem ipsum auto-min 漏出），spec
    // 该形 min=0 仅拆 auto-min 地板。门须 preferred 主尺寸零形（声明 height Px(0)，
    // 或 height auto＋声明 basis Px(0)——indefinite-4 flex-basis:0 形）；basis/height
    // 双 auto＝preferred 内容主导，min 0 无钳位不触臂（002 行 height:0 已在 frame
    //＝自然 no-op）；CB 高 definite 域归 R4237 percent 地板既有解
    //（stretch-min-block-size-001 flex 子测 45 双证，cb_h Some 门外）。钳形＝
    // height 收敛 frame（content 0＝期望 clientHeight 0）。垂直 WM 已上方 return，
    // 此处即水平域（column 主轴＝height）。
    if matches!(style.min_height, LengthValue::Stretch)
        && parent_is_flex_grid
        && !parent_flex_row_main
        && cb_height.is_none()
        && matches!(root.float, FloatValue::None)
        && (matches!(style.height, LengthValue::Px(v) if v == 0.0)
            || (matches!(style.height, LengthValue::Auto)
                && matches!(
                    &style.flex_basis,
                    zero_style_system::property::types::FlexBasisValue::Length(LengthValue::Px(v)) if *v == 0.0
                )))
    {
        let frame_h = (root.height - root.content_height).max(0.0);
        if root.height > frame_h + EPS {
            root.height = frame_h;
            root.content_height = 0.0;
        }
    }

    // taffy clamp/fill 主导形佐证：converter percent(1.0) 已把 content 顶/钳到
    // CB content（content ≈ CB）——此时差值全部来自 margin 未扣；需求主导形
    //（content 明显偏离 CB）保持 taffy 结果。
    let width_clamp_dominant = cb_width.is_some_and(|cb| (root.content_width - cb).abs() < EPS);
    let height_clamp_dominant = cb_height.is_some_and(|cb| (root.content_height - cb).abs() < EPS);

    if let Some(cb_w) = cb_width {
        // 水平 margin 无折叠，taffy 布局结果即声明值。content ≥ 0 防线
        //（css-sizing-4 #stretch-negative：「stretch sizes can't result in a
        // negative content size」——keyword-sizes-* wrapper 0×0 段：CB 0 − margin 10
        // 负解 clamp 到 frame，border-box = frame 即期望 10）。
        let frame_w = (root.width - root.content_width).max(0.0);
        let target_border = (cb_w - root.margin_left - root.margin_right).max(frame_w);
        // R-k192（css-sizing-4 §7 #stretch-fit-sizing）min/max floor/cap 按
        // margin-box 恒等式重解。converter percent(1.0) 的 taffy clamp 把
        // floor/cap 解析在 CB content（margin 未扣＝顶过头），border-box 页基准
        // 同错（box-sizing:border-box 下 used=50 vs 期望 45）。
        // min 臂（floor）二分＝dominant 形恢复 k189 逐字节行为 ＋ 非 dominant Px
        // 需求地板。dominant（content≈CB＝taffy percent 错地板形）clamp 到 target
        // **无 parent 门**——k189 对 flex/grid item 的 clamp 主导形修复是
        // keyword-sizes-on-flex-item 案＋min/max 页 #19/#20/#23 的绿源，整臂
        // parent 门会把它们打回（P2F=40 solo 实证）；widget 度量合成声明
        //（textarea rows 高 38.4 注入 ComputedStyle.height，作者 block-size:0 被
        // 覆写）也落 dominant 形——demand=38.4+10 会把正确地板 45 覆写成 48.4
        //（gen6/7 solo P2F=1 实证，探针页双 bin entry 恒同 h=60/ch=50），clamp
        // 到 target 即地板语义正确解。非 dominant（需求/固有主导，content 偏离
        // CB）size 槽 Px 声明＝真作者需求 → demand = max(声明+frame, 地板)；
        // auto 需求非 dominant 无修正域（b0 同空转，canvas 固有塌缩 got 10 域）。
        // entry ≤ 地板整臂不触（地板已满足）。
        // R-k193 flex/grid item（解析基 flex line / grid area）：k192 的让位门
        //（line/track 基≠容器 CB）改为基修正后重解——size 槽 Px 声明 → used =
        // max(声明 border-box, 地板 fg)（floor 语义双向成立：taffy 错地板顶高形
        // clamp、错 CB 基塌小形上调，stretch-min/max-001 wrap/track 案 expected
        // 55/30 双 pass 直证）；声明非 Px → 保留 dominant clamp（keyword 绿源）。
        // 非 flex/grid 路径逐字节不动。
        if matches!(style.min_width, LengthValue::Stretch) {
            if parent_is_flex_grid {
                let target_fg = (fg_base_w.unwrap_or(cb_w) - root.margin_left - root.margin_right).max(frame_w);
                if let LengthValue::Px(v) = style.width {
                    let decl_border = if matches!(style.box_sizing, BoxSizingValue::BorderBox) {
                        v as f32
                    } else {
                        v as f32 + frame_w
                    };
                    let used = decl_border.max(target_fg);
                    if (root.width - used).abs() > EPS {
                        root.width = used;
                        root.content_width = (used - frame_w).max(0.0);
                    }
                } else if width_clamp_dominant && root.width > target_border + EPS {
                    root.width = target_border;
                    root.content_width = (target_border - frame_w).max(0.0);
                }
            } else if root.width > target_border + EPS {
                if width_clamp_dominant {
                    root.width = target_border;
                    root.content_width = (target_border - frame_w).max(0.0);
                } else if let LengthValue::Px(v) = style.width {
                    let used = (v as f32 + frame_w).max(target_border);
                    if (root.width - used).abs() > EPS {
                        root.width = used;
                        root.content_width = (used - frame_w).max(0.0);
                    }
                }
            }
        }
        // R-k193 flex/grid item max 臂：cap 重解 used = min(声明 border-box,
        // cap fg)。下钳恒安全；上调仅在 entry 恰为 taffy CB 百分比 cap 伪迹
        //（border-box cap 形 = cb、content cap 形 = cb + frame——taffy 错把
        // percent cap 解析在容器 CB，真 cap=线/轨基更大时需解 clamp 回声明）
        // 时执行——cap 语义不容无据上调（内容主导小盒不抬）。
        if matches!(style.max_width, LengthValue::Stretch) {
            if parent_is_flex_grid {
                let target_fg = (fg_base_w.unwrap_or(cb_w) - root.margin_left - root.margin_right).max(frame_w);
                if let LengthValue::Px(v) = style.width {
                    let decl_border = if matches!(style.box_sizing, BoxSizingValue::BorderBox) {
                        v as f32
                    } else {
                        v as f32 + frame_w
                    };
                    let used = decl_border.min(target_fg);
                    let border_sizing = matches!(style.box_sizing, BoxSizingValue::BorderBox);
                    if (decl_border - root.width).abs() < EPS {
                        // R-k193 电池 gen1 P2F=4 定谳（max 页 #23 案 expected 65）：
                        // entry 恰等于声明 border-box＝taffy 未施加任何 cap
                        //（auto 轨 cap 循环不绑形）——cap 不介入，保持 b0 绿源。
                    } else if root.width > used + EPS {
                        root.width = used;
                        root.content_width = (used - frame_w).max(0.0);
                    } else if used > root.width + EPS {
                        let cap_artifact = if border_sizing { cb_w } else { cb_w + frame_w };
                        if (root.width - cap_artifact).abs() < EPS {
                            root.width = used;
                            root.content_width = (used - frame_w).max(0.0);
                        }
                    }
                } else if width_clamp_dominant && root.width > target_border + EPS {
                    root.width = target_border;
                    root.content_width = (target_border - frame_w).max(0.0);
                }
            } else if root.width > target_border + EPS {
                root.width = target_border;
                root.content_width = (target_border - frame_w).max(0.0);
            }
        }
        // R-k205（css-flexbox-1 §9.2 flex-basis main-axis + css-sizing-4 §6.2）：
        // flex item 主轴 `stretch`——converter R4240 对非 float 形 width:stretch→auto
        //（块盒 fill 由 width:auto 承担、abspos 归 5.2c/5a.1.7 专门 pass），flex
        // item 主轴 auto 回落 flex-basis auto → content（taffy 无 basis stretch
        // 解析，keyword-sizes-on-flex-item-001 definite 段 width:stretch 行 got
        // 70/150/230 内容宽直证）。上调到线/CB 基扣 margin（R-k193 fg_base_w
        // wrap 线基优先、单线/nowrap 回落 CB，同 min/max 错地板臂口径）；float
        // 归下方 R-k204 专门臂互斥。stretch 主槽为精确 fill 语义（大内容形
        // flex:none 不 shrink，got 150/230 直证需下调），双向归一。
        if matches!(style.width, LengthValue::Stretch)
            && parent_is_flex_grid
            && matches!(root.float, FloatValue::None)
            // 主轴门：width 落主轴须容器 row 形（column 容器 width = 交叉槽，归
            // taffy align-stretch 域——002 页 37-39 b0 绿直证，误碰会以线/轨基
            // 精确解下调交叉 fill）。
            && parent_flex_row_main
        {
            let target_main = (fg_base_w.unwrap_or(cb_w) - root.margin_left - root.margin_right).max(frame_w);
            if (root.width - target_main).abs() > EPS {
                root.width = target_main;
                root.content_width = (target_main - frame_w).max(0.0);
            }
        }
        // R4237 float fill 修正：float 的 width:stretch percent(1.0) 同样未扣 margin。
        // R-k204 死门复位：declared_width_stretch 对 float 恒 false（R4086 构树期
        // 排除 float——标记 auto 会触发 R1015 shrink-to-fit），旧条件
        // `flag && is_float` 恒矛盾＝本臂从未生效（stretch-inline-size-001 float
        // 行 got 60 = percent fill CB content 50 + frame 10 直证）。改按声明直查
        // 并撤 width_clamp_dominant 门——float 无需求主导形（converter percent
        // (1.0) 恒 fill CB；border-box 形 content = CB − frame 仍须修正）。
        if matches!(style.width, LengthValue::Stretch)
            && !matches!(root.float, FloatValue::None)
            && root.width > target_border + EPS
        {
            let frame = (root.width - root.content_width).max(0.0);
            root.width = target_border;
            root.content_width = (target_border - frame).max(0.0);
        }
        // R-k207（css-sizing-4 §6.2 + csswg #11784 measure pass）：column flex
        // 容器交叉槽 width:stretch——converter R4086 宽侧 stretch→auto 后，taffy
        // 原生 align-stretch 仅在行宽被更宽兄弟撑起时填满（flex-line-003 #3 期望
        // 156 天然绿）；stretch item 为行内最宽者时打包贡献塌 content（003
        // #1/#2/#4 got 26=20+frame6），行未达容器交叉基。本臂承孪生协作臂形：
        // 上调 border-box＝容器 content − margins（margin-box 填容器交叉槽，
        // css-align stretch 标准 metric——003 期望 100=cb_w100−margin0、002
        // definite 段 90=100−10 双页一致），仅上调——下调域归原生 align-stretch。
        // 门无额外 cb_w>width 条：floor 恰等现宽时 (root.width < floor−EPS)
        // 自然 no-op（002 双侧同值直证）。
        if matches!(style.width, LengthValue::Stretch)
            && parent_is_flex_grid
            && matches!(root.float, FloatValue::None)
            && !parent_flex_row_main
        {
            let target_cross = (cb_w - root.margin_left - root.margin_right).max(frame_w);
            if root.width < target_cross - EPS {
                root.width = target_cross;
                root.content_width = (target_cross - frame_w).max(0.0);
            }
        }
    }

    if let Some(cb_h) = cb_height {
        // cb_height 传播端已过滤 auto 高度 CB（css-sizing-3 §5 indefinite）——到此
        // 只有声明 px 高度的 CB。垂直 margin 用声明值（taffy margin_top 折叠后可能
        // 放大——CSS §8.3.1）。margin 视零条件（css-sizing-4 §5.3）：CB 无轴装饰非
        // BFC → margin 折叠穿出、不扣——本 pass 整段跳过（保持 sizing walk / taffy
        // 语义； indefinite wrapper 内容主导形 root.height > cb_h 非修正域）。
        if cb_margin_counted_y {
            let mt = if let LengthValue::Px(v) = style.margin_top {
                v as f32
            } else {
                root.margin_top
            };
            let mb = if let LengthValue::Px(v) = style.margin_bottom {
                v as f32
            } else {
                root.margin_bottom
            };
            let frame_h = (root.height - root.content_height).max(0.0);
            // k225（css-sizing-4 §5.3 per-edge，csswg #11044）：按端扣减——CB 物理
            // 顶边有装饰（border/padding）或是 BFC root → top margin 计入；底边同
            // 判。#11044 结论：无装饰端的 margin 折叠穿出 CB、不占其高度（视零）；
            // block-height-004 案 6（CB 仅 border-bottom → 90 = 100 − mb）/案 7
            //（仅 padding-top → 90 = 100 − mt）实证，旧全扣形两案解 80。
            let mt_c = if counted_top { mt } else { 0.0 };
            let mb_c = if counted_bottom { mb } else { 0.0 };
            // content ≥ 0 防线同 width 侧（#stretch-negative）。
            let target_border = (cb_h - mt_c - mb_c).max(frame_h);
            if matches!(style.height, LengthValue::Stretch) && !parent_is_flex_grid && root.height > target_border + EPS
            {
                // height 本体（sizing walk R4086 臂写 resolved=cbh → border=cbh+pb）：
                // 带装饰 CB 下 stretch = CB content − margin，pb 不再加回（taffy content
                // 已被 sizing 臂顶到 cbh——这里直接改写最终 border）。
                root.height = target_border;
                root.content_height = (target_border - frame_h).max(0.0);
            }
            // R-k205（css-flexbox-1 §9.2 主轴 + css-sizing-4 §6.2）：flex item
            // 主轴 `stretch` 高槽——column 形容器主轴 = height，converter R4240
            // 非 float 形 height:stretch→auto，主轴 auto 回落 flex-basis auto →
            // content（taffy 无 basis stretch 解析，stretch-block-size-001 flex
            // column 行 got 10 直证）。精确 fill 解到线/CB 基扣 margin（row 形
            // height 槽 = 交叉轴，归 taffy align-stretch 域不碰）；float/abspos
            // 各归专门域。
            if matches!(style.height, LengthValue::Stretch)
                && parent_is_flex_grid
                && !parent_flex_row_main
                && matches!(root.float, FloatValue::None)
            {
                let target_main_h = (fg_base_h.unwrap_or(cb_h) - mt - mb).max(frame_h);
                if (root.height - target_main_h).abs() > EPS {
                    root.height = target_main_h;
                    root.content_height = (target_main_h - frame_h).max(0.0);
                }
            }
            // R-k192 块轴 min 同水平口径（dominant 二分＝b0 逐字节恢复＋非 dominant
            // Px 需求地板——理由见 width 侧注，textarea #4 widget 合成声明落
            // dominant 形、gen6/7 solo P2F=1 实证）。R-k193 flex/grid item 分支
            // 同 width 侧：解析基 fg_base_h（row wrap 线交叉 / grid 行轨），Px
            // 声明需求重解、非 Px dominant clamp 保留。
            if matches!(style.min_height, LengthValue::Stretch) {
                if parent_is_flex_grid {
                    let target_fg = (fg_base_h.unwrap_or(cb_h) - mt - mb).max(frame_h);
                    if let LengthValue::Px(v) = style.height {
                        let decl_border = if matches!(style.box_sizing, BoxSizingValue::BorderBox) {
                            v as f32
                        } else {
                            v as f32 + frame_h
                        };
                        let used = decl_border.max(target_fg);
                        if (root.height - used).abs() > EPS {
                            root.height = used;
                            root.content_height = (used - frame_h).max(0.0);
                        }
                    } else if height_clamp_dominant && root.height > target_border + EPS {
                        root.height = target_border;
                        root.content_height = (target_border - frame_h).max(0.0);
                    }
                } else if root.height > target_border + EPS {
                    if height_clamp_dominant {
                        root.height = target_border;
                        root.content_height = (target_border - frame_h).max(0.0);
                    } else if let LengthValue::Px(v) = style.height {
                        let used = (v as f32 + frame_h).max(target_border);
                        if (root.height - used).abs() > EPS {
                            root.height = used;
                            root.content_height = (used - frame_h).max(0.0);
                        }
                    }
                }
            }
            // R-k193 flex/grid item max 臂同 width 侧（下钳恒安全；上调仅 CB
            // 百分比 cap 伪迹形）。
            if matches!(style.max_height, LengthValue::Stretch) {
                if parent_is_flex_grid {
                    let target_fg = (fg_base_h.unwrap_or(cb_h) - mt - mb).max(frame_h);
                    if let LengthValue::Px(v) = style.height {
                        let decl_border = if matches!(style.box_sizing, BoxSizingValue::BorderBox) {
                            v as f32
                        } else {
                            v as f32 + frame_h
                        };
                        let used = decl_border.min(target_fg);
                        let border_sizing = matches!(style.box_sizing, BoxSizingValue::BorderBox);
                        // R-k219（kw-flex cases 52-54）：「entry=decl＝taffy 未钳形不介入」
                        // 防线收窄为 grid auto 轨域——converter R-k219 把 max-height:
                        // stretch 映射 taffy auto 后，definite CB 的 flex item 停在声明形
                        //（height:500px+frame=510）而 cap 基 definite（CB 声明或 flex
                        // line），须按 fill cap 下调（期望 90 = CB 100 − margin×2）。
                        // grid auto 轨 cap 循环不绑形保留原防线（k193 P2F 定谳域）。
                        let cap_definite = fg_base_h.is_some() || !parent_is_grid;
                        if (decl_border - root.height).abs() < EPS && !cb_h_cap && !cap_definite {
                            // 同 width 侧：taffy 未钳形（auto 轨 cap 循环不绑）不介入。
                            // R-k205 例外：cb_h 为 flex max-height cap 回退基时该形
                            // 是 cap 未生效（taffy percent 在 indefinite CB 塌），须
                            // 按 fill cap 下调——真 CB 声明基保持 R-k193 不介入防线。
                        } else if root.height > used + EPS {
                            root.height = used;
                            root.content_height = (used - frame_h).max(0.0);
                        } else if used > root.height + EPS {
                            let cap_artifact = if border_sizing { cb_h } else { cb_h + frame_h };
                            if (root.height - cap_artifact).abs() < EPS {
                                root.height = used;
                                root.content_height = (used - frame_h).max(0.0);
                            }
                        }
                    } else if height_clamp_dominant && root.height > target_border + EPS {
                        root.height = target_border;
                        root.content_height = (target_border - frame_h).max(0.0);
                    }
                } else if root.height > target_border + EPS {
                    root.height = target_border;
                    root.content_height = (target_border - frame_h).max(0.0);
                }
            }
        }
        // R-k219（css-sizing-4 §5.2 stretch-fit＋§5.3 margin 视零）：max-height:
        // stretch 视零域（CB 无轴装饰非 BFC，margin 折叠穿出＝不扣，block-height-001
        // plain div CB 形）——上方 decorated 段 cb_margin_counted_y 门整段跳过致
        // R-k193 else 钳臂不覆盖本域；converter R-k219 块轴 auto 后 taffy 返内容高
        //（旧 percent 双域退化 0＝001 cases 13-18 实证），本臂补全 CB 钳（视零语义
        // 无 margin 扣减）。decorated 域归上方 R-k193 else 臂（target_border 含
        // margin 扣减）；flex/grid item 归 fg_base 域不碰；float 归 float 域；
        // indefinite CB（外层 cb_h 门）stretch 视 auto 不钳（001 页注释同义）。
        // FIXME(csswg #11044)：视零域声明 margin＋border-box 形未分解，battery 域
        // 无线形，出现时拆。
        if !cb_margin_counted_y
            && matches!(style.max_height, LengthValue::Stretch)
            && !parent_is_flex_grid
            && matches!(root.float, FloatValue::None)
        {
            let frame_h = (root.height - root.content_height).max(0.0);
            let target = (cb_h + frame_h).max(frame_h);
            if root.height > target + EPS {
                root.height = target;
                root.content_height = (target - frame_h).max(0.0);
            }
        }
        // k225（css-sizing-4 §5.2 stretch-fit＋§5.3 margin 视零）：height 本体视零域
        // 臂（CB 无轴装饰非 BFC——两端 margin 折叠穿出 CB，margin-box = CB content，
        // border-box 目标 = cb_h 自身 frame 从 content 扣）。sizing walk R4086 臂写
        // resolved=cbh → content=cbh → 有 frame 盒 border-box = cbh+frame 顶过头
        //（block-height-004 案 1-5 got 106 = 100+6 直证）；无 frame 盒恰等 no-op
        //（011 outline 组 got 100 绿源不扰）。decorated 域归上方 per-edge 臂；
        // flex/grid 归 fg_base；float 归 float 域。
        if !cb_margin_counted_y
            && matches!(style.height, LengthValue::Stretch)
            && !parent_is_flex_grid
            && matches!(root.float, FloatValue::None)
            && root.height > cb_h + EPS
        {
            let frame_h = (root.height - root.content_height).max(0.0);
            root.height = cb_h;
            root.content_height = (cb_h - frame_h).max(0.0);
        }
    }

    // ===== 刀 k218（css-sizing-3 §5.2 transferred size + css-sizing-4 §5.2
    // stretch-fit + csswg #11006）：替换元素关键字尺寸终值权威臂 =====
    // taffy attr aspect_ratio（tree.rs R325 注入）以 border-box 基底双向反推——
    // 显式轴被覆写＋frame 双计（钉测 canvas attr 100×100 + min-h:stretch got
    // 110/120/210 形实证），交叉轴比传递全仓无臂。本臂对域盒从 CSS 声明＋CB ctx
    // ＋固有比全量重算最终 border 尺寸（taffy 中间伪影全部失效），全部内容空间
    // 口径（content ≥ 0 防线同 #stretch-negative）：
    // - 单轴 definite 解＝声明 px（box-sizing 折叠）或 stretch-fit（任一槽
    //   Stretch：水平 target=cb−h-margin 恒 margin-aware；垂直=cb−v-margin 仅
    //   cb_margin_counted_y、margin 声明值优先——R-k192 同口径）；
    // - 对轴 autoish（Auto/content 关键字）→ §5.2 transferred＝ratio×已解 content；
    //   px min/max 钳咬合后 §10.4 违约回传（keyword-sizes 页 61/64 形）；
    // - 双轴 indefinite → attr 固有兜底（HTML dimension attributes，58 形）。
    // 域门：replaced＋非 float/abs/flex-grid＋水平 WM（上方已 return 垂直）；比源
    // CSS aspect-ratio 有限正优先、attr 表回退，双缺即哑火（auto 布局域不越权）。
    // kill-switch ZW_REPLACED_KW_SIZES=0（独立于 k210 ZW_REPLACED_STRETCH_TRANSFER，
    // A/B 归因互不牵连）。
    if std::env::var("ZW_REPLACED_KW_SIZES").as_deref() != Ok("0")
        && root.is_replaced
        && matches!(root.float, FloatValue::None)
        && !root.is_absolute
        && !parent_is_flex_grid
    {
        let ratio = style.aspect_ratio.filter(|r| r.is_finite() && *r > 0.0).or_else(|| {
            replaced_intrinsic
                .and_then(|t| t.get(&node_id))
                .and_then(|&(iw, ih)| (iw > 0.0 && ih > 0.0).then_some(iw / ih))
        });
        if let Some(ratio) = ratio {
            let frame_w = (root.width - root.content_width).max(0.0);
            let frame_h = (root.height - root.content_height).max(0.0);
            let border_sizing = matches!(style.box_sizing, BoxSizingValue::BorderBox);
            // 声明 px → content 口径（box-sizing 折叠：border-box 声明剥 frame）。
            // 非有限 px（converter 对未设 min/max 槽写 Px(±inf) 哨兵——dbg 探针
            // minw/maxw/minh/maxh=Px(inf) 实证）＝无约束，返 None 同 auto。
            let px_content = |v: &LengthValue, frame: f32| -> Option<f32> {
                match v {
                    LengthValue::Px(p) if p.is_finite() => {
                        let c = if border_sizing { *p as f32 - frame } else { *p as f32 };
                        Some(c.max(0.0))
                    }
                    _ => None,
                }
            };
            // stretch-fit content 目标：水平恒 margin-aware（root margin 已落定值）；
            // 垂直 margin 声明值优先（taffy 折叠后可能放大，CSS §8.3.1 同 R-k192
            // 臂注）、cb_margin_counted_y=false（CB 无装饰且非 BFC root＝垂直 margin
            // 折叠穿出）时 margin 视零（css-sizing-4 §5.3，R-k192 同语义）——CB 声明
            // definite 高本身不受折叠影响，弃解会把声明 CB 域让给 attr 兜底（R-k192
            // 成果被打回实证：replaced-stretch-height-001 min-h:stretch CB .block
            // height:200px → 兜底 50×50 覆写）。
            let w_fit = cb_width.map(|cb| (cb - root.margin_left - root.margin_right - frame_w).max(0.0));
            // 垂直 margin 声明值解析：Px 直读；percent margin 基＝CB content inline
            // size（CSS2 §8.3）——taffy 布局值对 percent margin 缺 resolve（0 回退实
            // 证：aspect-ratio-2 withPctMargin 段 h_fit=20 margin 全零 → got 10）。
            let y_margin = |v: &LengthValue, root_v: f32| -> f32 {
                match v {
                    LengthValue::Px(p) => *p as f32,
                    LengthValue::Percentage(p) => cb_width.map(|cbw| *p as f32 / 100.0 * cbw).unwrap_or(root_v),
                    _ => root_v,
                }
            };
            let h_fit = cb_height.map(|cb| {
                let mh = if cb_margin_counted_y {
                    y_margin(&style.margin_top, root.margin_top) + y_margin(&style.margin_bottom, root.margin_bottom)
                } else {
                    0.0
                };
                (cb - mh - frame_h).max(0.0)
            });
            // 轴解析（content 口径）：demand（preferred px/stretch）→ floor（min 槽）
            // → cap（max 槽，min 胜 max 过约束）；(None, None)＝auto/关键字轴
            // indefinite 不越权（纯 px cap 的 auto 轴内容主导形不解）。kw_val＝
            // floor/cap 槽内容关键字的注入值（见调用点两遍求解注）。
            let is_kw = |v: &LengthValue| {
                matches!(
                    v,
                    LengthValue::MinContent | LengthValue::MaxContent | LengthValue::FitContent(_)
                )
            };
            let axis = |pref: &LengthValue,
                        min_v: &LengthValue,
                        max_v: &LengthValue,
                        fit: Option<f32>,
                        frame: f32,
                        kw_val: Option<f32>,
                        pct_base: Option<f32>|
             -> Option<f32> {
                let floor = if matches!(min_v, LengthValue::Stretch) {
                    fit
                } else if is_kw(min_v) {
                    kw_val
                } else {
                    px_content(min_v, frame)
                };
                let cap = if matches!(max_v, LengthValue::Stretch) {
                    fit
                } else if is_kw(max_v) {
                    kw_val
                } else {
                    px_content(max_v, frame)
                };
                let demand = px_content(pref, frame)
                    .or_else(|| {
                        // percent preferred 声明 definite 化（基＝CB 对应轴 content，
                        // CSS2 §10.5）：height:100% 对 definite CB 可解析 → kw width
                        // 的 transfer 基（intrinsic-percent-replaced-033 页锚：
                        // height:100% → 100 → w=transfer(100)，kw 槽 None 时 got 10）。
                        // 仅垂直轴（width percent 域 FIXME 未涉语料不扩）。
                        if let LengthValue::Percentage(p) = pref {
                            pct_base.map(|cb| (*p as f32 / 100.0 * cb).max(0.0))
                        } else {
                            None
                        }
                    })
                    .or(if matches!(pref, LengthValue::Stretch) {
                        fit
                    } else {
                        None
                    });
                match (demand, floor) {
                    (Some(d), f) => {
                        let v = d.max(f.unwrap_or(0.0));
                        Some(match cap {
                            Some(c) => v.min(c.max(f.unwrap_or(0.0))),
                            None => v,
                        })
                    }
                    (None, Some(f)) => Some(match cap {
                        Some(c) => f.min(c.max(f)),
                        None => f,
                    }),
                    (None, None) => None,
                }
            };
            // kw 注入两遍求解：第一遍 px-only（kw 槽 None）得对轴 definite 候选；
            // 第二遍把 floor/cap 槽 keyword 的语义值带入钳制（css-sizing-3 #sizing-values
            // min/max 约束 + csswg #11006：replaced 的 keyword floor/cap＝transfer(对轴
            // definite) / attr 固有——preferred 槽 keyword 走 transfer 段/attr 兜底既有
            // 路径不注入）。WPT 锚（keyword-sizes-on-replaced 页 class 注入 w:0/500）：
            // min-w:kw + h:50px → floor=transfer(50) 压过 0（21 型 got 10→60）；双 kw +
            // w:0 → floor=attr 100（22 型）；min-h:kw + h:0 → floor=attr 恒不 transfer
            //（68 型 got 10→110）；max-w:kw + h:kw → cap=attr（38 型 got 510→110）。
            let d_h0 = axis(
                &style.height,
                &style.min_height,
                &style.max_height,
                h_fit,
                frame_h,
                None,
                cb_height,
            );
            let attr_dim = replaced_intrinsic
                .and_then(|t| t.get(&node_id))
                .copied()
                .filter(|&(iw, ih)| iw > 0.0 && ih > 0.0);
            // 水平 floor/cap kw＝transfer(对轴 definite) else attr；垂直 floor/cap kw 同
            // 语义（css-sizing-3 §5.2 transferred + csswg #12333）：对轴（width）能解
            // definite 时按比传送 w/ratio——内容关键字自解固有宽（replaced 的
            // min/max-content inline size = natural inline size，fit-content 额外钳
            // stretch-fit 可用）；px/％/stretch 声明按各自口径解。解不出（width auto/
            // indefinite）回 attr ih。旧「attr 恒」仅 WPT 1:1 attr 案无区分度（
            // keyword-sizes-on-replaced 全页 canvas 100×100，transfer≡attr）——R3796
            // 域（非 1:1 + width kw + CSS ar）transfer=固有宽/ar≠attr：
            // replaced-element-048 canvas 100×50 + w:max-content + max-h:max-content +
            // ar:1 应 max-content h=100/1=100 钳 height 500（旧 attr 50 红透）。
            // 68 型（width auto）仍走 attr 兜底不翻（110×110 锚维持）。
            // https://drafts.csswg.org/css-sizing-3/#content-based-minimum
            let w_base = px_content(&style.width, frame_w)
                .or_else(|| match &style.width {
                    LengthValue::Percentage(p) => cb_width.map(|cb| (*p as f32 / 100.0 * cb).max(0.0)),
                    _ => None,
                })
                .or_else(|| matches!(style.width, LengthValue::Stretch).then_some(w_fit).flatten())
                .or_else(|| match &style.width {
                    LengthValue::FitContent(_) => attr_dim
                        .map(|(iw, _)| iw.min(w_fit.unwrap_or(f32::INFINITY)))
                        .filter(|v| *v > 0.0),
                    LengthValue::MinContent | LengthValue::MaxContent => attr_dim.map(|(iw, _)| iw),
                    _ => None,
                });
            let w_kw_val = d_h0.map(|hv| ratio * hv).or(attr_dim.map(|(iw, _)| iw));
            let h_kw_val = w_base.map(|wv| wv / ratio).or(attr_dim.map(|(_, ih)| ih));
            let mut w_c = axis(
                &style.width,
                &style.min_width,
                &style.max_width,
                w_fit,
                frame_w,
                w_kw_val,
                None,
            );
            let mut h_c = axis(
                &style.height,
                &style.min_height,
                &style.max_height,
                h_fit,
                frame_h,
                h_kw_val,
                cb_height,
            );
            // transfer 资格 vs §10.4 回算资格分离：transfer（写值）限 Auto/内容关键字
            // 声明轴——px 声明恒 definite、Stretch 声明由 CB/flex line 解或走 attr 兜底，
            // 被 ratio 传递覆写会打回既有成果（flex-item-height-003：canvas h:stretch +
            // w:100px 祖先 flex 容器 height:200px → transfer 100 覆写 flex line 200 实
            // 证）。§10.4 回算（对轴拉齐）保留原 autoish 语义（仅 px definite 声明轴
            // 不回算）——Stretch 声明 CB indef 域可被拉齐（案 61：h:stretch indef +
            // max-w:50px 钳 w 后 §10.4 回传 h=50）。
            let w_autoish = !matches!(style.width, LengthValue::Px(_));
            let h_autoish = !matches!(style.height, LengthValue::Px(_));
            let w_transferable = w_autoish && !matches!(style.width, LengthValue::Stretch);
            let h_transferable = h_autoish && !matches!(style.height, LengthValue::Stretch);
            // §5.2 transferred：单轴 definite + 对轴 transferable → ratio×content。
            if w_transferable && w_c.is_none() {
                if let Some(hv) = h_c {
                    w_c = Some(ratio * hv);
                }
            }
            if h_transferable && h_c.is_none() {
                if let Some(wv) = w_c {
                    h_c = Some(wv / ratio);
                }
            }
            // 双轴 indefinite → attr 固有兜底（HTML dimension attributes）。宽主导按
            // ratio 拉齐高——CSS aspect-ratio 声明比优先于 attr 固有比（replaced-
            // element-044 页锚：attr 50×25 + aspect-ratio:1 → 兜底 (50,25) 违声明比，
            // §10.4 钳段只在 floor/cap 咬合时回传不覆盖此形；ratio==attr 比时恒等
            //（kw 页 6-8 形 (100,100) 不变）。
            if w_c.is_none() && h_c.is_none() {
                if let Some(&(iw, _ih)) = replaced_intrinsic.and_then(|t| t.get(&node_id)) {
                    if iw > 0.0 && _ih > 0.0 {
                        w_c = Some(iw);
                        h_c = Some(iw / ratio);
                    }
                }
            }
            // min/max px 钳咬合（transferred/attr 值上；轴解析已含同式钳＝幂等）
            // ＋§10.4 违约回传：被钳值改变且对轴 autoish → 对轴按比回传。
            if let Some(w) = w_c {
                let floor = if matches!(style.min_width, LengthValue::Stretch) {
                    w_fit
                } else {
                    px_content(&style.min_width, frame_w)
                };
                let cap = if matches!(style.max_width, LengthValue::Stretch) {
                    w_fit
                } else {
                    px_content(&style.max_width, frame_w)
                };
                let v = w.max(floor.unwrap_or(0.0));
                let v = match cap {
                    Some(c) => v.min(c.max(floor.unwrap_or(0.0))),
                    None => v,
                };
                if (v - w).abs() > EPS && h_autoish && h_c.is_some() {
                    h_c = Some(v / ratio);
                }
                w_c = Some(v);
            }
            if let Some(h) = h_c {
                let floor = if matches!(style.min_height, LengthValue::Stretch) {
                    h_fit
                } else {
                    px_content(&style.min_height, frame_h)
                };
                let cap = if matches!(style.max_height, LengthValue::Stretch) {
                    h_fit
                } else {
                    px_content(&style.max_height, frame_h)
                };
                let v = h.max(floor.unwrap_or(0.0));
                let v = match cap {
                    Some(c) => v.min(c.max(floor.unwrap_or(0.0))),
                    None => v,
                };
                if (v - h).abs() > EPS && w_autoish && w_c.is_some() {
                    w_c = Some(ratio * v);
                }
                h_c = Some(v);
            }
            // 终值覆写（EPS 防抖：既有臂已解出的同值不 dirty；双 Some＝本臂有解）。
            if let (Some(w), Some(h)) = (w_c, h_c) {
                let new_w = w + frame_w;
                let new_h = h + frame_h;
                if (root.width - new_w).abs() > EPS || (root.height - new_h).abs() > EPS {
                    root.width = new_w;
                    root.content_width = w.max(0.0);
                    root.height = new_h;
                    root.content_height = h.max(0.0);
                }
            }
        }
    }
}

/// R-k191（css-sizing-4 #sizing-values abspos 域）：abspos 盒 width/height 槽 stretch
/// 声明的声明驱动补差。首段 walk（[`apply_stretch_fit_adjustments`]）对 abspos/fixed
/// 断链跳过——包含块是 positioned 祖先，其 ctx 尺寸不可用；R4238（sizing walk）把
/// abspos 的 stretch 转 taffy auto → 塌缩 shrink-to-fit（stretch-inline-size-002 系
/// 18 案全红实证）。本 walk 独立携带 CB 上下文：
/// - CB padding-box 物理两轴按 CB 声明 Px 重算（abspos 的包含块 = CB padding box，
///   CSS2 §10.1；垂直 CB 盒树 bw/bh 轴转置缺陷——trace vlr cb bw=60/bh=50 应为
///   46/60——taffy 往返值不可作 stretch 基）；
/// - 元素 style.width/height 槽保持逻辑值（trace：垂直盒 width=Stretch
///   h=Px(20)），物理轴按元素 WM 映射：inline 槽 = 垂直盒的物理高度轴；
/// - margin/inset 槽已物理规范化，直读物理轴分量；
/// - 单 definite inset（含端侧形：改尺寸后保边同步位移）与双 auto 形可修正；
///   双 definite（过约束，taffy 已解）与 fixed（视口 CB 域）跳过挂账；
/// - CB 任一分量（width/height/四 padding）非 Px → ctx None → 保留
///   indefinite-CB 的 auto 回落（abspos-stretch-indefinite-cb 口径）。
#[derive(Clone, Copy)]
pub(super) struct AbsposSpecCbCtx {
    /// CB padding-box 物理宽（声明计算）。
    pad_w: f32,
    /// CB padding-box 物理高（声明计算）。
    pad_h: f32,
    /// CB 物理 start 侧 border（x/y 轴）——taffy 把 CB border 计入 abspos loc（R1398
    /// 事后减除同一污染），本 pass 在 R1398 之前运行，双 auto inset 静态位基（rel）
    /// 须自行扣除。
    cb_bl: f32,
    cb_bt: f32,
}

pub(super) fn apply_abspos_stretch_fit_adjustments(root: &mut LayoutBox, styles: &HashMap<NodeId, ComputedStyle>) {
    apply_abspos_stretch_fit_adjustments_inner(root, styles, None, 0.0, 0.0, 0.0, 0.0, true);
}

// 几何元组束参数（rel/base 双对 + ctx）——打包反失可读性，allow 同 abspos.rs
// inner_m 先例。
#[allow(clippy::too_many_arguments)]
fn apply_abspos_stretch_fit_adjustments_inner(
    root: &mut LayoutBox,
    styles: &HashMap<NodeId, ComputedStyle>,
    spec_cb: Option<AbsposSpecCbCtx>,
    // 本盒 border-box 原点相对「当前 CB padding-box 原点」的偏移（双 auto inset
    // 的静态位基）。盒坐标约定：child.x/y = 相对父 padding-box 原点
    //（hit_test child_origin 同口径）。
    rel_x: f32,
    rel_y: f32,
    // 本盒**父容器 content 原点**相对当前 CB padding-box 原点的偏移（物理轴，纯
    // 布局值累积——无 taffy loc 污染）。首流位双 auto inset 的静态位基（first-
    // in-flow 注）。
    base_x: f32,
    base_y: f32,
    // 本盒是父容器首个 in-flow 位（前置无 in-flow 兄弟）——双 auto inset 静态位
    // 按 content 流原点解（css-position-3 §static-position，块方向无关）。
    first_in_flow: bool,
) {
    if root.is_absolute && !root.is_fixed {
        let style = root.node_id.and_then(|id| styles.get(&id));
        if let (Some(cb), Some(style)) = (spec_cb, style) {
            apply_abspos_stretch_arm(root, style, cb, rel_x, rel_y, base_x, base_y, first_in_flow);
        }
    }
    // 子级 ctx 传播：本盒 positioned（fixed/absolute/relative/sticky）→ 成为 abspos
    // 子树的新 CB，ctx 按本盒声明重算；static 盒沿继承外层 ctx。
    let cb_here = root
        .node_id
        .and_then(|id| styles.get(&id))
        .filter(|cs| !matches!(cs.position, PositionValue::Static))
        .and_then(abspos_spec_cb_ctx);
    let child_cb = cb_here.or(spec_cb);
    // 子偏移：本盒成为新 CB 时子坐标已是相对新 CB padding-box 原点（child.x/y
    // 语义），归零重计；否则沿累加（父 border+padding + child.x/y）。
    let dx = root.border_left + root.padding_left;
    let dy = root.border_top + root.padding_top;
    // 首流位扫描：前置兄弟全 OOF（absolute/fixed）→ 本盒静态位在 content 流原点。
    // float 占位计入（静态位随 float 避让），视作 in-flow 保守处理。
    let mut seen_in_flow = false;
    for child in &mut root.children {
        let child_first_in_flow = !seen_in_flow;
        if !(child.is_absolute || child.is_fixed) {
            seen_in_flow = true;
        }
        // base：CB 本身（cb_here）→ content 原点 = 自 padding（其 padding 盒基为 0，
        // 坐标系切换点——CB 自身 margin/border 在坐标空间外）；static 盒 → 沿链累
        // start 侧 margin+border+padding（margin 同计：taffy loc 经 margin 盒携带，
        // content 原点在 margin+border+padding 之后）。
        // grid 容器 CB（css-grid-1 §10.1 abspos grid 子）：静态位矩形 = 容器
        // padding box（空 0×0 area 锚 padding box 起角）——基 = padding 原点（0），
        // 非 block 容器的 content 原点（stretch-inline-size-001 grid 变体双 auto
        // inset 期望 55=padding-box 全宽；content 原点基误扣 padding → 50）。
        // flex 容器仍 content 原点（css-flexbox-1 §4.1 content box 起点）。
        let is_grid_cb = root
            .node_id
            .and_then(|id| styles.get(&id))
            .is_some_and(|cs| matches!(cs.display, DisplayValue::Grid | DisplayValue::InlineGrid));
        let (crx, cry, cbx, cby) = if cb_here.is_some() {
            if is_grid_cb {
                (child.x, child.y, 0.0, 0.0)
            } else {
                (child.x, child.y, root.padding_left, root.padding_top)
            }
        } else {
            (
                rel_x + dx + child.x,
                rel_y + dy + child.y,
                base_x + root.margin_left + dx,
                base_y + root.margin_top + dy,
            )
        };
        apply_abspos_stretch_fit_adjustments_inner(child, styles, child_cb, crx, cry, cbx, cby, child_first_in_flow);
    }
}

/// 按声明 Px 计算 CB padding-box 物理尺寸。任一分量（width/height/四 padding）非
/// definite Px → None（保守跳过该 CB 域）。style.width/height 槽为逻辑值：水平 CB
/// 物理宽 = inline-size（width 槽）；垂直 CB 块轴 = 物理水平，物理宽 = block-size
///（height 槽）。padding 槽已物理规范化，直读。
pub(super) fn abspos_spec_cb_ctx(cs: &ComputedStyle) -> Option<AbsposSpecCbCtx> {
    fn px(v: &LengthValue) -> Option<f32> {
        if let LengthValue::Px(v) = v {
            Some(*v as f32)
        } else {
            None
        }
    }
    let w = px(&cs.width)?;
    let h = px(&cs.height)?;
    let pt = px(&cs.padding_top)?;
    let pr = px(&cs.padding_right)?;
    let pb = px(&cs.padding_bottom)?;
    let pl = px(&cs.padding_left)?;
    let (pad_w, pad_h) = if cs.writing_mode.is_vertical_block_flow() {
        (h + pl + pr, w + pt + pb)
    } else {
        (w + pl + pr, h + pt + pb)
    };
    // border 非 Px（em/%）→ 0 回退：静态位基少扣该分量。FIXME: 非 Px border CB
    // 域的污染量按使用值解析。
    let cb_bl = px(&cs.border_left_width).unwrap_or(0.0);
    let cb_bt = px(&cs.border_top_width).unwrap_or(0.0);
    Some(AbsposSpecCbCtx {
        pad_w,
        pad_h,
        cb_bl,
        cb_bt,
    })
}

/// R-k191 补差臂（css-sizing-4 #sizing-values + CSS2 §10.3.7/§10.6.5 约束式）：
/// abspos 盒 stretch 轴的 border-box = CB padding-box 物理轴 − 该轴 definite inset
/// − 两物理 margin（left + ml + border-box + mr + right = padding-box 的填充解；
/// inset 起点为 padding-box 边）。元素自身 frame（border+padding）不减——约束式
/// 作用在 border-box（stretch-inline-size-002 assert：55 = 60 − margin 5 直证）；
/// content 下限 max(frame) 同 #stretch-negative（「stretch sizes can't result in a
/// negative content size」）。端侧 definite inset：taffy 以旧尺寸定位的右/下锚边
/// 需保边同步位移（x/y += old − new）。双 auto inset：静态位伸到 padding-box
/// 远端——基按首流位二分：前置无 in-flow 兄弟 → 父链 content 原点（base，纯
/// 布局值无污染，块方向无关——taffy 对垂直-rl 容器静态位物理左缘锚定盲区，同
/// R4155b static 臂口径；stretch-alias-inline-size-001 电池验证形）；否则沿旧
/// rel − CB border 口径（FIXME 见臂内注）。仅写与 taffy 结果差超 EPS 的轴。
/// R-k192：槽域扩到 min/max（floor/cap 语义，同 target 公式）——min 臂从同轴
/// size 槽 Px 声明恢复需求 border-box 后重钳到正确地板（taffy percent floor 按
/// padding-box 顶高 used、布局值不可反推需求），size 槽非 Px 保守跳过；max 臂
/// 无条件下钳。
#[allow(clippy::too_many_arguments)]
fn apply_abspos_stretch_arm(
    root: &mut LayoutBox,
    style: &ComputedStyle,
    cb: AbsposSpecCbCtx,
    rel_x: f32,
    rel_y: f32,
    base_x: f32,
    base_y: f32,
    first_in_flow: bool,
) {
    const EPS: f32 = 0.01;
    let px = |v: &LengthValue| -> Option<f32> {
        if let LengthValue::Px(v) = v {
            Some(*v as f32)
        } else {
            None
        }
    };
    let vert = style.writing_mode.is_vertical_block_flow();
    // 槽序 [width 槽=inline, height 槽=block]；物理轴映射：inline = 水平盒 X /
    // 垂直盒 Y，block 相反。R-k192：min/max 槽同公式不同应用式（floor/cap）。
    #[derive(Clone, Copy, PartialEq)]
    enum AbsposSlotKind {
        Body,
        Min,
        Max,
    }
    let slots = [
        (true, matches!(style.width, LengthValue::Stretch), AbsposSlotKind::Body),
        (
            false,
            matches!(style.height, LengthValue::Stretch),
            AbsposSlotKind::Body,
        ),
        (
            true,
            matches!(style.min_width, LengthValue::Stretch),
            AbsposSlotKind::Min,
        ),
        (
            false,
            matches!(style.min_height, LengthValue::Stretch),
            AbsposSlotKind::Min,
        ),
        (
            true,
            matches!(style.max_width, LengthValue::Stretch),
            AbsposSlotKind::Max,
        ),
        (
            false,
            matches!(style.max_height, LengthValue::Stretch),
            AbsposSlotKind::Max,
        ),
    ];
    for (inline_slot, declared, kind) in slots {
        if !declared {
            continue;
        }
        let phys_x = if inline_slot { !vert } else { vert };
        // 该物理轴的 definite inset（Px 门：% / calc → 保守跳过）；双 definite =
        // 过约束（taffy 已解域）跳过。
        let (neg, pos) = if phys_x {
            (px(&style.left), px(&style.right))
        } else {
            (px(&style.top), px(&style.bottom))
        };
        // 双 auto inset：stretch 从静态位伸到 padding-box 远端（CSS2 §10.3.7
        // 静态位解）——基 = 本盒静态位偏移（rel，原点相对 CB padding-box），
        // 同 R4155b static 臂口径（far − 静态位 − 两 margin）。
        let mut inset_px = 0.0;
        let mut inset_at_end = false;
        let mut inset_static = false;
        match (neg, pos) {
            (None, None) => inset_static = true,
            (Some(v), None) => inset_px = v,
            (None, Some(v)) => {
                inset_px = v;
                inset_at_end = true;
            }
            // R-k193：双 definite inset 的 min/max 槽放行——taffy percent floor/
            // cap 按 padding-box 对齐不含 margin（min 页 abspos 段 got 70/60、
            // max 页 got 65 vs 期望 55 实证），约束式解 = padding-box − 两 inset
            // − 两 margin（两端 definite，起点锚 start，CSS2 §10.3.7 过约束忽略
            // end，无端侧位移）。body 槽保持跳过（taffy/R4155b 已解域，
            // k191/k192 绿源）。
            (Some(s), Some(e)) if kind != AbsposSlotKind::Body => inset_px = s + e,
            (Some(_), Some(_)) => continue,
        }
        // 物理 margin 直读盒布局值（abspos 无折叠；converter 已物理规范化）。
        let (m_sum, pad, old, frame) = if phys_x {
            (
                root.margin_left + root.margin_right,
                cb.pad_w,
                root.width,
                (root.width - root.content_width).max(0.0),
            )
        } else {
            (
                root.margin_top + root.margin_bottom,
                cb.pad_h,
                root.height,
                (root.height - root.content_height).max(0.0),
            )
        };
        // 静态位基扣 CB start 侧 border（taffy loc 污染，R1398 同源；见 ctx 字段注）。
        // 首流位（css-position-3 §static-position）：前置无 in-flow 兄弟的盒，静态位 =
        // 容器 content 流原点（双边距缘贴 content 缘，块方向/书写模式无关）——基取父链
        // content 原点（base，纯布局值无污染）。taffy 对垂直-rl 容器的 abspos 静态位按
        // 物理左缘 + margin-left 锚定（块方向盲），child.x 不再可靠
        //（stretch-block-size-003 vrl：ml−bl=1 幢基，vlr 仅因 ml==bl 巧合绿）。
        // FIXME: 非首流位盒仍用 child.x 近似——前置 in-flow 兄弟的块向占位未按书写
        // 模式方向重放（taffy 同源盲区）。
        let static_rel = if inset_static && first_in_flow {
            if phys_x { base_x } else { base_y }
        } else if phys_x {
            rel_x - cb.cb_bl
        } else {
            rel_y - cb.cb_bt
        };
        let target = (pad - inset_px - if inset_static { static_rel } else { 0.0 } - m_sum).max(frame);
        // R-k192 min/max floor/cap 语义（body = 填充替换）。min 臂从同轴 size 槽
        // Px 声明恢复需求 border-box——taffy percent floor 已按 padding-box 顶高
        // used（stretch-min-inline-001 abspos 段 got 70 vs 期望 55 实证），布局值
        // 不可反推需求；size 槽非 Px 保守跳过。max 臂无条件下钳（taffy 错 cap 顶
        // 高形与需求天然超 cap 形的正确解同为 cap）。
        let new = match kind {
            AbsposSlotKind::Body => Some(target),
            AbsposSlotKind::Min => {
                let size_slot = if inline_slot { &style.width } else { &style.height };
                px(size_slot).map(|v| (v + frame).max(target))
            }
            AbsposSlotKind::Max => (old > target + EPS).then_some(target),
        };
        let Some(new) = new else {
            continue;
        };
        if (old - new).abs() <= EPS {
            continue;
        }
        if phys_x {
            root.width = target;
            root.content_width = (target - frame).max(0.0);
            if inset_at_end {
                root.x += old - target;
            }
        } else {
            root.height = target;
            root.content_height = (target - frame).max(0.0);
            if inset_at_end {
                root.y += old - target;
            }
        }
    }
}

/// R4136（css-values-4 §calc + css-sizing-3 #intrinsic-sizes）：calc(P% ± Npx) margin
/// 的 px 部分补齐。
///
/// convert 层对 margin 的 calc 只保留百分比部分（`convert_length_to_lpa`：P% ± Npx →
/// Percent(P%)），px 偏移量静默丢失——`margin-left: calc(10% + 100px)` 渲染为纯 10%
///（探针实证：400px 容器内绿块 x=40，应 140）。taffy LPA 无 calc 组合表示（本地版仅
/// Opaque calc 指针，未接线），故与 [`apply_calc_size_adjustments`] 同法：布局后按
/// 实际容器尺寸补 px 差。
///
/// 块流语义（仅块级子；inline 子的水平 margin 属 IFC advance 域，此处理免误伤）：
/// - `margin-left` px 部分 → 子盒 x 平移（不推后续兄弟——块流中 margin-left 只影响自身位）；
/// - `margin-top` px 部分 → 子盒 y 平移 + **全部后续 in-flow 兄弟同平移**
///   （块流中 margin-top 计入兄弟间距）；`margin-bottom` px 部分只影响后续兄弟，
///   不改自身——同 `margin-top` 臂合并处理（对后续兄弟加 top+bottom px 合差）。
///
/// taffy 已把百分比部分应用到同一字段，故 diff = px 部分本身（% 基准 = 父内容宽/高）。
/// calc 树是否含 min()/max()/clamp() 数学函数节点（k237 used 期全式求值臂判据）。
fn calc_expr_has_min_max_clamp(expr: &zero_css_parser::values::CalcExpr) -> bool {
    use zero_css_parser::values::CalcExpr;
    match expr {
        CalcExpr::Min(_) | CalcExpr::Max(_) | CalcExpr::Clamp { .. } => true,
        CalcExpr::BinaryOp(l, _, r) => calc_expr_has_min_max_clamp(l) || calc_expr_has_min_max_clamp(r),
        CalcExpr::UnaryOp(_, inner) => calc_expr_has_min_max_clamp(inner),
        CalcExpr::BinaryMathOp(_, a, b) => calc_expr_has_min_max_clamp(a) || calc_expr_has_min_max_clamp(b),
        _ => false,
    }
}

pub(super) fn apply_calc_margin_adjustments(root: &mut LayoutBox, styles: &HashMap<NodeId, ComputedStyle>) {
    for i in 0..root.children.len() {
        let (px_left, px_top, px_bottom) = {
            let child = &root.children[i];
            let Some(node_id) = child.node_id else {
                continue;
            };
            let Some(style) = styles.get(&node_id) else {
                continue;
            };
            // 块级子才走块流 margin 语义；float/absolute/fixed 脱流不动。
            if !child.is_block_level || child.is_absolute || child.is_fixed || !matches!(child.float, FloatValue::None)
            {
                continue;
            }
            // 数学函数（min/max/clamp）含 % 形 used 期全式求值基 = 本父 content
            // 宽（margin-% 基准，CSS2 §8.3 四属性一律相对包含块 inline size）；
            // converter 侧 extract_calc_percentage 对数学函数形返 None（taffy 基
            // 0），diff = 全式值。求值公式与 gCS margin echo
            //（engine computed_style_margins 同 parent_length 基）同源。
            // https://drafts.csswg.org/css-values-4/#comp-func
            let cb_width = f64::from(root.content_width);
            let font_size_px = zero_style_system::computed::resolve_length(
                &style.font_size,
                zero_style_system::computed::ROOT_FONT_SIZE,
                None,
                None,
            );
            let calc_px = |value: &LengthValue| -> Option<f64> {
                let LengthValue::Calc(expr) = value else {
                    return None;
                };
                if calc_expr_has_min_max_clamp(expr) {
                    let ctx = zero_css_parser::values::CalcContext {
                        parent_length: Some(cb_width),
                        font_size: Some(font_size_px),
                        ..Default::default()
                    };
                    return zero_css_parser::values::eval_calc_with_context(expr, &ctx);
                }
                extract_calc_percentage_and_offset(expr).map(|(_, px)| px)
            };
            let px_left = calc_px(&style.margin_left).unwrap_or(0.0);
            let px_top = calc_px(&style.margin_top).unwrap_or(0.0);
            let px_bottom = calc_px(&style.margin_bottom).unwrap_or(0.0);
            (px_left, px_top, px_bottom)
        };
        if px_left == 0.0 && px_top == 0.0 && px_bottom == 0.0 {
            continue;
        }
        let child = &mut root.children[i];
        child.x += px_left as f32;
        child.y += px_top as f32;
        // 后续 in-flow 兄弟：margin-top px 差已含在自身 y 平移；兄弟位移 = top+bottom px
        //（taffy 用 % 部分折叠了兄弟间距，px 差需补到所有后续兄弟）。
        let sibling_shift = (px_top + px_bottom) as f32;
        if sibling_shift != 0.0 {
            for sibling in root.children.iter_mut().skip(i + 1) {
                sibling.y += sibling_shift;
            }
        }
    }
    for child in &mut root.children {
        apply_calc_margin_adjustments(child, styles);
    }
}

/// R699（CSS §10.5.1）：非 BFC 块级元素 `height:auto` 且 `overflow` 计算为 `visible`
/// 时，高度只计入 **in-flow** 子元素的 border-box，浮动子元素与绝对定位子元素被
/// **显式忽略**。taffy 把 float 当 in-flow block 计入父 content height，致
/// `#div1{height:auto;overflow:visible} > div{float;left;height:1in}` 的父被撑到 96px
/// （应 0；float 溢出但本例 float 无背景故不可见 → 应「无红」）。
///
/// 自底向上（后序）重算：先递归子元素（子高度修正后再算父，级联自然传播）。仅对
/// `style.height == Auto` 且非 BFC（[`establishes_bfc`]）的块级元素生效——BFC 父
/// （overflow!=visible / flow-root / flex / grid / table 等）**包含**浮动，其高度不受
/// 此规则影响。重算值 = in-flow 子元素（非 float、非 abspos）border-box 底边相对
/// 父内容盒顶的最大值（无 in-flow 子元素 → 0）。
pub(super) fn exclude_floats_from_non_bfc_auto_height(
    box_node: &mut LayoutBox,
    styles: &HashMap<NodeId, ComputedStyle>,
) {
    // 后序：先修正子元素，父级重算时读到的是已修正的子高度。
    for child in &mut box_node.children {
        exclude_floats_from_non_bfc_auto_height(child, styles);
    }
    // 仅 height:auto（内容决定型）非 BFC 块级元素。
    let is_auto_height = box_node
        .node_id
        .and_then(|id| styles.get(&id))
        .is_some_and(|s| matches!(s.height, LengthValue::Auto));
    if !is_auto_height || crate::margin_collapse::establishes_bfc(box_node) {
        return;
    }
    // R4150（css-flexbox-1 §4）：flex/grid item 建立独立格式化上下文（R-k520 起
    // establishes_bfc 直接收 is_flex_grid_item 臂）——包含浮动，auto 高度计入 float
    // 子（flex-item-max-width-min-content-002：item 含 2 float 100×50 竖排，h 应 100，
    // 旧按 §10.5.1 排除 float 收缩到 0）。
    // CSS §10.5.1：取 in-flow 子元素 border-box 底边最大值（相对父内容盒顶）。
    // child.y 为子元素 border-box 顶相对父内容盒顶（taffy 已含 margin 折叠后的偏移），
    // 不含子元素 margin-bottom（末子 margin-bottom 与父折叠/悬挂，不计入高度）。
    // ★ 关键守卫：仅当存在 float 子元素时才重算——无 float 时 taffy 的 content_height
    // 已正确（max(child.y+child.height) 公式对负 margin / margin 折叠不精确，无 float 时
    // 强行覆写会误收缩非 float 用例，如 root-box-001 的 p{margin:-1em}）。
    let mut extent: f32 = 0.0;
    let mut has_in_flow = false;
    let mut has_float_child = false;
    for child in &box_node.children {
        let is_float = !matches!(child.float, FloatValue::None);
        let is_abspos = child.is_absolute || child.is_fixed;
        if is_float {
            has_float_child = true;
            continue;
        }
        if is_abspos {
            continue;
        }
        has_in_flow = true;
        extent = extent.max(child.y + child.height);
    }
    if !has_float_child {
        return;
    }
    // R1318 §8.3.1 containment：本容器有正 clearance 被应用 → cleared 元素的 collapse-
    // through 链不与父 bottom 折叠（留父内）。容器高度已由 adjust_float_positions 的
    // containment 计算确定（flow_bottom + contained chain），此处「float 不计高度」的
    // max(child.y+h) 收缩会误覆盖 contained 高度（如 margin-collapse-clear-012 应 200
    // 被收缩成 181）。跳过，让 containment 值生效。
    if box_node.had_clearance {
        return;
    }
    // 无 in-flow 子元素 → 0；否则 in-flow border-box 底边最大值。
    let new_content_h = if has_in_flow { extent.max(0.0) } else { 0.0 };
    let pb = box_node.padding_top + box_node.padding_bottom + box_node.border_top + box_node.border_bottom;
    // 仅当当前内容高确实被 float 撑高时收紧。
    if new_content_h + 0.5 < box_node.content_height {
        // R5396（R5109 对称臂）：clearance 相关容器（clearance_active 已置位）的
        // float 排除收缩同样须记录缩减量——祖先盒（td）按 taffy 期子 extent 计高，
        // 不传播则残留泄漏段露红底（margin-collapse-125 的 td 高 134 应 102）。
        // 与 adjust_float_positions 收缩臂同门；kill-switch 关断保持纯 float 收缩
        // 不记录的旧行为。
        let shrink = box_node.content_height - new_content_h;
        box_node.content_height = new_content_h;
        box_node.height = new_content_h + pb;
        if box_node.clearance_active && *crate::float_positioning::CLEAR_EMPTY_CHAIN_ABSORB {
            box_node.clearance_extent_reduction += shrink;
        }
    }
}

/// R5399（CSS 2.1 §10.6.7）：BFC root（flow root / float）auto 高的**终末 float 包含
/// grow-only 补扩**——step 5 `recompute_bfc_auto_height`（float_positioning.rs）跑时
/// float 子内容高尚未物化（R3787：taffy 对 float 叶子内容高欠计、子树未终化），其
/// 「空块子 collapse-through 折叠 mb」臂（R4069）把未测量 float 子按空块折叠 →
/// BFC root 高塌 0（floats-145：float div 内唯一子为 float span，outer h=0 应
/// 120=行高 90+mb 30，蓝色背景整体缺失）。float 高在 step 6+ inline 终化物化后
/// 无人重访 BFC 祖先。本 pass 后序遍历（子高先于父定谳），对 flow-root/float 的
/// auto 高容器做只增不缩的 max 补扩：content_height < float 子 margin-box 底边时抬到
/// 该底边。只增不缩：非 BFC 容器的排除收缩语义归 step 5.2
/// `exclude_floats_from_non_bfc_auto_height`（本 pass 谓词与之互补，不重叠）；豁免面
/// 镜像 step 5 重算（abspos/fixed、replaced、flex item、contain:size、multicol）。
/// kill-switch `ZW_BFC_FLOAT_CONTAIN_LATE=0` 回退（default-on）。
pub(super) fn bfc_float_containment_late(box_node: &mut LayoutBox) {
    static BFC_FLOAT_CONTAIN_LATE: OnceLock<bool> = OnceLock::new();
    let enabled =
        *BFC_FLOAT_CONTAIN_LATE.get_or_init(|| std::env::var("ZW_BFC_FLOAT_CONTAIN_LATE").as_deref() != Ok("0"));
    for child in &mut box_node.children {
        bfc_float_containment_late(child);
    }
    if !enabled
        || !box_node.declared_height_auto
        || box_node.is_absolute
        || box_node.is_fixed
        || box_node.is_replaced
        || box_node.is_flex_grid_item
        || box_node.has_size_containment
        || box_node.is_multicol
        || !(box_node.is_flow_root || !matches!(box_node.float, zero_css_parser::values::FloatValue::None))
    {
        return;
    }
    let float_bottom = box_node
        .children
        .iter()
        .filter(|c| !matches!(c.float, zero_css_parser::values::FloatValue::None) && !c.is_absolute && !c.is_fixed)
        .fold(0.0f32, |max_y, c| max_y.max(c.y + c.height + c.margin_bottom));
    if float_bottom > box_node.content_height + 0.5 {
        box_node.content_height = float_bottom;
        let new_total = float_bottom
            + box_node.padding_top
            + box_node.padding_bottom
            + box_node.border_top
            + box_node.border_bottom;
        if new_total > box_node.height {
            box_node.height = new_total;
        }
    }
}

/// R1319 §8.3.1 containment 兄弟位移：`adjust_float_positions` 的 containment 已把 cleared
/// 元素的 trailing collapse-through 链含入其 content_height（不泄漏到自身 margin_bottom）。
/// 但 taffy 在 containment 之前已按「泄漏的 mb」定位了后续兄弟，致后续兄弟偏低（如
/// margin-collapse-clear-012 的 #next-yellow 实测 @281 应 @201，泄漏 ~80px）。
///
/// 本 pass 后序遍历：对每个 `had_clearance` 子（containment 容器），把其**后续 in-flow
/// 兄弟**上移「泄漏量」=（首后续兄弟 y − contained border-box bottom − 首后续兄弟 mt），
/// R1398：修正 abspos 元素的 CB-border 偏移。
///
/// CSS §10.1.4：abspos 的 containing block 是最近 positioned 祖先的 **padding box**。
/// 但 taffy 0.12 把祖先 **border** 计入 abspos 的 location（loc.x = inset + 祖先 border，
/// 实测 semi-replaced-stretch-button：loc.x=6 = inset 3 + cb border 3，应 3）→ abspos 元素
/// 整体偏移祖先 border 宽度。border:0 时无偏移故此前未暴露。
///
/// 本 pass 对**直接 abspos 子**（其 CB 即本盒，本盒须为 positioned）减去本盒 border_left/top。
/// 深层 abspos（box-tree 父 ≠ positioned 祖先）不在本 pass 处理范围（须 positioned 祖先追踪，
/// 留多 session）。env `ZW_ABSPOS_CB_BORDER=0` 关闭（kill-switch，default-on）。
///
/// 注：仅修 loc。abspos stretch 尺寸（width/height:auto + 双向 inset）虽同源（taffy 按
/// border-box CB 多算 border），但 R1399 A/B 证 chromium 对真实 form-control 案也按 border-box
/// stretch（spec-purist padding-box 修正反致 semi-replaced-input/other 微退），故不改。
/// R3905（CSS2 §10.3.7）：horizontal-tb + direction:rtl 包含块中，inset 全 auto 的
/// absolute 元素静态位置镜像——左缘贴 CB 右缘（x = CB content right − margin-box 宽），
/// 非 taffy 默认的 LTR 左贴。taffy 对全-auto inset abspos 按文档序静态位（LTR 语义）定位。
/// 仅 horizontal-tb（vertical 模式由 fix_vertical_mode_abs_pos 轴交换处理）。
/// driving: CSS2/positioning absolute-non-replaced-width-002/005/012（rtl CB + 全 auto inset，
/// 蓝方块应右上非左上）。
/// R3930：rtl 静态位上下文扩至**流父**——static position 由静态位置所在 flow 父的
/// direction 决定（§10.3.7 static position 定义），非 positioned 的 rtl 流父（body rtl
/// 直接包 abspos，width-021~024）同样镜像；镜像 x 的可用宽取该流父 content 宽
///（abspos 脱流后流父即其静态位置参照，与 R3905 positioned CB 的 content_width 同义）。
pub(super) fn fix_rtl_abspos_static_position(root: &mut LayoutBox, styles: &HashMap<NodeId, ComputedStyle>) {
    use zero_css_parser::values::{LengthValue, PositionValue};
    use zero_style_system::property::types::DirectionValue;
    fn walk(box_node: &mut LayoutBox, styles: &HashMap<NodeId, ComputedStyle>, cb_rtl: bool, cb_content_width: f32) {
        // R3930：rtl 上下文按本盒 direction 判定（positioned CB 或 rtl 流父均建立），
        // 可用宽 = 本盒 content 宽。positioned 盒是 abspos 子的 CB；非 positioned 盒仅
        // 提供静态位置参照（其内 abspos 的真实 CB 仍是视口/positioned 祖先，但全 auto
        // inset 的静态位锚定参照是 flow 父）。
        let self_rtl = box_node.node_id.and_then(|id| styles.get(&id)).is_some_and(|s| {
            matches!(s.direction, DirectionValue::Rtl)
                && matches!(s.writing_mode, zero_style_system::WritingModeValue::HorizontalTb)
        });
        let self_positioned = box_node.node_id.and_then(|id| styles.get(&id)).is_some_and(|s| {
            matches!(
                s.position,
                PositionValue::Relative | PositionValue::Absolute | PositionValue::Fixed
            )
        });
        let (child_cb_rtl, child_cb_w) = if self_rtl {
            (true, box_node.content_width)
        } else {
            (cb_rtl, cb_content_width)
        };
        let _ = self_positioned;
        // R6912（css-flexbox-1 §4.1 abspos items）：flex 容器的 abspos 子静态位置 =
        // 「作为唯一 flex item 求位」（justify-content/direction 感知），taffy 的
        // abspos 臂（R3931 direction 接线后）已按语义计算；本 pass 的 flow 右缘镜像
        // 是 §10.3.7 纯流语义，会覆写 flex 感知值（rtl row flex-end 期望主轴终点侧，
        // 镜像恒给右缘=恰好同值仅 flex-start 形巧合）。故 flex 父跳过镜像；grid 父
        // 同语义族（css-grid §abspos static position）待 grid 域 A/B 后另判。
        let self_is_flex_container = box_node
            .node_id
            .and_then(|id| styles.get(&id))
            .is_some_and(|s| matches!(s.display, DisplayValue::Flex | DisplayValue::InlineFlex));
        let self_is_grid_container = box_node
            .node_id
            .and_then(|id| styles.get(&id))
            .is_some_and(|s| matches!(s.display, DisplayValue::Grid | DisplayValue::InlineGrid));
        for child in &mut box_node.children {
            if child.is_absolute
                && child_cb_rtl
                && !self_is_flex_container
                && child.node_id.and_then(|id| styles.get(&id)).is_some_and(|s| {
                    matches!(s.left, LengthValue::Auto)
                        && matches!(s.right, LengthValue::Auto)
                        && matches!(s.top, LengthValue::Auto)
                        && matches!(s.bottom, LengthValue::Auto)
                })
                // rk503c4（css-grid-1 §9.2/§10.2 abspos static position）：grid 容器
                // definite placement 子的静态位由 grid area 决定（taffy abspos 臂按区
                // 计算），§10.3.7 纯流右缘镜像不适用——镜像会把 sizing-001 htb-rtl 臂
                // col2 子塌向 content 右缘（实测 140，grid area 静态位 40）。flex 跳过
                // 同判例（R6912 注）。全 auto placement 域维持流镜像（§10.2 rtl 臂 FIXME）。
                && !(self_is_grid_container
                    && child
                        .node_id
                        .and_then(|id| styles.get(&id))
                        .is_some_and(|s| !super::abspos::grid_placement_all_auto(s)))
            {
                // 静态位置镜像：左缘 = 参照宽右缘 − margin-box（margin_left + width +
                // margin_right）。R5366：去除 .max(0.0)——参照流父 content 宽小于盒子时
                // 静态位为负（RTL 行内起点 = 右缘，盒向左溢出参照盒；CSS2 §10.3.7 静态
                // 位置允许负值）。驱动：containing-block-020/022（span1 width-0 包 96px
                // abspos 蓝块，钳 0 使蓝块贴 content 左缘、chromium 在左溢 −96）。
                child.x = child_cb_w - child.margin_left - child.width - child.margin_right;
            }
            walk(child, styles, child_cb_rtl, child_cb_w);
        }
    }
    walk(root, styles, false, root.content_width);
}

/// R1398/R5378：剥除 taffy 计入 abspos/fixed 子 location 的父 **border**（CSS2 §10.1.4
/// abspos CB = 祖先 padding-box；§10.3.7 静态位臂 taffy `static_position.x =
/// content_box_inset.left` 同含父 border）。taffy 对 abs location 一律携带父 border
///（block `area_offset` = border、flex inset 相对 size−border），extract（R787）只剥
/// padding → 本 pass 统一剥残差 border：positioned 父（R1398，definite-inset CB 帧与
/// 静态位臂皆需）与 **static 中间层**（R5378，abspos pass 不覆写的全 auto inset 组
/// 终绘多加一份父 border——WPT abspos-non-replaced-width-margin-000 all-auto 组 +29 =
/// 静态中间层 border-left）。本 pass 先于 root/nested abspos pass（engine.rs 11.4），
/// 被覆写臂的写值不受影响。env `ZW_ABSPOS_CB_BORDER=0` 关闭（kill-switch，default-on）。
pub(super) fn fix_abspos_cb_border(root: &mut LayoutBox, styles: &HashMap<NodeId, ComputedStyle>) {
    // OPTIMIZATION：kill-switch 进程级单读（R5108 教训：per-node env::var 热点）。
    static ON: OnceLock<bool> = OnceLock::new();
    // rk503c4b 刀④（css-writing-modes-3 §7.1 交换帧 + css-grid-1 §9.2）：竖排
    // grid 容器跳过物理 border 剥除——其 abspos 子由 taffy grid abspos 分支放置，
    // taffy 交换帧把 CSS 竖排 inset 映射进 taffy 纵轴，extract 交换回物理后
    // taffy 计入的 border 已随轴转置，物理 (border_left, border_top) 剥除剥错
    // 轴分量；常规臂（taffy 交换帧直出）不剥 border，两臂须同帧同约定
    // （sizing-001 竖排四变体 abspos vs 常规恒 Δ(border-left, border-top) 实证
    // ——taffy 帧两臂 grid_area 全等、分歧纯在本 pass，ZW_TAFFY_ABSPOS_DEBUG
    // 插桩直读）。竖排 flex 等非 grid 容器维持剥除：其 abspos 子走 R6915
    // postprocess 通道（物理 content-frame 约定，R6917/R6918 vertWM 钉测＝上游
    // testharness 期望换算背书，刀面 A/B +29 钉回归实证不可外溢）。htb 域不动
    // （R1398/R5378 零扰动）。匿名盒（无 node_id/无 style）按非 grid 剥旧约定。
    let vertical_grid = root.writing_mode.is_vertical_block_flow()
        && root
            .node_id
            .and_then(|id| styles.get(&id))
            .is_some_and(|s| matches!(s.display, DisplayValue::Grid | DisplayValue::InlineGrid));
    if *ON.get_or_init(|| std::env::var("ZW_ABSPOS_CB_BORDER").as_deref() != Ok("0")) && !vertical_grid {
        let bl = root.border_left;
        let bt = root.border_top;
        if bl > 0.0 || bt > 0.0 {
            for child in &mut root.children {
                if child.is_absolute || child.is_fixed {
                    child.x -= bl;
                    child.y -= bt;
                }
            }
        }
    }
    // 递归（深层 positioned/static 祖先各自处理其直接 abspos/fixed 子）
    for child in &mut root.children {
        fix_abspos_cb_border(child, styles);
    }
}

/// 并把等量高度从本容器扣除（delta 经返回值向祖先传播，祖先同步缩高 + 后续兄弟上移）。
/// 镜像 R109 backfill 的 cumulative_shift 模式（方向相反：缩高而非增高）。
///
/// 返回本 box 的高度缩减量（供父盒累加缩高 + 位移后续兄弟）。
/// R5109（CSS2 §8.3.1 + §10.6.3）：唯一 in-flow 子为空块（自折叠）的 auto 高块容器，
/// 若带 block-end 框边（border/padding-bottom > 0），末链穿透 margin 不计入容器高。
///
/// 空块自身 mt/mb adjoining → 自折叠为一组（§8.3.1）；该组经容器 top 边（无
/// border/padding-top）并入容器 top 折叠组后即在 top 侧消耗，不再以「末子
/// margin-box」形态存在于 bottom 侧（§10.6.3 的末子 margin-box 计入以该 margin 仍
/// 处 bottom 组为前提）。容器有 bottom 框边时 taffy 把该组计入 content 高
///（margin-collapse-157 row2：.clear 内 .empty{margin:1em} → .clear ch=16 h=80，
/// chromium .clear ch=0 h=64——红底条纹泄漏）。剔除量记入
/// `clearance_extent_reduction`，由 shift_siblings_after_clearance_containment 统一
/// 向祖先传播（taffy 祖先高按剔除前的 margin-box extent 计算）。
///
/// 仅唯一 in-flow 子命中（[A, empty] 形态的空块组属 bottom 折叠链，计入父高是
/// 正确语义）；horizontal-tb；非 BFC 容器；kill-switch `ZW_EMPTY_LAST_SELF_COLLAPSE=0`
/// （default-on）。
pub(super) fn strip_empty_only_child_self_collapse(box_node: &mut LayoutBox, styles: &HashMap<NodeId, ComputedStyle>) {
    static ON: OnceLock<bool> = OnceLock::new();
    // OPTIMIZATION：kill-switch 进程级单读（R5108 教训：per-node env::var 致
    // bench-gate 微基准超预算）。
    let on = *ON.get_or_init(|| std::env::var("ZW_EMPTY_LAST_SELF_COLLAPSE").as_deref() != Ok("0"));
    if !on {
        return;
    }
    for child in &mut box_node.children {
        strip_empty_only_child_self_collapse(child, styles);
    }
    if !matches!(box_node.writing_mode, WritingModeValue::HorizontalTb)
        || !box_node.is_block_level
        || box_node.is_absolute
        || box_node.is_fixed
        || crate::margin_collapse::establishes_bfc(box_node)
    {
        return;
    }
    // auto 高（内容决定型）+ bottom 框边在场（阻断 bottom 折叠组的边）。
    let auto_height = box_node
        .node_id
        .and_then(|id| styles.get(&id))
        .is_some_and(|s| matches!(s.height, LengthValue::Auto));
    if !auto_height || box_node.padding_bottom <= 0.0 && box_node.border_bottom <= 0.0 {
        return;
    }
    // 唯一 in-flow 子且为空块（自折叠）。OPTIMIZATION：单趟计数定位（免
    // collect<Vec> 分配——本 walk 全树遍历，per-box 分配在 1000 元素微基准可测）。
    let mut in_flow: Option<&mut LayoutBox> = None;
    let mut in_flow_count = 0usize;
    for c in box_node.children.iter_mut() {
        if is_shiftable_in_flow_block(c) {
            in_flow_count += 1;
            if in_flow_count > 1 {
                break;
            }
            in_flow = Some(c);
        }
    }
    if in_flow_count != 1 {
        return;
    }
    let only = in_flow.expect("count == 1 保证 Some");
    if !crate::margin_collapse::is_empty_block(only) {
        return;
    }
    // 剔除末链 margin 计入量：content 高应终于子 border-box 底（空块 h=0）。
    let strip = box_node.content_height - (only.y + only.height);
    if strip <= 0.5 {
        return;
    }
    box_node.content_height = (box_node.content_height - strip).max(0.0);
    box_node.height = (box_node.height - strip).max(0.0);
    box_node.clearance_extent_reduction += strip;
}

pub(super) fn shift_siblings_after_clearance_containment(box_node: &mut LayoutBox) -> f32 {
    use zero_css_parser::values::FloatValue;
    let mut child_reduction: f32 = 0.0; // 子树总缩减（用于本盒缩高）
    let mut cumulative_shift: f32 = 0.0; // 缩减子的后续兄弟须上移
    for child in &mut box_node.children {
        if cumulative_shift > 0.0 && !child.is_absolute && !child.is_fixed && matches!(child.float, FloatValue::None) {
            child.y -= cumulative_shift;
        }
        let mut cr = shift_siblings_after_clearance_containment(child);
        // R5109：消费 clearance 修正记录的 extent 缩减量（R3808 collapsed-mt 撤销 +
        // containment 收缩臂）。taffy 祖先高按修正前的子 margin-box extent 计算，
        // 该差值与 R1319 的子树缩减同构：后续兄弟上移 + 本层缩高并继续上浮。
        // 仅 clearance 相关容器会记录（记录点门控 clearance_active / clearance 臂），
        // 纯 float 收缩路径行为不变。消费后清零防重入双计。
        if child.clearance_extent_reduction > 0.0 {
            cr += child.clearance_extent_reduction;
            child.clearance_extent_reduction = 0.0;
        }
        if cr > 0.0 && !child.is_absolute && !child.is_fixed {
            cumulative_shift += cr;
            child_reduction += cr;
        }
    }
    // 本层 contained-leak：找 clearance_active 子，位移其后续 in-flow 兄弟。
    // R1322：用 clearance_active（containment 适用，无论扩张）触发——014 containment
    // 未扩张（parent 已 200）但仍须 sibling-shift。配合 contained 的 declared_margin_bottom
    // 区分泄漏 trailing 链（应移除）vs 容器自身 declared mb（应保留，避 027 #div2 回归）。
    let mut leak: f32 = 0.0;
    let mut contained_bottom: Option<f32> = None;
    let mut contained_declared_mb: f32 = 0.0;
    for child in &mut box_node.children {
        let skip = child.is_absolute || child.is_fixed || !matches!(child.float, FloatValue::None);
        if skip {
            continue;
        }
        match contained_bottom {
            None => {
                if child.clearance_active {
                    contained_bottom = Some(child.y + child.height);
                    contained_declared_mb = child.declared_margin_bottom;
                }
            }
            Some(cb) => {
                // 首个后续兄弟确定泄漏量。期望位置 = bottom + collapse(declared_mb, mt)
                //（declared mb 是合法的，应保留；仅泄漏的 trailing 链部分须移除）。
                if leak == 0.0 {
                    let legitimate =
                        crate::margin_collapse::collapse_two_margins(contained_declared_mb, child.margin_top);
                    let expected = cb + legitimate;
                    if child.y > expected + 0.5 {
                        leak = child.y - expected;
                    }
                }
                if leak > 0.0 {
                    child.y -= leak;
                }
            }
        }
    }
    let total = child_reduction + leak;
    if total > 0.0 {
        box_node.content_height = (box_node.content_height - total).max(0.0);
        box_node.height = (box_node.height - total).max(0.0);
    }
    total
}

/// 空 cleared containment 撑高后，把增量传给祖先 auto 高，并下移后续 in-flow 兄弟。
///
/// `adjust_float_positions` 只改被 clearance 撑高的那一层。Disqus `.nav` 从 41 长到
/// 50 后，外层 `header` 仍是 41，评论表单停在 y=65。CSS 2.1 §10.6.3。
/// https://www.w3.org/TR/CSS22/visudet.html#normal-block
pub(super) fn grow_ancestors_after_clearance_expansion(box_node: &mut LayoutBox) -> f32 {
    use zero_css_parser::values::FloatValue;
    let mut shift = 0.0f32;
    let mut growth = 0.0f32;
    for child in &mut box_node.children {
        let in_flow = !child.is_absolute && !child.is_fixed && matches!(child.float, FloatValue::None);
        if shift > 0.0 && in_flow {
            child.y += shift;
        }
        let mut child_growth = grow_ancestors_after_clearance_expansion(child);
        if child.clearance_extent_growth > 0.0 {
            child_growth += child.clearance_extent_growth;
            child.clearance_extent_growth = 0.0;
        }
        if child_growth > 0.0 && in_flow {
            shift += child_growth;
            growth += child_growth;
        }
    }
    if growth > 0.0 && box_node.declared_height_auto {
        box_node.height += growth;
        box_node.content_height += growth;
        growth
    } else {
        0.0
    }
}

/// R5205：跨块 clamp 收缩的后续兄弟位移 + 祖先缩高传播（css-overflow-4 #line-clamp）。
/// `apply_cross_block_line_clamp` 在布局后收缩 clamp 容器高（可见 extent），但布局期
/// taffy 定位的后续兄弟 y 与祖先高仍是收缩前值（line-clamp-023 的 Following content
/// 下移 64px = 2 隐藏行高）。本 pass 消费 walk 尾记录的 `clamp_shrink_delta`（净位置
/// 差，含末子 bottom margin 吸收差额），自底向上：标记盒的后续 in-flow 兄弟上移
/// delta，祖先 auto 高同步收缩并继续上抛。镜像 `shift_siblings_after_clearance_
/// containment` 的 delta 传播模式（R5109）。
/// 标记盒（clamp 容器）自身已按可见 extent 收缩（含其内部一切嵌套收缩），内部不再
/// 二次收缩/位移——命中标记即上抛、不递归（嵌套 clamp 容器的内层标记随之成为死数据，
/// 单次遍历不再访问）。返回值 = 本盒净缩量（供父层位移/缩高）。
pub(super) fn shift_siblings_after_clamp_shrink(box_node: &mut LayoutBox) -> f32 {
    if box_node.clamp_shrink_delta > 0.0 {
        return std::mem::take(&mut box_node.clamp_shrink_delta);
    }
    let mut total = 0.0f32;
    let mut shift = 0.0f32;
    for child in &mut box_node.children {
        if shift > 0.0 && is_shiftable_in_flow_block(child) {
            child.y -= shift;
        }
        let cr = shift_siblings_after_clamp_shrink(child);
        if cr > 0.0 {
            shift += cr;
            total += cr;
        }
    }
    if total > 0.0 {
        // 仅 auto 声明收缩盒高与 content 高（definite 高保持——溢出/裁剪/滚动溢出
        // 语义由盒自身接管；021 的 overflow:scroll 定高容器 ch 计入滚动溢出，收缩会
        // 改变 scrollHeight 语义）。
        if box_node.declared_height_auto {
            box_node.height = (box_node.height - total).max(0.0);
            box_node.content_height = (box_node.content_height - total).max(0.0);
        }
    }
    total
}

/// R1492/R1495：修正「plain block + inline 元素子 → remeasure_inline_only_containers
/// 长高后后续兄弟未下移」致重叠（wintertc `<p>` 长高后 `<div>` 兄弟仍定位在旧 taffy 高处）。
///
/// 遍历 in-flow block 兄弟链，若前一个**真实元素 block**（node_id Some + is_block_level +
/// !is_r109_split）的底边（y+height）超过当前兄弟的顶边（重叠 >0.5px），下移当前及后续 in-flow
/// 兄弟（累计位移），并扩 auto-height 父容器高。**限制真实元素 block** 避 R1047
/// block-in-inline-margins-003 回归（R109 匿名块/split 拓扑——匿名块 node_id None 或
/// is_r109_split，跳过不位移）。
///
/// `inside_multicol`：任一祖先是否为 multicol 容器（column-count/column-width 非 auto）。
/// multicol 容器的子元素按列并排（side-by-side）非垂直堆叠——无论是 multicol 容器自身、
/// 其内的匿名列盒（无 style，默认按 block-flow），还是列盒内的普通 block，其子元素位置都由
/// 列碎片化决定，「prev.bottom > next.y」恒成立（同一起点 y）→ 误判重叠把列内容下移整列高
/// → 断列布局（css-multicol oracle -6 回归，2026-07-16 A/B 实测；含 column-span 切分的
/// multicol-span-all-children-height-004a/004b）。故一旦进入 multicol 子树，全程禁用位移。
/// env kill-switch `ZW_IFC_GROW_SHIFT=0` 关闭（default-on）。
pub(super) fn shift_siblings_after_ifc_grow(
    box_node: &mut LayoutBox,
    styles: &HashMap<NodeId, ComputedStyle>,
    inside_multicol: bool,
) {
    let parent_backfill = PostprocessEnvFlag::new(postprocess_env_snapshot_enabled(), || {
        std::env::var("ZW_IFC_PARENT_HEIGHT_BACKFILL").as_deref() != Ok("0")
    });
    shift_siblings_after_ifc_grow_inner(box_node, styles, inside_multicol, false, parent_backfill);
}

fn shift_siblings_after_ifc_grow_inner(
    box_node: &mut LayoutBox,
    styles: &HashMap<NodeId, ComputedStyle>,
    inside_multicol: bool,
    // R5330：本盒（box_node）是 column 方向 flex 容器的 item——主轴（height）已由 flex
    // 算法定尺（可收缩到分配值），非「内容决定型 auto 高」，R1743 max-bottom 回填不得
    // 扩展（css-flexbox-1 §4.1：flexed main size 即 definite used size，内容溢出可见但
    // 不回撑 item）。由父层调用点按 is_col_flex_item_no_backfill 传入（父为 column flex
    // ∧ 本盒 is_flex_grid_item ∧ 本盒指定 min-height 非 auto）。
    in_column_flex_main: bool,
    parent_backfill: PostprocessEnvFlag,
) {
    use zero_css_parser::values::{DisplayValue, FloatValue};
    use zero_style_system::property::types::{ColumnCountComputedValue, ColumnWidthComputedValue};
    // R4261（CSS Overflow 5 §scroll-marker）：合成组盒内部是 per-item ::scroll-marker 伪盒
    // 的 float:left 装箱 **2D 排布**（坐标 = extract 期装箱终值），非垂直块流——本 pass 的
    // 「prev.bottom > next.y」重叠模型把同行并排的 marker 逐个下推（group-015：2×2 装箱
    // 被改写为 (0,0)/(50,50)/(0,100)/(50,150) 对角 zigzag，文件式 trace t16 实证）。整组
    // 跳过：组盒自身仍作为兄弟参与父级链位移与父高回填（调用方循环处理），仅不下钻。
    // R4263：::scroll-button 合成按钮盒同理——坐标 = extract 期流位终值，flex row 父内
    // 并排按钮被「prev.bottom > next.y」误判重叠逐个下推（layout-parent 同型）；按钮盒
    // 为叶，直接跳过（父级兄弟链中由调用方循环统一处理其位移贡献）。
    if box_node.is_scroll_marker_group || box_node.scroll_button_dir != 255 {
        return;
    }
    // 真实元素 + block-level + 非 R109-split + display 为参与垂直块流的盒型。Block/Flow/FlowRoot/
    // ListItem 是普通块流盒；Table/InlineTable 是块级（inline-table 视 block-level 标志），其整盒
    // 随前序兄弟长高而下移是正确的（内部行/列布局与 y 无关，安全）——R1498 修：morning @375
    // `<p>`(Block, IFC remeasure 长高) 重叠后续 `<table>`(Table) 14px，旧 gate 排除 Table 致漏移。
    // 仍排除 Flex/Grid：其子是 2D 定位（同行异列项「prev.bottom > next.y」误判，welcome cards
    // grid 2×2 +184px over-shift 先例），且 flex/grid 容器作兄弟须独立 A/B（本次范围外）。
    let is_plain_real_block = |c: &LayoutBox| {
        if !(c.node_id.is_some() && c.is_block_level && !c.is_r109_split) {
            return false;
        }
        styles.get(&c.node_id.unwrap()).is_some_and(|s| {
            matches!(
                s.display,
                DisplayValue::Block
                    | DisplayValue::Flow
                    | DisplayValue::FlowRoot
                    | DisplayValue::ListItem
                    | DisplayValue::Table
                    | DisplayValue::InlineTable
            )
        })
    };
    // R5095（css-tables-3 inline-table atomic inline）：原子行内级盒判定。连续的行内级
    // 内容（含原子盒）在块容器中共享同一匿名块内**同一行盒**（CSS2 §9.2.1.1）——
    // 后继原子盒 y < 前者底边是 vertical-align 对齐的行盒内几何（如 va:bottom 盒
    // 底对齐行底、顶部悬于前者底边之上），非「前序块长高重叠」。
    let is_atomic_inline_box = |c: &LayoutBox| {
        c.node_id.is_some_and(|id| {
            styles.get(&id).is_some_and(|s| {
                matches!(
                    s.display,
                    DisplayValue::InlineBlock
                        | DisplayValue::InlineTable
                        | DisplayValue::InlineFlex
                        | DisplayValue::InlineGrid
                )
            })
        })
    };
    // R1502：可被下移的「next 兄弟」——比 is_plain_real_block 多含 Flex/Grid。flex/grid 容器整盒
    // 随前序块长高而下移是正确的（内部弹性/网格布局与容器 y 无关），但**不作 prev**（is_plain_real_block
    // 仍排除 Flex/Grid）：flex/grid 容器作 prev 时其 height 与 item grow/stretch 交互致 prev_bottom
    // 误估（R1500 实测 css-flexbox -7 net-negative 即此）。split 后 flex/grid 仅作 shiftee，
    // 解 morning @320 `<article>`(Block 长高) 重叠后续 disqus-side `<div>`(Flex) 108px。
    let is_shiftable_next = |c: &LayoutBox| {
        let nid = match c.node_id {
            Some(n) => n,
            None => return false,
        };
        if c.is_r109_split {
            return false;
        }
        // R1505：inline-block（非 floated）的 is_block_level=false（engine.rs:1170 仅 floated
        // inline-block 标 block_level），但它在 block 流中作兄弟整盒下移同样安全（内部 IFC 与
        // 容器 y 无关）。inline-block-non-replaced-width-003/004：taffy 低估前置 `<p>`（plain
        // 文本块）致 inline-block `<div>` 定位过高（y=36 重叠 p 16..72），IFC remeasure 长高 p
        // 后须下移 div。故 shiftee 角色放宽含 InlineBlock（prev 角色仍用 is_plain_real_block，
        // 不以 inline-block 作 prev 锚——避 height 误估）。
        let is_inline_block = styles
            .get(&nid)
            .is_some_and(|s| matches!(s.display, DisplayValue::InlineBlock));
        if !(c.is_block_level || is_inline_block) {
            return false;
        }
        styles.get(&nid).is_some_and(|s| {
            matches!(
                s.display,
                DisplayValue::Block
                    | DisplayValue::Flow
                    | DisplayValue::FlowRoot
                    | DisplayValue::ListItem
                    | DisplayValue::Table
                    | DisplayValue::InlineTable
                    | DisplayValue::Flex
                    | DisplayValue::InlineFlex
                    | DisplayValue::Grid
                    | DisplayValue::InlineGrid
                    | DisplayValue::InlineBlock
            )
        })
    };
    // 当前盒自身是否为 multicol 容器。
    let self_is_multicol = box_node.node_id.and_then(|id| styles.get(&id)).is_some_and(|s| {
        !matches!(s.column_count, ColumnCountComputedValue::Auto)
            || !matches!(s.column_width, ColumnWidthComputedValue::Auto)
    });
    // 子树进入 multicol：祖先或自身任一为 multicol → 后代禁用位移。
    let children_inside_multicol = inside_multicol || self_is_multicol;
    // 仅对 block-flow 容器（Block/Flow/FlowRoot/ListItem）位移子——flex/grid/table 子是 2D/
    // 表布局定位，非垂直块流，「prev.bottom > next.y」对同行异列项误判重叠（welcome div.cards
    // grid 2×2 同行 card 误触 +184px over-shift）。匿名/无 style 容器按 block-flow 处理。
    // 排除 multicol 容器自身（self_is_multicol）及任何 multicol 后代（inside_multicol）。
    // R4427（writing-modes §7.1）：排除 **vertical** 容器——vertical 下块级 in-flow 兄弟
    // 沿物理 x 排列且**共享 y=0**，「prev.bottom > next.y」重叠模型把每个后继兄弟误判
    // 为重叠并逐个下推（cumulative_shift 对角化：box-offsets-rel-pos-vrl-002 div1/2/3
    // y=0→262→342→422 实证；R4425 会话一纯块探针红蓝 div 对角同源）。vertical 的块轴
    // 位移（前驱 block-size 增长推挤后继 x）由 apply_vertical_block_flow 系 pass 负责，
    // 本 pass 的 y 模型不适用。
    let shift_active = !children_inside_multicol
        && !box_node.writing_mode.is_vertical_block_flow()
        && box_node
            .node_id
            .and_then(|id| styles.get(&id))
            .map(|s| {
                matches!(
                    s.display,
                    DisplayValue::Block | DisplayValue::Flow | DisplayValue::FlowRoot | DisplayValue::ListItem
                )
            })
            .unwrap_or(true);
    let mut cumulative_shift: f32 = 0.0;
    let mut prev_bottom: Option<f32> = None;
    let mut prev_plain = false;
    let mut prev_atomic_inline = false;
    let mut prev_margin_bottom: f32 = 0.0;
    let mut prev_declared_margin_bottom: f32 = 0.0;
    // 前序 in-flow 兄弟在本 pass 递归里是否长高。只有长高后才把块级 next 的目标
    // 从 border 底改回折叠 margin；未长高时保持 0，避免把 clearance 已吸收的
    // margin 再推开。
    let mut prev_grew = false;
    // R5330：本盒是否为 column 方向 flex 容器——其 flex-grid item 子的主轴（height）由
    // flex 算法定尺，递归下钻时对这类子传入豁免信号（非 item 子/row 容器不受影响）。
    // CSS Grid 1 §6.5 (https://www.w3.org/TR/css-grid-1/#min-size-auto)：grid item 的
    // 块轴尺寸由 grid 轨道定尺算法（含固定行轨自动最小尺寸钳制）决定，溢出的子内容不得经
    // R1743 max-bottom 回填重新把 grid item 撑出其 grid area（grid-minimum-size-grid-
    // items-010/011/012/016/019/020 实证：taffy 已正确钳制为 100px，回填将其撑回 200px）。
    let self_is_column_flex = box_node.node_id.and_then(|id| styles.get(&id)).is_some_and(|s| {
        matches!(s.display, DisplayValue::Flex | DisplayValue::InlineFlex)
            && matches!(
                s.flex_direction,
                FlexDirectionValue::Column | FlexDirectionValue::ColumnReverse
            )
    });
    let self_is_grid = box_node
        .node_id
        .and_then(|id| styles.get(&id))
        .is_some_and(|s| matches!(s.display, DisplayValue::Grid | DisplayValue::InlineGrid));
    // R5330：column flex 容器对 flex-grid item 子的主轴高回填豁免（css-flexbox-1 §4.1：
    // flexed main size 即 definite used size，内容溢出不回撑 item）。仅限**指定 min-height
    // 非 auto** 的 item——automatic minimum 被显式关闭，主轴高完全由 flex 算法定尺
    //（flex-minimum-height-flex-items-027：min-height:0 item 100px 被回填到子底 200px）。
    // min-height:auto 的 item 保留回填：taffy automatic min 测量回 transferred size 而非
    // content size suggestion（flex-aspect-ratio-026 子例 2/3/6/7 item 25px 应 200px），
    // R1743 回填是该短板的现行补偿位，撤销须先补 taffy content-suggestion 臂。
    // R5334（css-flexbox-1 §4.5 + css-overflow-3 §3.1）：例外半区——**scroll container**
    // item（computed overflow 任一轴经传播后非 visible/clip）automatic minimum size = 0，
    // taffy 已按 min=0 定尺（Overflow::maybe_into_automatic_min_size），内容溢出可滚动/
    // 裁剪不构成「taffy 欠计」，回填把它撑回子 max-bottom（fieldset-as-item-overflow：
    // overflow-y:scroll + min-height:auto item flex 分配 100px 被撑回 200px 溢出容器，
    // chromium bug 1149714）。传播经 computed_overflow_pair（R4265 同源：一轴非
    // visible/clip 时另轴 visible→auto）。与 R3754 ar_transferred 臂（滚动容器无
    // content-based minimum，内容不撑盒）同型语义在 flex item 域补齐。
    // row 容器 item 的 height 是 cross 轴（内容决定型时回填仍是合法 R1743 修复位），不在
    // 豁免域。kill-switch `ZW_FLEX_COL_ITEM_NO_HEIGHT_BACKFILL=0`（default-on）。
    let is_col_flex_item_no_backfill = |child: &LayoutBox| {
        (self_is_grid && child.is_flex_grid_item)
            || (self_is_column_flex
                && child.is_flex_grid_item
                && child.node_id.and_then(|id| styles.get(&id)).is_some_and(|s| {
                    !matches!(s.min_height, LengthValue::Auto) || {
                        // scroll container 判定用传播后 computed pair（§3.1）——任一轴非
                        // visible/clip（hidden/scroll/auto）即为 scroll container。
                        let (cx, cy) = crate::converter::computed_overflow_pair(&s.overflow_x, &s.overflow_y);
                        !matches!(cx, OverflowValue::Visible | OverflowValue::Clip)
                            || !matches!(cy, OverflowValue::Visible | OverflowValue::Clip)
                    }
                }))
    };
    // R5095 kill-switch：`ZW_IFC_ATOMIC_PAIR_NO_SHIFT=0` 恢复「atomic inline prev 对
    // atomic inline next 的重叠下推」旧行为。
    let atomic_pair_no_shift = PostprocessEnvFlag::new(postprocess_env_snapshot_enabled(), || {
        std::env::var("ZW_IFC_ATOMIC_PAIR_NO_SHIFT").as_deref() != Ok("0")
    });
    let auto_parent_height = box_node.declared_height_auto;
    // R5330：column flex item 主轴高豁免回填的 kill-switch（进程级单读，R5108 教训）。
    static COL_FLEX_NO_BACKFILL: OnceLock<bool> = OnceLock::new();
    let col_flex_no_backfill_enabled = *COL_FLEX_NO_BACKFILL
        .get_or_init(|| std::env::var("ZW_FLEX_COL_ITEM_NO_HEIGHT_BACKFILL").as_deref() != Ok("0"));
    // R3765（css-sizing-4 §5.2）：`aspect-ratio` + definite width + height:auto + **非
    // visible overflow** 的块盒，used block-size 已由 ratio **传递确定**（taffy 已按 100
    // 布局），非「内容决定型 auto 高」——scroll container 无 content-based minimum，
    // 内容不撑盒（overflow:hidden 裁剪）。R1743 回填把它当 auto 高容器长到子 max-bottom
    //（block-aspect-ratio-010/011/012：100×100 ratio 盒被撑到 1000）→ 此类盒豁免回填。
    // overflow:visible 保持回填（ZW 无溢出绘制，回填近似溢出生长，009/035/042 靠它过阈）。
    // horizontal-tb 限定（块轴 = height）。
    let ar_transferred_block_size = box_node.node_id.and_then(|id| styles.get(&id)).is_some_and(|s| {
        s.aspect_ratio.is_some_and(|r| r > 0.0)
            && matches!(s.height, LengthValue::Auto)
            && matches!(s.writing_mode, zero_style_system::WritingModeValue::HorizontalTb)
            && resolve_postprocess_real_length(&s.width, s).is_some()
            && (
                // R3754：滚动容器（overflow 非 visible）无 content-based minimum，
                // 内容不撑盒。
                !matches!(s.overflow_y, OverflowValue::Visible)
                // R4987（css-sizing-4 §5.2）：OOF（abspos/fixed）+ AR 的 auto 块轴 =
                // 纯 ratio 传递（abspos 无 automatic minimum 高地板，abspos-012/018
                // 语义对——018 min-height:0 与 012 min-height:auto 同渲 50/100 传递值）。
                // 「回填近似溢出生长」对 OOF 不成立，R1743 不得扩展。
                || box_node.is_absolute
                || box_node.is_fixed
            )
    });
    // R1743：父容器高度回填信号。taffy 对含 `<br>`/多行 inline 内容的块子通过 ctx_node 测高
    // 欠计（br-split 子 taffy 测 ~0），remeasure_inline_only_containers 之后子盒 height 已正确，
    // 但父盒（body/html/任意 Block）仍持 taffy 旧值 → 父 h=0 或仅计首子（R1654 fixture 27 谱系）。
    // 跟踪 in-flow 子盒最大底边 + 是否含负 margin（负 margin 合法重叠不应扩父，同 overlap 守卫）。
    // 末子无后续兄弟触发不了 cumulative_shift，故须单独 max-bottom 信号。
    let parent_backfill_active = shift_active
        && auto_parent_height
        && !ar_transferred_block_size
        // k180（css-values-5 §8）：height 槽 calc-size 承载且 S2b 已把 used 高写定
        //（taffy style 高 definite，extract 期 [`LayoutBox::calc_size_slot_height`] 旗标）
        // ——内容底边回填不得覆写（勘形实证：`calc-size(min-content, 0 * size)` 解析
        // 0px 盒被 ::before 内容底边 100px 撑回，动画折叠端点读错值 P2F）。同上方
        // R4057/R3754「definite used size 胜内容回填」口径。
        && !box_node.calc_size_slot_height
        // R4057（CSS Containment 1 §3）：contain:size 容器的 taffy 高度已是 **definite**
        //（converter 折 CIS-or-0，css-sizing-4 §intrinsic-size-override）——非「内容决定型
        // auto 高」，内容底边回填不得扩展（contain-size-block-001：div.contain 32 纯边框被
        // 回填撑到 132；同簇 002/003/004 + inline-block ×4 + multicol ×3）。与上方
        // R3754 ar_transferred 同型豁免：definite used size 胜内容回填。
        // R4194（css-contain-3 §containment-inline-size）：inline-size containment 在
        // **内联轴**上同语义（converter 折 CIS-or-0 为 definite）——内联轴 = 水平模式下
        // 的 width（不影响 height 回填）、**vertical 模式下的 height**（contain-inline-
        // size-vertical-rl：taffy definite 高被本回填按子底边撑回 200，应保持纯边框 100）。
        // vertical 判定用 computed writing-mode（converter 抑制臂同源）。
        && !box_node
            .node_id
            .and_then(|id| styles.get(&id))
            .is_some_and(|s| {
                // R5153：container-type 蕴含 containment（css-contain-5 §3.1）——同源
                // kill-switch `ZW_CONTAINER_TYPE_CONTAIN=0`（converter ct_*_containment）。
                crate::converter::ct_size_containment(s)
                    || (crate::converter::ct_inline_size_containment(s)
                        && matches!(
                            s.writing_mode,
                            zero_style_system::WritingModeValue::VerticalRl
                                | zero_style_system::WritingModeValue::VerticalLr
                        ))
            })
        && parent_backfill.value(|| std::env::var("ZW_IFC_PARENT_HEIGHT_BACKFILL").as_deref() != Ok("0"))
        // R5330（css-flexbox-1 §4.1）：column flex item 指定 min-height 非 auto 时，主轴高
        // 已由 flex 算法定尺（automatic minimum 被显式关闭，flex 收缩/分配的 definite used
        // size），其子内容溢出不构成「taffy 欠计」——max-bottom 回填把收缩后的 item 重新
        // 撑回内容高（flex-minimum-height-flex-items-027 实证：item 100px 被回填到子底
        // 200px）。min-height:auto 的 item 保留回填（taffy automatic min 短板补偿，详见
        // is_col_flex_item_no_backfill）；row 容器的 item 主轴是 width、height 为 cross
        // 轴（内容决定型时回填仍是合法 R1743 修复位），不在本豁免域。
        && !(in_column_flex_main && col_flex_no_backfill_enabled)
        // R-k219（css-sizing-4 §5.2 stretch-fit）：max-height:stretch 盒的 walker
        // 钳制（apply_stretch_fit_adjustments 视零域臂/R-k193 else 臂）已按包含块
        // 高定尺——内容底边回填不得越过该 cap（block-height-001 case 13：walker
        // 钳 100 被本回填按 tall-content 底 120 撑回＝P2F）。同上 R3754/k180/R4057
        // 「definite used size 胜内容回填」口径；px max-height 形归下游
        // clamp_percentage_max_height 1c 臂重钳无需此门（stretch 形 1c 臂已 R-k219
        // 门排除，仅本处补偿）。
        && !box_node
            .node_id
            .and_then(|id| styles.get(&id))
            .is_some_and(|s| matches!(s.max_height, zero_css_parser::values::LengthValue::Stretch));
    let mut max_in_flow_bottom: f32 = 0.0;
    let mut has_negative_margin = false;
    // R3754：父 BFC 判定先于子循环借用（ establishes_bfc 只读 box_node 自身标志）。
    let parent_is_bfc = parent_backfill_active && crate::margin_collapse::establishes_bfc(box_node);
    for child in &mut box_node.children {
        // 排除 OOF（abspos/fixed）+ float + relative/sticky（flow 位特殊，偏移保留，
        // 不应被 R1492 长高 shift 移动——test_relative_position_preserves_flow_space）。
        let skip = child.is_absolute
            || child.is_fixed
            || child.is_relative
            || child.is_sticky
            || child.scroll_button_dir != 255
            || !matches!(child.float, FloatValue::None);
        if skip {
            // 仍下钻（子可能是 block-flow 容器）。R4263：::scroll-button 合成盒叶（坐标
            // 烘焙）——不入 prev/shiftee 链（flex row 并排按钮被重叠模型逐个下推），
            // 亦不被累积位移改写。
            shift_siblings_after_ifc_grow_inner(
                child,
                styles,
                children_inside_multicol,
                is_col_flex_item_no_backfill(child),
                parent_backfill,
            );
            continue;
        }
        if shift_active {
            // 应用已累积位移（cascade 到所有后续 in-flow 兄弟）。
            if cumulative_shift > 0.0 {
                child.y += cumulative_shift;
            }
            // 检测与前一个真实元素 block 兄弟的重叠（remeasure 长高致）。
            // 排除负 margin（prev.mb<0 或 child.mt<0）——负 margin 合法地把后续兄弟拉上
            // 重叠（test_block_negative_margin_*），非 R1492 长高重叠，不应下移。
            // R1502：next 用 is_shiftable_next（含 Flex/Grid 作 shiftee），prev 仍用
            // is_plain_real_block（Flex/Grid 不作 prev，避 height 误估回归）。
            // R5095：prev 与 next **都是原子行内级盒**时豁免重叠下推——两盒共享同一
            // 行盒（CSS2 §9.2.1.1），next.y < prev.bottom 是 va 对齐的行盒内几何而非
            // 重叠（border-image-repeat-round-003 族 ref 页：baseline inline-table box1
            // 0..224 + va:bottom inline-table box2 片段 y=16，「重叠」224−16 误下推回
            // taffy 块堆叠位 224，吞掉 IFC 定位）。prev atomic inline + 真块级/表列
            // next 的下推保留（inline-table 长高后块级兄弟 taffy 滞后位仍须下移）。
            // kill-switch `ZW_IFC_ATOMIC_PAIR_NO_SHIFT=0`。
            // R57（M3）：next 为 inline-level（IFC 定位不含块级 margin）时，prev 的
            // margin-bottom 计入重叠目标（canvas 跟在 p 后：p 底 78 + mb 16 → canvas
            // 应在 94 而非 78，2d.reset.render.global_composite_operation oracle A/B）。
            // 前序盒 IFC/回填长高后，后续兄弟的旧 y 仍按长高前的 border 底定位。
            // 块级 next 的 margin 本已计入自身 y；若只把重叠收到 `pb`，长高量会把
            // 已折叠的兄弟 margin 吃掉（morning article：`pre > code > span` 长高后
            // 下一段 `p` 的 margin-top 变成 0）。仅当 prev 在本 pass 内长高时，块级
            // 目标改为声明 margin 的折叠值 max(prev.declared_mb, next.declared_mt)。
            // 不用 used margin_bottom：r1316 clearance 的泄漏链会把已含入父高的
            // margin 再加一次。prev 未长高时保持 0，clearance 吸收的 margin 不动。
            // https://www.w3.org/TR/CSS22/box.html#collapsing-margins
            // 重叠目标统一为 `pb + margin_target`（无论是否重叠都按此目标移位——
            // 独立 else-if 会在首分支已移过时被跳过，margin 丢失）。
            let next_inline_level = !child.is_block_level && !child.is_absolute && !child.is_fixed;
            let margin_target = if next_inline_level {
                prev_margin_bottom.max(0.0)
            } else if prev_grew {
                prev_declared_margin_bottom.max(child.declared_margin_top).max(0.0)
            } else {
                0.0
            };
            let atomic_pair = prev_atomic_inline && is_atomic_inline_box(child);
            if prev_plain
                && is_shiftable_next(child)
                && !(atomic_pair
                    && atomic_pair_no_shift
                        .value(|| std::env::var("ZW_IFC_ATOMIC_PAIR_NO_SHIFT").as_deref() != Ok("0")))
                && prev_margin_bottom >= 0.0
                && child.margin_top >= 0.0
            {
                if let Some(pb) = prev_bottom
                    && child.y < pb + margin_target - 0.5
                {
                    let overlap = pb + margin_target - child.y;
                    cumulative_shift += overlap;
                    child.y += overlap;
                }
            }
        }
        let height_before_grow = child.height;
        shift_siblings_after_ifc_grow_inner(
            child,
            styles,
            children_inside_multicol,
            is_col_flex_item_no_backfill(child),
            parent_backfill,
        );
        if shift_active {
            prev_grew = child.height > height_before_grow + 0.5;
            prev_bottom = Some(child.y + child.height);
            prev_plain = is_plain_real_block(child);
            prev_atomic_inline = is_atomic_inline_box(child);
            prev_margin_bottom = child.margin_bottom;
            prev_declared_margin_bottom = child.declared_margin_bottom;
        }
        // R1743：累计最大 in-flow **block-level** 子盒底边 + 负 margin 检测（递归后子 height
        // 已终态）。仅 block-level 子（CSS §10.6.3 auto-height 块的内容高由 block-level in-flow
        // 子 border-box 底决定）；inline 子的几何非权威（行盒由 IFC/remeasure 直设容器高，
        // 含 inline img 底边会误扩 inline-only 容器——test_inline_only_container_shrink_* 回归）。
        // R1771 §8.3.1（margin-collapse-clear-016）：排除空块（collapse-through）——空块 h=0 无
        // border/padding/content，其 margin collapse-through 到父底（不建立 content 高）。taffy 对
        // `clear:both` 空块不 collapse-through 其 mt（clear 特判）→ 子定位 y=flow_bottom+mt，
        // 旧 fold 含其底（y+0）误扩父高（016：element y=200 → 父 200 露红，应 100）。with-clearance
        // 空块（clearance 破坏 collapse-through，建立流位置）由 R1317 containment（adjust_float_
        // positions had_empty_clearance 路径）单独定父高，不依赖本 fold。
        // default-on（broad-corpus A/B 验证：margin-collapse-clear 016 17.19→0.86 FLIP +
        // negative-clearance-after-adjoining-float 7.92→4.79 + margin-collapse-through-percentage-
        // padding 4.69→2.61，floats-clear 214 + normal-flow 750 共 977 案 0 回归 + welcome 字节
        // 一致 + 1220 单测）。env `ZW_CLEARANCE_NO_FLOAT_CONTAINMENT=0` 关闭（kill-switch）。
        //
        // R4068 修订（CSS §8.3.1 + CSS Contain §3.1；chromium 151 oracle 2026-09-06 实证）：
        // 父为 BFC 时空块的 collapse-through 边距**不逃出父盒导致高度增长**——空子自身 mt/mb
        // 互折，mt 顶开自身位置（已含在 child.y），mb 与父底边折叠（父后无 in-flow 内容时）
        // **不计父高**：`div{overflow:hidden} > div{margin:30px 0}`（空）父高 = 30（oracle
        // parentH=30、childY=30；R3754 记录的「Chromium 60」为误测，content-002 链
        // 150/90/30/0 同证）。空块仍不可排除（排除会让 mt 也丢失 → 父高 0）。
        // contain-content-002 的 lime=30/blue=90/orange=150 即此语义。非 BFC 父维持 R1771 排除。
        // 负 margin（BFC 内合法内含）由下方 has_negative_margin 守卫与既有 R1746 逃生兜底。
        let child_is_empty = crate::margin_collapse::is_empty_block(child);
        let r3754_empty_in_bfc = parent_is_bfc && child_is_empty && child.margin_bottom.is_finite();
        let r1771_exclude_empty = std::env::var("ZW_CLEARANCE_NO_FLOAT_CONTAINMENT").as_deref() != Ok("0")
            && child_is_empty
            && !r3754_empty_in_bfc;
        if parent_backfill_active && child.is_block_level && !r1771_exclude_empty {
            if child.margin_top < 0.0 || child.margin_bottom < 0.0 {
                has_negative_margin = true;
            }
            // R4068：BFC 父内空块贡献 child.y（含 mt），mb 与父底边折叠不计高。
            // R5373（CSS2 §10.6.3）：回填 extent = 末 in-flow 子「可能折叠的 margin」底缘。
            // 父 bottom 框边（border/padding）阻断父子 bottom 折叠（§8.3.1 adjoining 条件）
            // 时非空子的 mb 落在父 content 高内，extent 取 margin-box 底；无阻断时子 mb 与
            // 父 bottom margin 折叠泄到父外，维持 border-box 底（margin-collapse-through 族
            // 既有语义）。taffy 对含行内元素子的块（p > strong 跨行）欠计块高、本回填是定高
            // 位，旧式漏 child.mb（background-root-017：body/pb16+bb3 > p/mb16 → 短 16）。
            // 空子维持 border-box 底：其 mt/mb 自折叠为一组、child.y 已含（R4068，102/103
            // abspos 空子族实证）；BFC 屏障（无框边）不在此展开——R4068 oracle 域 + 泄漏
            // trailing 链（collapse-through-percentage-padding）为现行矿区，A/B 5 案回退。
            let bottom_collapse_blocked =
                !child_is_empty && (box_node.padding_bottom > 0.0 || box_node.border_bottom > 0.0);
            let bottom = if bottom_collapse_blocked {
                child.y + child.height + child.margin_bottom
            } else {
                child.y + child.height
            };
            if bottom > max_in_flow_bottom {
                max_in_flow_bottom = bottom;
            }
        }
    }
    // R1743：父高度回填（margin-collapse-safe）。max_in_flow_bottom 是 in-flow 子盒「可能
    // 折叠的 margin」最大底边 = CSS §10.6.3 auto-height 块的内容高：父子 bottom 折叠未被
    // 框边/BFC 阻断时为 border-box 底（margin 折叠在 border-box 外），被阻断时含子 mb
    //（R5373）。仅增大守卫（不收缩）。max_bottom ≥ 旧 content + cumulative_shift（末子
    // y=原+shift，height≥taffy 值），故覆盖旧 cumulative_shift 增长。gate=Block/Flow/
    // FlowRoot/ListItem（shift_active），排除 flex/grid/table/multicol（welcome +12.57pp
    // 回归源 = R1163 broad gate 触及非 Block 容器；本 gate 仅 Block 谱系）。
    //
    // R1746 负 margin 逃生（refine）：负 margin 子时 R1743 原 guard 全跳过父 → 单子负 margin +
    // br 长高致父 h=0（div/p h=0，p 内 5 行 br 正确）。但负 margin-bottom 折叠到父**外**（不影
    // 响父内容高），故 max_bottom 仍正确。仅当父 content_height ≈ 0（< 1.0，明显 taffy 误测非
    // 合法 margin-collapse——含高 block 子的父不可能合法 h=0）时放行负 margin 父长高。R1163 负
    // margin 回归案（block-in-inline-negative-margin-*，content_height > 0）仍被 guard 挡住。
    if parent_backfill_active
        && max_in_flow_bottom > box_node.content_height + 0.5
        && (!has_negative_margin || box_node.content_height < 1.0)
    {
        let delta = max_in_flow_bottom - box_node.content_height;
        box_node.content_height = max_in_flow_bottom;
        box_node.height += delta;
    } else if cumulative_shift > 0.0 && auto_parent_height {
        box_node.content_height += cumulative_shift;
        box_node.height += cumulative_shift;
    }
}

/// R109 §9.2.1.1 匿名块盒高度回填（spec FR-001，env R109_BACKFILL 默认开）。
///
/// compute_final_inline_layouts 存了 inline_layout 但不回填 box height；taffy 经
/// `new_leaf_with_context(style, ctx_node)`（ctx_node = 片段首个文本节点）测匿名块盒，
/// 多节点/多行 inline run 被欠计 → 容器排除部分 inline 高度 → 容器矮 + bg 露白
/// （R935 像素 forensics 症状 b，R938 读码验证）。
///
/// 本 pass 后序遍历：① 匿名块盒（fragment_node_ids.is_some）从其 inline_layout 行盒
/// 回填 content_height（取 max(line.y + line.height)），仅增大不收缩（taffy 欠计场景才补）；
/// ② auto-height 祖先容器按「直系匿名块子增长 delta 之和」扩展自身高度。
///
/// 用 delta 累加而非重算（区别 exclude_floats_from_non_bfc_auto_height 的 max(child.y+h)
/// 重算）：保留 taffy 已算的 margin 折叠/兄弟定位，仅把匿名块盒欠计的高度补回并向上传播。
/// 局限：假设增长的匿名块子是末位 in-flow 子（case b 常见：[block, anon(inline run)]），
/// 非末位 anon 的 delta 仍扩展容器底（bg 修对）但不移后续兄弟（独立子问题，spec TBD）。
///
/// 返回本 box 的高度增长量（供父盒累加）。
pub(super) fn backfill_r109_anon_block_heights(
    box_node: &mut LayoutBox,
    styles: &HashMap<NodeId, ComputedStyle>,
) -> f32 {
    use zero_css_parser::values::{FloatValue, LengthValue};
    // 后序 + 兄弟位移：先递归子盒，当一个 in-flow 子盒增长（高度回填），其后续 in-flow 兄弟
    // 必须下移同样像素（post-taffy 改高度不会自动重定位兄弟，R940 实证 container#2 仍位于
    // 旧 y 致重叠）。child.y 相对父内容盒；descendant.y 相对 child，故只移 child.y 即移整子树。
    let mut cumulative_shift: f32 = 0.0;
    for child in &mut box_node.children {
        // 应用累计位移（来自先前增长的兄弟）——仅 in-flow 非 float 非 abspos 子盒。
        if cumulative_shift > 0.0 && !child.is_absolute && !child.is_fixed && matches!(child.float, FloatValue::None) {
            child.y += cumulative_shift;
        }
        let g = backfill_r109_anon_block_heights(child, styles);
        if g > 0.0 && !child.is_absolute && !child.is_fixed {
            cumulative_shift += g;
        }
    }
    let descendant_growth = cumulative_shift;
    let auto_h = box_node
        .node_id
        .and_then(|id| styles.get(&id))
        .is_some_and(|s| matches!(s.height, LengthValue::Auto));
    let mut grew: f32 = 0.0;
    // ① 匿名块盒：从 inline_layout 回填自身 content_height（仅增大）。
    // R4335：欠计门 +0.5 → +1.0——taffy 对盒边按绝对位置网格取整（CSS §9.4.1 对齐
    // 像素网格；taffy round_layout），单文本节点的 anon 块 measure 与 stored IFC 同源
    // 同值（如 18.624），网格取整后 taffy 高与未取整内容差恒 <1px（|round(x+δ)−round(x)−δ|
    // <1）；而 R935 真欠计（ctx_node = 首文本节点，sibling 片段整行丢失）差 ≥ 1 行盒。
    // 旧 +0.5 门放进纯取整噪声（run-in-text-between-001：taffy 18 @流顶 26.624 → 回写
    // 未取整 18.624，后继块整体 +0.624 亚像素错相位 → 1.08% 恒等族签名）。
    if box_node.fragment_node_ids.is_some()
        && let Some(lines) = &box_node.inline_layout
        && !lines.is_empty()
    {
        let content_h = lines.iter().map(|l| l.y + l.height).fold(0.0f32, f32::max);
        if content_h > box_node.content_height + 1.0 {
            grew = content_h - box_node.content_height;
            box_node.content_height = content_h;
            box_node.height += grew;
        }
    }
    // ② auto-height 容器，含匿名块子 / R109 拆分 inline 子 / 后代增长 → 重算 content_height
    //   = max in-flow 非 float 子盒 border-box 底（仅增大）。max-bottom（CSS §10.6.3）覆盖
    //   「anon 自身欠计」+「容器未把已正确 anon 计入」+「R109 split inline 子盒（is_r109_split）
    //   自身高度已被 ①/② 修对但容器 taffy 测高仍欠计」三种。仅增大守卫避负 margin/margin
    //   折叠误收缩（同 R699 策略）。has_r109_split_child 守 narrow：仅含 R109 拆分 inline 直接
    //   子的容器受影响（welcome 无 R109 split，零回归；区别 R1163 broad「全容器」gate 致 welcome
    //   +12.57pp 回归）。
    let has_anon_child = box_node.children.iter().any(|c| c.fragment_node_ids.is_some());
    let has_r109_split_child = box_node.children.iter().any(|c| c.is_r109_split);
    if auto_h && (has_anon_child || has_r109_split_child || descendant_growth > 0.0) {
        let max_bottom = box_node
            .children
            .iter()
            .filter(|c| !c.is_absolute && !c.is_fixed && matches!(c.float, FloatValue::None))
            .map(|c| c.y + c.height)
            .fold(0.0f32, f32::max);
        if max_bottom > box_node.content_height + 0.5 {
            let delta = max_bottom - box_node.content_height;
            box_node.content_height = max_bottom;
            box_node.height += delta;
            grew += delta;
        }
    }
    grew
}

/// CSS §8.3.1：min-height 溢出时阻止子元素 margin「穿透」父元素底部。
///
/// 规则（CSS 2.1 §8.3.1「Adjoining margins」）：块级元素的上/下 margin 只有在其
/// `height` 计算为 `auto` 且 `min-height` 为零时才彼此 adjoining，从而允许末子
/// `margin-bottom`「collapse through」父元素底部（父元素有效下 margin = 末子
/// margin-bottom）。当 `min-height` 把块撑到高于其 in-flow 内容时，末子 margin 不再
/// 穿透——父元素下 margin 应回到自身声明值，后续兄弟紧随父元素。
///
/// taffy 0.7 的 CollapsibleMarginSet 未实现此 min-height 细节：`#parent{min-height:100px}`
/// 包 `#child{height:30px;margin-bottom:550px}`（parent 无 border/padding）时，
/// child 的 550px margin 仍穿透 parent，使后续 footer 被推到 y=parent_bottom+550
/// （`margin-collapse-min-height-001`：应 150px 绿块却渲染成 700px）。
///
/// 本 pass 自顶向下：对每个**容器**，遍历其块级 in-flow 子元素，当一个子元素是
/// min-height 溢出型（min-height_px > 其 in-flow 内容 border-box 底边最大值），把它
/// margin_bottom 超出**自身声明值**的部分（=穿透进来的末子 margin）剥离，并把该子
/// 之后所有兄弟 `.y` 上移同样像素，同时收紧容器 content_height/height。
///
/// 仅在「min-height 真正溢出内容」时触发（`margin-collapse-min-height-003`：
/// min-height:5px < content 30px 时 min-height 不生效，穿透仍合法——本 pass 跳过）。
/// 守卫：仅 block-level、height:auto、非 BFC、无 bottom border/padding 的元素受影响
/// （border/padding 已使 margin 不 adjoining；BFC/abspos 已隔离）。
pub(super) fn prevent_collapse_through_min_height(box_node: &mut LayoutBox, styles: &HashMap<NodeId, ComputedStyle>) {
    use zero_css_parser::values::LengthValue;

    // 先递归子元素（深度优先；本 pass 只读父级与直接子级几何，不依赖子级已修正，
    // 但递归保证整树都被处理）。
    let children_ids: Vec<Option<NodeId>> = box_node.children.iter().map(|c| c.node_id).collect();

    // 收集每个块级 in-flow 子元素的「是否 min-height 溢出」+ 被剥离的 margin 量，
    // 按文档顺序应用累计位移。
    // blocked_margin[i] = 若 children[i] 是 min-height 溢出型且其 margin_bottom 含穿透量，
    //   则为应剥离的像素（>0）；否则 0。
    let mut blocked: Vec<f32> = vec![0.0; box_node.children.len()];
    for (i, child) in box_node.children.iter().enumerate() {
        // 仅 block-level、in-flow（非 float/abspos）子元素。
        if !child.is_block_level || !matches!(child.float, FloatValue::None) || child.is_absolute || child.is_fixed {
            continue;
        }
        let Some(style) = child.node_id.and_then(|id| styles.get(&id)) else {
            continue;
        };
        // 仅 height:auto（min-height 仅对 auto-height 块产生「撑高」语义）。
        if !matches!(style.height, LengthValue::Auto) {
            continue;
        }
        // BFC 元素的 margin 已与外界隔离（不与父/兄弟折叠），无需处理。
        if crate::margin_collapse::establishes_bfc(child) {
            continue;
        }
        // border/padding-bottom > 0 时 margin 已不 adjoining（穿透本就不发生）。
        if child.border_bottom > 0.0 || child.padding_bottom > 0.0 {
            continue;
        }
        // 解析 min-height（真实长度按当前 style 的 font-size；百分比需 definite CB，此处保守不触发）。
        let min_h_px = resolve_postprocess_real_length(&style.min_height, style).unwrap_or(0.0);
        if min_h_px <= 0.0 {
            continue;
        }
        // in-flow 内容 border-box 底边最大值（相对 child 内容盒顶；child.y 为子相对父内容盒顶，
        // 子内孙相对 child 内容盒顶——这里取 child 的 content_height 作为 in-flow 内容伸展量，
        // 已由 taffy 算好；margin 不计入伸展）。
        // content_extent = child 内 in-flow 孙元素的最大 (y + height)，无孙则为 0。
        let content_extent = in_flow_content_extent(child);
        // min-height 溢出 = min-height 把块撑到高于内容。
        if (min_h_px - content_extent) <= 0.5 {
            continue;
        }
        // child 的声明 margin-bottom（真实长度按当前 style 的 font-size；非 real length 视为 0）。
        let declared_mb = resolve_postprocess_real_length(&style.margin_bottom, style).unwrap_or(0.0);
        // 穿透量 = 实际 margin_bottom（含 collapse-through 进来的末子 margin）− 声明值。
        let through = (child.margin_bottom - declared_mb).max(0.0);
        if through > 0.5 {
            blocked[i] = through;
        }
    }

    // 应用：累计位移 shift，对每个子元素按文档顺序上移 .y，并在 min-height 溢出子之后
    // 增大 shift（后续兄弟上移）。最后收紧容器自身高度。
    if blocked.iter().any(|b| *b > 0.5) {
        let mut shift: f32 = 0.0;
        let mut total_blocked = 0.0;
        for (i, child) in box_node.children.iter_mut().enumerate() {
            if shift > 0.5
                && child.is_block_level
                && matches!(child.float, FloatValue::None)
                && !child.is_absolute
                && !child.is_fixed
            {
                child.y -= shift;
            }
            if blocked[i] > 0.5 {
                // 剥离穿透 margin：child.margin_bottom 回到声明值。
                child.margin_bottom -= blocked[i];
                shift += blocked[i];
                total_blocked += blocked[i];
            }
        }
        // 收紧容器 content_height / height（剥离的 margin 不再占父高度）。
        if total_blocked > 0.5 {
            box_node.content_height = (box_node.content_height - total_blocked).max(0.0);
            let pb = box_node.padding_top + box_node.padding_bottom + box_node.border_top + box_node.border_bottom;
            box_node.height = (box_node.height - total_blocked).max(pb);
        }
    }

    // 递归子元素。
    let _ = children_ids;
    for child in box_node.children.iter_mut() {
        prevent_collapse_through_min_height(child, styles);
    }
}

/// 计算一个块级 LayoutBox 内 in-flow（非 float/abspos）子元素 border-box 底边的
/// 最大值（相对自身内容盒顶），无 in-flow 子元素则返回 0。用于 §8.3.1 判定
/// min-height 是否「溢出内容」。
pub(super) fn in_flow_content_extent(box_node: &LayoutBox) -> f32 {
    let mut extent: f32 = 0.0;
    for child in &box_node.children {
        if !child.is_block_level || !matches!(child.float, FloatValue::None) || child.is_absolute || child.is_fixed {
            continue;
        }
        extent = extent.max(child.y + child.height);
    }
    extent
}

/// R1371：abspos flex 容器内替换 flex item 的 cross-stretch + transferred-size 后处理。
///
/// **根因**：abspos 元素（`position:absolute` + `top`+`bottom` Px）的 definite height
/// 由 taffy 0.12 在 content layout **之后**解析（或由 ZW abspos postprocess 设入），
/// 故 taffy 跑 flex item 布局时容器 cross（horizontal-tb 下=height）仍为 auto（indefinite）
/// → 替换 item 既不 align-items:stretch（cross），transferred-size（main 从 cross×ratio）
/// 也不 fire（R1366 gate 要求容器 cross Px）。驱动案 css-flexbox/flex-abspos-inset-nested-002
/// （19.27%）：`.inner-flex{display:flex;position:absolute;top:0;bottom:0}` 内 `<img>`(1x1)
/// 应被 stretch 到容器高 300，再按 aspect-ratio(1:1) transferred 到 main 300 → 300×300；
/// 旧实现 img=1×1（全未发生）。
///
/// **本 pass**：后序遍历，对匹配 gate 的「cross(height) definite」row flex 容器，重 stretch
/// 其直接替换 item 的 cross，并按固有宽高比推 main。**紧 gate** 仅覆盖安全子集：
/// 容器须 flex/inline-flex + horizontal-tb + flex-direction row + CSS height Auto + align-items
/// 为 Stretch/Auto（默认）；definite cross 来源二选一——(a) **R1371 abspos**：容器 abspos +
/// top/bottom 均 Px（高度来自 inset stretch）；(b) **R1404 aspect-ratio**：容器有 aspect-ratio
/// + width Px（高度 = width/ratio 派生 definite，env `ZW_ASPECT_RATIO_FLEX_STRETCH=0` 关闭）。
///
/// item 须 replaced + 有 intrinsic + width/height 均 Auto（无 definite 尺寸）。
pub(super) fn restretch_abspos_flex_replaced_items(
    box_node: &mut LayoutBox,
    styles: &HashMap<NodeId, ComputedStyle>,
    img_sizes: &HashMap<NodeId, (f32, f32)>,
) {
    use zero_style_system::WritingModeValue;

    // 先递归子元素（后序：本 pass 只读父级 ComputedStyle + 直接子级几何，不依赖子级已修正，
    // 但递归保证整树处理）。
    for child in box_node.children.iter_mut() {
        restretch_abspos_flex_replaced_items(child, styles, img_sizes);
    }

    // gate：本节点是否为「cross(height) definite 的 row flex 容器」。R1371：abspos top+bottom
    // 拉伸出 definite height；R1404 扩 aspect-ratio（width/ratio 派生 definite height）。
    let style = match box_node.node_id.and_then(|id| styles.get(&id)) {
        Some(s) => s,
        None => return,
    };
    if !matches!(style.display, DisplayValue::Flex | DisplayValue::InlineFlex) {
        return;
    }
    // horizontal-tb 下 cross = height；vertical 模式主/交叉轴互换（R109 territory），跳过。
    if !matches!(style.writing_mode, WritingModeValue::HorizontalTb) {
        return;
    }
    // 仅 row：cross = height。column 时 height 是 main，另案。
    if !matches!(style.flex_direction, FlexDirectionValue::Row) {
        return;
    }
    // 容器 CSS height 须 Auto（definite 值来自 abspos-stretch 或 aspect-ratio，非 CSS height）；
    // 否则 taffy 已用 definite cross stretch 过 item。
    if !matches!(style.height, LengthValue::Auto) {
        return;
    }
    // definite cross 来源：(a) abspos top+bottom 双轴 inset stretch；(b) R1404 aspect-ratio。
    let abspos_stretch = box_node.is_absolute
        && resolve_postprocess_real_length(&style.top, style).is_some()
        && resolve_postprocess_real_length(&style.bottom, style).is_some();
    let aspect_ratio_stretch = std::env::var("ZW_ASPECT_RATIO_FLEX_STRETCH").as_deref() != Ok("0")
        && style.aspect_ratio.is_some()
        && resolve_postprocess_real_length(&style.width, style).is_some();
    if !abspos_stretch && !aspect_ratio_stretch {
        return;
    }
    // align-items 须为 stretch 语义（默认 Stretch；Auto 同）；FlexStart/Center/等不 stretch。
    if !matches!(style.align_items, AlignmentValue::Stretch | AlignmentValue::Auto) {
        return;
    }

    // 容器 cross 内容高（border-box height 减 padding+border）。
    let container_cross = (box_node.height
        - box_node.padding_top
        - box_node.padding_bottom
        - box_node.border_top
        - box_node.border_bottom)
        .max(0.0);

    // 对每个直接子（flex item）：替换元素 + 有 intrinsic + width/height Auto → stretch + transfer。
    for item in box_node.children.iter_mut() {
        if !item.is_replaced || item.is_absolute || item.is_fixed {
            continue;
        }
        if !matches!(item.float, FloatValue::None) {
            continue;
        }
        let Some(id) = item.node_id else {
            continue;
        };
        let Some(&(iw, ih)) = img_sizes.get(&id) else {
            continue;
        };
        // item 尺寸须 Auto（无 definite CSS 尺寸，才会 stretch/transfer）。
        let item_style = match styles.get(&id) {
            Some(s) => s,
            None => continue,
        };
        if !matches!(item_style.width, LengthValue::Auto) || !matches!(item_style.height, LengthValue::Auto) {
            continue;
        }
        // cross-stretch：item cross（height）= 容器 cross − item margin。
        let item_cross = (container_cross - item.margin_top - item.margin_bottom).max(0.0);
        item.height = item_cross;
        item.content_height =
            (item_cross - item.padding_top - item.padding_bottom - item.border_top - item.border_bottom).max(0.0);
        // transferred-size（R1015/R1017/R1366 谱系）：main（width）= cross × intrinsic ratio。
        if ih > 0.0 {
            let item_main = (item_cross * (iw / ih)).max(0.0);
            item.width = item_main;
            item.content_width =
                (item_main - item.padding_left - item.padding_right - item.border_left - item.border_right).max(0.0);
        }
    }
}

/// R4224（css-sizing-4 #stretch-fit-sizing）：flex 替换 item 显式 `stretch` cross 的
/// main 传递——column + width:stretch / row + height:stretch 的 item，cross = 容器
/// content cross（margin 后），main = cross_content × 固有比（flexbox-auto-minimum-001/002
/// 与 flexbox-flex-base-size-001/002：canvas 100×100 属性 + cross:stretch 应 200×200，
/// taffy 下 converter stretch→auto（R4086）塌 0×0）。
///
/// **历史**：本 pass 原 R1411 非 stretch 臂（auto cross item 按 laid cross × 固有比修
/// main）已移除——k38448 起 css-flexbox §9.4/§10.4 的 flexed/非 flexed main 解析由
/// sizing.rs taffy 重跑臂（`ZW_FLEX_CROSS_TRANSFER`）承载，LayoutBox 层按 laid cross
/// 反推 flexed main 与 §9.4 相悖（image-as-flexitem-size-006 img9/12/14）、htb 轴向
/// 假设对竖排 item 反向覆写（002v img13），A/B 实证移除后 252P/0F。kill-switch
/// `ZW_FLEX_COL_ASPECT_MAIN`（现仅辖 R4224 臂）。
pub(super) fn transfer_flex_replaced_cross_stretch_main(
    box_node: &mut LayoutBox,
    styles: &HashMap<NodeId, ComputedStyle>,
    img_sizes: &HashMap<NodeId, (f32, f32)>,
) {
    let enabled = PostprocessEnvFlag::new(postprocess_env_snapshot_enabled(), || {
        std::env::var("ZW_FLEX_COL_ASPECT_MAIN").as_deref() != Ok("0")
    });
    transfer_flex_replaced_cross_stretch_main_inner(box_node, styles, img_sizes, enabled);
}

fn transfer_flex_replaced_cross_stretch_main_inner(
    box_node: &mut LayoutBox,
    styles: &HashMap<NodeId, ComputedStyle>,
    img_sizes: &HashMap<NodeId, (f32, f32)>,
    enabled: PostprocessEnvFlag,
) {
    use zero_style_system::WritingModeValue;

    for child in box_node.children.iter_mut() {
        transfer_flex_replaced_cross_stretch_main_inner(child, styles, img_sizes, enabled);
    }

    if !enabled.value(|| std::env::var("ZW_FLEX_COL_ASPECT_MAIN").as_deref() != Ok("0")) {
        return;
    }
    let style = match box_node.node_id.and_then(|id| styles.get(&id)) {
        Some(s) => s,
        None => return,
    };
    if !matches!(style.display, DisplayValue::Flex | DisplayValue::InlineFlex) {
        return;
    }
    if !matches!(style.writing_mode, WritingModeValue::HorizontalTb) {
        return;
    }
    // column/column-reverse：main = height，cross = width；row/row-reverse：main = width，
    // cross = height（本 pass 仅接 cross:stretch 声明臂；非 stretch item 的 main 解析
    // 归 sizing.rs k38448 重跑臂）。
    let is_column = matches!(
        style.flex_direction,
        FlexDirectionValue::Column | FlexDirectionValue::ColumnReverse
    );
    let is_row = matches!(
        style.flex_direction,
        FlexDirectionValue::Row | FlexDirectionValue::RowReverse
    );
    if !is_column && !is_row {
        return;
    }
    // 容器须有 definite cross（column → width；row → height）。
    let container_cross_definite = if is_column {
        resolve_postprocess_real_length(&style.width, style)
    } else {
        resolve_postprocess_real_length(&style.height, style)
    };
    if container_cross_definite.is_none() {
        return;
    }

    for item in box_node.children.iter_mut() {
        if !item.is_replaced || item.is_absolute || item.is_fixed {
            continue;
        }
        if !matches!(item.float, FloatValue::None) {
            continue;
        }
        let Some(id) = item.node_id else {
            continue;
        };
        let Some(&(iw, ih)) = img_sizes.get(&id) else {
            continue;
        };
        if iw <= 0.0 || ih <= 0.0 {
            continue;
        }
        let item_style = match styles.get(&id) {
            Some(s) => s,
            None => continue,
        };
        // R4224（css-sizing-4 #stretch-fit-sizing）：definite `stretch` cross 可经 AR 传递
        // main——column + width:stretch / row + height:stretch 的替换 item，cross = 容器
        // content cross（margin 后），main = cross_content × 固有比（flexbox-auto-minimum-001/002
        // 与 flexbox-flex-base-size-001/002：canvas 100×100 属性 + cross:stretch 应 200×200，
        // taffy 下 converter stretch→auto（R4086）塌 0×0）。flex-basis:0 的 automatic minimum
        // 与 flex-base-size 的 content base 同以传递值为下限——直接写传递终值。
        let cross_stretch = (is_column && matches!(item_style.width, LengthValue::Stretch))
            || (is_row && matches!(item_style.height, LengthValue::Stretch));
        if cross_stretch {
            let frame_x = item.padding_left + item.padding_right + item.border_left + item.border_right;
            let frame_y = item.padding_top + item.padding_bottom + item.border_top + item.border_bottom;
            let cross_content = if is_column {
                (box_node.content_width - item.margin_left - item.margin_right - frame_x).max(0.0)
            } else {
                (box_node.content_height - item.margin_top - item.margin_bottom - frame_y).max(0.0)
            };
            if cross_content > 0.5 {
                if is_column {
                    let main_content = cross_content * (ih / iw);
                    item.width = cross_content + frame_x;
                    item.content_width = cross_content;
                    item.height = main_content + frame_y;
                    item.content_height = main_content;
                } else {
                    let main_content = cross_content * (iw / ih);
                    item.height = cross_content + frame_y;
                    item.content_height = cross_content;
                    item.width = main_content + frame_x;
                    item.content_width = main_content;
                }
            }
            continue;
        }
        // k38448：非 stretch 替换 item 的 main 解析（§9.4 flexed 无反向回传 / §10.4 非
        // flexed 单次重解）已移交 sizing.rs taffy 重跑臂，此处不再在 LayoutBox 层反推。
    }
}

/// 自上而下收紧百分比 max-height。
///
/// `cb_content_height` 为父级（包含块）的**明确**内容高度；为 `None` 表示父级高度
/// 由内容决定（CSS §10.5：此时百分比 height/max-height 视为 auto，不解析）。
/// R4038：空 grid 的显式 `grid-template-rows` 定值轨道总高（Px 简单列表才认）。
///
/// 仅当元素为 grid/inline-grid 且无子元素时由调用方启用。列表含 `repeat()`/`minmax()`/
/// `fr`/百分比/关键字轨道时返回 None（保守不抬）。非 grid 元素返回 None。
pub(super) fn empty_grid_definite_rows_height(style: &ComputedStyle) -> Option<f32> {
    if !matches!(
        style.display,
        zero_css_parser::values::DisplayValue::Grid | zero_css_parser::values::DisplayValue::InlineGrid
    ) {
        return None;
    }
    let rows = style.grid_template_rows.as_deref()?;
    if rows.is_empty() {
        return None;
    }
    let mut total = 0.0_f32;
    for token in rows.split_whitespace() {
        let lower = token.to_ascii_lowercase();
        if lower.ends_with("px")
            && !lower.contains('(')
            && let Ok(v) = token[..token.len() - 2].parse::<f32>()
        {
            total += v;
        } else {
            return None;
        }
    }
    (total > 0.0).then_some(total)
}

pub(super) fn clamp_percentage_max_height(
    box_node: &mut LayoutBox,
    cb_content_height: Option<f32>,
    styles: &HashMap<NodeId, ComputedStyle>,
    img_sizes: &HashMap<NodeId, (f32, f32)>,
) {
    use zero_css_parser::values::{BoxSizingValue, FlexWrapValue, FloatValue, LengthValue};
    use zero_style_system::property::types::{
        ColumnCountComputedValue, ColumnWidthComputedValue, LineClampComputedValue,
    };

    // absolute 元素的包含块语义不同（由 positioned ancestor / 视口决定），
    // 不在此处处理百分比 max-height（避免与 adjust_absolute_pct_to_viewport 重叠）。
    let style = if box_node.is_absolute {
        None
    } else {
        box_node.node_id.and_then(|id| styles.get(&id))
    };

    // R2057：abspos + max-height:fit-content/max-content 关键字 cap。
    // convert_max_length_to_dimension 把这些关键字转 taffy auto（无 max 约束），
    // 且 taffy 0.12 max_size 仅 LengthPercentageAuto（不支持 content keyword）→
    // abspos top+bottom + max-height:fit-content/max-content 无 cap 拉伸到 CB 高度
    //（position-absolute-fit-content：ZW 231px 应 131px）。本 pass 在 taffy 后跑
    //（children LayoutBox.height 已定），content_height = max child bottom 相对
    // content origin，把拉伸的 box height cap 到 content 高度。仅对 definite-content
    // abspos 有效（auto-content 子填满拉伸父 → content_h = stretched → no-op，安全）。
    if box_node.is_absolute
        && let Some(id) = box_node.node_id
        && let Some(s) = styles.get(&id)
    {
        let is_content_keyword = matches!(
            &s.max_height,
            LengthValue::FitContent(_) | LengthValue::MaxContent | LengthValue::MinContent
        );
        let is_min_content_keyword = matches!(
            &s.min_height,
            LengthValue::FitContent(_) | LengthValue::MaxContent | LengthValue::MinContent
        );
        if is_content_keyword || is_min_content_keyword {
            let content_top = box_node.padding_top + box_node.border_top;
            let pb = box_node.padding_top + box_node.padding_bottom + box_node.border_top + box_node.border_bottom;
            // content_height = max child bottom 相对 content origin（子 y 相对 padding/border box）
            let content_h = box_node
                .children
                .iter()
                .map(|c| (c.y + c.height - content_top).max(0.0))
                .fold(0.0_f32, f32::max);
            let cap_box = content_h + pb;
            // R4012：max 关键字 cap + min 关键字 floor（6：abspos min-height:max-content
            // + height:0 → 100）。
            if is_content_keyword && box_node.height > cap_box && cap_box > 0.0 {
                box_node.height = cap_box;
                box_node.content_height = content_h;
            }
            if is_min_content_keyword && box_node.height < cap_box - 0.5 && cap_box > 0.0 {
                box_node.height = cap_box;
                box_node.content_height = content_h;
            }
        }
    }

    // R5080（CSS2 §17.3 Applies-to）：min/max-height 不适用于 table-column-group /
    // table-column——taffy 层已清（converter column_vsize_suppressed），本后处理钳制层
    // （1)/1a)/1b)）须同门，否则 min-height 直写 box_node.height（min-height-applies-
    // to-005：colgroup min-height:1in 渲 96×96 红块，应无红）。
    let column_vsize_box =
        |s: &ComputedStyle| matches!(s.display, DisplayValue::TableColumn | DisplayValue::TableColumnGroup);
    // 1) 收紧：百分比 max-height 相对包含块内容高度解析
    if let (Some(style), Some(cb_h)) = (style.as_ref(), cb_content_height)
        && let LengthValue::Percentage(p) = &style.max_height
        && !column_vsize_box(style)
    {
        let pb = box_node.padding_top + box_node.padding_bottom + box_node.border_top + box_node.border_bottom;
        let is_border_box = matches!(style.box_sizing, BoxSizingValue::BorderBox);
        // max-height 按 box-sizing 作用在边框盒或内容盒
        let max_box_h = *p as f32 / 100.0 * cb_h;
        let max_content_h = if is_border_box {
            (max_box_h - pb).max(0.0)
        } else {
            max_box_h
        };
        if box_node.content_height > max_content_h {
            let clamped = max_content_h;
            box_node.content_height = clamped;
            box_node.height = clamped + pb;
        }
    }

    // 1c) R5108（CSS2 §10.4）：px（及可解析长度）max-height 对块盒的钳制——converter
    // 把 max_height 映射 taffy max_size，但 taffy 仅在 definite 约束路径消费（auto 高
    // 块盒 = 子 extent，不经 max clamp：margin-collapse-038 父 max-height:99px 渲 300
    // 应 99，探针 #a/#f 同谱；height definite 臂 #b 正常 50）。taffy 后在此补 max 侧
    // 钳制（与 1a) min 对称；spec §10.4 再运行次序 max 先 min 后，冲突时 min 胜——
    // 本臂置于 1a) 之前即此序）。content 关键字（1b)）/百分比（1)）disjoint，
    // resolve_postprocess_real_length 天然排除（含默认 none = Px(INFINITY) → None）。
    // 垂直盒跳过：max_height 槽被 wm-blind parse 的 max-block-size 别名共用，物理高
    // 钳制会错轴（R4566 同门）。kill-switch `ZW_BLOCK_MAXH_CLAMP=0` 回退。
    let vert_px_nocap = box_node.writing_mode.is_vertical_block_flow();
    // kill-switch 进程级读一次（bench-gate wide-tree：per-node env::var 线性查找致
    // block/flex_layout_1000_elements +54%/+36% 超预算）。
    static BLOCK_MAXH_CLAMP: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    let block_maxh_clamp = *BLOCK_MAXH_CLAMP.get_or_init(|| std::env::var("ZW_BLOCK_MAXH_CLAMP").as_deref() != Ok("0"));
    // 表族全门（含 table 本身——R1570：max-height 不压缩 table 固有内容，行高 75
    // 保持，max 语义由表 sizing 链处理）。
    let table_internal_1c = |s: &ComputedStyle| {
        matches!(
            s.display,
            DisplayValue::Table
                | DisplayValue::InlineTable
                | DisplayValue::TableRow
                | DisplayValue::TableRowGroup
                | DisplayValue::TableHeaderGroup
                | DisplayValue::TableFooterGroup
                | DisplayValue::TableCell
                | DisplayValue::TableCaption
                | DisplayValue::TableColumn
                | DisplayValue::TableColumnGroup
        )
    };
    if block_maxh_clamp
        && let Some(style) = style.as_ref().filter(|s| {
            !box_node.is_absolute
                    && !vert_px_nocap
                    && !column_vsize_box(s)
                    // R5108 门：本臂补 auto 高块盒的钳制；definite/stretch 高 taffy 已消费
                    // max_size（重钳致 block-height-010 stretch / table-cell-overflow-
                    // explicit-height-002 cell / max-height-stretch-relayout multicol 新红）。
                    // aspect-ratio 盒的高由 taffy 比传递 + maybe_clamp(min,max) 解析
                    //（fieldset-element-002 fieldset max-block-size × ratio 20/1，重钳
                    // 与 legend 特殊布局互扰 0.52%→1.40%），归 taffy 链，本臂跳过。
                    // line-clamp 宿主的块尺寸约束由 apply_cross_block_line_clamp 消费
                    //（R3766/R4181：截断行数 = 约束预算推导），本臂先行钳制会改写
                    // 预算输入（line-clamp-auto-with-ruby-005 新红），跳过。
                    && matches!(s.height, LengthValue::Auto)
                    // R-k219（css-sizing-4 §5.2 stretch-fit sizing）：max-height:stretch
                    // 不入本臂——resolve_postprocess_real_length 的 catch-all 落
                    // resolve_length(Stretch)=0.0（computed.rs 契约：无 CB 语境返 0）
                    // ＝把 stretch 盒钳到 content 0（block-height-001 cases 13-18
                    // got 0 实证，非 taffy percent）。stretch max 解析归 walker 臂：
                    // definite decorated 域 R-k193 else 钳、视零域 R-k219 臂、
                    // indefinite 视 auto（converter R-k219 块轴已映射 auto）。
                    && !matches!(s.max_height, LengthValue::Stretch)
                    && s.aspect_ratio.is_none()
                    && matches!(s.line_clamp, LineClampComputedValue::None)
                    && !table_internal_1c(s)
                    && matches!(s.column_count, ColumnCountComputedValue::Auto)
                    && matches!(s.column_width, ColumnWidthComputedValue::Auto)
        })
        && let Some(max_box_h) = resolve_postprocess_real_length(&style.max_height, style)
    {
        let pb = box_node.padding_top + box_node.padding_bottom + box_node.border_top + box_node.border_bottom;
        let is_border_box = matches!(style.box_sizing, BoxSizingValue::BorderBox);
        // max-height 按 box-sizing 作用在边框盒或内容盒（与 1) 百分比臂同式）。
        let max_content_h = if is_border_box {
            (max_box_h - pb).max(0.0)
        } else {
            max_box_h
        };
        if box_node.content_height > max_content_h {
            box_node.content_height = max_content_h;
            box_node.height = max_content_h + pb;
        }
    }

    // 1b) R4012（css-sizing-3 §5.2）：块盒 min/max-height 的 content 关键字
    // （min-content/max-content/fit-content）= 内容块尺寸（csswg #3973）。
    // converter 把关键字映射 auto/0（taffy 无 content-keyword 概念），taffy 后在此
    // 以「子 max bottom 相对 content origin」为内容高执行钳制——max 侧 cap、min 侧
    // floor（-2：height:0 + min-height:max-content → 100；3：height:200 + max-height:
    // max-content → 100）。abspos 分支已在此前处理（R2057）。
    // R4566（css-sizing #sizing-values）：垂直盒跳过本臂——`min/max-block-size` 别名经
    // wm-blind parse 落 min/max_height 槽，而块轴 sizing 属性的 content 关键字按规范
    // 「表现为属性初始值」（≡ none/auto），对垂直盒物理高（行内轴）做关键字 cap/floor
    // 是双重误映射（vert-block-size-small-or-larger-than-container-1 的
    // max-block-size:max-content 盒 124→17 塌缩 + 父盒 delta 连锁 124→17 实证）。
    // env ZW_VERT_MAXKW_NOCAP=0 回退旧行为（kill-switch，default-on）。
    let vert_maxkw_nocap =
        std::env::var("ZW_VERT_MAXKW_NOCAP").as_deref() != Ok("0") && box_node.writing_mode.is_vertical_block_flow();
    if let Some(style) = style
        .as_ref()
        .filter(|s| !box_node.is_absolute && !vert_maxkw_nocap && !column_vsize_box(s))
    {
        let content_kw = |v: &LengthValue| {
            matches!(
                v,
                LengthValue::MinContent | LengthValue::MaxContent | LengthValue::FitContent(_)
            )
        };
        let pb = box_node.padding_top + box_node.padding_bottom + box_node.border_top + box_node.border_bottom;
        // R4038（css-grid §7.2.3 显式轨道）：空 grid（无 item）的显式 `grid-template-rows`
        // 定值轨道照常占位——内容高 = Σ 定值轨道（block-size-with-min-or-max-content-4/5：
        // `grid-template-rows:100px` + min/max-height:max-content 应取 100，旧实现空容器
        // content_h=0 不钳不抬）。仅认全 Px 简单列表（含 repeat()/minmax()/fr 等返回
        // None → 不抬，避免过估）。
        // k38460（css-flexbox §9.9.2 × css-sizing-3 §5.2）：in-flow 子 y 已是父**内容盒
        // 相对**（engine.rs extract htb 臂统一 `child.y -= content_y`，flex/block/grid
        // 子一致），extent 不再扣 content_top（旧式双重扣除，容器每带 border/padding-top
        // 就短测 content_top：flex-container min/max-content-002 `.flex min/max` 全族
        // 16F 恒 −5=容器 border_top 实录）。abspos/fixed 子 extract 只剥 padding 且
        // R5378 剥 CB border 的位序在先，坐标口径未证——保持旧式 content_top 扣除零扰动。
        let content_top = box_node.padding_top + box_node.border_top;
        let content_h = box_node
            .children
            .iter()
            .map(|c| {
                let abs_border_rel = c.is_absolute || c.is_fixed;
                let top_corr = if abs_border_rel { content_top } else { 0.0 };
                (c.y + c.height - top_corr).max(0.0)
            })
            .fold(0.0_f32, f32::max)
            .max(empty_grid_definite_rows_height(style).unwrap_or(0.0));
        if content_h > 0.0 {
            if content_kw(&style.max_height) && box_node.height > content_h + pb + 0.5 {
                box_node.height = content_h + pb;
                box_node.content_height = content_h;
            }
            if content_kw(&style.min_height) && box_node.height < content_h + pb - 0.5 {
                box_node.height = content_h + pb;
                box_node.content_height = content_h;
            }
        }
    }

    // 1a) R587：百分比 min-height 相对包含块内容高度解析（与 1) max-height 对称）。
    // min-height:100% on child of definite-height parent → 解析为 cb_h 的百分比作内容高度下限。
    // min-height-094/095：div2 min-height:100%（父 div1 height:1in 明确）→ 96px。
    // 置于 max-height 之后使 min 优先于 max（§10.4）。
    if let Some(style) = style.as_ref().filter(|s| !column_vsize_box(s)) {
        let min_box_h = match &style.min_height {
            LengthValue::Percentage(p) => cb_content_height.map(|cb_h| *p as f32 / 100.0 * cb_h),
            other => resolve_postprocess_real_length(other, style),
        };
        if let Some(min_box_h) = min_box_h {
            let pb = box_node.padding_top + box_node.padding_bottom + box_node.border_top + box_node.border_bottom;
            let is_border_box = matches!(style.box_sizing, BoxSizingValue::BorderBox);
            let min_content_h = if is_border_box {
                (min_box_h - pb).max(0.0)
            } else {
                min_box_h
            };
            if box_node.content_height < min_content_h {
                box_node.content_height = min_content_h;
                box_node.height = min_content_h + pb;
            }
        }
    }

    // 1.5) Table 高度作为内容高度下限（CSS 2.1 §17.5.3）。
    // table 后处理（apply_table_size_constraints）此前完全忽略 style.height，仅用
    // intrinsic 行高填表格高度。CSS 规定 table 的 'height' 是内容高度的「下限」
    // （min 语义）：表格至少这么高，内容更高则增长。此处把 style.height
    // （Px 或可解析百分比）解析为内容高度下限，与已计算的 content_height 取 max。
    // 在此自上而下 pass 中处理以复用 cb_content_height 的「明确高度」语义：
    // 百分比仅当包含块高度明确时才解析，否则忽略（CSS §10.5）。
    if let Some(s) = style {
        let is_table = matches!(
            s.display,
            zero_css_parser::values::DisplayValue::Table | zero_css_parser::values::DisplayValue::InlineTable
        );
        if is_table {
            let specified_content_h: Option<f32> = match &s.height {
                LengthValue::Px(v) => {
                    let pb =
                        box_node.padding_top + box_node.padding_bottom + box_node.border_top + box_node.border_bottom;
                    let c = if matches!(s.box_sizing, BoxSizingValue::BorderBox) {
                        (*v as f32 - pb).max(0.0)
                    } else {
                        *v as f32
                    };
                    Some(c)
                }
                LengthValue::Percentage(p) => cb_content_height.map(|cb| *p as f32 / 100.0 * cb),
                _ => None,
            };
            if let Some(spec) = specified_content_h {
                let pb = box_node.padding_top + box_node.padding_bottom + box_node.border_top + box_node.border_bottom;
                // R586：table height 下限受 max-height 约束（CSS §10.4：max-height cap 优先于
                // height）。否则 height:3in + max-height:1in 经此 floor 拉回 288，覆盖
                // apply_table_size_constraints 已应用的 max-height cap（max-height-applies-to-013）。
                let spec = match &s.max_height {
                    LengthValue::Px(v) if *v != f64::INFINITY => spec.min((*v as f32 - pb).max(0.0)),
                    _ => spec,
                };
                if box_node.content_height < spec {
                    box_node.content_height = spec;
                    box_node.height = spec + pb;
                }
            }
        }
    }

    // 2) 计算本盒的「明确内容高度」供子元素百分比解析：
    //    - height: Px → 明确（按 box-sizing 折算内容高）
    //    - height: Percentage 且包含块明确 → 解析后明确
    //    - 其他（auto / 内容决定）→ 不明确，子元素百分比不解析
    let my_definite_content_height = style.and_then(|s| match &s.height {
        LengthValue::Px(v) => {
            let pb = box_node.padding_top + box_node.padding_bottom + box_node.border_top + box_node.border_bottom;
            let is_border_box = matches!(s.box_sizing, BoxSizingValue::BorderBox);
            let content = if is_border_box {
                (*v as f32 - pb).max(0.0)
            } else {
                *v as f32
            };
            Some(content)
        }
        LengthValue::Percentage(p) => cb_content_height.map(|cb| *p as f32 / 100.0 * cb),
        _ => None,
    });

    // R4112（CSS2.1 §9.2.1.1 anonymous block boxes）：匿名块盒在**百分比解析时被忽略**——
    // 匿名片段盒的子元素百分比高相对「最近非匿名祖先盒」的确定高解析（cb_content_height
    // 即父传入的该值），而非匿名片段自身（auto → taffy 侧 % 不解析，交由行内机制膨胀；
    // anonymous-boxes-001a：img height:50% 应 100px（div 200×50%），旧解析 784×784 全视口）。
    // 仅当本盒是 R109 匿名片段（fragment_node_ids 非 None）时穿透传递。
    // R5387（css-flexbox-1 §9.8 Cross-Axis Determination）：单行 flex 容器 + height:auto
    // 的 cross size（height）是 definite（items 最大外 cross size，min/max clamp）——taffy
    // 已按此定尺（flexbox-definite-sizes-003/004：innerFlex 布局高 100 正确），但 taffy 后
    // R1743 回填把 item（max-height:100%）撑到子底 9999，本 pass 收紧时 cb 解析断链
    //（height:auto → None）放过。单行 + 布局 content 高为正时以布局高作 definite cb，
    // 恢复百分比 max-height 收紧链。
    let cb_for_children = if box_node.fragment_node_ids.is_some() {
        cb_content_height
    } else if style.is_some_and(|s| {
        matches!(s.display, DisplayValue::Flex | DisplayValue::InlineFlex)
            && matches!(s.height, LengthValue::Auto)
            && matches!(s.flex_wrap, FlexWrapValue::Nowrap)
    }) && box_node.content_height > 0.0
    {
        Some(box_node.content_height)
    } else {
        my_definite_content_height
    };
    // R4112 续：匿名片段子的**主 height %** 同样穿透解析——taffy 相对匿名盒（indefinite）
    // 的解析结果作废，按最近非匿名祖先确定高重写（border-box 语义）。
    if box_node.fragment_node_ids.is_some()
        && let Some(cb_h) = cb_content_height
    {
        for child in box_node.children.iter_mut() {
            let Some(cid) = child.node_id else { continue };
            let Some(cs) = styles.get(&cid) else { continue };
            if let LengthValue::Percentage(p) = &cs.height {
                let pb = child.padding_top + child.padding_bottom + child.border_top + child.border_bottom;
                let box_h = (*p as f32 / 100.0 * cb_h).max(0.0);
                let content = if matches!(cs.box_sizing, BoxSizingValue::BorderBox) {
                    (box_h - pb).max(0.0)
                } else {
                    box_h
                };
                child.content_height = content;
                child.height = if matches!(cs.box_sizing, BoxSizingValue::BorderBox) {
                    box_h
                } else {
                    content + pb
                };
                // R4113（CSS2.1 §10.3.2）：替换子元素 width:auto + 固有比 + used 高确定 →
                // width = height × ratio（taffy 把块级 auto 宽拉伸到匿名片段宽——替换元素
                // 无此 fill 语义，匿名片段是 taffy Block 的近似产物；anonymous-boxes-001a：
                // img 100 高应 100 宽，旧拉伸 784）。比信号取解码固有尺寸（w/h）；无解码
                // 信号或零维不动避免除零误写。
                if matches!(cs.width, LengthValue::Auto)
                    && child.is_replaced
                    && let Some(&(iw, ih)) = img_sizes.get(&cid)
                    && iw > 0.0
                    && ih > 0.0
                {
                    let frame_w = child.padding_left + child.padding_right + child.border_left + child.border_right;
                    let w = (child.height * (iw / ih)).max(frame_w).max(1.0);
                    child.width = w;
                    child.content_width = (w - frame_w).max(0.0);
                }
            }
        }
    }
    for i in 0..box_node.children.len() {
        let shiftable_child = is_shiftable_in_flow_block(&box_node.children[i]);
        let old_extent = box_node.children[i].y + box_node.children[i].height + box_node.children[i].margin_bottom;
        clamp_percentage_max_height(&mut box_node.children[i], cb_for_children, styles, img_sizes);
        let new_extent = box_node.children[i].y + box_node.children[i].height + box_node.children[i].margin_bottom;
        let delta = new_extent - old_extent;
        if shiftable_child && delta.abs() > 0.5 {
            // row flex 容器：item 不参与块流（css-flexbox-1 §4）——不位移兄弟、
            // auto 交叉尺寸按 max item bottom 重算（definite 高不动）。此前块流
            // 增量记账把兄弟 y 平移 delta、容器高 +delta（空 display:table item 经
            // 表收缩/§17.5.3 下限往返后 github trending flex 行错位实证）。
            if is_row_flex_container(box_node, styles) {
                recompute_row_flex_cross_size(box_node, styles);
                continue;
            }
            for sibling in box_node.children.iter_mut().skip(i + 1) {
                if is_shiftable_in_flow_block(sibling) {
                    sibling.y += delta;
                }
            }
            let pb = box_node.padding_top + box_node.padding_bottom + box_node.border_top + box_node.border_bottom;
            if delta < 0.0 {
                // R5387：负 delta（clamp 收缩）退账不得低于剩余 in-flow 子 extent——父若未被
                // R1743 撑大（flex 容器高 = taffy 原值，从未含子的溢出高），裸退账把父过度
                // 收缩（flexbox-definite-sizes-003：innerFlex 100 被打到 0）；以子 clamp 后
                // 的实际覆盖兜底。被撑大 Block 父（content 已含旧 extent）退账后 ≥ 兜底，
                // 行为不变。
                let min_ch = box_node
                    .children
                    .iter()
                    .filter(|c| {
                        !c.is_absolute
                            && !c.is_fixed
                            && !c.is_sticky
                            && c.scroll_button_dir == 255
                            && matches!(c.float, FloatValue::None)
                    })
                    .map(|c| c.y + c.height + c.margin_bottom)
                    .fold(0.0f32, f32::max);
                let target = (box_node.content_height + delta).max(0.0).max(min_ch);
                box_node.content_height = target;
                box_node.height = (target + pb).max(pb);
            } else {
                box_node.content_height = (box_node.content_height + delta).max(0.0);
                box_node.height = (box_node.height + delta).max(pb);
            }
        }
    }

    // 3) R5108（CSS2 §10.6.3 + §8.3.1 adjoining）：本盒 bottom margin 与末 in-flow 子
    // bottom margin **不 adjoining**（本盒有 bottom border/padding——冒泡阻断点）且
    // height:auto 时，内容高须延伸到末子 **margin-box 底缘**（含塌穿链泄漏到
    // margin_bottom 的折叠值：margin-collapse-038 父 max-height:99 + 子 mb 100 塌穿
    // → 绿底容器内容高 199 = 99 + 100，非 99）。taffy 的 bottom_y_margin_offset 在
    // 两段式重跑/上方 delta 收缩传播后可能不存，此处按最终子盒态修复（仅延伸不收缩）。
    // 直接子 mb 场景（无塌穿）taffy 已含，max 守卫下 no-op。
    // 门：contain:size（内容不参与尺寸——css-contain contain-size-* 22 案新红源）、
    // flex/grid item（cross 由 flex 算法管理）、multicol 容器（列碎片化语义）、
    // table 内部盒（表布局管理行高）均跳过。
    let table_internal = |s: &ComputedStyle| {
        matches!(
            s.display,
            DisplayValue::TableRow
                | DisplayValue::TableRowGroup
                | DisplayValue::TableHeaderGroup
                | DisplayValue::TableFooterGroup
                | DisplayValue::TableCell
                | DisplayValue::TableCaption
                | DisplayValue::TableColumn
                | DisplayValue::TableColumnGroup
        )
    };
    static MARGIN_BOX_REPAIR: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    let margin_box_repair =
        *MARGIN_BOX_REPAIR.get_or_init(|| std::env::var("ZW_MARGIN_BOX_REPAIR").as_deref() != Ok("0"));
    if margin_box_repair
        && let Some(s) = style.as_ref().filter(|s| {
            !box_node.is_absolute
                && !box_node.writing_mode.is_vertical_block_flow()
                && !s.contain.has_size()
                && !box_node.is_flex_grid_item
                // flex/grid 容器：item margin 不折叠，taffy 已计入容器高。
                && !matches!(
                    s.display,
                    DisplayValue::Flex | DisplayValue::InlineFlex | DisplayValue::Grid | DisplayValue::InlineGrid
                )
                && matches!(s.column_count, ColumnCountComputedValue::Auto)
                && matches!(s.column_width, ColumnWidthComputedValue::Auto)
                && !table_internal(s)
        })
        && matches!(s.height, LengthValue::Auto)
        && (box_node.padding_bottom > 0.0 || box_node.border_bottom > 0.0)
    {
        if let Some(last_inflow) = box_node
            .children
            .iter()
            .rev()
            .find(|c| !c.is_absolute && !c.is_fixed && matches!(c.float, FloatValue::None))
        {
            // 因果门：仅当末子自身带可解析 max-height（即 1c) 臂刚对其钳制、taffy 的
            // bottom_y_margin_offset 含集不存于本盒高）时延伸——产品页 welcome 的
            // 塌穿泄漏末子（无 max-height）chromium 不延伸（修复致 21.91% smoke 回归），
            // 而 max-height 钳制形态（margin-collapse-038 父 99 + 泄漏 100）chromium
            // 按 §10.6.3 计入。泄漏门（mb > 声明值）防直接子声明 mb 重叠延伸
            //（border-dynamic-001/002 等五案新红域）。
            let last_mb_and_maxh = last_inflow.node_id.and_then(|id| styles.get(&id)).map(|cs| {
                (
                    resolve_postprocess_real_length(&cs.margin_bottom, cs),
                    resolve_postprocess_real_length(&cs.max_height, cs).is_some(),
                )
            });
            if let Some((Some(declared_mb), true)) = last_mb_and_maxh
                && last_inflow.margin_bottom > declared_mb + 0.5
            {
                let margin_box_bottom = last_inflow.y + last_inflow.height + last_inflow.margin_bottom;
                if margin_box_bottom > box_node.content_height + 0.5 {
                    box_node.content_height = margin_box_bottom;
                    let pb =
                        box_node.padding_top + box_node.padding_bottom + box_node.border_top + box_node.border_bottom;
                    box_node.height = margin_box_bottom + pb;
                }
            }
        }
    }
}

/// R4075（css-sizing-4 §4.2 transferred size + §5.2 clamp 顺序）：aspect-ratio 双 auto
/// 块的 **transferred min-width 不得覆盖显式 max-width**——taffy 的通用 min>max 约束表
/// 会把 min-height×ratio 推导的 transferred min-width（200）当最终宽压过显式
/// max-width（100），css-sizing-4 明确 transferred size 只是 min-width:auto 的推导值，
/// 与显式 max 矛盾时**显式 max 胜**（block-aspect-ratio-022：min-height:200 +
/// max-width:100 + ratio 1/1 应 100 宽，taffy 给 200）。
/// 本 pass 对 ratio>0 + width/min_width Auto + max_width 可解析 Px 的非替换块，把
/// 超 max 的宽收回到 max（同步 content_width；高度不变——高度已由高度链决定，
/// ratio 不再反推，与 R3912 显式侧语义一致）。
pub(super) fn clamp_transferred_min_width_to_max(box_node: &mut LayoutBox, styles: &HashMap<NodeId, ComputedStyle>) {
    use zero_css_parser::values::LengthValue;
    if let Some(id) = box_node.node_id
        && let Some(s) = styles.get(&id)
        && s.aspect_ratio.is_some_and(|r| r > 0.0)
        && matches!(s.width, LengthValue::Auto)
        && matches!(s.min_width, LengthValue::Auto)
        && matches!(s.writing_mode, zero_style_system::WritingModeValue::HorizontalTb)
        && !box_node.is_replaced
        && let Some(max_w) = resolve_postprocess_real_length(&s.max_width, s)
    {
        let frame = box_node.padding_left + box_node.padding_right + box_node.border_left + box_node.border_right;
        if box_node.width > max_w + 0.5 {
            let new_w = (max_w).max(frame);
            box_node.width = new_w;
            box_node.content_width = (new_w - frame).max(0.0);
            // R4075：width:auto 的 in-flow 块子跟随容器新宽（taffy 按旧 200 拉伸了子，
            // 容器收回 max 后子须同步；022 绿子 w=200 应 100）。
            let content_w = box_node.content_width;
            for child in &mut box_node.children {
                let child_auto = child
                    .node_id
                    .and_then(|cid| styles.get(&cid))
                    .is_some_and(|cs| matches!(cs.width, LengthValue::Auto));
                if child_auto
                    && !child.is_absolute
                    && !child.is_fixed
                    && matches!(child.float, FloatValue::None)
                    && (child.width - content_w).abs() > 0.5
                {
                    child.width = content_w;
                    let cframe = child.padding_left + child.padding_right + child.border_left + child.border_right;
                    child.content_width = (content_w - cframe).max(0.0);
                }
            }
        }
    }
    for child in &mut box_node.children {
        clamp_transferred_min_width_to_max(child, styles);
    }
}

/// R5110（css-sizing-3 §5.2 + csswg #3973）：替换元素上 `max-width/max-height:
/// min-content`（及同位 max-content）关键字的钳制。converter 把 max 侧关键字映射
/// taffy auto（不钳制，替换元素无内容可测）——chrome 对替换元素的 min-content 尺寸
/// 定义：有内在比（HTML dimension attributes 比或 CSS aspect-ratio）且另一轴有
/// 确定尺寸 → 按比**转递**（transferred size）；否则取该轴**内在尺寸**（attr 值）。
/// driving: replaced-max-width-min-content（canvas w:1000 h:100 max-width:min-content
/// 应 100×100）、replaced-max-height-min-content、svg-no-ar-max-height-min-content
/// （无比 svg 按 attr 高 100 钳）。仅替换元素命中；非替换的 min-content 测量域
/// （R1304 width 侧）不在此列。kill-switch `ZW_REPLACED_MINCONTENT_CLAMP=0`
///（default-on，OnceLock 进程级单读）。
pub(super) fn clamp_replaced_min_content_keywords(
    box_node: &mut LayoutBox,
    doc: &zero_dom::Document,
    styles: &HashMap<NodeId, ComputedStyle>,
) {
    static ON: OnceLock<bool> = OnceLock::new();
    // OPTIMIZATION：kill-switch 进程级单读（R5108 教训）。
    let on = *ON.get_or_init(|| std::env::var("ZW_REPLACED_MINCONTENT_CLAMP").as_deref() != Ok("0"));
    if !on {
        return;
    }
    for child in &mut box_node.children {
        clamp_replaced_min_content_keywords(child, doc, styles);
    }
    if !box_node.is_replaced {
        return;
    }
    let Some(nid) = box_node.node_id else {
        return;
    };
    let Some(style) = styles.get(&nid) else {
        return;
    };
    // HTML dimension attributes（canvas/svg/img 通用；0 与缺失同等——比需双轴 >0）。
    let (attr_w, attr_h) = doc
        .get(nid)
        .and_then(|n| match &n.kind {
            zero_dom::NodeKind::Element(elem) => {
                let parse = |name: &str| {
                    elem.get_attribute(name)
                        .and_then(|v| v.trim().parse::<f32>().ok())
                        .filter(|f| f.is_finite())
                };
                Some((parse("width"), parse("height")))
            }
            _ => None,
        })
        .unwrap_or((None, None));
    // 内在比：attr 双轴 >0 优先，其次 CSS aspect-ratio。
    let ratio = match (attr_w, attr_h) {
        (Some(w), Some(h)) if w > 0.0 && h > 0.0 => w / h,
        _ => style.aspect_ratio.filter(|_| !style.aspect_ratio_auto).unwrap_or(0.0),
    };
    if matches!(style.max_width, LengthValue::MinContent | LengthValue::MaxContent) {
        // 有比 → 另一轴确定尺寸转递；无比 → 本轴 attr 内在值。
        let mcw = if ratio > 0.0 {
            resolve_postprocess_real_length(&style.height, style).map(|h| h * ratio)
        } else {
            attr_w.filter(|w| *w > 0.0)
        };
        if let Some(mcw) = mcw.filter(|v| *v > 0.0) {
            let target = box_node.content_width.min(mcw);
            let delta = box_node.content_width - target;
            if delta > 0.5 {
                box_node.content_width = target;
                box_node.width = (box_node.width - delta).max(0.0);
            }
        }
    }
    if matches!(style.max_height, LengthValue::MinContent | LengthValue::MaxContent) {
        let mch = if ratio > 0.0 {
            resolve_postprocess_real_length(&style.width, style).map(|w| w / ratio)
        } else {
            attr_h.filter(|h| *h > 0.0)
        };
        if let Some(mch) = mch.filter(|v| *v > 0.0) {
            let target = box_node.content_height.min(mch);
            let delta = box_node.content_height - target;
            if delta > 0.5 {
                box_node.content_height = target;
                box_node.height = (box_node.height - delta).max(0.0);
            }
        }
    }
}

/// 从 calc 表达式中提取百分比和 px 偏移量。
///
/// 对于 `calc(100% - 6px)`，返回 `Some((100.0, -6.0))`。
/// 对于 `calc(50% + 10px)`，返回 `Some((50.0, 10.0))`。
/// R5519（k185）：加/减线性树行走（px/pct 双累加）——解析器把前导负项产成
/// 嵌套形（`calc(-25px + 25%)` → `(0px - 25px) + 25%`，2026-11-30 AST 探针
/// 实证），旧扁平二元匹配漏收 → px 偏移静默丢失（taffy percent-only 兜底，
/// width-interpolation [10px→100%] at(1.5) `calc(-5px + 150%)` 折叠 300px ≠
/// 145px 电池 P2F=12 铁证）。乘除/数学函数/非 px-非 % 叶维持域外 None。
pub(crate) fn extract_calc_percentage_and_offset(expr: &zero_css_parser::values::CalcExpr) -> Option<(f64, f64)> {
    use zero_css_parser::values::{CalcExpr, CalcOp, LengthValue};
    // 返回 (pct, px_offset) 线性分量（调用方解构序同旧扁平形）
    fn walk(e: &CalcExpr) -> Option<(f64, f64)> {
        match e {
            CalcExpr::Length(LengthValue::Px(v)) => Some((0.0, *v)),
            CalcExpr::Length(LengthValue::Percentage(pct)) => Some((*pct, 0.0)),
            CalcExpr::UnaryOp(_, inner) => {
                let (pct, px) = walk(inner)?;
                Some((-pct, -px))
            }
            CalcExpr::BinaryOp(left, op, right) => {
                let (lpct, lpx) = walk(left)?;
                let (rpct, rpx) = walk(right)?;
                match op {
                    CalcOp::Add => Some((lpct + rpct, lpx + rpx)),
                    CalcOp::Subtract => Some((lpct - rpct, lpx - rpx)),
                    _ => None,
                }
            }
            _ => None,
        }
    }
    walk(expr)
}

/// 全元素 position:relative 偏移（已弃用 — 会与 taffy block-level 偏移双重计数）。
/// 保留供参考，新代码使用 apply_relative_offsets_inline。
#[allow(dead_code)]
pub(super) fn apply_relative_offsets(root: &mut LayoutBox, styles: &HashMap<NodeId, ComputedStyle>) {
    // 仅对 position:relative 应用视觉偏移（不含 sticky，sticky 偏移需宿主层滚动驱动）
    let is_rel = root.node_id.is_some_and(|id| {
        styles
            .get(&id)
            .is_some_and(|s| matches!(s.position, PositionValue::Relative))
    });
    if is_rel {
        let (dx, dy) = resolve_relative_inset(root, styles);
        if dx != 0.0 || dy != 0.0 {
            root.x += dx;
            root.y += dy;
        }
    }
    for child in &mut root.children {
        apply_relative_offsets(child, styles);
    }
}

/// 从 ComputedStyle 中解析 position:relative 的 top/left 偏移量。
#[allow(dead_code)]
pub(super) fn resolve_relative_inset(box_node: &LayoutBox, styles: &HashMap<NodeId, ComputedStyle>) -> (f32, f32) {
    use zero_css_parser::values::LengthValue;
    let Some(node_id) = box_node.node_id else {
        return (0.0, 0.0);
    };
    let Some(style) = styles.get(&node_id) else {
        return (0.0, 0.0);
    };
    // CSS §9.4.3/§9.3.2：relative 定位偏移——水平取 left（无 left 时取 right，
    // 正值向左偏移），垂直取 top（无 top 时取 bottom，正值向上偏移）（R716）。
    // 本函数仅处理 Px；Em/Rem/Percent 与 taffy 0.7 percent-inset 限制（R711）同谱系。
    let dx = match &style.left {
        LengthValue::Px(v) => *v as f32,
        _ => match &style.right {
            LengthValue::Px(v) => -(*v as f32),
            _ => 0.0,
        },
    };
    let dy = match &style.top {
        LengthValue::Px(v) => *v as f32,
        _ => match &style.bottom {
            LengthValue::Px(v) => -(*v as f32),
            _ => 0.0,
        },
    };
    (dx, dy)
}

/// R4210（CSS §9.4.3）：taffy 0.7 对 block-level `position:relative` 的**正 top/bottom
/// 实长 inset** 把位移计入父 content size——位移后的子底沿超出静态流底时父高膨胀、后续
/// in-flow 兄弟被整体下推（relpos-block-001/002 3.69%：「run-in contains relpos block」
/// 探针实证 +2em → 兄弟 +32px）。负 inset 不收缩（对称性三探针实证）。§9.4.3：relative
/// 偏移不得影响兄弟位置/父高度。
///
/// 本 pass 自底向上补偿：对实长 dy>0 的 block-level relpos 子，若静态底（y−dy+h）≤ 父
/// content_height（静态本已容纳）而位移底超出，则把超额从父 height/content_height 扣除，
/// 并对后续 in-flow 兄弟上移同量。taffy 已把子盒 y 位移到位（视觉正确），此处只修布局流。
///  dy<0 / 父定高（taffy 不膨胀定高容器）/ inline-level 均不触发。kill-switch
/// kill-switch `ZW_RELPOS_FLOW_LEAK=0`。R4211：default-on——015 交互已解
/// （sib_dy 静态底重建的 top 臂曾遮蔽 bottom 臂：top:Auto 走 resolve(Auto)=0，
/// 未落到 bottom:-1in → div2 静态底虚低 96 → inflation 虚增 96 → div2 被二次上移）；
/// 全量 A/B 净+2 零回归后转正。
pub(super) fn compensate_block_relpos_flow_inflation(root: &mut LayoutBox, styles: &HashMap<NodeId, ComputedStyle>) {
    if std::env::var("ZW_RELPOS_FLOW_LEAK").as_deref() == Ok("0") {
        return;
    }
    /// 后序遍历：返回本盒相对「静态流位置」收缩的总量（供父层上移本盒后续兄弟）。
    ///
    /// 逐层职责：
    /// 1. 先递归子代——子代返回的收缩量 d_i 在**本层**应用：i 之后的 in-flow 兄弟上移 d_i；
    /// 2. 再检测本盒 auto-h 下的 direct relpos 子膨胀（含子代已收缩后的新 content_height），
    ///    应用后并入返回总量；
    /// 3. 本盒 height/content_height 按总量收缩（仅 auto-h；定高容器不被 taffy 膨胀）。
    fn walk(b: &mut LayoutBox, styles: &HashMap<NodeId, ComputedStyle>) -> f32 {
        let mut total = 0.0f32;
        for i in 0..b.children.len() {
            let child_delta = walk(&mut b.children[i], styles);
            if child_delta > 0.0 {
                for sib in &mut b.children[i + 1..] {
                    if is_shiftable_in_flow_block(sib) {
                        sib.y -= child_delta;
                    }
                }
                total += child_delta;
            }
        }
        if total > 0.0 {
            let auto_h = b
                .node_id
                .and_then(|id| styles.get(&id))
                .is_some_and(|s| matches!(s.height, LengthValue::Auto));
            if auto_h {
                b.height -= total;
                b.content_height = (b.content_height - total).max(0.0);
            }
        }
        // 本层 direct relpos 子的膨胀回收（protruder 判定用已更新的 content_height）。
        let auto_h = b
            .node_id
            .and_then(|id| styles.get(&id))
            .is_some_and(|s| matches!(s.height, LengthValue::Auto));
        if !auto_h {
            return total;
        }
        let mut my_delta = 0.0f32;
        for i in 0..b.children.len() {
            let inflation = {
                let c = &b.children[i];
                let Some(style) = c.node_id.and_then(|id| styles.get(&id)) else {
                    continue;
                };
                if !c.is_relative || c.is_sticky || c.is_absolute || c.is_fixed || !c.is_block_level {
                    continue;
                }
                let dy = match &style.top {
                    LengthValue::Percentage(_) => None,
                    lv => resolve_postprocess_real_length(lv, style),
                }
                .or_else(|| {
                    match &style.bottom {
                        LengthValue::Percentage(_) => None,
                        lv => resolve_postprocess_real_length(lv, style),
                    }
                    .map(|v| -v)
                })
                .unwrap_or(0.0);
                if dy <= 0.0 {
                    continue;
                }
                let static_bottom = c.y - dy + c.height;
                let shifted_bottom = c.y + c.height;
                // 其它兄弟的**静态**底——taffy 已把 relpos 兄弟的 y 位移到位（含负向），
                // 其它内联定位取 y+height 后须回退其自身 dy 才是静态流位置
                //（position-relative-015：div2 bottom:-1in 视觉上移 96 → 表观底 96，
                //  静态底 192；不回退会虚增 inflation 96 → div2 被二次上移出画布）。
                let other_max = b
                    .children
                    .iter()
                    .enumerate()
                    .filter(|(j, sib)| {
                        *j != i && !sib.is_absolute && !sib.is_fixed && matches!(sib.float, FloatValue::None)
                    })
                    .map(|(_, sib)| {
                        let sib_dy = sib
                            .node_id
                            .and_then(|id| styles.get(&id))
                            .filter(|s| matches!(s.position, PositionValue::Relative))
                            .map(|s| {
                                // §9.4.3：top 优先，无 top 时取 bottom（负向）。Auto/百分比
                                // 均不参与实长重建（百分比由 R711 pass 另行处理）。
                                match (&s.top, &s.bottom) {
                                    (LengthValue::Percentage(_), _) => 0.0,
                                    (t, _) => resolve_postprocess_real_length(t, s)
                                        .or_else(|| match &s.bottom {
                                            LengthValue::Percentage(_) => None,
                                            lv => resolve_postprocess_real_length(lv, s).map(|v| -v),
                                        })
                                        .unwrap_or(0.0),
                                }
                            })
                            .unwrap_or(0.0);
                        sib.y - sib_dy + sib.height
                    })
                    .fold(0.0f32, f32::max);
                // 本子为「突出者」：父当前内容高 ≈ 位移后底沿（膨胀由本子贡献）。
                let is_protruder = (b.content_height - shifted_bottom).abs() <= 0.5;
                if !is_protruder || static_bottom > b.content_height + 0.5 {
                    0.0
                } else {
                    (shifted_bottom - static_bottom.max(other_max)).max(0.0)
                }
            };
            if inflation > 0.0 {
                b.height -= inflation;
                b.content_height -= inflation;
                my_delta += inflation;
                for sib in &mut b.children[i + 1..] {
                    if is_shiftable_in_flow_block(sib) {
                        sib.y -= inflation;
                    }
                }
            }
        }
        total + my_delta
    }
    walk(root, styles);
}

/// R711：block-level `position:relative` 的**百分比** inset（**仅 top/bottom `%`**）。
///
/// taffy 0.7 对 relative 元素：应用 Length inset；**水平（left/right %）也已应用**；
/// 但**丢弃垂直（top/bottom %）inset**（R715 实证：`.pct{relative;top:100%}` 不应用）。
/// CSS §9.4.3：top/bottom % 相对包含块高度解析（CB 高不明确→不解析）。本 pass 自上而下
/// 后处理：对 block-level relative 元素（非 abspos/fixed）补上 top/bottom % delta。
///
/// ★ 仅垂直轴——R850 实证 taffy 已应用 left/right %，本 pass 若也应用会 double-count 致
/// left-103/104/113、right-103/104、relpos-calcs-003/004/005 回归（0.46%→4.28%）。
/// inline-level relative（`apply_relative_offsets_inline`，Px）与 root（`resolve_relative_inset`，
/// Px）由各自路径处理，本 pass 与之正交（仅 block-level 垂直 %）。
///
/// 改 `box.y` 后其子树绝对坐标随累积偏移自然跟随（relative 偏移整个子树）。
pub(super) fn apply_block_relative_percent_insets(
    box_node: &mut LayoutBox,
    styles: &HashMap<NodeId, ComputedStyle>,
    viewport_height: f32,
) {
    use zero_css_parser::values::{DisplayValue, LengthValue};
    fn walk(
        b: &mut LayoutBox,
        cb_h: Option<f32>,
        parent_is_grid: bool,
        styles: &HashMap<NodeId, ComputedStyle>,
        strict_r711: PostprocessEnvFlag,
    ) {
        // top/bottom % 的 CB 高须**明确（definite）**——css-position-3 §relpos-insets：
        // "a relative-positioned element inset doesn't resolve against an indefinite size"
        //（position-relative-006：parent 仅有 min-height 无 height → indefinite → top:-10000%
        // 不解析）。R711 原仅 style.height==Px 视为 definite，漏掉 R1293 实证的 grid item
        // stretch-definite：grid item（style.height==Auto）在定高 grid 容器中经默认
        // align/justify-items:stretch 拉伸到定值 track，其高度 definite（relative-grandchild：
        // grid item auto-h 拉到 100px，孙 div top:-100% 应解析到 -100px；R711 严格 gate 把
        // auto-h grid item 判 None → 不解析 → 红可见）。
        //
        // R1293 gate（block-level）：
        //   definite = style.height==Px
        //              OR (style.height==Auto AND parent_is_grid AND cb_h.is_some())
        // cb_h.is_some() 已编码「父 grid 容器高度 definite」（grid 容器的 my_content_h）。
        // auto-height 普通 block 容器（position-relative-006）parent_is_grid=false → indefinite
        // → 不解析（与 chromium 一致）。inline 元素透传 cb_h（R1044 谱系）。
        // kill-switch `ZW_RELPOS_PCT_AUTO_CB=0`（default-on）回退 R711 严格 gate（仅 ==Px）。
        let strict_r711_value = strict_r711.value(|| std::env::var("ZW_RELPOS_PCT_AUTO_CB").as_deref() == Ok("0"));
        let style = b.node_id.and_then(|id| styles.get(&id));
        let height_definite = if strict_r711_value {
            style.is_some_and(|s| matches!(s.height, LengthValue::Px(_)))
        } else {
            style.is_some_and(|s| match s.height {
                LengthValue::Px(_) => true,
                LengthValue::Auto => parent_is_grid && cb_h.is_some(),
                _ => false,
            })
        };
        // css-position-3 §relpos-insets / CSS2 §10.1（containing-block-details）：
        // out-of-flow（abspos/fixed）盒本身是 positioned CB——descendant 的 top/bottom
        // % 对其 **used** height 解析，但 used height 须**非 auto 依内容**（out-of-flow
        // CB 有 non-auto height——percent/stretch/calc/top+bottom 双 inset 拉伸——时恒有
        // computed used 尺寸；纯 auto 依内容 → indefinite → % 不解析，
        // position-relative-016 13/14/15 chrome 锚 offset 0）。style height 为
        // Percentage/Calc 时 used 值已由 taffy 基/abspos pass 对其自身 CB 解析完毕
        //（zwprobe-k38340 A 形探针 dump 实证盒 used 200 已在而本通道 cb_h=None 致
        // top:50% 不解析；k383⑭ display 块化把 inline abspos 落回本通道后 016 6/7
        // 形翻面暴露）。R711/R1293 的 in-flow definite 门（style 形 gate）不适用于
        // 本臂，不受 kill-switch 影响。
        let my_content_h = if b.is_absolute || b.is_fixed {
            let inset_stretched =
                style.is_some_and(|s| !matches!(s.top, LengthValue::Auto) && !matches!(s.bottom, LengthValue::Auto));
            let oof_h_definite = style.is_some_and(|s| !matches!(s.height, LengthValue::Auto)) || inset_stretched;
            oof_h_definite.then_some(b.content_height)
        } else if b.is_block_level {
            height_definite.then_some(b.content_height)
        } else {
            cb_h
        };
        // 本盒是否 grid 容器（传给子代作 parent_is_grid）。
        let my_is_grid = style.is_some_and(|s| matches!(s.display, DisplayValue::Grid | DisplayValue::InlineGrid));

        // 应用本盒 relative inset 修正（relative，非 abspos/fixed）。
        // Block-level residual real length 已被 converter 以 raw number 交给 taffy，因此此处只补
        // resolved_px - raw 的差值；Px 不动，Percent 仍遵守下面的专项规则。
        // ★ 仅 top/bottom%（垂直轴）——R850 实证 taffy 0.7 已应用 left/right%（水平轴），
        // 此处再应用会 double-count 致 left-103/104/113、right-103/104、relpos-calcs-003/004/005
        // 回归（0.46%→4.28%）。taffy 仅丢弃 top/bottom%（R715 实证），故本 pass 只补垂直轴。
        // ★ R1044：移除 is_block_level 门控——inline relative（如 R109-split span）的 top/bottom %
        // 同样被 taffy 丢弃，须一并补（position-relative-001：inline span top:100% 未应用）。
        if b.is_relative
            && !b.is_sticky
            && !b.is_absolute
            && !b.is_fixed
            && let Some(style) = style
        {
            let dx = if b.is_block_level {
                relative_real_length_delta(&style.left, style)
                    .or_else(|| relative_real_length_delta(&style.right, style).map(|v| -v))
            } else {
                None
            };
            if let Some(dx) = dx {
                b.x += dx;
            }

            // CSS §9.4.3：top 优先（否则 bottom，正值向上）。
            let dy = match &style.top {
                LengthValue::Percentage(p) => cb_h.map(|h| *p as f32 / 100.0 * h),
                lv if b.is_block_level => relative_real_length_delta(lv, style),
                _ => None,
            }
            .or_else(|| match &style.bottom {
                LengthValue::Percentage(p) => cb_h.map(|h| -(*p as f32 / 100.0 * h)),
                lv if b.is_block_level => relative_real_length_delta(lv, style).map(|v| -v),
                _ => None,
            });
            if let Some(dy) = dy {
                b.y += dy;
            }
        }

        for child in &mut b.children {
            walk(child, my_content_h, my_is_grid, styles, strict_r711);
        }
    }
    // 根的 CB = 视口（ICB）；根无 grid 父。
    let strict_r711 = PostprocessEnvFlag::new(postprocess_env_snapshot_enabled(), || {
        std::env::var("ZW_RELPOS_PCT_AUTO_CB").as_deref() == Ok("0")
    });
    walk(box_node, Some(viewport_height), false, styles, strict_r711);
}

/// R3768：跨块盒 line-clamp（css-overflow-4 §line-clamp）。
///
/// R2431 的行数截断只作用于**单个 IFC**（`InlineFormattingContext::apply_line_clamp_cap`）；
/// clamp 容器含 **block 子**时（line-clamp-008：`<div class=clamp>` 下 5 行 `.pre` div +
/// `.red` div + table …），clamp 点跨多个子盒——须累计各子的行数、在预算用尽的子内截断、
/// 并把后续 in-flow 子盒整体「跳过」（不渲染不占位，其内 abspos 随 CB 一起消失）。
///
/// 机制（在各子 IFC 终化后运行）：
/// 1. 容器样式 `line-clamp` = Count(n) → 预算 n；Auto → R3766 块尺寸约束数学（共享
///    `line_clamp_auto_max_lines`）。
/// 2. 按序遍历 in-flow block 子（跳过 abspos/fixed/float——非 in-flow 不计数不隐藏）：
///    叶子文本盒消耗 `inline_layout.len()` 行预算；超预算时截断该盒行数到余量并置
///    `line_clamp_clamped`（paint stored 路径据此补 ellipsis），其后所有 in-flow 兄弟
///    递归标记 `line_clamp_hidden`（几何清零 + inline_layout 清空 + paint 跳过整子树）。
///    嵌套 block 子递归下传剩余预算。
/// 3. 容器 `height` 为 auto 时收缩到可见内容 extent（隐藏盒高度已清零自然塌缩）。
///
/// env `ZW_CROSS_BLOCK_CLAMP=0` 关闭（kill-switch）。仅 horizontal-tb。
pub(super) fn apply_cross_block_line_clamp(
    root: &mut LayoutBox,
    styles: &HashMap<NodeId, ComputedStyle>,
    doc: &zero_dom::Document,
) {
    use zero_css_parser::values::{DisplayValue, FloatValue, LengthValue};
    if std::env::var("ZW_CROSS_BLOCK_CLAMP").as_deref() == Ok("0") {
        return;
    }
    fn limit_of(style: &ComputedStyle) -> Option<usize> {
        match &style.line_clamp {
            zero_style_system::property::types::LineClampComputedValue::Count(n) => Some(*n as usize),
            zero_style_system::property::types::LineClampComputedValue::Auto => {
                crate::inline::line_clamp_auto_max_lines(style)
            }
            _ => None,
        }
    }
    fn is_block_child(style: Option<&ComputedStyle>) -> bool {
        style.is_some_and(|s| {
            matches!(
                s.display,
                DisplayValue::Block | DisplayValue::Flow | DisplayValue::FlowRoot | DisplayValue::ListItem
            )
        })
    }
    fn hide_subtree(b: &mut LayoutBox) {
        b.line_clamp_hidden = true;
        b.width = 0.0;
        b.height = 0.0;
        b.content_width = 0.0;
        b.content_height = 0.0;
        b.inline_layout = None;
        for c in &mut b.children {
            hide_subtree(c);
        }
    }
    // 返回是否已耗尽预算（后续兄弟须隐藏）。
    // `ellipsis_host`：本层最后完整消耗预算的子盒 (idx, 消耗行数)——clamp point 落在
    // 该子末行末（R3770b）。后续任何子被 cap/隐藏时，省略号应附在该子末行末
    //（css-overflow-4：block-ellipsis 附于 clamp 前最后一行），置
    // `cap = Some(消耗行数)` + `clamped`（paint 截到自身行数 = no-op + 末行补 …）。
    /// R3780：walk 输出（嵌套递归逐层上抛的几何量）。
    struct WalkOutput {
        /// clamp 边界（本层内容盒坐标系，最后真实消耗预算的子盒底边）。
        boundary_y: f32,
        /// R3780：边界上被隐藏的零高自塌盒 margin-box 底（y+height+margin_bottom）。
        zero_margin_extent: f32,
    }

    fn walk_children(
        b: &mut LayoutBox,
        styles: &HashMap<NodeId, ComputedStyle>,
        remaining: &mut usize,
        ellipsis_host: &mut Option<(usize, usize)>,
        doc: &zero_dom::Document,
        out: &mut WalkOutput,
        auto_mode: bool,
    ) -> bool {
        let child_count = b.children.len();
        // R3918：**单 IFC 容器的原子内线隐藏**——容器自身 IFC 被 R2431 cap（stored
        // inline_layout 截到 n 行，`line_clamp_clamped=true`）时，行文本已被裁，但容器
        // 的**原子内线子盒**（inline-block/inline-flex/inline-grid/inline-table span，
        // line-clamp-032/033 的红 span）是独立 LayoutBox，仍被 paint 常规路径绘制——
        // clamp 点之后的原子内线须隐藏（css-overflow-4：atomic inlines after the clamp
        // point should be hidden）。判据：子盒 y（相对本层内容盒顶）≥ cap 边界
        //（n × 容器 used line-height）。未 clamped（行数 < cap）不触发。
        // 非原子内线的普通 inline 文本片段盒不在此列——其 glyph 已被 stored 截断。
        if b.line_clamp_clamped
            && let Some(cap) = b.line_clamp_cap
        {
            let container_style = b.node_id.and_then(|id| styles.get(&id));
            let lh = container_style
                .and_then(|s| {
                    crate::inline::container_used_line_height_px(
                        s,
                        zero_style_system::computed::resolve_length(&s.font_size, 16.0, None, None),
                    )
                })
                .unwrap_or(19.2) as f32;
            let boundary = cap as f32 * lh;
            for child in b.children.iter_mut() {
                let is_atomic_inline = child.node_id.and_then(|id| styles.get(&id)).is_some_and(|s| {
                    matches!(
                        s.display,
                        DisplayValue::InlineBlock
                            | DisplayValue::InlineFlex
                            | DisplayValue::InlineGrid
                            | DisplayValue::InlineTable
                    )
                });
                if is_atomic_inline && child.y >= boundary - 0.5 && child.height > 0.5 {
                    hide_subtree(child);
                }
            }
        }
        let mut exhausted = false;
        for idx in 0..child_count {
            let (is_in_flow_block, has_lines) = {
                let c = &b.children[idx];
                let style = c.node_id.and_then(|id| styles.get(&id));
                let in_flow =
                    !c.is_absolute && !c.is_fixed && matches!(c.float, FloatValue::None) && is_block_child(style);
                (in_flow, c.inline_layout.as_ref().map_or(0, |l| l.len()))
            };
            // R3773：**inline 流载体**——R109 split inline（如 line-clamp-030 的 `<span>` 包
            // [inline 片段 + block div] 序列）是 display:Inline 的盒，但持有跨块流。旧实现
            // 落入非 block-display 分支仅 `continue` → 整簇不 clamp（030/webkit-002/auto-
            // 035/033 同值 10.45% 族全量不裁）。此类载体视同递归入口（下方 block-孙分支）。
            // 判定：in-flow（非 ooflow/float）+ display:Inline + 直接子含 block 盒。
            // PERF：仅对非 block 子计算（block 子走块路径无需此判定），且 block-孙扫描
            // 复用下方 `has_block_grandchildren` 的结果（一次遍历，两处消费）。
            let is_inline_flow_carrier;
            let has_block_grandchildren;
            {
                let c = &b.children[idx];
                if is_in_flow_block {
                    has_block_grandchildren = c.children.iter().any(|g| {
                        let gs = g.node_id.and_then(|id| styles.get(&id));
                        !g.is_absolute && !g.is_fixed && matches!(g.float, FloatValue::None) && is_block_child(gs)
                    });
                    is_inline_flow_carrier = false;
                } else {
                    let style = c.node_id.and_then(|id| styles.get(&id));
                    let in_flow = !c.is_absolute && !c.is_fixed && matches!(c.float, FloatValue::None);
                    let is_inline = in_flow && style.is_some_and(|s| matches!(s.display, DisplayValue::Inline));
                    has_block_grandchildren = false;
                    is_inline_flow_carrier = is_inline
                        && !c.children.is_empty()
                        && c.children.iter().any(|g| {
                            let gs = g.node_id.and_then(|id| styles.get(&id));
                            !g.is_absolute && !g.is_fixed && matches!(g.float, FloatValue::None) && is_block_child(gs)
                        });
                }
            }
            if !is_in_flow_block && !is_inline_flow_carrier {
                // R3789 调查记录（float 上浮——未采用）：clamp 点前 float 上浮到前序子
                // 末行盒顶（CSS2 §9.5.1 规则 4/5 近似）使 006 收敛 1.16%→0.35%，但
                // auto-016（4.00%）/with-floats-005（1.04%）/with-floats-010（1.04%）
                // 三案回退——chromium 的跨块 float 定位不只由前块末行几何决定（ floats-005/
                // 010 的 float 上浮后与新位置内容重叠）。上浮需逐案 float-fits-beside 语义
                // （float 宽度 vs 上浮目标行可用宽），留独立切片。
                // R3788：预算已耗尽（remaining==0）但 `exhausted` 尚未置位时到达的
                // **float** 子——其源序位置在 clamp point 之后（css-overflow-4
                // with-floats-004 assert「floats … always hidden if they come after the
                // clamp point」）。旧 exhausted 仅在本子之后由后续子的 cap 置位：clamp
                // point 恰落在前序子末行末（004 的 .pre 恰耗尽 4 行预算）时，其后的
                // float 被遍历到时 exhausted 还没置 true → 漏隐藏（float 可见 + 容器被
                // float_bottom 撑高 189 应 135）。remaining==0 = 预算已在前序子处用尽 →
                // 本 float 必在点后 → 隐藏。remaining>0 时 clamp point 未达，float 可见
                //（with-floats-006：float 在 clamp 点前，照常渲染 + 容器裁剪）。
                // abspos/fixed 不适用（其可见性由 CB 位置语义决定，R3770b）。
                if !exhausted {
                    let child = &b.children[idx];
                    let is_float = !matches!(child.float, FloatValue::None);
                    if is_float && *remaining == 0 && !child.is_absolute && !child.is_fixed {
                        hide_subtree(&mut b.children[idx]);
                        continue;
                    }
                }
                if exhausted {
                    // R3770b：abspos/fixed 豁免本处隐藏。其 containing block = 本盒 b
                    //（或更近 positioned 祖先）——b 含 clamp point（预算在 b 内部某
                    // 兄弟处用尽）时 spec 判「CB precedes or contains clamp point →
                    // shown」（css-overflow-4，line-clamp-with-abspos-014：.rel 的
                    // top:0 abspos 须绘制）。CB 完全在 clamp point 后的 abspos 随其
                    // CB 盒在 entry 边界处被 hide_subtree 整体隐藏（011/012 路径），
                    // 不经此处。float 与其余非 in-flow 子（table 等非 block-display
                    // in-flow——line-clamp-008 的 table.red）仍隐藏。
                    let child = &b.children[idx];
                    let is_oof_positioned = child.is_absolute || child.is_fixed;
                    if !is_oof_positioned {
                        hide_subtree(&mut b.children[idx]);
                    }
                    continue;
                }
                // R3773：**inline 片段行计数**——R109 split inline 的文本片段盒（display:
                // Inline、in-flow、无 block 子）承载 clamp 容器流中的行盒（030 的
                // 「Line 1」/「Line 6」片段），其行计入跨块预算（css-overflow-4：same-BFC
                // 块内 inline 流行盒参与 clamp 计数）。行数 = round(h / 子盒自身 used
                // line-height)（R3772：行高取子盒样式）。限 display:Inline——table 等其余
                // 非 block-display in-flow 子（008 的 table.red）不在此列、保持可隐藏语义。
                // 未 host 标记（片段文本经容器 IFC 绘制，cap 不被其 paint 路径消费；
                // 030 族 clamp 点落在 block 子内，ellipsis host 为该 block 子）。
                {
                    let c = &b.children[idx];
                    let style = c.node_id.and_then(|id| styles.get(&id));
                    let is_inline = style.is_some_and(|s| matches!(s.display, DisplayValue::Inline));
                    let in_flow = !c.is_absolute && !c.is_fixed && matches!(c.float, FloatValue::None);
                    // R3773 踩坑：ruby 元素（027/028）同为 display:Inline 的非 block 子——
                    // 其盒高含注音（rt 可 3em），不是行盒行数，误计数/误收缩致两案回退。
                    // ruby/rt/rb 元素排除（按 DOM local_name；文档引用经 apply_cross_block_
                    // line_clamp 线程传入）。PERF：廉价检查前置（display/高度），doc 查找
                    // 仅对最终候选执行且不分配。
                    let ruby_candidate = in_flow && is_inline && c.height > 0.5;
                    let is_ruby = ruby_candidate
                        && c.node_id
                            .and_then(|id| doc.get(id))
                            .and_then(|n| match &n.kind {
                                zero_dom::NodeKind::Element(e) => Some(e.local_name()),
                                _ => None,
                            })
                            .is_some_and(|name| {
                                name.eq_ignore_ascii_case("ruby")
                                    || name.eq_ignore_ascii_case("rt")
                                    || name.eq_ignore_ascii_case("rb")
                            });
                    if ruby_candidate && !is_ruby {
                        let fs = style
                            .and_then(|s| {
                                crate::inline::container_used_line_height_px(
                                    s,
                                    zero_style_system::computed::resolve_length(&s.font_size, 16.0, None, None),
                                )
                            })
                            .unwrap_or(19.2) as f32;
                        let lines = ((c.height / fs).round() as usize).max(1);
                        if lines >= *remaining {
                            // 片段行数 ≥ 余量：clamp point 落在片段内。收缩到余量行数
                            //（其 glyph 由容器 IFC 绘制，paint 侧无 per-frag cap 机制，
                            // 030 族 clamp 点不落此处——真落到时由 ellipsis host 兜底）。
                            let take = *remaining;
                            *remaining = 0;
                            exhausted = true;
                            let c = &mut b.children[idx];
                            c.line_clamp_cap = Some(take);
                            c.line_clamp_clamped = true;
                            let visible_h = take as f32 * fs;
                            if (c.height - visible_h).abs() > 0.5 {
                                c.height = visible_h;
                            }
                            out.boundary_y = c.y + c.height;
                        } else {
                            *remaining -= lines;
                            out.boundary_y = c.y + c.height;
                        }
                    }
                }
                // R3918：**原子内线行计数与隐藏**——inline-block/inline-flex/inline-grid/
                // inline-table 子盒（line-clamp-032/033 的绿/红 span）各占 clamp 容器流的
                // 独立行（宽度 > 容器时换行，行数 = round(高/容器 lh)），预算按行消耗；
                // clamp 点落其上/后 → 隐藏（css-overflow-4：atomic inlines after the clamp
                // point should be hidden）。容器无直接文本（IFC 零行）时旧实现无任何计数
                // → 整簇不 clamp。
                {
                    let c = &b.children[idx];
                    let style = c.node_id.and_then(|id| styles.get(&id));
                    let in_flow = !c.is_absolute && !c.is_fixed && matches!(c.float, FloatValue::None);
                    let is_atomic_inline = style.is_some_and(|s| {
                        matches!(
                            s.display,
                            DisplayValue::InlineBlock
                                | DisplayValue::InlineFlex
                                | DisplayValue::InlineGrid
                                | DisplayValue::InlineTable
                        )
                    });
                    // R3918 探针记录：替换元素（img）同为原子内线，但 033 的 img 流经
                    // R109 split-inline 载体（display:Inline 盒持有跨块流），原子计数在
                    // 载体内部第二层递归重复消耗预算 → 绿行误隐藏。img 计数须等载体
                    // 内层 walk 的预算语义厘清（归 R3773 载体域）。
                    if in_flow && is_atomic_inline && c.height > 0.5 {
                        let container_style = b.node_id.and_then(|id| styles.get(&id));
                        let lh = container_style
                            .and_then(|s| {
                                crate::inline::container_used_line_height_px(
                                    s,
                                    zero_style_system::computed::resolve_length(&s.font_size, 16.0, None, None),
                                )
                            })
                            .unwrap_or(19.2) as f32;
                        let lines = ((c.height / lh).round() as usize).max(1);
                        // lines > remaining：clamp point 落在该原子内线的行内/之前 →
                        // 隐藏（css-overflow-4：clamp 点后的原子内线不显示）。
                        // lines == remaining：恰耗尽预算——本盒保留，后续由
                        // remaining==0 的既有隐藏分支接管（046 語义：最后一行内原子
                        // 内线可见）。
                        if lines > *remaining {
                            hide_subtree(&mut b.children[idx]);
                            *remaining = 0;
                            exhausted = true;
                        } else {
                            *remaining -= lines;
                            out.boundary_y = c.y + c.height;
                        }
                    }
                }
                continue;
            }
            if exhausted {
                hide_subtree(&mut b.children[idx]);
                continue;
            }
            // R3770：预算为 0 = clamp point 已在该子之前 → 整个子盒（含其 abspos/fixed
            // 后代与嵌套 CB 盒）都在 clamp point 之后 → 整体隐藏（css-overflow-4：
            // containing block 完全在 clamp point 之后的 abspos 不绘制）。旧实现递归下传
            // remaining=0 只 cap 掉 in-flow 文本子，嵌套 CB 盒自身及其 abspos 照留
            //（line-clamp-with-abspos-011/012/022：clamp 点后的 .rel 盒 + 天空蓝 abspos
            // 照绘，容器高不塌缩）。
            // R3770d：**零高子盒豁免**——clamp 边界上的空 div（h≈0）不占行预算，恰在
            // clamp point 处而非之后（css-overflow-4 with-abspos-023：clamp 容器内
            // L4 末的空 .rel 盒 fits before the clamp point → 其 abspos shown）。
            // 零高盒走正常消费（leaf 路径 lines=0 → remaining 不减），其后续有内容
            // 兄弟仍被本守卫/耗尽隐藏。
            // R3775：豁免加**位置判据**——零高盒 y 须 ≤ clamp 边界（boundary_y = 预算
            // 耗尽处最后一个可见子盒的底边）。auto-031 实证：`.collapse-through`/
            // `.rel`（h=0，含 abspos 后代）位于边界**之后**（margin-collapse 推到
            // y=138 > 128），Chromium 判「clamp point 在 .collapse-through 之前 →
            // .rel 及其 abspos 不绘制」——纯高度判据把边界后的零高盒一并豁免了。
            if *remaining == 0 && b.children[idx].height > 0.5 {
                // 有高盒无条件隐藏——clamp 边界 = 最后可见行盒底边，起点 ≥ 边界即
                // 「clamp point 之后」（012：.rel y == 边界但其 Line 5/6 内容全在点后 →
                // CB 完全在点后，R3770 机制）。R3775 A/B 实证加 y > boundary 判据会把
                // 「起点恰在边界」的有高 CB 盒（012/022、fixed-pos-012/017）一并豁免，
                // 四案回退——有高盒的内容位置由其内部递归/consumption 决定，不适用
                // 零高盒的「起点即位置」语义。
                hide_subtree(&mut b.children[idx]);
                exhausted = true;
                continue;
            } else if *remaining == 0 && b.children[idx].height <= 0.5 && b.children[idx].y > out.boundary_y + 0.5 {
                // R3775：边界之后的**零高**盒（.collapse-through/.rel 型——margin-collapse
                // 把空盒推到边界后）同样隐藏：css-overflow-4「clamp point 后内容不绘制」
                // 不豁免零高。023 的 .rel y == 边界 → `>` 严格比较保其豁免（abspos shown）。
                // 031 的 .rel（含 abspos 后代）y=138 > 128 → 隐藏（abspos 随 hide_subtree
                // 一并清零，Chromium assert「.rel after the clamp point → abspos won't
                // be visible」）。
                // R3780：零高盒的 margin-box 记入 `zero_margin_extent`——恰在边界上的
                // 自塌盒（auto-032 collapse-through y=133 ≤ 约束 138）其 bottom margin
                // 延伸 clamp 边界（assert「bottom margins … end at the clamp boundary」），
                // 容器收缩须保留该 margin（extent 只计 border-box 会少计）；真在边界后
                // 的（031 y=138+5=143 > 约束 128）由消费侧 min(constraint) 截掉。
                {
                    let z = &b.children[idx];
                    let mb = z.y + z.height + z.margin_bottom;
                    if mb > out.zero_margin_extent {
                        out.zero_margin_extent = mb;
                    }
                }
                hide_subtree(&mut b.children[idx]);
                exhausted = true;
                continue;
            }
            // R3771：**独立 BFC 子盒豁免**（css-overflow-4：line-clamp 的行计数跳过
            // independent formatting context 子树——其行不计预算、不截断、clamp 点后语义
            // 照常）。BFC 子盒在 clamp point 之前/跨（!exhausted）→ 完整渲染、零行预算
            // 消费（webkit-line-clamp-029 的 overflow:hidden .child 5 行全显；008 的两个
            // overflow:hidden div 行不计数，容器自身 IFC 行独占预算）；exhausted（在
            // clamp point 后）→ 走上方 exhausted 隐藏，此处不可达。
            // 判定：overflow ∈ {hidden, scroll, auto}（visible/clip 不建 BFC，CSS Overflow 3
            // §2.1/§2.2）。**不含** display:flow-root——auto-034 实证 flow-root 子行仍参与
            // clamp 计数（auto clamp point 落其 IFC 边界「clamp point between two IFCs」）。
            // float≠None 已在 in-flow 判定排除；table/flex/grid 等非 block-display 子走上方
            // 非 in-flow 分支不经此处。
            {
                let c = &b.children[idx];
                let is_bfc = c.node_id.and_then(|id| styles.get(&id)).is_some_and(|s| {
                    !matches!(s.overflow_x, OverflowValue::Visible | OverflowValue::Clip)
                        || !matches!(s.overflow_y, OverflowValue::Visible | OverflowValue::Clip)
                });
                // R3793：**fieldset 豁免**（css-overflow-3 webkit-line-clamp-027 assert
                // 「-webkit-line-clamp should skip over fieldsets」）——fieldset 内容行不
                // 计预算、不 cap、不隐藏（WebKit legacy clamp 语义中 fieldset 为独立渲染
                // 树，整棵子树照常渲染：027 ref 的 fieldset L3-L6 全显，clamp 点落在其后
                // 的 L7 末）。无 overflow:hidden（仅 border），R3771 overflow 判定不覆盖。
                let is_fieldset = c
                    .node_id
                    .and_then(|id| doc.get(id))
                    .and_then(|n| match &n.kind {
                        zero_dom::NodeKind::Element(e) => Some(e.local_name()),
                        _ => None,
                    })
                    .is_some_and(|name| name.eq_ignore_ascii_case("fieldset"));
                if is_bfc || is_fieldset {
                    continue;
                }
            }
            // has_block_grandchildren 已在 loop 头统一计算（R3773 PERF：块/载体双路复用）。
            // inline 流载体（carrier）同样走递归分支——其块子序列 = 跨块流。
            if has_block_grandchildren || is_inline_flow_carrier {
                let before = *remaining;
                let mut inner_host: Option<(usize, usize)> = None;
                let mut inner_out = WalkOutput {
                    boundary_y: out.boundary_y,
                    zero_margin_extent: 0.0,
                };

                exhausted = walk_children(
                    &mut b.children[idx],
                    styles,
                    remaining,
                    &mut inner_host,
                    doc,
                    &mut inner_out,
                    auto_mode,
                );
                // R3775：递归内部的 clamp 边界（其内部坐标系）换算回本层（子 y 相对
                // 本层内容盒顶）。
                let inner_abs = b.children[idx].y + inner_out.boundary_y;
                if inner_abs > out.boundary_y {
                    out.boundary_y = inner_abs;
                }
                // R3780：内部零高自塌盒 margin 上抛（内部坐标 → 本层坐标）。
                if inner_out.zero_margin_extent > 0.0 {
                    let abs = b.children[idx].y + inner_out.zero_margin_extent;
                    if abs > out.zero_margin_extent {
                        out.zero_margin_extent = abs;
                    }
                }
                // R3770b：递归内部用尽预算时，ellipsis host 责任在内部——若内部消耗了
                // 预算（last visible line 在嵌套盒内），由内部层标记（其自身 host 已在
                // 其 loop 尾应用），本层 host 记录作废；若内部零消耗（remaining==before，
                // clamp point 在嵌套盒边界 = 本层前一个子的末行末），保留本层 host。
                if exhausted && *remaining != before {
                    *ellipsis_host = None;
                }
                // R3770b：clamp 作用域内祖先盒高度压缩传播。递归可能在其内部置
                // `line_clamp_cap`（盒高收缩到可见行数）或 `line_clamp_hidden`（几何
                // 清零），该嵌套盒自身的高度不会自动收缩——重算其可见 extent（非隐藏
                // 子盒 max-bottom，子盒 y 相对该盒内容盒顶），大于才收缩（CSS §10.6.3
                // auto 高 = in-flow 子 border-box 最大底边；clamp 隐藏/截断后可见底边
                // 即真实内容高）。无 cap/hidden 时 extent == 当前高，no-op。
                // exhausted（预算在该盒内用尽）时同样压缩——顶层容器 extent 收缩
                //（walk 尾部）按子盒 max-bottom 取值，中间盒不收缩会多计（014）。
                {
                    let c = &mut b.children[idx];
                    let pb = c.padding_top + c.padding_bottom + c.border_top + c.border_bottom;
                    // R3780：extent 只计 **in-flow** 子——abspos/fixed 脱流不贡献 auto 高
                    //（CSS §10.6.3）。旧 fold 含 oof 子 → clamp 边界处的 abspos（其静态
                    // 位置在边界、本体可见，R3770b 豁免）把 extent 推到自身底边
                    //（auto-032：abspos h=100 静态位 y=133 → 容器收缩到 233 而非约束
                    // 138，橙色背景高出 95px = 13.70% diff 主源）。
                    let visible = || {
                        c.children
                            .iter()
                            .filter(|g| !g.line_clamp_hidden && !g.is_absolute && !g.is_fixed)
                    };
                    let extent = visible().map(|g| g.y + g.height).fold(0.0f32, f32::max);
                    // R5206（CSS2 §8.3.1/§10.6.3）：本盒有 bottom 框边（padding/border
                    // -bottom > 0）时，末可见 in-flow 子的 adjoining bottom margin 不与
                    // 盒外塌（框边阻断折叠组），属本盒 extent——022/024 的橙 .inner
                    // margin 4 经紫盒 bg 透出（紫盒高 140 = 框 2 + 橙 margin 8 + 橙盒
                    // 130，非 136）；023 紫盒无边框，margin 塌穿排除，原 fold 值即正确。
                    // declared 而非 collapsed-effective（R5205 025 判例：塌穿链已隐藏
                    // 子 margin 不计——024 的 .clamped-margin 20 已隐藏被 filter 排除，
                    // 此处仍取声明值防塌穿链记账漂移）。
                    let absorbed_margin = if c.padding_bottom + c.border_bottom > 0.5 {
                        visible()
                            .max_by(|a, g| {
                                (a.y + a.height)
                                    .partial_cmp(&(g.y + g.height))
                                    .unwrap_or(std::cmp::Ordering::Equal)
                            })
                            .and_then(|last| {
                                (last.declared_margin_bottom > 0.01).then_some(last.declared_margin_bottom)
                            })
                            .unwrap_or(0.0)
                    } else {
                        0.0
                    };
                    if extent > 0.0 && extent + absorbed_margin + pb < c.height - 0.5 {
                        let new_content = extent + absorbed_margin;
                        c.height = new_content + pb;
                        c.content_height = new_content;
                    }
                }
                if exhausted {
                    // 该盒（或其内部）用尽预算——host 责任已在内部标记（其 loop 尾）或
                    // 保留本层记录（内部零消耗，见上）。直接进下一轮隐藏后续兄弟。
                    continue;
                }
                // 嵌套盒完整消耗（remaining 减少）且未耗尽 → 记为本层 host 候选。
                if *remaining < before {
                    *ellipsis_host = Some((idx, before - *remaining));
                }
            } else {
                // 行数来源：stored IFC 行数；非 stored（paint 重跑 IFC，inline_layout
                // 为 None）按 content_height / used line-height 推导（.pre 等纯文本块
                // 行高一致，n = round(h/lh)）。R3768。
                // R3772：used line-height 取**该子盒自身**样式——行盒属于子盒的 IFC，其
                // 行高由子盒字体/line-height 决定（017 的 .child `font: 16px/32px
                // monospace`，而 clamp 容器 .clamp 无字体声明、line-height 继承 normal
                // ≈18.62px）。旧实现读父容器 b 的行高 → 017 行数估成 7、收缩高
                // 3×18.62=55.9px（应 3×32=96px）。子样式缺失时回退容器样式。
                let child_style = b.children[idx].node_id.and_then(|id| styles.get(&id));
                let container_style = b.node_id.and_then(|id| styles.get(&id));
                let lh = child_style
                    .or(container_style)
                    .and_then(|s| {
                        let fs = crate::inline::container_used_line_height_px(
                            s,
                            zero_style_system::computed::resolve_length(&s.font_size, 16.0, None, None),
                        )?;
                        Some(fs as f32)
                    })
                    .unwrap_or(19.2);
                let lines = if has_lines > 0 {
                    has_lines
                } else {
                    let c = &b.children[idx];
                    ((c.content_height / lh).round() as usize).max(if c.content_height > 0.5 { 1 } else { 0 })
                };
                // R4181（css-overflow-4 #line-clamp）：clamp 点落入带块向 bmp（padding+
                // border）的子盒内部时，其 **block-start bmp 把首行推下、block-end bmp
                // 在末行之下保留**——盒内可见行数须扣 bmp 后再算（auto-020：约束 6lh=192，
                // 子盒上下 bmp 各 17 → (192-34)/32 = 4 行可见 + 末行省略号；旧实现按
                // remaining 全额放行 6 行 → 首行未下移、整盒超出约束）。仅 Auto 限值
                //（Count(n) 无约束语义，mid-box clamp 即其义）；零 bmp 子盒减法为 no-op，
                // 既有案（017/030/032/033/035 族）路径不变。
                // R4181b：bmp_v 在 auto 分支外计算——min-height 内截判据同样需要。
                let bmp_v = {
                    let c = &b.children[idx];
                    c.padding_top + c.border_top + c.padding_bottom + c.border_bottom
                };
                let effective_remaining = if auto_mode {
                    if bmp_v > 0.5 {
                        let avail_px = *remaining as f32 * lh - bmp_v;
                        let fit = (avail_px / lh).floor();
                        if fit < 0.0 { 0 } else { fit as usize }
                    } else {
                        *remaining
                    }
                } else {
                    *remaining
                };
                if lines > effective_remaining {
                    // R3781：**clamp 点不可落入异 IFC/定高盒内部 → 回退到盒前**
                    //（css-overflow-4 auto 语义，仅 Auto 限值）：
                    // - flow-root 子（auto-033）：其行属独立 IFC，「clamp point 不能
                    //   在 IFC 内部」→ 回退到 IFC 前（max-height 偏移落入其中时）。
                    // - 定高子（auto-035）：cap 行数不收缩盒（height definite 保持），
                    //   盒内任何 clamp 点都令容器 = 盒底 > 约束 → 全部非法 → 回退。
                    // 两者的正确宿主 = 最后完整消耗预算的兄（ellipsis host 已记录，
                    // loop 尾置 cap + clamped → paint 末行补 …）。
                    // Count(n) 限值不适用（经典 mid-box clamp 即其语义，032 的 .inner）。
                    // R4181b（css-overflow-4 #line-clamp）：**min-height 托底的子盒同样
                    // 不可内截**——cap 后盒高 = bmp + cap×lh，低于 min-height 解析值时盒
                    // 无法收缩到截断高度（auto-042：min-height:3lh=96 > 0×32+0=0…实算
                    // 2 行=64 < 96），clamp 点退到盒前（assert「constraints that increase
                    // its height beyond that point → actual clamp point must be before it」）。
                    // **门控**：仅内容驱动高的子盒（content_height > min-height，042 的
                    // 4 行=128 > 96）适用——min-height 托底盒（content < min-height，044
                    // 内层 1 行=32 < 96，嵌套 max-height 约束链的「最后可行 clamp 点」
                    // 搜索域）不在此列，保持旧路径（auto-044 实测翻红 1.68→4.62 教训）。
                    // lh 单位按子盒自身 used line-height 解析（min-height:3lh 常见形态）。
                    let min_h_px = child_style.and_then(|s| match &s.min_height {
                        LengthValue::Lh(n) => Some((*n as f32) * lh),
                        LengthValue::Px(p) if *p != f64::INFINITY => Some(*p as f32),
                        LengthValue::Calc(_) => None,
                        _ => None,
                    });
                    let content_driven = b.children[idx].content_height > min_h_px.unwrap_or(0.0) + 0.5;
                    let min_height_blocks_shrink = auto_mode
                        && content_driven
                        && min_h_px.is_some_and(|mh| mh > 0.5 && (bmp_v + effective_remaining as f32 * lh) < mh - 0.5);
                    let retreat = auto_mode
                        && (child_style.is_some_and(|s| {
                            matches!(s.display, DisplayValue::FlowRoot) || !matches!(s.height, LengthValue::Auto)
                        }) || min_height_blocks_shrink);
                    if retreat {
                        hide_subtree(&mut b.children[idx]);
                        exhausted = true;
                        continue;
                    }
                    let c = &mut b.children[idx];
                    // R4181：cap 行数 = bmp 扣减后的 effective_remaining（盒内首行下移、
                    // 末行下保留 bmp）；盒高收缩按**行数差**扣（保 bmp），非按 visible_h
                    // 绝对值覆盖——后者假设盒无 bmp，会切掉 padding/border。
                    if has_lines > 0
                        && let Some(l) = &mut c.inline_layout
                    {
                        l.truncate(effective_remaining);
                        // R5452：跨块预算再截断后保留行底随 stored 行盒同步（嵌套
                        // clamp 场点 own-IFC 旧值偏高，walk 尾 extent 下限须以截断
                        // 后保留行为准）。
                        c.clamp_kept_line_bottom = l
                            .iter()
                            .map(|line| line.y + line.height)
                            .fold(None::<f32>, |acc, v| Some(acc.map_or(v, |a| a.max(v))));
                    }
                    c.line_clamp_cap = Some(effective_remaining);
                    c.line_clamp_clamped = true;
                    // R4181c（css-overflow-4 #line-clamp）：**定高子盒 cap 内截不收缩盒高**
                    //（line-clamp-013 assert「clamped block descendent heights are
                    // respected」——.inner height:3lh definite，Line 5/6 隐藏但盒高保持，
                    // 天蓝背景填满定高）。仅 Auto 高按行数差收缩（防占位/溢出）。
                    // Auto 模式定高盒走上方 retreat，不会到达此处；本臂只影响 Count 限值。
                    let height_definite = child_style.is_some_and(|s| !matches!(s.height, LengthValue::Auto));
                    if !height_definite {
                        let delta = (lines - effective_remaining) as f32 * lh;
                        if delta > 0.5 {
                            c.height = (c.height - delta).max(0.0);
                            c.content_height = (c.content_height - delta).max(0.0);
                        }
                    }
                    out.boundary_y = c.y + c.height;
                    exhausted = true;
                } else {
                    *remaining -= lines;
                    // R3775：边界推进到最后一个**真实消耗预算**的子盒底边（零高豁免的
                    // 位置判据）。lines=0 的子盒（空 div）不消耗不推进——否则零高盒把
                    // 边界推过自己，后续零高豁免判据失效（031 的 collapse-through 把
                    // 边界从 128 推到 138，.rel 豁免未被收紧）。
                    if lines > 0 {
                        out.boundary_y = b.children[idx].y + b.children[idx].height;
                    }
                    // R3770b：完整消耗预算的子记录为 ellipsis host 候选（若后续子
                    // 被 cap/隐藏，省略号附其末行末）。
                    *ellipsis_host = Some((idx, lines));
                }
            }
        }
        // R3770b：本层 host 标记（每层递归自洽——顶层 walk() 不再重复）。exhausted 且
        // host 存在 = clamp point 在该子末行末、后续子被 cap/隐藏 → 置
        // cap=消耗行数 + clamped（paint 截到自身行数 no-op + 末行补 …）。
        if exhausted
            && let Some((host_idx, host_lines)) = *ellipsis_host
            && host_lines > 0
        {
            let c = &mut b.children[host_idx];
            if !c.line_clamp_clamped {
                c.line_clamp_cap = Some(host_lines);
                c.line_clamp_clamped = true;
            }
        }
        exhausted
    }
    fn walk(b: &mut LayoutBox, styles: &HashMap<NodeId, ComputedStyle>, doc: &zero_dom::Document) {
        for c in &mut b.children {
            walk(c, styles, doc);
        }
        let Some(id) = b.node_id else { return };
        let Some(style) = styles.get(&id) else { return };
        if !matches!(style.writing_mode, zero_style_system::WritingModeValue::HorizontalTb) {
            return;
        }
        // R3768 曾按 `line_clamp_legacy_webkit` 跳过 legacy `-webkit-line-clamp` 容器。
        // R3771 实证 A/B：该 gate 在 R2921 canonical 化后从未在生产置位（死代码），A/B 复活
        // 反致 webkit-line-clamp-007/012/013/016/030/031 六案回退（-webkit-box 容器的
        // same-BFC 跨块计数语义 = ZW 跨块 pass 本身）；其真正目标案（008/029，BFC 子行
        // 不计数）由本 pass 的独立 BFC 子盒豁免正确处理，故移除 gate。

        let Some(limit) = limit_of(style) else { return };
        // R3780：Auto 约束 px（含边界 margin 信息，n=floor(px/lh) 已丢失）——容器收缩
        // 用 min(收缩前高, 约束)（auto-032：clamp 边界处的 margin 延伸进约束 138px，
        // extent 只计子盒 border-box 会少 2×5px margin）。
        let auto_constraint_px = match &style.line_clamp {
            zero_style_system::property::types::LineClampComputedValue::Auto => {
                crate::inline::line_clamp_auto_constraint_px(style)
            }
            _ => None,
        };
        // R3768 范围限定：flex/grid 容器跳过（-webkit-box legacy 语义 = flow-root 化 +
        // 子项堆叠后再 clamp，ZW 未做该转换，flex 几何下跨块隐藏产生错误结果——
        // webkit-line-clamp-008 曾由本 pass 误伤回归）。
        if matches!(
            style.display,
            DisplayValue::Flex | DisplayValue::InlineFlex | DisplayValue::Grid | DisplayValue::InlineGrid
        ) {
            return;
        }
        // R3782：multicol 容器跳过（css-overflow-4 line-clamp-039：`line-clamp` 的
        // collapse 值在 multicol 中同 auto 初始值 → **multicol 容器中 line-clamp 无效**
        //——多列分片语义接管行盒分布，clamp 不适用）。column-count/column-width 任一
        // 非 auto 即 multicol（与 multicol::compute_column_info 同判据）。
        if crate::multicol::compute_column_info(style, b.content_width).is_some() {
            return;
        }
        // 自身 IFC 已由 R2431 cap 过（容器有直接 inline 文本时），此处只处理跨块预算。
        // R5205：进入 walk 前的盒高（布局期 taffy 值）——walk 尾收缩后据此记
        // `clamp_shrink_delta`（净位置差），供 shift_siblings_after_clamp_shrink 位移
        // 后续兄弟 + 收缩祖先。
        let h_before = b.height;
        let mut remaining = limit;
        let mut ellipsis_host: Option<(usize, usize)> = None;
        let mut out = WalkOutput {
            boundary_y: 0.0,
            zero_margin_extent: 0.0,
        };
        let exhausted = walk_children(
            b,
            styles,
            &mut remaining,
            &mut ellipsis_host,
            doc,
            &mut out,
            matches!(
                style.line_clamp,
                zero_style_system::property::types::LineClampComputedValue::Auto
            ),
        );
        if exhausted && style.height == LengthValue::Auto && b.declared_height_auto {
            // 收缩容器到可见内容 extent（隐藏盒已清零，max 取可见子底边）。
            // R3780：extent 只计 in-flow 子（CSS §10.6.3 abspos/fixed 不贡献 auto 高）
            // ——auto-032 的边界处可见 abspos（h=100）旧被计入 → 容器 233 而非约束 138。
            // Auto（约束 definite）时收缩下限含边界上的**零高自塌盒 margin-box**
            //（collapse-through 的 bottom margin 延伸 clamp 边界，auto-032 assert
            // 「bottom margins … end at the clamp boundary」）；真在边界后的（031 型）
            // 经 min(constraint) 截掉。Count(n) 无约束语义，保持纯 extent 收缩。
            let pb = b.padding_top + b.padding_bottom + b.border_top + b.border_bottom;
            // R3789：clamp 点前的 **float** 子不隐藏（css-overflow-4 with-floats-006：
            // 「floats before the clamp point are not hidden」），但其超出 clamp 边界的
            // 部分**裁剪到容器内容边**（assert「clipped to the line-clamp container's
            // content edge」）——容器 extent 不被 float 溢出部分撑高（float bottom 对
            // extent 的贡献 = min(float bottom, clamp 边界)；无边界信息时（未 exhausted，
            // 预算未耗尽——此时本 walk 本就不收缩）不适用）。
            let boundary = out.boundary_y;
            // R5432（css-overflow-4 §block-ellipsis）：容器自身 IFC 已 R2431 cap（stored
            // 行盒截断）时，经容器 IFC 绘制的 inline 包装子盒（无自身 stored IFC，如
            // block-ellipsis-018 的 1.5em span）盒高是 pre-clamp 测量（taffy MaxContent
            // generic 43.65 vs strut 行 25）——其可见 glyph 已被容器 cap 裁剪，extent
            // 贡献钳到容器 stored IFC 可见底边（末行 y+height，与 abspos 几何同步 pass
            // 的 ifc_bottom 同口径）。有自身 stored IFC 的子盒（块级子）已由 walk_children
            // cap 收缩、定高子不收缩（R4181c「clamped block descendent heights are
            // respected」），不在此列。边界取 stored 行盒而非 cap×used_line_height：
            // strut 行高是 R5298 捕获的容器 used line-height（style 侧 generic 比率回退
            // 会偏大，探针环境 25 vs 29.10 实证）；臂门即 `inline_layout.is_some()`
            //（premise「容器自身 stored IFC 被 cap」）——跨块容器（007 独立 BFC 子案，
            // serif 无 stored IFC）子盒行数走 walk_children 预算而非容器 IFC cap，
            // cap×lh 会把边界后的合法子（Line 5）一起钳掉。
            let self_ifc_boundary = b
                .inline_layout
                .as_ref()
                .map(|lines| lines.iter().map(|l| l.y + l.height).fold(0.0f32, f32::max));
            let mut extent = b
                .children
                .iter()
                .filter(|c| !c.line_clamp_hidden && !c.is_absolute && !c.is_fixed)
                .map(|c| {
                    let bottom = match (self_ifc_boundary, c.inline_layout.is_none()) {
                        (Some(cap_bottom), true) => (c.y + c.height).min(cap_bottom),
                        _ => c.y + c.height,
                    };
                    if !matches!(c.float, FloatValue::None) && bottom > boundary {
                        boundary.max(c.y) // float 裁剪后至少保留自身顶部（防边界在 float 顶之上时负贡献）
                    } else {
                        bottom
                    }
                })
                .fold(0.0f32, f32::max)
                .max(0.0);
            // R5452（css-overflow-4 §line-clamp）：own-IFC-capped 容器 extent 下限 =
            // 保留行底。容器已被 R2431 在 IFC 内裁至 n 行（`inline_layout` 未落时
            // walk 看不到行盒），inline 子盒底边是 strut 常数盒（≤ 行盒高），仅按
            // 子盒底边重算会把容器缩穿保留行（block-ellipsis-032：24 → 19.624，ref
            // 24 —— 各盒全部失配的来源）。clamp 容器 auto 高度语义 = clamp 边界 =
            // 保留行底（R5432 stored 臂同口径），故 floor 到该值；stored 容器（pure
            // Ahem）子盒底边恰达行底、floor 恒等。Auto 限值场点（R3780）保留行底仍
            // 受 constraint 上限（「真在边界后的经 min(constraint) 截掉」同口径）。
            if let Some(kept_bottom) = b.clamp_kept_line_bottom {
                extent = extent.max(match auto_constraint_px {
                    Some(constraint) => kept_bottom.min(constraint as f32),
                    None => kept_bottom,
                });
            }
            // R5205（css-overflow-4 #line-clamp + CSS2 §8.3.1）：Count(n) 收缩时末可见
            // in-flow 子的 adjoining bottom margin 吸入 extent——容器有 bottom 框边
            //（padding/border-bottom > 0）时该 margin 不与容器外塌（框边阻断折叠组），
            // 属容器内容 extent 的一部分（023：.inner margin-bottom 4 → 盒高 148 非
            // 144）。layout 期 taffy 把它泄在盒外计入后续兄弟位，吸收差额记入 marker
            //（兄弟位移按位置差口径，不含被吸入盒内的 margin）。Auto 限值不走此臂
            //（已有 zero_margin_extent 语义，R3780）。
            if auto_constraint_px.is_none() && b.padding_bottom + b.border_bottom > 0.5 {
                let bottom_child = b
                    .children
                    .iter()
                    .filter(|c| {
                        !c.line_clamp_hidden && !c.is_absolute && !c.is_fixed && matches!(c.float, FloatValue::None)
                    })
                    .max_by(|a, c| {
                        (a.y + a.height)
                            .partial_cmp(&(c.y + c.height))
                            .unwrap_or(std::cmp::Ordering::Equal)
                    });
                if let Some(last) = bottom_child
                    && last.declared_margin_bottom > 0.01
                {
                    // declared 而非 collapsed-effective：后者含塌穿链上**已隐藏**子的
                    // margin（025 的 .clamped-margin margin 20 经塌穿记到 .inner 上——
                    // assert「margins of hidden boxes are ignored」，吸收须用自身声明 4）。
                    extent += last.declared_margin_bottom;
                }
            }
            let new_content = if let Some(constraint) = auto_constraint_px {
                let constraint = constraint as f32;
                extent.max(out.zero_margin_extent.min(constraint))
            } else {
                extent
            };
            if (new_content - b.content_height).abs() > 0.5 {
                b.content_height = new_content;
                b.height = new_content + pb;
            }
            // R3790：clamp 容器内容裁剪标志——容器收缩后其高度即 clamp 边界，clamp 点前
            // float 溢出边界部分由 paint 裁到 padding-box（css-overflow-4 with-floats-006
            // 「clipped to the line-clamp container's content edge」）。
            b.line_clamp_clip = true;
            // R5205：净收缩量 = 盒高差——layout 期 taffy 未把末子 mb 泄入兄弟间距
            //（023 实测 <p> y = h_layout + p margin-top，无 mb 项），吸收后间距口径
            // 不变，位移量即纯盒高差。
            let shrink = h_before - b.height;
            if shrink > 0.5 {
                b.clamp_shrink_delta = shrink;
            }
        }
    }
    walk(root, styles, doc);
}

/// 将 OverflowValue 转换为 OverflowClip。
pub(super) fn convert_overflow_to_clip(value: &OverflowValue) -> OverflowClip {
    match value {
        OverflowValue::Visible => OverflowClip::Visible,
        OverflowValue::Hidden => OverflowClip::Hidden,
        OverflowValue::Clip => OverflowClip::Clip,
        OverflowValue::Scroll | OverflowValue::Auto => OverflowClip::Scroll,
    }
}

#[cfg(test)]
mod runtime_flag_tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};

    #[test]
    fn postprocess_env_flag_snapshots_or_reads_live() {
        let snapshot_reads = AtomicUsize::new(0);
        let snapshot = PostprocessEnvFlag::new(true, || {
            snapshot_reads.fetch_add(1, Ordering::Relaxed);
            true
        });
        assert!(snapshot.value(|| false));
        assert!(snapshot.value(|| false));
        assert_eq!(snapshot_reads.load(Ordering::Relaxed), 1);

        let live_reads = AtomicUsize::new(0);
        let live = PostprocessEnvFlag::new(false, || false);
        for _ in 0..2 {
            assert!(live.value(|| {
                live_reads.fetch_add(1, Ordering::Relaxed);
                true
            }));
        }
        assert_eq!(live_reads.load(Ordering::Relaxed), 2);
    }

    #[test]
    fn r3638_abspos_flex_replaced_stretch_accepts_residual_real_insets() {
        let mut doc = Document::new();
        let root = doc.root();
        let flex_id = doc.create_element("div");
        let img_id = doc.create_element("img");
        doc.append_child(root, flex_id).unwrap();
        doc.append_child(flex_id, img_id).unwrap();

        let mut styles = HashMap::new();
        let mut flex_style = ComputedStyle::default();
        flex_style.display = DisplayValue::Flex;
        flex_style.flex_direction = FlexDirectionValue::Row;
        flex_style.align_items = AlignmentValue::Stretch;
        flex_style.font_size = LengthValue::Px(20.0);
        flex_style.height = LengthValue::Auto;
        flex_style.top = LengthValue::Em(1.0);
        flex_style.bottom = LengthValue::Ch(2.0);
        styles.insert(flex_id, flex_style);

        let mut img_style = ComputedStyle::default();
        img_style.width = LengthValue::Auto;
        img_style.height = LengthValue::Auto;
        styles.insert(img_id, img_style);

        let mut root_box = LayoutBox {
            node_id: Some(flex_id),
            is_absolute: true,
            height: 120.0,
            children: vec![LayoutBox {
                node_id: Some(img_id),
                is_replaced: true,
                width: 1.0,
                height: 1.0,
                ..Default::default()
            }],
            ..Default::default()
        };
        let img_sizes = HashMap::from([(img_id, (1.0_f32, 1.0_f32))]);

        restretch_abspos_flex_replaced_items(&mut root_box, &styles, &img_sizes);

        let item = &root_box.children[0];
        assert_eq!(
            item.height, 120.0,
            "residual real top+bottom insets should mark abspos flex cross-size definite"
        );
        assert_eq!(
            item.width, 120.0,
            "replaced item width should transfer from stretched cross-size"
        );
    }

    #[test]
    fn r3639_aspect_ratio_flex_stretch_accepts_residual_real_width() {
        let mut doc = Document::new();
        let root = doc.root();
        let flex_id = doc.create_element("div");
        let img_id = doc.create_element("img");
        doc.append_child(root, flex_id).unwrap();
        doc.append_child(flex_id, img_id).unwrap();

        let mut styles = HashMap::new();
        let mut flex_style = ComputedStyle::default();
        flex_style.display = DisplayValue::Flex;
        flex_style.flex_direction = FlexDirectionValue::Row;
        flex_style.align_items = AlignmentValue::Stretch;
        flex_style.font_size = LengthValue::Px(20.0);
        flex_style.width = LengthValue::Em(20.0);
        flex_style.height = LengthValue::Auto;
        flex_style.aspect_ratio = Some(2.0);
        styles.insert(flex_id, flex_style);

        let mut img_style = ComputedStyle::default();
        img_style.width = LengthValue::Auto;
        img_style.height = LengthValue::Auto;
        styles.insert(img_id, img_style);

        let mut root_box = LayoutBox {
            node_id: Some(flex_id),
            width: 400.0,
            height: 200.0,
            children: vec![LayoutBox {
                node_id: Some(img_id),
                is_replaced: true,
                width: 1.0,
                height: 1.0,
                ..Default::default()
            }],
            ..Default::default()
        };
        let img_sizes = HashMap::from([(img_id, (1.0_f32, 1.0_f32))]);

        restretch_abspos_flex_replaced_items(&mut root_box, &styles, &img_sizes);

        let item = &root_box.children[0];
        assert_eq!(
            item.height, 200.0,
            "residual real width with aspect-ratio should mark flex cross-size definite"
        );
        assert_eq!(
            item.width, 200.0,
            "replaced item width should transfer from aspect-ratio-derived cross-size"
        );
    }

    #[test]
    fn r4224_flex_cross_stretch_transfers_main_from_container_cross() {
        let mut doc = Document::new();
        let root = doc.root();
        let flex_id = doc.create_element("div");
        let img_id = doc.create_element("img");
        doc.append_child(root, flex_id).unwrap();
        doc.append_child(flex_id, img_id).unwrap();

        let mut styles = HashMap::new();
        let mut flex_style = ComputedStyle::default();
        flex_style.display = DisplayValue::Flex;
        flex_style.flex_direction = FlexDirectionValue::Column;
        flex_style.align_items = AlignmentValue::FlexStart;
        flex_style.font_size = LengthValue::Px(20.0);
        flex_style.width = LengthValue::Em(10.0);
        styles.insert(flex_id, flex_style);

        let mut img_style = ComputedStyle::default();
        // 显式 cross:stretch（R4224 域）——非 stretch auto 域归 k38448 taffy 重跑臂。
        img_style.width = LengthValue::Stretch;
        img_style.height = LengthValue::Auto;
        styles.insert(img_id, img_style);

        let mut root_box = LayoutBox {
            node_id: Some(flex_id),
            width: 200.0,
            content_width: 200.0,
            children: vec![LayoutBox {
                node_id: Some(img_id),
                is_replaced: true,
                width: 40.0,
                height: 500.0,
                ..Default::default()
            }],
            ..Default::default()
        };
        let img_sizes = HashMap::from([(img_id, (20.0_f32, 50.0_f32))]);

        transfer_flex_replaced_cross_stretch_main(&mut root_box, &styles, &img_sizes);

        let item = &root_box.children[0];
        // cross = 容器 content cross 200；main = cross × ih/iw = 200 × 2.5 = 500。
        assert_eq!(
            item.width, 200.0,
            "cross:stretch item should take container content cross"
        );
        assert_eq!(item.height, 500.0, "cross:stretch main should transfer = cross × ih/iw");
    }

    /// R5519（k185）：calc 线性树行走——前导负项嵌套 AST 的 px/pct 分量全收。
    /// 解析器把 `calc(-25px + 25%)` 产成 `(0px - 25px) + 25%`（AST 探针实证），
    /// 旧扁平二元匹配漏收 → px 偏移静默丢失（taffy percent-only 兜底）。
    #[test]
    fn r5519_calc_linear_walk_collects_leading_negative_px_offset() {
        use zero_css_parser::values::parse_calc;
        let extract = |s: &str| extract_calc_percentage_and_offset(&parse_calc(s).expect("calc 解析"));
        // 前导负 px（嵌套形）：25% − 25px → (25, −25)
        assert_eq!(extract("calc(-25px + 25%)"), Some((25.0, -25.0)), "前导负项嵌套形");
        // width-interpolation 页锚 at(1.5)：150% − 5px
        assert_eq!(extract("calc(-5px + 150%)"), Some((150.0, -5.0)), "页锚负偏移形");
        // 扁平形回归锚（旧行为保持）
        assert_eq!(extract("calc(100% - 6px)"), Some((100.0, -6.0)), "P% − Npx 扁平");
        assert_eq!(extract("calc(50% + 10px)"), Some((50.0, 10.0)), "P% + Npx 扁平");
        assert_eq!(extract("calc(7px + 30%)"), Some((30.0, 7.0)), "Npx + P% 扁平");
        // 纯 %/纯 px/多链加减
        assert_eq!(extract("calc(25%)"), Some((25.0, 0.0)), "纯 %");
        assert_eq!(extract("calc(30% + 7px - 2px)"), Some((30.0, 5.0)), "三链加减线性折叠");
        // 乘除/非 px-非 % 叶保守域外
        assert_eq!(extract("calc(50% * 2)"), None, "乘法域外");
        assert_eq!(extract("calc(1em + 10px)"), None, "em 叶域外");
    }
}

/// wptfyi-css 刀 k189 常驻钉测（2026-12-01）：min/max 槽与 float `stretch` 的
/// margin-box 填充修正（css-sizing-4 §7 stretch-fit）。converter R4224/R4237 把
/// min/max 槽 Stretch 转 taffy percent(1.0)，按父 content 解析未扣自身 margin
///（WPT stretch-min-inline-size-001：期望 45 = CB content 50 − margin 5，got 60）。
/// 钉四类语义：margin 扣减、#stretch-negative frame 防线、§5.3 margin 视零跳过、
/// auto 高度 CB 不传播（css-sizing-3 §5 definite；本引擎 float containment 缺口
/// 下 auto 高 wrapper 布局值可为 0——keyword-sizes-on-floated indefinite 段）。
#[cfg(test)]
mod stretch_fit_tests {
    use super::*;

    /// min-width:stretch 带 margin：taffy percent(1.0) 顶到 CB content（60），
    /// 修正下调至 CB − margin（45）。
    #[test]
    fn k189_min_width_stretch_subtracts_own_margins() {
        let mut doc = Document::new();
        let root_id = doc.root();
        let cb_id = doc.create_element("div");
        let test_id = doc.create_element("div");
        doc.append_child(root_id, cb_id).unwrap();
        doc.append_child(cb_id, test_id).unwrap();

        let mut styles = HashMap::new();
        styles.insert(root_id, ComputedStyle::default());
        let mut cb_style = ComputedStyle::default();
        cb_style.width = LengthValue::Px(50.0);
        styles.insert(cb_id, cb_style);
        let mut test_style = ComputedStyle::default();
        test_style.width = LengthValue::Px(0.0);
        test_style.min_width = LengthValue::Stretch;
        test_style.margin_left = LengthValue::Px(2.0);
        test_style.margin_right = LengthValue::Px(3.0);
        styles.insert(test_id, test_style);

        // taffy clamp 形：content 顶到 CB content 50，frame（border+padding）10。
        let mut cb_box = LayoutBox {
            node_id: Some(cb_id),
            width: 50.0,
            content_width: 50.0,
            height: 30.0,
            content_height: 30.0,
            ..Default::default()
        };
        cb_box.children = vec![LayoutBox {
            node_id: Some(test_id),
            width: 60.0,
            content_width: 50.0,
            height: 30.0,
            content_height: 30.0,
            margin_left: 2.0,
            margin_right: 3.0,
            ..Default::default()
        }];

        apply_stretch_fit_adjustments(&mut cb_box, &styles);

        let test = &cb_box.children[0];
        assert_eq!(test.width, 45.0, "min-width:stretch = CB content − 自身 margin");
        assert_eq!(test.content_width, 35.0, "content = target − frame（frame 10 保持）");
    }

    /// #stretch-negative（css-sizing-4）：CB 0 − margin 10 负解 clamp 到 frame，
    /// content 不为负（keyword-sizes wrapper 0×0 段期望 10 = border 6 + padding 4）。
    #[test]
    fn k189_stretch_negative_clamps_to_frame_not_zero() {
        let mut doc = Document::new();
        let root_id = doc.root();
        let cb_id = doc.create_element("div");
        let test_id = doc.create_element("div");
        doc.append_child(root_id, cb_id).unwrap();
        doc.append_child(cb_id, test_id).unwrap();

        let mut styles = HashMap::new();
        styles.insert(root_id, ComputedStyle::default());
        let mut cb_style = ComputedStyle::default();
        cb_style.width = LengthValue::Px(0.0);
        cb_style.height = LengthValue::Px(0.0);
        styles.insert(cb_id, cb_style);
        let mut test_style = ComputedStyle::default();
        test_style.min_width = LengthValue::Stretch;
        test_style.min_height = LengthValue::Stretch;
        test_style.margin_top = LengthValue::Px(5.0);
        test_style.margin_bottom = LengthValue::Px(5.0);
        styles.insert(test_id, test_style);

        // 无装饰非 BFC CB：height 轴 margin 视零段跳过；width 轴修正生效。
        let mut cb_box = LayoutBox {
            node_id: Some(cb_id),
            width: 0.0,
            content_width: 0.0,
            height: 0.0,
            content_height: 0.0,
            ..Default::default()
        };
        cb_box.children = vec![LayoutBox {
            node_id: Some(test_id),
            width: 10.0,
            content_width: 0.0,
            height: 10.0,
            content_height: 0.0,
            ..Default::default()
        }];

        apply_stretch_fit_adjustments(&mut cb_box, &styles);

        let test = &cb_box.children[0];
        assert_eq!(test.width, 10.0, "负解 clamp 到 frame，不清零");
    }

    /// R-k204 float 臂死门复位：float + width:stretch 的 margin-box 填充修正。
    /// 旧条件 `declared_width_stretch && is_float` 恒矛盾（R4086 构树期对 float
    /// 不置 flag——标记 auto 会触发 shrink-to-fit）＝本臂从未生效
    ///（stretch-inline-size-001 float 行 got 60 = percent fill CB 50 + frame 10，
    /// 期望 45 = 50 − margin 5）。改按声明直查；content-box 与 border-box 双形。
    #[test]
    fn k204_float_width_stretch_margin_box_fill() {
        let mut doc = Document::new();
        let root_id = doc.root();
        let cb_id = doc.create_element("div");
        let test_id = doc.create_element("div");
        doc.append_child(root_id, cb_id).unwrap();
        doc.append_child(cb_id, test_id).unwrap();

        let mut styles = HashMap::new();
        styles.insert(root_id, ComputedStyle::default());
        let mut cb_style = ComputedStyle::default();
        cb_style.width = LengthValue::Px(50.0);
        styles.insert(cb_id, cb_style);
        let mut test_style = ComputedStyle::default();
        test_style.width = LengthValue::Stretch;
        test_style.margin_left = LengthValue::Px(2.0);
        test_style.margin_right = LengthValue::Px(3.0);
        test_style.float = FloatValue::Left;
        styles.insert(test_id, test_style);

        // content-box 形：converter percent(1.0) fill = content 50 + frame 10。
        let mut cb_box = LayoutBox {
            node_id: Some(cb_id),
            width: 50.0,
            content_width: 50.0,
            height: 30.0,
            content_height: 30.0,
            ..Default::default()
        };
        cb_box.children = vec![LayoutBox {
            node_id: Some(test_id),
            float: FloatValue::Left,
            width: 60.0,
            content_width: 50.0,
            height: 30.0,
            content_height: 30.0,
            margin_left: 2.0,
            margin_right: 3.0,
            border_left: 3.0,
            border_right: 3.0,
            padding_left: 2.0,
            padding_right: 2.0,
            ..Default::default()
        }];

        apply_stretch_fit_adjustments(&mut cb_box, &styles);

        let test = &cb_box.children[0];
        assert_eq!(test.width, 45.0, "float width:stretch = CB content − 自身 margin");
        assert_eq!(test.content_width, 35.0, "content = target − frame 10");

        // border-box 形：taffy percent fill = border-box 50、content 40——
        // width_clamp_dominant 门不命中形，旧门同样漏修；target 同 45。
        let mut cb_box2 = cb_box.clone();
        cb_box2.children = vec![LayoutBox {
            node_id: Some(test_id),
            float: FloatValue::Left,
            width: 50.0,
            content_width: 40.0,
            height: 30.0,
            content_height: 30.0,
            margin_left: 2.0,
            margin_right: 3.0,
            border_left: 3.0,
            border_right: 3.0,
            padding_left: 2.0,
            padding_right: 2.0,
            ..Default::default()
        }];
        apply_stretch_fit_adjustments(&mut cb_box2, &styles);
        let test2 = &cb_box2.children[0];
        assert_eq!(test2.width, 45.0, "border-box 形同修（dominance 门不设）");
        assert_eq!(test2.content_width, 35.0, "border-box 形 content 同解");
    }

    /// §5.3 margin 视零：声明 px 高度但无轴装饰非 BFC 的 CB——height 修正整段
    /// 跳过（block-height-007/011 系期望 = CB 全量，margin 折叠穿出）。
    #[test]
    fn k189_margin_treated_as_zero_skips_height_correction() {
        let mut doc = Document::new();
        let root_id = doc.root();
        let cb_id = doc.create_element("div");
        let test_id = doc.create_element("div");
        doc.append_child(root_id, cb_id).unwrap();
        doc.append_child(cb_id, test_id).unwrap();

        let mut styles = HashMap::new();
        styles.insert(root_id, ComputedStyle::default());
        let mut cb_style = ComputedStyle::default();
        cb_style.height = LengthValue::Px(100.0);
        styles.insert(cb_id, cb_style);
        let mut test_style = ComputedStyle::default();
        test_style.height = LengthValue::Stretch;
        test_style.margin_top = LengthValue::Px(5.0);
        test_style.margin_bottom = LengthValue::Px(5.0);
        styles.insert(test_id, test_style);

        let mut cb_box = LayoutBox {
            node_id: Some(cb_id),
            width: 100.0,
            content_width: 100.0,
            height: 100.0,
            content_height: 100.0,
            ..Default::default()
        };
        cb_box.children = vec![LayoutBox {
            node_id: Some(test_id),
            width: 100.0,
            content_width: 100.0,
            height: 100.0,
            content_height: 100.0,
            ..Default::default()
        }];

        apply_stretch_fit_adjustments(&mut cb_box, &styles);

        let test = &cb_box.children[0];
        assert_eq!(test.height, 100.0, "margin 视零 CB：height 修正跳过保持 CB 全量");
    }

    /// auto 高度 CB 不传播（css-sizing-3 §5 indefinite）：BFC wrapper（inline-block）
    /// height auto——布局值不作 CB 高度，height:stretch 保持内容主导值
    ///（keyword-sizes-on-floated indefinite 段期望 30，P2F got 10 根因回归锚）。
    #[test]
    fn k189_auto_height_cb_propagates_none() {
        let mut doc = Document::new();
        let root_id = doc.root();
        let cb_id = doc.create_element("div");
        let test_id = doc.create_element("div");
        doc.append_child(root_id, cb_id).unwrap();
        doc.append_child(cb_id, test_id).unwrap();

        let mut styles = HashMap::new();
        styles.insert(root_id, ComputedStyle::default());
        let mut cb_style = ComputedStyle::default();
        cb_style.display = DisplayValue::InlineBlock;
        cb_style.width = LengthValue::Px(100.0);
        cb_style.height = LengthValue::Auto;
        styles.insert(cb_id, cb_style);
        let mut test_style = ComputedStyle::default();
        test_style.height = LengthValue::Stretch;
        test_style.margin_top = LengthValue::Px(5.0);
        test_style.margin_bottom = LengthValue::Px(5.0);
        styles.insert(test_id, test_style);

        // float containment 缺口形：wrapper 布局 content_height = 0。
        let mut cb_box = LayoutBox {
            node_id: Some(cb_id),
            width: 100.0,
            content_width: 100.0,
            height: 0.0,
            content_height: 0.0,
            ..Default::default()
        };
        cb_box.children = vec![LayoutBox {
            node_id: Some(test_id),
            width: 100.0,
            content_width: 100.0,
            height: 30.0,
            content_height: 20.0,
            margin_top: 5.0,
            margin_bottom: 5.0,
            ..Default::default()
        }];

        apply_stretch_fit_adjustments(&mut cb_box, &styles);

        let test = &cb_box.children[0];
        assert_eq!(test.height, 30.0, "auto 高度 CB：stretch 保持内容主导值不被清零");
    }

    /// 声明 px 高度 + 轴装饰 CB：height 本体 stretch 修正为 CB − margin
    ///（带 padding-block CB 下 pb 不再加回）。
    #[test]
    fn k189_definite_decorated_cb_height_stretch_subtracts_margin() {
        let mut doc = Document::new();
        let root_id = doc.root();
        let cb_id = doc.create_element("div");
        let test_id = doc.create_element("div");
        doc.append_child(root_id, cb_id).unwrap();
        doc.append_child(cb_id, test_id).unwrap();

        let mut styles = HashMap::new();
        styles.insert(root_id, ComputedStyle::default());
        let mut cb_style = ComputedStyle::default();
        cb_style.height = LengthValue::Px(100.0);
        styles.insert(cb_id, cb_style);
        let mut test_style = ComputedStyle::default();
        test_style.height = LengthValue::Stretch;
        test_style.margin_top = LengthValue::Px(5.0);
        test_style.margin_bottom = LengthValue::Px(5.0);
        styles.insert(test_id, test_style);

        // CB 布局值带 padding-block 3+3（装饰 → margin 计入）；test 被 sizing 臂
        // 顶到 100 + frame 10。
        let mut cb_box = LayoutBox {
            node_id: Some(cb_id),
            width: 100.0,
            content_width: 100.0,
            height: 106.0,
            content_height: 100.0,
            padding_top: 3.0,
            padding_bottom: 3.0,
            ..Default::default()
        };
        cb_box.children = vec![LayoutBox {
            node_id: Some(test_id),
            width: 100.0,
            content_width: 100.0,
            height: 110.0,
            content_height: 100.0,
            ..Default::default()
        }];

        apply_stretch_fit_adjustments(&mut cb_box, &styles);

        let test = &cb_box.children[0];
        assert_eq!(test.height, 90.0, "height:stretch = CB content − margin 10");
        assert_eq!(test.content_height, 80.0, "content = target − frame 10");
    }

    /// flex item height:stretch 归 taffy flex 原生解析，本 pass 不碰
    ///（stretch-block-size-001 flex 行案期望 55 = flex line 语义）。
    #[test]
    fn k189_flex_item_height_stretch_not_touched() {
        let mut doc = Document::new();
        let root_id = doc.root();
        let flex_id = doc.create_element("div");
        let item_id = doc.create_element("div");
        doc.append_child(root_id, flex_id).unwrap();
        doc.append_child(flex_id, item_id).unwrap();

        let mut styles = HashMap::new();
        styles.insert(root_id, ComputedStyle::default());
        let mut flex_style = ComputedStyle::default();
        flex_style.display = DisplayValue::Flex;
        flex_style.height = LengthValue::Px(100.0);
        styles.insert(flex_id, flex_style);
        let mut item_style = ComputedStyle::default();
        item_style.height = LengthValue::Stretch;
        styles.insert(item_id, item_style);

        let mut flex_box = LayoutBox {
            node_id: Some(flex_id),
            width: 100.0,
            content_width: 100.0,
            height: 100.0,
            content_height: 100.0,
            ..Default::default()
        };
        flex_box.children = vec![LayoutBox {
            node_id: Some(item_id),
            width: 100.0,
            content_width: 100.0,
            height: 55.0,
            content_height: 55.0,
            ..Default::default()
        }];

        apply_stretch_fit_adjustments(&mut flex_box, &styles);

        let item = &flex_box.children[0];
        assert_eq!(item.height, 55.0, "flex item stretch 保持 taffy flex line 语义");
    }

    /// abspos 断链：absolute 子不传播 CB 尺寸（包含块为 positioned 祖先，本 walk
    /// 不可见；abspos stretch 基 = padding-box − insets，独立域）。
    #[test]
    fn k189_abspos_child_chain_broken() {
        let mut doc = Document::new();
        let root_id = doc.root();
        let cb_id = doc.create_element("div");
        let abs_id = doc.create_element("div");
        doc.append_child(root_id, cb_id).unwrap();
        doc.append_child(cb_id, abs_id).unwrap();

        let mut styles = HashMap::new();
        styles.insert(root_id, ComputedStyle::default());
        let mut cb_style = ComputedStyle::default();
        cb_style.width = LengthValue::Px(50.0);
        styles.insert(cb_id, cb_style);
        let mut abs_style = ComputedStyle::default();
        abs_style.min_width = LengthValue::Stretch;
        styles.insert(abs_id, abs_style);

        let mut cb_box = LayoutBox {
            node_id: Some(cb_id),
            width: 50.0,
            content_width: 50.0,
            height: 50.0,
            content_height: 50.0,
            ..Default::default()
        };
        cb_box.children = vec![LayoutBox {
            node_id: Some(abs_id),
            is_absolute: true,
            width: 55.0,
            content_width: 55.0,
            height: 20.0,
            content_height: 20.0,
            ..Default::default()
        }];

        apply_stretch_fit_adjustments(&mut cb_box, &styles);

        let abs = &cb_box.children[0];
        assert_eq!(abs.width, 55.0, "abspos 断链：宽度不被 CB 修正");
    }

    /// R-k190（css-sizing-4 §6.1）：vertical-rl CB 块轴无装饰非 IFC——正交子
    /// width:stretch 两端 margin 视零，上调至 CB 块轴 content 全量（WPT
    /// block-height-008 border-top 版期望 50；converter auto 回落塌 11 形）。
    #[test]
    fn k190_block_axis_width_stretch_undecorated_full_fill() {
        let mut doc = Document::new();
        let root_id = doc.root();
        let cb_id = doc.create_element("div");
        let test_id = doc.create_element("div");
        doc.append_child(root_id, cb_id).unwrap();
        doc.append_child(cb_id, test_id).unwrap();

        let mut styles = HashMap::new();
        styles.insert(root_id, ComputedStyle::default());
        let mut cb_style = ComputedStyle::default();
        cb_style.width = LengthValue::Px(50.0);
        cb_style.writing_mode = WritingModeValue::VerticalRl;
        styles.insert(cb_id, cb_style);
        let mut test_style = ComputedStyle::default();
        test_style.width = LengthValue::Stretch;
        test_style.margin_left = LengthValue::Px(7.0);
        test_style.margin_right = LengthValue::Px(3.0);
        styles.insert(test_id, test_style);

        // converter auto 回落塌小形：width 11 = 文本固有宽。
        let mut cb_box = LayoutBox {
            node_id: Some(cb_id),
            width: 50.0,
            content_width: 50.0,
            height: 50.0,
            content_height: 50.0,
            ..Default::default()
        };
        cb_box.children = vec![LayoutBox {
            node_id: Some(test_id),
            width: 11.0,
            content_width: 11.0,
            margin_left: 7.0,
            margin_right: 3.0,
            ..Default::default()
        }];

        apply_stretch_fit_adjustments(&mut cb_box, &styles);

        let test = &cb_box.children[0];
        assert_eq!(
            test.width, 50.0,
            "块轴无装饰：两端 margin 视零，width 上调至 CB 块轴 content"
        );
    }

    /// R-k190：vertical-rl CB 有 border-right（块轴 start = 物理 right 有装饰）——
    /// start margin 计入、end 视零（block-height-008 border-right 版期望 47 = 50 − 3）。
    #[test]
    fn k190_block_axis_start_decorated_counts_start_margin() {
        let mut doc = Document::new();
        let root_id = doc.root();
        let cb_id = doc.create_element("div");
        let test_id = doc.create_element("div");
        doc.append_child(root_id, cb_id).unwrap();
        doc.append_child(cb_id, test_id).unwrap();

        let mut styles = HashMap::new();
        styles.insert(root_id, ComputedStyle::default());
        let mut cb_style = ComputedStyle::default();
        cb_style.width = LengthValue::Px(50.0);
        cb_style.writing_mode = WritingModeValue::VerticalRl;
        styles.insert(cb_id, cb_style);
        let mut test_style = ComputedStyle::default();
        test_style.width = LengthValue::Stretch;
        test_style.margin_left = LengthValue::Px(7.0);
        test_style.margin_right = LengthValue::Px(3.0);
        styles.insert(test_id, test_style);

        let mut cb_box = LayoutBox {
            node_id: Some(cb_id),
            width: 55.0,
            content_width: 50.0,
            height: 50.0,
            content_height: 50.0,
            border_right: 5.0,
            ..Default::default()
        };
        cb_box.children = vec![LayoutBox {
            node_id: Some(test_id),
            width: 11.0,
            content_width: 11.0,
            margin_left: 7.0,
            margin_right: 3.0,
            ..Default::default()
        }];

        apply_stretch_fit_adjustments(&mut cb_box, &styles);

        let test = &cb_box.children[0];
        assert_eq!(test.width, 47.0, "start 装饰计入 margin-right 3，end 视零不扣 7");
    }

    /// R-k190：vertical-lr CB 块轴 start = 物理 left——border-left 装饰扣
    /// margin-left（lr 映射与 rl 不反），end（物理 right）margin 视零。
    #[test]
    fn k190_block_axis_lr_start_is_physical_left() {
        let mut doc = Document::new();
        let root_id = doc.root();
        let cb_id = doc.create_element("div");
        let test_id = doc.create_element("div");
        doc.append_child(root_id, cb_id).unwrap();
        doc.append_child(cb_id, test_id).unwrap();

        let mut styles = HashMap::new();
        styles.insert(root_id, ComputedStyle::default());
        let mut cb_style = ComputedStyle::default();
        cb_style.width = LengthValue::Px(50.0);
        cb_style.writing_mode = WritingModeValue::VerticalLr;
        styles.insert(cb_id, cb_style);
        let mut test_style = ComputedStyle::default();
        test_style.width = LengthValue::Stretch;
        test_style.margin_left = LengthValue::Px(7.0);
        test_style.margin_right = LengthValue::Px(3.0);
        styles.insert(test_id, test_style);

        let mut cb_box = LayoutBox {
            node_id: Some(cb_id),
            width: 55.0,
            content_width: 50.0,
            height: 50.0,
            content_height: 50.0,
            border_left: 5.0,
            ..Default::default()
        };
        cb_box.children = vec![LayoutBox {
            node_id: Some(test_id),
            width: 11.0,
            content_width: 11.0,
            margin_left: 7.0,
            margin_right: 3.0,
            ..Default::default()
        }];

        apply_stretch_fit_adjustments(&mut cb_box, &styles);

        let test = &cb_box.children[0];
        assert_eq!(
            test.width, 43.0,
            "lr：start = 物理 left，扣 margin-left 7；end 视零不扣 3"
        );
    }

    /// R-k190：CB 是独立 FC（inline-block）——视零失效，两端 margin 全计
    ///（50 − 3 − 7 = 40）。
    #[test]
    fn k190_ifc_cb_counts_both_margins() {
        let mut doc = Document::new();
        let root_id = doc.root();
        let cb_id = doc.create_element("div");
        let test_id = doc.create_element("div");
        doc.append_child(root_id, cb_id).unwrap();
        doc.append_child(cb_id, test_id).unwrap();

        let mut styles = HashMap::new();
        styles.insert(root_id, ComputedStyle::default());
        let mut cb_style = ComputedStyle::default();
        cb_style.width = LengthValue::Px(50.0);
        cb_style.writing_mode = WritingModeValue::VerticalRl;
        cb_style.display = DisplayValue::InlineBlock;
        styles.insert(cb_id, cb_style);
        let mut test_style = ComputedStyle::default();
        test_style.width = LengthValue::Stretch;
        test_style.margin_left = LengthValue::Px(7.0);
        test_style.margin_right = LengthValue::Px(3.0);
        styles.insert(test_id, test_style);

        let mut cb_box = LayoutBox {
            node_id: Some(cb_id),
            width: 50.0,
            content_width: 50.0,
            height: 50.0,
            content_height: 50.0,
            ..Default::default()
        };
        cb_box.children = vec![LayoutBox {
            node_id: Some(test_id),
            width: 11.0,
            content_width: 11.0,
            margin_left: 7.0,
            margin_right: 3.0,
            ..Default::default()
        }];

        apply_stretch_fit_adjustments(&mut cb_box, &styles);

        let test = &cb_box.children[0];
        assert_eq!(test.width, 40.0, "IFC CB：两端 margin 全计");
    }

    /// R-k190：float 子不入块轴臂（float shrink-to-fit 各归 R1015/R4237 域）。
    #[test]
    fn k190_float_child_block_axis_not_touched() {
        let mut doc = Document::new();
        let root_id = doc.root();
        let cb_id = doc.create_element("div");
        let test_id = doc.create_element("div");
        doc.append_child(root_id, cb_id).unwrap();
        doc.append_child(cb_id, test_id).unwrap();

        let mut styles = HashMap::new();
        styles.insert(root_id, ComputedStyle::default());
        let mut cb_style = ComputedStyle::default();
        cb_style.width = LengthValue::Px(50.0);
        cb_style.writing_mode = WritingModeValue::VerticalRl;
        styles.insert(cb_id, cb_style);
        let mut test_style = ComputedStyle::default();
        test_style.width = LengthValue::Stretch;
        styles.insert(test_id, test_style);

        let mut cb_box = LayoutBox {
            node_id: Some(cb_id),
            width: 50.0,
            content_width: 50.0,
            height: 50.0,
            content_height: 50.0,
            ..Default::default()
        };
        cb_box.children = vec![LayoutBox {
            node_id: Some(test_id),
            width: 11.0,
            content_width: 11.0,
            float: FloatValue::Left,
            ..Default::default()
        }];

        apply_stretch_fit_adjustments(&mut cb_box, &styles);

        let test = &cb_box.children[0];
        assert_eq!(test.width, 11.0, "float 子保持塌小形，不入块轴臂");
    }

    /// R-k190：只上调不下调——顶过头形（width 已 > target）gate 不触发，
    /// 不引 P2F。
    #[test]
    fn k190_overshoot_form_not_reduced() {
        let mut doc = Document::new();
        let root_id = doc.root();
        let cb_id = doc.create_element("div");
        let test_id = doc.create_element("div");
        doc.append_child(root_id, cb_id).unwrap();
        doc.append_child(cb_id, test_id).unwrap();

        let mut styles = HashMap::new();
        styles.insert(root_id, ComputedStyle::default());
        let mut cb_style = ComputedStyle::default();
        cb_style.width = LengthValue::Px(50.0);
        cb_style.writing_mode = WritingModeValue::VerticalRl;
        styles.insert(cb_id, cb_style);
        let mut test_style = ComputedStyle::default();
        test_style.width = LengthValue::Stretch;
        test_style.margin_left = LengthValue::Px(7.0);
        test_style.margin_right = LengthValue::Px(3.0);
        styles.insert(test_id, test_style);

        let mut cb_box = LayoutBox {
            node_id: Some(cb_id),
            width: 55.0,
            content_width: 50.0,
            height: 50.0,
            content_height: 50.0,
            border_right: 5.0,
            ..Default::default()
        };
        cb_box.children = vec![LayoutBox {
            node_id: Some(test_id),
            width: 50.0,
            content_width: 50.0,
            margin_left: 7.0,
            margin_right: 3.0,
            ..Default::default()
        }];

        apply_stretch_fit_adjustments(&mut cb_box, &styles);

        let test = &cb_box.children[0];
        assert_eq!(test.width, 50.0, "顶过头形（50 > target 47）保持，不下调");
    }

    /// R-k190：CB 块轴 auto（width 非 px 声明）不定值——不传播块轴臂
    ///（css-sizing-3 §5 definite；auto 高 CB P2F 教训同形）。
    #[test]
    fn k190_auto_block_axis_cb_not_propagated() {
        let mut doc = Document::new();
        let root_id = doc.root();
        let cb_id = doc.create_element("div");
        let test_id = doc.create_element("div");
        doc.append_child(root_id, cb_id).unwrap();
        doc.append_child(cb_id, test_id).unwrap();

        let mut styles = HashMap::new();
        styles.insert(root_id, ComputedStyle::default());
        let mut cb_style = ComputedStyle::default();
        cb_style.width = LengthValue::Auto;
        cb_style.writing_mode = WritingModeValue::VerticalRl;
        styles.insert(cb_id, cb_style);
        let mut test_style = ComputedStyle::default();
        test_style.width = LengthValue::Stretch;
        styles.insert(test_id, test_style);

        let mut cb_box = LayoutBox {
            node_id: Some(cb_id),
            width: 50.0,
            content_width: 50.0,
            height: 50.0,
            content_height: 50.0,
            ..Default::default()
        };
        cb_box.children = vec![LayoutBox {
            node_id: Some(test_id),
            width: 11.0,
            content_width: 11.0,
            margin_left: 7.0,
            margin_right: 3.0,
            ..Default::default()
        }];

        apply_stretch_fit_adjustments(&mut cb_box, &styles);

        let test = &cb_box.children[0];
        assert_eq!(test.width, 11.0, "auto 块轴 CB：不定值不传播，保持塌小形");
    }
}

/// 刀 k191 常驻钉测（2026-12-01）：css-sizing-4 #sizing-values abspos stretch 域——
/// 5a.1.7 补差臂公式（002 assert：border-box = CB padding-box − 两物理 margin）与
/// 双 auto inset 首流位静态基（块方向无关——taffy 对垂直-rl 容器静态位物理左缘锚定
/// 盲区，stretch-block-size-003 vrl 12F 实证）。WPT 页常驻于
/// tests/wpt-runner/wpt-data/css/css-sizing/stretch/（电池腿覆盖），此处钉单点公式。
#[cfg(test)]
mod abspos_stretch_pin_tests {
    use super::*;

    fn cb_styles(
        root_id: NodeId,
        cb_id: NodeId,
        test_id: NodeId,
        w: f64,
        h: f64,
        test_slot: bool,
    ) -> HashMap<NodeId, ComputedStyle> {
        let mut styles = HashMap::new();
        styles.insert(root_id, ComputedStyle::default());
        let mut cb_style = ComputedStyle::default();
        cb_style.position = PositionValue::Relative;
        cb_style.width = LengthValue::Px(w);
        cb_style.height = LengthValue::Px(h);
        styles.insert(cb_id, cb_style);
        let mut test_style = ComputedStyle::default();
        test_style.position = PositionValue::Absolute;
        if test_slot {
            test_style.width = LengthValue::Stretch;
        } else {
            test_style.height = LengthValue::Stretch;
        }
        styles.insert(test_id, test_style);
        styles
    }

    /// 002 assert（css-sizing-4 §6.2 约束式）：width:stretch + 双 auto inset，静态位
    /// 在 CB content 原点（首流位）→ border-box = pad − 两物理 margin（60 − 5 = 55）。
    #[test]
    fn k191_stretch_inline_margin_formula() {
        let mut doc = Document::new();
        let root_id = doc.root();
        let cb_id = doc.create_element("div");
        let test_id = doc.create_element("div");
        doc.append_child(root_id, cb_id).unwrap();
        doc.append_child(cb_id, test_id).unwrap();
        let styles = cb_styles(root_id, cb_id, test_id, 60.0, 30.0, true);

        let mut cb_box = LayoutBox {
            node_id: Some(cb_id),
            width: 60.0,
            content_width: 60.0,
            height: 30.0,
            content_height: 30.0,
            ..Default::default()
        };
        cb_box.children = vec![LayoutBox {
            node_id: Some(test_id),
            is_absolute: true,
            width: 30.0,
            content_width: 20.0,
            height: 30.0,
            content_height: 20.0,
            margin_left: 5.0,
            ..Default::default()
        }];

        apply_abspos_stretch_fit_adjustments(&mut cb_box, &styles);
        assert_eq!(cb_box.children[0].width, 55.0, "pad 60 − margin 5 = 55");
    }

    /// 首流位静态基与 taffy loc 解耦：vrl abspos（block-size:stretch → height 槽 →
    /// 物理 X 轴）在 htb CB 内经 static wrapper，child.x=1 为 taffy 物理左缘锚定伪迹
    ///（block-size-003 vrl 12F 形）——首流位基取父链 content 原点（base=0），不受伪迹
    /// 影响：46 − margin 5 = 41。
    #[test]
    fn k191_first_in_flow_base_ignores_taffy_loc_artifact() {
        let mut doc = Document::new();
        let root_id = doc.root();
        let cb_id = doc.create_element("div");
        let wrap_id = doc.create_element("div");
        let test_id = doc.create_element("div");
        doc.append_child(root_id, cb_id).unwrap();
        doc.append_child(cb_id, wrap_id).unwrap();
        doc.append_child(wrap_id, test_id).unwrap();
        let mut styles = cb_styles(root_id, cb_id, test_id, 46.0, 60.0, false);
        let mut wrap_style = ComputedStyle::default();
        wrap_style.writing_mode = WritingModeValue::VerticalRl;
        styles.insert(wrap_id, wrap_style);
        let test_style = styles.get_mut(&test_id).unwrap();
        test_style.writing_mode = WritingModeValue::VerticalRl;

        let mut cb_box = LayoutBox {
            node_id: Some(cb_id),
            width: 46.0,
            content_width: 46.0,
            height: 60.0,
            content_height: 60.0,
            ..Default::default()
        };
        cb_box.children = vec![LayoutBox {
            node_id: Some(wrap_id),
            width: 46.0,
            content_width: 46.0,
            height: 60.0,
            content_height: 60.0,
            ..Default::default()
        }];
        cb_box.children[0].children = vec![LayoutBox {
            node_id: Some(test_id),
            is_absolute: true,
            // taffy 物理左缘 + margin-left 锚定伪迹（真静态基 = 0）。
            x: 1.0,
            width: 30.0,
            content_width: 20.0,
            height: 30.0,
            content_height: 20.0,
            margin_left: 3.0,
            margin_right: 2.0,
            ..Default::default()
        }];

        apply_abspos_stretch_fit_adjustments(&mut cb_box, &styles);
        assert_eq!(cb_box.children[0].children[0].width, 41.0, "46 − 5 = 41（vrl 块轴）");
    }

    /// 非首流位（前置 in-flow 兄弟）回落 rel − CB border 近似口径：child.x 伪迹计入
    ///（FIXME 域，taffy 同源盲区）——钉当前行为防无意识漂移。
    #[test]
    fn k191_non_first_in_flow_rel_approximation() {
        let mut doc = Document::new();
        let root_id = doc.root();
        let cb_id = doc.create_element("div");
        let wrap_id = doc.create_element("div");
        let sib_id = doc.create_element("div");
        let test_id = doc.create_element("div");
        doc.append_child(root_id, cb_id).unwrap();
        doc.append_child(cb_id, wrap_id).unwrap();
        doc.append_child(wrap_id, sib_id).unwrap();
        doc.append_child(wrap_id, test_id).unwrap();
        let mut styles = cb_styles(root_id, cb_id, test_id, 46.0, 60.0, false);
        let test_style = styles.get_mut(&test_id).unwrap();
        test_style.writing_mode = WritingModeValue::VerticalRl;

        let mut cb_box = LayoutBox {
            node_id: Some(cb_id),
            width: 46.0,
            content_width: 46.0,
            height: 60.0,
            content_height: 60.0,
            ..Default::default()
        };
        cb_box.children = vec![LayoutBox {
            node_id: Some(wrap_id),
            width: 46.0,
            content_width: 46.0,
            height: 60.0,
            content_height: 60.0,
            children: vec![
                LayoutBox {
                    node_id: Some(sib_id),
                    width: 10.0,
                    height: 10.0,
                    ..Default::default()
                },
                LayoutBox {
                    node_id: Some(test_id),
                    is_absolute: true,
                    // child.x 按 taffy 口径含 CB border 污染（cb_bl=3，ComputedStyle
                    // 默认 medium=3px）：真静态位 1 + 3 = 4，臂减 cb_bl 还原。
                    x: 4.0,
                    width: 30.0,
                    content_width: 20.0,
                    height: 30.0,
                    content_height: 20.0,
                    margin_left: 3.0,
                    margin_right: 2.0,
                    ..Default::default()
                },
            ],
            ..Default::default()
        }];

        apply_abspos_stretch_fit_adjustments(&mut cb_box, &styles);
        assert_eq!(
            cb_box.children[0].children[1].width, 40.0,
            "近似口径：46 − rel(4−cb_bl 3=1) − 5 = 40"
        );
    }

    /// CB border 污染（R1398 同源）：首流位基为纯布局值累积（base），child.x 的 CB
    /// border 伪迹不入账——002/003 实页 border CB 形（ctx cb_bl=2，test.x=2）。
    #[test]
    fn k191_cb_border_pollution_not_in_first_flow_base() {
        let mut doc = Document::new();
        let root_id = doc.root();
        let cb_id = doc.create_element("div");
        let test_id = doc.create_element("div");
        doc.append_child(root_id, cb_id).unwrap();
        doc.append_child(cb_id, test_id).unwrap();
        let mut styles = cb_styles(root_id, cb_id, test_id, 60.0, 30.0, true);
        let cb_style = styles.get_mut(&cb_id).unwrap();
        cb_style.border_left_width = LengthValue::Px(2.0);
        cb_style.border_top_width = LengthValue::Px(2.0);

        let mut cb_box = LayoutBox {
            node_id: Some(cb_id),
            width: 64.0,
            content_width: 64.0,
            height: 34.0,
            content_height: 34.0,
            border_left: 2.0,
            border_top: 2.0,
            border_right: 2.0,
            border_bottom: 2.0,
            ..Default::default()
        };
        cb_box.children = vec![LayoutBox {
            node_id: Some(test_id),
            is_absolute: true,
            // taffy loc 含 CB border 污染（直挂子，R5378 未剥域）。
            x: 2.0,
            y: 2.0,
            width: 30.0,
            content_width: 20.0,
            height: 30.0,
            content_height: 20.0,
            margin_left: 5.0,
            ..Default::default()
        }];

        apply_abspos_stretch_fit_adjustments(&mut cb_box, &styles);
        assert_eq!(cb_box.children[0].width, 55.0, "pad 60 − margin 5 = 55（污染不入账）");
    }
}

/// R-k192 钉测（css-sizing-4 §7 #stretch-fit-sizing min/max floor/cap）：需求
/// 主导形 floor 重钳、cap 无条件下钳、border-box 页基准、flex/grid item 域外
/// 让位、abspos min/max 槽公式。
#[cfg(test)]
mod k192_min_max_stretch_pin_tests {
    use super::*;

    fn in_flow_fixture(doc: &mut Document) -> (NodeId, NodeId, NodeId) {
        let root_id = doc.root();
        let cb_id = doc.create_element("div");
        let test_id = doc.create_element("div");
        doc.append_child(root_id, cb_id).unwrap();
        doc.append_child(cb_id, test_id).unwrap();
        (root_id, cb_id, test_id)
    }

    /// 需求主导形 floor：width:0 声明 + min-width:stretch，CB content 50 −
    /// 自身 margin 5 → 地板 border-box 45（stretch-min-inline-001 got 50 形）。
    #[test]
    fn k192_min_floor_demand_dominant_px_decl() {
        let mut doc = Document::new();
        let (_root, cb_id, test_id) = in_flow_fixture(&mut doc);

        let mut styles = HashMap::new();
        styles.insert(doc.root(), ComputedStyle::default());
        styles.insert(cb_id, ComputedStyle::default());
        let mut test_style = ComputedStyle::default();
        test_style.min_width = LengthValue::Stretch;
        test_style.width = LengthValue::Px(0.0);
        test_style.margin_left = LengthValue::Px(2.0);
        test_style.margin_right = LengthValue::Px(3.0);
        styles.insert(test_id, test_style);

        // taffy content-box 形：错地板顶高 content 50 → border 60（frame 10）。
        let mut cb_box = LayoutBox {
            node_id: Some(cb_id),
            width: 50.0,
            content_width: 50.0,
            ..Default::default()
        };
        cb_box.children = vec![LayoutBox {
            node_id: Some(test_id),
            width: 60.0,
            content_width: 50.0,
            margin_left: 2.0,
            margin_right: 3.0,
            ..Default::default()
        }];

        apply_stretch_fit_adjustments(&mut cb_box, &styles);
        let test = &cb_box.children[0];
        assert_eq!(test.width, 45.0, "floor = CB content − 自身 margin");
        assert_eq!(test.content_width, 35.0, "content = floor − frame（frame 10）");
    }

    /// border-box 页基准：box-sizing:border-box 下 taffy border=50/content=40，
    /// clamp 主导形 gate 不成立（content ≠ CB）——floor 重钳不依赖该 gate。
    #[test]
    fn k192_min_floor_border_box_pass() {
        let mut doc = Document::new();
        let (_root, cb_id, test_id) = in_flow_fixture(&mut doc);

        let mut styles = HashMap::new();
        styles.insert(doc.root(), ComputedStyle::default());
        styles.insert(cb_id, ComputedStyle::default());
        let mut test_style = ComputedStyle::default();
        test_style.min_width = LengthValue::Stretch;
        test_style.width = LengthValue::Px(0.0);
        test_style.margin_left = LengthValue::Px(2.0);
        test_style.margin_right = LengthValue::Px(3.0);
        styles.insert(test_id, test_style);

        let mut cb_box = LayoutBox {
            node_id: Some(cb_id),
            width: 50.0,
            content_width: 50.0,
            ..Default::default()
        };
        cb_box.children = vec![LayoutBox {
            node_id: Some(test_id),
            width: 50.0,
            content_width: 40.0,
            margin_left: 2.0,
            margin_right: 3.0,
            ..Default::default()
        }];

        apply_stretch_fit_adjustments(&mut cb_box, &styles);
        assert_eq!(cb_box.children[0].width, 45.0, "border-box 基准同 45");
    }

    /// 需求主导形 cap：width:200px + max-width:stretch → cap 45（无条件下钳）。
    #[test]
    fn k192_max_cap_demand_dominant() {
        let mut doc = Document::new();
        let (_root, cb_id, test_id) = in_flow_fixture(&mut doc);

        let mut styles = HashMap::new();
        styles.insert(doc.root(), ComputedStyle::default());
        styles.insert(cb_id, ComputedStyle::default());
        let mut test_style = ComputedStyle::default();
        test_style.max_width = LengthValue::Stretch;
        test_style.width = LengthValue::Px(200.0);
        test_style.margin_left = LengthValue::Px(2.0);
        test_style.margin_right = LengthValue::Px(3.0);
        styles.insert(test_id, test_style);

        let mut cb_box = LayoutBox {
            node_id: Some(cb_id),
            width: 50.0,
            content_width: 50.0,
            ..Default::default()
        };
        cb_box.children = vec![LayoutBox {
            node_id: Some(test_id),
            width: 50.0,
            content_width: 40.0,
            margin_left: 2.0,
            margin_right: 3.0,
            ..Default::default()
        }];

        apply_stretch_fit_adjustments(&mut cb_box, &styles);
        assert_eq!(cb_box.children[0].width, 45.0, "cap = CB content − margin");
    }

    /// 需求 ≥ floor：width:60px + min:stretch → 60 不动（floor 只抬不压）。
    #[test]
    fn k192_min_floor_demand_wins_above_floor() {
        let mut doc = Document::new();
        let (_root, cb_id, test_id) = in_flow_fixture(&mut doc);

        let mut styles = HashMap::new();
        styles.insert(doc.root(), ComputedStyle::default());
        styles.insert(cb_id, ComputedStyle::default());
        let mut test_style = ComputedStyle::default();
        test_style.min_width = LengthValue::Stretch;
        test_style.width = LengthValue::Px(60.0);
        test_style.margin_left = LengthValue::Px(2.0);
        test_style.margin_right = LengthValue::Px(3.0);
        styles.insert(test_id, test_style);

        let mut cb_box = LayoutBox {
            node_id: Some(cb_id),
            width: 50.0,
            content_width: 50.0,
            ..Default::default()
        };
        cb_box.children = vec![LayoutBox {
            node_id: Some(test_id),
            width: 70.0,
            content_width: 60.0,
            margin_left: 2.0,
            margin_right: 3.0,
            ..Default::default()
        }];

        apply_stretch_fit_adjustments(&mut cb_box, &styles);
        assert_eq!(cb_box.children[0].width, 70.0, "需求 60+frame 超地板，不动");
    }

    /// flex item Px 声明 fg 基重解（R-k193 改形后的现状钉）：wrap line / definite
    /// track 解析基与容器 CB 不同源——size 槽 Px 声明 → used = max(声明 border-box,
    /// 地板 fg)（k193 min 臂声明驱动重解，k192 旧「dominant false untouched」期望
    /// 已被其取代；k193 电池 F2P=76/P2F=0 实证该形落 45 = fg 50 − margin 5 与
    /// 声明 max(10,45)）。k204 换代钉：HEAD 282aab5e 复测原期望 50 已红（pre-existing，
    /// 非 k204 引入——stash 三 face 文件后 HEAD 复跑同红）。
    #[test]
    fn k192_min_flex_item_px_fg_base_refloor() {
        let mut doc = Document::new();
        let (_root, cb_id, test_id) = in_flow_fixture(&mut doc);

        let mut styles = HashMap::new();
        styles.insert(doc.root(), ComputedStyle::default());
        let mut cb_style = ComputedStyle::default();
        cb_style.display = DisplayValue::Flex;
        styles.insert(cb_id, cb_style);
        let mut test_style = ComputedStyle::default();
        test_style.min_width = LengthValue::Stretch;
        test_style.width = LengthValue::Px(0.0);
        test_style.margin_left = LengthValue::Px(2.0);
        test_style.margin_right = LengthValue::Px(3.0);
        styles.insert(test_id, test_style);

        let mut cb_box = LayoutBox {
            node_id: Some(cb_id),
            width: 50.0,
            content_width: 50.0,
            ..Default::default()
        };
        cb_box.children = vec![LayoutBox {
            node_id: Some(test_id),
            width: 50.0,
            content_width: 40.0,
            margin_left: 2.0,
            margin_right: 3.0,
            ..Default::default()
        }];

        apply_stretch_fit_adjustments(&mut cb_box, &styles);
        assert_eq!(
            cb_box.children[0].width, 45.0,
            "R-k193 fg 基重解：used = max(声明 border-box 10, fg 50 − margin 5)"
        );
    }

    /// entry 已满足地板不触（textarea #4 回归钉）：前段 sizing walk 已写正确
    /// 地板 45，content 残值 −3.4 使 frame 高估 48.4——demand 分支无 entry 门时
    /// 会覆写坏（gen6 solo P2F=1 实证），加门后保持 45。
    #[test]
    fn k192_min_floor_already_correct_entry_untouched() {
        let mut doc = Document::new();
        let (_root, cb_id, test_id) = in_flow_fixture(&mut doc);

        let mut styles = HashMap::new();
        styles.insert(doc.root(), ComputedStyle::default());
        let mut cb_style = ComputedStyle::default();
        cb_style.height = LengthValue::Px(50.0);
        styles.insert(cb_id, cb_style);
        let mut test_style = ComputedStyle::default();
        test_style.min_height = LengthValue::Stretch;
        test_style.height = LengthValue::Px(0.0);
        test_style.margin_top = LengthValue::Px(2.0);
        test_style.margin_bottom = LengthValue::Px(3.0);
        styles.insert(test_id, test_style);

        let mut cb_box = LayoutBox {
            node_id: Some(cb_id),
            height: 50.0,
            content_height: 50.0,
            ..Default::default()
        };
        cb_box.children = vec![LayoutBox {
            node_id: Some(test_id),
            height: 45.0,
            content_height: -3.4,
            margin_top: 2.0,
            margin_bottom: 3.0,
            ..Default::default()
        }];

        apply_stretch_fit_adjustments(&mut cb_box, &styles);
        assert_eq!(cb_box.children[0].height, 45.0, "entry＝正确地板，不被垃圾 frame 覆写");
    }

    /// flex item Px 需求 dominant 门（同源基 fallback）：flex line = 容器 CB 时
    /// dominant 成立，fallback clamp 恢复 k189 行为——stretch-min 页 #19/#20、
    /// keyword-sizes-on-flex-item 残留案的绿源（gen5 solo P2F=30 钉）。
    #[test]
    fn k192_min_flex_item_px_fallback_dominant_clamp() {
        let mut doc = Document::new();
        let (_root, cb_id, test_id) = in_flow_fixture(&mut doc);

        let mut styles = HashMap::new();
        styles.insert(doc.root(), ComputedStyle::default());
        let mut cb_style = ComputedStyle::default();
        cb_style.display = DisplayValue::Flex;
        styles.insert(cb_id, cb_style);
        let mut test_style = ComputedStyle::default();
        test_style.min_width = LengthValue::Stretch;
        test_style.width = LengthValue::Px(0.0);
        test_style.margin_left = LengthValue::Px(2.0);
        test_style.margin_right = LengthValue::Px(3.0);
        styles.insert(test_id, test_style);

        // 同源基形：taffy percent 错地板把 content 顶到 50＝容器 CB（dominant
        // true），border-box 60 > target 45 → fallback clamp 到 45。
        let mut cb_box = LayoutBox {
            node_id: Some(cb_id),
            width: 50.0,
            content_width: 50.0,
            ..Default::default()
        };
        cb_box.children = vec![LayoutBox {
            node_id: Some(test_id),
            width: 60.0,
            content_width: 50.0,
            margin_left: 2.0,
            margin_right: 3.0,
            ..Default::default()
        }];

        apply_stretch_fit_adjustments(&mut cb_box, &styles);
        assert_eq!(cb_box.children[0].width, 45.0, "同源基 fallback clamp＝k189");
        assert_eq!(cb_box.children[0].content_width, 35.0);
    }

    /// max 臂 flex/grid dominant 门（cap #23 回归钉）：grid auto track 解析基 =
    /// 自身宽决定的 track（content 65 ≠ CB 50 → dominant false）——无条件钳会把
    /// 65 错钳到 45（gen5 solo max 页 #23 P2F 实证），fallback 保持 taffy 原值。
    #[test]
    fn k192_max_flex_item_dominant_false_untouched() {
        let mut doc = Document::new();
        let (_root, cb_id, test_id) = in_flow_fixture(&mut doc);

        let mut styles = HashMap::new();
        styles.insert(doc.root(), ComputedStyle::default());
        let mut cb_style = ComputedStyle::default();
        cb_style.display = DisplayValue::Flex;
        styles.insert(cb_id, cb_style);
        let mut test_style = ComputedStyle::default();
        test_style.max_width = LengthValue::Stretch;
        test_style.margin_left = LengthValue::Px(2.0);
        test_style.margin_right = LengthValue::Px(3.0);
        styles.insert(test_id, test_style);

        let mut cb_box = LayoutBox {
            node_id: Some(cb_id),
            width: 50.0,
            content_width: 50.0,
            ..Default::default()
        };
        cb_box.children = vec![LayoutBox {
            node_id: Some(test_id),
            width: 75.0,
            content_width: 65.0,
            margin_left: 2.0,
            margin_right: 3.0,
            ..Default::default()
        }];

        apply_stretch_fit_adjustments(&mut cb_box, &styles);
        assert_eq!(cb_box.children[0].width, 75.0, "dominant false：cap 不误钳");
    }

    /// flex item auto 需求 clamp 主导形：k189 无 parent 门的 fix-down 是
    /// keyword-sizes-on-flex-item 系绿源——Px 分支让位不得波及 auto 分支
    ///（P2F=40 solo 教训钉）。
    #[test]
    fn k192_min_flex_item_auto_clamp_dominant_preserved() {
        let mut doc = Document::new();
        let (_root, cb_id, test_id) = in_flow_fixture(&mut doc);

        let mut styles = HashMap::new();
        styles.insert(doc.root(), ComputedStyle::default());
        let mut cb_style = ComputedStyle::default();
        cb_style.display = DisplayValue::Flex;
        styles.insert(cb_id, cb_style);
        let mut test_style = ComputedStyle::default();
        test_style.min_width = LengthValue::Stretch;
        test_style.margin_left = LengthValue::Px(2.0);
        test_style.margin_right = LengthValue::Px(3.0);
        styles.insert(test_id, test_style);

        // clamp 主导形：taffy 把 content 顶到 CB content 50（frame 0）。
        let mut cb_box = LayoutBox {
            node_id: Some(cb_id),
            width: 50.0,
            content_width: 50.0,
            ..Default::default()
        };
        cb_box.children = vec![LayoutBox {
            node_id: Some(test_id),
            width: 50.0,
            content_width: 50.0,
            margin_left: 2.0,
            margin_right: 3.0,
            ..Default::default()
        }];

        apply_stretch_fit_adjustments(&mut cb_box, &styles);
        assert_eq!(cb_box.children[0].width, 45.0, "auto 需求无门：k189 fix-down 保持");
    }

    /// abspos min 槽：inset-inline:0 + min-inline-size:stretch + width:0 →
    /// floor = padding-box 60 − margin 5 = 55（page got 70 形）。
    #[test]
    fn k192_abspos_min_floor_inset_zero() {
        let mut doc = Document::new();
        let root_id = doc.root();
        let cb_id = doc.create_element("div");
        let test_id = doc.create_element("div");
        doc.append_child(root_id, cb_id).unwrap();
        doc.append_child(cb_id, test_id).unwrap();

        let mut styles = HashMap::new();
        styles.insert(root_id, ComputedStyle::default());
        let mut cb_style = ComputedStyle::default();
        cb_style.position = PositionValue::Relative;
        cb_style.width = LengthValue::Px(50.0);
        cb_style.height = LengthValue::Px(30.0);
        cb_style.padding_left = LengthValue::Px(5.0);
        cb_style.padding_right = LengthValue::Px(5.0);
        styles.insert(cb_id, cb_style);
        let mut test_style = ComputedStyle::default();
        test_style.position = PositionValue::Absolute;
        test_style.min_width = LengthValue::Stretch;
        test_style.width = LengthValue::Px(0.0);
        test_style.margin_left = LengthValue::Px(2.0);
        test_style.margin_right = LengthValue::Px(3.0);
        styles.insert(test_id, test_style);

        let mut cb_box = LayoutBox {
            node_id: Some(cb_id),
            width: 60.0,
            content_width: 50.0,
            height: 30.0,
            content_height: 30.0,
            ..Default::default()
        };
        cb_box.children = vec![LayoutBox {
            node_id: Some(test_id),
            is_absolute: true,
            // taffy percent floor 按 padding-box 解析 + frame：60 + 10 = 70。
            width: 70.0,
            content_width: 60.0,
            margin_left: 2.0,
            margin_right: 3.0,
            ..Default::default()
        }];

        apply_abspos_stretch_fit_adjustments(&mut cb_box, &styles);
        assert_eq!(cb_box.children[0].width, 55.0, "floor = pad 60 − margin 5");
    }

    /// abspos min 槽端侧 inset 推过边缘：floor 负解 clamp 到 frame 10。
    #[test]
    fn k192_abspos_min_floor_inset_end_past_edge() {
        let mut doc = Document::new();
        let root_id = doc.root();
        let cb_id = doc.create_element("div");
        let test_id = doc.create_element("div");
        doc.append_child(root_id, cb_id).unwrap();
        doc.append_child(cb_id, test_id).unwrap();

        let mut styles = HashMap::new();
        styles.insert(root_id, ComputedStyle::default());
        let mut cb_style = ComputedStyle::default();
        cb_style.position = PositionValue::Relative;
        cb_style.width = LengthValue::Px(50.0);
        cb_style.height = LengthValue::Px(30.0);
        cb_style.padding_left = LengthValue::Px(5.0);
        cb_style.padding_right = LengthValue::Px(5.0);
        styles.insert(cb_id, cb_style);
        let mut test_style = ComputedStyle::default();
        test_style.position = PositionValue::Absolute;
        test_style.min_width = LengthValue::Stretch;
        test_style.width = LengthValue::Px(0.0);
        test_style.margin_left = LengthValue::Px(2.0);
        test_style.margin_right = LengthValue::Px(3.0);
        test_style.right = LengthValue::Px(55.0);
        styles.insert(test_id, test_style);

        let mut cb_box = LayoutBox {
            node_id: Some(cb_id),
            width: 60.0,
            content_width: 50.0,
            height: 30.0,
            content_height: 30.0,
            ..Default::default()
        };
        // taffy 旧解 70 锚右缘：margin-box 右缘 = pad 右 − 55 → border 左 = 2 − 10
        // − 70 = −78（margin 3 + frame 10）。
        cb_box.children = vec![LayoutBox {
            node_id: Some(test_id),
            is_absolute: true,
            x: -78.0,
            width: 70.0,
            content_width: 60.0,
            margin_left: 2.0,
            margin_right: 3.0,
            ..Default::default()
        }];

        apply_abspos_stretch_fit_adjustments(&mut cb_box, &styles);
        let test = &cb_box.children[0];
        assert_eq!(test.width, 10.0, "floor 60−55−5=0 负解 clamp 到 frame 10");
        assert_eq!(test.x, -18.0, "端侧保边同步位移：x += old − new = −78 + 60");
    }

    /// abspos max 槽：inset-inline-start:10px + max:stretch + width:200px →
    /// cap = pad 60 − inset 10 − margin 5 = 45。
    #[test]
    fn k192_abspos_max_cap_inset_start() {
        let mut doc = Document::new();
        let root_id = doc.root();
        let cb_id = doc.create_element("div");
        let test_id = doc.create_element("div");
        doc.append_child(root_id, cb_id).unwrap();
        doc.append_child(cb_id, test_id).unwrap();

        let mut styles = HashMap::new();
        styles.insert(root_id, ComputedStyle::default());
        let mut cb_style = ComputedStyle::default();
        cb_style.position = PositionValue::Relative;
        cb_style.width = LengthValue::Px(50.0);
        cb_style.height = LengthValue::Px(30.0);
        cb_style.padding_left = LengthValue::Px(5.0);
        cb_style.padding_right = LengthValue::Px(5.0);
        styles.insert(cb_id, cb_style);
        let mut test_style = ComputedStyle::default();
        test_style.position = PositionValue::Absolute;
        test_style.max_width = LengthValue::Stretch;
        test_style.width = LengthValue::Px(200.0);
        test_style.margin_left = LengthValue::Px(2.0);
        test_style.margin_right = LengthValue::Px(3.0);
        test_style.left = LengthValue::Px(10.0);
        styles.insert(test_id, test_style);

        let mut cb_box = LayoutBox {
            node_id: Some(cb_id),
            width: 60.0,
            content_width: 50.0,
            height: 30.0,
            content_height: 30.0,
            ..Default::default()
        };
        cb_box.children = vec![LayoutBox {
            node_id: Some(test_id),
            is_absolute: true,
            width: 60.0,
            content_width: 50.0,
            margin_left: 2.0,
            margin_right: 3.0,
            ..Default::default()
        }];

        apply_abspos_stretch_fit_adjustments(&mut cb_box, &styles);
        assert_eq!(cb_box.children[0].width, 45.0, "cap = pad 60 − inset 10 − margin 5");
    }
}

/// R-k193 钉测（css-sizing-4 §7 × css-flexbox-1 §9 flex line × css-grid-1 grid
/// area）：flex/grid item 解析基重解（line/track 基、声明驱动双向、cap 上调
/// 伪迹门）＋ abspos 双 definite inset min/max 槽放行。
#[cfg(test)]
mod k193_fg_base_pin_tests {
    use super::*;

    fn fg_fixture(doc: &mut Document) -> (NodeId, NodeId, NodeId, NodeId) {
        let root_id = doc.root();
        let cb_id = doc.create_element("div");
        let test_id = doc.create_element("div");
        let sib_id = doc.create_element("div");
        doc.append_child(root_id, cb_id).unwrap();
        doc.append_child(cb_id, test_id).unwrap();
        doc.append_child(cb_id, sib_id).unwrap();
        (root_id, cb_id, test_id, sib_id)
    }

    /// min 页基础样式（stretch-min-inline-001 形：margin 2+3、width:0 Px）。
    fn min_test_style() -> ComputedStyle {
        let mut s = ComputedStyle::default();
        s.min_width = LengthValue::Stretch;
        s.width = LengthValue::Px(0.0);
        s.margin_left = LengthValue::Px(2.0);
        s.margin_right = LengthValue::Px(3.0);
        s
    }

    /// max 页基础样式（stretch-max-inline-001 形：max:stretch、width:55 Px）。
    fn max_test_style(border_box: bool) -> ComputedStyle {
        let mut s = ComputedStyle::default();
        s.max_width = LengthValue::Stretch;
        s.width = LengthValue::Px(55.0);
        if border_box {
            s.box_sizing = BoxSizingValue::BorderBox;
        }
        s.margin_left = LengthValue::Px(2.0);
        s.margin_right = LengthValue::Px(3.0);
        s
    }

    /// flex column wrap 容器（线交叉 = X = 子最大宽 60）。
    fn col_wrap_style() -> ComputedStyle {
        let mut s = ComputedStyle::default();
        s.display = DisplayValue::InlineFlex;
        s.flex_direction = FlexDirectionValue::Column;
        s.flex_wrap = FlexWrapValue::Wrap;
        s
    }

    fn grid_track_style(track: Option<&str>) -> ComputedStyle {
        let mut s = ComputedStyle::default();
        s.display = DisplayValue::InlineGrid;
        s.grid_template_columns = track.map(str::to_string);
        s
    }

    /// flex line 基上调：col wrap 双子共线（兄弟宽 60），taffy CB 基塌小
    ///（border-box pass entry 50）→ 线基 60 − margin 5 → 地板 55。
    #[test]
    fn k193_flex_wrap_line_base_raises_floor() {
        let mut doc = Document::new();
        let (_r, cb_id, test_id, sib_id) = fg_fixture(&mut doc);

        let mut styles = HashMap::new();
        styles.insert(doc.root(), ComputedStyle::default());
        styles.insert(cb_id, col_wrap_style());
        styles.insert(test_id, min_test_style());
        let mut sib = ComputedStyle::default();
        sib.width = LengthValue::Px(60.0);
        styles.insert(sib_id, sib);

        let mut cb_box = LayoutBox {
            node_id: Some(cb_id),
            width: 50.0,
            content_width: 50.0,
            ..Default::default()
        };
        cb_box.children = vec![
            LayoutBox {
                node_id: Some(test_id),
                width: 50.0,
                content_width: 40.0,
                margin_left: 2.0,
                margin_right: 3.0,
                ..Default::default()
            },
            LayoutBox {
                node_id: Some(sib_id),
                width: 60.0,
                content_width: 60.0,
                ..Default::default()
            },
        ];

        apply_stretch_fit_adjustments(&mut cb_box, &styles);
        assert_eq!(
            cb_box.children[0].width, 55.0,
            "线基 60 − margin 5 = 55（k192 让位留 50）"
        );
    }

    /// row 主轴槽回落容器 CB（nowrap 无线基）：border-box entry 50 → CB 基
    /// 45（k192 非 dominant Px 让位留 50）。
    #[test]
    fn k193_row_flex_cb_fallback_demand() {
        let mut doc = Document::new();
        let (_r, cb_id, test_id, _s) = fg_fixture(&mut doc);

        let mut styles = HashMap::new();
        styles.insert(doc.root(), ComputedStyle::default());
        let mut cb_style = ComputedStyle::default();
        cb_style.display = DisplayValue::InlineFlex;
        styles.insert(cb_id, cb_style);
        let mut ts = min_test_style();
        ts.box_sizing = BoxSizingValue::BorderBox;
        styles.insert(test_id, ts);

        let mut cb_box = LayoutBox {
            node_id: Some(cb_id),
            width: 50.0,
            content_width: 50.0,
            ..Default::default()
        };
        cb_box.children = vec![LayoutBox {
            node_id: Some(test_id),
            width: 50.0,
            content_width: 40.0,
            margin_left: 2.0,
            margin_right: 3.0,
            ..Default::default()
        }];

        apply_stretch_fit_adjustments(&mut cb_box, &styles);
        assert_eq!(cb_box.children[0].width, 45.0, "CB 基 50 − margin 5 = 45");
    }

    /// grid definite 单 Px 轨：轨基 35 − margin 5 = 30（first-pass taffy CB 地板
    /// 顶高形 entry 45 → 钳回 30）。
    #[test]
    fn k193_grid_definite_track_clamps_floor() {
        let mut doc = Document::new();
        let (_r, cb_id, test_id, sib_id) = fg_fixture(&mut doc);
        doc.remove_child(cb_id, sib_id).unwrap();

        let mut styles = HashMap::new();
        styles.insert(doc.root(), ComputedStyle::default());
        styles.insert(cb_id, grid_track_style(Some("35px")));
        styles.insert(test_id, min_test_style());

        let mut cb_box = LayoutBox {
            node_id: Some(cb_id),
            width: 50.0,
            content_width: 50.0,
            ..Default::default()
        };
        cb_box.children = vec![LayoutBox {
            node_id: Some(test_id),
            width: 45.0,
            content_width: 35.0,
            margin_left: 2.0,
            margin_right: 3.0,
            ..Default::default()
        }];

        apply_stretch_fit_adjustments(&mut cb_box, &styles);
        assert_eq!(cb_box.children[0].width, 30.0, "轨基 35 − margin 5 = 30");
    }

    /// grid auto 轨与容器 CB 同源（模板 None → CB 基 45）。
    #[test]
    fn k193_grid_auto_track_cb_base() {
        let mut doc = Document::new();
        let (_r, cb_id, test_id, sib_id) = fg_fixture(&mut doc);
        doc.remove_child(cb_id, sib_id).unwrap();

        let mut styles = HashMap::new();
        styles.insert(doc.root(), ComputedStyle::default());
        styles.insert(cb_id, grid_track_style(None));
        let mut ts = min_test_style();
        ts.box_sizing = BoxSizingValue::BorderBox;
        styles.insert(test_id, ts);

        let mut cb_box = LayoutBox {
            node_id: Some(cb_id),
            width: 50.0,
            content_width: 50.0,
            ..Default::default()
        };
        cb_box.children = vec![LayoutBox {
            node_id: Some(test_id),
            width: 50.0,
            content_width: 40.0,
            margin_left: 2.0,
            margin_right: 3.0,
            ..Default::default()
        }];

        apply_stretch_fit_adjustments(&mut cb_box, &styles);
        assert_eq!(cb_box.children[0].width, 45.0, "auto 轨 = CB 同源基 45");
    }

    /// max cap 上调限伪迹形：border-box pass taffy CB cap 顶齐 entry 50
    ///（= cb），真 cap = 线基 55 ≥ 声明 55 → 解 clamp 回 55。
    #[test]
    fn k193_max_wrap_raises_cb_cap_artifact() {
        let mut doc = Document::new();
        let (_r, cb_id, test_id, sib_id) = fg_fixture(&mut doc);

        let mut styles = HashMap::new();
        styles.insert(doc.root(), ComputedStyle::default());
        styles.insert(cb_id, col_wrap_style());
        styles.insert(test_id, max_test_style(true));
        let mut sib = ComputedStyle::default();
        sib.width = LengthValue::Px(60.0);
        styles.insert(sib_id, sib);

        let mut cb_box = LayoutBox {
            node_id: Some(cb_id),
            width: 50.0,
            content_width: 50.0,
            ..Default::default()
        };
        cb_box.children = vec![
            LayoutBox {
                node_id: Some(test_id),
                width: 50.0,
                content_width: 40.0,
                margin_left: 2.0,
                margin_right: 3.0,
                ..Default::default()
            },
            LayoutBox {
                node_id: Some(sib_id),
                width: 60.0,
                content_width: 60.0,
                ..Default::default()
            },
        ];

        apply_stretch_fit_adjustments(&mut cb_box, &styles);
        assert_eq!(cb_box.children[0].width, 55.0, "min(声明 55, cap 55) 解 taffy 错 cap");
    }

    /// cap 语义不容无据上调：内容主导小盒（entry 20 非 CB cap 伪迹）不抬。
    #[test]
    fn k193_max_natural_small_not_raised() {
        let mut doc = Document::new();
        let (_r, cb_id, test_id, sib_id) = fg_fixture(&mut doc);
        doc.remove_child(cb_id, sib_id).unwrap();

        let mut styles = HashMap::new();
        styles.insert(doc.root(), ComputedStyle::default());
        let mut cb_style = ComputedStyle::default();
        cb_style.display = DisplayValue::InlineFlex;
        styles.insert(cb_id, cb_style);
        styles.insert(test_id, max_test_style(true));

        let mut cb_box = LayoutBox {
            node_id: Some(cb_id),
            width: 50.0,
            content_width: 50.0,
            ..Default::default()
        };
        cb_box.children = vec![LayoutBox {
            node_id: Some(test_id),
            width: 20.0,
            content_width: 10.0,
            margin_left: 2.0,
            margin_right: 3.0,
            ..Default::default()
        }];

        apply_stretch_fit_adjustments(&mut cb_box, &styles);
        assert_eq!(cb_box.children[0].width, 20.0, "非伪迹形不抬（cap 语义）");
    }

    /// max 下钳恒安全：definite 轨基 30 < entry 45 → 钳 30。
    #[test]
    fn k193_max_track_clamps_down() {
        let mut doc = Document::new();
        let (_r, cb_id, test_id, sib_id) = fg_fixture(&mut doc);
        doc.remove_child(cb_id, sib_id).unwrap();

        let mut styles = HashMap::new();
        styles.insert(doc.root(), ComputedStyle::default());
        styles.insert(cb_id, grid_track_style(Some("35px")));
        styles.insert(test_id, max_test_style(false));

        let mut cb_box = LayoutBox {
            node_id: Some(cb_id),
            width: 50.0,
            content_width: 50.0,
            ..Default::default()
        };
        cb_box.children = vec![LayoutBox {
            node_id: Some(test_id),
            width: 45.0,
            content_width: 35.0,
            margin_left: 2.0,
            margin_right: 3.0,
            ..Default::default()
        }];

        apply_stretch_fit_adjustments(&mut cb_box, &styles);
        assert_eq!(cb_box.children[0].width, 30.0, "cap = 轨基 35 − margin 5 = 30");
    }

    /// abspos 双 definite inset（inset-inline:0）min 槽放行：target = pad 60 −
    /// 两 inset 0 − margin 5 = 55（taffy padding-box 错地板 got 70 → 钳 55）。
    #[test]
    fn k193_abspos_double_definite_min_floor() {
        let mut doc = Document::new();
        let root_id = doc.root();
        let cb_id = doc.create_element("div");
        let test_id = doc.create_element("div");
        doc.append_child(root_id, cb_id).unwrap();
        doc.append_child(cb_id, test_id).unwrap();

        let mut styles = HashMap::new();
        styles.insert(doc.root(), ComputedStyle::default());
        let mut cb_style = ComputedStyle::default();
        cb_style.position = PositionValue::Relative;
        cb_style.width = LengthValue::Px(50.0);
        cb_style.height = LengthValue::Px(30.0);
        cb_style.padding_left = LengthValue::Px(5.0);
        cb_style.padding_right = LengthValue::Px(5.0);
        cb_style.padding_top = LengthValue::Px(0.0);
        cb_style.padding_bottom = LengthValue::Px(0.0);
        styles.insert(cb_id, cb_style);
        let mut ts = min_test_style();
        ts.min_width = LengthValue::Stretch;
        ts.left = LengthValue::Px(0.0);
        ts.right = LengthValue::Px(0.0);
        styles.insert(test_id, ts);

        let mut cb_box = LayoutBox {
            node_id: Some(cb_id),
            width: 64.0,
            content_width: 50.0,
            border_left: 2.0,
            border_right: 2.0,
            padding_left: 5.0,
            padding_right: 5.0,
            ..Default::default()
        };
        cb_box.children = vec![LayoutBox {
            node_id: Some(test_id),
            is_absolute: true,
            width: 70.0,
            content_width: 60.0,
            margin_left: 2.0,
            margin_right: 3.0,
            ..Default::default()
        }];

        apply_abspos_stretch_fit_adjustments(&mut cb_box, &styles);
        assert_eq!(cb_box.children[0].width, 55.0, "pad 60 − 双 inset 0 − margin 5 = 55");
    }

    /// abspos 双 definite inset max 槽放行：taffy 错 cap got 65 → cap 55。
    #[test]
    fn k193_abspos_double_definite_max_cap() {
        let mut doc = Document::new();
        let root_id = doc.root();
        let cb_id = doc.create_element("div");
        let test_id = doc.create_element("div");
        doc.append_child(root_id, cb_id).unwrap();
        doc.append_child(cb_id, test_id).unwrap();

        let mut styles = HashMap::new();
        styles.insert(doc.root(), ComputedStyle::default());
        let mut cb_style = ComputedStyle::default();
        cb_style.position = PositionValue::Relative;
        cb_style.width = LengthValue::Px(50.0);
        cb_style.height = LengthValue::Px(30.0);
        cb_style.padding_left = LengthValue::Px(5.0);
        cb_style.padding_right = LengthValue::Px(5.0);
        cb_style.padding_top = LengthValue::Px(0.0);
        cb_style.padding_bottom = LengthValue::Px(0.0);
        styles.insert(cb_id, cb_style);
        let mut ts = max_test_style(false);
        ts.max_width = LengthValue::Stretch;
        ts.left = LengthValue::Px(0.0);
        ts.right = LengthValue::Px(0.0);
        styles.insert(test_id, ts);

        let mut cb_box = LayoutBox {
            node_id: Some(cb_id),
            width: 64.0,
            content_width: 50.0,
            border_left: 2.0,
            border_right: 2.0,
            padding_left: 5.0,
            padding_right: 5.0,
            ..Default::default()
        };
        cb_box.children = vec![LayoutBox {
            node_id: Some(test_id),
            is_absolute: true,
            width: 65.0,
            content_width: 55.0,
            margin_left: 2.0,
            margin_right: 3.0,
            ..Default::default()
        }];

        apply_abspos_stretch_fit_adjustments(&mut cb_box, &styles);
        assert_eq!(
            cb_box.children[0].width, 55.0,
            "cap = pad 60 − 双 inset 0 − margin 5 = 55"
        );
    }

    /// abspos 双 definite body 槽保持跳过（taffy/R4155b 已解域，k191/k192 绿源
    /// 不动）。
    #[test]
    fn k193_abspos_double_definite_body_still_skipped() {
        let mut doc = Document::new();
        let root_id = doc.root();
        let cb_id = doc.create_element("div");
        let test_id = doc.create_element("div");
        doc.append_child(root_id, cb_id).unwrap();
        doc.append_child(cb_id, test_id).unwrap();

        let mut styles = HashMap::new();
        styles.insert(doc.root(), ComputedStyle::default());
        let mut cb_style = ComputedStyle::default();
        cb_style.position = PositionValue::Relative;
        cb_style.width = LengthValue::Px(50.0);
        cb_style.height = LengthValue::Px(30.0);
        cb_style.padding_left = LengthValue::Px(5.0);
        cb_style.padding_right = LengthValue::Px(5.0);
        cb_style.padding_top = LengthValue::Px(0.0);
        cb_style.padding_bottom = LengthValue::Px(0.0);
        styles.insert(cb_id, cb_style);
        let mut ts = ComputedStyle::default();
        ts.width = LengthValue::Stretch;
        ts.left = LengthValue::Px(0.0);
        ts.right = LengthValue::Px(0.0);
        ts.margin_left = LengthValue::Px(2.0);
        ts.margin_right = LengthValue::Px(3.0);
        styles.insert(test_id, ts);

        let mut cb_box = LayoutBox {
            node_id: Some(cb_id),
            width: 64.0,
            content_width: 50.0,
            border_left: 2.0,
            border_right: 2.0,
            padding_left: 5.0,
            padding_right: 5.0,
            ..Default::default()
        };
        cb_box.children = vec![LayoutBox {
            node_id: Some(test_id),
            is_absolute: true,
            width: 70.0,
            content_width: 60.0,
            margin_left: 2.0,
            margin_right: 3.0,
            ..Default::default()
        }];

        apply_abspos_stretch_fit_adjustments(&mut cb_box, &styles);
        assert_eq!(cb_box.children[0].width, 70.0, "body 槽双 definite 跳过不覆写");
    }

    /// height 侧 flex line 基（row wrap 线交叉 = Y = 子最大高 60 − margin 5 =
    /// 55，stretch-min-block-001 wrap 案形）。
    #[test]
    fn k193_flex_wrap_line_base_height_axis() {
        let mut doc = Document::new();
        let (_r, cb_id, test_id, sib_id) = fg_fixture(&mut doc);

        let mut styles = HashMap::new();
        styles.insert(doc.root(), ComputedStyle::default());
        let mut cb_style = ComputedStyle::default();
        cb_style.display = DisplayValue::InlineFlex;
        cb_style.flex_direction = FlexDirectionValue::Row;
        cb_style.flex_wrap = FlexWrapValue::Wrap;
        cb_style.height = LengthValue::Px(40.0);
        styles.insert(cb_id, cb_style);
        let mut ts = ComputedStyle::default();
        ts.min_height = LengthValue::Stretch;
        ts.height = LengthValue::Px(0.0);
        ts.margin_top = LengthValue::Px(2.0);
        ts.margin_bottom = LengthValue::Px(3.0);
        styles.insert(test_id, ts);
        let mut sib = ComputedStyle::default();
        sib.height = LengthValue::Px(60.0);
        styles.insert(sib_id, sib);

        let mut cb_box = LayoutBox {
            node_id: Some(cb_id),
            width: 50.0,
            content_width: 50.0,
            height: 40.0,
            content_height: 40.0,
            ..Default::default()
        };
        cb_box.children = vec![
            LayoutBox {
                node_id: Some(test_id),
                width: 50.0,
                content_width: 50.0,
                height: 50.0,
                content_height: 40.0,
                margin_top: 2.0,
                margin_bottom: 3.0,
                ..Default::default()
            },
            LayoutBox {
                node_id: Some(sib_id),
                width: 50.0,
                content_width: 50.0,
                height: 60.0,
                content_height: 60.0,
                ..Default::default()
            },
        ];

        apply_stretch_fit_adjustments(&mut cb_box, &styles);
        assert_eq!(cb_box.children[0].height, 55.0, "线基 60 − margin 5 = 55");
    }

    /// 电池 gen1 P2F=4 回归钉：auto 轨 grid item cap 循环不绑形——entry 恰等
    /// 声明 border-box（65 = 55 + frame）→ cap 不介入保持 b0 绿源（max 页 #23
    /// 案，gen1 错钳 45 实证）。
    #[test]
    fn k193_max_auto_track_unclamped_entry_skipped() {
        let mut doc = Document::new();
        let (_r, cb_id, test_id, sib_id) = fg_fixture(&mut doc);
        doc.remove_child(cb_id, sib_id).unwrap();

        let mut styles = HashMap::new();
        styles.insert(doc.root(), ComputedStyle::default());
        styles.insert(cb_id, grid_track_style(None));
        styles.insert(test_id, max_test_style(false));

        let mut cb_box = LayoutBox {
            node_id: Some(cb_id),
            width: 50.0,
            content_width: 50.0,
            ..Default::default()
        };
        cb_box.children = vec![LayoutBox {
            node_id: Some(test_id),
            width: 65.0,
            content_width: 55.0,
            margin_left: 2.0,
            margin_right: 3.0,
            ..Default::default()
        }];

        apply_stretch_fit_adjustments(&mut cb_box, &styles);
        assert_eq!(cb_box.children[0].width, 65.0, "taffy 未钳形 cap 不介入（b0 #23 绿源）");
    }

    /// R-k205 交叉轴 cap 回退钉：row flex 容器 height indefinite + definite
    /// max-height 槽 + 子 min-height:stretch（keyword-sizes-on-flex-item-001
    /// definite-stretch 段 60-62 键形：b0 got 10 = height:0px 声明形 + frame，
    /// walker 旧 gate cb_h=None 整段跳过）——cap 回退基 100 下 minh 重解 90。
    #[test]
    fn k205_flex_cross_cap_fallback_minh() {
        let mut doc = Document::new();
        let (_r, cb_id, test_id, sib_id) = fg_fixture(&mut doc);
        doc.remove_child(cb_id, sib_id).unwrap();

        let mut styles = HashMap::new();
        styles.insert(doc.root(), ComputedStyle::default());
        let mut cb = ComputedStyle::default();
        cb.display = DisplayValue::Flex;
        cb.max_height = LengthValue::Px(100.0);
        styles.insert(cb_id, cb);
        let mut ts = ComputedStyle::default();
        ts.min_height = LengthValue::Stretch;
        ts.height = LengthValue::Px(0.0);
        ts.margin_top = LengthValue::Px(5.0);
        ts.margin_bottom = LengthValue::Px(5.0);
        styles.insert(test_id, ts);

        let mut cb_box = LayoutBox {
            node_id: Some(cb_id),
            width: 100.0,
            content_width: 100.0,
            height: 10.0,
            content_height: 10.0,
            ..Default::default()
        };
        cb_box.children = vec![LayoutBox {
            node_id: Some(test_id),
            width: 10.0,
            content_width: 0.0,
            height: 10.0,
            content_height: 0.0,
            margin_top: 5.0,
            margin_bottom: 5.0,
            ..Default::default()
        }];

        apply_stretch_fit_adjustments(&mut cb_box, &styles);
        assert_eq!(cb_box.children[0].height, 90.0, "cap 回退基 100 − margin 10 = 90");
    }

    /// R-k205 主轴门 P2F 防钉：column 容器同形——stretch 高声明落主轴，
    /// indefinite 主轴内容主导即期望（keyword-sizes-on-flex-item-002 60-62 键
    /// expected 10 b0 绿），cap 回退不得介入（首版刀错拉 90 P2F=9 实证）。
    #[test]
    fn k205_flex_cap_fallback_column_main_guard() {
        let mut doc = Document::new();
        let (_r, cb_id, test_id, sib_id) = fg_fixture(&mut doc);
        doc.remove_child(cb_id, sib_id).unwrap();

        let mut styles = HashMap::new();
        styles.insert(doc.root(), ComputedStyle::default());
        let mut cb = ComputedStyle::default();
        cb.display = DisplayValue::Flex;
        cb.flex_direction = FlexDirectionValue::Column;
        cb.max_height = LengthValue::Px(100.0);
        styles.insert(cb_id, cb);
        let mut ts = ComputedStyle::default();
        ts.min_height = LengthValue::Stretch;
        ts.height = LengthValue::Px(0.0);
        ts.margin_top = LengthValue::Px(5.0);
        ts.margin_bottom = LengthValue::Px(5.0);
        styles.insert(test_id, ts);

        let mut cb_box = LayoutBox {
            node_id: Some(cb_id),
            width: 100.0,
            content_width: 100.0,
            height: 10.0,
            content_height: 10.0,
            ..Default::default()
        };
        cb_box.children = vec![LayoutBox {
            node_id: Some(test_id),
            width: 10.0,
            content_width: 0.0,
            height: 10.0,
            content_height: 0.0,
            margin_top: 5.0,
            margin_bottom: 5.0,
            ..Default::default()
        }];

        apply_stretch_fit_adjustments(&mut cb_box, &styles);
        assert_eq!(cb_box.children[0].height, 10.0, "column 主轴槽不回退 cap，声明形保持");
    }

    /// R-k205 主轴 width 精确 fill 钉：row 容器 definite CB 下 flex item
    /// width:stretch 双向归一线/CB 基（keyword-sizes-on-flex-item-001 37-39 键：
    /// b0 内容主导 got 70/150/230，converter R4240 auto 形 taffy 无 basis
    /// stretch 解析）——小内容上调 90、大内容下调 90。
    #[test]
    fn k205_flex_main_axis_width_exact_fill() {
        let mut doc = Document::new();
        let (_r, cb_id, test_id, sib_id) = fg_fixture(&mut doc);

        let mut styles = HashMap::new();
        styles.insert(doc.root(), ComputedStyle::default());
        let mut cb = ComputedStyle::default();
        cb.display = DisplayValue::Flex;
        cb.width = LengthValue::Px(100.0);
        styles.insert(cb_id, cb);
        for id in [test_id, sib_id] {
            let mut ts = ComputedStyle::default();
            ts.width = LengthValue::Stretch;
            ts.margin_left = LengthValue::Px(5.0);
            ts.margin_right = LengthValue::Px(5.0);
            styles.insert(id, ts);
        }

        let mut cb_box = LayoutBox {
            node_id: Some(cb_id),
            width: 100.0,
            content_width: 100.0,
            ..Default::default()
        };
        cb_box.children = vec![
            LayoutBox {
                node_id: Some(test_id),
                width: 70.0,
                content_width: 60.0,
                margin_left: 5.0,
                margin_right: 5.0,
                ..Default::default()
            },
            LayoutBox {
                node_id: Some(sib_id),
                width: 160.0,
                content_width: 150.0,
                margin_left: 5.0,
                margin_right: 5.0,
                ..Default::default()
            },
        ];

        apply_stretch_fit_adjustments(&mut cb_box, &styles);
        assert_eq!(cb_box.children[0].width, 90.0, "小内容上调 100 − margin 10 = 90");
        assert_eq!(
            cb_box.children[1].width, 90.0,
            "大内容下调（flex:none 不 shrink 停留 160）"
        );
    }

    /// R-k205 主轴 height 精确 fill 钉：column 容器 definite CB 下 flex item
    /// height:stretch（stretch-block-size-001 flex column 行 20/43 键形：b0
    /// got 10 = 空内容 + frame）——精确解 100 − margin 10 = 90。
    #[test]
    fn k205_flex_main_axis_height_column() {
        let mut doc = Document::new();
        let (_r, cb_id, test_id, sib_id) = fg_fixture(&mut doc);
        doc.remove_child(cb_id, sib_id).unwrap();

        let mut styles = HashMap::new();
        styles.insert(doc.root(), ComputedStyle::default());
        let mut cb = ComputedStyle::default();
        cb.display = DisplayValue::Flex;
        cb.flex_direction = FlexDirectionValue::Column;
        cb.height = LengthValue::Px(100.0);
        styles.insert(cb_id, cb);
        let mut ts = ComputedStyle::default();
        ts.height = LengthValue::Stretch;
        ts.margin_top = LengthValue::Px(5.0);
        ts.margin_bottom = LengthValue::Px(5.0);
        styles.insert(test_id, ts);

        let mut cb_box = LayoutBox {
            node_id: Some(cb_id),
            width: 50.0,
            content_width: 50.0,
            height: 100.0,
            content_height: 100.0,
            ..Default::default()
        };
        cb_box.children = vec![LayoutBox {
            node_id: Some(test_id),
            width: 10.0,
            content_width: 0.0,
            height: 10.0,
            content_height: 0.0,
            margin_top: 5.0,
            margin_bottom: 5.0,
            ..Default::default()
        }];

        apply_stretch_fit_adjustments(&mut cb_box, &styles);
        assert_eq!(
            cb_box.children[0].height, 90.0,
            "column 主轴槽精确 fill 100 − margin 10 = 90"
        );
    }

    /// R-k205 cap 回退基 maxh 下调钉：row 容器 auto + definite max-height 槽 +
    /// 子 max-height:stretch + height:500px（keyword-sizes-on-flex-item-001
    /// 63-65 键形：b0 got 510 = 声明形停留）——「entry=decl 不介入」防线只对
    /// 真 CB 声明基保持（k193_max_auto_track_unclamped_entry_skipped），cap
    /// 回退基该形按 fill cap 下调 90。
    #[test]
    fn k205_maxh_cap_fallback_downscale() {
        let mut doc = Document::new();
        let (_r, cb_id, test_id, sib_id) = fg_fixture(&mut doc);
        doc.remove_child(cb_id, sib_id).unwrap();

        let mut styles = HashMap::new();
        styles.insert(doc.root(), ComputedStyle::default());
        let mut cb = ComputedStyle::default();
        cb.display = DisplayValue::Flex;
        cb.max_height = LengthValue::Px(100.0);
        styles.insert(cb_id, cb);
        let mut ts = ComputedStyle::default();
        ts.max_height = LengthValue::Stretch;
        ts.height = LengthValue::Px(500.0);
        ts.margin_top = LengthValue::Px(5.0);
        ts.margin_bottom = LengthValue::Px(5.0);
        styles.insert(test_id, ts);

        let mut cb_box = LayoutBox {
            node_id: Some(cb_id),
            width: 100.0,
            content_width: 100.0,
            height: 510.0,
            content_height: 510.0,
            ..Default::default()
        };
        cb_box.children = vec![LayoutBox {
            node_id: Some(test_id),
            width: 10.0,
            content_width: 0.0,
            height: 510.0,
            content_height: 500.0,
            margin_top: 5.0,
            margin_bottom: 5.0,
            ..Default::default()
        }];

        apply_stretch_fit_adjustments(&mut cb_box, &styles);
        assert_eq!(
            cb_box.children[0].height, 90.0,
            "cap 回退基 fill cap 下调 100 − margin 10 = 90"
        );
    }

    // R-k207：column flex 交叉槽 width:stretch 填充——cb_w＝容器 content 94、
    // item 塌 content 形 26（frame 6）→ 上调 border-box＝cb_w−margins＝94
    //（margin-box 填容器交叉槽，floor frame 6 不减），content＝94−frame 6＝88
    //（flex-line-003 #1 期望 100=cb_w100−margin0 同式直证）。
    #[test]
    fn k207_column_cross_stretch_fill() {
        let mut doc = Document::new();
        let (_r, cb_id, test_id, _sib) = fg_fixture(&mut doc);

        let mut styles = HashMap::new();
        styles.insert(doc.root(), ComputedStyle::default());
        let mut cb = ComputedStyle::default();
        cb.display = DisplayValue::Flex;
        cb.flex_direction = FlexDirectionValue::Column;
        cb.width = LengthValue::Px(100.0);
        styles.insert(cb_id, cb);
        let mut ts = ComputedStyle::default();
        ts.width = LengthValue::Stretch;
        styles.insert(test_id, ts);

        let mut cb_box = LayoutBox {
            node_id: Some(cb_id),
            width: 100.0,
            content_width: 94.0,
            ..Default::default()
        };
        cb_box.children = vec![LayoutBox {
            node_id: Some(test_id),
            width: 26.0,
            content_width: 20.0,
            ..Default::default()
        }];

        apply_stretch_fit_adjustments(&mut cb_box, &styles);
        assert_eq!(
            cb_box.children[0].width, 94.0,
            "column 交叉 stretch 上调 border-box = cb_w − margins = 94"
        );
        assert_eq!(
            cb_box.children[0].content_width, 88.0,
            "content = 上调值 − frame 6（margin-box 填容器交叉槽）"
        );
    }

    // R-k207：宽兄弟线免扰——item 已被原生 align-stretch 撑到 156 > 上调基
    // floor＝cb_w−margins 94，仅上调门（root.width < floor−EPS）不触发
    //（flex-line-003 #3 天然绿形钉防）。
    #[test]
    fn k207_column_cross_wide_sibling_untouched() {
        let mut doc = Document::new();
        let (_r, cb_id, test_id, sib_id) = fg_fixture(&mut doc);

        let mut styles = HashMap::new();
        styles.insert(doc.root(), ComputedStyle::default());
        let mut cb = ComputedStyle::default();
        cb.display = DisplayValue::Flex;
        cb.flex_direction = FlexDirectionValue::Column;
        cb.width = LengthValue::Px(100.0);
        styles.insert(cb_id, cb);
        let mut ts = ComputedStyle::default();
        ts.width = LengthValue::Stretch;
        styles.insert(test_id, ts);
        styles.insert(sib_id, ComputedStyle::default());

        let mut cb_box = LayoutBox {
            node_id: Some(cb_id),
            width: 100.0,
            content_width: 94.0,
            ..Default::default()
        };
        cb_box.children = vec![
            LayoutBox {
                node_id: Some(test_id),
                width: 156.0,
                content_width: 150.0,
                ..Default::default()
            },
            LayoutBox {
                node_id: Some(sib_id),
                width: 156.0,
                content_width: 150.0,
                ..Default::default()
            },
        ];

        apply_stretch_fit_adjustments(&mut cb_box, &styles);
        assert_eq!(
            cb_box.children[0].width, 156.0,
            "宽兄弟线 stretch item 保持原生 align-stretch 解"
        );
    }

    // R-k207：min-content 容器免扰——容器 content 20 < item offset 26（容器宽即本
    // item 贡献），门不触发（flex-line-004 #1/#2 b0 绿形钉防）。
    #[test]
    fn k207_column_mincontent_container_untouched() {
        let mut doc = Document::new();
        let (_r, cb_id, test_id, _sib) = fg_fixture(&mut doc);

        let mut styles = HashMap::new();
        styles.insert(doc.root(), ComputedStyle::default());
        let mut cb = ComputedStyle::default();
        cb.display = DisplayValue::Flex;
        cb.flex_direction = FlexDirectionValue::Column;
        styles.insert(cb_id, cb);
        let mut ts = ComputedStyle::default();
        ts.width = LengthValue::Stretch;
        styles.insert(test_id, ts);

        let mut cb_box = LayoutBox {
            node_id: Some(cb_id),
            width: 26.0,
            content_width: 20.0,
            ..Default::default()
        };
        cb_box.children = vec![LayoutBox {
            node_id: Some(test_id),
            width: 26.0,
            content_width: 20.0,
            ..Default::default()
        }];

        apply_stretch_fit_adjustments(&mut cb_box, &styles);
        assert_eq!(
            cb_box.children[0].width, 26.0,
            "min-content 容器 stretch 回落 content 形不上调"
        );
    }

    // R-k208：column 主轴 indefinite min:stretch 拆 auto-min 地板——basis 0＋height
    // auto 形（indefinite-4：item 塌 auto-min 形 24＝18 content＋6 frame）→ 钳
    // height=frame 6、content 0（期望 clientHeight 0 直证）。
    #[test]
    fn k208_indefinite_main_min_stretch_clamp() {
        let mut doc = Document::new();
        let (_r, cb_id, test_id, _sib) = fg_fixture(&mut doc);

        let mut styles = HashMap::new();
        styles.insert(doc.root(), ComputedStyle::default());
        let mut cb = ComputedStyle::default();
        cb.display = DisplayValue::Flex;
        cb.flex_direction = FlexDirectionValue::Column;
        styles.insert(cb_id, cb);
        let mut ts = ComputedStyle::default();
        ts.min_height = LengthValue::Stretch;
        ts.flex_basis = zero_style_system::property::types::FlexBasisValue::Length(LengthValue::Px(0.0));
        styles.insert(test_id, ts);

        let mut cb_box = LayoutBox {
            node_id: Some(cb_id),
            width: 206.0,
            content_width: 200.0,
            height: 24.0,
            content_height: 24.0,
            ..Default::default()
        };
        cb_box.children = vec![LayoutBox {
            node_id: Some(test_id),
            width: 206.0,
            content_width: 200.0,
            height: 24.0,
            content_height: 18.0,
            ..Default::default()
        }];

        apply_stretch_fit_adjustments(&mut cb_box, &styles);
        assert_eq!(
            cb_box.children[0].height, 6.0,
            "indefinite 主轴 min:stretch 钳 height=frame 6"
        );
        assert_eq!(
            cb_box.children[0].content_height, 0.0,
            "auto-min 地板拆除＝content 0（期望 clientHeight 0）"
        );
    }

    // R-k208 免扰钉：basis/height 双 auto＝preferred 内容主导，min:stretch 解析 0
    // 无钳位（csswg #11006 语义——min 是地板非目标），臂不触。
    #[test]
    fn k208_basis_auto_content_preferred_untouched() {
        let mut doc = Document::new();
        let (_r, cb_id, test_id, _sib) = fg_fixture(&mut doc);

        let mut styles = HashMap::new();
        styles.insert(doc.root(), ComputedStyle::default());
        let mut cb = ComputedStyle::default();
        cb.display = DisplayValue::Flex;
        cb.flex_direction = FlexDirectionValue::Column;
        styles.insert(cb_id, cb);
        let mut ts = ComputedStyle::default();
        ts.min_height = LengthValue::Stretch;
        ts.flex_basis = zero_style_system::property::types::FlexBasisValue::Auto;
        styles.insert(test_id, ts);

        let mut cb_box = LayoutBox {
            node_id: Some(cb_id),
            width: 206.0,
            content_width: 200.0,
            height: 24.0,
            content_height: 24.0,
            ..Default::default()
        };
        cb_box.children = vec![LayoutBox {
            node_id: Some(test_id),
            width: 206.0,
            content_width: 200.0,
            height: 24.0,
            content_height: 18.0,
            ..Default::default()
        }];

        apply_stretch_fit_adjustments(&mut cb_box, &styles);
        assert_eq!(
            cb_box.children[0].height, 24.0,
            "basis auto＋height auto＝内容主导形不钳"
        );
        assert_eq!(cb_box.children[0].content_height, 18.0, "content 地板保留");
    }

    // R-k208 免扰钉：声明 height 非 0（preferred 5px）＝preferred 主导，min 0 不钳
    // content（spec min 只拆 auto-min，不上调也不下调 preferred）。
    #[test]
    fn k208_preferred_nonzero_untouched() {
        let mut doc = Document::new();
        let (_r, cb_id, test_id, _sib) = fg_fixture(&mut doc);

        let mut styles = HashMap::new();
        styles.insert(doc.root(), ComputedStyle::default());
        let mut cb = ComputedStyle::default();
        cb.display = DisplayValue::Flex;
        cb.flex_direction = FlexDirectionValue::Column;
        styles.insert(cb_id, cb);
        let mut ts = ComputedStyle::default();
        ts.min_height = LengthValue::Stretch;
        ts.height = LengthValue::Px(5.0);
        styles.insert(test_id, ts);

        let mut cb_box = LayoutBox {
            node_id: Some(cb_id),
            width: 206.0,
            content_width: 200.0,
            height: 24.0,
            content_height: 24.0,
            ..Default::default()
        };
        cb_box.children = vec![LayoutBox {
            node_id: Some(test_id),
            width: 206.0,
            content_width: 200.0,
            height: 24.0,
            content_height: 18.0,
            ..Default::default()
        }];

        apply_stretch_fit_adjustments(&mut cb_box, &styles);
        assert_eq!(
            cb_box.children[0].height, 24.0,
            "preferred 非零形臂门不触（零形门收窄）"
        );
    }

    // R-k219 视零域钉：max-height:stretch definite＋CB 无轴装饰非 BFC
    //（margin_counted_y false，decorated 段整段跳过）＝内容高被全 CB 钳——
    // converter R-k219 块轴 auto 后 taffy 返内容高（旧 percent 双域退化 0＝
    // block-height-001 cases 13-18 实证）。
    #[test]
    fn k219_max_definite_undecorated_cb_clamps() {
        let mut doc = Document::new();
        let (_r, cb_id, test_id, _sib) = fg_fixture(&mut doc);

        let mut styles = HashMap::new();
        styles.insert(doc.root(), ComputedStyle::default());
        let mut cb = ComputedStyle::default();
        cb.height = LengthValue::Px(100.0);
        styles.insert(cb_id, cb);
        let mut ts = ComputedStyle::default();
        ts.max_height = LengthValue::Stretch;
        styles.insert(test_id, ts);

        let mut cb_box = LayoutBox {
            node_id: Some(cb_id),
            width: 100.0,
            content_width: 100.0,
            height: 100.0,
            content_height: 100.0,
            ..Default::default()
        };
        cb_box.children = vec![LayoutBox {
            node_id: Some(test_id),
            width: 100.0,
            content_width: 100.0,
            height: 120.0,
            content_height: 120.0,
            ..Default::default()
        }];

        apply_stretch_fit_adjustments(&mut cb_box, &styles);
        assert_eq!(
            cb_box.children[0].height, 100.0,
            "视零域 max:stretch definite CB 钳到全 CB（001 形，frame 0）"
        );
        assert_eq!(cb_box.children[0].content_height, 100.0, "content 同步收敛");
    }

    // R-k219 indefinite 钉：CB 高 indefinite（声明非 px，cb_h None 外层门）＝
    // stretch 视 auto 不钳（css-sizing-4 §5.2，001 页注释同义），内容高保持。
    #[test]
    fn k219_max_indefinite_cb_untouched() {
        let mut doc = Document::new();
        let (_r, cb_id, test_id, _sib) = fg_fixture(&mut doc);

        let mut styles = HashMap::new();
        styles.insert(doc.root(), ComputedStyle::default());
        styles.insert(cb_id, ComputedStyle::default());
        let mut ts = ComputedStyle::default();
        ts.max_height = LengthValue::Stretch;
        styles.insert(test_id, ts);

        let mut cb_box = LayoutBox {
            node_id: Some(cb_id),
            width: 100.0,
            content_width: 100.0,
            height: 120.0,
            content_height: 120.0,
            ..Default::default()
        };
        cb_box.children = vec![LayoutBox {
            node_id: Some(test_id),
            width: 100.0,
            content_width: 100.0,
            height: 120.0,
            content_height: 120.0,
            ..Default::default()
        }];

        apply_stretch_fit_adjustments(&mut cb_box, &styles);
        assert_eq!(
            cb_box.children[0].height, 120.0,
            "indefinite CB max:stretch 视 auto＝不钳（001 cases 16-18 期望 120）"
        );
    }

    // R-k219 免扰钉：内容低于 CB（需求主导小盒）＝臂门 root.height > target 不触，
    // cap 语义不容上调。
    #[test]
    fn k219_max_no_upward_clamp() {
        let mut doc = Document::new();
        let (_r, cb_id, test_id, _sib) = fg_fixture(&mut doc);

        let mut styles = HashMap::new();
        styles.insert(doc.root(), ComputedStyle::default());
        let mut cb = ComputedStyle::default();
        cb.height = LengthValue::Px(100.0);
        styles.insert(cb_id, cb);
        let mut ts = ComputedStyle::default();
        ts.max_height = LengthValue::Stretch;
        styles.insert(test_id, ts);

        let mut cb_box = LayoutBox {
            node_id: Some(cb_id),
            width: 100.0,
            content_width: 100.0,
            height: 100.0,
            content_height: 100.0,
            ..Default::default()
        };
        cb_box.children = vec![LayoutBox {
            node_id: Some(test_id),
            width: 100.0,
            content_width: 100.0,
            height: 50.0,
            content_height: 50.0,
            ..Default::default()
        }];

        apply_stretch_fit_adjustments(&mut cb_box, &styles);
        assert_eq!(
            cb_box.children[0].height, 50.0,
            "内容 50 < CB 100＝cap 不上调（防过度钳）"
        );
    }
}

/// k237（css-values-4 §comp-func used 求值时机）：min/max/clamp 含 % margin 的
/// used 期全式求值臂——converter 对数学函数形返 None（taffy 基 0），本臂按父
/// content 宽全式求值补齐；纯 P%±Npx 形走既有 extract 差值臂恒等。
/// minmax-length-percent-serialize used 桶驱动（min(20px, 10%) @CB 100 → 10px）。
#[cfg(test)]
mod k237_margin_minmax_used_tests {
    use super::*;
    use zero_css_parser::values::{CalcExpr, CalcOp};

    fn margin_style(margin_left: LengthValue) -> ComputedStyle {
        let mut s = ComputedStyle::default();
        s.margin_left = margin_left;
        s
    }

    fn block_child(id: NodeId) -> LayoutBox {
        LayoutBox {
            node_id: Some(id),
            is_block_level: true,
            width: 50.0,
            content_width: 50.0,
            height: 20.0,
            content_height: 20.0,
            ..Default::default()
        }
    }

    #[test]
    fn min_max_pct_margin_fully_evaluated_at_cb_width() {
        let mut doc = Document::new();
        let parent_id = doc.create_element("div");
        let child_id = doc.create_element("div");
        doc.append_child(doc.root(), parent_id).unwrap();
        doc.append_child(parent_id, child_id).unwrap();
        let mut styles = HashMap::new();
        styles.insert(parent_id, ComputedStyle::default());
        // min(20px, 10%) @CB 100 → 10（% 臂胜出）。
        styles.insert(
            child_id,
            margin_style(LengthValue::Calc(Box::new(CalcExpr::Min(vec![
                CalcExpr::Length(LengthValue::Px(20.0)),
                CalcExpr::Length(LengthValue::Percentage(10.0)),
            ])))),
        );
        let mut parent_box = LayoutBox {
            node_id: Some(parent_id),
            width: 100.0,
            content_width: 100.0,
            height: 40.0,
            content_height: 40.0,
            ..Default::default()
        };
        parent_box.children = vec![block_child(child_id)];
        apply_calc_margin_adjustments(&mut parent_box, &styles);
        assert_eq!(parent_box.children[0].x, 10.0, "min(20px, 10%) @CB 100 = 10px");
    }

    #[test]
    fn minmax_pct_em_margin_eval_with_font() {
        let mut doc = Document::new();
        let parent_id = doc.create_element("div");
        let child_id = doc.create_element("div");
        doc.append_child(doc.root(), parent_id).unwrap();
        doc.append_child(parent_id, child_id).unwrap();
        let mut styles = HashMap::new();
        styles.insert(parent_id, ComputedStyle::default());
        // min(10% + 30px, 5em + 5%) @CB 100/font 16 → min(40, 85) = 40。
        styles.insert(
            child_id,
            margin_style(LengthValue::Calc(Box::new(CalcExpr::Min(vec![
                CalcExpr::BinaryOp(
                    Box::new(CalcExpr::Length(LengthValue::Percentage(10.0))),
                    CalcOp::Add,
                    Box::new(CalcExpr::Length(LengthValue::Px(30.0))),
                ),
                CalcExpr::BinaryOp(
                    Box::new(CalcExpr::Length(LengthValue::Em(5.0))),
                    CalcOp::Add,
                    Box::new(CalcExpr::Length(LengthValue::Percentage(5.0))),
                ),
            ])))),
        );
        let mut parent_box = LayoutBox {
            node_id: Some(parent_id),
            width: 100.0,
            content_width: 100.0,
            height: 40.0,
            content_height: 40.0,
            ..Default::default()
        };
        parent_box.children = vec![block_child(child_id)];
        apply_calc_margin_adjustments(&mut parent_box, &styles);
        assert_eq!(
            parent_box.children[0].x, 40.0,
            "min(10% + 30px, 5em + 5%) @CB 100 = 40px"
        );
    }

    #[test]
    fn plain_pct_px_margin_extract_path_unchanged() {
        let mut doc = Document::new();
        let parent_id = doc.create_element("div");
        let child_id = doc.create_element("div");
        doc.append_child(doc.root(), parent_id).unwrap();
        doc.append_child(parent_id, child_id).unwrap();
        let mut styles = HashMap::new();
        styles.insert(parent_id, ComputedStyle::default());
        // calc(10% + 30px) 走既有 extract 差值臂（px 部分补齐），新臂不劫持。
        styles.insert(
            child_id,
            margin_style(LengthValue::Calc(Box::new(CalcExpr::BinaryOp(
                Box::new(CalcExpr::Length(LengthValue::Percentage(10.0))),
                CalcOp::Add,
                Box::new(CalcExpr::Length(LengthValue::Px(30.0))),
            )))),
        );
        let mut parent_box = LayoutBox {
            node_id: Some(parent_id),
            width: 100.0,
            content_width: 100.0,
            height: 40.0,
            content_height: 40.0,
            ..Default::default()
        };
        parent_box.children = vec![block_child(child_id)];
        apply_calc_margin_adjustments(&mut parent_box, &styles);
        assert_eq!(parent_box.children[0].x, 30.0, "calc(10% + 30px) px 差值臂恒等");
    }
}
