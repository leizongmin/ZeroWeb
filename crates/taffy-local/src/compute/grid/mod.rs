//! This module is a partial implementation of the CSS Grid Level 1 specification
//! <https://www.w3.org/TR/css-grid-1>
use crate::geometry::{AbsoluteAxis, AbstractAxis, InBothAbsAxis};
use crate::geometry::{Line, Point, Rect, Size};
use crate::style::{AlignItems, AlignItemsKeyword, AvailableSpace, Overflow, Position};
use crate::tree::{Layout, LayoutInput, LayoutOutput, LayoutPartialTreeExt, NodeId, RunMode, SizingMode};
use crate::util::debug::debug_log;
use crate::util::sys::{f32_max, f32_min, GridTrackVec, Vec};
use crate::util::MaybeMath;
use crate::util::{MaybeResolve, ResolveOrZero};
use crate::{
    style_helpers::*, AlignContent, BoxGenerationMode, BoxSizing, CoreStyle, Direction, GridContainerStyle,
    GridItemStyle, JustifyContent, LayoutGridContainer, RequestedAxis,
};
use alignment::{align_and_position_item, align_tracks};
use explicit_grid::{compute_explicit_grid_size_in_axis, initialize_grid_tracks, AutoRepeatStrategy};
use implicit_grid::compute_grid_size_estimate;
use placement::place_grid_items;
use track_sizing::{
    determine_if_item_crosses_flexible_or_intrinsic_tracks, resolve_item_track_indexes, track_sizing_algorithm,
};
use types::{CellOccupancyMatrix, GridTrack, NamedLineResolver, TrackCounts};

#[cfg(feature = "detailed_layout_info")]
use types::{GridItem, GridTrackKind};

pub(crate) use types::{GridCoordinate, GridLine, OriginZeroLine};

mod alignment;
mod explicit_grid;
mod implicit_grid;
mod lanes;
mod placement;
mod track_sizing;
mod types;
mod util;

