//! CSS Grid Layout Level 3 — Grid Lanes（瀑布流 / Masonry）布局算法。
//!
//! 复用了 Taffy 既有显式轨解析、命名线、轨道定寸与对齐定位基建，仅在容器声明
//! `display: grid-lanes` / `inline grid-lanes` 时介入，不影响常规 `display: grid`。
//!
//! <https://drafts.csswg.org/css-grid-3/#grid-lanes-layout>

use crate::LayoutGridContainer;
use crate::compute::common::alignment::{apply_alignment_fallback, compute_alignment_offset};
use crate::geometry::{AbsoluteAxis, AbstractAxis, InBothAbsAxis, Line, Point, Rect, Size};
use crate::style::{
    AlignContent, AlignContentKeyword, AlignItems, AlignSelf, AvailableSpace, BoxGenerationMode, BoxSizing, CoreStyle,
    Direction, GridContainerStyle, GridItemStyle, GridLanesAxis, GridLanesTolerance, JustifyContent, Position,
};
use crate::style_helpers::{TaffyAuto, TaffyMaxContent};
use crate::tree::{Layout, LayoutOutput, LayoutPartialTreeExt, NodeId, RunMode, SizingMode};
use crate::util::sys::{GridTrackVec, Vec, f32_max};
use crate::util::{MaybeMath, MaybeResolve, ResolveOrZero};

use super::alignment::{align_and_position_item, align_tracks};
use super::explicit_grid::initialize_grid_tracks;
use super::track_sizing::{
    determine_if_item_crosses_flexible_or_intrinsic_tracks, resolve_item_track_indexes, track_sizing_algorithm,
};
use super::types::{GridItem, GridTrack, GridTrackKind, NamedLineResolver, OriginZeroLine, TrackCounts};
#[cfg(feature = "detailed_layout_info")]
use super::{DetailedGridInfo, DetailedGridTracksInfo};

/// 传入 `compute_grid_lanes_layout` 的容器上下文（已由 `compute_grid_layout` 完成
/// padding/border/min/max/preferred/transpose 预处理）。
pub(super) struct GridLanesContext<'a, S: crate::CheapCloneStr> {
    /// 布局运行模式。
    pub run_mode: RunMode,
    /// 容器 direction。
    pub direction: Direction,
    /// 容器是否竖排。
    pub grid_vertical_wm: bool,
    /// 网格空间是否已转置。
    pub grid_space_transpose: bool,
    /// 显式列数。
    pub explicit_col_count: u16,
    /// 显式行数。
    pub explicit_row_count: u16,
    /// 命名线解析器。
    pub name_resolver: &'a NamedLineResolver<S>,
    /// 已解析 padding。
    pub padding: Rect<f32>,
    /// 已解析 border。
    pub border: Rect<f32>,
    /// 内容盒 inset。
    pub content_box_inset: Rect<f32>,
    /// padding + border 尺寸。
    pub padding_border_size: Size<f32>,
    /// 滚动条槽。
    pub scrollbar_gutter: Point<f32>,
    /// min-size。
    pub min_size: Size<Option<f32>>,
    /// max-size。
    pub max_size: Size<Option<f32>>,
    /// preferred size。
    pub preferred_size: Size<Option<f32>>,
    /// known dimensions。
    pub known_dimensions: Size<Option<f32>>,
    /// 可用网格空间。
    pub available_grid_space: Size<AvailableSpace>,
    /// 容器内尺寸。
    pub inner_node_size: Size<Option<f32>>,
    /// 子项确定尺寸贡献。
    pub intrinsic_contribution: Size<f32>,
    /// align-content。
    pub align_content: AlignContent,
    /// justify-content。
    pub justify_content: JustifyContent,
    /// align-items。
    pub align_items: Option<AlignItems>,
    /// justify-items。
    pub justify_items: Option<AlignItems>,
}

/// 单个入流子项在网格轴上的摆放描述。
struct LanesChildSpec {
    /// 子节点。
    node: NodeId,
    /// 文档序。
    source_order: u16,
    /// `Some((start_oz, end_oz))` 为显式定轨；`None` 为自动放置。
    definite_oz: Option<(i16, i16)>,
    /// 跨轨数（至少 1）。
    span: u16,
}

/// 已完成堆叠放置的项记录。
struct PlacedLanesItem {
    /// 子节点。
    node: NodeId,
    /// 文档序。
    source_order: u16,
    /// 逻辑网格轴起止轨索引（0..n_tracks）。
    track_start: usize,
    /// 跨轨数。
    span: usize,
    /// 堆叠轴起始位置（相对容器堆叠内容起缘）。
    stack_pos: f32,
    /// 项在堆叠轴的外盒尺寸（含堆叠轴 margin）。
    stack_outer_size: f32,
}

