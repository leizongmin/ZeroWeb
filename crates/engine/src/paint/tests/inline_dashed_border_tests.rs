//! 单行 inline 在 line-height > 1.5 时仍须画出 border-bottom。
//!
//! morning.work 的 `strong`/`a` 使用 `line-height: 1.75` 和 `border-bottom: 1px dashed`。
//! 旧多行门只比较 `1.5 × font-size`，流内 inline 的 run 行高表为空，单行盒被当成多行：
//! box-level 边框被抑制，fragment 门又按自身 line-height 判定未跨行，底边整段不画。
//! https://www.w3.org/TR/CSS22/visuren.html#inline-boxes
//! https://www.w3.org/TR/css-backgrounds-3/#the-border-style

use zero_layout_engine::LayoutEngine;
use zero_render_foundation::primitive::{LineStyle, RenderPrimitives};
use zero_style_system::StyleSystem;

use super::super::painter::Painter;

fn paint(html: &str, css: &str) -> RenderPrimitives {
    let doc = zero_dom::parse_html(html);
    let sheet = zero_css_parser::Parser::parse_stylesheet(css);
    let mut sys = StyleSystem::new();
    sys.set_viewport(800.0, 600.0);
    let styles = sys.compute_styles(&doc, &[sheet]);
    let mut engine = LayoutEngine::new(800.0, 600.0);
    let result = engine.compute(&doc, &styles);
    let mut painter = Painter::new();
    painter.paint(&result.root, &styles, Some(&doc));
    painter.into_primitives()
}

fn dashed_strokes(prims: &RenderPrimitives) -> usize {
    prims
        .strokes
        .iter()
        .filter(|stroke| stroke.style == LineStyle::Dashed && stroke.width > 0.0 && stroke.color.a > 0)
        .count()
}

#[test]
fn single_line_inline_dashed_border_survives_line_height_above_1_5() {
    let css = "body { margin: 0; font-size: 16px; line-height: 1.75; } \
               span { border-bottom: 1px dashed #000; }";
    let html =
        format!("<html><head><style>{css}</style></head><body><p>lead <span>就是三指拖拽</span></p></body></html>");
    let prims = paint(&html, css);
    assert!(
        dashed_strokes(&prims) >= 1,
        "单行 inline 的 dashed border-bottom 应画出虚线，strokes={:?}",
        prims.strokes
    );
}

#[test]
fn wrapped_inline_dashed_border_uses_dashed_strokes() {
    let css = "body { margin: 0; font-size: 16px; line-height: 1.75; } \
               div { width: 80px; } span { border-bottom: 1px dashed #000; }";
    let html = format!(
        "<html><head><style>{css}</style></head><body><div><span>alpha beta gamma delta</span></div></body></html>"
    );
    let prims = paint(&html, css);
    assert!(
        dashed_strokes(&prims) >= 2,
        "跨行 inline 的 dashed 底边应按片段画虚线，而不是实心条，strokes={:?}",
        prims.strokes
    );
}
