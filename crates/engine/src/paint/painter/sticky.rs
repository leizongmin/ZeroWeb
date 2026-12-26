//! CSS Position 3 `position: sticky` 粘性偏移计算（Pre-Paint Pass）。
//!
//! 规范：<https://www.w3.org/TR/css-position-3/#sticky-pos>
//!
//! 设计不变式：
//! - 仅当布局树包含至少一个 `is_sticky` 盒时触发（[`has_sticky_box`] 快速短路，无
//!   `position: sticky` 的页面零克隆、零开销）。
//! - 按 DOM / LayoutBox 树自顶向下追踪最近滚动容器的视觉滚动视口（scrollport）与
//!   粘性包含块（containing block），结合 `scroll_offsets` / `viewport_scroll` 计算
//!   各 sticky 盒在 `top`/`bottom`/`left`/`right` 约束下的偏移 `(dx, dy)`，直接叠加到
//!   克隆后的 `LayoutBox.x/.y` 上，使 `paint_node`、overflow 裁剪与
//!   `collect_positioned_descendants` 自动共享一致的最终几何。

use std::collections::HashMap;

use zero_css_parser::values::{CalcContext, DisplayValue, LengthValue, eval_calc_with_context};
use zero_dom::NodeId;
use zero_layout_engine::{LayoutBox, OverflowClip};
use zero_style_system::{ComputedStyle, DirectionValue};

use super::{child_content_origin, scroll_paint_delta, scrollable_overflow_extent};

/// 检查布局树中是否存在任意 `position: sticky` 盒（无则零开销跳过）。
pub(crate) fn has_sticky_box(box_node: &LayoutBox) -> bool {
    box_node.is_sticky || box_node.children.iter().any(has_sticky_box)
}

#[derive(Clone, Copy)]
struct ScrollPort {
    /// 视觉坐标系下滚动视口（padding-box 或初始视口）的左上角与宽高。
    left: f32,
    top: f32,
    width: f32,
    height: f32,
}

#[derive(Clone, Copy)]
struct StickyContainingBlock {
    /// 视觉坐标系下粘性包含块的约束矩形（内容盒；若包含块即滚动容器则扩展至可滚动溢出区域）。
    left: f32,
    top: f32,
    right: f32,
    bottom: f32,
}

struct StickyEnv<'a> {
    styles: &'a HashMap<NodeId, ComputedStyle>,
    scroll_offsets: &'a HashMap<NodeId, (f32, f32)>,
    viewport_scroll: Option<(f32, f32)>,
    viewport_scroll_node: Option<NodeId>,
    viewport_w: f32,
    viewport_h: f32,
}

/// 将布局树中所有 `position: sticky` 元素的粘性偏移应用到 `box_node.x` / `box_node.y`。
pub(crate) fn apply_sticky_offsets(
    root: &mut LayoutBox,
    styles: &HashMap<NodeId, ComputedStyle>,
    scroll_offsets: &HashMap<NodeId, (f32, f32)>,
    viewport_scroll: Option<(f32, f32)>,
    viewport_scroll_node: Option<NodeId>,
    viewport_w: f32,
    viewport_h: f32,
) {
    let env = StickyEnv {
        styles,
        scroll_offsets,
        viewport_scroll,
        viewport_scroll_node,
        viewport_w,
        viewport_h,
    };
    let initial_port = ScrollPort {
        left: 0.0,
        top: 0.0,
        width: viewport_w.max(0.0),
        height: viewport_h.max(0.0),
    };
    let initial_cb = StickyContainingBlock {
        left: root.x + root.border_left + root.padding_left,
        top: root.y + root.border_top + root.padding_top,
        right: root.x + root.border_left + root.padding_left + root.content_width.max(viewport_w),
        bottom: root.y + root.border_top + root.padding_top + root.content_height.max(viewport_h),
    };
    walk_sticky(root, 0.0, 0.0, initial_port, initial_cb, &env);
}