/// 预检 `display: grid-lanes` 容器是否应走独立 Grid Lanes 算法（存在显式网格轴轨道或
/// 显式定轨子项）；0-track 无定轨容器回退既有路径保持兼容性。
pub(super) fn should_use_grid_lanes<Tree: LayoutGridContainer>(
    tree: &Tree,
    node: NodeId,
    lanes_axis: GridLanesAxis,
    explicit_col_count: u16,
    explicit_row_count: u16,
    name_resolver: &NamedLineResolver<<Tree::GridContainerStyle<'_> as CoreStyle>::CustomIdent>,
) -> bool {
    let is_row_lanes = match lanes_axis {
        GridLanesAxis::Row => true,
        GridLanesAxis::Column => false,
        GridLanesAxis::Normal => explicit_row_count > 0 && explicit_col_count == 0,
    };
    // auto-fit/auto-fill 轨道计数与塌缩仍由常规 grid 路径负责；该域进 lanes
    // 路径会绕开 occupancy 驱动的塌缩，先把这部分网格容器留在常规路径。
    let container_style = tree.get_grid_container_style(node);
    let template_has_auto_repeat = if is_row_lanes {
        container_style.grid_template_rows()
    } else {
        container_style.grid_template_columns()
    }
    .is_some_and(|mut tracks| tracks.any(|track| track.is_auto_repetition()));
    drop(container_style);
    if template_has_auto_repeat {
        return false;
    }

    let explicit_grid_count = if is_row_lanes {
        explicit_row_count
    } else {
        explicit_col_count
    };
    if explicit_grid_count > 0 {
        return true;
    }
    for child_id in tree.child_ids(node) {
        let child_style = tree.get_grid_child_style(child_id);
        if child_style.box_generation_mode() == BoxGenerationMode::None || child_style.position() == Position::Absolute
        {
            continue;
        }
        let placement = if is_row_lanes {
            name_resolver
                .resolve_row_names(&child_style.grid_row())
                .into_origin_zero(0)
        } else {
            name_resolver
                .resolve_column_names(&child_style.grid_column())
                .into_origin_zero(0)
        };
        if placement.is_definite() {
            return true;
        }
    }
    false
}

