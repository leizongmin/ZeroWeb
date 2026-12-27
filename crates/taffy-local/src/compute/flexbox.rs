//! Computes the [flexbox](https://css-tricks.com/snippets/css/a-guide-to-flexbox/) layout algorithm on [`TaffyTree`](crate::TaffyTree) according to the [spec](https://www.w3.org/TR/css-flexbox-1/)
use crate::compute::common::alignment::{compute_alignment_offset, resolve_self_alignment_safety};
use crate::geometry::{Line, Point, Rect, Size};
use crate::style::{
    AlignContent, AlignContentKeyword, AlignItems, AlignItemsKeyword, AlignSelf, AvailableSpace, FlexWrap,
    JustifyContent, LengthPercentageAuto, Overflow, Position,
};
use crate::style::{CompactLength, CoreStyle, FlexDirection, FlexboxContainerStyle, FlexboxItemStyle};
use crate::style_helpers::{TaffyMaxContent, TaffyMinContent};
use crate::tree::{Layout, LayoutInput, LayoutOutput, RunMode, SizingMode};
use crate::tree::{LayoutFlexboxContainer, LayoutPartialTreeExt, NodeId};
use crate::util::MaybeMath;
use crate::util::debug::debug_log;
use crate::util::sys::{Vec, f32_max, new_vec_with_capacity};
use crate::util::{MaybeResolve, ResolveOrZero};
use crate::{BoxGenerationMode, BoxSizing, Direction, RequestedAxis};

use super::common::alignment::apply_alignment_fallback;
#[cfg(feature = "content_size")]
use super::common::content_size::compute_content_size_contribution;

/// R5331（css-flexbox-1 §9.9.1）：column flex 容器内在主轴定尺的 item 内容贡献探针
/// ——item 有 specified main size 且 flex-basis definite 时，主轴 style 尺寸不注入
/// 内容测量（见 [`LayoutInput::flex_intrinsic_main_probe`] 与 compute_flexbox_layout
/// 的 clamped_style_size 门）。
///（kill-switch `ZW_FLEX_INTRINSIC_MAIN_PROBE=0` 回退，default-on）。
static FLEX_INTRINSIC_MAIN_PROBE: std::sync::LazyLock<bool> =
    std::sync::LazyLock::new(|| std::env::var("ZW_FLEX_INTRINSIC_MAIN_PROBE").as_deref() != Ok("0"));

/// 刀 k38414（css-flexbox-2 §5.2/§9.3/§9.7）：`flex-wrap: balance` 线平衡
///（balance 修饰＋flex-line-count 行数下限；kill-switch `ZW_FLEX_WRAP_BALANCE=0`
/// 回退，default-on）。
static FLEX_WRAP_BALANCE: std::sync::LazyLock<bool> =
    std::sync::LazyLock::new(|| std::env::var("ZW_FLEX_WRAP_BALANCE").as_deref() != Ok("0"));

/// 刀 k38453（css-flexbox-1 §2 flex-wrap: wrap-reverse × §8.5 基线组）：行向容器
/// wrap-reverse 交换 cross-start/cross-end——基线共享组锚由贴行交叉起点改为贴
/// 交叉端（同线 flex-start 项翻转臂同向；kill-switch
/// `ZW_ROW_WRAPREV_BASELINE_FLIP=0` 回旧贴起点臂，default-on）。
static ROW_WRAPREV_BASELINE_FLIP: std::sync::LazyLock<bool> =
    std::sync::LazyLock::new(|| std::env::var("ZW_ROW_WRAPREV_BASELINE_FLIP").as_deref() != Ok("0"));

/// 刀 k38454（css-align-3 §9.2 × css-flexbox-1 §8.5 列域横排项）：htb column
/// 容器横排项无交叉轴（x）内容基线——合成基线 = margin-box 交叉起点（深度 =
/// css-direction 原始起点侧 margin），组锚贴线 FlexStart 位形侧（is_wrap_reverse
/// ^ cross_axis_should_reverse 同款 XOR；kill-switch
/// `ZW_COLUMN_HBASELINE_SYNTH=0` 回旧 start/翻转回退臂，default-on）。
static COLUMN_HBASELINE_SYNTH: std::sync::LazyLock<bool> =
    std::sync::LazyLock::new(|| std::env::var("ZW_COLUMN_HBASELINE_SYNTH").as_deref() != Ok("0"));

// k38414 刀面指纹（flex-wrap: balance 线平衡通道：§9.3 平衡行数计数＋§9.7 SSE
// 最小划分）：bin 内 grep -a 可验。
#[used]
#[allow(dead_code)]
static K38414_FLEXBALANCE_FACE: [u8; 29] = *b"ZW-K38414-FLEXBALANCE-FACE-01";

// k38453 刀面指纹（行向 wrap-reverse 基线组贴交叉端翻转：§2 cross-start/end
// 交换×§8.5 组锚，组贡献 max 镜像）：bin 内 grep -a 可验。
#[used]
#[allow(dead_code)]
static K38453_ROWWRAPREV_FACE: [u8; 28] = *b"ZW-K38453-ROWWRAPREV-FACE-01";

// k38454 刀面指纹（列域横排项合成基线组：§9.2 合成基线×§8.5 组锚 FlexStart
// 位形侧锚定）：bin 内 grep -a 可验。
#[used]
#[allow(dead_code)]
static K38454_COLHBASE_FACE: [u8; 26] = *b"ZW-K38454-COLHBASE-FACE-01";

// k383⑰ 刀面指纹（flex 容器首基线：§8.5 反向视觉首选择＋内容合成＋去双计）：
// bin 内 grep -a 可验。
#[used]
#[allow(dead_code)]
static K38317_FLEXBASELINE_FACE: [u8; 29] = *b"ZW-K38317-FLEXBASELINE-ARM-01";

// k383⑱ 刀面指纹（flex last 基线通道：css-align-3 §4.2 last-baseline 共享参
// 与＋§8.5 last 导出＋wrap-reverse 视觉序行选择）：bin 内 grep -a 可验。
#[used]
#[allow(dead_code)]
static K38318_LASTBASELINE_FACE: [u8; 29] = *b"ZW-K38318-LASTBASELINE-ARM-01";

// k383㉔ 刀面指纹（R6924 列域 x 基线通道：css-align-3 §9.2 竖排项列域基线共享
// ＋facing 锚＋engine x 导出）：bin 内 grep -a 可验。
#[used]
#[allow(dead_code)]
static K38324_COLBASELINE_FACE: [u8; 29] = *b"ZW-K38324-COLBASELINE-FACE-01";

/// The intermediate results of a flexbox calculation for a single item
struct FlexItem {
    /// The identifier for the associated node
    node: NodeId,

    /// The order of the node relative to it's siblings
    order: u32,

    /// The base size of this item
    size: Size<Option<f32>>,
    /// The minimum allowable size of this item
    min_size: Size<Option<f32>>,
    /// The maximum allowable size of this item
    max_size: Size<Option<f32>>,
    /// The cross-alignment of this item
    align_self: AlignSelf,

    /// The overflow style of the item
    overflow: Point<Overflow>,
    /// The width of the scrollbars (if it has any)
    scrollbar_width: f32,
    /// The flex shrink style of the item
    flex_shrink: f32,
    /// The flex grow style of the item
    flex_grow: f32,

    /// The minimum size of the item. This differs from min_size above because it also
    /// takes into account content based automatic minimum sizes
    resolved_minimum_main_size: f32,

    /// The final offset of this item
    inset: Rect<Option<f32>>,
    /// The margin of this item
    margin: Rect<f32>,
    /// Whether each margin is an auto margin or not
    margin_is_auto: Rect<bool>,
    /// The padding of this item
    padding: Rect<f32>,
    /// The border of this item
    border: Rect<f32>,

    /// The default size of this item
    flex_basis: f32,
    /// The default size of this item, minus padding and border
    inner_flex_basis: f32,
    /// The amount by which this item has deviated from its target size
    violation: f32,
    /// Is the size of this item locked
    frozen: bool,

    /// Either the max- or min- content flex fraction
    /// See https://www.w3.org/TR/css-flexbox-1/#intrinsic-main-sizes
    content_flex_fraction: f32,

    /// The proposed inner size of this item
    hypothetical_inner_size: Size<f32>,
    /// The proposed outer size of this item
    hypothetical_outer_size: Size<f32>,
    /// The size that this item wants to be
    target_size: Size<f32>,
    /// The size that this item wants to be, plus any padding and border
    outer_target_size: Size<f32>,

    /// The position of the bottom edge of this item
    baseline: f32,

    /// The position of this item's **last** baseline (css-align-3 §4.2),
    /// in the same cross-start-relative coordinates as [`FlexItem::baseline`].
    /// Populated for every item in the final pass so the §8.5 container
    /// last-baseline export can use the visual-end fallback item's value.
    last_baseline: f32,

    /// 刀 k383㉔（css-writing-modes-3 §2 基线轴随书写模式 × css-align-3 §9.2）：
    /// 列域交叉轴（x）基线参与项的物理朝向——`Some(true)` = facing end（物理右），
    /// `Some(false)` = facing start（物理左），`None` = 非列域参与项（回退路由）。
    /// 朝向 = 书写模式 × first/last 关键字（v-rl first→end、v-rl last→start、
    /// v-lr first→start、v-lr last→end），相位无关；收集期降级时清回 `None`。
    column_baseline_face: Option<bool>,

    /// 刀 k383㉔：基线收集期预演实测的 **物理**交叉宽（border-box）——竖排叶
    /// 测量通道返回转置尺寸（size.height 槽 = Σ列宽 n×lh＝物理内容宽真值，
    /// size.width 槽 = 行进残值），收集期加物理 x 向 inset 合成。锚相位 outer
    /// 据此取——target/假想尺寸在非 stretch 项上仍携带收集期前的行进残值口径
    ///（001 END 锚 94−30=64 → B=136 应 150 实证）。0 = 未预演（回退
    /// outer_target_size）。
    column_measured_cross: f32,

    /// 刀 k383㉗（css-align-3 §4.2 baseline-position flavor）：本项的基线消费
    /// flavor 是否 last——显式 `align-self` 取自身关键字，否则继承容器 flavor
    /// 旗（R6922 zone 归一后关键字恒 Baseline，flavor 由容器旗承载）。
    baseline_last_flavor: bool,

    /// A temporary value for the main offset
    ///
    /// Offset is the relative position from the item's natural flow position based on
    /// relative position values, alignment, and justification. Does not include margin/padding/border.
    offset_main: f32,
    /// A temporary value for the cross offset
    ///
    /// Offset is the relative position from the item's natural flow position based on
    /// relative position values, alignment, and justification. Does not include margin/padding/border.
    offset_cross: f32,
}

impl FlexItem {
    /// Returns true if the item is a <https://www.w3.org/TR/css-overflow-3/#scroll-container>
    fn is_scroll_container(&self) -> bool {
        self.overflow.x.is_scroll_container() | self.overflow.y.is_scroll_container()
    }
}

/// A line of [`FlexItem`] used for intermediate computation
struct FlexLine<'a> {
    /// The slice of items to iterate over during computation of this line
    items: &'a mut [FlexItem],
    /// The dimensions of the cross-axis
    cross_size: f32,
    /// The relative offset of the cross-axis
    offset_cross: f32,
}

/// Values that can be cached during the flexbox algorithm
struct AlgoConstants {
    /// The direction of the current segment being laid out
    dir: FlexDirection,
    /// The layout direction of the current segment being laid out
    layout_direction: Direction,
    /// k341（css-writing-modes-3）：容器是否处于垂直书写模式
    /// （taffy 无 writing_mode 槽位，块方向未编码）
    vertical_writing_mode: bool,
    /// 刀 k38455（css-writing-modes-3 §2）：垂直模式块方向位——v-rl 块流右→
    /// 左（true）、v-lr 左→右（false）；htb 无意义（false）。合成基线组锚的
    /// 逻辑 cross start 物理侧折算消费。
    vertical_writing_mode_rl: bool,
    /// 刀 k38456（css-writing-modes-3 §2 × R6922）：taffy Row 帧 CSS column
    /// 竖排**正交根**且行内基向自底向上（rtl ⊕ sideways-lr）——基线组锚贴缘
    /// 选择随 effective wrap-reverse 翻转；与 engine.rs k38446 输出侧行内轴
    /// 镜像臂同域同谓词（非正交根竖排容器无镜像配对，不翻转）。
    column_baseline_inline_up: bool,
    /// Is this segment a row
    is_row: bool,
    /// Is this segment a column
    is_column: bool,
    /// Is wrapping enabled (in either direction)
    is_wrap: bool,
    /// Is the wrap direction inverted
    is_wrap_reverse: bool,
    /// 刀 k38414（css-flexbox-2 §5.2）：`balance` 修饰位（§9.3/§9.7 线平衡，
    /// 仅多行容器消费；含 kill-switch 与离场门）
    flex_wrap_balance: bool,
    /// 刀 k38414（css-flexbox-2 §6.1）：flex-line-count（≥1，initial 1）
    flex_line_count: u32,

    /// The item's min_size style
    min_size: Size<Option<f32>>,
    /// The item's max_size style
    max_size: Size<Option<f32>>,
    /// The margin of this section
    margin: Rect<f32>,
    /// The border of this section
    border: Rect<f32>,
    /// The space between the content box and the border box.
    /// This consists of padding + border + scrollbar_gutter.
    content_box_inset: Rect<f32>,
    /// The size reserved for scrollbar gutters in each axis
    scrollbar_gutter: Point<f32>,
    /// The gap of this section
    gap: Size<f32>,
    /// The align_items property of this node
    align_items: AlignItems,
    /// 刀 k383㉗（css-align-3 §4.2 baseline-position flavor）：容器级
    /// `last baseline` flavor（R6922 zone 归一后关键字形态不变，本旗保真）；
    /// 未显式设 align-self 的项按此入 last 基线组。
    align_items_baseline_last: bool,
    /// The align_content property of this node
    align_content: AlignContent,
    /// The justify_content property of this node
    justify_content: Option<JustifyContent>,

    /// The border-box size of the node being laid out (if known)
    node_outer_size: Size<Option<f32>>,
    /// The content-box size of the node being laid out (if known)
    node_inner_size: Size<Option<f32>>,

    /// The size of the virtual container containing the flex items.
    container_size: Size<f32>,
    /// The size of the internal container
    inner_container_size: Size<f32>,
}

/// Computes the layout of a box according to the flexbox algorithm
pub fn compute_flexbox_layout(
    tree: &mut impl LayoutFlexboxContainer,
    node: NodeId,
    inputs: LayoutInput,
) -> LayoutOutput {
    let LayoutInput {
        known_dimensions,
        parent_size,
        run_mode,
        ..
    } = inputs;
    let style = tree.get_flexbox_container_style(node);

    // Pull these out earlier to avoid borrowing issues
    let aspect_ratio = style.aspect_ratio();
    let padding = style
        .padding()
        .resolve_or_zero(parent_size.width, |val, basis| tree.calc(val, basis));
    let border = style
        .border()
        .resolve_or_zero(parent_size.width, |val, basis| tree.calc(val, basis));
    let padding_border_sum = padding.sum_axes() + border.sum_axes();
    let box_sizing_adjustment = if style.box_sizing() == BoxSizing::ContentBox {
        padding_border_sum
    } else {
        Size::ZERO
    };

    let min_size = style
        .min_size()
        .maybe_resolve(parent_size, |val, basis| tree.calc(val, basis))
        .maybe_apply_aspect_ratio(aspect_ratio)
        .maybe_add(box_sizing_adjustment);
    let max_size = style
        .max_size()
        .maybe_resolve(parent_size, |val, basis| tree.calc(val, basis))
        .maybe_apply_aspect_ratio(aspect_ratio)
        .maybe_add(box_sizing_adjustment);
    let clamped_style_size = if inputs.sizing_mode == SizingMode::InherentSize {
        let mut size = style
            .size()
            .maybe_resolve(parent_size, |val, basis| tree.calc(val, basis))
            .maybe_apply_aspect_ratio(aspect_ratio)
            .maybe_add(box_sizing_adjustment)
            .maybe_clamp(min_size, max_size);
        // ZW R5331（css-flexbox-1 §9.9.1）：内在贡献探针——被测 item 的 specified main
        // size 不注入测量结果。容器内在主尺寸 = Σ item hypothetical main size，specified
        // size 只能经 automatic minimum（min(specified, content)，§4.5）进入，不得经
        // InherentSize 的 style 覆盖直接顶替 content 贡献（flex-minimum-height-flex-items-
        // 029：column + `flex:1 0 0px` + height:500px item，auto 高容器应 100 实渲 500）。
        // cross 轴不动（wrap 分栏宽度解析依赖）。
        if inputs.flex_intrinsic_main_probe {
            size.set_main(style.flex_direction(), None);
        }
        size
    } else {
        Size::NONE
    };

    // If both min and max in a given axis are set and max <= min then this determines the size in that axis
    let min_max_definite_size = min_size.zip_map(max_size, |min, max| match (min, max) {
        (Some(min), Some(max)) if max <= min => Some(min),
        _ => None,
    });

    // The size of the container should be floored by the padding and border
    let styled_based_known_dimensions = known_dimensions.or(min_max_definite_size
        .or(clamped_style_size)
        .maybe_max(padding_border_sum));

    // Short-circuit layout if the container's size is fully determined by the container's size and the run mode
    // is ComputeSize (and thus the container's size is all that we're interested in)
    if run_mode == RunMode::ComputeSize {
        if let Size {
            width: Some(width),
            height: Some(height),
        } = styled_based_known_dimensions
        {
            return LayoutOutput::from_outer_size(Size { width, height });
        }

        // We can also short-circuit if the width is known and only the width has been requested.
        if inputs.axis == RequestedAxis::Horizontal {
            if let Some(width) = styled_based_known_dimensions.width {
                return LayoutOutput::from_outer_size(Size { width, height: 0.0 });
            }
        }
    }

    // Short-circuit layout if the container's size is fully determined by the container's size and the run mode
    // is ComputeSize (and thus the container's size is all that we're interested in)
    if run_mode == RunMode::ComputeSize {
        if let Size {
            width: Some(width),
            height: Some(height),
        } = styled_based_known_dimensions
        {
            return LayoutOutput::from_outer_size(Size { width, height });
        }
    }

    debug_log!("FLEX:", dbg:style.flex_direction());
    drop(style);

    compute_preliminary(
        tree,
        node,
        LayoutInput {
            known_dimensions: styled_based_known_dimensions,
            ..inputs
        },
    )
}

