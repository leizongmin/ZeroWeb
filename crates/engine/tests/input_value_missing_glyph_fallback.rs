//! `<input>` value 缺字回退：主字体无 CJK 字形时，shaped 路径必须退回 Legacy 逐字符
//! glyph（`font_glyph_index: None`），让光栅层沿系统 fallback 链解析真实字形，而不是
//! 把 rustybuzz `.notdef`（`glyph_id=0`）钉成 `font_glyph_index: Some(0)` 画成豆腐块。

use std::sync::OnceLock;

use zero_engine::{RenderPipeline, set_text_shape_fn};
use zero_render_foundation::font::{
    FontSizeAdjustment, OpenTypeFeature, OpenTypeVariation, ShapedGlyph, TextDirection, TextShapingOptions,
    loader::FontLoader,
};

static TEST_LOADER: OnceLock<FontLoader> = OnceLock::new();

fn test_shape_text(
    font_ids: &[u32],
    text: &str,
    font_size: f32,
    direction: TextDirection,
    features: &[OpenTypeFeature],
    variations: &[OpenTypeVariation],
    adjustment: FontSizeAdjustment,
) -> Option<Vec<ShapedGlyph>> {
    let loader = TEST_LOADER.get()?;
    loader.shape_text_cached_with_font_ids_and_options(
        font_ids,
        text,
        font_size,
        TextShapingOptions {
            direction,
            features,
            variations,
            adjustment,
            language: None,
        },
    )
}

#[test]
fn input_value_missing_primary_glyph_uses_legacy_codepoint_fallback() {
    let loader = TEST_LOADER.get_or_init(|| {
        let mut loader = FontLoader::new();
        loader
            .load_font(include_bytes!("../../../tests/wpt-runner/fonts/Lato-Medium.ttf"))
            .expect("load bundled Lato font");
        set_text_shape_fn(test_shape_text);
        loader
    });
    let mut pipeline = RenderPipeline::new(400.0, 200.0);
    pipeline.set_font_resolver(loader.build_font_resolver());
    let result = pipeline.render_html(
        r#"<html><body style="margin:0"><input id="q" type="text" value="你好hello" style="font-family:Lato;font-size:16px;width:200px"></body></html>"#,
        "",
    );
    let glyphs: Vec<_> = result
        .primitives()
        .glyphs
        .iter()
        .filter(|glyph| matches!(glyph.code_point(), Some('你' | '好' | 'h' | 'e' | 'l' | 'o')))
        .collect();
    for ch in ['你', '好', 'h', 'e', 'l', 'o'] {
        assert!(
            glyphs.iter().any(|glyph| glyph.code_point() == Some(ch)),
            "缺字回退后仍应发射 {ch:?} 字形"
        );
    }
    assert!(
        glyphs
            .iter()
            .all(|glyph| glyph.font_glyph_index().is_none_or(|idx| idx > 0)),
        "缺字 .notdef(0) 不得进入 font_glyph_index: {:?}",
        glyphs
            .iter()
            .map(|glyph| (glyph.code_point(), glyph.font_glyph_index()))
            .collect::<Vec<_>>()
    );
}