/// 执行 CSS Grid 3 Grid Lanes 布局。
///
/// 若容器在网格轴无显式轨道且无任何显式定轨子项，返回 `None` 交由常规 grid 路径
/// 保持既有无轨回退语义（兼容 `row-minimum-size-grid-items-002/003`）。
pub(super) fn compute_grid_lanes_layout<Tree: LayoutGridContainer>(
    tree: &mut Tree,
    node: NodeId,
    ctx: GridLanesContext<'_, <Tree::GridContainerStyle<'_> as CoreStyle>::CustomIdent>,
) -> Option<LayoutOutput> {
    let style = tree.get_grid_container_style(node);
    let lanes_axis = style.grid_lanes_axis();
    let track_reverse = style.grid_lanes_track_reverse();
    let fill_reverse = style.grid_lanes_fill_reverse();
    let dense = style.grid_lanes_dense();
    let tolerance_spec = style.grid_lanes_tolerance();
    let raw_gap = style.gap();

    // 1. 判定网格轴与堆叠轴（https://drafts.csswg.org/css-grid-3/#grid-lanes-direction）
    let is_row_lanes = match lanes_axis {
        GridLanesAxis::Row => true,
        GridLanesAxis::Column => false,
        GridLanesAxis::Normal => ctx.explicit_row_count > 0 && ctx.explicit_col_count == 0,
    };
    let explicit_grid_count = if is_row_lanes {
        ctx.explicit_row_count
    } else {
        ctx.explicit_col_count
    };
    let grid_abs_axis = if is_row_lanes {
        AbsoluteAxis::Vertical
    } else {
        AbsoluteAxis::Horizontal
    };
    let grid_abstract_axis = if is_row_lanes {
        AbstractAxis::Block
    } else {
        AbstractAxis::Inline
    };
    let stack_abstract_axis = grid_abstract_axis.other();

    // 2. 收集入流子项在网格轴上的显式/自动摆放
    let mut specs: Vec<LanesChildSpec> = Vec::new();
    let mut min_oz: i16 = 0;
    let mut max_oz: i16 = explicit_grid_count as i16;
    let mut max_auto_span: u16 = 1;
    let mut any_definite = false;

    for (idx, child_id) in tree.child_ids(node).enumerate() {
        let child_style = tree.get_grid_child_style(child_id);
        if child_style.box_generation_mode() == BoxGenerationMode::None || child_style.position() == Position::Absolute
        {
            continue;
        }
        let placement = if is_row_lanes {
            ctx.name_resolver
                .resolve_row_names(&child_style.grid_row())
                .into_origin_zero(explicit_grid_count)
        } else {
            ctx.name_resolver
                .resolve_column_names(&child_style.grid_column())
                .into_origin_zero(explicit_grid_count)
        };
        if placement.is_definite() {
            any_definite = true;
            let lines = placement.resolve_definite_grid_lines();
            let start = lines.start.0;
            let end = lines.end.0.max(start + 1);
            min_oz = min_oz.min(start);
            max_oz = max_oz.max(end);
            specs.push(LanesChildSpec {
                node: child_id,
                source_order: idx as u16,
                definite_oz: Some((start, end)),
                span: (end - start) as u16,
            });
        } else {
            let span = placement.indefinite_span().max(1);
            max_auto_span = max_auto_span.max(span);
            specs.push(LanesChildSpec {
                node: child_id,
                source_order: idx as u16,
                definite_oz: None,
                span,
            });
        }
    }

    // 无显式网格轨道且无定轨子项时交由既有路径处理（保持 0-track 既有通过案）。
    if explicit_grid_count == 0 && !any_definite {
        return None;
    }

    let neg_implicit = (-min_oz).max(0) as u16;
    let mut pos_implicit = (max_oz - explicit_grid_count as i16).max(0) as u16;
    let current_total = neg_implicit + explicit_grid_count + pos_implicit;
    if current_total < max_auto_span {
        pos_implicit += max_auto_span - current_total;
    }
    let grid_track_counts = TrackCounts::from_raw(neg_implicit, explicit_grid_count, pos_implicit);
    let n_tracks = grid_track_counts.len().max(1);

    // 3. 初始化网格轴轨道与占位正交轴轨道，并按 CSS Grid 3 §3.2 虚拟项贡献定寸网格轴
    let mut grid_tracks = GridTrackVec::new();
    let intrinsic_grid = if is_row_lanes {
        ctx.intrinsic_contribution.height
    } else {
        ctx.intrinsic_contribution.width
    };
    initialize_grid_tracks(
        &mut grid_tracks,
        grid_track_counts,
        &style,
        grid_abs_axis,
        intrinsic_grid,
        |_| true,
    );
    drop(style);

    let dummy_counts = TrackCounts::from_raw(0, 1, 0);
    let dummy_tracks = [
        GridTrack::gutter(crate::style::LengthPercentage::length(0.0)),
        GridTrack::new(
            crate::style::MinTrackSizingFunction::AUTO,
            crate::style::MaxTrackSizingFunction::AUTO,
        ),
        GridTrack::gutter(crate::style::LengthPercentage::length(0.0)),
    ]
    .into_iter()
    .collect();

    // CSS Grid 3 §6：网格轴默认 stretch，堆叠轴 normal 等效 start。
    let grid_axis_align_items = if is_row_lanes {
        ctx.align_items.unwrap_or(AlignItems::STRETCH)
    } else {
        ctx.justify_items.unwrap_or(AlignItems::STRETCH)
    };
    let stack_axis_align_items = if is_row_lanes {
        ctx.justify_items.unwrap_or(AlignItems::START)
    } else {
        ctx.align_items.unwrap_or(AlignItems::START)
    };
    let (item_align_for_sizing, item_justify_for_sizing) = if is_row_lanes {
        (grid_axis_align_items, stack_axis_align_items)
    } else {
        (stack_axis_align_items, grid_axis_align_items)
    };

    // 构造虚拟定寸项列表（定轨项放实位，自动项按跨度放全部可行轨段）。
    let mut sizing_items: Vec<GridItem> = Vec::new();
    let total_virtual_est: usize = specs
        .iter()
        .map(|s| {
            if s.definite_oz.is_some() {
                1
            } else {
                n_tracks.saturating_sub(s.span as usize) + 1
            }
        })
        .sum();
    let full_virtual = total_virtual_est <= 512;

    for spec in &specs {
        let child_style = tree.get_grid_child_style(spec.node);
        let dummy_span = Line {
            start: OriginZeroLine(0),
            end: OriginZeroLine(1),
        };
        if let Some((start, end)) = spec.definite_oz {
            let gspan = Line {
                start: OriginZeroLine(start),
                end: OriginZeroLine(end),
            };
            let (cspan, rspan) = if is_row_lanes {
                (dummy_span, gspan)
            } else {
                (gspan, dummy_span)
            };
            sizing_items.push(GridItem::new_with_placement_style_and_order(
                spec.node,
                cspan,
                rspan,
                child_style,
                item_align_for_sizing,
                item_justify_for_sizing,
                spec.source_order,
            ));
        } else {
            let span = (spec.span as usize).min(n_tracks);
            let max_start = n_tracks - span;
            if full_virtual {
                for t in 0..=max_start {
                    let cs = tree.get_grid_child_style(spec.node);
                    let oz_s = grid_track_counts.track_to_prev_oz_line(t as u16);
                    let oz_e = grid_track_counts.track_to_prev_oz_line((t + span) as u16);
                    let gspan = Line { start: oz_s, end: oz_e };
                    let (cspan, rspan) = if is_row_lanes {
                        (dummy_span, gspan)
                    } else {
                        (gspan, dummy_span)
                    };
                    sizing_items.push(GridItem::new_with_placement_style_and_order(
                        spec.node,
                        cspan,
                        rspan,
                        cs,
                        item_align_for_sizing,
                        item_justify_for_sizing,
                        spec.source_order,
                    ));
                }
            } else {
                // 超大批次退化为首轨代表项，避免 O(items * tracks) 膨胀。
                let oz_s = grid_track_counts.track_to_prev_oz_line(0);
                let oz_e = grid_track_counts.track_to_prev_oz_line(span as u16);
                let gspan = Line { start: oz_s, end: oz_e };
                let (cspan, rspan) = if is_row_lanes {
                    (dummy_span, gspan)
                } else {
                    (gspan, dummy_span)
                };
                sizing_items.push(GridItem::new_with_placement_style_and_order(
                    spec.node,
                    cspan,
                    rspan,
                    child_style,
                    item_align_for_sizing,
                    item_justify_for_sizing,
                    spec.source_order,
                ));
            }
        }
    }

    let (col_counts_s, row_counts_s) = if is_row_lanes {
        (dummy_counts, grid_track_counts)
    } else {
        (grid_track_counts, dummy_counts)
    };
    resolve_item_track_indexes(&mut sizing_items, col_counts_s, row_counts_s);

    let (mut columns_s, mut rows_s) = if is_row_lanes {
        (dummy_tracks, grid_tracks)
    } else {
        (grid_tracks, dummy_tracks)
    };
    determine_if_item_crosses_flexible_or_intrinsic_tracks(&mut sizing_items, &columns_s, &rows_s);

    let mut inner_node_size = ctx.inner_node_size;
    let initial_grid_indefinite = inner_node_size.get(grid_abstract_axis).is_none();

    if is_row_lanes {
        track_sizing_algorithm(
            tree,
            AbstractAxis::Block,
            ctx.min_size.height,
            ctx.max_size.height,
            ctx.align_content,
            ctx.justify_content,
            ctx.available_grid_space,
            inner_node_size,
            &mut rows_s,
            &mut columns_s,
            &mut sizing_items,
            |track: &GridTrack, parent_size: Option<f32>, tree: &Tree| {
                track
                    .max_track_sizing_function
                    .definite_value(parent_size, |val, basis| tree.calc(val, basis))
            },
            false,
            false,
        );
    } else {
        track_sizing_algorithm(
            tree,
            AbstractAxis::Inline,
            ctx.min_size.width,
            ctx.max_size.width,
            ctx.justify_content,
            ctx.align_content,
            ctx.available_grid_space,
            inner_node_size,
            &mut columns_s,
            &mut rows_s,
            &mut sizing_items,
            |track: &GridTrack, parent_size: Option<f32>, tree: &Tree| {
                track
                    .max_track_sizing_function
                    .definite_value(parent_size, |val, basis| tree.calc(val, basis))
            },
            false,
            false,
        );
    }

    let mut grid_tracks = if is_row_lanes { rows_s } else { columns_s };
    let initial_grid_sum: f32 = grid_tracks.iter().map(|t| t.base_size).sum();
    if initial_grid_indefinite {
        if is_row_lanes {
            inner_node_size.height = Some(initial_grid_sum);
        } else {
            inner_node_size.width = Some(initial_grid_sum);
        }
    }

    // 解析容器网格轴内容盒尺寸并重解百分比轨/间隙
    let resolved_style_size = ctx.known_dimensions.or(ctx.preferred_size);
    let grid_border_size = resolved_style_size
        .get(grid_abstract_axis)
        .unwrap_or_else(|| {
            initial_grid_sum
                + if is_row_lanes {
                    ctx.content_box_inset.vertical_axis_sum()
                } else {
                    ctx.content_box_inset.horizontal_axis_sum()
                }
        })
        .maybe_clamp(
            ctx.min_size.get(grid_abstract_axis),
            ctx.max_size.get(grid_abstract_axis),
        )
        .max(ctx.padding_border_size.get(grid_abstract_axis));
    let grid_content_size = f32_max(
        0.0,
        grid_border_size
            - if is_row_lanes {
                ctx.content_box_inset.vertical_axis_sum()
            } else {
                ctx.content_box_inset.horizontal_axis_sum()
            },
    );

    if !ctx.available_grid_space.get(grid_abstract_axis).is_definite() || initial_grid_indefinite {
        for track in &mut grid_tracks {
            if ctx.available_grid_space.get(grid_abstract_axis).is_definite() && track.kind != GridTrackKind::Gutter {
                continue;
            }
            let min = track
                .min_track_sizing_function
                .resolved_percentage_size(grid_content_size, |val, basis| tree.calc(val, basis));
            let max = track
                .max_track_sizing_function
                .resolved_percentage_size(grid_content_size, |val, basis| tree.calc(val, basis));
            track.base_size = track.base_size.maybe_clamp(min, max);
        }
    }

    // 预计算逻辑轨道的尺寸（不考虑 RTL 物理翻转）供摆放阶段测量使用
    let logical_track_sizes: Vec<f32> = (0..n_tracks).map(|i| grid_tracks[2 * i + 1].base_size).collect();
    let logical_gutter_sizes: Vec<f32> = (0..n_tracks.saturating_sub(1))
        .map(|i| grid_tracks[2 * i + 2].base_size)
        .collect();

    let span_grid_size = |start: usize, span: usize| -> f32 {
        let mut sum = 0.0f32;
        for i in start..(start + span).min(n_tracks) {
            sum += logical_track_sizes[i];
            if i + 1 < start + span && i < logical_gutter_sizes.len() {
                sum += logical_gutter_sizes[i];
            }
        }
        sum
    };

    // 4. 堆叠轴摆放与测量（CSS Grid 3 §4）
    let stack_gap_ref = inner_node_size.get(stack_abstract_axis).unwrap_or(0.0);
    let stacking_gap = if is_row_lanes {
        raw_gap
            .width
            .resolve_or_zero(Some(stack_gap_ref), |v, b| tree.calc(v, b))
    } else {
        raw_gap
            .height
            .resolve_or_zero(Some(stack_gap_ref), |v, b| tree.calc(v, b))
    };

    let tolerance_px = match tolerance_spec {
        GridLanesTolerance::Px(v) => v.max(0.0),
        GridLanesTolerance::Percent(p) => (p * grid_content_size).max(0.0),
        GridLanesTolerance::Infinite => f32::INFINITY,
    };

    let container_inline_width_for_margin = if is_row_lanes {
        inner_node_size.width.unwrap_or(0.0)
    } else {
        grid_content_size
    };

    let mut running_pos = vec![0.0f32; n_tracks];
    let mut occupied: Vec<Vec<(f32, f32)>> = vec![Vec::new(); n_tracks];
    let mut placed: Vec<PlacedLanesItem> = Vec::with_capacity(specs.len());
    let mut auto_cursor: usize = 0;
    let mut max_stack_end: f32 = 0.0;

    for spec in &specs {
        let span = (spec.span as usize).min(n_tracks).max(1);

        let (chosen_start, chosen_pos, chosen_outer_size) = if let Some((oz_s, _oz_e)) = spec.definite_oz {
            let t = grid_track_counts.oz_line_to_next_track(OriginZeroLine(oz_s)).max(0) as usize;
            let t = t.min(n_tracks.saturating_sub(span));
            let gsize = span_grid_size(t, span);
            let outer_sz = measure_item_stacking_outer_size(
                tree,
                spec.node,
                gsize,
                container_inline_width_for_margin,
                is_row_lanes,
                grid_axis_align_items,
            );
            let normal_pos = running_pos[t..t + span].iter().copied().fold(0.0f32, f32_max);
            let pos = if dense {
                find_dense_opening(&occupied, t, span, outer_sz, stacking_gap, normal_pos).unwrap_or(normal_pos)
            } else {
                normal_pos
            };
            (t, pos, outer_sz)
        } else {
            let max_start = n_tracks - span;
            let mut min_pos = f32::INFINITY;
            let mut cands: Vec<f32> = Vec::with_capacity(max_start + 1);
            for t in 0..=max_start {
                let p = running_pos[t..t + span].iter().copied().fold(0.0f32, f32_max);
                if p < min_pos {
                    min_pos = p;
                }
                cands.push(p);
            }

            // 若开启 dense，优先尝试在更早的空洞中插入（轨道序优先，取最早 y）
            let mut dense_hit: Option<(usize, f32, f32)> = None;
            if dense {
                for (t, &candidate_pos) in cands.iter().enumerate().take(max_start + 1) {
                    if !has_any_opening(&occupied, t, span, min_pos) {
                        continue;
                    }
                    let gsize = span_grid_size(t, span);
                    let outer_sz = measure_item_stacking_outer_size(
                        tree,
                        spec.node,
                        gsize,
                        container_inline_width_for_margin,
                        is_row_lanes,
                        grid_axis_align_items,
                    );
                    if let Some(y) = find_dense_opening(&occupied, t, span, outer_sz, stacking_gap, candidate_pos) {
                        let better = match dense_hit {
                            None => true,
                            Some((_, best_y, _)) => y + 1e-3 < best_y,
                        };
                        if better {
                            dense_hit = Some((t, y, outer_sz));
                        }
                    }
                }
            }

            if let Some((t, pos, outer_sz)) = dense_hit {
                (t, pos, outer_sz)
            } else {
                let threshold = if tolerance_px.is_infinite() {
                    f32::INFINITY
                } else {
                    min_pos + tolerance_px + 1e-3
                };
                let t = pick_eligible_track(&cands, threshold, auto_cursor);
                // 更新自动放置游标（https://drafts.csswg.org/css-grid-3/#grid-lanes-placement）；
                // track-reverse 只改变逻辑轨道到物理位置的映射，不改变自动放置流向。
                auto_cursor = (t + span) % n_tracks;
                let gsize = span_grid_size(t, span);
                let outer_sz = measure_item_stacking_outer_size(
                    tree,
                    spec.node,
                    gsize,
                    container_inline_width_for_margin,
                    is_row_lanes,
                    grid_axis_align_items,
                );
                (t, cands[t], outer_sz)
            }
        };

        let item_end = chosen_pos + chosen_outer_size;
        if item_end > max_stack_end {
            max_stack_end = item_end;
        }
        let next_cursor = item_end + stacking_gap;
        for i in chosen_start..(chosen_start + span) {
            if next_cursor > running_pos[i] {
                running_pos[i] = next_cursor;
            }
            if dense {
                let slot = &mut occupied[i];
                slot.push((chosen_pos, item_end));
                slot.sort_by(|a, b| a.0.total_cmp(&b.0));
            }
        }
        placed.push(PlacedLanesItem {
            node: spec.node,
            source_order: spec.source_order,
            track_start: chosen_start,
            span,
            stack_pos: chosen_pos,
            stack_outer_size: chosen_outer_size,
        });
    }

    // 5. 计算容器最终尺寸（ComputeSize 模式在此直接返回）
    let stack_inset_sum = if is_row_lanes {
        ctx.content_box_inset.horizontal_axis_sum()
    } else {
        ctx.content_box_inset.vertical_axis_sum()
    };
    let stack_border_size = resolved_style_size
        .get(stack_abstract_axis)
        .unwrap_or(max_stack_end + stack_inset_sum)
        .maybe_clamp(
            ctx.min_size.get(stack_abstract_axis),
            ctx.max_size.get(stack_abstract_axis),
        )
        .max(ctx.padding_border_size.get(stack_abstract_axis));
    let stack_content_size = f32_max(0.0, stack_border_size - stack_inset_sum);

    let container_border_box = if is_row_lanes {
        Size {
            width: stack_border_size,
            height: grid_border_size,
        }
    } else {
        Size {
            width: grid_border_size,
            height: stack_border_size,
        }
    };

    if ctx.run_mode == RunMode::ComputeSize {
        let out = if ctx.grid_space_transpose {
            Size {
                width: container_border_box.height,
                height: container_border_box.width,
            }
        } else {
            container_border_box
        };
        return Some(LayoutOutput::from_outer_size(out));
    }

    #[cfg(feature = "detailed_layout_info")]
    let detailed_grid_tracks =
        DetailedGridTracksInfo::from_grid_tracks_and_track_count(grid_track_counts, grid_tracks.clone());

    // 6. 网格轴轨道对齐（RTL 列与 track-reverse 在 align_tracks 前反转非间隙轨道）
    let rtl_cols = !is_row_lanes && ctx.direction.is_rtl();
    let reverse_tracks = rtl_cols ^ track_reverse;
    if reverse_tracks {
        reverse_non_gutter_tracks_lanes(&mut grid_tracks);
    }
    let (grid_padding, grid_border, mut grid_align_content) = if is_row_lanes {
        (
            Line {
                start: ctx.padding.top,
                end: ctx.padding.bottom,
            },
            Line {
                start: ctx.border.top,
                end: ctx.border.bottom,
            },
            ctx.align_content,
        )
    } else {
        (
            Line {
                start: ctx.padding.left,
                end: ctx.padding.right,
            },
            Line {
                start: ctx.border.left,
                end: ctx.border.right,
            },
            ctx.justify_content,
        )
    };
    // CSS Grid Lanes track-reverse：仅翻转 flow-relative 对齐（flow-start/end），
    // 默认 normal/stretch 仍按容器书写方向起缘排布。
    if track_reverse {
        grid_align_content.keyword = match grid_align_content.keyword {
            AlignContentKeyword::FlexStart => AlignContentKeyword::FlexEnd,
            AlignContentKeyword::FlexEnd => AlignContentKeyword::FlexStart,
            other => other,
        };
    }
    align_tracks(
        grid_content_size,
        grid_padding,
        grid_border,
        &mut grid_tracks,
        grid_align_content,
        rtl_cols,
    );

    // 堆叠轴内容对齐偏移（align-content / justify-content）
    let stack_align_content = if is_row_lanes {
        ctx.justify_content
    } else {
        ctx.align_content
    };
    let stack_free_space = stack_content_size - max_stack_end;
    let stack_align_resolved = apply_alignment_fallback(stack_free_space, 1, stack_align_content);
    let stack_align_offset = compute_alignment_offset(stack_free_space, 1, 0.0, stack_align_resolved, false, true);
    let stack_origin = if is_row_lanes {
        ctx.padding.left + ctx.border.left
    } else {
        ctx.padding.top + ctx.border.top
    };
    let stack_total_extent = f32_max(stack_content_size, max_stack_end);

    // 7. 最终摆放每个入流子项（含堆叠轴 align-items / justify-items 剩余空间分配）
    let container_alignment_styles = InBothAbsAxis {
        horizontal: if is_row_lanes {
            Some(stack_axis_align_items)
        } else {
            Some(grid_axis_align_items)
        },
        vertical: if is_row_lanes {
            Some(grid_axis_align_items)
        } else {
            Some(stack_axis_align_items)
        },
    };

    #[cfg(feature = "content_size")]
    let mut item_content_size_contribution = Size::ZERO;

    for i in 0..placed.len() {
        let item = &placed[i];
        let (phys_start, phys_end) = if reverse_tracks {
            (n_tracks - (item.track_start + item.span), n_tracks - item.track_start)
        } else {
            (item.track_start, item.track_start + item.span)
        };
        let track_start_offset = grid_tracks[2 * phys_start + 1].offset;
        let last_track = &grid_tracks[2 * (phys_end - 1) + 1];
        let track_end_offset = last_track.offset + last_track.base_size;

        // 计算该项在堆叠轴上可伸展/对齐的终点：本轨道组中下一个重叠项的前缘，或容器堆叠内容终点。
        let item_self_stack_align = {
            let cs = tree.get_grid_child_style(item.node);
            if is_row_lanes {
                cs.justify_self().unwrap_or(stack_axis_align_items)
            } else {
                cs.align_self().unwrap_or(stack_axis_align_items)
            }
        };
        let stack_area_end = if item_self_stack_align == AlignSelf::START {
            item.stack_pos + item.stack_outer_size
        } else {
            let mut next_bound = stack_total_extent;
            let t0 = item.track_start;
            let t1 = item.track_start + item.span;
            for other in &placed {
                let o0 = other.track_start;
                let o1 = other.track_start + other.span;
                if o0 < t1
                    && t0 < o1
                    && other.stack_pos >= item.stack_pos + item.stack_outer_size - 1e-3
                    && other.node != item.node
                {
                    let candidate = (other.stack_pos - stacking_gap).max(item.stack_pos + item.stack_outer_size);
                    if candidate < next_bound {
                        next_bound = candidate;
                    }
                }
            }
            next_bound.max(item.stack_pos + item.stack_outer_size)
        };

        let (s_start, s_end) = if fill_reverse {
            let flipped_start = stack_total_extent - stack_area_end;
            let flipped_end = stack_total_extent - item.stack_pos;
            (stack_origin + flipped_start, stack_origin + flipped_end)
        } else {
            (
                stack_origin + stack_align_offset + item.stack_pos,
                stack_origin + stack_align_offset + stack_area_end,
            )
        };

        let grid_area = if is_row_lanes {
            Rect {
                left: s_start,
                right: s_end,
                top: track_start_offset,
                bottom: track_end_offset,
            }
        } else {
            Rect {
                left: track_start_offset,
                right: track_end_offset,
                top: s_start,
                bottom: s_end,
            }
        };

        #[cfg_attr(not(feature = "content_size"), allow(unused_variables))]
        let (content_contrib, _, _) = align_and_position_item(
            tree,
            item.node,
            item.source_order as u32,
            grid_area,
            container_alignment_styles,
            0.0,
            0.0,
            ctx.direction,
            ctx.grid_vertical_wm,
        );
        #[cfg(feature = "content_size")]
        {
            item_content_size_contribution = item_content_size_contribution.f32_max(content_contrib);
        }
    }

    // 8. 定位隐藏与绝对定位子元素
    let mut order = placed.len() as u32;
    for index in 0..tree.child_count(node) {
        let child = tree.get_child_id(node, index);
        let child_style = tree.get_grid_child_style(child);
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
            continue;
        }
        if child_style.position() == Position::Absolute {
            let grid_area = resolve_abspos_lanes_area(
                &child_style,
                ctx.name_resolver,
                &grid_tracks,
                grid_track_counts,
                is_row_lanes,
                ctx.direction,
                ctx.border,
                ctx.scrollbar_gutter,
                container_border_box,
            );
            drop(child_style);
            #[cfg_attr(not(feature = "content_size"), allow(unused_variables))]
            let (content_contrib, _, _) = align_and_position_item(
                tree,
                child,
                order,
                grid_area,
                container_alignment_styles,
                0.0,
                0.0,
                ctx.direction,
                ctx.grid_vertical_wm,
            );
            #[cfg(feature = "content_size")]
            {
                item_content_size_contribution = item_content_size_contribution.f32_max(content_contrib);
            }
            order += 1;
        }
    }

    #[cfg(feature = "detailed_layout_info")]
    {
        let empty_tracks = DetailedGridTracksInfo {
            negative_implicit_tracks: 0,
            explicit_tracks: 0,
            positive_implicit_tracks: 0,
            gutters: Vec::new(),
            sizes: Vec::new(),
        };
        let (rows, columns) = if is_row_lanes {
            (detailed_grid_tracks, empty_tracks)
        } else {
            (empty_tracks, detailed_grid_tracks)
        };
        tree.set_detailed_grid_info(
            node,
            DetailedGridInfo {
                rows,
                columns,
                items: Vec::new(),
            },
        );
    }

    let output_border_box = if ctx.grid_space_transpose {
        Size {
            width: container_border_box.height,
            height: container_border_box.width,
        }
    } else {
        container_border_box
    };
    #[cfg(feature = "content_size")]
    let output_content_size = if ctx.grid_space_transpose {
        Size {
            width: item_content_size_contribution.height,
            height: item_content_size_contribution.width,
        }
    } else {
        item_content_size_contribution
    };
    #[cfg(not(feature = "content_size"))]
    let output_content_size = Size::ZERO;
    Some(LayoutOutput::from_sizes_and_baselines(
        output_border_box,
        output_content_size,
        Point::NONE,
    ))
}

