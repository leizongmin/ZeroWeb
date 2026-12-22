//! Alignment of tracks and final positioning of items
use super::types::GridTrack;
use crate::compute::common::alignment::{
    apply_alignment_fallback, compute_alignment_offset, resolve_self_alignment_safety,
};
use crate::geometry::{InBothAbsAxis, Line, Point, Rect, Size};
use crate::style::{
    AlignContent, AlignItems, AlignItemsKeyword, AlignSelf, AvailableSpace, CoreStyle, GridItemStyle, Overflow,
    Position,
};
use crate::tree::{Layout, LayoutPartialTreeExt, NodeId, SizingMode};
use crate::util::sys::f32_max;
use crate::util::{MaybeMath, MaybeResolve, ResolveOrZero};

#[cfg(feature = "content_size")]
use crate::compute::common::content_size::compute_content_size_contribution;
use crate::{BoxSizing, Direction, LayoutGridContainer};

/// Align the grid tracks within the grid according to the align-content (rows) or
/// justify-content (columns) property. This only does anything if the size of the
/// grid is not equal to the size of the grid container in the axis being aligned.
pub(super) fn align_tracks(
    grid_container_content_box_size: f32,
    padding: Line<f32>,
    border: Line<f32>,
    tracks: &mut [GridTrack],
    track_alignment_style: AlignContent,
    axis_is_reversed: bool,
) {
    let used_size: f32 = tracks.iter().map(|track| track.base_size).sum();
    let free_space = grid_container_content_box_size - used_size;
    let origin = padding.start + border.start;

    // Count the number of non-collapsed tracks (not counting gutters)
    let num_tracks = tracks.iter().skip(1).step_by(2).filter(|track| !track.is_collapsed).count();

    // Grid layout treats gaps as full tracks rather than applying them at alignment so we
    // simply pass zero here. Grid layout is never reversed.
    let gap = 0.0;
    let layout_is_reversed = false;
    let track_alignment = apply_alignment_fallback(free_space, num_tracks, track_alignment_style);
    let track_alignment = if axis_is_reversed { track_alignment.reversed() } else { track_alignment };

    // Compute offsets
    // FIXME(rk503c4) 修刀前置：行线哨兵（gutter entry）随其后第一条非 collapsed
    // 轨道一起平移，偏移只落一次——alignment 偏移物理上移动整条轨道带，行线是带的
    // 边缘；旧码把偏移记在轨道上，行线哨兵钉死在 origin。axis_is_reversed（rtl 列）
    // 下轨道序物理翻转后首条迭代项恰是末线哨兵：轨道带右靠（自由空间 40 在带左侧）
    // 时哨兵应落 origin+40（带缘），旧值 origin（content 左缘）——abspos definite
    // 线经 columns[2l] 直读哨兵位，positioned-grid-items-sizing-001 htb-rtl 臂
    // col2 区 [18..118] 实证（应 [58..118]）。ltr start 对齐偏移恒 0，行为不变。
    // 偏移转移后轨道自身记 0，防 total_offset 累加双计（带整体 +free_space 过移）。
    let mut alignment_offsets: Vec<f32> = Vec::with_capacity(num_tracks);
    let mut seen_for_precompute = false;
    for (i, track) in tracks.iter().enumerate() {
        let is_gutter = i % 2 == 0;
        let is_non_collapsed_track = !is_gutter && !track.is_collapsed;
        let is_first = is_non_collapsed_track && !seen_for_precompute;
        if is_non_collapsed_track {
            alignment_offsets.push(compute_alignment_offset(
                free_space,
                num_tracks,
                gap,
                track_alignment,
                layout_is_reversed,
                is_first,
            ));
            seen_for_precompute = true;
        }
    }
    let mut total_offset = origin;
    let mut next_aligned_track = 0usize;
    tracks.iter_mut().enumerate().for_each(|(i, track)| {
        // Odd tracks are gutters (but slices are zero-indexed, so odd tracks have even indices)
        let is_gutter = i % 2 == 0;
        let is_non_collapsed_track = !is_gutter && !track.is_collapsed;

        let offset = if is_gutter {
            // 行线哨兵 = 其后第一条非 collapsed 轨道的对齐偏移（带缘随带平移）；
            // 尾哨兵（其后无轨道）落带末缘，不再额外偏移。
            alignment_offsets.get(next_aligned_track).copied().unwrap_or(0.0)
        } else if is_non_collapsed_track && i % 2 == 1 {
            // 常规交错布局：偏移已转移给前置哨兵，轨道自身记 0 防累加双计。
            next_aligned_track += 1;
            0.0
        } else if is_non_collapsed_track {
            // 防御分支：非常规非交错布局（前置非 gutter）保留本轨偏移。
            let offset = alignment_offsets[next_aligned_track];
            next_aligned_track += 1;
            offset
        } else {
            0.0
        };

        track.offset = total_offset + offset;
        total_offset = total_offset + offset + track.base_size;
    });
}