/// Compute a preliminary size for an item
fn compute_preliminary(tree: &mut impl LayoutFlexboxContainer, node: NodeId, inputs: LayoutInput) -> LayoutOutput {
    let LayoutInput {
        known_dimensions,
        parent_size,
        available_space,
        run_mode,
        ..
    } = inputs;

    // Define some general constants we will need for the remainder of the algorithm.
    let mut constants = compute_constants(
        tree,
        tree.get_flexbox_container_style(node),
        known_dimensions,
        parent_size,
    );

    // 9. Flex Layout Algorithm

    // 9.1. Initial Setup

    // 1. Generate anonymous flex items as described in §4 Flex Items.
    debug_log!("generate_anonymous_flex_items");
    let mut flex_items = generate_anonymous_flex_items(tree, node, &constants);

    // 9.2. Line Length Determination

    // 2. Determine the available main and cross space for the flex items
    debug_log!("determine_available_space");
    let available_space = determine_available_space(known_dimensions, available_space, &constants);

    // 3. Determine the flex base size and hypothetical main size of each item.
    debug_log!("determine_flex_base_size");
    determine_flex_base_size(tree, &constants, available_space, &mut flex_items);

    #[cfg(feature = "debug")]
    for item in flex_items.iter() {
        debug_log!("item.flex_basis", item.flex_basis);
        debug_log!("item.inner_flex_basis", item.inner_flex_basis);
        debug_log!("item.hypothetical_outer_size", dbg:item.hypothetical_outer_size);
        debug_log!("item.hypothetical_inner_size", dbg:item.hypothetical_inner_size);
        debug_log!("item.resolved_minimum_main_size", dbg:item.resolved_minimum_main_size);
    }

    // 4. Determine the main size of the flex container
    // This has already been done as part of compute_constants. The inner size is exposed as constants.node_inner_size.

    // 9.3. Main Size Determination

    // 5. Collect flex items into flex lines.
    debug_log!("collect_flex_lines");
    let mut flex_lines = collect_flex_lines(&constants, available_space, &mut flex_items);

    // If container size is undefined, determine the container's main size
    // and then re-resolve gaps based on newly determined size
    debug_log!("determine_container_main_size");
    if let Some(inner_main_size) = constants.node_inner_size.main(constants.dir) {
        let outer_main_size = inner_main_size + constants.content_box_inset.main_axis_sum(constants.dir);
        constants.inner_container_size.set_main(constants.dir, inner_main_size);
        constants.container_size.set_main(constants.dir, outer_main_size);
    } else {
        // Sets constants.container_size and constants.outer_container_size
        determine_container_main_size(tree, available_space, &mut flex_lines, &mut constants);
        constants
            .node_inner_size
            .set_main(constants.dir, Some(constants.inner_container_size.main(constants.dir)));
        constants
            .node_outer_size
            .set_main(constants.dir, Some(constants.container_size.main(constants.dir)));

        debug_log!("constants.node_outer_size", dbg:constants.node_outer_size);
        debug_log!("constants.node_inner_size", dbg:constants.node_inner_size);

        // Re-resolve percentage gaps
        let style = tree.get_flexbox_container_style(node);
        let inner_container_size = constants.inner_container_size.main(constants.dir);
        let new_gap = style
            .gap()
            .main(constants.dir)
            .maybe_resolve(inner_container_size, |val, basis| tree.calc(val, basis))
            .unwrap_or(0.0);
        constants.gap.set_main(constants.dir, new_gap);
    }

    // 6. Resolve the flexible lengths of all the flex items to find their used main size.
    debug_log!("resolve_flexible_lengths");
    for line in &mut flex_lines {
        resolve_flexible_lengths(line, &constants);
    }

    // 9.4. Cross Size Determination

    // 7. Determine the hypothetical cross size of each item.
    debug_log!("determine_hypothetical_cross_size");
    for line in &mut flex_lines {
        determine_hypothetical_cross_size(tree, line, &constants, available_space);
    }

    // Calculate child baselines. This function is internally smart and only computes child baselines
    // if they are necessary.
    debug_log!("calculate_children_base_lines");
    calculate_children_base_lines(tree, known_dimensions, available_space, &mut flex_lines, &constants);

    // 8. Calculate the cross size of each flex line.
    debug_log!("calculate_cross_size");
    calculate_cross_size(&mut flex_lines, known_dimensions, &constants);

    // 9. Handle 'align-content: stretch'.
    debug_log!("handle_align_content_stretch");
    handle_align_content_stretch(&mut flex_lines, known_dimensions, &constants);

    // 10. Collapse visibility:collapse items. If any flex items have visibility: collapse,
    //     note the cross size of the line they’re in as the item’s strut size, and restart
    //     layout from the beginning.
    //
    //     In this second layout round, when collecting items into lines, treat the collapsed
    //     items as having zero main size. For the rest of the algorithm following that step,
    //     ignore the collapsed items entirely (as if they were display:none) except that after
    //     calculating the cross size of the lines, if any line’s cross size is less than the
    //     largest strut size among all the collapsed items in the line, set its cross size to
    //     that strut size.
    //
    //     Skip this step in the second layout round.

    // TODO implement once (if ever) we support visibility:collapse

    // 11. Determine the used cross size of each flex item.
    debug_log!("determine_used_cross_size");
    determine_used_cross_size(tree, &mut flex_lines, &constants);

    // 9.5. Main-Axis Alignment

    // 12. Distribute any remaining free space.
    debug_log!("distribute_remaining_free_space");
    distribute_remaining_free_space(&mut flex_lines, &constants);

    // 9.6. Cross-Axis Alignment

    // 13. Resolve cross-axis auto margins (also includes 14).
    debug_log!("resolve_cross_axis_auto_margins");
    resolve_cross_axis_auto_margins(&mut flex_lines, &constants);

    // 15. Determine the flex container’s used cross size.
    debug_log!("determine_container_cross_size");
    let total_line_cross_size = determine_container_cross_size(&flex_lines, known_dimensions, &mut constants);

    // We have the container size.
    // If our caller does not care about performing layout we are done now.
    if run_mode == RunMode::ComputeSize {
        return LayoutOutput::from_outer_size(constants.container_size);
    }

    // 16. Align all flex lines per align-content.
    debug_log!("align_flex_lines_per_align_content");
    align_flex_lines_per_align_content(&mut flex_lines, &constants, total_line_cross_size);

    // Do a final layout pass and gather the resulting layouts
    debug_log!("final_layout_pass");
    let inflow_content_size = final_layout_pass(tree, &mut flex_lines, &constants);

    // Before returning we perform absolute layout on all absolutely positioned children
    debug_log!("perform_absolute_layout_on_absolute_children");
    let absolute_content_size = perform_absolute_layout_on_absolute_children(tree, node, &constants);

    debug_log!("hidden_layout");
    let len = tree.child_count(node);
    for order in 0..len {
        let child = tree.get_child_id(node, order);
        if tree.get_flexbox_child_style(child).box_generation_mode() == BoxGenerationMode::None {
            tree.set_unrounded_layout(child, &Layout::with_order(order as u32));
            tree.perform_child_layout(
                child,
                Size::NONE,
                Size::NONE,
                Size::MAX_CONTENT,
                SizingMode::InherentSize,
                Line::FALSE,
            );
        }
    }

    // 8.5. Flex Container Baselines: calculate the flex container's first baseline
    // See https://www.w3.org/TR/css-flexbox-1/#flex-baselines
    // 刀 k383⑰（选择）：§8.5 有基线共享项时取首个共享项（closest-to-main-start，
    // column 不再恒短路取 items[0]）；无共享项回退视觉轴起点侧——row/column＝
    // 首项、row-reverse/column-reverse＝末项（flex-align-baseline-flex-001 s3/s7
    // 浏览器实证：row-reverse 取左端末 DOM 项、column-reverse 取顶端末 DOM 项）。
    // 刀 k383⑰（去双计）：child.baseline 在 final pass 已合成 border-box 绝对
    // 基线（含 inset/offset/margin，见 calculate_flex_item），旧 offset_vertical
    // 再叠加＝offset 双计（多共享项线实证 65 vs 55）。
    // 刀 k383⑱（css-align-3 §4.2）：①行选择按视觉序——wrap-reverse 交叉序翻转，
    // 视觉首行＝末索引行、视觉末行＝首索引行（flex-align-baseline-flex-001
    // s17/s21 期望值勘形：旧码恒取索引 0 行在 wrap-reverse 下取到视觉底行）；
    // ②新增 last 基线导出＝视觉末行 last 共享项，无共享项回退视觉轴终点侧项
    // （row/column＝末项、row-reverse/column-reverse＝首项，同页 12 形期望值
    // 勘形），值取该项 final pass 绝对 last 基线（child.last_baseline）。
    let (first_vertical_baseline, last_vertical_baseline) = if flex_lines.is_empty() {
        (None, None)
    } else {
        let (first_idx, last_idx) = if constants.is_wrap_reverse {
            (flex_lines.len() - 1, 0)
        } else {
            (0, flex_lines.len() - 1)
        };
        let first_items = &*flex_lines[first_idx].items;
        let last_items = &*flex_lines[last_idx].items;
        // 刀 k383⑳b（§8.5 步骤 2）：首基线导出在无 first 共享项时取
        // startmost 行 **last 共享组**的共享基线（同组各项基线对齐后绝对位置
        // 相同，取任一成员 final pass 绝对 last 基线）；last 导出对称——无
        // last 共享项时取 endmost 行 **first 共享组**的共享基线
        // （css-flexbox-1 §8.5 first/last main-axis baseline set 步骤 1/2，
        // flex-align-baseline-flex-003 t2/t4/t5/t7：旧码跳过步骤 2 直落步骤
        // 3/4 回退，读到非参与项基线＝10/60/80/120 vs 期望 40/50/110/110）。
        // 步骤 3/4 回退不变：轴起点/终点侧项的 final pass 绝对基线。
        let first_export = first_items
            .iter()
            .find(|item| item.align_self.keyword == AlignItemsKeyword::Baseline)
            .map(|child| child.baseline)
            .or_else(|| {
                first_items
                    .iter()
                    .find(|item| item.align_self.keyword == AlignItemsKeyword::LastBaseline)
                    .map(|child| child.last_baseline)
            })
            .or_else(|| {
                let item = if constants.dir.is_reverse() {
                    first_items.last()
                } else {
                    first_items.first()
                };
                item.map(|child| child.baseline)
            });
        let last_export = last_items
            .iter()
            .find(|item| item.align_self.keyword == AlignItemsKeyword::LastBaseline)
            .map(|child| child.last_baseline)
            .or_else(|| {
                last_items
                    .iter()
                    .find(|item| item.align_self.keyword == AlignItemsKeyword::Baseline)
                    .map(|child| child.baseline)
            })
            .or_else(|| {
                let item = if constants.dir.is_reverse() {
                    last_items.first()
                } else {
                    last_items.last()
                };
                item.map(|child| child.last_baseline)
            });
        (first_export, last_export)
    };

    // 刀 k383㉒ R6923 修订（css-flexbox-1 §8.5 flex container baselines 出口钳制）：
    // 容器导出基线超出自身 border box 即钳到 border 底缘。R6923 空叶底缘基线
    // 贯通 block 链后，overflow 容器内空叶块子（flex-baseline-overflow-hidden
    // 判例：40px 盒内 100px 空叶块子，导出基线=100 穿出盒外）从 None（下游
    // 合成 border 底缘=恰同钳制值，gen21 6P/0F）变 Some(超界)（gen22 未钳
    // 3P/3F recon 实证）；盒内真基线（overflow-001 inner 45/盒深 110）不触
    // 钳，csswg-drafts#7660 真基线参与保留。仅钳底缘方向；负基线下缘钳制无
    // corpus 驱动不扩（FIXME: css-flexbox-1 §8.5 双缘钳制）。
    let clamp_export_baseline = |b: Option<f32>| -> Option<f32> { b.map(|v| v.min(constants.container_size.height)) };
    let first_vertical_baseline = clamp_export_baseline(first_vertical_baseline);
    let last_vertical_baseline = clamp_export_baseline(last_vertical_baseline);

    let mut layout_output = LayoutOutput::from_sizes_and_baselines(
        constants.container_size,
        inflow_content_size.f32_max(absolute_content_size),
        Point {
            x: None,
            y: first_vertical_baseline,
        },
    );
    layout_output.last_baselines = Point {
        x: None,
        y: last_vertical_baseline,
    };
    layout_output
}

/// Compute constants that can be reused during the flexbox algorithm.
#[inline]
fn compute_constants(
    tree: &impl LayoutFlexboxContainer,
    style: impl FlexboxContainerStyle,
    known_dimensions: Size<Option<f32>>,
    parent_size: Size<Option<f32>>,
) -> AlgoConstants {
    let dir = style.flex_direction();
    let is_row = dir.is_row();
    let is_column = dir.is_column();
    let is_wrap = matches!(style.flex_wrap(), FlexWrap::Wrap | FlexWrap::WrapReverse);
    let is_wrap_reverse = style.flex_wrap() == FlexWrap::WrapReverse;
    // 刀 k38414：balance 门（converter 已按 nowrap/legacy box 离场；此处挂
    // kill-switch 与多行语义，nowrap 容器自然不消费）
    let flex_wrap_balance = style.flex_wrap_balance() && *FLEX_WRAP_BALANCE;
    let flex_line_count = style.flex_line_count().max(1);

    let aspect_ratio = style.aspect_ratio();
    let margin = style
        .margin()
        .resolve_or_zero(parent_size.width, |val, basis| tree.calc(val, basis));
    let padding = style
        .padding()
        .resolve_or_zero(parent_size.width, |val, basis| tree.calc(val, basis));
    let border = style
        .border()
        .resolve_or_zero(parent_size.width, |val, basis| tree.calc(val, basis));
    let padding_border_sum = padding.sum_axes() + border.sum_axes();
    let box_sizing_adjustment = if style.box_sizing() == BoxSizing::ContentBox {
        padding_border_sum
    } else {
        Size::ZERO
    };

    let align_items = style.align_items().unwrap_or(AlignItems::STRETCH);
    let align_items_baseline_last = style.zone_align_baseline_last();
    let align_content = style.align_content().unwrap_or(AlignContent::STRETCH);
    let justify_content = style.justify_content();
    let layout_direction = style.direction();
    let vertical_writing_mode = style.vertical_writing_mode();
    let vertical_writing_mode_rl = vertical_writing_mode && style.vertical_writing_mode_rl();
    // 刀 k38456：组锚翻转 scope 折算——vertical（任一写向）× 行内基向自底向
    // 上（rtl ⊕ sideways-lr）× R6922 正交根（k38446 输出侧镜像配对域）。
    let column_baseline_inline_up =
        style.vertical_writing_mode() && style.vertical_inline_up() && style.orthogonal_flex_root();

    // Scrollbar gutters are reserved when the `overflow` property is set to `Overflow::Scroll`.
    // However, the axis are switched (transposed) because a node that scrolls vertically needs
    // *horizontal* space to be reserved for a scrollbar
    let scrollbar_gutter = style.overflow().transpose().map(|overflow| match overflow {
        Overflow::Scroll => style.scrollbar_width(),
        _ => 0.0,
    });
    let mut content_box_inset = padding + border;
    content_box_inset.bottom += scrollbar_gutter.y;

    match layout_direction {
        Direction::Ltr => content_box_inset.right += scrollbar_gutter.x,
        Direction::Rtl => content_box_inset.left += scrollbar_gutter.x,
    };

    let node_outer_size = known_dimensions;
    let node_inner_size = node_outer_size.maybe_sub(content_box_inset.sum_axes());
    let gap = style
        .gap()
        .resolve_or_zero(node_inner_size.or(Size::zero()), |val, basis| tree.calc(val, basis));

    let container_size = Size::zero();
    let inner_container_size = Size::zero();

    AlgoConstants {
        dir,
        layout_direction,
        vertical_writing_mode,
        vertical_writing_mode_rl,
        column_baseline_inline_up,
        is_row,
        is_column,
        is_wrap,
        is_wrap_reverse,
        flex_wrap_balance,
        flex_line_count,
        min_size: style
            .min_size()
            .maybe_resolve(parent_size, |val, basis| tree.calc(val, basis))
            .maybe_apply_aspect_ratio(aspect_ratio)
            .maybe_add(box_sizing_adjustment),
        max_size: style
            .max_size()
            .maybe_resolve(parent_size, |val, basis| tree.calc(val, basis))
            .maybe_apply_aspect_ratio(aspect_ratio)
            .maybe_add(box_sizing_adjustment),
        margin,
        border,
        gap,
        content_box_inset,
        scrollbar_gutter,
        align_items,
        align_items_baseline_last,
        align_content,
        justify_content,
        node_outer_size,
        node_inner_size,
        container_size,
        inner_container_size,
    }
}

/// Generate anonymous flex items.
///
/// # [9.1. Initial Setup](https://www.w3.org/TR/css-flexbox-1/#box-manip)
///
/// - [**Generate anonymous flex items**](https://www.w3.org/TR/css-flexbox-1/#algo-anon-box) as described in [§4 Flex Items](https://www.w3.org/TR/css-flexbox-1/#flex-items).
#[inline]
fn generate_anonymous_flex_items(
    tree: &impl LayoutFlexboxContainer,
    node: NodeId,
    constants: &AlgoConstants,
) -> Vec<FlexItem> {
    tree.child_ids(node)
        .enumerate()
        .map(|(index, child)| (index, child, tree.get_flexbox_child_style(child)))
        .filter(|(_, _, style)| style.position() != Position::Absolute)
        .filter(|(_, _, style)| style.box_generation_mode() != BoxGenerationMode::None)
        .map(|(index, child, child_style)| {
            let aspect_ratio = child_style.aspect_ratio();
            let padding = child_style
                .padding()
                .resolve_or_zero(constants.node_inner_size.width, |val, basis| tree.calc(val, basis));
            let border = child_style
                .border()
                .resolve_or_zero(constants.node_inner_size.width, |val, basis| tree.calc(val, basis));
            let pb_sum = (padding + border).sum_axes();
            let box_sizing_adjustment = if child_style.box_sizing() == BoxSizing::ContentBox {
                pb_sum
            } else {
                Size::ZERO
            };
            let item_align_self = {
                // 刀 k383⑱（css-align-3 §4.2 参与域界定）：last baseline 共享
                // 仅行向容器参与；列域非适用面（⑰ 转置容器/交叉轴 indefinite/
                // RTL/横排项）回 R5154 时代 stretch 代理语义（列域
                // flex-align-baseline-004 等 gen17 恒等；行向容器不受影响，
                // 走独立 baseline-sharing groups 全组模型）。
                // 刀 k383㉔（css-align-3 §9.2 列域交叉轴基线）：htb 列容器 +
                // 竖排项适用面解除代理，交 calculate_children_base_lines 列分
                // 支全组模型（facing 锚，见 column_face_eligible）。
                let align_self = child_style.align_self().unwrap_or(constants.align_items);
                let eligible = column_face_eligible(constants, &child_style);
                if !constants.is_row && align_self.keyword == AlignItemsKeyword::LastBaseline && !eligible {
                    AlignSelf::STRETCH
                } else {
                    align_self
                }
            };
            // k38447：min/max 比传送只落本轴 CSS auto 的轴，直接同轴值恒优先
            //（cand.1067 maybe_apply_aspect_ratio_for_constraints 注记）。交叉轴若
            // 将由 §9.4 拉伸落定（stretchy + 交叉 CSS auto + 容器交叉 definite +
            // 单行 nowrap，与 tree.rs 交付域同口径）则不吃主轴传送——img14：
            // max-width:10 传送 10 落拉伸 40 交叉被假钳 10×10。
            let size_pre_ar =
                child_style.size().maybe_resolve(constants.node_inner_size, |val, basis| tree.calc(val, basis));
            let cross_stretch_definite = item_align_self.keyword == AlignItemsKeyword::Stretch
                && !constants.is_wrap
                && if constants.is_row {
                    size_pre_ar.height.is_none() && constants.node_inner_size.height.is_some()
                } else {
                    size_pre_ar.width.is_none() && constants.node_inner_size.width.is_some()
                };
            let (transfer_into_width, transfer_into_height) = if constants.is_row {
                (size_pre_ar.width.is_none(), size_pre_ar.height.is_none() && !cross_stretch_definite)
            } else {
                (size_pre_ar.width.is_none() && !cross_stretch_definite, size_pre_ar.height.is_none())
            };
            FlexItem {
                node: child,
                order: index as u32,
                size: size_pre_ar
                    .maybe_apply_aspect_ratio(aspect_ratio)
                    .maybe_add(box_sizing_adjustment),
                min_size: child_style
                    .min_size()
                    .maybe_resolve(constants.node_inner_size, |val, basis| tree.calc(val, basis))
                    .maybe_apply_aspect_ratio_for_constraints(aspect_ratio, transfer_into_width, transfer_into_height)
                    .maybe_add(box_sizing_adjustment),
                max_size: child_style
                    .max_size()
                    .maybe_resolve(constants.node_inner_size, |val, basis| tree.calc(val, basis))
                    .maybe_apply_aspect_ratio_for_constraints(aspect_ratio, transfer_into_width, transfer_into_height)
                    .maybe_add(box_sizing_adjustment),

                inset: child_style.inset().zip_size(constants.node_inner_size, |p, s| {
                    p.maybe_resolve(s, |val, basis| tree.calc(val, basis))
                }),
                margin: child_style
                    .margin()
                    .resolve_or_zero(constants.node_inner_size.width, |val, basis| tree.calc(val, basis)),
                margin_is_auto: child_style.margin().map(LengthPercentageAuto::is_auto),
                padding: child_style
                    .padding()
                    .resolve_or_zero(constants.node_inner_size.width, |val, basis| tree.calc(val, basis)),
                border: child_style
                    .border()
                    .resolve_or_zero(constants.node_inner_size.width, |val, basis| tree.calc(val, basis)),
                align_self: item_align_self,
                // 刀 k383㉔：列域朝向旗——书写模式 × first/last 关键字在构造期
                // 定死（css-writing-modes-3 §2 基线轴随书写模式；v-rl first→end、
                // v-rl last→start、v-lr first→start、v-lr last→end）。横排项/
                // 非基线对齐项 `None`（锚分组与 align 臂各自 gate）。
                column_baseline_face: {
                    let keyword = item_align_self.keyword;
                    if child_style.vertical_writing_mode()
                        && matches!(keyword, AlignItemsKeyword::Baseline | AlignItemsKeyword::LastBaseline)
                    {
                        Some(child_style.vertical_writing_mode_rl() == (keyword == AlignItemsKeyword::Baseline))
                    } else {
                        None
                    }
                },
                column_measured_cross: 0.0,
                // 刀 k383㉗：基线消费 flavor 旗——显式 align-self 取自身关键字
                //（LastBaseline = true），否则继承容器 flavor 旗（R6922 zone 归一
                // 后继承关键字恒 Baseline，last flavor 由容器旗承载）。
                baseline_last_flavor: match child_style.align_self() {
                    Some(align) => align.keyword == AlignItemsKeyword::LastBaseline,
                    None => constants.align_items_baseline_last,
                },
                overflow: child_style.overflow(),
                scrollbar_width: child_style.scrollbar_width(),
                flex_grow: child_style.flex_grow(),
                flex_shrink: child_style.flex_shrink(),
                flex_basis: 0.0,
                inner_flex_basis: 0.0,
                violation: 0.0,
                frozen: false,

                resolved_minimum_main_size: 0.0,
                hypothetical_inner_size: Size::zero(),
                hypothetical_outer_size: Size::zero(),
                target_size: Size::zero(),
                outer_target_size: Size::zero(),
                content_flex_fraction: 0.0,

                baseline: 0.0,
                last_baseline: 0.0,

                offset_main: 0.0,
                offset_cross: 0.0,
            }
        })
        .collect()
}

/// Determine the available main and cross space for the flex items.
///
/// # [9.2. Line Length Determination](https://www.w3.org/TR/css-flexbox-1/#line-sizing)
///
/// - [**Determine the available main and cross space for the flex items**](https://www.w3.org/TR/css-flexbox-1/#algo-available).
///
/// For each dimension, if that dimension of the flex container’s content box is a definite size, use that;
/// if that dimension of the flex container is being sized under a min or max-content constraint, the available space in that dimension is that constraint;
/// otherwise, subtract the flex container’s margin, border, and padding from the space available to the flex container in that dimension and use that value.
/// **This might result in an infinite value**.
#[inline]
#[must_use]
fn determine_available_space(
    known_dimensions: Size<Option<f32>>,
    outer_available_space: Size<AvailableSpace>,
    constants: &AlgoConstants,
) -> Size<AvailableSpace> {
    // Note: min/max/preferred size styles have already been applied to known_dimensions in the `compute` function above
    let width = match known_dimensions.width {
        Some(node_width) => AvailableSpace::Definite(node_width - constants.content_box_inset.horizontal_axis_sum()),
        None => outer_available_space
            .width
            .maybe_sub(constants.margin.horizontal_axis_sum())
            .maybe_sub(constants.content_box_inset.horizontal_axis_sum()),
    };

    let height = match known_dimensions.height {
        Some(node_height) => AvailableSpace::Definite(node_height - constants.content_box_inset.vertical_axis_sum()),
        None => outer_available_space
            .height
            .maybe_sub(constants.margin.vertical_axis_sum())
            .maybe_sub(constants.content_box_inset.vertical_axis_sum()),
    };

    Size { width, height }
}

