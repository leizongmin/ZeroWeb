//! `<input>` 占位符与 value 共用同一基线：单行 input 按字体真实内容区
//! `[ascent, descent]` 在 content box 垂直居中，不再对 placeholder 施加
//! `-0.875 * font-size` 历史偏移（welcome 搜索框占位符偏上约 11px 的根因）。

use std::sync::OnceLock;

use zero_engine::{RenderPipeline, set_fallback_line_metrics_fn};
use zero_render_foundation::font::loader::FontLoader;

static LOADER: OnceLock<FontLoader> = OnceLock::new();

fn fallback_line_metrics(font_ids: &[u32], text: &str, font_size: f32) -> Option<(f32, f32)> {
    LOADER
        .get()?
        .fallback_text_line_metrics_with_font_ids(font_ids, text, font_size)
}

fn glyph_x_baseline(html: &str) -> f32 {
    let loader = LOADER.get_or_init(|| {
        let mut loader = FontLoader::new();
        loader
            .load_font(include_bytes!("../../../tests/wpt-runner/fonts/Lato-Medium.ttf"))
            .expect("load bundled Lato font");
        set_fallback_line_metrics_fn(fallback_line_metrics);
        loader
    });
    let mut pipeline = RenderPipeline::new(400.0, 120.0);
    pipeline.set_font_resolver(loader.build_font_resolver());
    let result = pipeline.render_html(html, "");
    result
        .primitives()
        .glyphs
        .iter()
        .find(|glyph| glyph.code_point() == Some('x'))
        .map(|glyph| glyph.y)
        .expect("rendered glyph x")
}

#[test]
fn input_placeholder_shares_centered_value_baseline() {
    const STYLE: &str =
        "display:block;margin:0;padding:0;border:0;width:200px;height:40px;font-family:Lato;font-size:15px";
    let placeholder_y = glyph_x_baseline(&format!(
        r#"<html><body style="margin:0"><input placeholder="x" style="{STYLE}"></body></html>"#
    ));
    let value_y = glyph_x_baseline(&format!(
        r#"<html><body style="margin:0"><input value="x" style="{STYLE}"></body></html>"#
    ));
    assert!(
        (placeholder_y - value_y).abs() < 0.01,
        "placeholder baseline {placeholder_y} must equal value baseline {value_y}"
    );

    // 测试 loader 只加载 Lato-Medium 一份，首个 font id 即该 face。
    let font_id = 0u32;
    let (ascent, descent) =
        zero_layout_engine::fallback_line_metrics_for_paint(&[font_id], "x", 15.0).expect("font line metrics");
    let expected = (40.0 - (ascent + descent)) / 2.0 + ascent;
    assert!(
        (placeholder_y - expected).abs() < 0.01,
        "single-line input baseline must center [ascent, descent] in content box: expected {expected}, got {placeholder_y}"
    );
}