/// 盒在物理 X 轴的行首侧（false=左，true=右）。横排＝行内首（ltr 左/rtl 右）；
/// 竖排＝块流首（css-writing-modes-3 §6：vertical-rl 右、vertical-lr 左）。
fn start_side_physical_x(vertical: bool, vertical_rl: bool, rtl: bool) -> bool {
    if vertical {
        vertical_rl
    } else {
        rtl
    }
}

/// 盒在物理 Y 轴的行首侧（false=上，true=下）。横排＝块流首（恒上）；
/// 竖排＝行内首（css-writing-modes-3 §7.1：direction rtl 下/ltr 上）。
fn start_side_physical_y(vertical: bool, rtl: bool) -> bool {
    vertical && rtl
}

/// Align and size a grid item into it's final position
/// 刀 k383㏍：`baseline_shim_inline`——列平行基线 shim，作用同额外左 margin
///（css-grid-1 §11.5.1 Inline 轴镜像），参与 X 定位与可用宽缩减。
#[allow(clippy::too_many_arguments)]
pub(super) fn align_and_position_item(
    tree: &mut impl LayoutGridContainer,
    node: NodeId,
    order: u32,
    grid_area: Rect<f32>,
    container_alignment_styles: InBothAbsAxis<Option<AlignItems>>,
    baseline_shim: f32,
    baseline_shim_inline: f32,
    direction: Direction,
    container_vertical_wm: bool,
) -> (Size<f32>, f32, f32) {
    let grid_area_size = Size { width: grid_area.right - grid_area.left, height: grid_area.bottom - grid_area.top };

    let style = tree.get_grid_child_style(node);

    let overflow = style.overflow();
    let scrollbar_width = style.scrollbar_width();
    let aspect_ratio = style.aspect_ratio();
    let justify_self = style.justify_self();
    let align_self = style.align_self();

    let position = style.position();
    let inset_horizontal = style
        .inset()
        .horizontal_components()
        .map(|size| size.resolve_to_option(grid_area_size.width, |val, basis| tree.calc(val, basis)));
    let inset_vertical = style
        .inset()
        .vertical_components()
        .map(|size| size.resolve_to_option(grid_area_size.height, |val, basis| tree.calc(val, basis)));
    let padding =
        style.padding().map(|p| p.resolve_or_zero(Some(grid_area_size.width), |val, basis| tree.calc(val, basis)));
    let border =
        style.border().map(|p| p.resolve_or_zero(Some(grid_area_size.width), |val, basis| tree.calc(val, basis)));
    let padding_border_size = (padding + border).sum_axes();

    let box_sizing_adjustment =
        if style.box_sizing() == BoxSizing::ContentBox { padding_border_size } else { Size::ZERO };

    let inherent_size = style
        .size()
        .maybe_resolve(grid_area_size, |val, basis| tree.calc(val, basis))
        .maybe_apply_aspect_ratio(aspect_ratio)
        .maybe_add(box_sizing_adjustment);
    let min_size = style
        .min_size()
        .maybe_resolve(grid_area_size, |val, basis| tree.calc(val, basis))
        .maybe_add(box_sizing_adjustment)
        .or(padding_border_size.map(Some))
        .maybe_max(padding_border_size)
        .maybe_apply_aspect_ratio(aspect_ratio);
    let max_size = style
        .max_size()
        .maybe_resolve(grid_area_size, |val, basis| tree.calc(val, basis))
        .maybe_apply_aspect_ratio(aspect_ratio)
        .maybe_add(box_sizing_adjustment);

    // Resolve default alignment styles if they are set on neither the parent or the node itself
    // Note: if the child has a preferred aspect ratio but neither width or height are set, then the width is stretched
    // and the then height is calculated from the width according the aspect ratio
    // See: https://www.w3.org/TR/css-grid-1/#grid-item-sizing
    let alignment_styles = InBothAbsAxis {
        horizontal: justify_self.or(container_alignment_styles.horizontal).unwrap_or_else(|| {
            if inherent_size.width.is_some() {
                AlignSelf::START
            } else {
                AlignSelf::STRETCH
            }
        }),
        vertical: align_self.or(container_alignment_styles.vertical).unwrap_or_else(|| {
            if inherent_size.height.is_some() || aspect_ratio.is_some() {
                AlignSelf::START
            } else {
                AlignSelf::STRETCH
            }
        }),
    };

    // Note: This is not a bug. It is part of the CSS spec that both horizontal and vertical margins
    // resolve against the WIDTH of the grid area.
    let margin =
        style.margin().map(|margin| margin.resolve_to_option(grid_area_size.width, |val, basis| tree.calc(val, basis)));

    let grid_area_minus_item_margins_size = Size {
        width: grid_area_size.width.maybe_sub(margin.left).maybe_sub(margin.right) - baseline_shim_inline,
        height: grid_area_size.height.maybe_sub(margin.top).maybe_sub(margin.bottom) - baseline_shim,
    };

    // If node is absolutely positioned and width is not set explicitly, then deduce it
    // from left, right and container_content_box if both are set.
    let width = inherent_size.width.or_else(|| {
        // Apply width derived from both the left and right properties of an absolutely
        // positioned element being set
        if position == Position::Absolute {
            if let (Some(left), Some(right)) = (inset_horizontal.start, inset_horizontal.end) {
                return Some(f32_max(grid_area_minus_item_margins_size.width - left - right, 0.0));
            }
        }

        // Apply width based on stretch alignment if:
        //  - Alignment style is "stretch"
        //  - The node is not absolutely positioned
        //  - The node does not have auto margins in this axis.
        if margin.left.is_some()
            && margin.right.is_some()
            && alignment_styles.horizontal == AlignSelf::STRETCH
            && position != Position::Absolute
        {
            return Some(grid_area_minus_item_margins_size.width);
        }

        None
    });

    // Reapply aspect ratio after stretch and absolute position width adjustments
    let Size { width, height } = Size { width, height: inherent_size.height }.maybe_apply_aspect_ratio(aspect_ratio);

    let height = height.or_else(|| {
        if position == Position::Absolute {
            if let (Some(top), Some(bottom)) = (inset_vertical.start, inset_vertical.end) {
                return Some(f32_max(grid_area_minus_item_margins_size.height - top - bottom, 0.0));
            }
        }

        // Apply height based on stretch alignment if:
        //  - Alignment style is "stretch"
        //  - The node is not absolutely positioned
        //  - The node does not have auto margins in this axis.
        if margin.top.is_some()
            && margin.bottom.is_some()
            && alignment_styles.vertical == AlignSelf::STRETCH
            && position != Position::Absolute
        {
            return Some(grid_area_minus_item_margins_size.height);
        }

        None
    });
    // Reapply aspect ratio after stretch and absolute position height adjustments
    let Size { width, height } = Size { width, height }.maybe_apply_aspect_ratio(aspect_ratio);

    // Clamp size by min and max width/height
    let Size { width, height } = Size { width, height }.maybe_clamp(min_size, max_size);

    // css-align-3 §4.1：self-start/self-end 以 alignment subject（item）自身
    // 书写模式 + direction 求行首物理侧，再与容器同一物理边对齐（Start/End
    // 则是容器流相对）。抽象轴帧（x=容器行内轴、y=容器块轴；竖排容器经
    // converter 轴交换 x=物理Y）下，把 item 与容器行首侧的物理同异编码为
    // 方向旗：Ltr=同侧（语义同 Start/End）、Rtl=对侧（镜像）。
    let item_vertical = style.grid_vertical_writing_mode();
    let item_vertical_rl = style.grid_vertical_writing_mode_rl();
    let item_rtl = style.direction().is_rtl();
    let container_rtl = direction.is_rtl();
    let (self_x_direction, self_y_direction) = if container_vertical_wm {
        // 竖排容器：taffy x=物理Y（行内轴）、y=物理X（块轴）。engine extract
        // 轴交换为无镜像直换（x=taffy.y / y=taffy.x，RL 镜像仅 R6922 flex 根
        // 臂）——y 轴 START 原语恒冲物理左缘，故与物理左缘（false）比较。
        let x_same = start_side_physical_y(item_vertical, item_rtl) == container_rtl;
        let y_same = !start_side_physical_x(item_vertical, item_vertical_rl, item_rtl);
        (
            if x_same { Direction::Ltr } else { Direction::Rtl },
            if y_same { Direction::Ltr } else { Direction::Rtl },
        )
    } else {
        // 横排容器：taffy x=物理X（行内轴）、y=物理Y（块轴，START 原语恒冲
        // 物理上缘）。
        let x_same = start_side_physical_x(item_vertical, item_vertical_rl, item_rtl) == container_rtl;
        let y_same = !start_side_physical_y(item_vertical, item_rtl);
        (
            if x_same { Direction::Ltr } else { Direction::Rtl },
            if y_same { Direction::Ltr } else { Direction::Rtl },
        )
    };

    // Layout node
    drop(style);

    let size = if position == Position::Absolute && (width.is_none() || height.is_none()) {
        tree.measure_child_size_both(
            node,
            Size { width, height },
            grid_area_size.map(Option::Some),
            grid_area_minus_item_margins_size.map(AvailableSpace::Definite),
            SizingMode::InherentSize,
            Line::FALSE,
        )
        .map(Some)
    } else {
        Size { width, height }
    };

    let layout_output = tree.perform_child_layout(
        node,
        size,
        grid_area_size.map(Option::Some),
        grid_area_minus_item_margins_size.map(AvailableSpace::Definite),
        SizingMode::InherentSize,
        Line::FALSE,
    );

    // Resolve final size
    let Size { width, height } = size.unwrap_or(layout_output.size).maybe_clamp(min_size, max_size);

    let (x, x_margin) = align_item_within_area(
        Line { start: grid_area.left, end: grid_area.right },
        justify_self.unwrap_or(alignment_styles.horizontal),
        width,
        position,
        inset_horizontal,
        margin.horizontal_components(),
        baseline_shim_inline,
        direction,
        self_x_direction,
    );
    let (y, y_margin) = align_item_within_area(
        Line { start: grid_area.top, end: grid_area.bottom },
        align_self.unwrap_or(alignment_styles.vertical),
        height,
        position,
        inset_vertical,
        margin.vertical_components(),
        baseline_shim,
        Direction::Ltr,
        self_y_direction,
    );

    let scrollbar_size = Size {
        width: if overflow.y == Overflow::Scroll { scrollbar_width } else { 0.0 },
        height: if overflow.x == Overflow::Scroll { scrollbar_width } else { 0.0 },
    };

    let resolved_margin = Rect { left: x_margin.start, right: x_margin.end, top: y_margin.start, bottom: y_margin.end };

    tree.set_unrounded_layout(
        node,
        &Layout {
            order,
            location: Point { x, y },
            size: Size { width, height },
            #[cfg(feature = "content_size")]
            content_size: layout_output.content_size,
            scrollbar_size,
            padding,
            border,
            margin: resolved_margin,
        },
    );

    #[cfg(feature = "content_size")]
    let contribution = compute_content_size_contribution(
        Point { x: x - grid_area.left, y: y - grid_area.top },
        Size { width, height },
        layout_output.content_size,
        overflow,
    );
    #[cfg(not(feature = "content_size"))]
    let contribution = Size::ZERO;

    (contribution, y, height)
}