/// Determine the flex base size and hypothetical main size of each item.
///
/// # [9.2. Line Length Determination](https://www.w3.org/TR/css-flexbox-1/#line-sizing)
///
/// - [**Determine the flex base size and hypothetical main size of each item:**](https://www.w3.org/TR/css-flexbox-1/#algo-main-item)
///
///     - A. If the item has a definite used flex basis, that’s the flex base size.
///
///     - B. If the flex item has ...
///
///         - an intrinsic aspect ratio,
///         - a used flex basis of content, and
///         - a definite cross size,
///
///       then the flex base size is calculated from its inner cross size and the flex item’s intrinsic aspect ratio.
///
///     - C. If the used flex basis is content or depends on its available space, and the flex container is being sized under a min-content
///       or max-content constraint (e.g. when performing automatic table layout \[CSS21\]), size the item under that constraint.
///       The flex base size is the item’s resulting main size.
///
///     - E. Otherwise, size the item into the available space using its used flex basis in place of its main size, treating a value of content as max-content.
///       If a cross size is needed to determine the main size (e.g. when the flex item’s main size is in its block axis) and the flex item’s cross size is auto and not definite,
///       in this calculation use fit-content as the flex item’s cross size. The flex base size is the item’s resulting main size.
///
///   When determining the flex base size, the item’s min and max main sizes are ignored (no clamping occurs).
///   Furthermore, the sizing calculations that floor the content box size at zero when applying box-sizing are also ignored.
///   (For example, an item with a specified size of zero, positive padding, and box-sizing: border-box will have an outer flex base size of zero—and hence a negative inner flex base size.)
#[inline]
fn determine_flex_base_size(
    tree: &mut impl LayoutFlexboxContainer,
    constants: &AlgoConstants,
    available_space: Size<AvailableSpace>,
    flex_items: &mut [FlexItem],
) {
    let dir = constants.dir;

    for child in flex_items.iter_mut() {
        let child_style = tree.get_flexbox_child_style(child.node);

        // Parent size for child sizing
        let cross_axis_parent_size = constants.node_inner_size.cross(dir);
        let child_parent_size = Size::from_cross(dir, cross_axis_parent_size);

        // Available space for child sizing
        let cross_axis_margin_sum = constants.margin.cross_axis_sum(dir);
        let child_min_cross = child.min_size.cross(dir).maybe_add(cross_axis_margin_sum);
        let child_max_cross = child.max_size.cross(dir).maybe_add(cross_axis_margin_sum);

        // Clamp available space by min- and max- size
        let cross_axis_available_space: AvailableSpace = match available_space.cross(dir) {
            AvailableSpace::Definite(val) => AvailableSpace::Definite(
                cross_axis_parent_size
                    .unwrap_or(val)
                    .maybe_clamp(child_min_cross, child_max_cross),
            ),
            AvailableSpace::MinContent => match child_min_cross {
                Some(min) => AvailableSpace::Definite(min),
                None => AvailableSpace::MinContent,
            },
            AvailableSpace::MaxContent => match child_max_cross {
                Some(max) => AvailableSpace::Definite(max),
                None => AvailableSpace::MaxContent,
            },
        };

        // Known dimensions for child sizing
        let child_known_dimensions = {
            let mut ckd = child.size.with_main(dir, None);
            if child.align_self == AlignSelf::STRETCH
                && !child.margin_is_auto.cross_start(constants.dir)
                && !child.margin_is_auto.cross_end(constants.dir)
                && ckd.cross(dir).is_none()
            {
                ckd.set_cross(
                    dir,
                    cross_axis_available_space
                        .into_option()
                        .maybe_sub(child.margin.cross_axis_sum(dir)),
                );
            }
            ckd
        };

        let container_width = constants.node_inner_size.main(dir);
        let box_sizing_adjustment = if child_style.box_sizing() == BoxSizing::ContentBox {
            let padding = child_style
                .padding()
                .resolve_or_zero(container_width, |val, basis| tree.calc(val, basis));
            let border = child_style
                .border()
                .resolve_or_zero(container_width, |val, basis| tree.calc(val, basis));
            (padding + border).sum_axes()
        } else {
            Size::ZERO
        }
        .main(dir);
        let flex_basis = child_style
            .flex_basis()
            .maybe_resolve(container_width, |val, basis| tree.calc(val, basis))
            .maybe_add(box_sizing_adjustment);

        drop(child_style);

        child.flex_basis = 'flex_basis: {
            // A. If the item has a definite used flex basis, that’s the flex base size.

            // B. If the flex item has an intrinsic aspect ratio,
            //    a used flex basis of content, and a definite cross size,
            //    then the flex base size is calculated from its inner
            //    cross size and the flex item’s intrinsic aspect ratio.

            // Note: `child.size` has already been resolved against aspect_ratio in generate_anonymous_flex_items
            // So B will just work here by using main_size without special handling for aspect_ratio
            let main_size = child.size.main(dir);
            if let Some(flex_basis) = flex_basis.or(main_size) {
                break 'flex_basis flex_basis;
            };

            // 刀⑱（css-flexbox-1 §9.2.2.B + css-sizing-4 §aspect-ratio-size-transfers）：
            // B 步只经 generate_anonymous_flex_items 摊 **style 级** definite cross；
            // align-self stretch + 容器交叉轴 definite 的**注入**交叉尺寸（上方 ckd
            // 注入面）不入摊——main auto 的 ar item base 须自注入 inner cross 传递
            //（stretch-function-flex-container-001 item1：ar 1/2 + 交叉 stretch 100
            // → main 50；漏臂 base 落内容 0 探针实证）。taffy ratio＝width/height
            //（maybe_apply_aspect_ratio 同口径）：行向 main＝cross×ratio、列向
            // main＝cross/ratio。main pb 地板由闭包外统一 max 兜（R4998 臂同形）。
            if child.align_self == AlignSelf::STRETCH
                && !child.margin_is_auto.cross_start(constants.dir)
                && !child.margin_is_auto.cross_end(constants.dir)
                // 刀⑱ gate：容器交叉轴自身 definite（known dimension）才可传递——
                // shrink-to-fit 容器（r3794c 列向 inline-flex，宽 auto）测量期
                // Definite 可用宽是 784 伪影非 used cross，传入即膨胀 main。
                && constants.node_inner_size.cross(dir).is_some()
            {
                let injected_cross = cross_axis_available_space
                    .into_option()
                    .maybe_sub(child.margin.cross_axis_sum(dir));
                if let Some(cross_bb) = injected_cross {
                    let r = tree.get_flexbox_child_style(child.node).aspect_ratio();
                    if let Some(r) = r.filter(|r| *r > 0.0 && r.is_finite()) {
                        // k38447（css-flexbox-1 §9.2.2.B + §9.4）：传递操作数 = **假想交叉
                        // 尺寸**——注入交叉先经 item min/max cross 钳（min 胜 max；构造期
                        // min/max 已摊 style 定值并随比传送交叉分量）。image-as-flexitem
                        // -size-003 max-height:10：拉伸目标 40 钳到 10 → base 10（旧径直传
                        // 容器 40 → 40×10 假宽）。
                        let clamped_cross = cross_bb
                            .maybe_min(child.max_size.cross(dir))
                            .maybe_max(child.min_size.cross(dir));
                        let pb_cross = child.padding.cross_axis_sum(dir) + child.border.cross_axis_sum(dir);
                        let inner_cross = (clamped_cross - pb_cross).max(0.0);
                        let transferred = if constants.is_row { inner_cross * r } else { inner_cross / r };
                        break 'flex_basis transferred;
                    }
                }
            }

            // C. If the used flex basis is content or depends on its available space,
            //    and the flex container is being sized under a min-content or max-content
            //    constraint (e.g. when performing automatic table layout [CSS21]),
            //    size the item under that constraint. The flex base size is the item’s
            //    resulting main size.

            // This is covered by the implementation of E below, which passes the available_space constraint
            // through to the child size computation. It may need a separate implementation if/when D is implemented.

            // D. Otherwise, if the used flex basis is content or depends on its
            //    available space, the available main size is infinite, and the flex item’s
            //    inline axis is parallel to the main axis, lay the item out using the rules
            //    for a box in an orthogonal flow [CSS3-WRITING-MODES]. The flex base size
            //    is the item’s max-content main size.

            // TODO if/when vertical writing modes are supported

            // E. Otherwise, size the item into the available space using its used flex basis
            //    in place of its main size, treating a value of content as max-content.
            //    If a cross size is needed to determine the main size (e.g. when the
            //    flex item’s main size is in its block axis) and the flex item’s cross size
            //    is auto and not definite, in this calculation use fit-content as the
            //    flex item’s cross size. The flex base size is the item’s resulting main size.

            let child_available_space = Size::MAX_CONTENT
                .with_main(
                    dir,
                    // Map AvailableSpace::Definite to AvailableSpace::MaxContent
                    if available_space.main(dir) == AvailableSpace::MinContent {
                        AvailableSpace::MinContent
                    } else {
                        AvailableSpace::MaxContent
                    },
                )
                .with_cross(dir, cross_axis_available_space);

            debug_log!("COMPUTE CHILD BASE SIZE:");
            // ZW R4998（css-flexbox §9.2.3.E + css-sizing-4 §4.1）：main 在块轴（column）的
            // aspect-ratio item，content-based base 须经 fit-content cross × ratio 传递——
            // 直接量内容 main 会得子内容块高（flex-aspect-ratio-037：column + ar 1/1 +
            // 子 w:100 → base 0，chromium 100 = inline max-content 100 × ratio）。行轴主轴
            // （row）base = inline max-content 本身，不适用本传递。仅 cross auto（definite
            // cross 已在 B 步经 generate_anonymous_flex_items 的 ratio 应用处理）。
            let item_ar = tree.get_flexbox_child_style(child.node).aspect_ratio();
            if !constants.is_row && item_ar.is_some_and(|r| r > 0.0 && r.is_finite()) && child.size.cross(dir).is_none()
            {
                // R5063（css-flexbox-1 §9.2）：base 求解须忽略 item 的 min/max main size
                //——min_height 经 maybe_apply_aspect_ratio 摊到 min_width 的传递钳不得经
                // cross 测量回流（flex-aspect-ratio-038：min-height:100px + ar 1/1 + 子
                // w:1px，cross max-content 应测 1 非 min 摊入的 100）。
                let cross_max_content = tree.measure_child_base_size(
                    child.node,
                    Size::NONE,
                    child_parent_size,
                    Size::MAX_CONTENT,
                    SizingMode::ContentSize,
                    dir.cross_axis(),
                    Line::FALSE,
                );
                let pb_cross = child.padding.cross_axis_sum(dir) + child.border.cross_axis_sum(dir);
                let cross_fit = match cross_axis_available_space {
                    AvailableSpace::Definite(av) => cross_max_content.min(av),
                    _ => cross_max_content,
                };
                let inner_cross = (cross_fit - pb_cross).max(0.0);
                break 'flex_basis inner_cross * item_ar.unwrap();
            }
            // R5063（css-flexbox-1 §9.2）：同上——content-based main 测量亦不得被 item
            // 自身 min/max main 钳污染（route：column item min-height → base 抬到 min）。
            break 'flex_basis tree.measure_child_base_size(
                child.node,
                child_known_dimensions,
                child_parent_size,
                child_available_space,
                SizingMode::ContentSize,
                dir.main_axis(),
                Line::FALSE,
            );
        };

        // Floor flex-basis by the padding_border_sum (floors inner_flex_basis at zero)
        // This seems to be in violation of the spec which explicitly states that the content box should not be floored at zero
        // (like it usually is) when calculating the flex-basis. But including this matches both Chrome and Firefox's behaviour.
        //
        // TODO: resolve spec violation
        // Spec: https://www.w3.org/TR/css-flexbox-1/#intrinsic-item-contributions
        // Spec: https://www.w3.org/TR/css-flexbox-1/#change-2016-max-contribution
        let padding_border_sum = child.padding.main_axis_sum(constants.dir) + child.border.main_axis_sum(constants.dir);
        child.flex_basis = child.flex_basis.max(padding_border_sum);

        // The hypothetical main size is the item’s flex base size clamped according to its
        // used min and max main sizes (and flooring the content box size at zero).

        child.inner_flex_basis =
            child.flex_basis - child.padding.main_axis_sum(constants.dir) - child.border.main_axis_sum(constants.dir);

        let padding_border_axes_sums = (child.padding + child.border).sum_axes().map(Some);

        // Note that it is important that the `parent_size` parameter in the main axis is not set for this
        // function call as it used for resolving percentages, and percentage size in an axis should not contribute
        // to a min-content contribution in that same axis. However the `parent_size` and `available_space` *should*
        // be set to their usual values in the cross axis so that wrapping content can wrap correctly.
        //
        // See https://drafts.csswg.org/css-sizing-3/#min-percentage-contribution
        let style_min_main_size = child
            .min_size
            .or(child.overflow.map(Overflow::maybe_into_automatic_min_size).into())
            .main(dir);

        child.resolved_minimum_main_size = style_min_main_size.unwrap_or({
            let min_content_main_size = {
                let child_available_space = Size::MIN_CONTENT.with_cross(dir, cross_axis_available_space);

                debug_log!("COMPUTE CHILD MIN SIZE:");
                tree.measure_child_size(
                    child.node,
                    child_known_dimensions,
                    child_parent_size,
                    child_available_space,
                    SizingMode::ContentSize,
                    dir.main_axis(),
                    Line::FALSE,
                )
            };

            // 4.5. Automatic Minimum Size of Flex Items
            // https://www.w3.org/TR/css-flexbox-1/#min-size-auto
            // 刀k38452 勘误：taffy 侧 %-按零地板臂曾在此 maybe_max(specified 按
            // basis-0 重解值)——但 converter 对 calc(P%±Npx) 只传 Percent 分量
            // （px 分量由 R5117 postprocess 兜底），本臂对 calc/纯 % 形恒解 0 空转，
            // 对纯 Length 形却把 specified 绝对宽当地板（给定宽空 item 禁缩，
            // box-sizing-001/flex-factor-less-than-one/intrinsic-size/row-008/
            // table-with-percent-intrinsic-width 四页 21F 回归实证）。§4.5 的
            // %-按零地板语义（css-sizing-3 #min-percentage-contribution）落引擎
            // intrinsic 测量面（inline_finalization ZW_INTRINSIC_PCT_ZERO 臂）。
            let clamped_min_content_size = min_content_main_size
                .maybe_min(child.size.main(dir))
                .maybe_min(child.max_size.main(dir));
            clamped_min_content_size.maybe_max(padding_border_axes_sums.main(dir))
        });

        let hypothetical_inner_min_main = child
            .resolved_minimum_main_size
            .maybe_max(padding_border_axes_sums.main(constants.dir));
        let hypothetical_inner_size = child
            .flex_basis
            .maybe_clamp(Some(hypothetical_inner_min_main), child.max_size.main(constants.dir));
        let hypothetical_outer_size = hypothetical_inner_size + child.margin.main_axis_sum(constants.dir);

        child
            .hypothetical_inner_size
            .set_main(constants.dir, hypothetical_inner_size);
        child
            .hypothetical_outer_size
            .set_main(constants.dir, hypothetical_outer_size);
    }
}

/// Collect flex items into flex lines.
///
/// # [9.3. Main Size Determination](https://www.w3.org/TR/css-flexbox-1/#main-sizing)
///
/// - [**Collect flex items into flex lines**](https://www.w3.org/TR/css-flexbox-1/#algo-line-break):
///
///     - If the flex container is single-line, collect all the flex items into a single flex line.
///
///     - Otherwise, starting from the first uncollected item, collect consecutive items one by one until the first time that the next collected item would not fit into the flex container’s inner main size
///       (or until a forced break is encountered, see [§10 Fragmenting Flex Layout](https://www.w3.org/TR/css-flexbox-1/#pagination)).
///       If the very first uncollected item wouldn't fit, collect just it into the line.
///
///       For this step, the size of a flex item is its outer hypothetical main size. (**Note: This can be negative**.)
///
///       Repeat until all flex items have been collected into flex lines.
///
///       **Note that the "collect as many" line will collect zero-sized flex items onto the end of the previous line even if the last non-zero item exactly "filled up" the line**.
#[inline]
fn collect_flex_lines<'a>(
    constants: &AlgoConstants,
    available_space: Size<AvailableSpace>,
    flex_items: &'a mut Vec<FlexItem>,
) -> Vec<FlexLine<'a>> {
    if !constants.is_wrap {
        let mut lines = new_vec_with_capacity(1);
        lines.push(FlexLine {
            items: flex_items.as_mut_slice(),
            cross_size: 0.0,
            offset_cross: 0.0,
        });
        lines
    } else {
        let main_axis_available_space = match constants.max_size.main(constants.dir) {
            Some(max_size) => AvailableSpace::Definite(
                available_space
                    .main(constants.dir)
                    .into_option()
                    .unwrap_or(max_size)
                    .maybe_max(constants.min_size.main(constants.dir)),
            ),
            None => available_space.main(constants.dir),
        };

        match main_axis_available_space {
            // If we're sizing under a max-content constraint then the flex items will never wrap
            // (at least for now - future extensions to the CSS spec may add provisions for forced wrap points)
            AvailableSpace::MaxContent => {
                // 刀 k38414（css-flexbox-2 §9.3＋§9.7）：balance 容器内在主轴尺寸按
                // flex-line-count 平衡划分——max-content 约束下贪心行数恒 1，故
                // N = clamp(flex-line-count, [1, item 数])（§9.3）。无 definite
                // inner main，行不可行性只剩非空性（§9.7 溢出豁免不适用）。
                // FIXME(spec-undefined): §9.7 目标基于 definite inner main；
                // indefinite 链目标取 total/N（方差最小化），css-flexbox-2 未定义。
                if constants.flex_wrap_balance && flex_items.len() > 1 && constants.flex_line_count > 1 {
                    let main_axis_gap = constants.gap.main(constants.dir);
                    let sizes: Vec<f32> = flex_items
                        .iter()
                        .map(|child| child.hypothetical_outer_size.main(constants.dir).max(0.0))
                        .collect();
                    let n_target =
                        usize::try_from(constants.flex_line_count).unwrap_or(usize::MAX).clamp(1, flex_items.len());
                    let total: f32 = sizes.iter().sum();
                    let target = total / n_target as f32;
                    if n_target > 1 {
                        if let Some(splits) = balance_partition(&sizes, n_target, target, None, main_axis_gap) {
                            return balance_build_lines(flex_items, &splits);
                        }
                    }
                }
                let mut lines = new_vec_with_capacity(1);
                lines.push(FlexLine {
                    items: flex_items.as_mut_slice(),
                    cross_size: 0.0,
                    offset_cross: 0.0,
                });
                lines
            }
            // If flex-wrap is Wrap and we're sizing under a min-content constraint, then we take every possible wrapping opportunity
            // and place each item in it's own line
            AvailableSpace::MinContent => {
                let mut lines = new_vec_with_capacity(flex_items.len());
                let mut items = &mut flex_items[..];
                while !items.is_empty() {
                    let (line_items, rest) = items.split_at_mut(1);
                    lines.push(FlexLine {
                        items: line_items,
                        cross_size: 0.0,
                        offset_cross: 0.0,
                    });
                    items = rest;
                }
                lines
            }
            AvailableSpace::Definite(main_axis_available_space) => {
                let mut lines = new_vec_with_capacity(1);
                let mut flex_items = &mut flex_items[..];
                let main_axis_gap = constants.gap.main(constants.dir);

                // 刀 k38414（css-flexbox-2 §9.3 balancing line count＋§9.7 Balancing
                // Flex Items）：balance 容器先按 §9.1 收集规则以 item 外假想主尺寸
                // （floor 0）贪心计行数（非平衡），N = max(贪心行数, flex-line-count)
                // 再钳制 ≤ item 数；以最小 Σ(line_size − inner main)² 连续划分建行。
                if constants.flex_wrap_balance && flex_items.len() > 1 {
                    let sizes: Vec<f32> = flex_items
                        .iter()
                        .map(|child| child.hypothetical_outer_size.main(constants.dir).max(0.0))
                        .collect();
                    let greedy = balance_greedy_line_count(&sizes, main_axis_available_space, main_axis_gap);
                    let n_target = usize::try_from(constants.flex_line_count)
                        .unwrap_or(usize::MAX)
                        .max(greedy)
                        .clamp(1, flex_items.len());
                    if n_target > 1 {
                        if let Some(splits) = balance_partition(
                            &sizes,
                            n_target,
                            main_axis_available_space,
                            Some(main_axis_available_space),
                            main_axis_gap,
                        ) {
                            return balance_build_lines(flex_items, &splits);
                        }
                    }
                }

                while !flex_items.is_empty() {
                    // Find index of the first item in the next line
                    // (or the last item if all remaining items are in the current line)
                    let mut line_length = 0.0;
                    let index = flex_items
                        .iter()
                        .enumerate()
                        .find(|&(idx, child)| {
                            // Gaps only occur between items (not before the first one or after the last one)
                            // So first item in the line does not contribute a gap to the line length
                            let gap_contribution = if idx == 0 { 0.0 } else { main_axis_gap };
                            line_length += child.hypothetical_outer_size.main(constants.dir) + gap_contribution;
                            line_length > main_axis_available_space && idx != 0
                        })
                        .map(|(idx, _)| idx)
                        .unwrap_or(flex_items.len());

                    let (items, rest) = flex_items.split_at_mut(index);
                    lines.push(FlexLine {
                        items,
                        cross_size: 0.0,
                        offset_cross: 0.0,
                    });
                    flex_items = rest;
                }
                lines
            }
        }
    }
}

/// 刀 k38414（css-flexbox-2 §9.3）：平衡行数计数基准——以非平衡贪心（§9.1 收集
/// 语义，item 尺寸 floor 0）布行计数。调用方保证 `sizes` 非空。
fn balance_greedy_line_count(sizes: &[f32], available: f32, gap: f32) -> usize {
    let mut count = 1usize;
    let mut line_length = sizes.first().copied().unwrap_or(0.0);
    for &size in &sizes[1..] {
        if line_length + gap + size > available {
            count += 1;
            line_length = size;
        } else {
            line_length += gap + size;
        }
    }
    count
}

/// 刀 k38414（css-flexbox-2 §9.7 Balancing Flex Items）：把连续 items 划分为
/// `n_lines` 条非空行，最小化 Σ(line_size − target)²。行尺寸 = Σ item 外假想主
/// 尺寸（floor 0）＋行内 gap；`max_line` 约束下多 item 行不得超出（单 item 行
/// 豁免，§9.7）；§9.7 平局规则取 line 1 items 最多、其次 line 2…；§9.7 边界
/// 规则把行首 zero-size item 归前行行尾（前行并入后溢出则保留）。
/// 返回各行终点（绝对独占索引，升序，末项 = sizes.len()）；划分不可行时 None。
/// FIXME(spec-undefined)：§9.7 行尺寸是否含 gap 未定义，取物理行宽（含 gap）；
/// 边界规则的严格语义（合法划分集上 SSE 最小）以贪心归一近似——语料行为一致。
fn balance_partition(sizes: &[f32], n_lines: usize, target: f32, max_line: Option<f32>, gap: f32) -> Option<Vec<usize>> {
    let n = sizes.len();
    if n_lines == 0 || n < n_lines {
        return None;
    }

    let mut prefix = new_vec_with_capacity(n + 1);
    prefix.push(0.0f32);
    for &size in sizes {
        prefix.push(prefix[prefix.len() - 1] + size);
    }

    let line_size = |i: usize, j: usize| -> f32 { prefix[j] - prefix[i] + gap * (j - i - 1) as f32 };
    let line_cost = |i: usize, j: usize| -> f32 {
        let d = line_size(i, j) - target;
        d * d
    };
    let line_feasible = |i: usize, j: usize| -> bool {
        if j <= i {
            return false;
        }
        match max_line {
            Some(max) if j - i > 1 => line_size(i, j) <= max,
            _ => true,
        }
    };

    // 后缀 DP：g[k][i] = items[i..] 划成 k 行的最小 Σ(line−target)²（∞=不可行）
    let inf = f32::INFINITY;
    let stride = n + 1;
    let mut g = new_vec_with_capacity((n_lines + 1) * stride);
    for _ in 0..(n_lines + 1) * stride {
        g.push(inf);
    }
    let idx = |k: usize, i: usize| k * stride + i;
    g[idx(0, n)] = 0.0;
    for k in 1..=n_lines {
        for i in (0..=(n - k)).rev() {
            let mut best = inf;
            for j in (i + 1)..=(n - (k - 1)) {
                if !line_feasible(i, j) {
                    continue;
                }
                let rest = g[idx(k - 1, j)];
                if rest.is_infinite() {
                    continue;
                }
                let cost = line_cost(i, j) + rest;
                if cost < best {
                    best = cost;
                }
            }
            g[idx(k, i)] = best;
        }
    }
    let opt = g[idx(n_lines, 0)];
    if opt.is_infinite() {
        return None;
    }

    // §9.7 平局：等 SSE 时逐行贪心取最大 j（= 本行 items 最多，行序先 line 1）
    let eps = (opt.abs() + 1.0) * 1e-4;
    let mut splits = new_vec_with_capacity(n_lines);
    let (mut i, mut k) = (0usize, n_lines);
    while k > 0 {
        let budget = g[idx(k, i)];
        let mut chosen = i + 1;
        for j in (i + 1)..=(n - (k - 1)) {
            if !line_feasible(i, j) {
                continue;
            }
            let rest = g[idx(k - 1, j)];
            if rest.is_infinite() {
                continue;
            }
            if line_cost(i, j) + rest <= budget + eps {
                chosen = j;
            }
        }
        splits.push(chosen);
        i = chosen;
        k -= 1;
    }

    // §9.7 边界规则：行首 zero-size item 归前行行尾，除非前行并入后溢出；
    // 守卫行 li 至少留 1 item（划分须全行非空）
    let mut changed = true;
    while changed {
        changed = false;
        for li in 1..splits.len() {
            let line_start = splits[li - 1];
            if sizes[line_start] != 0.0 || line_start + 1 >= splits[li] {
                continue;
            }
            let prev_start = if li >= 2 { splits[li - 2] } else { 0 };
            let fits = match max_line {
                None => true,
                Some(max) => line_size(prev_start, line_start + 1) <= max,
            };
            if fits {
                splits[li - 1] += 1;
                changed = true;
            }
        }
    }

    Some(splits)
}

/// 刀 k38414：按平衡划分终点（绝对独占索引）建 [`FlexLine`] 序列（§9.7 划分产出）。
fn balance_build_lines<'a>(flex_items: &'a mut [FlexItem], splits: &[usize]) -> Vec<FlexLine<'a>> {
    let mut lines = new_vec_with_capacity(splits.len());
    let mut rest: &'a mut [FlexItem] = flex_items;
    let mut consumed = 0usize;
    for &end in splits.iter() {
        let (line_items, tail) = rest.split_at_mut(end - consumed);
        lines.push(FlexLine { items: line_items, cross_size: 0.0, offset_cross: 0.0 });
        rest = tail;
        consumed = end;
    }
    lines
}