/// Grid layout algorithm
/// This consists of a few phases:
///   - Resolving the explicit grid
///   - Placing items (which also resolves the implicit grid)
///   - Track (row/column) sizing
///   - Alignment & Final item placement
pub fn compute_grid_layout<Tree: LayoutGridContainer>(
    tree: &mut Tree,
    node: NodeId,
    inputs: LayoutInput,
) -> LayoutOutput {
    let LayoutInput { known_dimensions, parent_size, available_space, run_mode, .. } = inputs;

    let style = tree.get_grid_container_style(node);
    // 刀 k383㊱ R6936：容器写向旗提前快照（style 借 tree 不可变引用，导出臂
    // 处 tree 已被 DetailedGridInfo 可变借用，原地读会 E0502）。
    let grid_vertical_wm = style.grid_vertical_writing_mode();
    let direction = style.direction();

    // 1. Compute "available grid space"
    // https://www.w3.org/TR/css-grid-1/#available-grid-space
    let aspect_ratio = style.aspect_ratio();
    let padding = style.padding().resolve_or_zero(parent_size.width, |val, basis| tree.calc(val, basis));
    let border = style.border().resolve_or_zero(parent_size.width, |val, basis| tree.calc(val, basis));
    let padding_border = padding + border;
    let padding_border_size = padding_border.sum_axes();
    let box_sizing_adjustment =
        if style.box_sizing() == BoxSizing::ContentBox { padding_border_size } else { Size::ZERO };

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
    let preferred_size = if inputs.sizing_mode == SizingMode::InherentSize {
        style
            .size()
            .maybe_resolve(parent_size, |val, basis| tree.calc(val, basis))
            .maybe_apply_aspect_ratio(style.aspect_ratio())
            .maybe_add(box_sizing_adjustment)
    } else {
        Size::NONE
    };

    // Scrollbar gutters are reserved when the `overflow` property is set to `Overflow::Scroll`.
    // However, the axis are switched (transposed) because a node that scrolls vertically needs
    // *horizontal* space to be reserved for a scrollbar
    let scrollbar_gutter = style.overflow().transpose().map(|overflow| match overflow {
        Overflow::Scroll => style.scrollbar_width(),
        _ => 0.0,
    });
    let mut content_box_inset = padding_border;
    content_box_inset.bottom += scrollbar_gutter.y;

    match direction {
        Direction::Ltr => content_box_inset.right += scrollbar_gutter.x,
        Direction::Rtl => content_box_inset.left += scrollbar_gutter.x,
    };

    let align_content = style.align_content().unwrap_or(AlignContent::STRETCH);
    let justify_content = style.justify_content().unwrap_or(JustifyContent::STRETCH);
    let align_items = style.align_items();
    let justify_items = style.justify_items();

    // Note: we avoid accessing the grid rows/columns methods more than once as this can
    // cause an expensive-ish computation
    let grid_template_columns = style.grid_template_columns();
    let grid_template_rows = style.grid_template_rows();
    let grid_auto_columns = style.grid_auto_columns();
    let grid_auto_rows = style.grid_auto_rows();

    let constrained_available_space = known_dimensions
        .or(preferred_size)
        .map(|size| size.map(AvailableSpace::Definite))
        .unwrap_or(available_space)
        .maybe_clamp(min_size, max_size)
        .maybe_max(padding_border_size);

    let available_grid_space = Size {
        width: constrained_available_space
            .width
            .map_definite_value(|space| space - content_box_inset.horizontal_axis_sum()),
        height: constrained_available_space
            .height
            .map_definite_value(|space| space - content_box_inset.vertical_axis_sum()),
    };

    let outer_node_size =
        known_dimensions.or(preferred_size).maybe_clamp(min_size, max_size).maybe_max(padding_border_size);
    let inner_node_size = Size {
        width: outer_node_size.width.map(|space| space - content_box_inset.horizontal_axis_sum()),
        height: outer_node_size.height.map(|space| space - content_box_inset.vertical_axis_sum()),
    };

    debug_log!("parent_size", dbg:parent_size);
    debug_log!("outer_node_size", dbg:outer_node_size);
    debug_log!("inner_node_size", dbg:inner_node_size);

    // Short-circuit layout if the container's size is fully determined by the container's size and the run mode
    // is ComputeSize (and thus the container's size is all that we're interested in)
    if run_mode == RunMode::ComputeSize {
        if let Size { width: Some(width), height: Some(height) } = outer_node_size {
            return LayoutOutput::from_outer_size(Size { width, height });
        }

        // We can also short-circuit if the width is known and only the width has been requested.
        if inputs.axis == RequestedAxis::Horizontal {
            if let Some(width) = outer_node_size.width {
                return LayoutOutput::from_outer_size(Size { width, height: 0.0 });
            }
        }
    }

    // 刀 k38391（css-writing-modes-3 §7.1）：own-vertical grid 物理帧空间转置。
    // engine 对「自身竖排＋父横排」grid 容器不做输入/输出帧交换（tree.rs 谓词置
    // 旗），而 taffy grid 内部本按转置语义运行：行向量（块轴）落 taffy Y 槽＝物理
    // X，列向量（行内轴）落 taffy X 槽＝物理 Y——子树经 converter 交换帧已一致
    // （k38380 起 item 侧通道同约定）。容器自身的可用空间/尺寸槽此前仍按物理喂入
    // ：行轴自由空间吃物理高槽（vertical-lr space-between 第二行 x=260 应 360、
    // space-around 首行 55 应 80；探针 probe_dist_vertical 双臂实证），此处把空间
    // 槽组整体转置，输出侧（下方三处 LayoutOutput）逆转置回物理帧。上方
    // ComputeSize 短路读物理 outer_node_size 返回，天然物理帧无需处理。
    // scrollbar gutter 物理轴（物理水平滚动预留）转置后落错槽——竖排＋滚动容器
    // 无语料驱动 FIXME(k38391)。基线导出值仍取转置帧 y_position（既有通道口径，
    // 引擎消费侧未做轴还原 FIXME(k38391)）。
    let grid_space_transpose = style.grid_space_transpose();
    // Size 槽对调（w↔h）；Rect 转置（top↔left、bottom↔right＝行内轴槽收物理
    // 纵向 inset、块轴槽收物理横向 inset）。
    fn transpose_size<T>(s: Size<T>) -> Size<T> {
        Size { width: s.height, height: s.width }
    }
    fn transpose_rect<T>(r: Rect<T>) -> Rect<T> {
        Rect { top: r.left, bottom: r.right, left: r.top, right: r.bottom }
    }
    let (content_box_inset, padding, border) = if grid_space_transpose {
        (transpose_rect(content_box_inset), transpose_rect(padding), transpose_rect(border))
    } else {
        (content_box_inset, padding, border)
    };
    let padding_border_size = if grid_space_transpose { transpose_size(padding_border_size) } else { padding_border_size };
    let (min_size, max_size, preferred_size) = if grid_space_transpose {
        (transpose_size(min_size), transpose_size(max_size), transpose_size(preferred_size))
    } else {
        (min_size, max_size, preferred_size)
    };
    let (known_dimensions, available_space, available_grid_space, outer_node_size, mut inner_node_size) =
        if grid_space_transpose {
            (
                transpose_size(known_dimensions),
                transpose_size(available_space),
                transpose_size(available_grid_space),
                transpose_size(outer_node_size),
                transpose_size(inner_node_size),
            )
        } else {
            (known_dimensions, available_space, available_grid_space, outer_node_size, inner_node_size)
        };

    // 绝对定位子元素不是 grid item：不参与摆放、不创建隐式轨道
    // （css-grid-1 §9 abspos/positioned-grid-items-should-not-create-implicit-tracks；
    // display:none 子元素同理不占格）。轨道数估算迭代必须与下方
    // in_flow_children_iter 同一过滤谓词，否则 abspos 子元素的 grid-column/row
    // 定线会以幻影隐式轨道抬高 est→final counts，令 abspos「不存在线」解析
    // （try_into_track_vec_index 越界返 None → padding-box 包含块回退）失效。
    let get_child_styles_iter = |node| {
        tree.child_ids(node)
            .map(|child_node: NodeId| tree.get_grid_child_style(child_node))
            .filter(|style| {
                style.box_generation_mode() != BoxGenerationMode::None && style.position() != Position::Absolute
            })
    };
    let child_styles_iter = get_child_styles_iter(node);

    // 2. Resolve the explicit grid

    // This is very similar to the inner_node_size except if the inner_node_size is not definite but the node
    // has a min- or max- size style then that will be used in it's place.
    let auto_fit_container_size = outer_node_size
        .or(max_size)
        .or(min_size)
        .maybe_clamp(min_size, max_size)
        .maybe_max(padding_border_size)
        .maybe_sub(content_box_inset.sum_axes());

    // If the grid container has a definite size or max size in the relevant axis:
    //   - then the number of repetitions is the largest possible positive integer that does not cause the grid to overflow the content
    //     box of its grid container.
    // Otherwise, if the grid container has a definite min size in the relevant axis:
    //   - then the number of repetitions is the smallest possible positive integer that fulfills that minimum requirement
    // Otherwise, the specified track list repeats only once.
    let auto_repeat_fit_strategy = outer_node_size.or(max_size).map(|val| match val {
        Some(_) => AutoRepeatStrategy::MaxRepetitionsThatDoNotOverflow,
        None => AutoRepeatStrategy::MinRepetitionsThatDoOverflow,
    });

    // ZW-K3834: auto-repeat 段内内在轨道的重复计数与统一取底都用 item 的最大确定
    // 外尺寸（css-grid-1 §7.2.5 以 min-content contribution 定寸）。摆放（§7.5）在
    // 显式轨解析之后才能进行，此阶段唯一可得的内容基尺寸是 item 的确定 outer size
    //（definite size + margin/border/padding）；内容定寸（width:auto 等）item 的
    // 真实贡献要到 §12.5 才可测，此处按 0 计。
    // FIXME(k3834): 内容定寸 item 的 min-content 贡献需预置测量通道，目前按 0 计。
    let mut intrinsic_contribution = Size { width: 0.0, height: 0.0 };
    for child_id in tree.child_ids(node) {
        let child_style = tree.get_grid_child_style(child_id);
        if child_style.box_generation_mode() == BoxGenerationMode::None
            || child_style.position() == Position::Absolute
        {
            continue;
        }
        let calc = |val, basis| tree.calc(val, basis);
        let definite_size = child_style.size().map(|dim| dim.into_option().unwrap_or(0.0));
        let child_offsets = child_style.padding().resolve_or_zero(auto_fit_container_size.width, calc)
            + child_style.border().resolve_or_zero(auto_fit_container_size.width, calc)
            + child_style.margin().resolve_or_zero(auto_fit_container_size.width, calc);
        intrinsic_contribution.width =
            f32_max(intrinsic_contribution.width, definite_size.width + child_offsets.horizontal_axis_sum());
        intrinsic_contribution.height =
            f32_max(intrinsic_contribution.height, definite_size.height + child_offsets.vertical_axis_sum());
    }

    // Compute the number of rows and columns in the explicit grid *template*
    // (explicit tracks from grid_areas are computed separately below)
    let (col_auto_repetition_count, grid_template_col_count) = compute_explicit_grid_size_in_axis(
        &style,
        auto_fit_container_size.width,
        auto_repeat_fit_strategy.width,
        |val, basis| tree.calc(val, basis),
        AbsoluteAxis::Horizontal,
        intrinsic_contribution.width,
    );
    let (row_auto_repetition_count, grid_template_row_count) = compute_explicit_grid_size_in_axis(
        &style,
        auto_fit_container_size.height,
        auto_repeat_fit_strategy.height,
        |val, basis| tree.calc(val, basis),
        AbsoluteAxis::Vertical,
        intrinsic_contribution.height,
    );

    // type CustomIdent<'a> = <<Tree as LayoutPartialTree>::CoreContainerStyle<'_> as CoreStyle>::CustomIdent;
    let mut name_resolver = NamedLineResolver::new(&style, col_auto_repetition_count, row_auto_repetition_count);

    let explicit_col_count = grid_template_col_count.max(name_resolver.area_column_count());
    let explicit_row_count = grid_template_row_count.max(name_resolver.area_row_count());

    name_resolver.set_explicit_column_count(explicit_col_count);
    name_resolver.set_explicit_row_count(explicit_row_count);

    // 2.5 CSS Grid 3 Grid Lanes（瀑布流）独立布局分支：仅 `display: grid-lanes` 且存在
    // 显式网格轨道或显式定轨子项时进入，不影响常规 `display: grid` 与 0-track 既有案。
    if style.grid_is_lanes()
        && lanes::should_use_grid_lanes(
            tree,
            node,
            style.grid_lanes_axis(),
            explicit_col_count,
            explicit_row_count,
            &name_resolver,
        )
    {
        drop(child_styles_iter);
        drop(grid_template_rows);
        drop(grid_template_columns);
        drop(grid_auto_rows);
        drop(grid_auto_columns);
        drop(style);
        if let Some(lanes_out) = lanes::compute_grid_lanes_layout(
            tree,
            node,
            lanes::GridLanesContext {
                run_mode,
                direction,
                grid_vertical_wm,
                grid_space_transpose,
                explicit_col_count,
                explicit_row_count,
                name_resolver: &name_resolver,
                padding,
                border,
                content_box_inset,
                padding_border_size,
                scrollbar_gutter,
                min_size,
                max_size,
                preferred_size,
                known_dimensions,
                available_grid_space,
                inner_node_size,
                intrinsic_contribution,
                align_content,
                justify_content,
                align_items,
                justify_items,
            },
        ) {
            return lanes_out;
        }
        unreachable!("should_use_grid_lanes guaranteed Some");
    }

    // 3. Implicit Grid: Estimate Track Counts
    // Estimate the number of rows and columns in the implicit grid (= the entire grid)
    // This is necessary as part of placement. Doing it early here is a perf optimisation to reduce allocations.
    let (est_col_counts, est_row_counts) =
        compute_grid_size_estimate(explicit_col_count, explicit_row_count, direction, child_styles_iter);

    // 4. Grid Item Placement
    // Match items (children) to a definite grid position (row start/end and column start/end position)
    let mut items = Vec::with_capacity(tree.child_count(node));
    let mut cell_occupancy_matrix = CellOccupancyMatrix::with_track_counts(est_col_counts, est_row_counts);
    let in_flow_children_iter = || {
        tree.child_ids(node)
            .enumerate()
            .map(|(index, child_node)| (index, child_node, tree.get_grid_child_style(child_node)))
            .filter(|(_, _, style)| {
                style.box_generation_mode() != BoxGenerationMode::None && style.position() != Position::Absolute
            })
    };
    place_grid_items(
        &mut cell_occupancy_matrix,
        &mut items,
        in_flow_children_iter,
        direction,
        style.grid_auto_flow(),
        style.grid_is_lanes(),
        style.grid_lanes_fit_tolerance_zero(),
        align_items.unwrap_or(AlignItems::STRETCH),
        justify_items.unwrap_or(AlignItems::STRETCH),
        &name_resolver,
    );

    // Extract track counts from previous step (auto-placement can expand the number of tracks)
    let final_col_counts = *cell_occupancy_matrix.track_counts(AbsoluteAxis::Horizontal);
    let final_row_counts = *cell_occupancy_matrix.track_counts(AbsoluteAxis::Vertical);

    // 5. Initialize Tracks
    // Initialize (explicit and implicit) grid tracks (and gutters)
    // This resolves the min and max track sizing functions for all tracks and gutters
    let mut columns = GridTrackVec::new();
    let mut rows = GridTrackVec::new();
    let mut column_track_counts_for_init = final_col_counts;
    if direction.is_rtl() && final_col_counts.explicit <= 1 {
        column_track_counts_for_init.negative_implicit = final_col_counts.positive_implicit;
        column_track_counts_for_init.positive_implicit = final_col_counts.negative_implicit;
    }
    initialize_grid_tracks(
        &mut columns,
        column_track_counts_for_init,
        &style,
        AbsoluteAxis::Horizontal,
        intrinsic_contribution.width,
        |column_index| {
            let occupancy_index = if direction.is_rtl() {
                rtl_column_occupancy_index_for_initialization(column_index, final_col_counts)
            } else {
                column_index
            };
            cell_occupancy_matrix.column_is_occupied(occupancy_index)
        },
    );
    initialize_grid_tracks(
        &mut rows,
        final_row_counts,
        &style,
        AbsoluteAxis::Vertical,
        intrinsic_contribution.height,
        |row_index| cell_occupancy_matrix.row_is_occupied(row_index),
    );
    if direction.is_rtl() {
        reverse_non_gutter_tracks(&mut columns, final_col_counts);
    }

    drop(grid_template_rows);
    drop(grid_template_columns);
    drop(grid_auto_rows);
    drop(grid_auto_columns);
    drop(style);

    // 6. Track Sizing

    // Convert grid placements in origin-zero coordinates to indexes into the GridTrack (rows and columns) vectors
    // This computation is relatively trivial, but it requires the final number of negative (implicit) tracks in
    // each axis, and doing it up-front here means we don't have to keep repeating that calculation
    resolve_item_track_indexes(&mut items, final_col_counts, final_row_counts);
    // For each item, and in each axis, determine whether the item crosses any flexible (fr) tracks
    // Record this as a boolean (per-axis) on each item for later use in the track-sizing algorithm
    determine_if_item_crosses_flexible_or_intrinsic_tracks(&mut items, &columns, &rows);

    // Determine if the grid has any baseline aligned items
    // 刀 k383⑱：last baseline 同计入（grid 基线通道按 first 近似，FIXME css-align-3 §4.2）。
    let has_baseline_aligned_item = items
        .iter()
        .any(|item| matches!(item.align_self.keyword, AlignItemsKeyword::Baseline | AlignItemsKeyword::LastBaseline));
    // 刀 k383㏍：列平行（justify-items/justify-self: baseline*）基线共享组旗
    //（css-align-3 §9.2）——Inline 轨道 sizing 与 rerun 传真旗，Block 轴仍 false。
    let has_justify_baseline_item = items
        .iter()
        .any(|item| matches!(item.justify_self.keyword, AlignItemsKeyword::Baseline | AlignItemsKeyword::LastBaseline));

    // Track whether the grid container's inner size was initially indefinite before
    // intrinsic track sizing filled it in (used for Step 7 percentage/calc gutter re-resolution).
    let initial_inner_width_indefinite = inner_node_size.width.is_none();
    let initial_inner_height_indefinite = inner_node_size.height.is_none();

    // Run track sizing algorithm for Inline axis
    track_sizing_algorithm(
        tree,
        AbstractAxis::Inline,
        min_size.get(AbstractAxis::Inline),
        max_size.get(AbstractAxis::Inline),
        justify_content,
        align_content,
        available_grid_space,
        inner_node_size,
        &mut columns,
        &mut rows,
        &mut items,
        |track: &GridTrack, parent_size: Option<f32>, tree: &Tree| {
            track.max_track_sizing_function.definite_value(parent_size, |val, basis| tree.calc(val, basis))
        },
        has_baseline_aligned_item,
        has_justify_baseline_item,
    );
    let initial_column_sum = columns.iter().map(|track| track.base_size).sum::<f32>();
    inner_node_size.width = inner_node_size.width.or_else(|| initial_column_sum.into());

    items.iter_mut().for_each(|item| item.grid_area_size_cache = None);

    // Run track sizing algorithm for Block axis
    track_sizing_algorithm(
        tree,
        AbstractAxis::Block,
        min_size.get(AbstractAxis::Block),
        max_size.get(AbstractAxis::Block),
        align_content,
        justify_content,
        available_grid_space,
        inner_node_size,
        &mut rows,
        &mut columns,
        &mut items,
        |track: &GridTrack, _, _| Some(track.base_size),
        false, // TODO: Support baseline alignment in the vertical axis
        false, // 刀 k383㏍：列平行基线组仅在 Inline pass 解析，shim 存量消费
    );
    let initial_row_sum = rows.iter().map(|track| track.base_size).sum::<f32>();
    inner_node_size.height = inner_node_size.height.or_else(|| initial_row_sum.into());

    debug_log!("initial_column_sum", dbg:initial_column_sum);
    debug_log!(dbg: columns.iter().map(|track| track.base_size).collect::<Vec<_>>());
    debug_log!("initial_row_sum", dbg:initial_row_sum);
    debug_log!(dbg: rows.iter().map(|track| track.base_size).collect::<Vec<_>>());

    // 6. Compute container size
    let resolved_style_size = known_dimensions.or(preferred_size);
    let mut container_border_box = Size {
        width: resolved_style_size
            .get(AbstractAxis::Inline)
            .unwrap_or_else(|| initial_column_sum + content_box_inset.horizontal_axis_sum())
            .maybe_clamp(min_size.width, max_size.width)
            .max(padding_border_size.width),
        height: resolved_style_size
            .get(AbstractAxis::Block)
            .unwrap_or_else(|| initial_row_sum + content_box_inset.vertical_axis_sum())
            .maybe_clamp(min_size.height, max_size.height)
            .max(padding_border_size.height),
    };
    let mut container_content_box = Size {
        width: f32_max(0.0, container_border_box.width - content_box_inset.horizontal_axis_sum()),
        height: f32_max(0.0, container_border_box.height - content_box_inset.vertical_axis_sum()),
    };

    // If only the container's size has been requested
    if run_mode == RunMode::ComputeSize {
        // 刀 k38391：输出侧逆转置回物理帧（engine 对自身盒不做 extract 交换）。
        let output_border_box =
            if grid_space_transpose { transpose_size(container_border_box) } else { container_border_box };
        return LayoutOutput::from_outer_size(output_border_box);
    }

    // 7. Resolve percentage track base sizes
    // In the case of an indefinitely sized container these resolve to zero during the "Initialise Tracks" step
    // and therefore need to be re-resolved here based on the content-sized content box of the container
    if !available_grid_space.width.is_definite() || initial_inner_width_indefinite {
        for column in &mut columns {
            if available_grid_space.width.is_definite() && column.kind != types::GridTrackKind::Gutter {
                continue;
            }
            let min: Option<f32> = column
                .min_track_sizing_function
                .resolved_percentage_size(container_content_box.width, |val, basis| tree.calc(val, basis));
            let max: Option<f32> = column
                .max_track_sizing_function
                .resolved_percentage_size(container_content_box.width, |val, basis| tree.calc(val, basis));
            column.base_size = column.base_size.maybe_clamp(min, max);
        }
    }
    if !available_grid_space.height.is_definite() || initial_inner_height_indefinite {
        for row in &mut rows {
            if available_grid_space.height.is_definite() && row.kind != types::GridTrackKind::Gutter {
                continue;
            }
            let min: Option<f32> = row
                .min_track_sizing_function
                .resolved_percentage_size(container_content_box.height, |val, basis| tree.calc(val, basis));
            let max: Option<f32> = row
                .max_track_sizing_function
                .resolved_percentage_size(container_content_box.height, |val, basis| tree.calc(val, basis));
            row.base_size = row.base_size.maybe_clamp(min, max);
        }
    }

    // Column sizing must be re-run (once) if:
    //   - The grid container's width was initially indefinite and there are any columns with percentage track sizing functions
    //   - Any grid item crossing an intrinsically sized track's min content contribution width has changed
    // TODO: Only rerun sizing for tracks that actually require it rather than for all tracks if any need it.
    let mut rerun_column_sizing;
    let mut intrinsic_column_contribution_changed = false;

    let has_percentage_column = columns.iter().any(|track| track.uses_percentage());
    let has_percentage_row = rows.iter().any(|track| track.uses_percentage());
    let parent_width_indefinite = !available_space.width.is_definite();
    rerun_column_sizing = parent_width_indefinite && has_percentage_column;

    if !rerun_column_sizing {
        intrinsic_column_contribution_changed =
            items.iter_mut().filter(|item| item.crosses_intrinsic_column).any(|item| {
                let grid_area_size = item.grid_area_size(
                    AbstractAxis::Inline,
                    &columns,
                    &rows,
                    inner_node_size,
                    |track: &GridTrack, _| Some(track.base_size),
                    &|val, basis| tree.calc(val, basis),
                );
                let available_space = grid_area_size.with(AbstractAxis::Inline, None);
                let new_min_content_contribution =
                    item.min_content_contribution(AbstractAxis::Inline, tree, grid_area_size, available_space);

                let has_changed = Some(new_min_content_contribution) != item.min_content_contribution_cache.width;

                item.grid_area_size_cache = Some(grid_area_size);
                item.min_content_contribution_cache.width = Some(new_min_content_contribution);
                item.max_content_contribution_cache.width = None;
                item.minimum_contribution_cache.width = None;

                has_changed
            });
        rerun_column_sizing = intrinsic_column_contribution_changed;
    } else {
        // Clear intrinsic width caches
        items.iter_mut().for_each(|item| {
            item.grid_area_size_cache = None;
            item.min_content_contribution_cache.width = None;
            item.max_content_contribution_cache.width = None;
            item.minimum_contribution_cache.width = None;
        });
    }

    let mut intrinsic_row_contribution_changed = false;

    if rerun_column_sizing {
        // Re-run track sizing algorithm for Inline axis
        track_sizing_algorithm(
            tree,
            AbstractAxis::Inline,
            min_size.get(AbstractAxis::Inline),
            max_size.get(AbstractAxis::Inline),
            justify_content,
            align_content,
            available_grid_space,
            inner_node_size,
            &mut columns,
            &mut rows,
            &mut items,
            |track: &GridTrack, _, _| Some(track.base_size),
            has_baseline_aligned_item,
            has_justify_baseline_item,
        );

        // Row sizing must be re-run (once) if:
        //   - The grid container's height was initially indefinite and there are any rows with percentage track sizing functions
        //   - Any grid item crossing an intrinsically sized track's min content contribution height has changed
        // TODO: Only rerun sizing for tracks that actually require it rather than for all tracks if any need it.
        let mut rerun_row_sizing;

        let parent_height_indefinite = !available_space.height.is_definite();
        rerun_row_sizing = parent_height_indefinite && has_percentage_row;

        if !rerun_row_sizing {
            intrinsic_row_contribution_changed =
                items.iter_mut().filter(|item| item.crosses_intrinsic_column).any(|item| {
                    let grid_area_size = item.grid_area_size(
                        AbstractAxis::Block,
                        &rows,
                        &columns,
                        inner_node_size,
                        |track: &GridTrack, _| Some(track.base_size),
                        &|val, basis| tree.calc(val, basis),
                    );
                    let available_space = grid_area_size.with(AbstractAxis::Block, None);
                    let new_min_content_contribution =
                        item.min_content_contribution(AbstractAxis::Block, tree, grid_area_size, available_space);

                    let has_changed = Some(new_min_content_contribution) != item.min_content_contribution_cache.height;

                    item.grid_area_size_cache = Some(grid_area_size);
                    item.min_content_contribution_cache.height = Some(new_min_content_contribution);
                    item.max_content_contribution_cache.height = None;
                    item.minimum_contribution_cache.height = None;

                    has_changed
                });
            rerun_row_sizing = intrinsic_row_contribution_changed;
        } else {
            items.iter_mut().for_each(|item| {
                // Clear intrinsic height caches
                item.grid_area_size_cache = None;
                item.min_content_contribution_cache.height = None;
                item.max_content_contribution_cache.height = None;
                item.minimum_contribution_cache.height = None;
            });
        }

        if rerun_row_sizing {
            // Re-run track sizing algorithm for Block axis
            track_sizing_algorithm(
                tree,
                AbstractAxis::Block,
                min_size.get(AbstractAxis::Block),
                max_size.get(AbstractAxis::Block),
                align_content,
                justify_content,
                available_grid_space,
                inner_node_size,
                &mut rows,
                &mut columns,
                &mut items,
                |track: &GridTrack, _, _| Some(track.base_size),
                false, // TODO: Support baseline alignment in the vertical axis
                false, // 刀 k383㏍：列平行基线组仅在 Inline pass 解析，shim 存量消费
            );
        }
    }

    if (intrinsic_column_contribution_changed && !has_percentage_column)
        || (intrinsic_row_contribution_changed && !has_percentage_row)
    {
        let final_column_sum = columns.iter().map(|track| track.base_size).sum::<f32>();
        let final_row_sum = rows.iter().map(|track| track.base_size).sum::<f32>();

        if intrinsic_column_contribution_changed && !has_percentage_column {
            container_border_box.width = resolved_style_size
                .get(AbstractAxis::Inline)
                .unwrap_or_else(|| final_column_sum + content_box_inset.horizontal_axis_sum())
                .maybe_clamp(min_size.width, max_size.width)
                .max(padding_border_size.width);
            container_content_box.width =
                f32_max(0.0, container_border_box.width - content_box_inset.horizontal_axis_sum());
        }

        if intrinsic_row_contribution_changed && !has_percentage_row {
            container_border_box.height = resolved_style_size
                .get(AbstractAxis::Block)
                .unwrap_or_else(|| final_row_sum + content_box_inset.vertical_axis_sum())
                .maybe_clamp(min_size.height, max_size.height)
                .max(padding_border_size.height);
            container_content_box.height =
                f32_max(0.0, container_border_box.height - content_box_inset.vertical_axis_sum());
        }
    }

    // If only the container's size has been requested
    if run_mode == RunMode::ComputeSize {
        // 刀 k38391：输出侧逆转置（同上）。
        let output_border_box =
            if grid_space_transpose { transpose_size(container_border_box) } else { container_border_box };
        return LayoutOutput::from_outer_size(output_border_box);
    }

    // 8. Track Alignment

    // Align columns
    let inline_size_without_scrollbar = f32_max(container_border_box.width - padding_border_size.width, 0.0);
    let inline_scrollbar_gutter_for_alignment = f32_min(scrollbar_gutter.x, inline_size_without_scrollbar);
    align_tracks(
        container_content_box.get(AbstractAxis::Inline),
        Line {
            start: padding.left + if direction.is_rtl() { inline_scrollbar_gutter_for_alignment } else { 0.0 },
            end: padding.right + if direction.is_rtl() { 0.0 } else { inline_scrollbar_gutter_for_alignment },
        },
        Line { start: border.left, end: border.right },
        &mut columns,
        justify_content,
        direction.is_rtl(),
    );
    // Align rows
    align_tracks(
        container_content_box.get(AbstractAxis::Block),
        Line { start: padding.top, end: padding.bottom },
        Line { start: border.top, end: border.bottom },
        &mut rows,
        align_content,
        false,
    );

    // 9. Size, Align, and Position Grid Items

    #[cfg_attr(not(feature = "content_size"), allow(unused_mut))]
    let mut item_content_size_contribution = Size::ZERO;

    // Sort items back into original order to allow them to be matched up with styles
    items.sort_by_key(|item| item.source_order);

    let container_alignment_styles = InBothAbsAxis { horizontal: justify_items, vertical: align_items };

    // 刀 k383㉟（css-align-3 §4.2 + css-grid-1 §9.2）：last-baseline 参与行的
    // 共享线 flush 到行块轴 END 缘——线 = row_size − max_j(h_j − d_last_j)
    //（基线到行末缘距离最大的项贴行末，css-flexbox-1 §8.3 同则），项 y = 线
    // − d_last。k383⑱ 旧模型 last 同 first 近似（flush-start 线 = max d），
    // 定高行下组被钉行顶（flex-align-baseline-grid-001 T3/T4 want 65/125
    // got 45/110 实证）。内容行行高恰容组（intrinsic shim 公式与风味无关），
    // 覆写恒等旧 shim；仅定高/超额行产生位移。行内 align-self start/end 项
    // 不参与（chrome 行为，探针 T5/T6 行项位不变实证）。
    let mut last_line_inset_by_row: Vec<f32> = Vec::with_capacity(rows.len());
    last_line_inset_by_row.resize(rows.len(), 0.0);
    for item in items.iter() {
        if item.baseline_last_flavor {
            let d_last = item.last_baseline.or(item.baseline).unwrap_or(0.0);
            let inset = (item.baseline_measured_height - d_last).max(0.0);
            let idx = item.row_indexes.start as usize;
            if idx < last_line_inset_by_row.len() && inset > last_line_inset_by_row[idx] {
                last_line_inset_by_row[idx] = inset;
            }
        }
    }

    // Position in-flow children (stored in items vector)
    for (index, item) in items.iter_mut().enumerate() {
        // 刀 k38389（勘形期取号 k38388；css-align-3 §12.8 + css-grid-1 §12）：content-distribution
        // （space-between/around/evenly）把自由空间分配在轨道之间，不归任何轨道；
        // item 的 grid area 以其跨过的末条轨道自身 extent（offset+base_size）收边，
        // 不得吃进尾线哨兵携带的下一轨对齐偏移（否则首轨区域吞并 distributed gap，
        // item 被拉伸——grid-justify-content-distribution-001 "width expected 20
        // but got 280"）。normal/center 下带整体平移、尾线哨兵位＝末轨末缘，恒等。
        let last_row_idx = item.row_indexes.end as usize - 1;
        let last_col_idx = item.column_indexes.end as usize - 1;
        let grid_area = Rect {
            top: rows[item.row_indexes.start as usize + 1].offset,
            bottom: rows[last_row_idx].offset + rows[last_row_idx].base_size,
            left: columns[item.column_indexes.start as usize + 1].offset,
            right: columns[last_col_idx].offset + columns[last_col_idx].base_size,
        };
        let baseline_shim = if item.baseline_last_flavor {
            // 刀 k383㉟：flush-end 线（见上方预表注）——shim 仍作顶 margin 进
            // placement，y = row_top + margin_top + shim ≡ 线 − d_last。
            let row_idx = item.row_indexes.start as usize;
            let row_size = grid_area.bottom - grid_area.top;
            let inset =
                if row_idx < last_line_inset_by_row.len() { last_line_inset_by_row[row_idx] } else { 0.0 };
            let d_last = item.last_baseline.or(item.baseline).unwrap_or(0.0);
            row_size - inset - d_last
        } else {
            item.baseline_shim
        };
        #[cfg_attr(not(feature = "content_size"), allow(unused_variables))]
        let (content_size_contribution, y_position, height) = align_and_position_item(
            tree,
            item.node,
            index as u32,
            grid_area,
            container_alignment_styles,
            baseline_shim,
            item.baseline_shim_inline,
            direction,
            grid_vertical_wm,
        );
        item.y_position = y_position;
        item.height = height;

        #[cfg(feature = "content_size")]
        {
            item_content_size_contribution = item_content_size_contribution.f32_max(content_size_contribution);
        }
    }

    // Position hidden and absolutely positioned children
    let mut order = items.len() as u32;
    (0..tree.child_count(node)).for_each(|index| {
        let child = tree.get_child_id(node, index);
        let child_style = tree.get_grid_child_style(child);

        // Position hidden child
        if child_style.box_generation_mode() == BoxGenerationMode::None {
            drop(child_style);
            tree.set_unrounded_layout(child, &Layout::with_order(order));
            tree.perform_child_layout(
                child,
                Size::NONE,
                Size::NONE,
                Size::MAX_CONTENT,
                SizingMode::InherentSize,
                Line::FALSE,
            );
            order += 1;
            return;
        }

        // Position absolutely positioned child
        if child_style.position() == Position::Absolute {
            // Convert grid-col-{start/end} into Option's of indexes into the columns vector
            // The Option is None if the style property is Auto and an unresolvable Span
            let maybe_col_indexes = name_resolver
                .resolve_column_names(&child_style.grid_column())
                .into_origin_zero(final_col_counts.explicit)
                .resolve_absolutely_positioned_grid_tracks()
                .map(|maybe_grid_line| {
                    maybe_grid_line
                        .map(|line: OriginZeroLine| {
                            if direction.is_rtl() {
                                OriginZeroLine(final_col_counts.explicit as i16 - line.0)
                            } else {
                                line
                            }
                        })
                        .and_then(|line| line.try_into_track_vec_index(final_col_counts))
                });
            let maybe_col_indexes = if direction.is_rtl() {
                Line { start: maybe_col_indexes.end, end: maybe_col_indexes.start }
            } else {
                maybe_col_indexes
            };
            // Convert grid-row-{start/end} into Option's of indexes into the row vector
            // The Option is None if the style property is Auto and an unresolvable Span
            let maybe_row_indexes = name_resolver
                .resolve_row_names(&child_style.grid_row())
                .into_origin_zero(final_row_counts.explicit)
                .resolve_absolutely_positioned_grid_tracks()
                .map(|maybe_grid_line| {
                    maybe_grid_line.and_then(|line: OriginZeroLine| line.try_into_track_vec_index(final_row_counts))
                });

            let grid_area = Rect {
                top: maybe_row_indexes.start.map(|index| rows[index].offset).unwrap_or(border.top),
                bottom: maybe_row_indexes
                    .end
                    .map(|index| rows[index].offset)
                    .unwrap_or(container_border_box.height - border.bottom - scrollbar_gutter.y),
                left: maybe_col_indexes.start.map(|index| columns[index].offset).unwrap_or_else(|| {
                    if direction.is_rtl() {
                        border.left + scrollbar_gutter.x
                    } else {
                        border.left
                    }
                }),
                right: maybe_col_indexes.end.map(|index| columns[index].offset).unwrap_or_else(|| {
                    if direction.is_rtl() {
                        container_border_box.width - border.right
                    } else {
                        container_border_box.width - border.right - scrollbar_gutter.x
                    }
                }),
            };
            drop(child_style);

            // TODO: Baseline alignment support for absolutely positioned items (should check if is actually specified)
            #[cfg_attr(not(feature = "content_size"), allow(unused_variables))]
            let (content_size_contribution, _, _) = align_and_position_item(
                tree,
                child,
                order,
                grid_area,
                container_alignment_styles,
                0.0,
                0.0, // 刀 k383㏍：abspos 项不参与列平行基线组
                direction,
                grid_vertical_wm,
            );
            #[cfg(feature = "content_size")]
            {
                item_content_size_contribution = item_content_size_contribution.f32_max(content_size_contribution);
            }

            order += 1;
        }
    });

    // Set detailed grid information
    #[cfg(feature = "detailed_layout_info")]
    tree.set_detailed_grid_info(
        node,
        DetailedGridInfo {
            rows: DetailedGridTracksInfo::from_grid_tracks_and_track_count(final_row_counts, rows),
            columns: DetailedGridTracksInfo::from_grid_tracks_and_track_count(final_col_counts, columns),
            items: items.iter().map(DetailedGridItemsInfo::from_grid_item).collect(),
        },
    );

    // If there are not items then return just the container size (no baseline)
    if items.is_empty() {
        // 刀 k38391：输出侧逆转置（同上方两处 ComputeSize 早退）。
        let output_border_box =
            if grid_space_transpose { transpose_size(container_border_box) } else { container_border_box };
        return LayoutOutput::from_outer_size(output_border_box);
    }

    // Determine the grid container baseline(s) (css-grid-1 §9.2 Baseline Export).
    // 刀 k383㋕：first 臂保持既有参与判定（Baseline|LastBaseline 首参与项，k383⑱
    // 计入形）；新增 last 导出臂——尾行参与项的 last 基线（margin 系，track_sizing
    // 同次测量存真值），行内测量未覆盖（行内参与 ≤1 skip）时跌 first 通道、再跌盒高
    // （与 first 臂合成形同构）。此前 last 槽恒 None＝消费侧 .or(first) 近似回退
    // （flex-align-baseline-grid-001 4F 实证）。
    items.sort_by_key(|item| item.row_indexes.start);

    // Get the row index of the first row containing items
    let first_row = items[0].row_indexes.start;

    // Create a slice of all of the items start in this row (taking advantage of the fact that we have just sorted the array)
    let first_row_items = &items[0..].split(|item| item.row_indexes.start != first_row).next().unwrap();

    // 尾行组（row_indexes.start 最大行）——last 基线集的导出行。
    let last_row = items[items.len() - 1].row_indexes.start;
    let last_row_items = items.split(|item| item.row_indexes.start != last_row).next_back().unwrap();

    let is_baseline_participant = |item: &GridItem| {
        matches!(item.align_self.keyword, AlignItemsKeyword::Baseline | AlignItemsKeyword::LastBaseline)
    };

    let first_item = first_row_items.iter().find(|item| is_baseline_participant(item)).unwrap_or(&first_row_items[0]);
    // 刀 k383㊱：无参与回退合成基线按容器写向分支（css-align-3 §5.2 +
    // css-writing-modes-3 §5.2——横排盒合成基线取末行盒底缘（盒高），竖排
    // 盒取中央（盒高半）。空 span 行内块载体无文本行盒基线。001 htb T5/T6
    // chrome 行线 35/100 = y+h 底缘、002/003 vm T5/T6 行线 25/87.5 = y+h/2
    // 中央联立实证；k383㉟ 定值的 htb 底缘形由本分支保留）。
    let first_fallback_d = if grid_vertical_wm { first_item.height / 2.0 } else { first_item.height };
    let grid_container_first_baseline = first_item.y_position + first_item.baseline.unwrap_or(first_fallback_d);

    // 刀 k383㉟：无参与回退取行尾项（视觉末项）——first 臂对称取行首项；
    // 旧 [0] 取序首项在 end 对齐行下 y 落行底缘（T6 item4 y=110 → 125 形），
    // chrome 取末项自身基线（T6 item6 → 100）。
    let last_item = last_row_items
        .iter()
        .rev()
        .find(|item| is_baseline_participant(item))
        .unwrap_or_else(|| last_row_items.last().expect("last_row_items non-empty"));
    let last_fallback_d = if grid_vertical_wm { last_item.height / 2.0 } else { last_item.height };
    let grid_container_last_baseline =
        last_item.y_position + last_item.last_baseline.or(last_item.baseline).unwrap_or(last_fallback_d);

    // 刀 k38391：输出侧逆转置回物理帧（尺寸与内容贡献两槽；基线仍转置帧口径，
    // 见入口注记 FIXME(k38391)）。
    let output_border_box =
        if grid_space_transpose { transpose_size(container_border_box) } else { container_border_box };
    let output_content_size_contribution = if grid_space_transpose {
        transpose_size(item_content_size_contribution)
    } else {
        item_content_size_contribution
    };
    let mut layout_output = LayoutOutput::from_sizes_and_baselines(
        output_border_box,
        output_content_size_contribution,
        Point { x: None, y: Some(grid_container_first_baseline) },
    );
    layout_output.last_baselines = Point { x: None, y: Some(grid_container_last_baseline) };
    layout_output
}

