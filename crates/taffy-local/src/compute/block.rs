//! Computes the CSS block layout algorithm in the case that the block container being laid out contains only block-level boxes
use crate::geometry::{Line, Point, Rect, Size};
use crate::style::{AvailableSpace, CoreStyle, LengthPercentageAuto, Overflow, Position};
use crate::style_helpers::TaffyMaxContent;
use crate::tree::{CollapsibleMarginSet, Layout, LayoutInput, LayoutOutput, RunMode, SizingMode};
use crate::tree::{LayoutPartialTree, LayoutPartialTreeExt, NodeId};
use crate::util::MaybeMath;
use crate::util::debug::debug_log;
use crate::util::sys::Vec;
use crate::util::sys::f32_max;
use crate::util::{MaybeResolve, ResolveOrZero};
use crate::{
    BlockContainerStyle, BlockItemStyle, BoxGenerationMode, BoxSizing, Direction, LayoutBlockContainer, RequestedAxis,
    TextAlign,
};

#[cfg(feature = "float_layout")]
use super::float::{ContentSlot, FloatContext, FloatIntrinsicWidthCalculator};
#[cfg(feature = "float_layout")]
use crate::{Clear, Float, FloatDirection};

/// R5211（CSS2 §8.3.1 × §9.5.1）：float 子不阻断父盒 collapse-through
///（kill-switch `ZW_FLOAT_CHILD_COLLAPSE_THROUGH=0` 回退，default-on）。
#[cfg(feature = "float_layout")]
static FLOAT_CHILD_COLLAPSE_THROUGH: std::sync::LazyLock<bool> =
    std::sync::LazyLock::new(|| std::env::var("ZW_FLOAT_CHILD_COLLAPSE_THROUGH").as_deref() != Ok("0"));

/// R5281（CSS2 §8.3.1 × §17.5.1）：table-cell 立独立格式化上下文——子代 margin
/// 不与 cell 自身折叠，cell 高度须含末子 bottom margin（margin-collapse-110/111）。
///（kill-switch `ZW_CELL_MARGIN_ISOLATE=0` 回退，default-on）。
static CELL_MARGIN_ISOLATE: std::sync::LazyLock<bool> =
    std::sync::LazyLock::new(|| std::env::var("ZW_CELL_MARGIN_ISOLATE").as_deref() != Ok("0"));

/// R5293（CSS2 §8.3.1 × §17.5.1）：table box 仅 bottom 侧 margin 隔离——caption
/// margin-top 照常塌出表顶，margin-bottom 留盒内。ZW 表几何（R3813）已把
/// caption margin-bottom 计入表高，塌穿链再溢出即双计（margin-applies-to-015，
/// 表 item bottom_margin PL=50 vs CS=0 不对称被 R5293 重算采信现形）。
///（kill-switch `ZW_TABLE_MARGIN_END_ISOLATE=0` 回退，default-on）。
static TABLE_MARGIN_END_ISOLATE: std::sync::LazyLock<bool> =
    std::sync::LazyLock::new(|| std::env::var("ZW_TABLE_MARGIN_END_ISOLATE").as_deref() != Ok("0"));

/// R5293（CSS2 §10.5）：auto 高 abs 盒的高度来自内容（§10.6.4），不得作为
/// 子代百分比高的解析基——包含块高依赖内容时子代 `height:<percentage>`
/// 计算为 auto，末子 bottom margin 借 collapse-through 计入 abs 盒高
///（child-bottom-margin-in-unresolvable-percentage-height）。
///（kill-switch `ZW_ABSPOS_AUTO_H_PCT_BASE=0` 回退，default-on）。
static ABSPOS_AUTO_H_PCT_BASE: std::sync::LazyLock<bool> =
    std::sync::LazyLock::new(|| std::env::var("ZW_ABSPOS_AUTO_H_PCT_BASE").as_deref() != Ok("0"));

/// k38407（css-sizing-3 §5.2 × CSS2 §10.3.9）：叶型行内级原子盒（inline-block
/// 族）免收父块 stretch known 宽——width:auto = shrink-to-fit =
/// min(max(min-content, available), max-content)，非父块 fill。豁免仅
/// PerformLayout（摆放域）且排除替换元素（§10.3.2 固有尺寸链）。
///（kill-switch `ZW_INLINE_LEVEL_FIT_CONTENT=0` 回退 R6921 原域，default-on）。
static INLINE_LEVEL_FIT_CONTENT: std::sync::LazyLock<bool> =
    std::sync::LazyLock::new(|| std::env::var("ZW_INLINE_LEVEL_FIT_CONTENT").as_deref() != Ok("0"));

/// 替换元素百分比 max-width 的 min-content 贡献（kill-switch
/// `ZW_REPLACED_PCT_MAX_WIDTH=0` 回退：不定宽时仍用固有 definite 宽）。
static REPLACED_PCT_MAX_WIDTH: std::sync::LazyLock<bool> =
    std::sync::LazyLock::new(|| std::env::var("ZW_REPLACED_PCT_MAX_WIDTH").as_deref() != Ok("0"));

/// ZW R5416（CSS2 §8.3.1）：纯行内级子容器父子塌穿禁用开关（kill-switch
/// `ZW_INLINE_CHILD_NO_COLLAPSE=0` 回退旧行为，default-on）。
static INLINE_CHILD_NO_COLLAPSE: std::sync::LazyLock<bool> =
    std::sync::LazyLock::new(|| std::env::var("ZW_INLINE_CHILD_NO_COLLAPSE").as_deref() != Ok("0"));

/// Context for positioning Block and Float boxes within a Block Formatting Context
pub struct BlockFormattingContext {
    /// The float positioning context that handles positioning floats within this Block Formatting Context
    #[cfg(feature = "float_layout")]
    float_context: FloatContext,
}

impl Default for BlockFormattingContext {
    fn default() -> Self {
        Self {
            #[cfg(feature = "float_layout")]
            float_context: FloatContext::new(),
        }
    }
}

impl BlockFormattingContext {
    /// Create a new `BlockFormattingContext` with the specified width constraint
    pub fn new() -> Self {
        Default::default()
    }

    /// Create an initial `BlockContext` for this `BlockFormattingContext`
    pub fn root_block_context(&mut self) -> BlockContext<'_> {
        BlockContext {
            bfc: self,
            y_offset: 0.0,
            insets: [0.0, 0.0],
            content_box_insets: [0.0, 0.0],
            float_content_contribution: 0.0,
            is_root: true,
        }
    }
}

/// Context for each individual Block within a Block Formatting Context
///
/// Contains a mutable reference to the BlockFormattingContext + block-specific data
pub struct BlockContext<'bfc> {
    /// A mutable reference to the root BlockFormatttingContext that this BlockContext belongs to
    bfc: &'bfc mut BlockFormattingContext,
    /// The y-offset of the border-top of the block node, relative to the to the border-top of the
    /// root node of the Block Formatting Context it belongs to.
    y_offset: f32,
    /// The x-inset of the border-box in from each side of the block node, relative to the root node of the Block Formatting Context it belongs to.
    insets: [f32; 2],
    /// The x-insets of the content box
    content_box_insets: [f32; 2],
    /// The height that floats take up in the element
    float_content_contribution: f32,
    /// Whether the node is the root of the Block Formatting Context is belongs to.
    is_root: bool,
}

impl BlockContext<'_> {
    /// Create a sub-`BlockContext` for a child block node
    pub fn sub_context(&mut self, additional_y_offset: f32, insets: [f32; 2]) -> BlockContext<'_> {
        let insets = [self.insets[0] + insets[0], self.insets[1] + insets[1]];
        BlockContext {
            bfc: self.bfc,
            y_offset: self.y_offset + additional_y_offset,
            insets,
            content_box_insets: insets,
            float_content_contribution: 0.0,
            is_root: false,
        }
    }

    /// Returns whether this block is the root block of it's Block Formatting Context
    pub fn is_bfc_root(&self) -> bool {
        self.is_root
    }
}

#[cfg(feature = "float_layout")]
impl BlockContext<'_> {
    /// Set the width of the overall Block Formatting Context. This is used to resolve positions
    /// that are relative to the right of the context such as right-floated boxes.
    ///
    /// Sub-blocks within a Block Formatting Context should use the `Self::sub_context` method to create
    /// a sub-`BlockContext` with `insets` instead.
    pub fn set_width(&mut self, available_width: f32) {
        self.bfc.float_context.set_width(available_width);
    }

    /// Set the x-axis content-box insets of the `BlockContext`. These are the difference between the border-box
    /// and the content-box of the box (padding + border + scrollbar_gutter).
    pub fn apply_content_box_inset(&mut self, content_box_x_insets: [f32; 2]) {
        self.content_box_insets[0] = self.insets[0] + content_box_x_insets[0];
        self.content_box_insets[1] = self.insets[1] + content_box_x_insets[1];
    }

    /// Whether the float context contains any floats
    #[inline(always)]
    pub fn has_floats(&self) -> bool {
        self.bfc.float_context.has_floats()
    }

    /// Whether the float context contains any floats that extend to or below min_y
    #[inline(always)]
    pub fn has_active_floats(&self, min_y: f32) -> bool {
        self.bfc.float_context.has_active_floats(min_y + self.y_offset)
    }

    /// Position a floated box with the context
    pub fn place_floated_box(
        &mut self,
        floated_box: Size<f32>,
        min_y: f32,
        direction: FloatDirection,
        clear: Clear,
    ) -> Point<f32> {
        let mut pos = self.bfc.float_context.place_floated_box(
            floated_box,
            min_y + self.y_offset,
            self.content_box_insets,
            direction,
            clear,
        );
        pos.y -= self.y_offset;
        pos.x -= self.insets[0];

        self.float_content_contribution = self.float_content_contribution.max(pos.y + floated_box.height);

        pos
    }

    /// Search a space suitable for laying out non-floated content into
    pub fn find_content_slot(&self, min_y: f32, clear: Clear, after: Option<usize>) -> ContentSlot {
        let mut slot =
            self.bfc
                .float_context
                .find_content_slot(min_y + self.y_offset, self.content_box_insets, clear, after);
        slot.y -= self.y_offset;
        slot.x -= self.insets[0];
        slot
    }

    /// Get the bottom of lowest relevant float for the specific clear property
    pub fn cleared_threshold(&self, clear: Clear) -> Option<f32> {
        self.bfc
            .float_context
            .cleared_threshold(clear)
            .map(|threshold| threshold - self.y_offset)
    }

    /// Update the height that descendent floats with the height that floats consume
    /// within a particular child
    fn add_child_floated_content_height_contribution(&mut self, child_contribution: f32) {
        self.float_content_contribution = self.float_content_contribution.max(child_contribution);
    }

    /// Returns the height that descendent floats consume
    pub fn floated_content_height_contribution(&self) -> f32 {
        self.float_content_contribution
    }
}

#[cfg(not(feature = "float_layout"))]
impl BlockContext<'_> {
    #[inline(always)]
    /// Returns the height that descendent floats consume (always 0.0 when the float feature is disabled)
    fn float_content_contribution(&self) -> f32 {
        0.0
    }
}

use super::common::alignment::{apply_alignment_fallback, compute_alignment_offset};
#[cfg(feature = "content_size")]
use super::common::content_size::compute_content_size_contribution;

/// Per-child data that is accumulated and modified over the course of the layout algorithm
struct BlockItem {
    /// The identifier for the associated node
    node_id: NodeId,

    /// The "source order" of the item. This is the index of the item within the children iterator,
    /// and controls the order in which the nodes are placed
    order: u32,

    /// Items that are tables don't have stretch sizing applied to them
    is_table: bool,

    /// Whether the child is a non-independent block or inline node
    is_in_same_bfc: bool,

    /// ZW R5281：立独立格式化上下文、margin 与子代隔离的盒（table-cell）。
    /// 摆放仍走 is_in_same_bfc 路径，仅折叠旗标传 Line::FALSE（CSS2 §8.3.1）。
    margins_isolated: bool,

    /// ZW R5293：仅 bottom 侧 margin 隔离的盒（table box）——子首 margin 仍
    /// 塌出顶（Line.start=TRUE），末 margin 留盒内（Line.end=FALSE，§8.3.1）。
    margins_end_isolated: bool,

    /// ZW R5416（CSS2 §8.3.1）：该 item 自身为行内级原子（inline-block 族，taffy
    /// 侧已块化 Block）。其垂直 margin 不并入父容器塌穿集——父容器全部 in-flow
    /// item 均行内级时父子塌穿整体禁用。
    is_inline_level: bool,

