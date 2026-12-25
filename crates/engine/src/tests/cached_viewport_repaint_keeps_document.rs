//! 缓存视口重绘必须保留视口下方的文档图元。
//!
//! 浏览器滚动和 compositor 消费的是文档坐标快照。若 `repaint_cached_viewport`
//! 只画当前视口，滚动后再发布会丢掉下方内容，画面变成空白。
//! https://drafts.csswg.org/cssom-view/#scrolling

use crate::pipeline::RenderPipeline;

fn glyph_text(primitives: &zero_render_foundation::primitive::RenderPrimitives) -> String {
    primitives.glyphs.iter().filter_map(|g| g.code_point()).collect()
}

fn max_glyph_y(primitives: &zero_render_foundation::primitive::RenderPrimitives) -> f32 {
    primitives.glyphs.iter().map(|g| g.y).fold(0.0, f32::max)
}

/// 全量首帧含折页下方文本；iframe/resize 同类缓存重绘后这些字形仍须在。
#[test]
fn cached_viewport_repaint_keeps_below_fold_document_primitives() {
    let html = r#"<html><body style="margin:0">
      <div style="height:800px">TOPMARK</div>
      <div>BELOWMARK</div>
    </body></html>"#;
    let mut pipeline = RenderPipeline::new(800.0, 600.0);
    let first = pipeline.render_html(html, "");
    let first_text = glyph_text(first.primitives());
    assert!(
        first_text.contains("BELOWMARK"),
        "full paint should include below-fold text, got {first_text}"
    );
    assert!(
        max_glyph_y(first.primitives()) > 600.0,
        "below-fold glyphs should sit past the viewport, max y={}",
        max_glyph_y(first.primitives())
    );

    let repainted = pipeline.repaint_cached_viewport("").expect("cached viewport repaint");
    let text = glyph_text(repainted.primitives());
    assert!(
        text.contains("TOPMARK") && text.contains("BELOWMARK"),
        "cached viewport repaint must keep the full document, got {text}"
    );
    assert!(
        max_glyph_y(repainted.primitives()) > 600.0,
        "repaint must keep below-fold glyph positions, max y={}",
        max_glyph_y(repainted.primitives())
    );
}
