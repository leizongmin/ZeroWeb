//! collapse 表格的外框圆角来自 overflow 对后代的圆角裁剪。
//!
//! morning.work 文章表：`border-collapse: collapse; border-radius: 8px;
//! overflow: hidden`。表自身不画边框，外框是格子边框；`overflow: visible`
//! 时 Chrome 也保持直角。旧实现只给 `overflow: clip` 做圆角 fill 改写，且
//! 1px 边框条装不下 8px 半径。
//!
//! CSS Overflow 3 §3 corner clipping.
//! https://www.w3.org/TR/css-overflow-3/#corner-clipping
//! CSS Backgrounds 3 §5.5.
//! https://www.w3.org/TR/css-backgrounds-3/#corner-clipping

use crate::pipeline::RenderPipeline;
use zero_render_foundation::color::Color;
use zero_render_foundation::geometry::Rect;
use zero_render_foundation::primitive::RenderPrimitives;

const BORDER: Color = Color {
    r: 216,
    g: 220,
    b: 224,
    a: 255,
};

fn render(html: &str) -> RenderPrimitives {
    let mut pipeline = RenderPipeline::new(240.0, 160.0);
    pipeline.render_html(html, "").primitives().clone()
}

fn table_html(overflow: &str, radius: &str) -> String {
    format!(
        "<html><body style=\"margin:0;background:#f9f7f4\">\
<table style=\"margin:0;width:120px;border-collapse:collapse;border-spacing:0;\
background:transparent;border-radius:{radius};overflow:{overflow}\">\
<tr><th style=\"border:1px solid #d8dce0;padding:8px;background:#f2efeb\">A</th>\
<th style=\"border:1px solid #d8dce0;padding:8px;background:#f2efeb\">B</th></tr>\
<tr><td style=\"border:1px solid #d8dce0;padding:8px;background:#fff\">1</td>\
<td style=\"border:1px solid #d8dce0;padding:8px;background:#fff\">2</td></tr>\
</table></body></html>"
    )
}

fn rect_covers(r: &Rect, x: f32, y: f32) -> bool {
    r.size.width > 0.0 && r.size.height > 0.0 && x >= r.left() && x < r.right() && y >= r.top() && y < r.bottom()
}

fn border_covers_origin(prims: &RenderPrimitives) -> bool {
    let hit = |r: &Rect, c: Color| c == BORDER && rect_covers(r, 0.5, 0.5);
    prims.fills.iter().any(|f| hit(&f.rect, f.color)) || prims.rounded_rects.iter().any(|rr| hit(&rr.rect, rr.color))
}

fn path_covers_origin(prims: &RenderPrimitives) -> bool {
    prims.path_fills.iter().any(|p| {
        if p.color != BORDER || p.vertices.len() < 6 {
            return false;
        }
        let mut inside = false;
        let n = p.vertices.len() / 2;
        let mut j = n - 1;
        for i in 0..n {
            let (xi, yi) = (p.vertices[i * 2], p.vertices[i * 2 + 1]);
            let (xj, yj) = (p.vertices[j * 2], p.vertices[j * 2 + 1]);
            if ((yi > 0.5) != (yj > 0.5)) && (0.5 < (xj - xi) * (0.5 - yi) / (yj - yi) + xi) {
                inside = !inside;
            }
            j = i;
        }
        inside
    })
}

/// overflow:hidden + 8px 圆角：表原点不应再被直角边框盖住。
#[test]
fn collapsed_table_overflow_hidden_rounds_outer_corner() {
    let prims = render(&table_html("hidden", "8px"));
    assert!(
        !border_covers_origin(&prims),
        "hidden+radius 后矩形边框 fill 不应再盖住表原点"
    );
    assert!(!path_covers_origin(&prims), "圆角裁剪后边框 path 不应再盖住表原点");
}

/// overflow:clip 与 hidden 一样要圆整 collapse 外框。
#[test]
fn collapsed_table_overflow_clip_rounds_outer_corner() {
    let prims = render(&table_html("clip", "8px"));
    assert!(!border_covers_origin(&prims), "clip+radius 后矩形边框不应盖住表原点");
    assert!(!path_covers_origin(&prims), "clip 圆角裁剪后边框 path 不应盖住表原点");
}

/// overflow:visible 时半径不裁后代，外框保持直角。
#[test]
fn collapsed_table_overflow_visible_keeps_square_corner() {
    let prims = render(&table_html("visible", "8px"));
    assert!(
        border_covers_origin(&prims),
        "visible 时 collapse 外框应保持直角，表原点仍是边框色"
    );
}

/// 无半径时 hidden 只做矩形裁剪，原点仍是边框。
#[test]
fn collapsed_table_overflow_hidden_without_radius_keeps_square_corner() {
    let prims = render(&table_html("hidden", "0"));
    assert!(border_covers_origin(&prims), "无半径的 hidden 表原点仍应是直角边框");
}