    /// ZW k38407（CSS2 §10.3.2）：替换元素（img/iframe/canvas/video/embed/object/
    /// applet/audio，tree.rs apply_replaced_element_sizing 置位）——width:auto 走
    /// 固有尺寸链，不行内级叶盒 shrink-to-fit 豁免（§10.3.9 shrink-to-fit 限
    /// non-replaced；kill-switch 世界 R5078=0 的 iframe 旧 stretch 域亦靠此保持）。
    is_replaced: bool,

    /// 替换元素的 max-width 是百分比。不定宽 min-content 下该百分比循环，
    /// 不能把 R2428 写入的固有 definite 宽直接当作贡献。
    max_width_is_percent: bool,

    /// ZW R6921：该 item 为行内级 flex/grid 容器（inline-flex/inline-grid 块化前
    /// 原始 display）。不把父块流 stretch 宽当 known 传下（CSS2 §10.3.5 收缩适配
    /// fit-content）——stretch known 与宿主 fit-content 缩盒脱钩时 flex 对齐
    /// free_space 基失真（inline-flexbox-wrap-vertically-width-calculation 实证
    /// known 784 ≠ used 110）。
    is_inline_flex_grid: bool,

    /// ZW R6922（css-writing-modes-3 §5.2 + §7.1）：该 item 为正交 flex/grid 根
    /// （htb 父块 + vertical 写向 flex 容器）。不把父块流 stretch 宽当 known 传下
    /// ——正交子盒块轴 extent = fit-content，主轴（翻译后物理横）须 indefinite
    /// （percent flex-basis → content；definite → 0% 解析塌 0）。
    is_orthogonal_flex_grid: bool,

    #[cfg(feature = "float_layout")]
    /// The `float` style of the node
    float: Float,
    #[cfg(feature = "float_layout")]
    /// The `clear` style of the node
    clear: Clear,

    /// The base size of this item
    size: Size<Option<f32>>,
    /// The minimum allowable size of this item
    min_size: Size<Option<f32>>,
    /// The maximum allowable size of this item
    max_size: Size<Option<f32>>,

    /// The overflow style of the item
    overflow: Point<Overflow>,
    /// The width of the item's scrollbars (if it has scrollbars)
    scrollbar_width: f32,

    /// The position style of the item
    position: Position,
    /// The final offset of this item
    inset: Rect<LengthPercentageAuto>,
    /// The margin of this item
    margin: Rect<LengthPercentageAuto>,
    /// The margin of this item
    padding: Rect<f32>,
    /// The margin of this item
    border: Rect<f32>,
    /// The sum of padding and border for this item
    padding_border_sum: Size<f32>,

    /// The computed border box size of this item
    computed_size: Size<f32>,
    /// The computed "static position" of this item. The static position is the position
    /// taking into account padding, border, margins, and scrollbar_gutters but not inset
    static_position: Point<f32>,
    /// Whether margins can be collapsed through this item
    can_be_collapsed_through: bool,
    /// ZW R4465：子样式 `pct_base_inline_is_height` 的随身副本（item margin 在
    /// 主循环解析时需要；§7.2 vm 包含块百分比基）。
    pct_base_height: bool,

    /// Pending layout for in-flow non-floated items. Held back from `set_unrounded_layout` so the
    /// post-loop `align-content` pass in `compute_inner` can shift `location.y` before commit.
    final_layout: Option<Layout>,
}

/// Computes the layout of [`LayoutPartialTree`] according to the block layout algorithm
pub fn compute_block_layout(
    tree: &mut impl LayoutBlockContainer,
    node_id: NodeId,
    inputs: LayoutInput,
    block_ctx: Option<&mut BlockContext<'_>>,
) -> LayoutOutput {
    let LayoutInput {
        known_dimensions,
        parent_size,
        run_mode,
        ..
    } = inputs;
    let style = tree.get_block_container_style(node_id);

    // Pull these out earlier to avoid borrowing issues
    let overflow = style.overflow();
    let is_scroll_container = overflow.x.is_scroll_container() || overflow.y.is_scroll_container();
    let aspect_ratio = style.aspect_ratio();
    // ZW R4465：vm 包含块的子，margin/padding 百分比基 = 父 CB 物理高（§7.2）。
    let pct_side_basis = if style.pct_base_inline_is_height() {
        parent_size.height
    } else {
        parent_size.width
    };
    let padding = style
        .padding()
        .resolve_or_zero(pct_side_basis, |val, basis| tree.calc(val, basis));
    let border = style
        .border()
        .resolve_or_zero(parent_size.width, |val, basis| tree.calc(val, basis));
    let padding_border_size = (padding + border).sum_axes();
    let box_sizing_adjustment = if style.box_sizing() == BoxSizing::ContentBox {
        padding_border_size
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
        style
            .size()
            .maybe_resolve(parent_size, |val, basis| tree.calc(val, basis))
            .maybe_apply_aspect_ratio(aspect_ratio)
            .maybe_add(box_sizing_adjustment)
            .maybe_clamp(min_size, max_size)
    } else {
        Size::NONE
    };

    drop(style);

    // If both min and max in a given axis are set and max <= min then this determines the size in that axis
    let min_max_definite_size = min_size.zip_map(max_size, |min, max| match (min, max) {
        (Some(min), Some(max)) if max <= min => Some(min),
        _ => None,
    });

    let styled_based_known_dimensions = known_dimensions
        .or(min_max_definite_size)
        .or(clamped_style_size)
        .maybe_max(padding_border_size);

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

    // Unwrap the block formatting context if one was passed, or else create a new one
    debug_log!("BLOCK");
    match block_ctx {
        Some(inherited_bfc) if !is_scroll_container => compute_inner(
            tree,
            node_id,
            LayoutInput {
                known_dimensions: styled_based_known_dimensions,
                ..inputs
            },
            inherited_bfc,
        ),
        _ => {
            let mut root_bfc = BlockFormattingContext::new();
            let mut root_ctx = root_bfc.root_block_context();
            compute_inner(
                tree,
                node_id,
                LayoutInput {
                    known_dimensions: styled_based_known_dimensions,
                    ..inputs
                },
                &mut root_ctx,
            )
        }
    }
}