/// 在容差阈值 `threshold` 内按游标起点选取首个合格轨道。
fn pick_eligible_track(cands: &[f32], threshold: f32, cursor: usize) -> usize {
    let len = cands.len();
    if len <= 1 {
        return 0;
    }
    let start = cursor.min(len - 1);
    for (t, &p) in cands.iter().enumerate().skip(start) {
        if p <= threshold {
            return t;
        }
    }
    for (t, &p) in cands.iter().enumerate().take(start) {
        if p <= threshold {
            return t;
        }
    }
    0
}

/// 粗查某轨道跨度在 `limit` 之前是否存在任何未占空隙。
fn has_any_opening(occupied: &[Vec<(f32, f32)>], start: usize, span: usize, limit: f32) -> bool {
    for track_occ in &occupied[start..(start + span)] {
        if track_occ.is_empty() {
            continue;
        }
        if track_occ[0].0 > 1e-3 && track_occ[0].0 < limit {
            return true;
        }
        for pair in track_occ.windows(2) {
            if pair[1].0 - pair[0].1 > 1e-3 && pair[0].1 < limit {
                return true;
            }
        }
    }
    false
}

/// 在 `occupied[start..start+span]` 中查找早于 `normal_pos` 且可完整容纳 `item_size`（含两侧 `gap`）的最早空洞起点。
fn find_dense_opening(
    occupied: &[Vec<(f32, f32)>],
    start: usize,
    span: usize,
    item_size: f32,
    gap: f32,
    normal_pos: f32,
) -> Option<f32> {
    let mut candidates: Vec<f32> = Vec::new();
    candidates.push(0.0);
    for track_occ in &occupied[start..(start + span)] {
        for &(_, end) in track_occ {
            let y = end + gap;
            if y < normal_pos - 1e-3 {
                candidates.push(y);
            }
        }
    }
    candidates.sort_by(|a, b| a.total_cmp(b));
    candidates.dedup_by(|a, b| (*a - *b).abs() < 1e-3);

    for y in candidates {
        if y + 1e-3 >= normal_pos {
            break;
        }
        let y_end = y + item_size;
        let mut fits = true;
        'tracks: for track_occ in &occupied[start..(start + span)] {
            for &(o_start, o_end) in track_occ {
                // 检查区间 [y, y_end] 与 [o_start, o_end] 之间是否至少保留 gap 间距
                let clear_before = y_end + gap <= o_start + 1e-3;
                let clear_after = o_end + gap <= y + 1e-3;
                if !clear_before && !clear_after {
                    fits = false;
                    break 'tracks;
                }
            }
        }
        if fits {
            return Some(y);
        }
    }
    None
}