/// Align and size a grid item along a single axis
#[allow(clippy::too_many_arguments)]
pub(super) fn align_item_within_area(
    grid_area: Line<f32>,
    alignment_style: AlignSelf,
    resolved_size: f32,
    position: Position,
    inset: Line<Option<f32>>,
    margin: Line<Option<f32>>,
    baseline_shim: f32,
    direction: Direction,
    self_direction: Direction,
) -> (f32, Line<f32>) {
    // Calculate grid area dimension in the axis
    let non_auto_margin = Line { start: margin.start.unwrap_or(0.0) + baseline_shim, end: margin.end.unwrap_or(0.0) };
    let grid_area_size = f32_max(grid_area.end - grid_area.start, 0.0);
    let free_space = f32_max(grid_area_size - resolved_size - non_auto_margin.sum(), 0.0);

    // Expand auto margins to fill available space
    let auto_margin_count = margin.start.is_none() as u8 + margin.end.is_none() as u8;
    let auto_margin_size = if auto_margin_count > 0 { free_space / auto_margin_count as f32 } else { 0.0 };
    let resolved_margin = Line {
        start: margin.start.unwrap_or(auto_margin_size) + baseline_shim,
        end: margin.end.unwrap_or(auto_margin_size),
    };

    let overflows = resolved_size + non_auto_margin.sum() > grid_area_size;
    let alignment_keyword = resolve_self_alignment_safety(alignment_style, overflows);

    // Compute offset in the axis
    let alignment_based_offset = match alignment_keyword {
        // TODO: Add support for baseline alignment. For now we treat it as "start".
        AlignItemsKeyword::Start
        // 刀 k383⑱：last baseline 同 start 降级（grid 基线共享通道未建；
        // FIXME(css-align-3 §4.2) grid last-baseline 参与通道）。
        | AlignItemsKeyword::FlexStart
        | AlignItemsKeyword::Baseline
        | AlignItemsKeyword::LastBaseline
        | AlignItemsKeyword::Stretch => {
            if direction.is_rtl() {
                grid_area_size - resolved_size - resolved_margin.end
            } else {
                resolved_margin.start
            }
        }
        // css-align-3 §4.1：self-start 与 alignment subject 的行首物理边对齐，
        // self-end 与其行尾物理边对齐——item 行首侧与容器行首侧同边时语义同
        // Start/End（self_direction Ltr），对边时镜像（Rtl）。item 侧求取见
        // align_and_position_item（css-writing-modes-3 §6/§7.1）。
        AlignItemsKeyword::SelfStart => {
            if !self_direction.is_rtl() {
                if direction.is_rtl() {
                    grid_area_size - resolved_size - resolved_margin.end
                } else {
                    resolved_margin.start
                }
            } else if direction.is_rtl() {
                resolved_margin.start
            } else {
                grid_area_size - resolved_size - resolved_margin.end
            }
        }
        AlignItemsKeyword::SelfEnd => {
            if !self_direction.is_rtl() {
                if direction.is_rtl() {
                    resolved_margin.start
                } else {
                    grid_area_size - resolved_size - resolved_margin.end
                }
            } else if direction.is_rtl() {
                grid_area_size - resolved_size - resolved_margin.end
            } else {
                resolved_margin.start
            }
        }
        AlignItemsKeyword::End | AlignItemsKeyword::FlexEnd => {
            if direction.is_rtl() {
                resolved_margin.start
            } else {
                grid_area_size - resolved_size - resolved_margin.end
            }
        }
        AlignItemsKeyword::Center => {
            (grid_area_size - resolved_size + resolved_margin.start - resolved_margin.end) / 2.0
        }
    };

    let offset_within_area = if position == Position::Absolute {
        match (inset.start, inset.end) {
            (Some(start), Some(end)) => {
                if direction.is_rtl() {
                    grid_area_size - end - resolved_size - non_auto_margin.end
                } else {
                    start + non_auto_margin.start
                }
            }
            (Some(start), None) => start + non_auto_margin.start,
            (None, Some(end)) => grid_area_size - end - resolved_size - non_auto_margin.end,
            (None, None) => alignment_based_offset,
        }
    } else {
        alignment_based_offset
    };

    let mut start = grid_area.start + offset_within_area;
    if position == Position::Relative {
        let relative_inset = if direction.is_rtl() {
            inset.end.map(|pos| -pos).or(inset.start)
        } else {
            inset.start.or(inset.end.map(|pos| -pos))
        };
        start += relative_inset.unwrap_or(0.0);
    }

    (start, resolved_margin)
}