/// Computes the layout of [`LayoutBlockContainer`] according to the block layout algorithm
fn compute_inner(
    tree: &mut impl LayoutBlockContainer,
    node_id: NodeId,
    inputs: LayoutInput,
    #[allow(unused_mut)] mut block_ctx: &mut BlockContext<'_>,
) -> LayoutOutput {
    let LayoutInput {
        known_dimensions,
        parent_size,
        available_space,
        run_mode,
        vertical_margins_are_collapsible,
        line_clamp_budget: inherited_line_clamp_budget,
        ..
    } = inputs;

    let style = tree.get_block_container_style(node_id);
    let raw_padding = style.padding();
    let raw_border = style.border();
    let raw_margin = style.margin();
    let aspect_ratio = style.aspect_ratio();
    // ZW R4465：vm 包含块的子，padding/margin 百分比基 = 父 CB 物理高（§7.2）。
    // flag 提前捕捉（style 代理在 drop(style) 后不可用，:5xx inset 分支复用）。
    let pct_base_is_height = style.pct_base_inline_is_height();
    // 刀 k383㉕ R6925：交换帧容器旗同样提前捕捉（基线链落位换算轴，:6xx 传入
    // perform_final——style 代理借用 tree，不能活到 &mut tree 调用点）。
    let container_vertical = style.container_vertical_writing_mode();
    // 刀 k383㉘ R6928：clamp 行预算同样提前捕捉（同款 style 代理存活约束，:6xx
    // 传入 perform_final 切片基线链）。刀 k383㉙ R6929：嵌套链经 inputs 继承父
    // 链剩余预算，与自身 clamp 取 min（内层钳制为准；只有继承时照用继承值）。
    // 刀 k383㉜ R6933：切片链门放行 v-lr 转置帧——dump 实证 vlr/vrl 转置帧坐
    // 标同构（行柱均沿帧 y 自起点正向推进，line-clamp-003 lc spans y=10,50,90
    // 与 002 驻留形一致），镜像只在 engine 物理提取层；行主门/驻留边界/预算
    // 下传全帧级通用（门化简为有预算即切片）。
    let line_clamp_budget = match (style.line_clamp_max_lines(), inherited_line_clamp_budget) {
        (Some(own), Some(inherited)) => Some(own.min(inherited)),
        (own, inherited) => own.or(inherited),
    };
    let pct_side_basis = if pct_base_is_height {
        parent_size.height
    } else {
        parent_size.width
    };
    let padding = raw_padding.resolve_or_zero(pct_side_basis, |val, basis| tree.calc(val, basis));
    let border = raw_border.resolve_or_zero(parent_size.width, |val, basis| tree.calc(val, basis));
    let direction = style.direction();

    // Scrollbar gutters are reserved when the `overflow` property is set to `Overflow::Scroll`.
    // However, the axis are switched (transposed) because a node that scrolls vertically needs
    // *horizontal* space to be reserved for a scrollbar
    let scrollbar_gutter = {
        let offsets = style.overflow().transpose().map(|overflow| match overflow {
            Overflow::Scroll => style.scrollbar_width(),
            _ => 0.0,
        });
        match direction {
            Direction::Ltr => Rect {
                top: 0.0,
                left: 0.0,
                right: offsets.x,
                bottom: offsets.y,
            },
            Direction::Rtl => Rect {
                top: 0.0,
                left: offsets.x,
                right: 0.0,
                bottom: offsets.y,
            },
        }
    };
    let padding_border = padding + border;
    let padding_border_size = padding_border.sum_axes();
    let content_box_inset = padding_border + scrollbar_gutter;

    // Apply content box inset
    #[cfg(feature = "float_layout")]
    block_ctx.apply_content_box_inset([content_box_inset.left, content_box_inset.right]);

    let box_sizing_adjustment = if style.box_sizing() == BoxSizing::ContentBox {
        padding_border_size
    } else {
        Size::ZERO
    };
    let size = style
        .size()
        .maybe_resolve(parent_size, |val, basis| tree.calc(val, basis))
        .maybe_apply_aspect_ratio(aspect_ratio)
        .maybe_add(box_sizing_adjustment);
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

    // css-sizing-4: a definite size in one axis transfers through `aspect-ratio`
    // to make the other definite. Deriving it from `known_dimensions` self-gates
    // the transfer — a block parent fills an axis only when it's a real
    // constraint (e.g. the stretched width at final layout) and leaves it None
    // while probing intrinsic sizes, so measure passes stay content-based. Only a
    // newly-filled axis is adopted (and clamped); an incoming known size is left
    // as the parent resolved it (re-clamping would undo padding/border overrides).
    let known_dimensions = {
        let derived = known_dimensions
            .maybe_apply_aspect_ratio(aspect_ratio)
            .maybe_clamp(min_size, max_size);
        Size {
            width: known_dimensions.width.or(derived.width),
            height: known_dimensions.height.or(derived.height),
        }
    };
    let container_content_box_size = known_dimensions.maybe_sub(content_box_inset.sum_axes());

    let overflow = style.overflow();
    let is_scroll_container = overflow.x.is_scroll_container() || overflow.y.is_scroll_container();

    // Determine margin collapsing behaviour
    let mut own_margins_collapse_with_children = Line {
        start: vertical_margins_are_collapsible.start
            && !is_scroll_container
            && style.position() == Position::Relative
            && padding.top == 0.0
            && border.top == 0.0,
        end: vertical_margins_are_collapsible.end
            && !is_scroll_container
            && style.position() == Position::Relative
            && padding.bottom == 0.0
            && border.bottom == 0.0
            && size.height.is_none(),
    };
    let has_styles_preventing_being_collapsed_through = !style.is_block()
        || block_ctx.is_bfc_root()
        || is_scroll_container
        || style.position() == Position::Absolute
        || padding.top > 0.0
        || padding.bottom > 0.0
        || border.top > 0.0
        || border.bottom > 0.0
        || matches!(size.height, Some(h) if h > 0.0)
        || matches!(min_size.height, Some(h) if h > 0.0);

    let text_align = style.text_align();
    let align_content = style.align_content();
    // R5468：竖排容器块轴 margin 不与子代折叠旗标（converter 按「自身 writing-mode
    // 竖排」置位；取值须在 drop(style) 前）。
    let vm_block_margins_stay_inside = style.block_margins_stay_inside();
    drop(style);

    // 1. Generate items
    let mut items = generate_item_list(tree, node_id, container_content_box_size);

    // R5416（CSS2 §8.3.1）：全部 in-flow item 均为行内级原子（inline-block 族，
    // 纯行内内容容器——文本子不入 taffy item 表）且存在非零垂直 margin 时，
    // 父子 margin 塌穿整体禁用。行内级盒的垂直 margin「不与任何盒折叠」（§8.3.1
    // 明文），不得借首/末塌穿集借道容器外溢（旧径逐级上提污染祖先链：
    // inline-block-non-replaced-height-002 的 48px margin 泄到父/祖父 → abspos
    // 锚随链错位）。塌穿禁用后原子 margin 留在自身槽位（槽高 = mt+h+mb，
    // bottom 集计入容器内容高 = 既有 else 分支），容器输出 margin 回归自身
    // 声明值。margin 全零臂为几何 no-op 特意豁免——塌穿与不塌穿几何恒等，
    // 免触发无谓行为面（body 级全行内子布局形态维持，R5416 corpus A/B 实证
    // border-shape-geometry-box 假绿保真）。kill-switch
    // `ZW_INLINE_CHILD_NO_COLLAPSE=0` 恢复旧行为（OFF 精确回退由 corpus A/B
    // 双窗覆盖）。
    if *INLINE_CHILD_NO_COLLAPSE {
        let has_inflow = items.iter().any(|item| item.position != Position::Absolute);
        let all_inflow_inline = has_inflow
            && items
                .iter()
                .all(|item| item.position == Position::Absolute || item.is_inline_level);
        let any_vert_margin = items.iter().any(|item| {
            (item.position != Position::Absolute) && (!item.margin.top.0.is_zero() || !item.margin.bottom.0.is_zero())
        });
        if all_inflow_inline && any_vert_margin {
            own_margins_collapse_with_children = Line::FALSE;
        }
    }

    // R5468（chrome vrl 块流塌穿模型）：竖排书写模式容器（taffy 交换帧）的块轴
    // margin 不与子代折叠——首子 start-margin / 末子 end-margin 留容器 extent 内
    //（y_margin_offset / bottom_y_margin_offset 既有 else 分支），容器输出
    // top/bottom margin 集仅含自身声明值。chrome oracle（2026-12-05 pmprobe2/4，
    // chrome 157 --headless=new 800×600）：vrl shrink 容器 extent=Σ 子 margin-box
    //（two-kid ml:40 → outer 120 = 50+30+40、k[70..120] k2[40..70]）、body 链零
    // 位移；旧径首子块轴 margin 经转置塌穿集泄入未换轴 htb 祖先链成物理位移
    //（mlpx：body/outer mt=40 幻影，chrome y=0）。兄弟间 gap 塌穿不受影响
    //（active_collapsible_margin_set 机制原样）。
    // kill-switch `ZW_VM_MARGIN_INSIDE=0` 回退（converter 不置位即精确旧径，
    // 此处无独立开关——旗标缺省 false 时本分支 no-op）。
    if vm_block_margins_stay_inside {
        own_margins_collapse_with_children = Line::FALSE;
    }

    // 2. Compute container width
    let container_outer_width = known_dimensions.width.unwrap_or_else(|| {
        let available_width = available_space.width.maybe_sub(content_box_inset.horizontal_axis_sum());
        let intrinsic_width = determine_content_based_container_width(tree, &items, available_width)
            + content_box_inset.horizontal_axis_sum();
        // R5063（css-flexbox-1 §9.2）：flex base size 探针（flex_base_probe）不应用被测
        // 节点自身的 min/max 钳——min_height 经 aspect-ratio 摊到 min_width 的传递钳会把
        // cross max-content 测量从内容宽抬到 min（flex-aspect-ratio-038：1px 内容测 100）。
        if inputs.flex_base_probe {
            intrinsic_width.max(padding_border_size.width)
        } else {
            intrinsic_width
                .maybe_clamp(min_size.width, max_size.width)
                .maybe_max(Some(padding_border_size.width))
        }
    });

    // Short-circuit if computing size and both dimensions known
    if let (RunMode::ComputeSize, Some(container_outer_height)) = (run_mode, known_dimensions.height) {
        return LayoutOutput::from_outer_size(Size {
            width: container_outer_width,
            height: container_outer_height,
        });
    }

    // We can also short-circuit if the width is known and only the width has been requested.
    if run_mode == RunMode::ComputeSize && inputs.axis == RequestedAxis::Horizontal {
        return LayoutOutput::from_outer_size(Size {
            width: container_outer_width,
            height: 0.0,
        });
    }

    let container_percentage_resolution_height = known_dimensions
        .height
        .or(size.height.maybe_max(min_size.height))
        .or(min_size.height);

    // 3. Perform final item layout and return content height
    // ZW R4465：vm 包含块时 padding 基 = 父 CB 物理高（parent_size.height，§7.2；
    // htb 沿用仓内既有 own-outer-width 口径不动）。
    let resolved_padding = if pct_base_is_height {
        raw_padding.resolve_or_zero(parent_size.height, |val, basis| tree.calc(val, basis))
    } else {
        raw_padding.resolve_or_zero(Some(container_outer_width), |val, basis| tree.calc(val, basis))
    };
    let resolved_border = raw_border.resolve_or_zero(Some(container_outer_width), |val, basis| tree.calc(val, basis));
    let resolved_content_box_inset = resolved_padding + resolved_border + scrollbar_gutter;
    #[cfg_attr(not(feature = "content_size"), allow(unused_mut))]
    #[cfg_attr(not(feature = "content_size"), allow(unused_mut))]
    let (mut inflow_content_size, mut intrinsic_outer_height, first_child_top_margin_set, last_child_bottom_margin_set, first_inflow_baseline, last_inflow_baseline, clamp_lines_consumed) =
        perform_final_layout_on_in_flow_children(
            tree,
            run_mode,
            &mut items,
            container_outer_width,
            container_percentage_resolution_height,
            content_box_inset,
            resolved_content_box_inset,
            text_align,
            direction,
            own_margins_collapse_with_children,
            block_ctx,
            container_vertical,
            line_clamp_budget,
        );

    // Root BFCs contain floats
    #[cfg(feature = "float_layout")]
    if block_ctx.is_bfc_root() || is_scroll_container {
        intrinsic_outer_height = intrinsic_outer_height.max(block_ctx.floated_content_height_contribution());
    }

    let container_outer_height = known_dimensions
        .height
        .unwrap_or({
            // R5063：flex base size 探针跳过自身 min/max 高钳（同上方宽臂；column item
            // 的 main 测量路径——min-height 不得抬 base）。
            let intrinsic = intrinsic_outer_height;
            if inputs.flex_base_probe {
                intrinsic.max(padding_border_size.height)
            } else {
                intrinsic.maybe_clamp(min_size.height, max_size.height)
            }
        })
        .maybe_max(Some(padding_border_size.height));
    let final_outer_size = Size {
        width: container_outer_width,
        height: container_outer_height,
    };

    // Apply `align-content` to in-flow non-floated items if requested. The per-item layouts were
    // held back in `item.final_layout` so that this step can shift `location.y` before tree commit.
    //
    // For block layout the entire stack of in-flow children is treated as a single alignment
    // subject. That means distribution keywords (`space-between`, `space-around`,
    // `space-evenly`, `stretch`) must invoke the single-subject fallback unconditionally —
    // which is what passing `num_items = 1` to `apply_alignment_fallback` does. The whole
    // group then shifts by one offset, with zero inter-item gap.
    if let Some(align_content) = align_content {
        let container_inner_height = container_outer_height - resolved_content_box_inset.vertical_axis_sum();
        let inflow_content_height = intrinsic_outer_height - resolved_content_box_inset.vertical_axis_sum();
        let free_space = container_inner_height - inflow_content_height;
        let any_in_flow = items.iter().any(|item| item.final_layout.is_some());
        if any_in_flow {
            let keyword = apply_alignment_fallback(free_space, 1, align_content);
            let group_offset = compute_alignment_offset(free_space, 1, 0.0, keyword, false, true);
            for item in items.iter_mut() {
                if let Some(layout) = item.final_layout.as_mut() {
                    layout.location.y += group_offset;
                }
            }

            #[cfg(feature = "content_size")]
            {
                inflow_content_size = Size::ZERO;
                for item in items.iter() {
                    if let Some(layout) = item.final_layout.as_ref() {
                        inflow_content_size = inflow_content_size.f32_max(compute_content_size_contribution(
                            layout.location
                                + Point {
                                    x: -resolved_content_box_inset.left,
                                    y: -resolved_content_box_inset.top,
                                },
                            layout.size,
                            layout.content_size,
                            item.overflow,
                        ));
                    }
                }
            }
        }
    }

    // Short-circuit if computing size
    if run_mode == RunMode::ComputeSize {
        return LayoutOutput::from_outer_size(final_outer_size);
    }

    // Commit deferred in-flow layouts to the tree. Floated items already wrote their own layouts.
    for item in items.iter() {
        if let Some(layout) = item.final_layout.as_ref() {
            tree.set_unrounded_layout(item.node_id, layout);
        }
    }

    // 4. Layout absolutely positioned children
    let absolute_position_inset = resolved_border + scrollbar_gutter;
    let absolute_position_area = final_outer_size - absolute_position_inset.sum_axes();
    let absolute_position_offset = Point {
        x: absolute_position_inset.left,
        y: absolute_position_inset.top,
    };
    let absolute_content_size = perform_absolute_layout_on_absolute_children(
        tree,
        &items,
        absolute_position_area,
        absolute_position_offset,
        direction,
    );

    // 5. Perform hidden layout on hidden children
    let len = tree.child_count(node_id);
    for order in 0..len {
        let child = tree.get_child_id(node_id, order);
        let child_style = tree.get_block_child_style(child);
        if child_style.box_generation_mode() == BoxGenerationMode::None {
            drop(child_style);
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

    // 7. Determine whether this node can be collapsed through
    let all_in_flow_children_can_be_collapsed_through = items
        .iter()
        .all(|item| item.position == Position::Absolute || item.can_be_collapsed_through);
    let can_be_collapsed_through =
        !has_styles_preventing_being_collapsed_through && all_in_flow_children_can_be_collapsed_through;

    #[cfg_attr(not(feature = "content_size"), allow(unused_variables))]
    let content_size = inflow_content_size.f32_max(absolute_content_size);

    LayoutOutput {
        size: final_outer_size,
        #[cfg(feature = "content_size")]
        content_size,
        // ZW R6922G9（csswg-drafts#7660 chrome 判读）：滚动容器（overflow 非
        // visible）基线 = 首流内子真实基线 clamp 到自身边框盒 [0, height]——
        // chrome 全谱实证（flex-align-baseline-overflow-001/003 六目标）：盒内
        // 原样（45/75）、负基线钳 0（margin-block-start:-200 把首行基线拉出盒上
        // 缘）、越下缘钳盒高（+200 形态钳 110=盒高）。first_inflow_baseline 已
        // 为容器 border-box 相对（:1519 记录点），clamp 后符合 taffy 约定
        //（flexbox.rs baseline.unwrap_or(height) + margin.top = margin 外缘距）。
        // ZW R6922G10（css-flexbox-1 §8.5 + CSS2 §10.8.1 链）：非滚动块容器
        // 全量导出首流内子链基线（正值不再置 NONE）——chrome 模型：基线组内
        // 容器 item 基线 = 首流内子基线递归（div > 空 inline-block span →
        // span 底缘）。此前正值置 NONE 使 flex 层 unwrap_or(height) 以盒底
        // 合成：多子堆叠形态（overflow-001 div = 两 span 40 高、链基线 20）
        // 组基线落第二行、同线项错推 +80（key5 P2F 实证）。波及面 = 容器
        // item 的基线组对齐从盒底合成改真实链基线，全量电池 recon vs HEAD
        // 裁决（键级 F2P/P2F 双向）；负值照旧导出（flex 层 G9 clamp →
        // FLEX_START 排除语义不变）。FIXME :1519 销案。
        first_baselines: match first_inflow_baseline {
            Some(y) => {
                if is_scroll_container {
                    Point {
                        x: None,
                        y: Some(y.clamp(0.0, final_outer_size.height)),
                    }
                } else {
                    Point { x: None, y: Some(y) }
                }
            }
            None => Point::NONE,
        },
        // 刀 k383㉕ R6925：块布局 last 基线链导出（css-align-3 §4.2）——末流内子
        // last 基线按最终落位换算（:1538 首链同构）；scroll 容器钳制与 first 链
        // 同源（§8.5 导出基线不外泄 border box）。无流内子/子无基线维持 None，
        // 消费方回退 first_baselines（单行形态 first≡last 恒等）。
        last_baselines: match last_inflow_baseline {
            Some(y) => {
                if is_scroll_container {
                    Point {
                        x: None,
                        y: Some(y.clamp(0.0, final_outer_size.height)),
                    }
                } else {
                    Point { x: None, y: Some(y) }
                }
            }
            None => Point::NONE,
        },
        column_cross_size: None,
        // 刀 k383㉙ R6929：切片链可见行数回报（min(自见行, 预算)）——父 clamp
        // 链按此递减剩余预算（非切片链 None，父按盒计数）。
        lines_consumed: clamp_lines_consumed,
        top_margin: if own_margins_collapse_with_children.start {
            first_child_top_margin_set
        } else {
            // ZW R4465：vm 包含块的子，margin 百分比基 = 父 CB 物理高（§7.2）。
            let margin_top = raw_margin
                .top
                .resolve_or_zero(pct_side_basis, |val, basis| tree.calc(val, basis));
            CollapsibleMarginSet::from_margin(margin_top)
        },
        bottom_margin: if own_margins_collapse_with_children.end {
            last_child_bottom_margin_set
        } else {
            let margin_bottom = raw_margin
                .bottom
                .resolve_or_zero(pct_side_basis, |val, basis| tree.calc(val, basis));
            CollapsibleMarginSet::from_margin(margin_bottom)
        },
        margins_can_collapse_through: can_be_collapsed_through,
    }
}

/// Create a `Vec` of `BlockItem` structs where each item in the `Vec` represents a child of the current node
#[inline]
fn generate_item_list(
    tree: &impl LayoutBlockContainer,
    node: NodeId,
    node_inner_size: Size<Option<f32>>,
) -> Vec<BlockItem> {
    tree.child_ids(node)
        .map(|child_node_id| (child_node_id, tree.get_block_child_style(child_node_id)))
        .filter(|(_, style)| style.box_generation_mode() != BoxGenerationMode::None)
        .enumerate()
        .map(|(order, (child_node_id, child_style))| {
            let aspect_ratio = child_style.aspect_ratio();
            // ZW R4465：vm 包含块的子，padding 百分比四侧全按基高（§7.2）。
            // vm 基 = 父 content box 物理高。htb 臂 R-k510 刀⑧（CSS2 §8.2 +
            // css-writing-modes-3 §7.2）：padding % 四侧恒对包含块宽，物理
            // top/bottom 亦然——Rect-vs-Size 按轴分把 top/bottom 对 CB 高解
            //（auto 高 → None → 0，percent-padding-vlr-003/vrl-002 病灶，
            // 纯 taffy 探针直证；布局值经 set_unrounded_layout 全量回写）。
            let child_pct_h = child_style.pct_base_inline_is_height();
            let child_pct_basis = if child_pct_h {
                Size {
                    width: node_inner_size.height,
                    height: node_inner_size.height,
                }
            } else {
                Size {
                    width: node_inner_size.width,
                    height: node_inner_size.width,
                }
            };
            let padding = child_style
                .padding()
                .resolve_or_zero(child_pct_basis, |val, basis| tree.calc(val, basis));
            let border = child_style
                .border()
                .resolve_or_zero(node_inner_size, |val, basis| tree.calc(val, basis));
            let pb_sum = (padding + border).sum_axes();
            let box_sizing_adjustment = if child_style.box_sizing() == BoxSizing::ContentBox {
                pb_sum
            } else {
                Size::ZERO
            };

            let position = child_style.position();
            let overflow = child_style.overflow();

            #[cfg(feature = "float_layout")]
            let float = child_style.float();
            #[cfg(feature = "float_layout")]
            let is_not_floated = float == Float::None;

            #[cfg(not(feature = "float_layout"))]
            let is_not_floated = true;

            let is_block = child_style.is_block();
            let is_table = child_style.is_table();
            let is_scroll_container = overflow.x.is_scroll_container() || overflow.y.is_scroll_container();

            let is_in_same_bfc: bool =
                is_block && !is_table && position != Position::Absolute && is_not_floated && !is_scroll_container;

            BlockItem {
                node_id: child_node_id,
                order: order as u32,
                is_table,
                is_in_same_bfc,
                margins_isolated: child_style.margins_isolated(),
                margins_end_isolated: child_style.margins_end_isolated(),
                is_inline_level: child_style.item_is_inline_level(),
                is_replaced: child_style.item_is_replaced(),
                max_width_is_percent: child_style.max_size().width.tag()
                    == crate::style::CompactLength::PERCENT_TAG,
                is_inline_flex_grid: child_style.item_is_inline_flex_grid(),
                is_orthogonal_flex_grid: child_style.item_is_orthogonal_flex_grid(),
                pct_base_height: child_pct_h,
                #[cfg(feature = "float_layout")]
                float,
                #[cfg(feature = "float_layout")]
                clear: child_style.clear(),
                size: child_style
                    .size()
                    .maybe_resolve(node_inner_size, |val, basis| tree.calc(val, basis))
                    .maybe_apply_aspect_ratio(aspect_ratio)
                    .maybe_add(box_sizing_adjustment),
                min_size: child_style
                    .min_size()
                    .maybe_resolve(node_inner_size, |val, basis| tree.calc(val, basis))
                    .maybe_apply_aspect_ratio(aspect_ratio)
                    .maybe_add(box_sizing_adjustment),
                max_size: child_style
                    .max_size()
                    .maybe_resolve(node_inner_size, |val, basis| tree.calc(val, basis))
                    .maybe_apply_aspect_ratio(aspect_ratio)
                    .maybe_add(box_sizing_adjustment),
                overflow,
                scrollbar_width: child_style.scrollbar_width(),
                position,
                inset: child_style.inset(),
                margin: child_style.margin(),
                padding,
                border,
                padding_border_sum: pb_sum,

                // Fields to be computed later (for now we initialise with dummy values)
                computed_size: Size::zero(),
                static_position: Point::zero(),
                can_be_collapsed_through: false,
                final_layout: None,
            }
        })
        .collect()
}

/// Compute the content-based width in the case that the width of the container is not known
#[inline]
fn determine_content_based_container_width(
    tree: &mut impl LayoutPartialTree,
    items: &[BlockItem],
    available_width: AvailableSpace,
) -> f32 {
    let available_space = Size {
        width: available_width,
        height: AvailableSpace::MinContent,
    };

    let mut max_child_width = 0.0;
    #[cfg(feature = "float_layout")]
    let mut float_contribution = FloatIntrinsicWidthCalculator::new(available_width);
    for item in items.iter().filter(|item| item.position != Position::Absolute) {
        let known_dimensions = item.size.maybe_clamp(item.min_size, item.max_size);

        let item_x_margin_sum = item
            .margin
            .resolve_or_zero(available_space.width.into_option(), |val, basis| tree.calc(val, basis))
            .horizontal_axis_sum();
        // 不定宽 + 替换元素 + 百分比 max-width：固有 definite 宽不是 min-content
        // 下限。改走测量，由叶测量在 MinContent 下回报 0。
        // https://drafts.csswg.org/css-sizing-3/#percentage-sizing
        let cyclic_replaced_max = *REPLACED_PCT_MAX_WIDTH
            && item.is_replaced
            && item.max_width_is_percent
            && matches!(available_width, AvailableSpace::MinContent);
        let width = if cyclic_replaced_max {
            tree.measure_child_size(
                item.node_id,
                Size { width: None, height: known_dimensions.height },
                Size::NONE,
                available_space.map_width(|w| w.maybe_sub(item_x_margin_sum)),
                SizingMode::ContentSize,
                crate::AbsoluteAxis::Horizontal,
                Line::TRUE,
            )
        } else {
            known_dimensions.width.unwrap_or_else(|| {
                tree.measure_child_size(
                    item.node_id,
                    known_dimensions,
                    Size::NONE,
                    available_space.map_width(|w| w.maybe_sub(item_x_margin_sum)),
                    SizingMode::InherentSize,
                    crate::AbsoluteAxis::Horizontal,
                    Line::TRUE,
                )
            })
        };

        let width = f32_max(width, item.padding_border_sum.width) + item_x_margin_sum;

        #[cfg(feature = "float_layout")]
        if let Some(direction) = item.float.float_direction() {
            float_contribution.add_float(width, direction, item.clear);
            continue;
        }

        max_child_width = f32_max(max_child_width, width);
    }

    #[cfg(feature = "float_layout")]
    {
        max_child_width = max_child_width.max(float_contribution.result());
    }

    max_child_width
}

/// Compute each child's final size and position
#[inline]
#[allow(clippy::too_many_arguments)]
fn perform_final_layout_on_in_flow_children(
    tree: &mut impl LayoutBlockContainer,
    run_mode: RunMode,
    items: &mut [BlockItem],
    container_outer_width: f32,
    container_percentage_resolution_height: Option<f32>,
    content_box_inset: Rect<f32>,
    resolved_content_box_inset: Rect<f32>,
    text_align: TextAlign,
    direction: Direction,
    own_margins_collapse_with_children: Line<bool>,
    block_ctx: &mut BlockContext<'_>,
    // 刀 k383㉕ R6925（css-writing-modes-3 §2 交换帧）：容器自身竖排时 taffy 帧
    // 转置（帧 y = 物理 x），基线链落位换算取子的帧 x（= 物理 y）而非帧 y
    //（= 物理 x，混轴毒化：flex-align-baseline-005 div3 实证 li=20 应 10）。
    chain_frame_transposed: bool,
    // 刀 k383㉘ R6928（css-overflow-4 §line-clamp × css-align-3 §4.2）：clamp
    // 容器行预算——None = 无钳制（链全量记账）。
    line_clamp_budget: Option<u32>,
) -> (
    Size<f32>,
    f32,
    CollapsibleMarginSet,
    CollapsibleMarginSet,
    Option<f32>,
    Option<f32>,
    // 刀 k383㉙ R6929：本容器回报的可见行数（切片链 min(自见行, 预算)；非切片
    // 链 None）——父 clamp 链递减预算用（LayoutOutput.lines_consumed）。
    Option<u32>,
) {
    // Resolve container_inner_width for sizing child nodes using initial content_box_inset
    let container_inner_width = container_outer_width - resolved_content_box_inset.horizontal_axis_sum();
    let container_percentage_resolution_height =
        container_percentage_resolution_height.maybe_sub(resolved_content_box_inset.vertical_axis_sum());
    let parent_size = Size {
        width: Some(container_inner_width),
        height: container_percentage_resolution_height,
    };
    // Vertical available space in block flow is indefinite, NOT a min-content
    // constraint: MaxContent is taffy's representation of "indefinite".
    // Passing MinContent here made every descendant grid believe it was being
    // sized under a min-content constraint, in which the maximize-tracks step
    // has zero free space — so auto rows containing only scroll-container
    // items (overflow != visible, automatic minimum size = 0) collapsed to
    // zero height. Browsers size such rows to the item's content.
    let available_space = Size {
        width: AvailableSpace::Definite(container_inner_width),
        height: AvailableSpace::MaxContent,
    };

    // TODO: handle nested blocks with different widths
    #[cfg(feature = "float_layout")]
    if block_ctx.is_bfc_root() {
        block_ctx.set_width(container_outer_width);
        block_ctx.apply_content_box_inset([resolved_content_box_inset.left, resolved_content_box_inset.right]);
    }

    #[cfg_attr(not(feature = "content_size"), allow(unused_mut))]
    let mut inflow_content_size = Size::ZERO;
    let mut committed_y_offset = resolved_content_box_inset.top;
    let mut y_offset_for_absolute = resolved_content_box_inset.top;
    let mut first_child_top_margin_set = CollapsibleMarginSet::ZERO;
    let mut active_collapsible_margin_set = CollapsibleMarginSet::ZERO;
    let mut is_collapsing_with_first_margin_set = true;
    // ZW R6922G5：首流内子的基线记账（见循环内记录点与 LayoutOutput 构造处门）。
    let mut first_inflow_child_seen = false;
    let mut first_inflow_baseline = Option::<f32>::None;
    // 刀 k383㉕ R6925（css-align-3 §4.2 last baseline 链）：末流内子的 last 基线
    // 记账——逐流内子覆盖写，循环结束即末流内子值（无流内子维持 None）。
    let mut last_inflow_baseline = Option::<f32>::None;
    // 刀 k383㉘ R6928（css-overflow-4 §line-clamp × css-align-3 §4.2 last
    // baseline）：clamp 容器 last 链只记账预算内行——行消耗按流内子盒高近似
    //（高 > 0 的子耗一行，零高 br 类同线终结子不耗），预算耗尽后的子不再覆盖
    // last 记账（预算外行 postprocess 期收缩隐藏，消费未裁末行会让基线组按不
    // 可见内容深锚错推同组项，line-clamp-001 判例 want 130 got 210 形）。
    // first 链恒在预算内不动。FIXME: 行消耗计数是原子单行子近似——嵌套块内容
    // 的逐行预算切片（子内部分可见行）需行模型下传，见 k38329 NOTES 预算通
    // 道设计（line-clamp-001 item 15/19/23/25 形）。刀 k383㉙ R6929 已接块链
    // 下传（inputs.line_clamp_budget）＋行数回报（LayoutOutput.lines_consumed）。
    let mut clamp_lines_seen = 0u32;
    // 刀 k383㉙ R6929：切片链判定提升循环外（子 inputs 预算下传与行主门共用）
    //——有预算即切片；刀 k383㉛ R6931 放行 v-rl 转置帧，刀 k383㉜ R6933 放行
    // v-lr 转置帧（dump 实证两向转置帧行柱同构沿帧 y 正向推进，镜像只在
    // engine 物理提取层；行主门/驻留边界/预算下传帧级通用，门化简），htb
    // 切片链同门（驻留臂仍以 chain_frame_transposed 限定不进 htb）。
    let slice_clamp_chain = line_clamp_budget.is_some();

    #[cfg(feature = "float_layout")]
    let mut has_active_floats = block_ctx.has_active_floats(committed_y_offset);
    #[cfg(not(feature = "float_layout"))]
    let has_active_floats = false;
    #[cfg(feature = "float_layout")]
    let mut y_offset_for_float = resolved_content_box_inset.top;

    for item in items.iter_mut() {
        if item.position == Position::Absolute {
            let x = match direction {
                Direction::Ltr => resolved_content_box_inset.left,
                Direction::Rtl => container_outer_width - resolved_content_box_inset.right,
            };
            item.static_position = Point {
                x,
                y: y_offset_for_absolute,
            }
        } else {
            // ZW R5067（CSS2 §10.1 + §10.3.3）：in-flow 子的百分比 margin 相对**包含块
            // 宽度 = 父 content box 宽**（非 border-box）——旧用 container_outer_width
            // 把 25% 解析成 46.5（应 45，c62-percent-000 实证 3px/侧偏移露红）。
            // kill-switch `ZW_PCT_MARGIN_CONTENT_BOX=0` 回退。
            // ZW R4465：vm 包含块的子（item.pct_base_height），四侧基 = 父 content box
            // 物理高（§7.2；容器高无限定按 cyclic 规则解析 0——:868 已换算为
            // inner-height Option）。
            let margin_basis = if item.pct_base_height {
                container_percentage_resolution_height.unwrap_or(0.0)
            } else if std::env::var("ZW_PCT_MARGIN_CONTENT_BOX").as_deref() == Ok("0") {
                container_outer_width
            } else {
                container_inner_width
            };
            let item_margin = item
                .margin
                .map(|margin| margin.resolve_to_option(margin_basis, |val, basis| tree.calc(val, basis)));
            let item_non_auto_margin = item_margin.map(|m| m.unwrap_or(0.0));
            let item_non_auto_x_margin_sum = item_non_auto_margin.horizontal_axis_sum();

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

            // Handle floated boxes
            #[cfg(feature = "float_layout")]
            if let Some(float_direction) = item.float.float_direction() {
                has_active_floats = true;

                // R5308（CSS2 §8.3.1）：float 盒建立 BFC，其 margin 不与任何盒折叠
                //（「not even between a float and its in-flow children」）——须传
                // Line::FALSE 禁止 float 根与首/末流内子折叠。旧 Line::TRUE 使首子
                // margin-top 上提进 first_child_top_margin_set，而本分支只消费
                // item_layout.size 与 float 自身 margin，上提值无人接收整体丢失
                //（floats-rule3/7-outside-*-ref：根 float 500×500 内块子 mt:300
                // 渲染 y=0，chromium y=300；auto 高根高 10，chromium 310）。
                let item_layout = tree.perform_child_layout(
                    item.node_id,
                    Size::NONE,
                    parent_size,
                    // available_space,
                    Size::MAX_CONTENT,
                    SizingMode::InherentSize,
                    Line::FALSE,
                );
                let margin_box = item_layout.size + item_non_auto_margin.sum_axes();

                let mut location =
                    block_ctx.place_floated_box(margin_box, y_offset_for_float, float_direction, item.clear);

                // Ensure that content that appears after a float does not get positioned before/above the float
                //
                // FIXME: this isn't quite right, because a second float at the same location
                // shouldn't cause content to push down to it's level
                // committed_y_offset = committed_y_offset.max(location.y);
                // y_offset_for_absolute = y_offset_for_absolute.max(location.y);
                // y_offset_for_float = y_offset_for_float.max(location.y);

                // Convert the margin-box location returned by float placement into a border-box location
                // for the output Layout
                location.y += item_non_auto_margin.top;
                location.x += item_non_auto_margin.left;

                // println!("BLOCK FLOATED BOX ({:?}) {:?}", item.node_id, float_direction);
                // println!("w:{} h:{} x:{}, y:{}", margin_box.width, margin_box.height, location.x, location.y);

                tree.set_unrounded_layout(
                    item.node_id,
                    &Layout {
                        order: item.order,
                        size: item_layout.size,
                        #[cfg(feature = "content_size")]
                        content_size: item_layout.content_size,
                        scrollbar_size,
                        location,
                        padding: item.padding,
                        border: item.border,
                        margin: item_non_auto_margin,
                    },
                );

                #[cfg(feature = "content_size")]
                {
                    // TODO: Should content size of floated boxes count as "inflow_content_size"
                    // or should it be counted separately?
                    inflow_content_size = inflow_content_size.f32_max(compute_content_size_contribution(
                        location,
                        item_layout.size,
                        item_layout.content_size,
                        item.overflow,
                    ));
                }

                // CSS2 §9.5.1：float 属 out of flow，不构成父盒的 in-flow 内容——
                // 仅含 float 子的父盒没有 in-flow 子与行盒，其自身上下 margin 按
                // §8.3.1 相邻（self-collapsing），不得阻断父级 collapse-through
                //（margin-collapse-114：float-only .b 阻断后 mt/mb 被拆成两段
                // 重放，后续兄弟 y 偏高一段）。float 分支在下方通用赋值前已
                // continue，这里补上「不阻断」置位。
                // kill-switch `ZW_FLOAT_CHILD_COLLAPSE_THROUGH=0` 回退（R5211）。
                if *FLOAT_CHILD_COLLAPSE_THROUGH {
                    item.can_be_collapsed_through = true;
                }

                continue;
            }

            // Handle non-floated boxes

            let mut y_margin_offset: f32 = 0.0;

            let (stretch_width, float_avoiding_position, float_avoiding_width) = if item.is_in_same_bfc {
                let stretch_width = container_inner_width - item_non_auto_x_margin_sum;
                let position = Point { x: 0.0, y: 0.0 };
                let width = 0.0;

                (stretch_width, position, width)
            } else {
                'block: {
                    // Set y_margin_offset (different bfc child)
                    if !is_collapsing_with_first_margin_set || !own_margins_collapse_with_children.start {
                        y_margin_offset = active_collapsible_margin_set
                            .collapse_with_margin(item_non_auto_margin.top)
                            .resolve();
                    };
                    let min_y = committed_y_offset + y_margin_offset;

                    #[cfg(feature = "float_layout")]
                    // R5211：`has_active_floats` 是循环前初值——同容器前序兄弟
                    // 子树放置的 float 对后续项不可见（new-fc-separates-from-float-4：
                    // 白盒看不到前兄 inner 所置 float，既不避让也不触发 §9.5 分离
                    // 断链）。按项重查补上。kill-switch 同闸回退。
                    if has_active_floats || (*FLOAT_CHILD_COLLAPSE_THROUGH && block_ctx.has_active_floats(min_y)) {
                        let slot = block_ctx.find_content_slot(min_y, item.clear, None);
                        // CSS2 §9.5：立 BFC 的块盒 "MUST NOT overlap the margin box
                        // of any floats … MAY place it adjacent to such floats if
                        // there is sufficient space"——definite 宽超出槽宽即无充足
                        // 空间，须下移到全部 float 之底（find_content_slot 只回
                        // 「最低有自由空间的位置」，不考虑盒宽）。
                        // https://www.w3.org/TR/CSS22/visuren.html#bfc-blocks
                        let slot = match item.size.width {
                            Some(width)
                                if *FLOAT_CHILD_COLLAPSE_THROUGH && width + item_non_auto_x_margin_sum > slot.width =>
                            {
                                let below_all_floats =
                                    block_ctx.cleared_threshold(Clear::Both).unwrap_or(slot.y).max(min_y);
                                block_ctx.find_content_slot(below_all_floats, item.clear, None)
                            }
                            _ => slot,
                        };
                        has_active_floats = slot.segment_id.is_some();
                        let stretch_width = slot.width - item_non_auto_x_margin_sum;
                        break 'block (stretch_width, Point { x: slot.x, y: slot.y }, slot.width);
                    }

                    if !has_active_floats {
                        let stretch_width = container_inner_width - item_non_auto_x_margin_sum;
                        break 'block (
                            stretch_width,
                            Point {
                                x: resolved_content_box_inset.left,
                                y: min_y,
                            },
                            container_inner_width,
                        );
                    }

                    unreachable!("One of the above cases will always be hit");
                }
            };

            let mut known_dimensions = if item.is_table {
                Size::NONE
            } else {
                item.size
                    .map_width(|width| {
                        // TODO: Allow stretch-sizing to be conditional, as there are exceptions.
                        // e.g. Table children of blocks do not stretch fit
                        Some(
                            width
                                .unwrap_or(stretch_width)
                                .maybe_clamp(item.min_size.width, item.max_size.width),
                        )
                    })
                    .maybe_clamp(item.min_size, item.max_size)
            };
            // ZW R6921：行内级 flex/grid 容器不继承父 stretch 宽为 known（CSS2
            // §10.3.5 收缩适配 fit-content）——stretch known 与宿主 fit-content
            // 缩盒脱钩时 flex/grid 对齐 free_space 基失真（inline-flexbox-wrap-
            // vertically-width-calculation 实证 known 784 ≠ used 110）。
            // ZW k38407：扩为叶型行内级原子盒（inline-block 族，R5416 同标记）——
            // CSS2 §10.3.9 width:auto = shrink-to-fit，非父块 stretch fill。
            // stretch known 直接喂进 measure 闭包 known.width → 行内级原子盒在窄
            // 容器（0 宽 float）测 0 宽、宽容器测容器宽（white-space-intrinsic-size
            // -021 narrow 78 案全 0；`<p>` 内空白 inline-block 拉伸 800 实证）。
            // available_space 仍传 Definite(stretch_width) 作 IFC 折行约束，
            // measured_width 诚实量出 fit-content（溢出词整词落行，extent 不钳）。
            // 仅叶（child_count==0，纯 inline 内容含扁平内联元素子）——容器型
            // 原子盒（块级元素子，如正交 vertical-rl 子树宿主）的 taffy generic
            // intrinsic 不走引擎竖排 extent 机制（vertical_block_extent_
            // intrinsic_width 链以 stretch 世界为输入），收窄豁免保持旧域
            // （R5467 定深硬断行 4 列 80 实证，FIXME: 容器型待竖排感知内容测宽）。
            // 仅 PerformLayout（门①，p116/t_zchip 本征探针锚定 ComputeSize 旧域）
            // 且非替换元素（门②，R5078=0 iframe stretch 域/p116 img 链）。
            if item.is_inline_flex_grid
                || (item.is_inline_level
                    // k38407 门①：豁免限 PerformLayout（最终摆放域）——ComputeSize
                    // 本征测量通道（p116 max-content 容器探针、t_zchip flex base 探针）
                    // 依赖 stretch known 旧域，行内级叶盒以 min-content 贡献污染祖先
                    // 本征宽（div max-content 63→36 实证）。
                    && run_mode == RunMode::PerformLayout
                    && *INLINE_LEVEL_FIT_CONTENT
                    // k38407 门②：替换元素排除（CSS2 §10.3.2 width:auto = 固有尺寸
                    // 链；§10.3.9 shrink-to-fit 限 non-replaced）。
                    && !item.is_replaced
                    // 门⓪：仅 stretch 供宽域（style width 无定值）——显式/min/max-width
                    // 原子盒 known 已定值，置 None 会打掉定尺走内容测量（r5396 钉测
                    // inline-block width:16px 空原子被量 0、行内文本孤儿门翻转实证；
                    // §10.3.9 shrink-to-fit 语义本就以 auto 宽为前提）。
                    && item.size.width.is_none()
                    && tree.child_count(item.node_id) == 0)
            {
                known_dimensions.width = None;
            }
            // ZW R6922（css-writing-modes-3 §5.2 + §7.1）：正交 flex/grid 根同免
            // ——正交子盒块轴 extent = fit-content（shrink-to-fit 非 stretch），
            // column 族翻译后主轴（物理横）indefinite 使 percent flex-basis 走
            // content 臂（taffy 主尺寸 auto → basis percent 不解析 → 容器/item
            // 同步内容内收；definite 784 → 0%×784=0 塌 0，
            // flex-one-sets-flex-basis-to-zero-px want 14 got 0 实证）。
            if item.is_orthogonal_flex_grid {
                known_dimensions.width = None;
            }

            // 刀 k383㉛ R6931（css-overflow-4 §line-clamp × css-writing-modes-3
            // §2）：转置切片链预算耗尽后的流内子不再推进链——自然布局
            //（内部不切片）后 border-box end 对齐钳制边界驻留（尺寸保留）。
            // 刀 k383㉜ R6933 放行 v-lr（dump 实证 vlr/vrl 转置帧行柱同构，
            // 镜像只在物理提取层，驻留边界帧级通用）。
            // 驻留几何两重消费：(1) 容器 extent 随游标收缩到预算内行（chrome
            // 盒模型：clamp 盒块轴 extent = 边框 + cap 行；taffy 帧高 = 物理
            // 宽，flex-align-baseline-line-clamp-002 first 组 want 105 got 185
            // ＝ G5 嵌套基线 descend 消费 taffy extent 钳前 220 需 140）；
            // (2) descend last 选 kids.last 读 end=边界＋leaf-half（140−130+20
            // = 30，与行 min(N,cap) 锚恒等；零尺寸驻留丢 leaf-half 破 last 组）。
            // 基线记账/游标/塌穿集/内容尺寸贡献全跳过（`continue`）。htb 切片
            // 链不驻留（line-clamp-001 恒等守卫）。
            // FIXME: 驻留子 paint 位＝末可见行槽位（002 同形 span 重叠不可见；
            // 异形内容的 vrl clamp paint 轴向隐藏待另刀）。float 子不驻留
            //（block_ctx float 记账不可跳，002 域无 float）。
            if slice_clamp_chain
                && chain_frame_transposed
                && clamp_lines_seen >= line_clamp_budget.unwrap_or(0)
            {
                #[cfg(feature = "float_layout")]
                let park_blocked = item.float.float_direction().is_some();
                #[cfg(not(feature = "float_layout"))]
                let park_blocked = false;
                if !park_blocked {
                    let inputs = LayoutInput {
                        run_mode,
                        sizing_mode: SizingMode::InherentSize,
                        axis: RequestedAxis::Both,
                        known_dimensions,
                        parent_size,
                        available_space: available_space
                            .map_width(|_| AvailableSpace::Definite(stretch_width)),
                        line_clamp_budget: None,
                        vertical_margins_are_collapsible: Line::FALSE,
                        flex_base_probe: false,
                        flex_intrinsic_main_probe: false,
                    };
                    let item_layout = if item.is_in_same_bfc {
                        tree.compute_block_child_layout(item.node_id, inputs, None)
                    } else {
                        tree.compute_child_layout(item.node_id, inputs)
                    };
                    item.final_layout = Some(Layout {
                        order: item.order,
                        size: item_layout.size,
                        #[cfg(feature = "content_size")]
                        content_size: item_layout.content_size,
                        scrollbar_size,
                        location: Point {
                            x: resolved_content_box_inset.left,
                            y: committed_y_offset - item_layout.size.height,
                        },
                        padding: item.padding,
                        border: item.border,
                        margin: Rect::ZERO,
                    });
                    continue;
                }
            }

            //

            // 刀 k383㉙ R6929：切片链给流内子下传剩余预算 R = 预算 − 已见行数
            //（派发前快照；本子消耗行数经 LayoutOutput.lines_consumed 回报后由
            // 下方行主门递减）。非切片链传 None（无预算）。
            let child_line_clamp_budget = if slice_clamp_chain {
                Some(line_clamp_budget.unwrap_or(0).saturating_sub(clamp_lines_seen))
            } else {
                None
            };

            let inputs = LayoutInput {
                run_mode,
                sizing_mode: SizingMode::InherentSize,
                axis: RequestedAxis::Both,
                known_dimensions,
                parent_size,
                available_space: available_space.map_width(|_| AvailableSpace::Definite(stretch_width)),
                line_clamp_budget: child_line_clamp_budget,
                // R5281：margins_isolated 盒（table-cell）摆放走同 BFC 路径
                //（is_in_same_bfc 不动，表几何由 ZW 表算法接管），但 margin 折叠
                // 须与子代隔离——Line::FALSE 使子首/末 margin 留在盒内（§8.3.1）。
                // R5293：margins_end_isolated 盒（table box）仅隔 bottom 侧——
                // caption margin-top 照常塌出顶，margin-bottom 留盒内防双计。
                vertical_margins_are_collapsible: if item.is_in_same_bfc
                    && !(item.margins_isolated && *CELL_MARGIN_ISOLATE)
                {
                    if item.margins_end_isolated && *TABLE_MARGIN_END_ISOLATE {
                        Line {
                            start: true,
                            end: false,
                        }
                    } else {
                        Line::TRUE
                    }
                } else {
                    Line::FALSE
                },
                flex_base_probe: false,
                flex_intrinsic_main_probe: false,
            };

            #[cfg(feature = "float_layout")]
            let clear_pos = block_ctx.cleared_threshold(item.clear).unwrap_or(0.0);
            #[cfg(not(feature = "float_layout"))]
            let clear_pos = 0.0;

            // ZW k38407：叶型行内级原子盒 shrink-to-fit 臂标记——known.width 已被上方
            // 豁免置 None，available 矩形放全余宽，子布局自测 fit-content 宽返回。
            let inline_s2f = item.is_in_same_bfc
                && item.is_inline_level
                && *INLINE_LEVEL_FIT_CONTENT
                && known_dimensions.width.is_none();
            let item_layout = if item.is_in_same_bfc {
                let width = if inline_s2f {
                    0.0
                } else {
                    known_dimensions
                        .width
                        .expect("Same-bfc child will always have defined width due to stretch sizing")
                };

                // TODO: account for auto margins
                let inset_left = item_non_auto_margin.left + content_box_inset.left;
                // s2f 盒可用矩形延伸到 BFC 右缘（right inset 0）——shrink-to-fit 的
                // available = 包含块余宽（css-sizing-3 §5.2），非预设宽。
                let inset_right = if inline_s2f {
                    0.0
                } else {
                    container_outer_width - width - inset_left
                };
                let insets = [inset_left, inset_right];

                // Compute child layout
                let mut child_block_ctx = block_ctx.sub_context(
                    (y_offset_for_absolute + item_non_auto_margin.top).max(clear_pos),
                    insets,
                );
                let output = tree.compute_block_child_layout(item.node_id, inputs, Some(&mut child_block_ctx));

                // Extract float contribution from child block context
                #[cfg(feature = "float_layout")]
                {
                    let child_contribution = child_block_ctx.floated_content_height_contribution();
                    block_ctx.add_child_floated_content_height_contribution(y_offset_for_absolute + child_contribution);
                }

                output
            } else {
                tree.compute_child_layout(item.node_id, inputs)
            };
            let final_size = item_layout.size;

            let top_margin_set = item_layout
                .top_margin
                .collapse_with_margin(item_margin.top.unwrap_or(0.0));
            let bottom_margin_set = item_layout
                .bottom_margin
                .collapse_with_margin(item_margin.bottom.unwrap_or(0.0));

            // Expand auto margins to fill available space
            // Note: Vertical auto-margins for relatively positioned block items simply resolve to 0.
            // See: https://www.w3.org/TR/CSS21/visudet.html#abs-non-replaced-width
            // k38407：叶型行内级盒 auto margin 恒 0（CSS2 §10.3.9）——s2f 收缩后自由空
            // 间不参与 auto margin 分配（否则 inline-block margin:auto 被块级居中）。
            let free_x_space = if inline_s2f {
                0.0
            } else {
                f32_max(0.0, stretch_width - final_size.width)
            };
            let x_axis_auto_margin_size = {
                let auto_margin_count = item_margin.left.is_none() as u8 + item_margin.right.is_none() as u8;
                if auto_margin_count > 0 {
                    free_x_space / auto_margin_count as f32
                } else {
                    0.0
                }
            };
            let resolved_margin = Rect {
                left: item_margin.left.unwrap_or(x_axis_auto_margin_size),
                right: item_margin.right.unwrap_or(x_axis_auto_margin_size),
                top: top_margin_set.resolve(),
                bottom: bottom_margin_set.resolve(),
            };

            // Resolve item inset
            let inset = item.inset.zip_size(
                Size {
                    width: container_inner_width,
                    height: 0.0,
                },
                |p, s| p.maybe_resolve(s, |val, basis| tree.calc(val, basis)),
            );
            let inset_offset = Point {
                x: if direction.is_rtl() {
                    inset.right.map(|x| -x).or(inset.left).unwrap_or(0.0)
                } else {
                    inset.left.or(inset.right.map(|x| -x)).unwrap_or(0.0)
                },
                y: inset.top.or(inset.bottom.map(|x| -x)).unwrap_or(0.0),
            };

            // Set y_margin_offset (same bfc child)
            if item.is_in_same_bfc
                && (!is_collapsing_with_first_margin_set || !own_margins_collapse_with_children.start)
            {
                y_margin_offset = active_collapsible_margin_set
                    .collapse_with_margin(resolved_margin.top)
                    .resolve()
            };

            #[cfg(feature = "float_layout")]
            let float_or_not_clear = {
                // R1331 CSS §8.3.1 fix: it is *clearance* (not the `clear` property itself)
                // that prevents margin collapse-through. A cleared element in a BFC with NO
                // floats at all has no clearance applied and collapses through normally. The
                // old `item.clear == Clear::None` gate wrongly blocked collapse-through for
                // every cleared element (e.g. margin-collapse-clear-016: clear:both with no
                // float should collapse through → parent height 100 not 200). Gate on
                // `!has_floats()` (truly no floats in the BFC) — NOT `clear_pos <= 0.0`,
                // which misfires for zero-extent floats (0×1 float bottom = 0; that gate
                // wrongly treated margin-collapse-033/034/035 as no-float and regressed them).
                item.float.is_floated() || item.clear == Clear::None || !block_ctx.has_floats()
            };
            #[cfg(not(feature = "float_layout"))]
            let float_or_not_clear = true;

            item.computed_size = item_layout.size;
            item.can_be_collapsed_through = item_layout.margins_can_collapse_through && float_or_not_clear;
            item.static_position = if item.is_in_same_bfc {
                let uncleared_y = committed_y_offset + active_collapsible_margin_set.resolve();
                Point {
                    x: match direction {
                        Direction::Ltr => resolved_content_box_inset.left,
                        Direction::Rtl => container_outer_width - resolved_content_box_inset.right - final_size.width,
                    },
                    y: uncleared_y.max(clear_pos),
                }
            } else {
                // TODO: handle inset and margins
                Point {
                    x: match direction {
                        Direction::Ltr => float_avoiding_position.x,
                        Direction::Rtl => float_avoiding_position.x + float_avoiding_width - final_size.width,
                    },
                    y: float_avoiding_position.y,
                }
            };
            #[cfg(feature = "float_layout")]
            // R5211 CSS §9.5.2：仅「真引入 clearance」世界（clear_pos > 假设位
            // = committed + 折叠 margin）margin 消耗在 clearance 之前，顶边即
            // float 底、不得再叠加 y_margin_offset——塌穿链正确传播 active
            // 折叠集后（float-only UL 不再重置），clearfix 形态旧式
            // max(committed, clear_pos) + margin 双计上方 margin（::after
            // 132 应 114，wrapper 高 153 应 135）。假设位超 float 底（不引入
            // clearance，clear-clearance-calculation-003：假设位 100 > float 底
            // 40，落位归 ZW 下游 float_positioning 修正层，taffy 口径须维持）
            // 或无 float 底（clear_pos = 0，负 margin 页 relpos-calcs/top 家族
            // 依赖）走旧式。
            // kill-switch `ZW_FLOAT_CHILD_COLLAPSE_THROUGH=0` 回退。
            let placement_y =
                if *FLOAT_CHILD_COLLAPSE_THROUGH && clear_pos > 0.0 && clear_pos > committed_y_offset + y_margin_offset
                {
                    (committed_y_offset + y_margin_offset).max(clear_pos)
                } else {
                    committed_y_offset.max(clear_pos) + y_margin_offset
                };
            #[cfg(not(feature = "float_layout"))]
            let placement_y = committed_y_offset.max(clear_pos) + y_margin_offset;
            let mut location = if item.is_in_same_bfc {
                Point {
                    x: match direction {
                        Direction::Ltr => resolved_content_box_inset.left + inset_offset.x + resolved_margin.left,
                        Direction::Rtl => {
                            container_outer_width
                                - resolved_content_box_inset.right
                                - final_size.width
                                - resolved_margin.right
                                + inset_offset.x
                        }
                    },
                    y: placement_y + inset_offset.y,
                }
            } else {
                // TODO: handle inset and margins
                Point {
                    x: match direction {
                        Direction::Ltr => float_avoiding_position.x + resolved_margin.left + inset_offset.x,
                        Direction::Rtl => {
                            float_avoiding_position.x + float_avoiding_width - final_size.width - resolved_margin.right
                                + inset_offset.x
                        }
                    },
                    y: float_avoiding_position.y + inset_offset.y,
                }
            };

            // Apply alignment
            let item_outer_width = item_layout.size.width + resolved_margin.horizontal_axis_sum();
            if item_outer_width < container_inner_width {
                let free_x_space = container_inner_width - item_outer_width;
                match (text_align, direction) {
                    (TextAlign::Auto, _) => {
                        // Do nothing
                    }
                    (TextAlign::LegacyLeft, Direction::Ltr) => {
                        // Do nothing. Left aligned by default.
                    }
                    (TextAlign::LegacyLeft, Direction::Rtl) => location.x -= free_x_space,
                    (TextAlign::LegacyRight, Direction::Ltr) => location.x += free_x_space,
                    (TextAlign::LegacyRight, Direction::Rtl) => {
                        // Do nothing. Right aligned by default.
                    }
                    (TextAlign::LegacyCenter, Direction::Ltr) => location.x += free_x_space / 2.0,
                    (TextAlign::LegacyCenter, Direction::Rtl) => location.x -= free_x_space / 2.0,
                }
            }

            // ZW R6922G5（css-align-3 §4 基线导出 + css-flexbox-1 §8.3）：容器首基线
            // 集取自首流内子的基线，按其在容器 border-box 内的最终落位换算
            //（location.y 已含容器 content inset；子 first_baselines.y 为子
            // border-box 相对）。仅字面首流内子参与——子自身无基线（嵌套块容器，
            // 本刀不做递归导出）时容器维持无基线，不回退取后续子。float/absolute
            // 分支在本路径之外，天然排除（css-align §4.2 非流内盒不导出基线）。
            // FIXME: 嵌套块容器递归已由 R6922G10 逐级 LayoutOutput 传导实现
            //（子容器自导链基线，本层 map 叠加落位即完整递归；LayoutOutput
            // 构造处全量导出见 :8xx）；余 gap = 非 block 布局型首子（flex/grid
            // 容器子）链基线未核。
            // 刀 k383㉕ R6925：链落位换算轴——转置容器（自身竖排，帧 y = 物理 x）
            // 取子的帧 x（= 物理 y）叠加，横排容器取帧 y（CSS2 §10.8.1 链基线 =
            // 子物理落位＋子基线，交换帧语义 css-writing-modes-3 §2）。
            let chain_baseline_y = if chain_frame_transposed { location.x } else { location.y };
            if !first_inflow_child_seen {
                first_inflow_child_seen = true;
                first_inflow_baseline = item_layout.first_baselines.y.map(|b| chain_baseline_y + b);
            }
            // 刀 k383㉕ R6925：末流内子 last 基线——子 last 导出优先（叶多行 strut
            // 末行、嵌套容器 last 链），无 last 导出回退子 first（单行叶 first≡last；
            // flex-002 嵌套 flex 子走其 §8.5 last 导出通道）。chrome 判例
            // flex-align-baseline-overflow-001 target2 inner：末流内子 strut div 末行
            // 基线 60 ＋ content inset 10 ＝ 70，flex 层 margin＋border 叠加后 85
            //（want plain offset 55 的组锚真值；旧口径跌回首行 45 使组锚 −20 整组
            // 错抬）。
            // R6928 切片：预算内「行主」子（高 > 0，一行一个原子子）照常覆盖 last
            // 记账；预算耗尽后不再覆盖。零高子（br 类同线终结子）既不耗预算也
            // 不覆盖——其自身无基线，覆盖会把已记账的末可见行基线清回 None。
            // 非切片链（无钳制/竖排帧）维持 k383㉕ 逐流内子覆盖写语义恒等。
            if slice_clamp_chain {
                if item_layout.size.height > 0.0 {
                    // 刀 k383㉙ R6929：嵌套块容器回报其切片后可见行数（内见行数
                    // 钳到生效预算），叶子原子回报 None → 盒计数 1 行；消耗 0
                    // 行（预算耗尽后的嵌套容器）不覆盖 last 记账——否则其切片
                    // 后无基线导出会经 or(first) 把已记账末行清回首行锚。
                    let consumed_lines = item_layout.lines_consumed.unwrap_or(1);
                    clamp_lines_seen += consumed_lines;
                    if consumed_lines > 0 && clamp_lines_seen <= line_clamp_budget.unwrap_or(0) {
                        last_inflow_baseline = item_layout
                            .last_baselines
                            .y
                            .or(item_layout.first_baselines.y)
                            .map(|b| chain_baseline_y + b);
                    }
                }
            } else {
                last_inflow_baseline = item_layout
                    .last_baselines
                    .y
                    .or(item_layout.first_baselines.y)
                    .map(|b| chain_baseline_y + b);
            }

            // Defer `set_unrounded_layout` to the post-loop pass in `compute_inner` so that
            // `align-content` can shift `location.y` before the layout is committed to the tree.
            item.final_layout = Some(Layout {
                order: item.order,
                size: item_layout.size,
                #[cfg(feature = "content_size")]
                content_size: item_layout.content_size,
                scrollbar_size,
                location,
                padding: item.padding,
                border: item.border,
                margin: resolved_margin,
            });

            #[cfg(feature = "content_size")]
            {
                inflow_content_size = inflow_content_size.f32_max(compute_content_size_contribution(
                    location
                        + Point {
                            x: -resolved_content_box_inset.left,
                            y: -resolved_content_box_inset.top,
                        },
                    final_size,
                    item_layout.content_size,
                    item.overflow,
                ));
            }

            // R5211 CSS §9.5.2/§9.5：塌穿链上的首个非自塌项若恰为「分离点」——
            // clear 引入 clearance（假设位 ≤ 相关 float 底），或非 same-BFC 盒
            // 被 float 推开分离——其 top margin 自分离处起不再与前文折叠，不得
            // 折入 first-child 链逃逸出父盒。§9.5.2 Example 1：引入 clearance
            // 后 M1、M2 各自生效、clearance 可为负，净效果为 clear 盒顶边贴
            // float 底（margin 消耗在 clearance 之前，落位见上方 placement_y）；
            // BFC 分离时 margin 不逃逸、自身位置由 find_content_slot 落到 float
            // 下方。若放任逃逸，margin 会把祖先整体推低
            //（adjoining-float-before-clearance）或把 float 推离原位
            //（new-fc-separates-from-float-4）。与 FLOAT_CHILD_COLLAPSE_THROUGH
            // 同闸回退。
            // 击发粒度两支分治：clear 支（clearance 语义）限「float 在本容器
            // 子树内」（floated_content_height_contribution > 0，place_floated_box
            // 按容器局部累计、sub_context 清零、子贡献上行合并）——float 在链内
            // 时逃逸 margin 连同 float 一起移动，假设位 = committed；float 在
            // 链外（前兄子树所置，no-clearance-due-to-large-margin：float 在
            // body 层、margin 被 padding 容器拦停推红盒过 float 底 → 规范不引入
            // clearance）时 margin 属真实下推，不得断链。非 same-BFC 支（§9.5
            // BFC 分离语义）不限——float-3 的 float 在门 ctx 上一级子树
            //（contribution = 0）但逃逸仍推 float，分离照样必需。
            // 坐标系：cleared_threshold/find_content_slot 均已折算回容器局部
            // 坐标，与 committed_y_offset 同空间。
            #[cfg(feature = "float_layout")]
            let separation_breaks_first_margin_collapse = *FLOAT_CHILD_COLLAPSE_THROUGH
                && ((block_ctx.floated_content_height_contribution() > 0.0
                    && block_ctx
                        .cleared_threshold(item.clear)
                        .is_some_and(|float_bottom| float_bottom > committed_y_offset))
                    || (!item.is_in_same_bfc && float_avoiding_position.y > committed_y_offset));
            #[cfg(not(feature = "float_layout"))]
            let separation_breaks_first_margin_collapse = false;

            // Update first_child_top_margin_set
            if is_collapsing_with_first_margin_set {
                if item.can_be_collapsed_through {
                    first_child_top_margin_set = first_child_top_margin_set
                        .collapse_with_set(top_margin_set)
                        .collapse_with_set(bottom_margin_set);
                } else if separation_breaks_first_margin_collapse {
                    is_collapsing_with_first_margin_set = false;
                } else {
                    first_child_top_margin_set = first_child_top_margin_set.collapse_with_set(top_margin_set);
                    is_collapsing_with_first_margin_set = false;
                }
            }

            // Update active_collapsible_margin_set
            if item.can_be_collapsed_through {
                active_collapsible_margin_set = active_collapsible_margin_set
                    .collapse_with_set(top_margin_set)
                    .collapse_with_set(bottom_margin_set);
                y_offset_for_absolute = committed_y_offset + item_layout.size.height + y_margin_offset;
                #[cfg(feature = "float_layout")]
                {
                    y_offset_for_float = committed_y_offset + item_layout.size.height + y_margin_offset;
                }
            } else {
                committed_y_offset = location.y - inset_offset.y + item_layout.size.height;
                active_collapsible_margin_set = bottom_margin_set;
                y_offset_for_absolute = committed_y_offset + active_collapsible_margin_set.resolve();
                #[cfg(feature = "float_layout")]
                {
                    y_offset_for_float = committed_y_offset;
                }
            }
        }
    }

    let last_child_bottom_margin_set = active_collapsible_margin_set;
    let bottom_y_margin_offset = if own_margins_collapse_with_children.end {
        0.0
    } else {
        last_child_bottom_margin_set.resolve()
    };

    committed_y_offset += resolved_content_box_inset.bottom + bottom_y_margin_offset;
    let content_height = f32_max(0.0, committed_y_offset);
    (
        inflow_content_size,
        content_height,
        first_child_top_margin_set,
        last_child_bottom_margin_set,
        first_inflow_baseline,
        last_inflow_baseline,
        // 刀 k383㉙ R6929：可见行数回报——自见行数钳到生效预算（父链只可能
        // 再消耗这么多）；非切片链 None。
        if slice_clamp_chain {
            Some(clamp_lines_seen.min(line_clamp_budget.unwrap_or(0)))
        } else {
            None
        },
    )
}