fn resolve_sticky_inset(inset: &LengthValue, port_size: f32, font_size_px: f64) -> Option<f32> {
    match inset {
        LengthValue::Auto => None,
        LengthValue::Px(v) if v.is_finite() => Some(*v as f32),
        LengthValue::Percentage(p) if p.is_finite() => Some((*p as f32 / 100.0) * port_size),
        LengthValue::Calc(expr) => {
            let ctx = CalcContext {
                parent_length: Some(port_size as f64),
                font_size: Some(font_size_px),
                ..Default::default()
            };
            eval_calc_with_context(expr, &ctx)
                .filter(|v| v.is_finite())
                .map(|v| v as f32)
        }
        other => {
            let v = zero_style_system::resolve_length(other, font_size_px, None, None) as f32;
            v.is_finite().then_some(v)
        }
    }
}

/// CSS Position 3 §3.3 单轴粘性钳制计算。
///
/// - `pos` / `size`: 盒在视觉坐标系下的自然位置与边框盒尺寸。
/// - `port_start` / `port_end`: 最近滚动容器滚动视口在该轴上的起止边。
/// - `cb_start` / `cb_end`: 粘性包含块在该轴上的起止边。
/// - `inset_start` / `inset_end`: `top`/`bottom` 或 `left`/`right` 已解析值。
/// - `prefer_end_when_overconstrained`: 当 `inset_start` 与 `inset_end` 同时存在且
///   视口约束区间小于盒尺寸时，是否优先 `end` 侧（RTL 水平轴优先 `right`，其余优先 `top`/`left`）。
#[allow(clippy::too_many_arguments)]
pub(crate) fn compute_sticky_axis_offset(
    pos: f32,
    size: f32,
    port_start: f32,
    port_end: f32,
    cb_start: f32,
    cb_end: f32,
    inset_start: Option<f32>,
    inset_end: Option<f32>,
    prefer_end_when_overconstrained: bool,
) -> f32 {
    if inset_start.is_none() && inset_end.is_none() {
        return 0.0;
    }
    let cb_min = cb_start;
    let cb_max = cb_end - size;

    let shifted = match (inset_start, inset_end) {
        (Some(s), None) => {
            let view_min = port_start + s;
            if pos < view_min {
                pos.max(view_min.min(cb_max))
            } else {
                pos
            }
        }
        (None, Some(e)) => {
            let view_max = port_end - e - size;
            if pos > view_max {
                pos.min(view_max.max(cb_min))
            } else {
                pos
            }
        }
        (Some(s), Some(e)) => {
            let view_min = port_start + s;
            let view_max = port_end - e - size;
            if view_min <= view_max {
                if pos < view_min {
                    pos.max(view_min.min(cb_max))
                } else if pos > view_max {
                    pos.min(view_max.max(cb_min))
                } else {
                    pos
                }
            } else if prefer_end_when_overconstrained {
                if pos > view_max {
                    pos.min(view_max.max(cb_min))
                } else {
                    pos
                }
            } else if pos < view_min {
                pos.max(view_min.min(cb_max))
            } else {
                pos
            }
        }
        (None, None) => pos,
    };

    let delta = shifted - pos;
    if delta.is_finite() { delta } else { 0.0 }
}

/// 判定节点是否作为后代 sticky 元素的包含块（跳过 inline、display:contents 与
/// 表格行组/行盒——CSS Position 3 §3.3 中 `thead`/`tbody`/`tfoot`/`tr`/`td`/`th`
/// 的粘性包含块为外层 `table` 盒）。
fn establishes_sticky_cb(style: Option<&ComputedStyle>) -> bool {
    !matches!(
        style.map(|s| &s.display),
        Some(
            DisplayValue::Inline
                | DisplayValue::Contents
                | DisplayValue::TableRowGroup
                | DisplayValue::TableHeaderGroup
                | DisplayValue::TableFooterGroup
                | DisplayValue::TableRow
        )
    )
}