/// Reverses only non-gutter column tracks in-place while preserving line/gutter slots.
fn reverse_non_gutter_tracks(tracks: &mut [GridTrack], track_counts: TrackCounts) {
    // When the explicit grid has 0/1 tracks, visual RTL mirroring is entirely determined by implicit tracks.
    // Reverse all non-gutter tracks in that case.
    if track_counts.explicit <= 1 {
        const MIN_TRACK_VEC_LEN_TO_REVERSE_COLUMNS: usize = 5;
        if tracks.len() < MIN_TRACK_VEC_LEN_TO_REVERSE_COLUMNS {
            return;
        }
        let mut left = 1;
        let mut right = tracks.len() - 2;
        while left < right {
            tracks.swap(left, right);
            left += 2;
            right = right.saturating_sub(2);
        }
        return;
    }

    let explicit_track_count = track_counts.explicit as usize;
    if explicit_track_count < 2 {
        return;
    }

    let mut left = track_counts.negative_implicit as usize;
    let mut right = left + explicit_track_count - 1;
    while left < right {
        tracks.swap((2 * left) + 1, (2 * right) + 1);
        left += 1;
        right = right.saturating_sub(1);
    }
}

/// Maps initialized column indexes to occupancy-matrix indexes for auto-fit collapsing in RTL.
fn rtl_column_occupancy_index_for_initialization(column_index: usize, track_counts: TrackCounts) -> usize {
    if track_counts.explicit <= 1 {
        return track_counts.len() - column_index - 1;
    }

    let explicit_start = track_counts.negative_implicit as usize;
    let explicit_end = explicit_start + track_counts.explicit as usize;
    if (explicit_start..explicit_end).contains(&column_index) {
        explicit_start + (explicit_end - column_index - 1)
    } else {
        column_index
    }
}

