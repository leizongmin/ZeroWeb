//! 标签 loading 指示器。
//!
//! Chrome 风格梯形标签形状函数（push_inactive_tab_fill / push_active_tab_fill）
//! 已随垂直标签侧栏改造移除（蓝图 v1 S2）：侧栏行改为圆角矩形卡片，走
//! `app_render_geometry::push_rounded_rect_fill`。

use zero_render_foundation::color::Color;
use zero_render_foundation::primitive::FillPrimitive;

/// 标签 loading 旋转环（`angle` 为弧度）。
pub fn push_loading_spinner(fills: &mut Vec<FillPrimitive>, cx: f32, cy: f32, size: f32, angle: f32, color: Color) {
    let stroke = (1.4 * size / 16.0).max(1.0);
    let radius = size * 0.38;
    let span = std::f32::consts::TAU * 0.72;
    let steps = 28;
    for i in 0..steps {
        let t0 = i as f32 / steps as f32;
        let t1 = (i + 1) as f32 / steps as f32;
        let a0 = angle + span * t0;
        let a1 = angle + span * t1;
        push_stroke_segment(
            fills,
            cx + radius * a0.cos(),
            cy + radius * a0.sin(),
            cx + radius * a1.cos(),
            cy + radius * a1.sin(),
            stroke,
            color,
        );
    }
}

fn push_stroke_segment(
    fills: &mut Vec<FillPrimitive>,
    x0: f32,
    y0: f32,
    x1: f32,
    y1: f32,
    thickness: f32,
    color: Color,
) {
    let dx = x1 - x0;
    let dy = y1 - y0;
    let len = (dx * dx + dy * dy).sqrt();
    if len < f32::EPSILON {
        return;
    }
    let nx = -dy / len * thickness * 0.5;
    let ny = dx / len * thickness * 0.5;
    let ax = x0 + nx;
    let ay = y0 + ny;
    let bx = x1 + nx;
    let by = y1 + ny;
    let cxp = x1 - nx;
    let cyp = y1 - ny;
    let dxp = x0 - nx;
    let dyp = y0 - ny;

    let min_y = ay.min(by).min(cyp).min(dyp).floor() as i32;
    let max_y = ay.max(by).max(cyp).max(dyp).ceil() as i32;

    for row in min_y..=max_y {
        let yf = row as f32 + 0.5;
        let mut xs = Vec::new();
        for (x1e, y1e, x2e, y2e) in [
            (ax, ay, bx, by),
            (bx, by, cxp, cyp),
            (cxp, cyp, dxp, dyp),
            (dxp, dyp, ax, ay),
        ] {
            if let Some(x) = edge_x_at_y(x1e, y1e, x2e, y2e, yf) {
                xs.push(x);
            }
        }
        if xs.len() < 2 {
            continue;
        }
        xs.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
        let x_start = xs[0];
        let x_end = xs[xs.len() - 1];
        if x_end > x_start {
            fills.push(rect_fill(x_start, row as f32, x_end - x_start, 1.0, color));
        }
    }
}

fn edge_x_at_y(x0: f32, y0: f32, x1: f32, y1: f32, y: f32) -> Option<f32> {
    if (y0 - y).abs() < 0.001 {
        return Some(x0);
    }
    if (y1 - y).abs() < 0.001 {
        return Some(x1);
    }
    if (y0 - y) * (y1 - y) > 0.0 {
        return None;
    }
    if (y1 - y0).abs() < f32::EPSILON {
        return None;
    }
    Some(x0 + (y - y0) * (x1 - x0) / (y1 - y0))
}

fn rect_fill(x: f32, y: f32, w: f32, h: f32, color: Color) -> FillPrimitive {
    FillPrimitive {
        rect: zero_render_foundation::geometry::Rect::new(x, y, w, h),
        color,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use zero_render_foundation::color::Color;

    fn test_color() -> Color {
        Color {
            r: 255,
            g: 0,
            b: 0,
            a: 255,
        }
    }

    #[test]
    fn loading_spinner_stays_within_requested_box() {
        let mut fills = Vec::new();
        let size = 16.0;
        push_loading_spinner(&mut fills, 100.0, 100.0, size, 1.0, test_color());
        assert!(
            fills
                .iter()
                .all(|f| f.rect.origin.x + f.rect.size.width <= 100.0 + size * 0.5 + 2.0
                    && f.rect.origin.x >= 100.0 - size * 0.5 - 2.0
                    && f.rect.origin.y + f.rect.size.height <= 100.0 + size * 0.5 + 2.0
                    && f.rect.origin.y >= 100.0 - size * 0.5 - 2.0),
            "spinner fills must stay within the requested box"
        );
        assert!(!fills.is_empty(), "spinner must produce fills");
    }
}