fn walk_sticky(
    box_node: &mut LayoutBox,
    offset_x: f32,
    offset_y: f32,
    scroll_port: ScrollPort,
    cb: StickyContainingBlock,
    env: &StickyEnv<'_>,
) {
    let mut abs_x = offset_x + box_node.x;
    let mut abs_y = offset_y + box_node.y;

    let style = box_node.node_id.and_then(|id| env.styles.get(&id));

    // 1. 若当前盒为 position: sticky，计算并应用粘性偏移
    if box_node.is_sticky
        && let Some(st) = style
    {
        let font_px = zero_style_system::resolve_length(&st.font_size, 16.0, None, None);
        let top = resolve_sticky_inset(&st.top, scroll_port.height, font_px);
        let bottom = resolve_sticky_inset(&st.bottom, scroll_port.height, font_px);
        let left = resolve_sticky_inset(&st.left, scroll_port.width, font_px);
        let right = resolve_sticky_inset(&st.right, scroll_port.width, font_px);
        let is_rtl = matches!(st.direction, DirectionValue::Rtl);

        let dx = compute_sticky_axis_offset(
            abs_x,
            box_node.width,
            scroll_port.left,
            scroll_port.left + scroll_port.width,
            cb.left,
            cb.right,
            left,
            right,
            is_rtl,
        );
        let dy = compute_sticky_axis_offset(
            abs_y,
            box_node.height,
            scroll_port.top,
            scroll_port.top + scroll_port.height,
            cb.top,
            cb.bottom,
            top,
            bottom,
            false,
        );
        box_node.x += dx;
        box_node.y += dy;
        abs_x += dx;
        abs_y += dy;
    }

    if box_node.children.is_empty() {
        return;
    }

    // 2. 计算子节点继承的滚动视口、滚动增量与粘性包含块
    let is_root_scroller =
        env.viewport_scroll.is_some() && box_node.node_id.is_some() && box_node.node_id == env.viewport_scroll_node;
    let is_scroll_container = !is_root_scroller
        && (matches!(box_node.overflow_x, OverflowClip::Hidden | OverflowClip::Scroll)
            || matches!(box_node.overflow_y, OverflowClip::Hidden | OverflowClip::Scroll));

    let root_scroll = if is_root_scroller { env.viewport_scroll } else { None };
    let scroll_entry = box_node
        .node_id
        .and_then(|id| env.scroll_offsets.get(&id))
        .copied()
        .or(root_scroll);
    let (scroll_dx, scroll_dy) = scroll_paint_delta(
        box_node,
        env.styles,
        scroll_entry,
        is_root_scroller,
        env.viewport_w,
        env.viewport_h,
    );

    let child_scroll_port = if box_node.is_fixed {
        // position: fixed 子树脱离视口滚动，其粘性视口为未滚动初始视口（直到内部遇到新滚动容器）。
        ScrollPort {
            left: 0.0,
            top: 0.0,
            width: env.viewport_w.max(0.0),
            height: env.viewport_h.max(0.0),
        }
    } else if is_root_scroller {
        ScrollPort {
            left: 0.0,
            top: 0.0,
            width: env.viewport_w.max(0.0),
            height: env.viewport_h.max(0.0),
        }
    } else if is_scroll_container {
        ScrollPort {
            left: abs_x + box_node.border_left,
            top: abs_y + box_node.border_top,
            width: (box_node.width - box_node.border_left - box_node.border_right).max(0.0),
            height: (box_node.height - box_node.border_top - box_node.border_bottom).max(0.0),
        }
    } else {
        scroll_port
    };

    let (base_cx, base_cy) = child_content_origin(box_node, abs_x, abs_y);
    let child_origin_x = base_cx - scroll_dx;
    let child_origin_y = base_cy - scroll_dy;

    let child_cb = if is_scroll_container || is_root_scroller {
        // CSS Position 3 §3.3：当粘性包含块本身为滚动容器时，其约束范围扩展至可滚动内容区。
        let (min_ox, min_oy, ex_w, ex_h) = scrollable_overflow_extent(box_node, Some(env.styles));
        let neg_x = if min_ox.is_finite() { min_ox.min(0.0) } else { 0.0 };
        let neg_y = if min_oy.is_finite() { min_oy.min(0.0) } else { 0.0 };
        let content_w = box_node.content_width.max(ex_w);
        let content_h = box_node.content_height.max(ex_h);
        StickyContainingBlock {
            left: child_origin_x + neg_x,
            top: child_origin_y + neg_y,
            right: child_origin_x + content_w,
            bottom: child_origin_y + content_h,
        }
    } else if establishes_sticky_cb(style) {
        StickyContainingBlock {
            left: child_origin_x,
            top: child_origin_y,
            right: child_origin_x + box_node.content_width,
            bottom: child_origin_y + box_node.content_height,
        }
    } else {
        cb
    };

    for child in &mut box_node.children {
        if child.is_fixed {
            // fixed 子盒坐标相对初始视口，不受祖先滚动平移影响
            walk_sticky(child, 0.0, 0.0, child_scroll_port, child_cb, env);
        } else {
            walk_sticky(child, child_origin_x, child_origin_y, child_scroll_port, child_cb, env);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sticky_top_clamps_to_scrollport_and_containing_block() {
        // port=[0, 250], sticky size=100, top=25, cb=[100-sy, 400-sy]
        // sy=50 -> pos=150 (not reached)
        assert_eq!(
            compute_sticky_axis_offset(150.0, 100.0, 0.0, 250.0, 50.0, 350.0, Some(25.0), None, false),
            0.0
        );
        // sy=150 -> pos=50 (not reached yet? wait: top=100 -> pos=50 < 100 -> stick to 100, delta=+50)
        assert_eq!(
            compute_sticky_axis_offset(50.0, 100.0, 0.0, 250.0, -50.0, 250.0, Some(100.0), None, false),
            50.0
        );
        // sy=250 -> pos=-50, cb=[-150, 150], cb_max=50 -> clamped to 50, delta=+100
        assert_eq!(
            compute_sticky_axis_offset(-50.0, 100.0, 0.0, 250.0, -150.0, 150.0, Some(100.0), None, false),
            100.0
        );
    }

    #[test]
    fn sticky_bottom_pulls_up_and_stops_at_cb_top() {
        // position-sticky-bottom-002: port=[0,250], size=100, bottom=100 -> view_max=50
        // sy=25: pos=175, cb=[75,375] -> pulled up to cb_top=75 (delta=-100)
        assert_eq!(
            compute_sticky_axis_offset(175.0, 100.0, 0.0, 250.0, 75.0, 375.0, None, Some(100.0), false),
            -100.0
        );
        // sy=100: pos=100, cb=[0,300] -> pulled up to view_max=50 (delta=-50)
        assert_eq!(
            compute_sticky_axis_offset(100.0, 100.0, 0.0, 250.0, 0.0, 300.0, None, Some(100.0), false),
            -50.0
        );
        // sy=200: pos=0, cb=[-100,200] -> already above 50 -> delta=0
        assert_eq!(
            compute_sticky_axis_offset(0.0, 100.0, 0.0, 250.0, -100.0, 200.0, None, Some(100.0), false),
            0.0
        );
    }

    #[test]
    fn sticky_top_and_bottom_both_specified() {
        // position-sticky-top-and-bottom-003: port=[0,250], size=100, top=25, bottom=25
        // view_min=25, view_max=125, cb=[0, 500-sy]
        assert_eq!(
            compute_sticky_axis_offset(150.0, 100.0, 0.0, 250.0, -50.0, 450.0, Some(25.0), Some(25.0), false),
            -25.0
        );
        assert_eq!(
            compute_sticky_axis_offset(50.0, 100.0, 0.0, 250.0, -150.0, 350.0, Some(25.0), Some(25.0), false),
            0.0
        );
        assert_eq!(
            compute_sticky_axis_offset(-50.0, 100.0, 0.0, 250.0, -250.0, 250.0, Some(25.0), Some(25.0), false),
            75.0
        );
    }
}