/// Information from the computation of grid
#[derive(Debug, Clone, PartialEq)]
#[cfg(feature = "detailed_layout_info")]
pub struct DetailedGridInfo {
    /// <https://drafts.csswg.org/css-grid-1/#grid-row>
    pub rows: DetailedGridTracksInfo,
    /// <https://drafts.csswg.org/css-grid-1/#grid-column>
    pub columns: DetailedGridTracksInfo,
    /// <https://drafts.csswg.org/css-grid-1/#grid-items>
    pub items: Vec<DetailedGridItemsInfo>,
}

/// Information from the computation of grids tracks
#[derive(Debug, Clone, PartialEq)]
#[cfg(feature = "detailed_layout_info")]
pub struct DetailedGridTracksInfo {
    /// Number of leading implicit grid tracks
    pub negative_implicit_tracks: u16,
    /// Number of explicit grid tracks
    pub explicit_tracks: u16,
    /// Number of trailing implicit grid tracks
    pub positive_implicit_tracks: u16,

    /// Gutters between tracks
    pub gutters: Vec<f32>,
    /// The used size of the tracks
    pub sizes: Vec<f32>,
}

#[cfg(feature = "detailed_layout_info")]
impl DetailedGridTracksInfo {
    /// Get the base_size of [`GridTrack`] with a kind [`types::GridTrackKind`]
    #[inline(always)]
    fn grid_track_base_size_of_kind(grid_tracks: &[GridTrack], kind: GridTrackKind) -> Vec<f32> {
        grid_tracks
            .iter()
            .filter_map(|track| match track.kind == kind {
                true => Some(track.base_size),
                false => None,
            })
            .collect()
    }

