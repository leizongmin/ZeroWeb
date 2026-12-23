//! 文章行内 `code` 芯片须发出 `border-radius` 圆角背景。
//!
//! morning.work `.article code` 声明 `border-radius: 4px`。单独落在段落里的
//! `code` 走盒级背景；同一行还有 `strong` 等 inline 时 Phase A 把 `code` 收成
//! orphan，背景改由片段路径绘制。两条路径都要发 4px 圆角矩形，不能退回直角 fill。
//!
//! CSS Backgrounds 3 §5.5.
//! https://www.w3.org/TR/css-backgrounds-3/#corner-clipping

use zero_render_foundation::color::Color;
use zero_render_foundation::primitive::{RenderPrimitives, RoundedRectPrimitive};

use crate::pipeline::{RenderPipeline, RenderResult};

const CHIP: Color = Color {
    r: 239,
    g: 236,
    b: 234,
    a: 255,
};

fn render(html: &str) -> RenderResult {
    let mut pipeline = RenderPipeline::new(800.0, 600.0);
    pipeline.render_html(html, "")
}

fn chip_rounded(prims: &RenderPrimitives) -> Vec<&RoundedRectPrimitive> {
    prims.rounded_rects.iter().filter(|rr| rr.color == CHIP).collect()
}

fn chip_fills(prims: &RenderPrimitives) -> usize {
    prims.fills.iter().filter(|f| f.color == CHIP).count()
}

fn assert_chip_radius(rr: &RoundedRectPrimitive) {
    assert!(
        (rr.top_left_radius - 4.0).abs() < 0.01
            && (rr.top_right_radius - 4.0).abs() < 0.01
            && (rr.bottom_right_radius - 4.0).abs() < 0.01
            && (rr.bottom_left_radius - 4.0).abs() < 0.01,
        "行内 code 圆角应为 4px，实际 {rr:?}"
    );
}

/// 段落里单独一个 `code` 不进 Phase A，盒级背景仍是 4px 圆角。
#[test]
fn single_inline_code_chip_paints_rounded_background() {
    let result = render(
        r#"<html><body style="margin:0;background:#f9f7f4;font-size:16px;line-height:1.75">
<p>支持 <code style="padding:0.15em 0.4em;border-radius:4px;font-size:0.85em;background:#efecea">clickfinger</code> 模式</p>
</body></html>"#,
    );
    assert!(
        result.layout.paint_skip_node_ids.is_empty(),
        "单 code 行不应进入 Phase A paint_skip，实际 skip={}",
        result.layout.paint_skip_node_ids.len()
    );
    let prims = result.primitives();
    let rounded = chip_rounded(prims);
    assert_eq!(rounded.len(), 1, "单 code 应恰一块圆角背景，实际 {}", rounded.len());
    assert_chip_radius(rounded[0]);
    assert_eq!(chip_fills(prims), 0, "圆角 code 不应再叠同色直角 fill");
}

/// 同一行 `code` 与 `strong` 并排时 `code` 走 orphan 片段路径，仍须 4px 圆角。
#[test]
fn orphan_inline_code_chip_paints_rounded_fragment_background() {
    let result = render(
        r#"<html><body style="margin:0;background:#f9f7f4;font-size:16px;line-height:1.75">
<p>内置功能（<code style="padding:0.15em 0.4em;border-radius:4px;font-size:0.85em;background:#efecea">LIBINPUT_CONFIG_3FG_DRAG</code>），只是<strong>默认被禁用</strong>。</p>
</body></html>"#,
    );
    assert!(
        !result.layout.paint_skip_node_ids.is_empty(),
        "code 与 strong 并排时应有 Phase A paint_skip，实际 skip={}",
        result.layout.paint_skip_node_ids.len()
    );
    let prims = result.primitives();
    let rounded = chip_rounded(prims);
    assert_eq!(
        rounded.len(),
        1,
        "orphan code 应恰一块圆角背景，实际 rounded={:?} fills={}",
        rounded
            .iter()
            .map(|rr| (rr.rect, rr.top_left_radius))
            .collect::<Vec<_>>(),
        chip_fills(prims)
    );
    assert_chip_radius(rounded[0]);
    assert_eq!(chip_fills(prims), 0, "orphan 圆角 code 不应再叠同色直角 fill");
}