/// 测量单个子项在指定网格轴跨度下的堆叠轴外盒尺寸（含堆叠轴 margin）。
fn measure_item_stacking_outer_size<Tree: LayoutGridContainer>(
    tree: &mut Tree,
    child: NodeId,
    grid_span_size: f32,
    container_inline_width: f32,
    is_row_lanes: bool,
    grid_axis_align_items: AlignItems,
) -> f32 {
    let style = tree.get_grid_child_style(child);
    let calc = |val, basis| tree.calc(val, basis);

    let margin_ref = if is_row_lanes {
        container_inline_width
    } else {
        grid_span_size
    };
    let margin = style.margin().map(|m| m.resolve_to_option(margin_ref, calc));
    let padding = style.padding().resolve_or_zero(Some(margin_ref), calc);
    let border = style.border().resolve_or_zero(Some(margin_ref), calc);
    let box_sizing_adj = if style.box_sizing() == BoxSizing::ContentBox {
        (padding + border).sum_axes()
    } else {
        Size::ZERO
    };

    let parent_size = if is_row_lanes {
        Size {
            width: None,
            height: Some(grid_span_size),
        }
    } else {
        Size {
            width: Some(grid_span_size),
            height: None,
        }
    };

    let mut inherent = style.size().maybe_resolve(parent_size, calc).maybe_add(box_sizing_adj);
    let min_size = style
        .min_size()
        .maybe_resolve(parent_size, calc)
        .maybe_add(box_sizing_adj);
    let max_size = style
        .max_size()
        .maybe_resolve(parent_size, calc)
        .maybe_add(box_sizing_adj);
    let aspect_ratio = style.aspect_ratio();

    let grid_self_align = if is_row_lanes {
        style.align_self().unwrap_or(grid_axis_align_items)
    } else {
        style.justify_self().unwrap_or(grid_axis_align_items)
    };

    if is_row_lanes {
        if inherent.height.is_none()
            && grid_self_align == AlignSelf::STRETCH
            && margin.top.is_some()
            && margin.bottom.is_some()
        {
            let m_sum = margin.top.unwrap_or(0.0) + margin.bottom.unwrap_or(0.0);
            inherent.height = Some(f32_max(grid_span_size - m_sum, 0.0));
        }
    } else if inherent.width.is_none()
        && grid_self_align == AlignSelf::STRETCH
        && margin.left.is_some()
        && margin.right.is_some()
    {
        let m_sum = margin.left.unwrap_or(0.0) + margin.right.unwrap_or(0.0);
        inherent.width = Some(f32_max(grid_span_size - m_sum, 0.0));
    }

    let known = inherent
        .maybe_apply_aspect_ratio(aspect_ratio)
        .maybe_clamp(min_size, max_size);
    let avail = if is_row_lanes {
        let m_sum = margin.top.unwrap_or(0.0) + margin.bottom.unwrap_or(0.0);
        Size {
            width: AvailableSpace::MaxContent,
            height: AvailableSpace::Definite(f32_max(grid_span_size - m_sum, 0.0)),
        }
    } else {
        let m_sum = margin.left.unwrap_or(0.0) + margin.right.unwrap_or(0.0);
        Size {
            width: AvailableSpace::Definite(f32_max(grid_span_size - m_sum, 0.0)),
            height: AvailableSpace::MaxContent,
        }
    };
    drop(style);

    let measured =
        tree.measure_child_size_both(child, known, parent_size, avail, SizingMode::InherentSize, Line::FALSE);
    let clamped = measured.maybe_clamp(min_size, max_size);
    if is_row_lanes {
        clamped.width + margin.left.unwrap_or(0.0) + margin.right.unwrap_or(0.0)
    } else {
        clamped.height + margin.top.unwrap_or(0.0) + margin.bottom.unwrap_or(0.0)
    }
}