    /// Get the sizes of the gutters
    fn gutters_from_grid_track_layout(grid_tracks: &[GridTrack]) -> Vec<f32> {
        DetailedGridTracksInfo::grid_track_base_size_of_kind(grid_tracks, GridTrackKind::Gutter)
    }

    /// Get the sizes of the tracks
    fn sizes_from_grid_track_layout(grid_tracks: &[GridTrack]) -> Vec<f32> {
        DetailedGridTracksInfo::grid_track_base_size_of_kind(grid_tracks, GridTrackKind::Track)
    }

    /// Construct DetailedGridTracksInfo from TrackCounts and GridTracks
    fn from_grid_tracks_and_track_count(track_count: TrackCounts, grid_tracks: Vec<GridTrack>) -> Self {
        DetailedGridTracksInfo {
            negative_implicit_tracks: track_count.negative_implicit,
            explicit_tracks: track_count.explicit,
            positive_implicit_tracks: track_count.positive_implicit,
            gutters: DetailedGridTracksInfo::gutters_from_grid_track_layout(&grid_tracks),
            sizes: DetailedGridTracksInfo::sizes_from_grid_track_layout(&grid_tracks),
        }
    }
}

/// Grid area information from the placement algorithm
///
/// The values is 1-indexed grid line numbers bounding the area.
/// This matches the Chrome and Firefox's format as of 2nd Jan 2024.
#[derive(Debug, Clone, PartialEq)]
#[cfg(feature = "detailed_layout_info")]
pub struct DetailedGridItemsInfo {
    /// row-start with 1-indexed grid line numbers
    pub row_start: u16,
    /// row-end with 1-indexed grid line numbers
    pub row_end: u16,
    /// column-start with 1-indexed grid line numbers
    pub column_start: u16,
    /// column-end with 1-indexed grid line numbers
    pub column_end: u16,
}

/// Grid area information from the placement algorithm
#[cfg(feature = "detailed_layout_info")]
impl DetailedGridItemsInfo {
    /// Construct from GridItems
    #[inline(always)]
    fn from_grid_item(grid_item: &GridItem) -> Self {
        /// Conversion from the indexes of Vec<GridTrack> into 1-indexed grid line numbers. See [`GridItem::row_indexes`] or [`GridItem::column_indexes`]
        #[inline(always)]
        fn to_one_indexed_grid_line(grid_track_index: u16) -> u16 {
            grid_track_index / 2 + 1
        }

        DetailedGridItemsInfo {
            row_start: to_one_indexed_grid_line(grid_item.row_indexes.start),
            row_end: to_one_indexed_grid_line(grid_item.row_indexes.end),
            column_start: to_one_indexed_grid_line(grid_item.column_indexes.start),
            column_end: to_one_indexed_grid_line(grid_item.column_indexes.end),
        }
    }
}