/// Perform absolute layout on all absolutely positioned children.
#[inline]
fn perform_absolute_layout_on_absolute_children<T: LayoutBlockContainer>(
    tree: &mut T,
    items: &[BlockItem],
    area_size: Size<f32>,
    area_offset: Point<f32>,
    direction: Direction,
) -> Size<f32> {
    let area_width = area_size.width;
    let area_height = area_size.height;

    #[cfg_attr(not(feature = "content_size"), allow(unused_mut))]
    let mut absolute_content_size = Size::ZERO;

    for item in items.iter().filter(|item| item.position == Position::Absolute) {
        let child_style = tree.get_block_child_style(item.node_id);

        // Skip items that are display:none or are not position:absolute
        if child_style.box_generation_mode() == BoxGenerationMode::None || child_style.position() != Position::Absolute
        {
            continue;
        }

        // R5293：修正域限纯块级内容（kill-switch `ZW_ABSPOS_AUTO_H_PCT_BASE=0`
        // 连同本检查一并回退）。
        let content_block_only = child_style.is_block() && {
            let mut block_only = true;
            for child in tree.child_ids(item.node_id) {
                let sub_style = tree.get_block_child_style(child);
                if sub_style.is_table() || !sub_style.is_block() {
                    block_only = false;
                    break;
                }
            }
            block_only
        };

        let aspect_ratio = child_style.aspect_ratio();
        let margin = child_style
            .margin()
            .map(|margin| margin.resolve_to_option(area_width, |val, basis| tree.calc(val, basis)));
        let padding = child_style
            .padding()
            .resolve_or_zero(Some(area_width), |val, basis| tree.calc(val, basis));
        let border = child_style
            .border()
            .resolve_or_zero(Some(area_width), |val, basis| tree.calc(val, basis));
        let padding_border_sum = (padding + border).sum_axes();
        let box_sizing_adjustment = if child_style.box_sizing() == BoxSizing::ContentBox {
            padding_border_sum
        } else {
            Size::ZERO
        };

        // Resolve inset
        let left = child_style
            .inset()
            .left
            .maybe_resolve(area_width, |val, basis| tree.calc(val, basis));
        let right = child_style
            .inset()
            .right
            .maybe_resolve(area_width, |val, basis| tree.calc(val, basis));
        let top = child_style
            .inset()
            .top
            .maybe_resolve(area_height, |val, basis| tree.calc(val, basis));
        let bottom = child_style
            .inset()
            .bottom
            .maybe_resolve(area_height, |val, basis| tree.calc(val, basis));

        // Compute known dimensions from min/max/inherent size styles
        let style_size = child_style
            .size()
            .maybe_resolve(area_size, |val, basis| tree.calc(val, basis))
            .maybe_apply_aspect_ratio(aspect_ratio)
            .maybe_add(box_sizing_adjustment);
        let min_size = child_style
            .min_size()
            .maybe_resolve(area_size, |val, basis| tree.calc(val, basis))
            .maybe_apply_aspect_ratio(aspect_ratio)
            .maybe_add(box_sizing_adjustment)
            .or(padding_border_sum.map(Some))
            .maybe_max(padding_border_sum);
        let max_size = child_style
            .max_size()
            .maybe_resolve(area_size, |val, basis| tree.calc(val, basis))
            .maybe_apply_aspect_ratio(aspect_ratio)
            .maybe_add(box_sizing_adjustment);
        let mut known_dimensions = style_size.maybe_clamp(min_size, max_size);

        drop(child_style);

        // Fill in width from left/right and reapply aspect ratio if:
        //   - Width is not already known
        //   - Item has both left and right inset properties set
        if let (None, Some(left), Some(right)) = (known_dimensions.width, left, right) {
            let new_width_raw = area_width.maybe_sub(margin.left).maybe_sub(margin.right) - left - right;
            known_dimensions.width = Some(f32_max(new_width_raw, 0.0));
            known_dimensions = known_dimensions
                .maybe_apply_aspect_ratio(aspect_ratio)
                .maybe_clamp(min_size, max_size);
        }

        // Fill in height from top/bottom and reapply aspect ratio if:
        //   - Height is not already known
        //   - Item has both top and bottom inset properties set
        if let (None, Some(top), Some(bottom)) = (known_dimensions.height, top, bottom) {
            let new_height_raw = area_height.maybe_sub(margin.top).maybe_sub(margin.bottom) - top - bottom;
            known_dimensions.height = Some(f32_max(new_height_raw, 0.0));
            known_dimensions = known_dimensions
                .maybe_apply_aspect_ratio(aspect_ratio)
                .maybe_clamp(min_size, max_size);
        }

        let measured_size = tree.measure_child_size_both(
            item.node_id,
            known_dimensions,
            area_size.map(Some),
            Size {
                width: AvailableSpace::Definite(area_width.maybe_clamp(min_size.width, max_size.width)),
                height: AvailableSpace::Definite(area_height.maybe_clamp(min_size.height, max_size.height)),
            },
            SizingMode::ContentSize,
            Line::FALSE,
        );

        let final_size = known_dimensions
            .unwrap_or(measured_size)
            .maybe_clamp(min_size, max_size);

        // R5293（CSS2 §10.5）：内容派生高（样式/inset 均未定高）不得回灌为子代
        // 百分比高解析基——包含块高依赖内容时子代 `height:<percentage>` 计算
        // 为 auto；回灌定高会锁死 auto 高（inner 的 own_margins_collapse 断开，
        // 末子 bottom margin 丢失）。重排时高传 None，取回实际高度参与定位。
        //
        // 采信条件：① kill-switch `ZW_ABSPOS_AUTO_H_PCT_BASE=0` 回退；② 纯
        // 块级内容——margin 塌穿是块布局现象，flex 列主轴高语义
        //（dynamic-change-simplified-layout 依赖定高回灌）与表子树不适用。
        // 表 wrapper 的 bottom_margin 在 CS/PL 两模式不对称（PL 多带 caption
        // margin，本修正单独生效时 margin-applies-to-015 现形 1.54%），由同轮
        // 机制② table box 仅 bottom 侧 margin 隔离消解（见
        // TABLE_MARGIN_END_ISOLATE）。
        // FIXME(table-margin)：表 wrapper bottom_margin CS/PL 不对称根因待表域
        // 结构化识别后消除（当前由 end-isolate 门在下游兜住）。
        let height_content_derived = *ABSPOS_AUTO_H_PCT_BASE && known_dimensions.height.is_none() && content_block_only;

        let abs_space = Size {
            width: AvailableSpace::Definite(area_width.maybe_clamp(min_size.width, max_size.width)),
            height: AvailableSpace::Definite(area_height.maybe_clamp(min_size.height, max_size.height)),
        };
        // R5293 定高回灌重排闭臂（known_height=None 即 §10.5 修正路径）。
        let relayout = |tree: &mut T, known_height: Option<f32>| {
            tree.perform_child_layout(
                item.node_id,
                Size {
                    width: Some(final_size.width),
                    height: known_height,
                },
                area_size.map(Some),
                abs_space,
                SizingMode::ContentSize,
                Line::FALSE,
            )
        };

        let layout_output = relayout(
            tree,
            if height_content_derived {
                None
            } else {
                Some(final_size.height)
            },
        );
        // 采信重排时：定位与 tree 记录用回排后的实际高（§10.6.4 内容高，
        // 含塌穿 margin 溢入）。ContentSize 模式下叶盒忽略自身 min/max
        //（leaf.rs sizing 分支），重算高须补外层钳
        //（absolute-non-replaced-max-height-* 依赖）。
        let final_size = if height_content_derived {
            Size {
                width: final_size.width,
                height: layout_output.size.height,
            }
            .maybe_clamp(min_size, max_size)
        } else {
            final_size
        };

        let non_auto_margin = Rect {
            left: if left.is_some() {
                margin.left.unwrap_or(0.0)
            } else {
                0.0
            },
            right: if right.is_some() {
                margin.right.unwrap_or(0.0)
            } else {
                0.0
            },
            top: if top.is_some() { margin.top.unwrap_or(0.0) } else { 0.0 },
            bottom: if bottom.is_some() {
                margin.bottom.unwrap_or(0.0)
            } else {
                0.0
            },
        };

        // Expand auto margins to fill available space
        // https://www.w3.org/TR/CSS21/visudet.html#abs-non-replaced-width
        let auto_margin = {
            // Auto margins for absolutely positioned elements in block containers only resolve
            // if inset is set. Otherwise they resolve to 0.
            let absolute_auto_margin_space = Point {
                x: right
                    .map(|right| area_size.width - right - left.unwrap_or(0.0))
                    .unwrap_or(final_size.width),
                y: bottom
                    .map(|bottom| area_size.height - bottom - top.unwrap_or(0.0))
                    .unwrap_or(final_size.height),
            };
            let free_space = Size {
                width: absolute_auto_margin_space.x - final_size.width - non_auto_margin.horizontal_axis_sum(),
                height: absolute_auto_margin_space.y - final_size.height - non_auto_margin.vertical_axis_sum(),
            };

            // ZW R5074：kill-switch 两轴共用单次 env 读取（热循环逐项双读曾入 GATE FAIL
            // 嫌疑窗；实测 FAIL 集两窗漂移归因兄弟流争用，仍收口为单次读取降本）。
            let auto_margin_inset_gate = std::env::var("ZW_ABSPOS_AUTO_MARGIN_INSET").as_deref() != Ok("0");
            let auto_margin_size = Size {
                // If all three of 'left', 'width', and 'right' are 'auto': First set any 'auto' values for 'margin-left' and 'margin-right' to 0.
                // Then, if the 'direction' property of the element establishing the static-position containing block is 'ltr' set 'left' to the
                // static position and apply rule number three below; otherwise, set 'right' to the static position and apply rule number one below.
                //
                // If none of the three is 'auto': If both 'margin-left' and 'margin-right' are 'auto', solve the equation under the extra constraint
                // that the two margins get equal values, unless this would make them negative, in which case when direction of the containing block is
                // 'ltr' ('rtl'), set 'margin-left' ('margin-right') to zero and solve for 'margin-right' ('margin-left'). If one of 'margin-left' or
                // 'margin-right' is 'auto', solve the equation for that value. If the values are over-constrained, ignore the value for 'left' (in case
                // the 'direction' property of the containing block is 'rtl') or 'right' (in case 'direction' is 'ltr') and solve for that value.
                width: {
                    let auto_margin_count = margin.left.is_none() as u8 + margin.right.is_none() as u8;
                    // ZW R5074（CSS2 §10.3.7 rule 3/4）：auto margin 均分/单边分配（视觉居中）
                    // 仅适用于 left/width/right **三者全部非 auto**（rule 3 over-constrained
                    // 求解）；任一 inset 为 auto 时 auto margin 一律归 0、解该 inset（rule 4）。
                    // 上游门只看 auto margin 计数与 width/free_space 比较——left:auto +
                    // right:0 + 定宽 + margin:auto 被错误居中（abspos-009：绿条应贴 CB 右缘
                    // x=632，旧渲 x=320）。kill-switch `ZW_ABSPOS_AUTO_MARGIN_INSET=0` 回退
                    //（OnceLock 进程级缓存——热循环逐项读 env 曾致 block_layout 微基准
                    // GATE FAIL，R5074 实测）。
                    let mut insets_definite = left.is_some() && right.is_some() && style_size.width.is_some();
                    if !auto_margin_inset_gate {
                        insets_definite = true;
                    }
                    if auto_margin_count == 2 && (!insets_definite || (style_size.width.unwrap() >= free_space.width)) {
                        0.0
                    } else if insets_definite && auto_margin_count > 0 {
                        free_space.width / auto_margin_count as f32
                    } else {
                        0.0
                    }
                },
                height: {
                    let auto_margin_count = margin.top.is_none() as u8 + margin.bottom.is_none() as u8;
                    // ZW R5074：垂直臂同 §10.3.7/§10.6.4 rule 3/4 门（top/height/bottom 全
                    // 非 auto 才分配 auto margin）。
                    let mut insets_definite = top.is_some() && bottom.is_some() && style_size.height.is_some();
                    if !auto_margin_inset_gate {
                        insets_definite = true;
                    }
                    if auto_margin_count == 2 && (!insets_definite || (style_size.height.unwrap() >= free_space.height))
                    {
                        0.0
                    } else if insets_definite && auto_margin_count > 0 {
                        free_space.height / auto_margin_count as f32
                    } else {
                        0.0
                    }
                },
            };

            Rect {
                left: margin.left.map(|_| 0.0).unwrap_or(auto_margin_size.width),
                right: margin.right.map(|_| 0.0).unwrap_or(auto_margin_size.width),
                top: margin.top.map(|_| 0.0).unwrap_or(auto_margin_size.height),
                bottom: margin.bottom.map(|_| 0.0).unwrap_or(auto_margin_size.height),
            }
        };

        let resolved_margin = Rect {
            left: margin.left.unwrap_or(auto_margin.left),
            right: margin.right.unwrap_or(auto_margin.right),
            top: margin.top.unwrap_or(auto_margin.top),
            bottom: margin.bottom.unwrap_or(auto_margin.bottom),
        };

        let x_offset = match (left, right) {
            (Some(left), Some(right)) => {
                if direction.is_rtl() {
                    area_size.width - final_size.width - right - resolved_margin.right
                } else {
                    left + resolved_margin.left
                }
            }
            (Some(left), None) => left + resolved_margin.left,
            (None, Some(right)) => area_size.width - final_size.width - right - resolved_margin.right,
            (None, None) => {
                if direction.is_rtl() {
                    item.static_position.x - final_size.width - resolved_margin.right - area_offset.x
                } else {
                    item.static_position.x + resolved_margin.left - area_offset.x
                }
            }
        };
        let location = Point {
            x: x_offset + area_offset.x,
            y: top
                .map(|top| top + resolved_margin.top)
                .or(bottom.map(|bottom| area_size.height - final_size.height - bottom - resolved_margin.bottom))
                .maybe_add(area_offset.y)
                .unwrap_or(item.static_position.y + resolved_margin.top),
        };
        // Note: axis intentionally switched here as scrollbars take up space in the opposite axis
        // to the axis in which scrolling is enabled.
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
            item.node_id,
            &Layout {
                order: item.order,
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
            let relative_location = Point {
                x: location.x - area_offset.x,
                y: location.y - area_offset.y,
            };
            absolute_content_size = absolute_content_size.f32_max(compute_content_size_contribution(
                relative_location,
                final_size,
                layout_output.content_size,
                item.overflow,
            ));
        }
    }

    absolute_content_size
}