/// 反转非间隙轨道及内部间隙序（供 RTL 列对齐使用）。
fn reverse_non_gutter_tracks_lanes(tracks: &mut [GridTrack]) {
    let n_tracks = tracks.len() / 2;
    for i in 0..(n_tracks / 2) {
        tracks.swap(2 * i + 1, 2 * (n_tracks - 1 - i) + 1);
    }
    let n_inner_gutters = n_tracks.saturating_sub(1);
    for i in 0..(n_inner_gutters / 2) {
        tracks.swap(2 * i + 2, 2 * (n_inner_gutters - 1 - i) + 2);
    }
}

/// 解析 grid-lanes 容器内绝对定位子元素的包含块矩形。
#[allow(clippy::too_many_arguments)]
fn resolve_abspos_lanes_area<S: crate::CheapCloneStr>(
    child_style: &impl GridItemStyle<CustomIdent = S>,
    name_resolver: &NamedLineResolver<S>,
    grid_tracks: &[GridTrack],
    grid_track_counts: TrackCounts,
    is_row_lanes: bool,
    direction: Direction,
    border: Rect<f32>,
    scrollbar_gutter: Point<f32>,
    container_border_box: Size<f32>,
) -> Rect<f32> {
    let mut area = Rect {
        top: border.top,
        bottom: container_border_box.height - border.bottom - scrollbar_gutter.y,
        left: if direction.is_rtl() {
            border.left + scrollbar_gutter.x
        } else {
            border.left
        },
        right: if direction.is_rtl() {
            container_border_box.width - border.right
        } else {
            container_border_box.width - border.right - scrollbar_gutter.x
        },
    };
    if is_row_lanes {
        let maybe_rows = name_resolver
            .resolve_row_names(&child_style.grid_row())
            .into_origin_zero(grid_track_counts.explicit)
            .resolve_absolutely_positioned_grid_tracks()
            .map(|l| l.and_then(|oz| oz.try_into_track_vec_index(grid_track_counts)));
        if let Some(idx) = maybe_rows.start {
            area.top = grid_tracks[idx].offset;
        }
        if let Some(idx) = maybe_rows.end {
            area.bottom = grid_tracks[idx].offset;
        }
    } else {
        let maybe_cols = name_resolver
            .resolve_column_names(&child_style.grid_column())
            .into_origin_zero(grid_track_counts.explicit)
            .resolve_absolutely_positioned_grid_tracks()
            .map(|l| {
                l.map(|line| {
                    if direction.is_rtl() {
                        OriginZeroLine(grid_track_counts.explicit as i16 - line.0)
                    } else {
                        line
                    }
                })
                .and_then(|oz| oz.try_into_track_vec_index(grid_track_counts))
            });
        let maybe_cols = if direction.is_rtl() {
            Line {
                start: maybe_cols.end,
                end: maybe_cols.start,
            }
        } else {
            maybe_cols
        };
        if let Some(idx) = maybe_cols.start {
            area.left = grid_tracks[idx].offset;
        }
        if let Some(idx) = maybe_cols.end {
            area.right = grid_tracks[idx].offset;
        }
    }
    area
}
