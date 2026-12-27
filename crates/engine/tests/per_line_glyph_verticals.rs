//! 逐行回退字体垂直度量（CSS2 §10.8.1 / Chromium 行为）：同一文本 run 跨行时，
//! 每行行盒按该行实际字符所用字体的 ascent/descent 取 max，而不是把整段 run
//! 的最宽字体度量套到每一行（CJK 首行 + Latin 次行时次行不应继承 CJK 行高）。

use zero_engine::{RenderPipeline, set_fallback_line_metrics_fn};

/// 合成字体度量：CJK（≥ U+2E80）行高 30px@20px，Latin 行高 25px@20px
/// （均高于 20px 字号 1.164 默认 strut 23.28，避免 strut 掩盖逐行差异）。
fn synthetic_line_metrics(_font_ids: &[u32], text: &str, font_size: f32) -> Option<(f32, f32)> {
    if text.is_empty() {
        return None;
    }
    if text.chars().any(|ch| ch as u32 >= 0x2E80) {
        Some((font_size, 0.5 * font_size))
    } else {
        Some((font_size, 0.25 * font_size))
    }
}

#[test]
fn mixed_cjk_latin_wrapped_run_uses_per_line_font_metrics() {
    set_fallback_line_metrics_fn(synthetic_line_metrics);
    let mut pipeline = RenderPipeline::new(200.0, 10.0);
    pipeline.render_html(
        r#"<html><body style="margin:0"><div style="width:90px;margin:0;font-family:Arial;font-size:20px;line-height:normal">中文中文abcdef</div></body></html>"#,
        "",
    );
    let height = pipeline.document_height().expect("document height");
    // 首行 CJK 30 + 次行 Latin 25 = 55；旧 run 级度量会把 30 套到两行（60）。
    assert!(
        (height - 55.0).abs() < 0.5,
        "per-line glyph metrics expected 30+25=55, got {height}"
    );
}
