//! 单行 orphan inline 的片段背景须绘制 `border-radius`。
//!
//! morning.work 首页 `.item-info` 与文章页 `#remaining-time` 里并排多个
//! `.item-tag` 时，Phase A 把这些 `display:inline` 标签收成 orphan：盒级背景
//! 被 `paint_skip` 跳过，背景改由片段路径绘制。旧片段路径只 `add_fill`，标签
//! 变成直角。本测试锁定：多标签行发出圆角矩形且不与盒级背景双绘；单标签行
//! 仍走盒级圆角；无半径的 orphan 背景仍是矩形 fill。
//!
//! CSS Backgrounds 3 §5.5.
//! https://www.w3.org/TR/css-backgrounds-3/#corner-clipping

use zero_render_foundation::color::Color;
use zero_render_foundation::primitive::{RenderPrimitives, RoundedRectPrimitive};

use crate::pipeline::{RenderPipeline, RenderResult};

const TAG: Color = Color {
    r: 96,
    g: 124,
    b: 210,
    a: 255,
};

fn render(html: &str) -> RenderResult {
    let mut pipeline = RenderPipeline::new(800.0, 600.0);
    pipeline.render_html(html, "")
}

fn tag_rounded(prims: &RenderPrimitives) -> Vec<&RoundedRectPrimitive> {
    prims.rounded_rects.iter().filter(|rr| rr.color == TAG).collect()
}

fn tag_fills(prims: &RenderPrimitives) -> usize {
    prims.fills.iter().filter(|f| f.color == TAG).count()
}

/// 两个并排 inline 标签必须各得一块半径 3px 的圆角背景，且不能再叠一层直角 fill。
#[test]
fn multi_inline_tags_paint_rounded_fragment_background_once() {
    let result = render(
        r#"<html><body style="margin:0;background:#f9f7f4">
<div>
  <span style="background:#607cd2;color:#fff;border-radius:3px;padding:0 6px;font-weight:bold">Fedora</span>
  <span style="background:#607cd2;color:#fff;border-radius:3px;padding:0 6px;font-weight:bold">Linux</span>
  more text
</div>
</body></html>"#,
    );
    assert!(
        result.layout.paint_skip_node_ids.len() >= 2,
        "两个并排标签应进入 Phase A paint_skip，实际 skip={}",
        result.layout.paint_skip_node_ids.len()
    );
    let prims = result.primitives();
    let rounded = tag_rounded(prims);
    assert_eq!(
        rounded.len(),
        2,
        "两个 orphan 标签应各一块圆角背景，实际 rounded={:?} fills={}",
        rounded
            .iter()
            .map(|rr| (rr.rect, rr.top_left_radius))
            .collect::<Vec<_>>(),
        tag_fills(prims)
    );
    for rr in &rounded {
        assert!(
            (rr.top_left_radius - 3.0).abs() < 0.01
                && (rr.top_right_radius - 3.0).abs() < 0.01
                && (rr.bottom_right_radius - 3.0).abs() < 0.01
                && (rr.bottom_left_radius - 3.0).abs() < 0.01,
            "标签圆角应为 3px，实际 {rr:?}"
        );
        assert!(
            rr.rect.size.width > 12.0 && rr.rect.size.height > 8.0,
            "标签盒过小: {rr:?}"
        );
    }
    assert_eq!(tag_fills(prims), 0, "圆角标签不应再发同色直角 fill，避免双绘");
}

/// 文章页 `#remaining-time` 三个并排标签与首页多标签行同一条 orphan 路径。
#[test]
fn article_three_inline_tags_paint_rounded_fragment_background_once() {
    let result = render(
        r#"<html><body style="margin:0;background:#fff;font-size:16px;line-height:1.7">
<div id="remaining-time" style="font-size:0.875em;margin-top:0.5em">
  <span style="background:#607cd2;color:#fff;border-radius:3px;padding:0 6px;font-weight:bold">Fedora</span>
  <span style="background:#607cd2;color:#fff;border-radius:3px;padding:0 6px;font-weight:bold">MacBook</span>
  <span style="background:#607cd2;color:#fff;border-radius:3px;padding:0 6px;font-weight:bold">Linux</span>
  全文约 3109 字
</div>
</body></html>"#,
    );
    assert!(
        result.layout.paint_skip_node_ids.len() >= 3,
        "文章页三个并排标签应进入 Phase A paint_skip，实际 skip={}",
        result.layout.paint_skip_node_ids.len()
    );
    let prims = result.primitives();
    let rounded = tag_rounded(prims);
    assert_eq!(
        rounded.len(),
        3,
        "三个 orphan 标签应各一块圆角背景，实际 rounded={:?} fills={}",
        rounded
            .iter()
            .map(|rr| (rr.rect, rr.top_left_radius))
            .collect::<Vec<_>>(),
        tag_fills(prims)
    );
    for rr in &rounded {
        assert!(
            (rr.top_left_radius - 3.0).abs() < 0.01
                && (rr.top_right_radius - 3.0).abs() < 0.01
                && (rr.bottom_right_radius - 3.0).abs() < 0.01
                && (rr.bottom_left_radius - 3.0).abs() < 0.01,
            "标签圆角应为 3px，实际 {rr:?}"
        );
    }
    assert_eq!(tag_fills(prims), 0, "圆角标签不应再发同色直角 fill，避免双绘");
}

/// 一行只有一个标签时不走 Phase A orphan，盒级圆角应保持一块。
#[test]
fn single_inline_tag_keeps_box_level_rounded_background() {
    let result = render(
        r#"<html><body style="margin:0;background:#f9f7f4">
<div>
  <span style="background:#607cd2;color:#fff;border-radius:3px;padding:0 6px;font-weight:bold">中台</span>
  more text
</div>
</body></html>"#,
    );
    assert!(
        result.layout.paint_skip_node_ids.is_empty(),
        "单标签行不应进入 Phase A paint_skip，实际 skip={}",
        result.layout.paint_skip_node_ids.len()
    );
    let prims = result.primitives();
    let rounded = tag_rounded(prims);
    assert_eq!(rounded.len(), 1, "单标签应恰一块圆角背景，实际 {}", rounded.len());
    assert!((rounded[0].top_left_radius - 3.0).abs() < 0.01);
    assert_eq!(tag_fills(prims), 0, "单标签圆角背景不应再叠直角 fill");
}

/// 无 border-radius 的 orphan inline 背景仍走矩形 fill。
#[test]
fn orphan_inline_without_radius_keeps_rect_fill() {
    let result = render(
        r#"<html><body style="margin:0">
<div>
  <span style="background:#607cd2;color:#fff;padding:0 6px">Fedora</span>
  <span style="background:#607cd2;color:#fff;padding:0 6px">Linux</span>
</div>
</body></html>"#,
    );
    assert!(
        result.layout.paint_skip_node_ids.len() >= 2,
        "无半径的并排标签仍应走 Phase A paint_skip，实际 skip={}",
        result.layout.paint_skip_node_ids.len()
    );
    let prims = result.primitives();
    assert!(
        tag_rounded(prims).is_empty(),
        "无半径时不应发圆角矩形，实际 {:?}",
        tag_rounded(prims)
    );
    assert!(
        tag_fills(prims) >= 2,
        "无半径的两个 orphan 标签应仍是矩形 fill，实际 {}",
        tag_fills(prims)
    );
}