/// Determine the container's main size (if not already known)
fn determine_container_main_size(
    tree: &mut impl LayoutFlexboxContainer,
    available_space: Size<AvailableSpace>,
    lines: &mut [FlexLine<'_>],
    constants: &mut AlgoConstants,
) {
    let dir = constants.dir;
    let main_content_box_inset = constants.content_box_inset.main_axis_sum(constants.dir);

    let outer_main_size: f32 = constants.node_outer_size.main(constants.dir).unwrap_or_else(|| {
        match available_space.main(dir) {
            AvailableSpace::Definite(main_axis_available_space) => {
                let longest_line_length: f32 = lines
                    .iter()
                    .map(|line| {
                        let line_main_axis_gap = sum_axis_gaps(constants.gap.main(constants.dir), line.items.len());
                        let total_target_size = line
                            .items
                            .iter()
                            .map(|child| {
                                let padding_border_sum = (child.padding + child.border).main_axis_sum(constants.dir);
                                (child.flex_basis.maybe_max(child.min_size.main(constants.dir))
                                    + child.margin.main_axis_sum(constants.dir))
                                .max(padding_border_sum)
                            })
                            .sum::<f32>();
                        total_target_size + line_main_axis_gap
                    })
                    .max_by(|a, b| a.total_cmp(b))
                    .unwrap_or(0.0);
                let size = longest_line_length + main_content_box_inset;
                if lines.len() > 1 {
                    f32_max(size, main_axis_available_space)
                } else {
                    size
                }
            }
            AvailableSpace::MinContent if constants.is_wrap => {
                let longest_line_length: f32 = lines
                    .iter()
                    .map(|line| {
                        let line_main_axis_gap = sum_axis_gaps(constants.gap.main(constants.dir), line.items.len());
                        let total_target_size = line
                            .items
                            .iter()
                            .map(|child| {
                                let padding_border_sum = (child.padding + child.border).main_axis_sum(constants.dir);
                                (child.flex_basis.maybe_max(child.min_size.main(constants.dir))
                                    + child.margin.main_axis_sum(constants.dir))
                                .max(padding_border_sum)
                            })
                            .sum::<f32>();
                        total_target_size + line_main_axis_gap
                    })
                    .max_by(|a, b| a.total_cmp(b))
                    .unwrap_or(0.0);
                longest_line_length + main_content_box_inset
            }
            AvailableSpace::MinContent | AvailableSpace::MaxContent => {
                // Define a base main_size variable. This is mutated once for iteration over the outer
                // loop over the flex lines as:
                //   "The flex container’s max-content size is the largest sum of the afore-calculated sizes of all items within a single line."
                let mut main_size = 0.0;

                for line in lines.iter_mut() {
                    for item in line.items.iter_mut() {
                        let style_min = item.min_size.main(constants.dir);
                        let style_preferred = item.size.main(constants.dir);
                        let style_max = item.max_size.main(constants.dir);

                        // The spec seems a bit unclear on this point (my initial reading was that the `.maybe_max(style_preferred)` should
                        // not be included here), however this matches both Chrome and Firefox as of 9th March 2023.
                        //
                        // Spec: https://www.w3.org/TR/css-flexbox-1/#intrinsic-item-contributions
                        // Spec modification: https://www.w3.org/TR/css-flexbox-1/#change-2016-max-contribution
                        // Issue: https://github.com/w3c/csswg-drafts/issues/1435
                        // Gentest: padding_border_overrides_size_flex_basis_0.html
                        let clamping_basis = Some(item.flex_basis).maybe_max(style_preferred);
                        let flex_basis_min = clamping_basis.filter(|_| item.flex_shrink == 0.0);
                        let flex_basis_max = clamping_basis.filter(|_| item.flex_grow == 0.0);

                        let min_main_size = style_min
                            .maybe_max(flex_basis_min)
                            .or(flex_basis_min)
                            .unwrap_or(item.resolved_minimum_main_size)
                            .max(item.resolved_minimum_main_size);
                        let max_main_size = style_max
                            .maybe_min(flex_basis_max)
                            .or(flex_basis_max)
                            .unwrap_or(f32::INFINITY);

                        let content_contribution = match (min_main_size, style_preferred, max_main_size) {
                            // If the clamping values are such that max <= min, then we can avoid the expensive step of computing the content size
                            // as we know that the clamping values will override it anyway
                            (min, Some(pref), max) if max <= min || max <= pref => {
                                pref.min(max).max(min) + item.margin.main_axis_sum(constants.dir)
                            }
                            (min, _, max) if max <= min => min + item.margin.main_axis_sum(constants.dir),

                            // Else compute the min- or -max content size and apply the full formula for computing the
                            // min- or max- content contribution
                            _ if item.is_scroll_container() => {
                                item.flex_basis + item.margin.main_axis_sum(constants.dir)
                            }
                            _ => {
                                // Parent size for child sizing
                                let cross_axis_parent_size = constants.node_inner_size.cross(dir);

                                // Available space for child sizing
                                let cross_axis_margin_sum = constants.margin.cross_axis_sum(dir);
                                let child_min_cross = item.min_size.cross(dir).maybe_add(cross_axis_margin_sum);
                                let child_max_cross = item.max_size.cross(dir).maybe_add(cross_axis_margin_sum);
                                let cross_axis_available_space: AvailableSpace = available_space
                                    .cross(dir)
                                    .map_definite_value(|val| cross_axis_parent_size.unwrap_or(val))
                                    .maybe_clamp(child_min_cross, child_max_cross);

                                let child_available_space = available_space.with_cross(dir, cross_axis_available_space);

                                // Known dimensions for child sizing
                                let child_known_dimensions = {
                                    let mut ckd = item.size.with_main(dir, None);
                                    if item.align_self == AlignSelf::STRETCH && ckd.cross(dir).is_none() {
                                        ckd.set_cross(
                                            dir,
                                            cross_axis_available_space
                                                .into_option()
                                                .maybe_sub(item.margin.cross_axis_sum(dir)),
                                        );
                                    }
                                    ckd
                                };

                                // Either the min- or max- content size depending on which constraint we are sizing under.
                                // TODO: Optimise by using already computed values where available
                                debug_log!("COMPUTE CHILD BASE SIZE (for intrinsic main size):");
                                // ZW R5331（css-flexbox-1 §9.9.1）：column 主轴（块轴）的
                                // item 内容贡献测量，item 有 specified main size 且 flex-basis
                                // definite 时走探针（主轴 style 尺寸不注入，见
                                // compute_flexbox_layout clamped_style_size 门）。row 主轴
                                // （inline 轴）贡献面已按 Chrome/WebKit/Firefox 校准
                                //（flex_basis_unconstraint_* gentests、csswg#1435）不适用；
                                // basis auto/content 时 base = main size property 已覆盖
                                // specified size（§9.2.3），探针无收益且有 content 超出
                                // specified 的回归面，同样不启用。
                                let use_intrinsic_main_probe = !constants.is_row
                                    && *FLEX_INTRINSIC_MAIN_PROBE
                                    && item.size.main(constants.dir).is_some()
                                    && matches!(
                                        tree.get_flexbox_child_style(item.node).flex_basis().tag(),
                                        CompactLength::LENGTH_TAG
                                            | CompactLength::PERCENT_TAG
                                            | CompactLength::CALC_TAG
                                    );
                                let measured_main_size = if use_intrinsic_main_probe {
                                    tree.measure_child_intrinsic_main_size(
                                        item.node,
                                        child_known_dimensions,
                                        constants.node_inner_size,
                                        child_available_space,
                                        SizingMode::InherentSize,
                                        dir.main_axis(),
                                        Line::FALSE,
                                    )
                                } else {
                                    tree.measure_child_size(
                                        item.node,
                                        child_known_dimensions,
                                        constants.node_inner_size,
                                        child_available_space,
                                        SizingMode::InherentSize,
                                        dir.main_axis(),
                                        Line::FALSE,
                                    )
                                };
                                // ZW R5331（css-flexbox-1 §4.5/#min-size-auto）：探针测得
                                // true content 后还须被 item specified main size 钳——
                                // automatic minimum = min(specified, content)，列臂贡献 =
                                // clamp(flex base, 该 min)（flex-minimum-height-flex-items-
                                // 030：content 200 × height 70 → 贡献 70 非 200；029：
                                // content 100 × height 500 → 贡献 100 非 500）。
                                let clamped_main_size = if use_intrinsic_main_probe {
                                    measured_main_size.maybe_min(item.size.main(constants.dir))
                                } else {
                                    measured_main_size
                                };
                                let content_main_size = clamped_main_size + item.margin.main_axis_sum(constants.dir);

                                // This is somewhat bizarre in that it's asymmetrical depending whether the flex container is a column or a row.
                                //
                                // I *think* this might relate to https://drafts.csswg.org/css-flexbox-1/#algo-main-container:
                                //
                                //    "The automatic block size of a block-level flex container is its max-content size."
                                //
                                // Which could suggest that flex-basis defining a vertical size does not shrink because it is in the block axis, and the automatic size
                                // in the block axis is a MAX content size. Whereas a flex-basis defining a horizontal size does shrink because the automatic size in
                                // inline axis is MIN content size (although I don't have a reference for that).
                                //
                                // Ultimately, this was not found by reading the spec, but by trial and error fixing tests to align with Webkit/Firefox output.
                                // (see the `flex_basis_unconstraint_row` and `flex_basis_uncontraint_column` generated tests which demonstrate this)
                                if constants.is_row {
                                    content_main_size
                                        .maybe_clamp(style_min, style_max)
                                        .max(main_content_box_inset)
                                } else {
                                    content_main_size
                                        .max(item.flex_basis)
                                        .maybe_clamp(style_min, style_max)
                                        .max(main_content_box_inset)
                                }
                            }
                        };
                        item.content_flex_fraction = {
                            let diff = content_contribution - item.flex_basis;
                            if diff > 0.0 {
                                diff / f32_max(1.0, item.flex_grow)
                            } else if diff < 0.0 {
                                let scaled_shrink_factor = f32_max(1.0, item.flex_shrink * item.inner_flex_basis);
                                diff / scaled_shrink_factor
                            } else {
                                // We are assuming that diff is 0.0 here and that we haven't accidentally introduced a NaN
                                0.0
                            }
                        };
                    }

                    // TODO Spec says to scale everything by the line's max flex fraction. But neither Chrome nor firefox implement this
                    // so we don't either. But if we did want to, we'd need this computation here (and to use it below):
                    //
                    // Within each line, find the largest max-content flex fraction among all the flex items.
                    // let line_flex_fraction = line
                    //     .items
                    //     .iter()
                    //     .map(|item| item.content_flex_fraction)
                    //     .max_by(|a, b| a.total_cmp(b))
                    //     .unwrap_or(0.0); // Unwrap case never gets hit because there is always at least one item a line

                    // Add each item’s flex base size to the product of:
                    //   - its flex grow factor (or scaled flex shrink factor,if the chosen max-content flex fraction was negative)
                    //   - the chosen max-content flex fraction
                    // then clamp that result by the max main size floored by the min main size.
                    //
                    // The flex container’s max-content size is the largest sum of the afore-calculated sizes of all items within a single line.
                    let item_main_size_sum = line
                        .items
                        .iter_mut()
                        .map(|item| {
                            let flex_fraction = item.content_flex_fraction;
                            // let flex_fraction = line_flex_fraction;

                            let flex_contribution = if item.content_flex_fraction > 0.0 {
                                f32_max(1.0, item.flex_grow) * flex_fraction
                            } else if item.content_flex_fraction < 0.0 {
                                let scaled_shrink_factor = f32_max(1.0, item.flex_shrink) * item.inner_flex_basis;
                                scaled_shrink_factor * flex_fraction
                            } else {
                                0.0
                            };
                            let size = item.flex_basis + flex_contribution;
                            item.outer_target_size.set_main(constants.dir, size);
                            item.target_size.set_main(constants.dir, size);
                            size
                        })
                        .sum::<f32>();

                    let gap_sum = sum_axis_gaps(constants.gap.main(constants.dir), line.items.len());
                    main_size = f32_max(main_size, item_main_size_sum + gap_sum)
                }

                main_size + main_content_box_inset
            }
        }
    });

    let outer_main_size = outer_main_size
        .maybe_clamp(
            constants.min_size.main(constants.dir),
            constants.max_size.main(constants.dir),
        )
        .max(main_content_box_inset - constants.scrollbar_gutter.main(constants.dir));

    // let outer_main_size = inner_main_size + constants.padding_border.main_axis_sum(constants.dir);
    let inner_main_size = f32_max(outer_main_size - main_content_box_inset, 0.0);
    constants.container_size.set_main(constants.dir, outer_main_size);
    constants.inner_container_size.set_main(constants.dir, inner_main_size);
    constants.node_inner_size.set_main(constants.dir, Some(inner_main_size));
}

/// Resolve the flexible lengths of the items within a flex line.
/// Sets the `main` component of each item's `target_size` and `outer_target_size`
///
/// # [9.7. Resolving Flexible Lengths](https://www.w3.org/TR/css-flexbox-1/#resolve-flexible-lengths)
#[inline]
fn resolve_flexible_lengths(line: &mut FlexLine, constants: &AlgoConstants) {
    let total_main_axis_gap = sum_axis_gaps(constants.gap.main(constants.dir), line.items.len());

    // 1. Determine the used flex factor. Sum the outer hypothetical main sizes of all
    //    items on the line. If the sum is less than the flex container’s inner main size,
    //    use the flex grow factor for the rest of this algorithm; otherwise, use the
    //    flex shrink factor.

    let total_hypothetical_outer_main_size = line
        .items
        .iter()
        .map(|child| child.hypothetical_outer_size.main(constants.dir))
        .sum::<f32>();
    let used_flex_factor: f32 = total_main_axis_gap + total_hypothetical_outer_main_size;
    let growing = used_flex_factor < constants.node_inner_size.main(constants.dir).unwrap_or(0.0);
    let shrinking = used_flex_factor > constants.node_inner_size.main(constants.dir).unwrap_or(0.0);
    let exactly_sized = !growing & !shrinking;

    // 2. Size inflexible items. Freeze, setting its target main size to its hypothetical main size
    //    - Any item that has a flex factor of zero
    //    - If using the flex grow factor: any item that has a flex base size
    //      greater than its hypothetical main size
    //    - If using the flex shrink factor: any item that has a flex base size
    //      smaller than its hypothetical main size

    for child in line.items.iter_mut() {
        let inner_target_size = child.hypothetical_inner_size.main(constants.dir);
        child.target_size.set_main(constants.dir, inner_target_size);

        if exactly_sized
            || (child.flex_grow == 0.0 && child.flex_shrink == 0.0)
            || (growing && child.flex_basis > child.hypothetical_inner_size.main(constants.dir))
            || (shrinking && child.flex_basis < child.hypothetical_inner_size.main(constants.dir))
        {
            child.frozen = true;
            let outer_target_size = inner_target_size + child.margin.main_axis_sum(constants.dir);
            child.outer_target_size.set_main(constants.dir, outer_target_size);
        }
    }

    if exactly_sized {
        return;
    }

    // 3. Calculate initial free space. Sum the outer sizes of all items on the line,
    //    and subtract this from the flex container’s inner main size. For frozen items,
    //    use their outer target main size; for other items, use their outer flex base size.

    let used_space: f32 = total_main_axis_gap
        + line
            .items
            .iter()
            .map(|child| {
                if child.frozen {
                    child.outer_target_size.main(constants.dir)
                } else {
                    child.flex_basis + child.margin.main_axis_sum(constants.dir)
                }
            })
            .sum::<f32>();

    let initial_free_space = constants
        .node_inner_size
        .main(constants.dir)
        .maybe_sub(used_space)
        .unwrap_or(0.0);

    // 4. Loop

    loop {
        // a. Check for flexible items. If all the flex items on the line are frozen,
        //    free space has been distributed; exit this loop.

        if line.items.iter().all(|child| child.frozen) {
            break;
        }

        // b. Calculate the remaining free space as for initial free space, above.
        //    If the sum of the unfrozen flex items’ flex factors is less than one,
        //    multiply the initial free space by this sum. If the magnitude of this
        //    value is less than the magnitude of the remaining free space, use this
        //    as the remaining free space.

        let used_space: f32 = total_main_axis_gap
            + line
                .items
                .iter()
                .map(|child| {
                    if child.frozen {
                        child.outer_target_size.main(constants.dir)
                    } else {
                        child.flex_basis + child.margin.main_axis_sum(constants.dir)
                    }
                })
                .sum::<f32>();

        let mut unfrozen: Vec<&mut FlexItem> = line.items.iter_mut().filter(|child| !child.frozen).collect();

        let (sum_flex_grow, sum_flex_shrink): (f32, f32) =
            unfrozen.iter().fold((0.0, 0.0), |(flex_grow, flex_shrink), item| {
                (flex_grow + item.flex_grow, flex_shrink + item.flex_shrink)
            });

        let free_space = if growing && sum_flex_grow < 1.0 {
            (initial_free_space * sum_flex_grow - total_main_axis_gap)
                .maybe_min(constants.node_inner_size.main(constants.dir).maybe_sub(used_space))
        } else if shrinking && sum_flex_shrink < 1.0 {
            (initial_free_space * sum_flex_shrink - total_main_axis_gap)
                .maybe_max(constants.node_inner_size.main(constants.dir).maybe_sub(used_space))
        } else {
            (constants.node_inner_size.main(constants.dir).maybe_sub(used_space))
                .unwrap_or(used_flex_factor - used_space)
        };

        // c. Distribute free space proportional to the flex factors.
        //    - If the remaining free space is zero
        //        Do Nothing
        //    - If using the flex grow factor
        //        Find the ratio of the item’s flex grow factor to the sum of the
        //        flex grow factors of all unfrozen items on the line. Set the item’s
        //        target main size to its flex base size plus a fraction of the remaining
        //        free space proportional to the ratio.
        //    - If using the flex shrink factor
        //        For every unfrozen item on the line, multiply its flex shrink factor by
        //        its inner flex base size, and note this as its scaled flex shrink factor.
        //        Find the ratio of the item’s scaled flex shrink factor to the sum of the
        //        scaled flex shrink factors of all unfrozen items on the line. Set the item’s
        //        target main size to its flex base size minus a fraction of the absolute value
        //        of the remaining free space proportional to the ratio. Note this may result
        //        in a negative inner main size; it will be corrected in the next step.
        //    - Otherwise
        //        Do Nothing

        if free_space.is_normal() {
            if growing && sum_flex_grow > 0.0 {
                // ZW R5333（css-values-4 math functions × css-flexbox-1 §resolve-flexible-lengths）：
                // 无穷 flex 因子（`flex-grow: calc(infinity)`，flex-grow-009）——比例分配
                // inf/inf 在 IEEE 下为 NaN → 全员 target NaN→0（案中 100×100 全红）。
                // 规范语义：无穷因子吸收全部 free space——∞ 项**均分**（css-values-4 ∞ 相等
                // 比较），有限因子项份额 = free×(f/∞) = 0。
                // kill-switch `ZW_FLEX_INFINITE_GROW=0` 回退（NaN→0 旧行为）。
                let infinite_grow_enabled = std::env::var("ZW_FLEX_INFINITE_GROW").as_deref() != Ok("0");
                let infinite_grow_count = if infinite_grow_enabled {
                    unfrozen.iter().filter(|child| child.flex_grow.is_infinite()).count() as f32
                } else {
                    0.0
                };
                for child in &mut unfrozen {
                    let share = if infinite_grow_count > 0.0 {
                        if child.flex_grow.is_infinite() {
                            free_space / infinite_grow_count
                        } else {
                            0.0
                        }
                    } else {
                        free_space * (child.flex_grow / sum_flex_grow)
                    };
                    child.target_size.set_main(constants.dir, child.flex_basis + share);
                }
            } else if shrinking && sum_flex_shrink > 0.0 {
                let sum_scaled_shrink_factor: f32 = unfrozen
                    .iter()
                    .map(|child| child.inner_flex_basis * child.flex_shrink)
                    .sum();

                if sum_scaled_shrink_factor > 0.0 {
                    for child in &mut unfrozen {
                        let scaled_shrink_factor = child.inner_flex_basis * child.flex_shrink;
                        child.target_size.set_main(
                            constants.dir,
                            child.flex_basis + free_space * (scaled_shrink_factor / sum_scaled_shrink_factor),
                        )
                    }
                }
            }
        }

        // d. Fix min/max violations. Clamp each non-frozen item’s target main size by its
        //    used min and max main sizes and floor its content-box size at zero. If the
        //    item’s target main size was made smaller by this, it’s a max violation.
        //    If the item’s target main size was made larger by this, it’s a min violation.

        let total_violation = unfrozen.iter_mut().fold(0.0, |acc, child| -> f32 {
            let resolved_min_main: Option<f32> = child.resolved_minimum_main_size.into();
            let max_main = child.max_size.main(constants.dir);
            let clamped = child
                .target_size
                .main(constants.dir)
                .maybe_clamp(resolved_min_main, max_main)
                .max(0.0);
            child.violation = clamped - child.target_size.main(constants.dir);
            child.target_size.set_main(constants.dir, clamped);
            child.outer_target_size.set_main(
                constants.dir,
                child.target_size.main(constants.dir) + child.margin.main_axis_sum(constants.dir),
            );

            acc + child.violation
        });

        // e. Freeze over-flexed items. The total violation is the sum of the adjustments
        //    from the previous step ∑(clamped size - unclamped size). If the total violation is:
        //    - Zero
        //        Freeze all items.
        //    - Positive
        //        Freeze all the items with min violations.
        //    - Negative
        //        Freeze all the items with max violations.

        for child in &mut unfrozen {
            match total_violation {
                v if v > 0.0 => child.frozen = child.violation > 0.0,
                v if v < 0.0 => child.frozen = child.violation < 0.0,
                _ => child.frozen = true,
            }
        }

        // f. Return to the start of this loop.
    }
}

/// Determine the hypothetical cross size of each item.
///
/// # [9.4. Cross Size Determination](https://www.w3.org/TR/css-flexbox-1/#cross-sizing)
///
/// - [**Determine the hypothetical cross size of each item**](https://www.w3.org/TR/css-flexbox-1/#algo-cross-item)
///   by performing layout with the used main size and the available space, treating auto as fit-content.
#[inline]
fn determine_hypothetical_cross_size(
    tree: &mut impl LayoutFlexboxContainer,
    line: &mut FlexLine,
    constants: &AlgoConstants,
    available_space: Size<AvailableSpace>,
) {
    for child in line.items.iter_mut() {
        let padding_border_sum = (child.padding + child.border).cross_axis_sum(constants.dir);

        let child_known_main = constants.container_size.main(constants.dir).into();

        let child_cross = child
            .size
            .cross(constants.dir)
            .maybe_clamp(child.min_size.cross(constants.dir), child.max_size.cross(constants.dir))
            .maybe_max(padding_border_sum);

        let child_available_cross = available_space
            .cross(constants.dir)
            .maybe_clamp(child.min_size.cross(constants.dir), child.max_size.cross(constants.dir))
            .maybe_max(padding_border_sum);

        let child_inner_cross = child_cross.unwrap_or_else(|| {
            tree.measure_child_size(
                child.node,
                Size {
                    width: if constants.is_row {
                        child.target_size.width.into()
                    } else {
                        child_cross
                    },
                    height: if constants.is_row {
                        child_cross
                    } else {
                        child.target_size.height.into()
                    },
                },
                constants.node_inner_size,
                Size {
                    width: if constants.is_row {
                        child_known_main
                    } else {
                        child_available_cross
                    },
                    height: if constants.is_row {
                        child_available_cross
                    } else {
                        child_known_main
                    },
                },
                SizingMode::ContentSize,
                constants.dir.cross_axis(),
                Line::FALSE,
            )
            .maybe_clamp(child.min_size.cross(constants.dir), child.max_size.cross(constants.dir))
            .max(padding_border_sum)
        });
        let child_outer_cross = child_inner_cross + child.margin.cross_axis_sum(constants.dir);

        child
            .hypothetical_inner_size
            .set_cross(constants.dir, child_inner_cross);
        child
            .hypothetical_outer_size
            .set_cross(constants.dir, child_outer_cross);
    }
}

/// Calculate the base lines of the children.
/// 刀 k383⑱（css-align-3 §4.2）：first 与 last baseline 同为基线共享参与形态。
#[inline]
fn child_is_baseline_participant(child: &FlexItem) -> bool {
    matches!(
        child.align_self.keyword,
        AlignItemsKeyword::Baseline | AlignItemsKeyword::LastBaseline
    )
}

/// 刀 k383㉔（css-align-3 §9.2 列域基线共享适用域·容器级）：htb 列容器（容器
/// 非竖排转置帧）＋ 交叉轴 definite（共享锚 S = node_inner_size.width 可用）＋
/// 非 RTL（cross 起点物理左）。域外维持 ⑱ 代理/§9.6 回退路由（位恒等）。
#[inline]
fn column_face_container_eligible(constants: &AlgoConstants) -> bool {
    !constants.is_row
        && !constants.vertical_writing_mode
        && constants.node_inner_size.width.is_some()
        && !matches!(constants.layout_direction, Direction::Rtl)
}

/// 刀 k383㉔：项级适用域＝容器级 ＋ 竖排项（基线在 x 轴；横排项基线在 y 轴，
/// 列域 x 通道不适用，维持 ⑱ 代理）。
#[inline]
fn column_face_eligible<FlexboxItemStyleT: FlexboxItemStyle>(
    constants: &AlgoConstants,
    child_style: &FlexboxItemStyleT,
) -> bool {
    column_face_container_eligible(constants) && child_style.vertical_writing_mode()
}

/// 刀 k383㉔（css-writing-modes-3 §2 行柱几何 × css-align-3 §9.2）：竖排项基线
/// 朝向物理侧——首/末行柱基线随书写模式定位（v-rl 首柱贴右＝facing end、v-lr
/// 首柱贴左＝facing start；last 关键字取对侧末柱，朝向随之翻转）。朝向在项
/// 构造期由书写模式 × 关键字判定（相位无关，不依赖 target/假想尺寸时相），
/// 存于 [`FlexItem::column_baseline_face`]；非参与项 `None` 按 start 处理
///（调用方各自 gate is_some）。
#[inline]
fn column_baseline_faces_end(child: &FlexItem) -> bool {
    child.column_baseline_face.unwrap_or(false)
}

/// 刀 k383㉔：列域无共享对象/无基线导出回退——last 关键字回 ⑱ 代理 STRETCH
///（gen17 拉伸＋起点位恒等语义），first 关键字回 §9.6 路由 FLEX_START（回退
/// 位形与旧 align 臂恒等）。置零 baseline 防 calculate_cross_size extent 毒化。
#[inline]
fn demote_column_baseline_child(child: &mut FlexItem) {
    child.align_self = if child.align_self.keyword == AlignItemsKeyword::LastBaseline {
        AlignSelf::STRETCH
    } else {
        AlignSelf::FLEX_START
    };
    child.baseline = 0.0;
    child.column_baseline_face = None;
}

/// 刀 k383㉗（css-align-3 §4.2 baseline-position flavor）：本项基线消费是否取
/// **last** 通道——显式 LAST_BASELINE 关键字（k383⑱ converter 直映臂），或
/// R6922 zone 归一 BASELINE 关键字 + 容器 last flavor 旗（未显式 align-self
/// 的继承项；flex-align-baseline-006/007 判例）。显式 Baseline 关键字恒 first。
#[inline]
fn item_baseline_wants_last(child: &FlexItem) -> bool {
    child.align_self.keyword == AlignItemsKeyword::LastBaseline
        || (child.align_self.keyword == AlignItemsKeyword::Baseline && child.baseline_last_flavor)
}

#[inline]
fn calculate_children_base_lines(
    tree: &mut impl LayoutFlexboxContainer,
    node_size: Size<Option<f32>>,
    available_space: Size<AvailableSpace>,
    flex_lines: &mut [FlexLine],
    constants: &AlgoConstants,
) {
    // Only compute baselines for flex rows because we only support baseline alignment in the cross axis
    // where that axis is also the inline axis
    // TODO: this may need revisiting if/when we support vertical writing modes
    if !constants.is_row {
        // 刀 k38454（css-align-3 §9.2 × css-flexbox-1 §8.5 列域横排项）：htb 列
        // 容器横排项无交叉轴（x）内容基线——合成基线 = margin-box 交叉起点
        //（深度 = css-direction 原始起点侧 margin；multiline-align-self column
        // 六变体 baseline 项 offsetLeft 5/585/0 实证）。适用全部 htb 列容器
        //（含 RTL/indefinite 交叉轴——合成不依赖容器宽）。竖排项（face Some）
        // 不入合成臂，由下方 k383㉔ 全组模型辖。刀 k38455：竖排容器（转置帧）
        // 同入本臂——交叉轴逻辑起点 = 容器块流起点（v-rl 物理 right / v-lr
        // left），margin-block-start 已由 writing-mode 物理解析落同侧，
        // 公式与 htb 列域同构（multiline-align-self v-rl row 族 8 变体实证）。
        // FIXME(css-writing-modes-3)：竖排项（item 自身 vertical wm）有真 x
        // 基线（R6924 通道），转置帧未接 face 导出，暂以 margin 深度近似。
        for line in &mut *flex_lines {
            for child in line.items.iter_mut() {
                if !child_is_baseline_participant(child) || child.column_baseline_face.is_some() {
                    continue;
                }
                // 深度恒置物理左系（margin-box 左缘到合成基线）——贴物理右
                // 式的右系组锚量由 align 调用地另算（见
                // synth_right_margin_max）。
                child.baseline = child.margin.left;
            }
        }
        // 刀 k383㉔（css-align-3 §9.2 列域基线共享 × css-writing-modes-3 基线轴
        // 随书写模式）：htb 列容器 + 竖排项的交叉轴（x）基线共享全组模型。叶 x
        // 基线（border 系、自物理左缘）由 R6924 测量通道导出（inline_finalization
        // 尾段）；所选行 first 关键字取首列、last 取末列。适用域外（转置容器/
        // indefinite 交叉轴/RTL）维持 ⑱ 代理语义位恒等。
        if !column_face_container_eligible(constants) {
            return;
        }
        for line in flex_lines {
            // 基线共享要求 ≥2 参与项（css-flexbox-1 §8.3：单参与者 no-op）——
            // 回退臂按关键字还原 ⑱ 时代位形（last→STRETCH 代理 / first→
            // FLEX_START 路由），置零 baseline 防 extent 毒化。降级只辖竖排项
            //（face Some）——横排项 k38454 起保 Baseline 关键字进合成组臂。
            let line_baseline_child_count = line
                .items
                .iter()
                .filter(|child| child_is_baseline_participant(child) && child.column_baseline_face.is_some())
                .count();
            if line_baseline_child_count <= 1 {
                for child in line
                    .items
                    .iter_mut()
                    .filter(|child| child_is_baseline_participant(child) && child.column_baseline_face.is_some())
                {
                    demote_column_baseline_child(child);
                }
                continue;
            }

            for child in line.items.iter_mut() {
                if !child_is_baseline_participant(child) || child.column_baseline_face.is_none() {
                    continue;
                }

                let measured_size_and_baselines = tree.perform_child_layout(
                    child.node,
                    Size {
                        // 列域：交叉轴（x）不设 known——假想交叉尺寸在非 stretch
                        // 项上仍携带主轴残值口径（taffy known=border-box 约定再减
                        // inset 双重污染）；主轴（y）用已定 target（known=None 会
                        // 把叶测量 available.height 推向内容查询形态，R4437 结构臂
                        // 早退吞 x 基线导出）。结构交叉宽经 MeasureBaselines::
                        // column_cross_size 通道取（x 钩同源 n×lh 真值）。
                        width: None,
                        height: child.target_size.height.into(),
                    },
                    constants.node_inner_size,
                    Size {
                        width: available_space.width.maybe_set(node_size.width),
                        height: constants.container_size.height.into(),
                    },
                    SizingMode::ContentSize,
                    Line::FALSE,
                );

                // 所选行柱基线（border 系 x）：first 取首列、last 取末列（无导出
                // 回退 first——单列叶 first≡last）。无导出（空内容/通道旁路）→
                // 关键字回退臂；深度非有限/负（基线落 margin box 交叉起点外侧，
                // §4.2 无基线共享资格）→ 同臂。
                let x = if child.align_self.keyword == AlignItemsKeyword::LastBaseline {
                    measured_size_and_baselines
                        .last_baselines
                        .x
                        .or(measured_size_and_baselines.first_baselines.x)
                } else {
                    measured_size_and_baselines.first_baselines.x
                };
                let depth = x.map(|x| child.margin.left + x);
                // 结构物理交叉宽（border-box）优先取测量导出通道（x 钩同源
                // n×lh 真值）；size.height 槽是转置帧行进残值，不可作 outer。
                child.column_measured_cross = measured_size_and_baselines.column_cross_size.unwrap_or(0.0);
                match depth {
                    Some(d) if d.is_finite() && d >= 0.0 => child.baseline = d,
                    _ => demote_column_baseline_child(child),
                }
            }
        }
        return;
    }

    for line in flex_lines {
        // If a flex line has one or zero items participating in baseline alignment then baseline alignment is a no-op so we skip
        // 刀 k383⑱（css-align-3 §4.2/§9.2）：last baseline 参与项与 first baseline
        // 同为基线共享参与者，各自成组（first/last baseline-sharing groups 组内
        // 共享、组间独立——行高与定位两端均按组求 max）。
        let line_baseline_child_count = line
            .items
            .iter()
            .filter(|child| child_is_baseline_participant(child))
            .count();
        if line_baseline_child_count <= 1 {
            continue;
        }

        for child in line.items.iter_mut() {
            // Only calculate baselines for children participating in baseline alignment
            if !child_is_baseline_participant(child) {
                continue;
            }

            let measured_size_and_baselines = tree.perform_child_layout(
                child.node,
                Size {
                    width: if constants.is_row {
                        child.target_size.width.into()
                    } else {
                        child.hypothetical_inner_size.width.into()
                    },
                    height: if constants.is_row {
                        child.hypothetical_inner_size.height.into()
                    } else {
                        child.target_size.height.into()
                    },
                },
                constants.node_inner_size,
                Size {
                    width: if constants.is_row {
                        constants.container_size.width.into()
                    } else {
                        available_space.width.maybe_set(node_size.width)
                    },
                    height: if constants.is_row {
                        available_space.height.maybe_set(node_size.height)
                    } else {
                        constants.container_size.height.into()
                    },
                },
                SizingMode::ContentSize,
                Line::FALSE,
            );

            let height = measured_size_and_baselines.size.height;
            // 刀 k383⑱（css-align-3 §4.2）：last baseline 参与项取项的 **last** 基线
            // 深度（嵌套 flex 容器走其 §8.5 last 导出通道；无导出回退 first——单行
            // 叶 first≡last——再回退盒底）。first 参与项通道不变。
            child.baseline = if item_baseline_wants_last(child) {
                measured_size_and_baselines
                    .last_baselines
                    .y
                    .or(measured_size_and_baselines.first_baselines.y)
            } else {
                measured_size_and_baselines.first_baselines.y
            }
            .unwrap_or(height)
                + child.margin.top;
            // ZW R6922G5（csswg-drafts#7660 chrome 判读 + css-align-3 §4.2 fallback）：
            // 基线落自身 margin box 交叉起点外侧（基线相对 margin box 顶为负）的项
            // 不具基线共享资格，回退 self-start（翻 FLEX_START：content-sized + 行
            // 交叉起点位，置零 baseline 防 calculate_cross_size max 毒化）。负
            // margin-block-start 盒把首行基线拉出盒外（flex-align-baseline-overflow-
            // 001 target3 inner 实证：负基线项把同线项拖到 got 90/want 10；剔除后
            // 余单参与者 offset 0 → 保持假想 start 位恢复）。基线恰在盒缘（= 0）
            // 仍参与；无 corpus 驱动的合成负基线形态维持既有 unwrap_or(height) 臂。
            if child.baseline < 0.0 {
                child.align_self = AlignSelf::FLEX_START;
                child.baseline = 0.0;
            }
            // ZW R6922G11（css-align-3 §9.5 基线导出 / css-overflow-3 scroll
            // container）：滚动容器（overflow 任一轴非 visible/clip）**无真基线导出
            // 时**不参与基线共享（回退 self-start：css-flexbox-1 §8.5 baseline 无
            // 基线回退 start；置零 baseline 防 calculate_cross_size max 毒化）。
            // 刀 k383㉒ R6923 修订（csswg-drafts#7660）：原无条件降级针对合成盒底
            // 基线毒化（001 target3 A got 90 实证）；R6923 空叶底缘基线贯通 block
            // 链后 scroll 容器有真 first_baselines 导出——按 #7660 chrome 判读
            // （flex-align-baseline-overflow-001 全 target expected）真基线 scroll
            // 项参与共享（inner margin-box 基线 45 使 plain want 45 精确成立），
            // 仅无导出（None）时维持降级防合成毒化复活。
            if (!matches!(child.overflow.x, Overflow::Visible | Overflow::Clip)
                || !matches!(child.overflow.y, Overflow::Visible | Overflow::Clip))
                && measured_size_and_baselines.first_baselines.y.is_none()
            {
                child.align_self = AlignSelf::FLEX_START;
                child.baseline = 0.0;
            }
        }
    }
}

/// Calculate the cross size of each flex line.
///
/// # [9.4. Cross Size Determination](https://www.w3.org/TR/css-flexbox-1/#cross-sizing)
///
/// - [**Calculate the cross size of each flex line**](https://www.w3.org/TR/css-flexbox-1/#algo-cross-line).
#[inline]
fn calculate_cross_size(flex_lines: &mut [FlexLine], node_size: Size<Option<f32>>, constants: &AlgoConstants) {
    // If the flex container is single-line and has a definite cross size,
    // the cross size of the flex line is the flex container’s inner cross size.
    if !constants.is_wrap && node_size.cross(constants.dir).is_some() {
        let cross_axis_padding_border = constants.content_box_inset.cross_axis_sum(constants.dir);
        let cross_min_size = constants.min_size.cross(constants.dir);
        let cross_max_size = constants.max_size.cross(constants.dir);
        flex_lines[0].cross_size = node_size
            .cross(constants.dir)
            .maybe_clamp(cross_min_size, cross_max_size)
            .maybe_sub(cross_axis_padding_border)
            .maybe_max(0.0)
            .unwrap_or(0.0);
    } else {
        // Otherwise, for each flex line:
        //
        //    1. Collect all the flex items whose inline-axis is parallel to the main-axis, whose
        //       align-self is baseline, and whose cross-axis margins are both non-auto. Find the
        //       largest of the distances between each item’s baseline and its hypothetical outer
        //       cross-start edge, and the largest of the distances between each item’s baseline
        //       and its hypothetical outer cross-end edge, and sum these two values.

        //    2. Among all the items not collected by the previous step, find the largest
        //       outer hypothetical cross size.

        //    3. The used cross-size of the flex line is the largest of the numbers found in the
        //       previous two steps and zero.
        for line in flex_lines.iter_mut() {
            // 刀 k383⑱（css-flexbox-1 #algo-cross-line 步 1 × css-align-3 §9.2
            // baseline-sharing groups）：first/last 组各自求「最大基线深度（距外
            // 交叉起点）＋最大基线到外交叉端缘距」之和——组内共享、组间独立。
            // 行内混组共享单一 max 会把深 ascent 组的深度错配给浅基线项的
            // descent（flexbox-baseline-and-last-baseline-groups-line-size 行高
            // got 140/want 80 实证）；单组行数学恒等旧式（组内 max extent ≡
            // max ascent＋max descent）。
            let mut baseline_extent = 0.0_f32;
            for want_last in [false, true] {
                let mut max_ascent: Option<f32> = None;
                let mut max_descent: Option<f32> = None;
                for child in line.items.iter() {
                    if !child_is_baseline_participant(child)
                        || item_baseline_wants_last(child) != want_last
                        || child.margin_is_auto.cross_start(constants.dir)
                        || child.margin_is_auto.cross_end(constants.dir)
                    {
                        continue;
                    }
                    let outer = child.hypothetical_outer_size.cross(constants.dir);
                    max_ascent = Some(max_ascent.map_or(child.baseline, |a: f32| a.max(child.baseline)));
                    max_descent =
                        Some(max_descent.map_or(outer - child.baseline, |d: f32| d.max(outer - child.baseline)));
                }
                if let (Some(ascent), Some(descent)) = (max_ascent, max_descent) {
                    baseline_extent = baseline_extent.max(ascent + descent);
                }
            }
            // 步 2：非收集项（非参与项与双 auto margin 参与项）取最大外尺寸。
            let non_participant_max = line
                .items
                .iter()
                .filter(|child| {
                    !child_is_baseline_participant(child)
                        || child.margin_is_auto.cross_start(constants.dir)
                        || child.margin_is_auto.cross_end(constants.dir)
                })
                .map(|child| child.hypothetical_outer_size.cross(constants.dir))
                .fold(0.0_f32, f32::max);
            // 步 3：两者与零取最大。
            line.cross_size = baseline_extent.max(non_participant_max);
        }

        // If the flex container is single-line, then clamp the line’s cross-size to be within the container’s computed min and max cross sizes.
        // Note that if CSS 2.1’s definition of min/max-width/height applied more generally, this behavior would fall out automatically.
        if !constants.is_wrap {
            let cross_axis_padding_border = constants.content_box_inset.cross_axis_sum(constants.dir);
            let cross_min_size = constants.min_size.cross(constants.dir);
            let cross_max_size = constants.max_size.cross(constants.dir);
            flex_lines[0].cross_size = flex_lines[0].cross_size.maybe_clamp(
                cross_min_size.maybe_sub(cross_axis_padding_border),
                cross_max_size.maybe_sub(cross_axis_padding_border),
            );
        }
    }
}

/// Handle 'align-content: stretch'.
///
/// # [9.4. Cross Size Determination](https://www.w3.org/TR/css-flexbox-1/#cross-sizing)
///
/// - [**Handle 'align-content: stretch'**](https://www.w3.org/TR/css-flexbox-1/#algo-line-stretch). If the flex container has a definite cross size, align-content is stretch,
///   and the sum of the flex lines' cross sizes is less than the flex container’s inner cross size,
///   increase the cross size of each flex line by equal amounts such that the sum of their cross sizes exactly equals the flex container’s inner cross size.
#[inline]
fn handle_align_content_stretch(flex_lines: &mut [FlexLine], node_size: Size<Option<f32>>, constants: &AlgoConstants) {
    if constants.align_content == AlignContent::STRETCH {
        let cross_axis_padding_border = constants.content_box_inset.cross_axis_sum(constants.dir);
        let cross_min_size = constants.min_size.cross(constants.dir);
        let cross_max_size = constants.max_size.cross(constants.dir);
        let container_min_inner_cross = node_size
            .cross(constants.dir)
            .or(cross_min_size)
            .maybe_clamp(cross_min_size, cross_max_size)
            .maybe_sub(cross_axis_padding_border)
            .maybe_max(0.0)
            .unwrap_or(0.0);

        let total_cross_axis_gap = sum_axis_gaps(constants.gap.cross(constants.dir), flex_lines.len());
        let lines_total_cross: f32 = flex_lines.iter().map(|line| line.cross_size).sum::<f32>() + total_cross_axis_gap;

        if lines_total_cross < container_min_inner_cross {
            let remaining = container_min_inner_cross - lines_total_cross;
            let addition = remaining / flex_lines.len() as f32;
            flex_lines.iter_mut().for_each(|line| line.cross_size += addition);
        }
    }
}

/// Determine the used cross size of each flex item.
///
/// # [9.4. Cross Size Determination](https://www.w3.org/TR/css-flexbox-1/#cross-sizing)
///
/// - [**Determine the used cross size of each flex item**](https://www.w3.org/TR/css-flexbox-1/#algo-stretch). If a flex item has align-self: stretch, its computed cross size property is auto,
///   and neither of its cross-axis margins are auto, the used outer cross size is the used cross size of its flex line, clamped according to the item’s used min and max cross sizes.
///   Otherwise, the used cross size is the item’s hypothetical cross size.
///
///   If the flex item has align-self: stretch, redo layout for its contents, treating this used size as its definite cross size so that percentage-sized children can be resolved.
///
///   **Note that this step does not affect the main size of the flex item, even if it has an intrinsic aspect ratio**.
#[inline]
fn determine_used_cross_size(
    tree: &impl LayoutFlexboxContainer,
    flex_lines: &mut [FlexLine],
    constants: &AlgoConstants,
) {
    for line in flex_lines {
        let line_cross_size = line.cross_size;

        for child in line.items.iter_mut() {
            let child_style = tree.get_flexbox_child_style(child.node);
            child.target_size.set_cross(
                constants.dir,
                if child.align_self == AlignSelf::STRETCH
                    && !child.margin_is_auto.cross_start(constants.dir)
                    && !child.margin_is_auto.cross_end(constants.dir)
                    && child_style.size().cross(constants.dir).is_auto()
                {
                    // For some reason this particular usage of max_width is an exception to the rule that max_width's transfer
                    // using the aspect_ratio (if set). Both Chrome and Firefox agree on this. And reading the spec, it seems like
                    // a reasonable interpretation. Although it seems to me that the spec *should* apply aspect_ratio here.
                    let padding = child_style
                        .padding()
                        .resolve_or_zero(constants.node_inner_size, |val, basis| tree.calc(val, basis));
                    let border = child_style
                        .border()
                        .resolve_or_zero(constants.node_inner_size, |val, basis| tree.calc(val, basis));
                    let pb_sum = (padding + border).sum_axes();
                    let box_sizing_adjustment = if child_style.box_sizing() == BoxSizing::ContentBox {
                        pb_sum
                    } else {
                        Size::ZERO
                    };

                    let max_size_ignoring_aspect_ratio = child_style
                        .max_size()
                        .maybe_resolve(constants.node_inner_size, |val, basis| tree.calc(val, basis))
                        .maybe_add(box_sizing_adjustment);

                    (line_cross_size - child.margin.cross_axis_sum(constants.dir)).maybe_clamp(
                        child.min_size.cross(constants.dir),
                        max_size_ignoring_aspect_ratio.cross(constants.dir),
                    )
                } else {
                    child.hypothetical_inner_size.cross(constants.dir)
                },
            );

            child.outer_target_size.set_cross(
                constants.dir,
                child.target_size.cross(constants.dir) + child.margin.cross_axis_sum(constants.dir),
            );
        }
    }
}

/// Distribute any remaining free space.
///
/// # [9.5. Main-Axis Alignment](https://www.w3.org/TR/css-flexbox-1/#main-alignment)
///
/// - [**Distribute any remaining free space**](https://www.w3.org/TR/css-flexbox-1/#algo-main-align). For each flex line:
///
///   1. If the remaining free space is positive and at least one main-axis margin on this line is `auto`, distribute the free space equally among these margins.
///      Otherwise, set all `auto` margins to zero.
///
///   2. Align the items along the main-axis per `justify-content`.
#[inline]
fn distribute_remaining_free_space(flex_lines: &mut [FlexLine], constants: &AlgoConstants) {
    for line in flex_lines {
        let total_main_axis_gap = sum_axis_gaps(constants.gap.main(constants.dir), line.items.len());
        let used_space: f32 = total_main_axis_gap
            + line
                .items
                .iter()
                .map(|child| child.outer_target_size.main(constants.dir))
                .sum::<f32>();
        let free_space = constants.inner_container_size.main(constants.dir) - used_space;
        let mut num_auto_margins = 0;

        for child in line.items.iter_mut() {
            if child.margin_is_auto.main_start(constants.dir) {
                num_auto_margins += 1;
            }
            if child.margin_is_auto.main_end(constants.dir) {
                num_auto_margins += 1;
            }
        }

        if free_space > 0.0 && num_auto_margins > 0 {
            let margin = free_space / num_auto_margins as f32;

            for child in line.items.iter_mut() {
                if child.margin_is_auto.main_start(constants.dir) {
                    if constants.is_row {
                        child.margin.left = margin;
                    } else {
                        child.margin.top = margin;
                    }
                }
                if child.margin_is_auto.main_end(constants.dir) {
                    if constants.is_row {
                        child.margin.right = margin;
                    } else {
                        child.margin.bottom = margin;
                    }
                }
            }
        }

        let num_items = line.items.len();
        let layout_reverse = constants.dir.is_reverse();
        let gap = constants.gap.main(constants.dir);
        let raw_justify_content_mode = constants.justify_content.unwrap_or(JustifyContent::FLEX_START);
        let justify_content_mode = apply_alignment_fallback(free_space, num_items, raw_justify_content_mode);

        let justify_item = |(i, child): (usize, &mut FlexItem)| {
            child.offset_main =
                compute_alignment_offset(free_space, num_items, gap, justify_content_mode, layout_reverse, i == 0);
        };

        if layout_reverse {
            line.items.iter_mut().rev().enumerate().for_each(justify_item);
        } else {
            line.items.iter_mut().enumerate().for_each(justify_item);
        }
    }
}

/// 刀 k383⑱（css-align-3 §9.2 baseline-sharing groups）：行内指定组参与项的
/// 最大共享基线深度——`want_last==false` 取 first 组、`true` 取 last 组；
/// 组内无参与项＝None（定位端按本项所属组取用，本项即参与项故 Some 必达）。
#[inline]
fn group_baseline_max(line: &FlexLine, want_last: bool) -> Option<f32> {
    line.items
        .iter()
        .filter(|child| child_is_baseline_participant(child) && item_baseline_wants_last(child) == want_last)
        .map(|child| child.baseline)
        .fold(None, |acc: Option<f32>, x| Some(acc.map_or(x, |a| a.max(x))))
}

/// 刀 k38453（css-flexbox-1 §8.5 × §2 wrap-reverse）：行内指定组参与项的最大
/// 基线**贡献**（margin-box 外交叉尺寸 − 基线深度，即基线到 margin-box 交叉
/// 终缘距离）——wrap-reverse 翻转臂的组锚量（镜像 [`group_baseline_max`]，
/// 同组过滤、同参与形态）。
#[inline]
fn group_contribution_max(line: &FlexLine, want_last: bool, constants: &AlgoConstants) -> Option<f32> {
    line.items
        .iter()
        .filter(|child| child_is_baseline_participant(child) && item_baseline_wants_last(child) == want_last)
        .map(|child| child.outer_target_size.cross(constants.dir) - child.baseline)
        .fold(None, |acc: Option<f32>, x| Some(acc.map_or(x, |a| a.max(x))))
}

/// Resolve cross-axis `auto` margins.
///
/// # [9.6. Cross-Axis Alignment](https://www.w3.org/TR/css-flexbox-1/#cross-alignment)
///
/// - [**Resolve cross-axis `auto` margins**](https://www.w3.org/TR/css-flexbox-1/#algo-cross-margins).
///   If a flex item has auto cross-axis margins:
///
///   - If its outer cross size (treating those auto margins as zero) is less than the cross size of its flex line,
///     distribute the difference in those sizes equally to the auto margins.
///
///   - Otherwise, if the block-start or inline-start margin (whichever is in the cross axis) is auto, set it to zero.
///     Set the opposite margin so that the outer cross size of the item equals the cross size of its flex line.
#[inline]
fn resolve_cross_axis_auto_margins(flex_lines: &mut [FlexLine], constants: &AlgoConstants) {
    for line in flex_lines {
        let line_cross_size = line.cross_size;
        // 刀 k383⑱（css-align-3 §9.2）：组专属共享基线深度——first/last 组各自
        // 取参与项最大深度；行内混组共享单一 max 会把 last 组成员压到 first 组
        // 深基线下（flex-align-baseline-004 offset 0→119 同源缺陷）。
        let max_first_baseline = group_baseline_max(line, false);
        let max_last_baseline = group_baseline_max(line, true);
        // 刀 k38453：wrap-reverse 翻转臂组锚量（行向基线组贴交叉端用）。
        let max_first_contribution = group_contribution_max(line, false, constants);
        let max_last_contribution = group_contribution_max(line, true, constants);
        // 刀 k38454：列域横排合成组右系组锚量（贴物理右式；左系组 max 即
        // max_first_baseline——收集期合成深度已置 margin.left）。行向恒 None。
        let synth_right_margin_max = if constants.is_row {
            None
        } else {
            line.items
                .iter()
                .filter(|child| child_is_baseline_participant(child))
                .map(|child| child.margin.right)
                .fold(None, |acc: Option<f32>, x| Some(acc.map_or(x, |a| a.max(x))))
        };
        // 刀 k383㉔（css-align-3 §9.2 列域 facing 锚）：竖排项按基线朝向物理侧
        // 分 facing 组（组内共享、跨组不共享——§9.2 兼容规则）。END 组锚 =
        // S − max(outer−depth)（贴右组基线右缘对齐）；START 组锚 = max(depth)
        //（贴左组基线左缘对齐）；wrap-reverse 两组公式互换（锚侧 = facing XOR
        // wrap_reverse，flex-align-baseline-004 12/12 勘形闭合）。auto cross
        // margin 项定位由 margin 分配决定，不进组 max（与 extent 同口径）。
        // 元组位 = (end 朝向项锚, start 朝向项锚)；空组侧 0 仅在无该朝向项时
        // 出现，对齐项必属非空组，所取位结构上恒有效。
        let column_anchors = if column_face_container_eligible(constants) {
            let s = constants.node_inner_size.width.unwrap_or(0.0);
            // 槽存组内 max 原始量（contrib 形先 max 再 S−——max(S−cᵢ)=S−min(c)
            // 语义不同不可先折算），组锚 = 公式(wrap_rev) 后处理、组员只按朝向
            // 分组不随 wrap_rev 换槽。
            let mut end_depth_max: Option<f32> = None; // END 组 max(depth)
            let mut end_contrib_max: Option<f32> = None; // END 组 max(outer − depth)
            let mut start_depth_max: Option<f32> = None; // START 组 max(depth)
            let mut start_contrib_max: Option<f32> = None; // START 组 max(outer − depth)
            for child in line.items.iter() {
                if !child_is_baseline_participant(child)
                    || child.column_baseline_face.is_none()
                    || child.margin_is_auto.cross_start(constants.dir)
                    || child.margin_is_auto.cross_end(constants.dir)
                {
                    continue;
                }
                // 刀 k383㉔：锚几何 outer 用收集期实测 border-box 交叉宽＋margin
                //（margin-box，§9.4/9.6 定位真值）；outer_target_size 在非 stretch
                // 项上继承假想口径（主轴残值，001 div1 94−30=64 → B=136 应 150
                // 实证），仅在未预演项回退。
                let outer = if child.column_measured_cross > 0.0 {
                    child.column_measured_cross + child.margin.cross_axis_sum(constants.dir)
                } else {
                    child.outer_target_size.cross(constants.dir)
                };
                let contribution = outer - child.baseline;
                if column_baseline_faces_end(child) {
                    end_depth_max = Some(end_depth_max.map_or(child.baseline, |m: f32| m.max(child.baseline)));
                    end_contrib_max = Some(end_contrib_max.map_or(contribution, |m: f32| m.max(contribution)));
                } else {
                    start_depth_max = Some(start_depth_max.map_or(child.baseline, |m: f32| m.max(child.baseline)));
                    start_contrib_max = Some(start_contrib_max.map_or(contribution, |m: f32| m.max(contribution)));
                }
            }
            // wrap-reverse 交叉轴反向（css-flexbox-1 §5.3）：组锚**公式形式**互
            // 换（END 组改 max(depth)、START 组改 S−max(contrib)），组员集不变
            //（朝向由 keyword×writing-mode 规格定死）——此前按元组整体互换把
            // 对侧组公式结果发给本组（004 END 项得 START 组 max(depth)=50，
            // 组员未换实证 got=want+5 恒差）。
            let (end_anchor, start_anchor) = if constants.is_wrap_reverse {
                (end_depth_max, start_contrib_max.map(|m| s - m))
            } else {
                (end_contrib_max.map(|m| s - m), start_depth_max)
            };
            Some((end_anchor.unwrap_or(0.0), start_anchor.unwrap_or(0.0)))
        } else {
            None
        };

        for child in line.items.iter_mut() {
            let free_space = line_cross_size - child.outer_target_size.cross(constants.dir);

            if child.margin_is_auto.cross_start(constants.dir) && child.margin_is_auto.cross_end(constants.dir) {
                if constants.is_row {
                    child.margin.top = free_space / 2.0;
                    child.margin.bottom = free_space / 2.0;
                } else {
                    child.margin.left = free_space / 2.0;
                    child.margin.right = free_space / 2.0;
                }
            } else if child.margin_is_auto.cross_start(constants.dir) {
                if constants.is_row {
                    child.margin.top = free_space;
                } else {
                    child.margin.left = free_space;
                }
            } else if child.margin_is_auto.cross_end(constants.dir) {
                if constants.is_row {
                    child.margin.bottom = free_space;
                } else {
                    child.margin.right = free_space;
                }
            } else {
                // 14. Align all flex items along the cross-axis.
                child.offset_cross = align_flex_items_along_cross_axis(
                    child,
                    free_space,
                    max_first_baseline,
                    max_last_baseline,
                    max_first_contribution,
                    max_last_contribution,
                    synth_right_margin_max,
                    column_anchors,
                    constants,
                );
            }
        }
    }
}

/// Align all flex items along the cross-axis.
///
/// # [9.6. Cross-Axis Alignment](https://www.w3.org/TR/css-flexbox-1/#cross-alignment)
///
/// - [**Align all flex items along the cross-axis**](https://www.w3.org/TR/css-flexbox-1/#algo-cross-align) per `align-self`,
///   if neither of the item's cross-axis margins are `auto`.
#[inline]
fn align_flex_items_along_cross_axis(
    child: &FlexItem,
    free_space: f32,
    max_first_baseline: Option<f32>,
    max_last_baseline: Option<f32>,
    max_first_contribution: Option<f32>,
    max_last_contribution: Option<f32>,
    synth_right_margin_max: Option<f32>,
    column_anchors: Option<(f32, f32)>,
    constants: &AlgoConstants,
) -> f32 {
    let cross_axis_should_reverse = constants.is_column && matches!(constants.layout_direction, Direction::Rtl);

    // If align-self uses a "safe" overflow-position keyword and the item would overflow its
    // line cross size, fall back to logical Start to avoid data loss. See CSS Box Alignment 3
    // §4.3 <https://www.w3.org/TR/css-align-3/#overflow-values>. Otherwise, drop the safety
    // field so the match below operates on a bare keyword and stays exhaustive.
    let align_keyword = if child.align_self.is_safe() && free_space < 0.0 {
        AlignItemsKeyword::Start
    } else {
        child.align_self.keyword
    };

    match align_keyword {
        AlignItemsKeyword::Start => {
            if cross_axis_should_reverse {
                free_space
            } else {
                0.0
            }
        }
        // FIXME(css-align-3 §3.4)：in-flow self-start/self-end 应按 **item 自身**
        // 书写模式求轴；taffy 缺 per-item WM 轴映射，先按 Start/End 降级（abspos
        // 静态位臂在 flexbox.rs 中按子 direction 精确解析）。
        AlignItemsKeyword::SelfStart => {
            if cross_axis_should_reverse {
                free_space
            } else {
                0.0
            }
        }
        AlignItemsKeyword::SelfEnd => {
            if cross_axis_should_reverse {
                0.0
            } else {
                free_space
            }
        }
        AlignItemsKeyword::FlexStart => {
            if constants.is_wrap_reverse ^ cross_axis_should_reverse {
                free_space
            } else {
                0.0
            }
        }
        AlignItemsKeyword::End => {
            if cross_axis_should_reverse {
                0.0
            } else {
                free_space
            }
        }
        AlignItemsKeyword::FlexEnd => {
            if constants.is_wrap_reverse ^ cross_axis_should_reverse {
                0.0
            } else {
                free_space
            }
        }
        AlignItemsKeyword::Center => free_space / 2.0,
        // 刀 k383⑱（css-align-3 §4.2/§9.2）：共享定位同式，按本项所属组取组
        // 专属共享基线深度（组内共享、组间独立）；child.baseline 在预演已按
        // 参与形态取 first/last 基线深度。
        AlignItemsKeyword::Baseline | AlignItemsKeyword::LastBaseline => {
            if constants.is_row {
                // 刀 k38456（css-writing-modes-3 §2 行内基向 × css-flexbox-1 §8.5
                // 组锚贴缘）：taffy Row 帧（R6922 CSS column 竖排翻译）行内基向
                // 自底向上（rtl ⊕ sideways-lr）时，k38446 输出侧行内轴镜像把内部
                // cross 两端物理对调，组锚贴缘选择随 effective wrap-reverse
                //（is_wrap_reverse ⊕ inline_up）翻转——multiline-align-self rtl
                // column 族 8 案 wrap expected 30 got 45 / wrap-reverse expected
                // 15 got 0 实证。开关随 ZW_COLUMN_HBASELINE_SYNTH 家族（=0 回
                // legacy 选择）。
                let baseline_anchor_end = if constants.column_baseline_inline_up
                    && *COLUMN_HBASELINE_SYNTH
                {
                    // 行内基向自底向上：effective wrap-reverse ≡ !is_wrap_reverse
                    !constants.is_wrap_reverse
                } else {
                    constants.is_wrap_reverse && *ROW_WRAPREV_BASELINE_FLIP
                };
                // 刀 k38453（css-flexbox-1 §2 wrap-reverse 交换 cross-start/end ×
                // §8.5 组锚贴行交叉起点）：wrap-reverse 行向基线组锚改贴行交叉
                // 终缘——offset = free_space + (外交叉 − 深度) − 组最大贡献
                //（镜像贴起点式 max(深度) − 深度；组锚 = 本组贴缘项的
                // margin-box 终缘与行交叉终缘齐平，组内基线共享不变。
                // flex-item-compressible 页族 multiline-align-self
                // wrap-reverse row 四变体 expected 50 got 35 实证）。
                if baseline_anchor_end {
                    let group_contribution = if item_baseline_wants_last(child) {
                        max_last_contribution
                    } else {
                        max_first_contribution
                    };
                    let contribution =
                        child.outer_target_size.cross(constants.dir) - child.baseline;
                    free_space + contribution - group_contribution.unwrap_or(contribution)
                } else {
                    let group_max = if item_baseline_wants_last(child) {
                        max_last_baseline
                    } else {
                        max_first_baseline
                    };
                    group_max.unwrap_or(child.baseline) - child.baseline
                }
            } else if let (Some(column_anchors), Some(face_end)) = (column_anchors, child.column_baseline_face) {
                // 刀 k383㉔（css-align-3 §9.2 列域基线共享）：同 facing 组内基线
                // x 坐标共享——组锚公式形式在 column_anchors 构造期按 wrap_reverse
                // 互换（组员不随换）；delta = 锚 − 深度（margin-box 左缘口径，
                // 与行向 group_max − baseline 同构）。无导出项已在基线收集期
                // 降级（face 清 None），不会进入本臂。
                let anchor = if face_end { column_anchors.0 } else { column_anchors.1 };
                anchor - child.baseline
            } else if *COLUMN_HBASELINE_SYNTH {
                // 刀 k38454（css-align-3 §9.2 × css-flexbox-1 §8.5 列域横排项）＋
                // 刀 k38455（css-writing-modes-3 §2 转置帧扩展）：合成基线组锚贴
                // **逻辑 cross start**（wrap-reverse 翻转）——XOR=false 贴逻辑
                // 起点、true 贴逻辑终缘；再按容器书写模式折算物理侧：htb 逻辑
                // 起点 = ltr 左 / rtl 右，垂直模式 = 块流起点（v-rl 物理 right /
                // v-lr 物理 left，margin-block-start 已由 writing-mode 物理解析
                // 落同侧，与容器 direction 无关）。贴物理左式 = 左系组 max
                //（收集期合成深度已置 margin.left，复用行向组参）− margin.left；
                // 贴物理右式 = free_space + margin.right − 右系组 max（offset
                // 坐标恒物理左，右系式与 k38453 贡献式同形：contribution = outer
                // − 右系深度 = 左缘到基线距离）。物理侧 = wrap-reverse 翻转 ^
                // 逻辑起点物理镜像（htb：direction；垂直：块流向）；htb 情形与
                // k38454 现行公式恒等（B 族零回归），multiline-align-self
                // column 六变体 + v-rl row 族 8 变体 offsetLeft 实证。
                let cross_start_right = if constants.vertical_writing_mode {
                    constants.vertical_writing_mode_rl
                } else {
                    matches!(constants.layout_direction, Direction::Rtl)
                };
                let anchor_right = constants.is_wrap_reverse ^ cross_start_right;
                if anchor_right {
                    let r = child.margin.right;
                    if constants.vertical_writing_mode_rl {
                        // 刀 k38455（css-writing-modes-3 §2）：v-rl 镜像帧——树级
                        // RL 行序镜像（x' = W − x − w，engine.rs R6922 臂；margin
                        // 槽位不镜像）把「贴逻辑 cross start（v-rl 块流起点物理
                        // 右）」翻成 taffy LR 帧贴左端：组员 border-box 左缘恒 =
                        // 组锚基线镜像位（offset 恒组锚右系深度 synth_max；per-item
                        // 右系 margin 由镜像式 x' = W − x − w − mr 吸收——multiline-align-self 17 i4/i5 offset 5/5 双验证）。v-lr 直帧（无
                        // 镜像）不走本臂——贴右式保持 htb 公式（34/36/42/44
                        // wrap-reverse 50/20 现绿实证）。
                        synth_right_margin_max.unwrap_or(0.0)
                    } else {
                        free_space + r - synth_right_margin_max.unwrap_or(r)
                    }
                } else if constants.vertical_writing_mode_rl {
                    // 刀 k38455：v-rl 镜像帧贴物理左式（wrap-reverse 翻转后逻辑
                    // cross start = 物理左）。镜像桥左锚：物理 border 对齐于行
                    // cross-start（左）缘 + 组深 2·max(ml)（合成基线 = ml，共享
                    // 基线位 m* = E_L + 2·max(ml)，x_i = m* − ml_i），折回 taffy
                    // LR 帧 offset = free + mr + 2·ml − max_first_baseline
                    //（multiline-align-self 18 行1/行2 期望 0/30：offset 20/20 →
                    // 镜像 0/30 实证；v-lr 直帧维持 group_max − baseline）。
                    free_space + child.margin.right + 2.0 * child.margin.left
                        - max_first_baseline.unwrap_or(child.baseline)
                } else {
                    let group_max = if item_baseline_wants_last(child) {
                        max_last_baseline
                    } else {
                        max_first_baseline
                    };
                    group_max.unwrap_or(child.baseline) - child.baseline
                }
            } else {
                // Until we support vertical writing modes, baseline alignment only makes sense if
                // the constants.direction is row, so we treat it as flex-start alignment in columns.
                let baseline_column_should_reverse = cross_axis_should_reverse && !constants.is_wrap;
                if constants.is_wrap_reverse ^ baseline_column_should_reverse {
                    free_space
                } else {
                    0.0
                }
            }
        }
        AlignItemsKeyword::Stretch => {
            if constants.is_wrap_reverse ^ cross_axis_should_reverse {
                free_space
            } else {
                0.0
            }
        }
    }
}

/// Determine the flex container’s used cross size.
///
/// # [9.6. Cross-Axis Alignment](https://www.w3.org/TR/css-flexbox-1/#cross-alignment)
///
/// - [**Determine the flex container’s used cross size**](https://www.w3.org/TR/css-flexbox-1/#algo-cross-container):
///
///     - If the cross size property is a definite size, use that, clamped by the used min and max cross sizes of the flex container.
///
///     - Otherwise, use the sum of the flex lines' cross sizes, clamped by the used min and max cross sizes of the flex container.
#[inline]
#[must_use]
fn determine_container_cross_size(
    flex_lines: &[FlexLine],
    node_size: Size<Option<f32>>,
    constants: &mut AlgoConstants,
) -> f32 {
    let total_cross_axis_gap = sum_axis_gaps(constants.gap.cross(constants.dir), flex_lines.len());
    let total_line_cross_size: f32 = flex_lines.iter().map(|line| line.cross_size).sum::<f32>();

    let padding_border_sum = constants.content_box_inset.cross_axis_sum(constants.dir);
    let cross_scrollbar_gutter = constants.scrollbar_gutter.cross(constants.dir);
    let min_cross_size = constants.min_size.cross(constants.dir);
    let max_cross_size = constants.max_size.cross(constants.dir);
    let outer_container_size = node_size
        .cross(constants.dir)
        .unwrap_or(total_line_cross_size + total_cross_axis_gap + padding_border_sum)
        .maybe_clamp(min_cross_size, max_cross_size)
        .max(padding_border_sum - cross_scrollbar_gutter);
    let inner_container_size = f32_max(outer_container_size - padding_border_sum, 0.0);

    constants.container_size.set_cross(constants.dir, outer_container_size);
    constants
        .inner_container_size
        .set_cross(constants.dir, inner_container_size);

    total_line_cross_size
}

/// Align all flex lines per `align-content`.
///
/// # [9.6. Cross-Axis Alignment](https://www.w3.org/TR/css-flexbox-1/#cross-alignment)
///
/// - [**Align all flex lines**](https://www.w3.org/TR/css-flexbox-1/#algo-line-align) per `align-content`.
#[inline]
fn align_flex_lines_per_align_content(flex_lines: &mut [FlexLine], constants: &AlgoConstants, total_cross_size: f32) {
    let num_lines = flex_lines.len();
    let gap = constants.gap.cross(constants.dir);
    let total_cross_axis_gap = sum_axis_gaps(gap, num_lines);
    let free_space = constants.inner_container_size.cross(constants.dir) - total_cross_size - total_cross_axis_gap;

    let align_content_mode = apply_alignment_fallback(free_space, num_lines, constants.align_content);

    let align_line = |(i, line): (usize, &mut FlexLine)| {
        line.offset_cross = compute_alignment_offset(
            free_space,
            num_lines,
            gap,
            align_content_mode,
            constants.is_wrap_reverse,
            i == 0,
        );
    };

    if constants.is_wrap_reverse {
        flex_lines.iter_mut().rev().enumerate().for_each(align_line);
    } else {
        flex_lines.iter_mut().enumerate().for_each(align_line);
    }
}

/// 刀 k383⑰：flow/block 子布局不产出文本基线（[`LayoutOutput::first_baselines`]
/// 为 `None`）时的合成基线。基线恒为纵轴位置（本引擎只产出 y 基线）：行向项
/// 纵轴＝交叉轴、列向项纵轴＝主轴，两臂同为假想盒高的 `.height` 分量，扣底缘
/// padding/border 得内容底（起点侧 pb 由 baseline_offset 的 inset 项承担）。
/// 旧回退＝当前盒高——stretch 后＝行高，嵌套容器首基线被抬到行底
/// （flex-align-baseline-flex-001 s1 实证：stretch 10px 项 got 45＝15+30
/// 盒底，浏览器 25＝15+10 内容底）。注意假想交叉分量带 `.max(pb 和)` 地板，
/// pb 重且内容高的 auto 项合成值偏保守（近似域，见 FIXME）。
// https://www.w3.org/TR/css-flexbox-1/#flex-baselines
// FIXME(css-flexbox-1 §8.5): flow 布局无行盒模型，文本行真实基线（strut
// ascent）仍缺；空 inline-block 内容形（WPT 基线族主流形态）由本合成覆盖。
#[inline]
fn synthesized_baseline(item: &FlexItem) -> f32 {
    item.hypothetical_inner_size.height - item.padding.bottom - item.border.bottom
}

/// Calculates the layout for a flex-item
#[allow(clippy::too_many_arguments)]
fn calculate_flex_item(
    tree: &mut impl LayoutFlexboxContainer,
    item: &mut FlexItem,
    total_offset_main: &mut f32,
    total_offset_cross: f32,
    line_offset_cross: f32,
    #[cfg(feature = "content_size")] total_content_size: &mut Size<f32>,
    container_size: Size<f32>,
    node_inner_size: Size<Option<f32>>,
    direction: FlexDirection,
    layout_direction: Direction,
) {
    let layout_output = tree.perform_child_layout(
        item.node,
        item.target_size.map(|s| s.into()),
        node_inner_size,
        container_size.map(|s| s.into()),
        SizingMode::ContentSize,
        Line::FALSE,
    );
    let LayoutOutput {
        size,
        #[cfg(feature = "content_size")]
        content_size,
        ..
    } = layout_output;

    let is_rtl_row = direction.is_row() && layout_direction.is_rtl();
    let is_rtl_column = direction.is_column() && layout_direction.is_rtl();
    let main_relative_inset = if is_rtl_row {
        item.inset
            .main_end(direction)
            .or(item.inset.main_start(direction).map(|pos| -pos))
            .unwrap_or(0.0)
    } else {
        item.inset
            .main_start(direction)
            .or(item.inset.main_end(direction).map(|pos| -pos))
            .unwrap_or(0.0)
    };
    let cross_relative_inset = if is_rtl_column {
        item.inset
            .cross_end(direction)
            .map(|pos| -pos)
            .or(item.inset.cross_start(direction))
            .unwrap_or(0.0)
    } else {
        item.inset
            .cross_start(direction)
            .or(item.inset.cross_end(direction).map(|pos| -pos))
            .unwrap_or(0.0)
    };
    let effective_line_offset_cross = if is_rtl_column { 0.0 } else { line_offset_cross };

    let offset_main = if is_rtl_row {
        *total_offset_main - item.offset_main - item.margin.main_end(direction) - main_relative_inset - size.width
    } else {
        *total_offset_main + item.offset_main + item.margin.main_start(direction) + main_relative_inset
    };

    let offset_cross = total_offset_cross
        + item.offset_cross
        + effective_line_offset_cross
        + item.margin.cross_start(direction)
        + cross_relative_inset;

    // 刀 k383⑱（css-align-3 §4.2）：并行为每项合成绝对 last 基线（同 first 通道
    // 坐标系；子项 last 导出优先，缺导出回退 first——单行叶 first≡last——再回退
    // 内容底合成）。§8.5 last 导出与视觉末行回退项消费该值。
    let inner_last_baseline = layout_output
        .last_baselines
        .y
        .or(layout_output.first_baselines.y)
        .unwrap_or_else(|| synthesized_baseline(item));
    if direction.is_row() {
        let baseline_offset_cross =
            total_offset_cross + item.offset_cross + effective_line_offset_cross + item.margin.cross_start(direction);
        let inner_baseline = layout_output
            .first_baselines
            .y
            .unwrap_or_else(|| synthesized_baseline(item));
        item.baseline = baseline_offset_cross + inner_baseline;
        item.last_baseline = baseline_offset_cross + inner_last_baseline;
    } else {
        let baseline_offset_main = *total_offset_main + item.offset_main + item.margin.main_start(direction);
        let inner_baseline = layout_output
            .first_baselines
            .y
            .unwrap_or_else(|| synthesized_baseline(item));
        item.baseline = baseline_offset_main + inner_baseline;
        item.last_baseline = baseline_offset_main + inner_last_baseline;
    }

    let location = if direction.is_row() {
        Point {
            x: offset_main,
            y: offset_cross,
        }
    } else {
        Point {
            x: offset_cross,
            y: offset_main,
        }
    };
    let scrollbar_size = Size {
        width: if item.overflow.y == Overflow::Scroll {
            item.scrollbar_width
        } else {
            0.0
        },
        height: if item.overflow.x == Overflow::Scroll {
            item.scrollbar_width
        } else {
            0.0
        },
    };

    tree.set_unrounded_layout(
        item.node,
        &Layout {
            order: item.order,
            size,
            #[cfg(feature = "content_size")]
            content_size,
            scrollbar_size,
            location,
            padding: item.padding,
            border: item.border,
            margin: item.margin,
        },
    );

    if is_rtl_row {
        *total_offset_main -= item.offset_main + item.margin.main_axis_sum(direction) + size.main(direction);
    } else {
        *total_offset_main += item.offset_main + item.margin.main_axis_sum(direction) + size.main(direction);
    }

    #[cfg(feature = "content_size")]
    {
        let contribution_location = if layout_direction.is_rtl() {
            Point {
                x: container_size.width - (location.x + size.width),
                y: location.y,
            }
        } else {
            location
        };
        *total_content_size = total_content_size.f32_max(compute_content_size_contribution(
            contribution_location,
            size,
            content_size,
            item.overflow,
        ));
    }
}

/// Calculates the layout line
#[allow(clippy::too_many_arguments)]
fn calculate_layout_line(
    tree: &mut impl LayoutFlexboxContainer,
    line: &mut FlexLine,
    total_offset_cross: &mut f32,
    #[cfg(feature = "content_size")] content_size: &mut Size<f32>,
    container_size: Size<f32>,
    node_inner_size: Size<Option<f32>>,
    padding_border: Rect<f32>,
    direction: FlexDirection,
    layout_direction: Direction,
) {
    let mut total_offset_main = if layout_direction.is_rtl() && direction.is_row() {
        container_size.width - padding_border.main_end(direction)
    } else {
        padding_border.main_start(direction)
    };
    let line_offset_cross = line.offset_cross;

    let is_rtl_column = layout_direction.is_rtl() && direction.is_column();
    if is_rtl_column {
        *total_offset_cross -= line_offset_cross + line.cross_size;
    }

    if direction.is_reverse() {
        for item in line.items.iter_mut().rev() {
            calculate_flex_item(
                tree,
                item,
                &mut total_offset_main,
                *total_offset_cross,
                line_offset_cross,
                #[cfg(feature = "content_size")]
                content_size,
                container_size,
                node_inner_size,
                direction,
                layout_direction,
            );
        }
    } else {
        for item in line.items.iter_mut() {
            calculate_flex_item(
                tree,
                item,
                &mut total_offset_main,
                *total_offset_cross,
                line_offset_cross,
                #[cfg(feature = "content_size")]
                content_size,
                container_size,
                node_inner_size,
                direction,
                layout_direction,
            );
        }
    }

    if !is_rtl_column {
        *total_offset_cross += line_offset_cross + line.cross_size;
    }
}

/// Do a final layout pass and collect the resulting layouts.
#[inline]
fn final_layout_pass(
    tree: &mut impl LayoutFlexboxContainer,
    flex_lines: &mut [FlexLine],
    constants: &AlgoConstants,
) -> Size<f32> {
    let mut total_offset_cross = if constants.is_column && constants.layout_direction.is_rtl() {
        constants.container_size.width - constants.content_box_inset.cross_end(constants.dir)
    } else {
        constants.content_box_inset.cross_start(constants.dir)
    };

    #[cfg_attr(not(feature = "content_size"), allow(unused_mut))]
    let mut content_size = Size::ZERO;

    if constants.is_wrap_reverse {
        for line in flex_lines.iter_mut().rev() {
            calculate_layout_line(
                tree,
                line,
                &mut total_offset_cross,
                #[cfg(feature = "content_size")]
                &mut content_size,
                constants.container_size,
                constants.node_inner_size,
                constants.content_box_inset,
                constants.dir,
                constants.layout_direction,
            );
        }
    } else {
        for line in flex_lines.iter_mut() {
            calculate_layout_line(
                tree,
                line,
                &mut total_offset_cross,
                #[cfg(feature = "content_size")]
                &mut content_size,
                constants.container_size,
                constants.node_inner_size,
                constants.content_box_inset,
                constants.dir,
                constants.layout_direction,
            );
        }
    }

    content_size.width += if constants.layout_direction.is_rtl() {
        constants.content_box_inset.left - constants.border.left - constants.scrollbar_gutter.x
    } else {
        constants.content_box_inset.right - constants.border.right - constants.scrollbar_gutter.x
    };
    content_size.height += constants.content_box_inset.bottom - constants.border.bottom - constants.scrollbar_gutter.y;

    content_size
}

/// Perform absolute layout on all absolutely positioned children.
#[inline]
fn perform_absolute_layout_on_absolute_children(
    tree: &mut impl LayoutFlexboxContainer,
    node: NodeId,
    constants: &AlgoConstants,
) -> Size<f32> {
    let container_width = constants.container_size.width;
    let container_height = constants.container_size.height;
    let inset_relative_size =
        constants.container_size - constants.border.sum_axes() - constants.scrollbar_gutter.into();

    #[cfg_attr(not(feature = "content_size"), allow(unused_mut))]
    let mut content_size = Size::ZERO;

    for order in 0..tree.child_count(node) {
        let child = tree.get_child_id(node, order);
        let child_style = tree.get_flexbox_child_style(child);

        // Skip items that are display:none or are not position:absolute
        if child_style.box_generation_mode() == BoxGenerationMode::None || child_style.position() != Position::Absolute
        {
            continue;
        }

        let overflow = child_style.overflow();
        let scrollbar_width = child_style.scrollbar_width();
        let aspect_ratio = child_style.aspect_ratio();
        // 刀 k383⑱：abspos 静态位臂同 items 臂归一——列向容器 last baseline
        // 自动继承回 stretch 代理（gen17 恒等；行向容器 abspos 显式值由
        // converter 直映 END，不经 baseline 形态）。
        let align_self = {
            let align_self = child_style.align_self().unwrap_or(constants.align_items);
            if !constants.is_row && align_self.keyword == AlignItemsKeyword::LastBaseline {
                AlignSelf::STRETCH
            } else {
                align_self
            }
        };
        let margin = child_style
            .margin()
            .map(|margin| margin.resolve_to_option(inset_relative_size.width, |val, basis| tree.calc(val, basis)));
        let padding = child_style
            .padding()
            .resolve_or_zero(Some(inset_relative_size.width), |val, basis| tree.calc(val, basis));
        let border = child_style
            .border()
            .resolve_or_zero(Some(inset_relative_size.width), |val, basis| tree.calc(val, basis));
        let padding_border_sum = (padding + border).sum_axes();
        let box_sizing_adjustment = if child_style.box_sizing() == BoxSizing::ContentBox {
            padding_border_sum
        } else {
            Size::ZERO
        };

        // Resolve inset
        // Insets are resolved against the container size minus border
        let left = child_style
            .inset()
            .left
            .maybe_resolve(inset_relative_size.width, |val, basis| tree.calc(val, basis));
        let right = child_style
            .inset()
            .right
            .maybe_resolve(inset_relative_size.width, |val, basis| tree.calc(val, basis));
        let top = child_style
            .inset()
            .top
            .maybe_resolve(inset_relative_size.height, |val, basis| tree.calc(val, basis));
        let bottom = child_style
            .inset()
            .bottom
            .maybe_resolve(inset_relative_size.height, |val, basis| tree.calc(val, basis));

        // Compute known dimensions from min/max/inherent size styles
        let style_size = child_style
            .size()
            .maybe_resolve(inset_relative_size, |val, basis| tree.calc(val, basis))
            .maybe_apply_aspect_ratio(aspect_ratio)
            .maybe_add(box_sizing_adjustment);
        let min_size = child_style
            .min_size()
            .maybe_resolve(inset_relative_size, |val, basis| tree.calc(val, basis))
            .maybe_apply_aspect_ratio(aspect_ratio)
            .maybe_add(box_sizing_adjustment)
            .or(padding_border_sum.map(Some))
            .maybe_max(padding_border_sum);
        let max_size = child_style
            .max_size()
            .maybe_resolve(inset_relative_size, |val, basis| tree.calc(val, basis))
            .maybe_apply_aspect_ratio(aspect_ratio)
            .maybe_add(box_sizing_adjustment);
        let mut known_dimensions = style_size.maybe_clamp(min_size, max_size);

        // R6919：auto margin 吸收门（见下方 resolved_margin）按「尺寸由样式定谳」
        // 判定——CSS2 §10.3.7 的「width/height auto」特例；下方按双侧 inset 回填
        // width/height 后 known 恒 Some，故先快照。
        let size_from_style = Size {
            width: known_dimensions.width.is_some(),
            height: known_dimensions.height.is_some(),
        };

        // css-align-3 §3.4 self-start/self-end 的解析基准（在 drop 前捕获）：
        // 交叉轴水平时按子元素自身 direction 求边。
        let child_is_rtl = child_style.direction().is_rtl();

        drop(child_style);

        // Fill in width from left/right and reapply aspect ratio if:
        //   - Width is not already known
        //   - Item has both left and right inset properties set
        if let (None, Some(left), Some(right)) = (known_dimensions.width, left, right) {
            let new_width_raw = inset_relative_size.width.maybe_sub(margin.left).maybe_sub(margin.right) - left - right;
            known_dimensions.width = Some(f32_max(new_width_raw, 0.0));
            known_dimensions = known_dimensions
                .maybe_apply_aspect_ratio(aspect_ratio)
                .maybe_clamp(min_size, max_size);
        }

        // Fill in height from top/bottom and reapply aspect ratio if:
        //   - Height is not already known
        //   - Item has both top and bottom inset properties set
        if let (None, Some(top), Some(bottom)) = (known_dimensions.height, top, bottom) {
            let new_height_raw = inset_relative_size
                .height
                .maybe_sub(margin.top)
                .maybe_sub(margin.bottom)
                - top
                - bottom;
            known_dimensions.height = Some(f32_max(new_height_raw, 0.0));
            known_dimensions = known_dimensions
                .maybe_apply_aspect_ratio(aspect_ratio)
                .maybe_clamp(min_size, max_size);
        }
        let measured_size = tree.measure_child_size_both(
            child,
            known_dimensions,
            constants.node_inner_size,
            Size {
                width: AvailableSpace::Definite(container_width.maybe_clamp(min_size.width, max_size.width)),
                height: AvailableSpace::Definite(container_height.maybe_clamp(min_size.height, max_size.height)),
            },
            SizingMode::InherentSize,
            Line::FALSE,
        );
        let final_size = known_dimensions
            .unwrap_or(measured_size)
            .maybe_clamp(min_size, max_size);

        let layout_output = tree.perform_child_layout(
            child,
            final_size.map(Some),
            constants.node_inner_size,
            Size {
                width: AvailableSpace::Definite(container_width.maybe_clamp(min_size.width, max_size.width)),
                height: AvailableSpace::Definite(container_height.maybe_clamp(min_size.height, max_size.height)),
            },
            SizingMode::InherentSize,
            Line::FALSE,
        );

        let non_auto_margin = margin.map(|m| m.unwrap_or(0.0));

        let free_space = Size {
            width: constants.container_size.width - final_size.width - non_auto_margin.horizontal_axis_sum(),
            height: constants.container_size.height - final_size.height - non_auto_margin.vertical_axis_sum(),
        }
        .f32_max(Size::ZERO);

        // Expand auto margins to fill available space
        // R6919（CSS2 §10.3.7 × css-flexbox-1 §4.1 #abspos-items）：flex 容器 abspos
        // 子的 auto margin 按 0，不吸收剩余空间——flex-abspos-staticpos-margin-001/
        // 002/003 语料「"auto" margin ... should be treated as 0」注释＋
        // position-absolute-002 容器 6（margin:auto 静态位期望 (0,0)；top:5;left:5
        // +margin:auto 期望 (5,5)，旧按吸收得 5+40=45）实证。唯保留 CSS2 §10.3.7
        // 「对侧 inset 与尺寸皆 definite」特例的等分吸收（left:0;right:0;width:X;
        // margin:auto 居中惯用法）。
        let resolved_margin = {
            let auto_margin_size = Size {
                width: {
                    let both_inset_definite = left.is_some() && right.is_some() && size_from_style.width;
                    let auto_margin_count = margin.left.is_none() as u8 + margin.right.is_none() as u8;
                    if both_inset_definite && auto_margin_count > 0 {
                        free_space.width / auto_margin_count as f32
                    } else {
                        0.0
                    }
                },
                height: {
                    let both_inset_definite = top.is_some() && bottom.is_some() && size_from_style.height;
                    let auto_margin_count = margin.top.is_none() as u8 + margin.bottom.is_none() as u8;
                    if both_inset_definite && auto_margin_count > 0 {
                        free_space.height / auto_margin_count as f32
                    } else {
                        0.0
                    }
                },
            };

            Rect {
                left: margin.left.unwrap_or(auto_margin_size.width),
                right: margin.right.unwrap_or(auto_margin_size.width),
                top: margin.top.unwrap_or(auto_margin_size.height),
                bottom: margin.bottom.unwrap_or(auto_margin_size.height),
            }
        };

        // Determine flex-relative insets
        let (start_main, end_main) = if constants.is_row { (left, right) } else { (top, bottom) };
        let (start_cross, end_cross) = if constants.is_row { (top, bottom) } else { (left, right) };
        let main_axis_is_horizontal = constants.is_row;
        let cross_axis_is_horizontal = !constants.is_row;
        let main_is_rtl = main_axis_is_horizontal && constants.layout_direction.is_rtl();
        let cross_is_rtl = cross_axis_is_horizontal && constants.layout_direction.is_rtl();
        let main_axis_flex_start_reversed = constants.dir.is_reverse() ^ main_is_rtl;
        let cross_axis_flex_start_reversed = constants.is_wrap_reverse ^ cross_is_rtl;
        let main_start_scrollbar_offset = if main_is_rtl {
            constants.scrollbar_gutter.main(constants.dir)
        } else {
            0.0
        };
        let cross_start_scrollbar_offset = if cross_is_rtl {
            constants.scrollbar_gutter.cross(constants.dir)
        } else {
            0.0
        };
        let main_end_scrollbar_offset = if main_is_rtl {
            0.0
        } else {
            constants.scrollbar_gutter.main(constants.dir)
        };
        let cross_end_scrollbar_offset = if cross_is_rtl {
            0.0
        } else {
            constants.scrollbar_gutter.cross(constants.dir)
        };

        // Apply main-axis alignment
        // let free_main_space = free_space.main(constants.dir) - resolved_margin.main_axis_sum(constants.dir);
        let offset_main = if start_main.is_some() || end_main.is_some() {
            if main_is_rtl && end_main.is_some() {
                constants.container_size.main(constants.dir)
                    - constants.border.main_end(constants.dir)
                    - main_end_scrollbar_offset
                    - final_size.main(constants.dir)
                    - end_main.unwrap_or(0.0)
                    - resolved_margin.main_end(constants.dir)
            } else if let Some(start) = start_main {
                start
                    + constants.border.main_start(constants.dir)
                    + main_start_scrollbar_offset
                    + resolved_margin.main_start(constants.dir)
            } else {
                constants.container_size.main(constants.dir)
                    - constants.border.main_end(constants.dir)
                    - main_end_scrollbar_offset
                    - final_size.main(constants.dir)
                    - end_main.unwrap_or(0.0)
                    - resolved_margin.main_end(constants.dir)
            }
        } else {
            // Stretch is an invalid value for justify_content in the flexbox algorithm, so we
            // treat it as if it wasn't set (and thus we default to FlexStart behaviour).
            //
            // The `safe` overflow-position keyword is intentionally NOT applied here, even when
            // the abs-positioned item would overflow the main axis: Chrome does not apply safe
            // fallback to `justify-content` on absolutely-positioned flex items (only the
            // cross-axis `align-self` does so). Matching the layout authority over a strict
            // spec read keeps gentest fixtures green; reconsider if Chromium changes behavior.
            match (
                constants.justify_content.unwrap_or(JustifyContent::START).keyword(),
                main_axis_flex_start_reversed,
            ) {
                // css-align-3 §5.3：left/right 为物理左/右对齐。inset 访问器为纯
                // 物理轴映射（row→left、column→top），水平主轴两臂即物理边、与
                // direction/flex-direction 无关（justify-content-001/003/004/rtl-001
                // 语料）；垂直主轴按 start 回退（justify-content-005..008 语料
                // left/right 均落块轴起点）；vertical-rl 行（物理垂直主轴）的物理
                // 映射由 postprocess R6915 通道接管，此处中性落主起点。
                (AlignContentKeyword::Left, _) if constants.is_row && !constants.vertical_writing_mode => {
                    constants.content_box_inset.main_start(constants.dir) + resolved_margin.main_start(constants.dir)
                }
                (AlignContentKeyword::Right, _) if constants.is_row && !constants.vertical_writing_mode => {
                    constants.container_size.main(constants.dir)
                        - constants.content_box_inset.main_end(constants.dir)
                        - final_size.main(constants.dir)
                        - resolved_margin.main_end(constants.dir)
                }
                (AlignContentKeyword::Left, _) | (AlignContentKeyword::Right, _) => {
                    constants.content_box_inset.main_start(constants.dir) + resolved_margin.main_start(constants.dir)
                }
                // R6913（css-flexbox-1 §4.1）：abspos 静态位按「唯一 flex item」求位，
                // space-between 单项 ≡ flex-start——须随 `main_axis_flex_start_reversed`
                // 反转端点（此前 `_` 通配恒给主起点，ltr row-reverse 静态位落到左缘）。
                (AlignContentKeyword::SpaceBetween, false)
                | (AlignContentKeyword::Stretch, false)
                | (AlignContentKeyword::FlexStart, false)
                | (AlignContentKeyword::FlexEnd, true) => {
                    constants.content_box_inset.main_start(constants.dir) + resolved_margin.main_start(constants.dir)
                }
                // k341 门（css-writing-modes-3）：垂直书写模式容器的块流方向
                // （vertical-rl/lr 的 rl/lr）未进 taffy 编码，反转端点不可判定——
                // space-between 反转臂退回主起点分支（语料 position-absolute-001
                // cell 74＝vrl ltr column-reverse sb 实证 offsetLeft=0；误走主终点
                // 臂得 -20）。水平容器不受门（htb row-reverse/column-reverse sb
                // 保持主终点臂，001 cell 24/29/34/39 b1 电池 F2P 绿实证）。垂直块
                // 方向接线是 gap C 独立刀面。
                (AlignContentKeyword::SpaceBetween, true) if constants.vertical_writing_mode => {
                    constants.content_box_inset.main_start(constants.dir) + resolved_margin.main_start(constants.dir)
                }
                // css-align-3 §5.3：start/end 为 flow-relative（行内/块轴 start、
                // end）——不随 flex-direction 反转翻边（justify-content-003/004
                // row-reverse 语料 start→左、end→右；justify-content-rtl-001 语料
                // start→右、end→左）；仅 direction 反转分流。垂直主轴 start=
                // 块轴起点（005 语料 start→顶）、end=块轴终点（005 end→底）。
                (AlignContentKeyword::Start, _) if main_is_rtl => {
                    constants.container_size.main(constants.dir)
                        - constants.content_box_inset.main_end(constants.dir)
                        - final_size.main(constants.dir)
                        - resolved_margin.main_end(constants.dir)
                }
                (AlignContentKeyword::Start, _) => {
                    constants.content_box_inset.main_start(constants.dir) + resolved_margin.main_start(constants.dir)
                }
                (AlignContentKeyword::End, _) if main_is_rtl => {
                    constants.content_box_inset.main_start(constants.dir) + resolved_margin.main_start(constants.dir)
                }
                (AlignContentKeyword::End, _) => {
                    constants.container_size.main(constants.dir)
                        - constants.content_box_inset.main_end(constants.dir)
                        - final_size.main(constants.dir)
                        - resolved_margin.main_end(constants.dir)
                }
                (AlignContentKeyword::FlexEnd, false)
                | (AlignContentKeyword::FlexStart, true)
                | (AlignContentKeyword::SpaceBetween, true)
                | (AlignContentKeyword::Stretch, true) => {
                    constants.container_size.main(constants.dir)
                        - constants.content_box_inset.main_end(constants.dir)
                        - final_size.main(constants.dir)
                        - resolved_margin.main_end(constants.dir)
                }
                (AlignContentKeyword::SpaceEvenly, _)
                | (AlignContentKeyword::SpaceAround, _)
                | (AlignContentKeyword::Center, _) => {
                    (constants.container_size.main(constants.dir)
                        + constants.content_box_inset.main_start(constants.dir)
                        - constants.content_box_inset.main_end(constants.dir)
                        - final_size.main(constants.dir)
                        + resolved_margin.main_start(constants.dir)
                        - resolved_margin.main_end(constants.dir))
                        / 2.0
                }
            }
        };

        // Apply cross-axis alignment
        // let free_cross_space = free_space.cross(constants.dir) - resolved_margin.cross_axis_sum(constants.dir);
        let offset_cross = if start_cross.is_some() || end_cross.is_some() {
            if cross_is_rtl && end_cross.is_some() {
                constants.container_size.cross(constants.dir)
                    - constants.border.cross_end(constants.dir)
                    - cross_end_scrollbar_offset
                    - final_size.cross(constants.dir)
                    - end_cross.unwrap_or(0.0)
                    - resolved_margin.cross_end(constants.dir)
            } else if let Some(start) = start_cross {
                start
                    + constants.border.cross_start(constants.dir)
                    + cross_start_scrollbar_offset
                    + resolved_margin.cross_start(constants.dir)
            } else {
                constants.container_size.cross(constants.dir)
                    - constants.border.cross_end(constants.dir)
                    - cross_end_scrollbar_offset
                    - final_size.cross(constants.dir)
                    - end_cross.unwrap_or(0.0)
                    - resolved_margin.cross_end(constants.dir)
            }
        } else {
            let cross_overflows = final_size.cross(constants.dir) + resolved_margin.cross_axis_sum(constants.dir)
                > constants.container_size.cross(constants.dir)
                    - constants.content_box_inset.cross_axis_sum(constants.dir);
            let cross_keyword = resolve_self_alignment_safety(align_self, cross_overflows);
            // css-align-3 §5.3：交叉轴 start/end 为 flow-relative——不随 wrap-reverse
            // 翻边（align-self-002/006 语料 start→交叉正向起点），仅按交叉轴方向
            // 分流（align-self-rtl-003/004 列容器语料 start→行内起点）。baseline
            // 静态位按不可行回退 start（css-align-3 §5.3，vertWM-001 实证）。
            // self-start/self-end 的 child_is_rtl 于上方 drop(child_style) 前捕获。
            match (cross_keyword, cross_axis_flex_start_reversed) {
                // Stretch alignment does not apply to absolutely positioned items
                // See "Example 3" at https://www.w3.org/TR/css-flexbox-1/#abspos-items
                // Note: Stretch should be FlexStart not Start when we support both
                (AlignItemsKeyword::Start, _) if cross_is_rtl => {
                    constants.container_size.cross(constants.dir)
                        - constants.content_box_inset.cross_end(constants.dir)
                        - final_size.cross(constants.dir)
                        - resolved_margin.cross_end(constants.dir)
                }
                (AlignItemsKeyword::Start, _) => {
                    constants.content_box_inset.cross_start(constants.dir) + resolved_margin.cross_start(constants.dir)
                }
                (AlignItemsKeyword::End, _) if cross_is_rtl => {
                    constants.content_box_inset.cross_start(constants.dir) + resolved_margin.cross_start(constants.dir)
                }
                (AlignItemsKeyword::End, _) => {
                    constants.container_size.cross(constants.dir)
                        - constants.content_box_inset.cross_end(constants.dir)
                        - final_size.cross(constants.dir)
                        - resolved_margin.cross_end(constants.dir)
                }
                // css-align-3 §3.4：self-start/self-end 按**子元素自身** direction
                // 求边（交叉轴水平=子行内轴，子 direction 决定起点边；align-self-
                // rtl-003 子 rtl→右、rtl-004 子 ltr→左 实证）。垂直交叉轴=子块轴
                // 起点（horizontal-tb 子恒顶/底），与 direction 无关。不随
                // wrap-reverse 翻边（align-self-002 语料 self-start→顶）。
                (AlignItemsKeyword::SelfStart, _) if cross_axis_is_horizontal && child_is_rtl => {
                    constants.container_size.cross(constants.dir)
                        - constants.content_box_inset.cross_end(constants.dir)
                        - final_size.cross(constants.dir)
                        - resolved_margin.cross_end(constants.dir)
                }
                (AlignItemsKeyword::SelfStart, _) => {
                    constants.content_box_inset.cross_start(constants.dir) + resolved_margin.cross_start(constants.dir)
                }
                (AlignItemsKeyword::SelfEnd, _) if cross_axis_is_horizontal && child_is_rtl => {
                    constants.content_box_inset.cross_start(constants.dir) + resolved_margin.cross_start(constants.dir)
                }
                (AlignItemsKeyword::SelfEnd, _) => {
                    constants.container_size.cross(constants.dir)
                        - constants.content_box_inset.cross_end(constants.dir)
                        - final_size.cross(constants.dir)
                        - resolved_margin.cross_end(constants.dir)
                }
                // baseline 静态位回退 start（flow-relative，同 start 分流）；
                // last baseline 同通道回退（css-align-3 §4.2；abspos 域 last 基线
                // 共享不可行，converter 已按 R6918 映射 END，此臂穷尽性兜底）。
                (AlignItemsKeyword::Baseline | AlignItemsKeyword::LastBaseline, _) if cross_is_rtl => {
                    constants.container_size.cross(constants.dir)
                        - constants.content_box_inset.cross_end(constants.dir)
                        - final_size.cross(constants.dir)
                        - resolved_margin.cross_end(constants.dir)
                }
                (AlignItemsKeyword::Baseline | AlignItemsKeyword::LastBaseline, _) => {
                    constants.content_box_inset.cross_start(constants.dir) + resolved_margin.cross_start(constants.dir)
                }
                (AlignItemsKeyword::Stretch | AlignItemsKeyword::FlexStart, false)
                | (AlignItemsKeyword::FlexEnd, true) => {
                    constants.content_box_inset.cross_start(constants.dir) + resolved_margin.cross_start(constants.dir)
                }
                (AlignItemsKeyword::Stretch | AlignItemsKeyword::FlexStart, true)
                | (AlignItemsKeyword::FlexEnd, false) => {
                    constants.container_size.cross(constants.dir)
                        - constants.content_box_inset.cross_end(constants.dir)
                        - final_size.cross(constants.dir)
                        - resolved_margin.cross_end(constants.dir)
                }
                (AlignItemsKeyword::Center, _) => {
                    (constants.container_size.cross(constants.dir)
                        + constants.content_box_inset.cross_start(constants.dir)
                        - constants.content_box_inset.cross_end(constants.dir)
                        - final_size.cross(constants.dir)
                        + resolved_margin.cross_start(constants.dir)
                        - resolved_margin.cross_end(constants.dir))
                        / 2.0
                }
            }
        };

        let location = match constants.is_row {
            true => Point {
                x: offset_main,
                y: offset_cross,
            },
            false => Point {
                x: offset_cross,
                y: offset_main,
            },
        };
        let scrollbar_size = Size {
            width: if overflow.y == Overflow::Scroll {
                scrollbar_width
            } else {
                0.0
            },
            height: if overflow.x == Overflow::Scroll {
                scrollbar_width
            } else {
                0.0
            },
        };
        tree.set_unrounded_layout(
            child,
            &Layout {
                order: order as u32,
                size: final_size,
                #[cfg(feature = "content_size")]
                content_size: layout_output.content_size,
                scrollbar_size,
                location,
                padding,
                border,
                margin: resolved_margin,
            },
        );

        #[cfg(feature = "content_size")]
        {
            let size_content_size_contribution = Size {
                width: match overflow.x {
                    Overflow::Visible => f32_max(final_size.width, layout_output.content_size.width),
                    _ => final_size.width,
                },
                height: match overflow.y {
                    Overflow::Visible => f32_max(final_size.height, layout_output.content_size.height),
                    _ => final_size.height,
                },
            };
            if size_content_size_contribution.has_non_zero_area() {
                let absolute_area_offset = Point {
                    x: constants.border.left
                        + if constants.layout_direction.is_rtl() {
                            constants.scrollbar_gutter.x
                        } else {
                            0.0
                        },
                    y: constants.border.top,
                };
                let relative_location = Point {
                    x: location.x - absolute_area_offset.x,
                    y: location.y - absolute_area_offset.y,
                };
                let content_size_contribution = Size {
                    width: if constants.layout_direction.is_rtl() {
                        let overflow_extra_width =
                            f32_max(size_content_size_contribution.width - final_size.width, 0.0);
                        f32_max(inset_relative_size.width - relative_location.x, 0.0) + overflow_extra_width
                    } else {
                        relative_location.x + size_content_size_contribution.width
                    },
                    height: relative_location.y + size_content_size_contribution.height,
                };
                content_size = content_size.f32_max(content_size_contribution);
            }
        }
    }

    content_size
}

/// Computes the total space taken up by gaps in an axis given:
///   - The size of each gap
///   - The number of items (children or flex-lines) between which there are gaps
#[inline(always)]
fn sum_axis_gaps(gap: f32, num_items: usize) -> f32 {
    // Gaps only exist between items, so...
    if num_items <= 1 {
        // ...if there are less than 2 items then there are no gaps
        0.0
    } else {
        // ...otherwise there are (num_items - 1) gaps
        gap * (num_items - 1) as f32
    }
}

// ZW-K38317 钉测：flex 容器首基线三面（css-flexbox-1 §8.5：反向视觉首选择＋
// 无行盒项基线内容合成＋容器基线去双计）。断言真值＝§8.5 布局几何手工推导，
// 与 flex-align-baseline-flex-001 s1/s7 浏览器实证同形（探针页
// zz-k38317-probe-*.html 双臂 14/14＋8/8 已验）。公开 Layout 不暴露基线，
// 断言走基线对齐子项 location（WPT offset-y 同构语义）；每钉至少一断言
// 区分旧实现（旧码对应位置 35/55/55，见各钉注释）。
#[cfg(test)]
mod k38317_baseline_pins {
    use crate::TaffyTree;
    use crate::geometry::{Rect, Size};
    use crate::style::{AlignItems, AvailableSpace, Display, FlexDirection, LengthPercentage, Style};
    use crate::style_helpers::{auto, length};
    use crate::tree::MeasureBaselines;

    fn all_sides(v: f32) -> Rect<LengthPercentage> {
        Rect {
            left: length(v),
            right: length(v),
            top: length(v),
            bottom: length(v),
        }
    }

    fn fixed_leaf(width: f32, height: f32) -> Style {
        Style {
            display: Display::Flex,
            size: Size {
                width: length(width),
                height: length(height),
            },
            ..Default::default()
        }
    }

    /// 基线对齐 flex 行容器（§8.5 容器首基线的激发上下文）。
    fn baseline_row(width: f32, height: f32) -> Style {
        Style {
            display: Display::Flex,
            size: Size {
                width: length(width),
                height: length(height),
            },
            align_items: Some(AlignItems::BASELINE),
            ..Default::default()
        }
    }

    /// 刀 k383⑰（合成）：无行盒项基线取内容底而非 stretch 后盒高。内层行两
    /// auto 高叶被 30px 项撑起行高、10px 项 stretch 到 30：内层首基线＝首项
    /// 内容底 10＋pb 起点内缩 15＝25（flex-001 s1 形；旧码取 stretch 后盒高
    /// ＝45）。外层行叶被对齐到 25−10＝15（旧码 45−10＝35）。
    #[test]
    fn k38317_stretch_item_container_baseline_uses_content_height() {
        let mut taffy: TaffyTree<()> = TaffyTree::new();
        let a1 = taffy
            .new_leaf(Style {
                display: Display::Flex,
                size: Size {
                    width: length(20.0_f32),
                    height: auto(),
                },
                ..Default::default()
            })
            .unwrap();
        let a2 = taffy
            .new_leaf(Style {
                display: Display::Flex,
                size: Size {
                    width: length(20.0_f32),
                    height: auto(),
                },
                ..Default::default()
            })
            .unwrap();
        let inner = taffy
            .new_with_children(
                Style {
                    display: Display::Flex,
                    size: Size {
                        width: auto(),
                        height: auto(),
                    },
                    padding: all_sides(10.0),
                    border: all_sides(5.0),
                    ..Default::default()
                },
                &[a1, a2],
            )
            .unwrap();
        let leaf = taffy.new_leaf(fixed_leaf(20.0, 10.0)).unwrap();
        let root = taffy
            .new_with_children(baseline_row(200.0, 100.0), &[leaf, inner])
            .unwrap();

        taffy
            .compute_layout_with_measure(
                root,
                Size {
                    width: AvailableSpace::Definite(200.0),
                    height: AvailableSpace::Definite(100.0),
                },
                move |_, _, node, _, _| {
                    if node == a1 {
                        (
                            Size {
                                width: 20.0,
                                height: 10.0,
                            },
                            MeasureBaselines::NONE,
                        )
                    } else if node == a2 {
                        (
                            Size {
                                width: 20.0,
                                height: 30.0,
                            },
                            MeasureBaselines::NONE,
                        )
                    } else {
                        (Size::ZERO, MeasureBaselines::NONE)
                    }
                },
            )
            .unwrap();

        assert_eq!(taffy.layout(inner).unwrap().location.y, 0.0);
        assert_eq!(taffy.layout(leaf).unwrap().location.y, 15.0);
    }

    /// 刀 k383⑰（选择）：column-reverse 无基线共享项时回退视觉轴起点侧＝末
    /// DOM 项（顶端 C2，基线＝free space 10 沉底后 25＋30＝55；flex-001 s7
    /// 形）。旧码 column 恒短路取 items[0]＝底部 C1（55+10＝65）。外层行叶
    /// 被对齐到 55−10＝45（旧码 65−10＝55）。
    #[test]
    fn k38317_column_reverse_baseline_takes_visual_start_item() {
        let mut taffy: TaffyTree<()> = TaffyTree::new();
        let c1 = taffy.new_leaf(fixed_leaf(10.0, 10.0)).unwrap();
        let c2 = taffy.new_leaf(fixed_leaf(10.0, 30.0)).unwrap();
        let inner = taffy
            .new_with_children(
                Style {
                    display: Display::Flex,
                    flex_direction: FlexDirection::ColumnReverse,
                    size: Size {
                        width: length(40.0_f32),
                        height: length(80.0_f32),
                    },
                    padding: all_sides(10.0),
                    border: all_sides(5.0),
                    ..Default::default()
                },
                &[c1, c2],
            )
            .unwrap();
        let leaf = taffy.new_leaf(fixed_leaf(20.0, 10.0)).unwrap();
        let root = taffy
            .new_with_children(baseline_row(200.0, 100.0), &[leaf, inner])
            .unwrap();

        taffy
            .compute_layout(
                root,
                Size {
                    width: AvailableSpace::Definite(200.0),
                    height: AvailableSpace::Definite(100.0),
                },
            )
            .unwrap();

        assert_eq!(taffy.layout(inner).unwrap().location.y, 0.0);
        assert_eq!(taffy.layout(leaf).unwrap().location.y, 45.0);
    }

    /// 刀 k383⑰（去双计）：child.baseline 已含对齐偏移 offset_cross（基线
    /// 对齐行中＝max_baseline−自身），容器基线直接采用；旧码再叠一次
    /// offset_cross（内层 e1：20+45＝65）。内层行 e1/e2 基线共享（10/30，
    /// 行基线 45）：新码内层首基线＝e1 对齐后基线 45；外层行叶被对齐到
    /// 45−10＝35（旧码 65−10＝55）。flex-001 s1 两项形。
    #[test]
    fn k38317_container_baseline_no_offset_double_count() {
        let mut taffy: TaffyTree<()> = TaffyTree::new();
        let e1 = taffy.new_leaf(fixed_leaf(20.0, 10.0)).unwrap();
        let e2 = taffy.new_leaf(fixed_leaf(20.0, 30.0)).unwrap();
        let inner = taffy
            .new_with_children(
                Style {
                    display: Display::Flex,
                    size: Size {
                        width: auto(),
                        height: auto(),
                    },
                    align_items: Some(AlignItems::BASELINE),
                    padding: all_sides(10.0),
                    border: all_sides(5.0),
                    ..Default::default()
                },
                &[e1, e2],
            )
            .unwrap();
        let leaf = taffy.new_leaf(fixed_leaf(20.0, 10.0)).unwrap();
        let root = taffy
            .new_with_children(baseline_row(200.0, 100.0), &[leaf, inner])
            .unwrap();

        taffy
            .compute_layout(
                root,
                Size {
                    width: AvailableSpace::Definite(200.0),
                    height: AvailableSpace::Definite(100.0),
                },
            )
            .unwrap();

        assert_eq!(taffy.layout(inner).unwrap().location.y, 0.0);
        assert_eq!(taffy.layout(leaf).unwrap().location.y, 35.0);
    }
}

// ZW-K38318 钉测：flex last 基线通道（css-align-3 §4.2 last-baseline 共享参
// 与＋css-flexbox-1 §8.5 last 导出／wrap-reverse 视觉序行选择）。断言真值＝
// 布局几何手工推导；公开 Layout 不暴露基线，断言走基线对齐子项 location
// （WPT offset-y 同构语义）；每钉至少一断言区分旧实现（旧码对应位置见各钉
// 注释：last 参与项按 first 深度共享＝L.y 0；wrap-reverse 首行按索引序＝探针
// y 30）。
#[cfg(test)]
mod k38318_last_baseline_pins {
    use crate::TaffyTree;
    use crate::geometry::{Rect, Size};
    use crate::style::{AlignItems, AvailableSpace, Display, FlexDirection, FlexWrap, LengthPercentage, Style};
    use crate::style_helpers::{auto, length};

    fn all_sides(v: f32) -> Rect<LengthPercentage> {
        Rect {
            left: length(v),
            right: length(v),
            top: length(v),
            bottom: length(v),
        }
    }

    fn fixed_leaf(width: f32, height: f32) -> Style {
        Style {
            display: Display::Flex,
            size: Size {
                width: length(width),
                height: length(height),
            },
            ..Default::default()
        }
    }

    /// last 基线共享 flex 行容器（css-align-3 §4.2 `last baseline`）。
    fn last_baseline_row(width: f32, height: f32) -> Style {
        Style {
            display: Display::Flex,
            size: Size {
                width: length(width),
                height: length(height),
            },
            align_items: Some(AlignItems::LAST_BASELINE),
            ..Default::default()
        }
    }

    /// 刀 k383⑱（last 深度）：last 基线共享项取项 **last** 基线深度定位。
    /// 嵌套列容器 N（n1 10 高＋n2 30 高，无内缩）first 导出＝n1 内容底 10、
    /// last 导出＝视觉末项 n2 绝对基线 10+30＝40（§8.5 last 臂）。last 行共
    /// 享行基线＝max(10, 40)＝40：探针叶 L（自身叶级 last≡first≡10）被压到
    /// 40−10＝30（旧形——last 参与按 first 深度共享——两基线同 10，L.y＝0）。
    #[test]
    fn k38318_last_baseline_sharing_uses_last_depth() {
        let mut taffy: TaffyTree<()> = TaffyTree::new();
        let n1 = taffy.new_leaf(fixed_leaf(20.0, 10.0)).unwrap();
        let n2 = taffy.new_leaf(fixed_leaf(20.0, 30.0)).unwrap();
        let nested = taffy
            .new_with_children(
                Style {
                    display: Display::Flex,
                    flex_direction: FlexDirection::Column,
                    size: Size {
                        width: auto(),
                        height: auto(),
                    },
                    ..Default::default()
                },
                &[n1, n2],
            )
            .unwrap();
        let probe = taffy.new_leaf(fixed_leaf(20.0, 10.0)).unwrap();
        let root = taffy
            .new_with_children(last_baseline_row(200.0, 100.0), &[probe, nested])
            .unwrap();

        taffy
            .compute_layout(
                root,
                Size {
                    width: AvailableSpace::Definite(200.0),
                    height: AvailableSpace::Definite(100.0),
                },
            )
            .unwrap();

        assert_eq!(taffy.layout(nested).unwrap().location.y, 0.0);
        assert_eq!(taffy.layout(probe).unwrap().location.y, 30.0);
    }

    /// 刀 k383⑱（§8.5 视觉序）：wrap-reverse 行选择按视觉序——交叉序翻转后
    /// 视觉首行＝末索引行。W（宽 50 wrap-reverse，a 10 高/b 30 高两行）：b 行
    /// （索引 1）视觉在顶、a 行视觉在底（行偏移 30）。容器首基线导出＝视觉
    /// 首行（索引 1）唯一项 b＝30（旧形——恒取索引 0 行——＝a＝30+10＝40）。
    /// 外层基线行（探针基线 10）max(30,10)＝30：探针 y＝30−10＝20（旧形 40−10
    /// ＝30）。
    #[test]
    fn k38318_wrap_reverse_first_baseline_takes_visual_first_line() {
        let mut taffy: TaffyTree<()> = TaffyTree::new();
        let a = taffy.new_leaf(fixed_leaf(20.0, 10.0)).unwrap();
        let b = taffy.new_leaf(fixed_leaf(20.0, 30.0)).unwrap();
        let wrapped = taffy
            .new_with_children(
                Style {
                    display: Display::Flex,
                    flex_direction: FlexDirection::Row,
                    flex_wrap: FlexWrap::WrapReverse,
                    size: Size {
                        width: length(50.0_f32),
                        height: auto(),
                    },
                    padding: all_sides(0.0),
                    ..Default::default()
                },
                &[a, b],
            )
            .unwrap();
        let probe = taffy.new_leaf(fixed_leaf(20.0, 10.0)).unwrap();
        let root = taffy
            .new_with_children(last_baseline_row(200.0, 100.0), &[probe, wrapped])
            .unwrap();

        taffy
            .compute_layout(
                root,
                Size {
                    width: AvailableSpace::Definite(200.0),
                    height: AvailableSpace::Definite(100.0),
                },
            )
            .unwrap();

        assert_eq!(taffy.layout(wrapped).unwrap().location.y, 0.0);
        assert_eq!(taffy.layout(probe).unwrap().location.y, 20.0);
    }
}

// ZW-K38320 钉测：§8.5 步骤 2 导出（css-flexbox-1 §8.5 first/last main-axis
// baseline set 步骤 2——startmost 行无 first 共享项时取 last 共享组共享基线、
// endmost 行无 last 共享项时取 first 共享组共享基线）。断言真值＝WPT
// flex-align-baseline-flex-003 浏览器期望值算术复刻（2 行 wrap：L0 [10,30,50]
// 高 50、L1 [60,40,20] 高 60，行距 gap 10）；公开 Layout 不暴露基线，断言走
// 基线对齐子项 location（WPT offset-y 同构语义）；每钉至少一断言区分旧实现
// （旧码跳过步骤 2 直落步骤 3/4 回退，读非参与项基线：探针 y 18/88）。
#[cfg(test)]
mod k38320_step2_baseline_export_pins {
    use crate::TaffyTree;
    use crate::geometry::{Rect, Size};
    use crate::style::{AlignItems, AvailableSpace, Display, FlexWrap, LengthPercentage, LengthPercentageAuto, Style};
    use crate::style_helpers::{auto, length};

    fn all_sides(v: f32) -> Rect<LengthPercentage> {
        Rect {
            left: length(v),
            right: length(v),
            top: length(v),
            bottom: length(v),
        }
    }

    fn margin_block(v: f32) -> Rect<LengthPercentageAuto> {
        Rect {
            left: length(0.0_f32),
            right: length(0.0_f32),
            top: length(v),
            bottom: length(v),
        }
    }

    fn fixed_leaf(taffy: &mut TaffyTree<()>, size: f32) -> crate::tree::NodeId {
        taffy
            .new_leaf(Style {
                size: Size {
                    width: length(size),
                    height: length(size),
                },
                ..Default::default()
            })
            .unwrap()
    }

    /// flex-003 形内层：宽 170（内容 140）wrap、padding 10 border 5 gap 10、
    /// 六项 10/30/50/60/40/20（30/40 带 margin-block 10px 显式 self_kw）。
    fn inner_wrap(taffy: &mut TaffyTree<()>, wrap: FlexWrap, self_kw: AlignItems) -> crate::tree::NodeId {
        let mut items = Vec::new();
        for (fs, explicit) in [
            (10.0_f32, false),
            (30.0, true),
            (50.0, false),
            (60.0, false),
            (40.0, true),
            (20.0, false),
        ] {
            let child = fixed_leaf(taffy, fs);
            let style = if explicit {
                Style {
                    margin: margin_block(10.0),
                    align_self: Some(self_kw),
                    ..Default::default()
                }
            } else {
                Style::default()
            };
            items.push(taffy.new_with_children(style, &[child]).unwrap());
        }
        taffy
            .new_with_children(
                Style {
                    display: Display::Flex,
                    flex_wrap: wrap,
                    size: Size {
                        width: length(170.0_f32),
                        height: auto(),
                    },
                    padding: all_sides(10.0),
                    border: all_sides(5.0),
                    gap: length(10.0),
                    ..Default::default()
                },
                &items,
            )
            .unwrap()
    }

    /// §8.5 形外层：first/last 基线行（内容 200，padding 10 border 3），探针
    /// 叶 20×20 + inner。
    fn baseline_row(
        taffy: &mut TaffyTree<()>,
        kw: AlignItems,
        inner: crate::tree::NodeId,
    ) -> (crate::tree::NodeId, crate::tree::NodeId) {
        let probe = fixed_leaf(taffy, 20.0);
        let root = taffy
            .new_with_children(
                Style {
                    display: Display::Flex,
                    align_items: Some(kw),
                    size: Size {
                        width: length(230.0_f32),
                        height: auto(),
                    },
                    padding: all_sides(10.0),
                    border: all_sides(3.0),
                    ..Default::default()
                },
                &[probe, inner],
            )
            .unwrap();
        (root, probe)
    }

    /// 刀 k383⑳b（首导出步骤 2）：外层 first 基线、inner L0 仅含 **last** 共
    /// 享项（30px 项 last 基线深度 10+30＝40）——容器首基线＝该组共享基线 40
    /// （css-flexbox-1 §8.5 步骤 2）。外层行基线＝max(20, 15+40)＝68：探针
    /// y＝68−20＝48（旧形——回退读 10px 非参与项基线 10——＝18）。
    #[test]
    fn k38320_first_export_from_last_baseline_group() {
        let mut taffy: TaffyTree<()> = TaffyTree::new();
        let inner = inner_wrap(&mut taffy, FlexWrap::Wrap, AlignItems::LAST_BASELINE);
        let (root, probe) = baseline_row(&mut taffy, AlignItems::BASELINE, inner);

        taffy
            .compute_layout(
                root,
                Size {
                    width: AvailableSpace::Definite(230.0),
                    height: AvailableSpace::Definite(800.0),
                },
            )
            .unwrap();

        assert_eq!(taffy.layout(inner).unwrap().location.y, 13.0);
        assert_eq!(taffy.layout(probe).unwrap().location.y, 48.0);
    }

    /// 刀 k383⑳b（last 导出步骤 2 对称）：外层 last 基线、inner endmost 行
    /// L1（top 60）仅含 **first** 共享项（40px 项 first 基线深度 10+40＝50，
    /// 绝对 60+50＝110）——容器末基线＝该组共享基线 110（css-flexbox-1 §8.5
    /// last 步骤 2）。外层行基线＝max(20, 15+110)＝138：探针 y＝118（旧形——
    /// 回退读 20px 非参与项绝对 last 基线 80——＝88）。
    #[test]
    fn k38320_last_export_from_first_baseline_group() {
        let mut taffy: TaffyTree<()> = TaffyTree::new();
        let inner = inner_wrap(&mut taffy, FlexWrap::Wrap, AlignItems::BASELINE);
        let (root, probe) = baseline_row(&mut taffy, AlignItems::LAST_BASELINE, inner);

        taffy
            .compute_layout(
                root,
                Size {
                    width: AvailableSpace::Definite(230.0),
                    height: AvailableSpace::Definite(800.0),
                },
            )
            .unwrap();

        assert_eq!(taffy.layout(inner).unwrap().location.y, 13.0);
        assert_eq!(taffy.layout(probe).unwrap().location.y, 118.0);
    }
}
