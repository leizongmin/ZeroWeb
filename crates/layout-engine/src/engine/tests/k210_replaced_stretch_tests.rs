//! 刀 k210：替换元素 `height: stretch` 迁移真值钉（css-sizing-4 §stretch-fit-sizing
//! ＋§aspect-ratio transferred size）。driving: WPT css-sizing/stretch/aspect-ratio-2
//! （15F 勘形：margin 扣减、frame 剥离迁移、min/max 关键字迁移目标、indefinite
//! 父高退 auto 自然宽——四缺口逐钉）。

use crate::engine::LayoutEngine;
use crate::types::LayoutBox;
use std::sync::Arc;
use zero_dom::NodeKind;
use zero_style_system::StyleSystem;

/// 在布局树中找指定 tag 的第一个 LayoutBox，返回其 (width, height)（border-box）。
fn find_first(doc: &zero_dom::Document, root: &LayoutBox, tag: &str) -> Option<(f32, f32)> {
    let mut stack: Vec<&LayoutBox> = vec![root];
    while let Some(b) = stack.pop() {
        let is_target = b
            .node_id
            .and_then(|id| doc.get(id))
            .map(|n| matches!(&n.kind, NodeKind::Element(e) if e.local_name() == tag))
            .unwrap_or(false);
        if is_target {
            return Some((b.width, b.height));
        }
        stack.extend(&b.children);
    }
    None
}

fn layout(html: &str) -> (zero_dom::Document, LayoutBox) {
    let doc = zero_dom::parse_html(&format!("<!DOCTYPE html>\n{html}"));
    let mut sys = StyleSystem::new();
    sys.set_viewport(800.0, 600.0);
    let styles = sys.compute_styles(&doc, &[]);
    let mut engine = LayoutEngine::new(800.0, 600.0);
    let result = engine.compute(&doc, &styles);
    (doc, Arc::try_unwrap(result.root).unwrap_or_else(|arc| (*arc).clone()))
}

/// 20×20 content CB 容器（镜像 aspect-ratio-2 .container：20 内容 + 1px 边框 + 5px margin）。
const CONTAINER: &str = "width:20px;height:20px;margin:5px;border:1px solid black";
/// 边框/padding/px margin/pct margin 变体（镜像页面类，水平垂直占用与页面逐位一致）。
const BORDER: &str = "border-width:2px 3px 4px 5px;border-style:solid;border-color:cyan";
const PADDING: &str = "padding:2px 3px 4px 5px";
const PX_MARGIN: &str = "margin:1px 2px 3px 4px";
const PCT_MARGIN: &str = "margin:5% 10% 15% 20%";

#[test]
fn k210_stretch_plain_transfer_baseline() {
    // canvas 30×60 attr + height:stretch 于 20×20 CB：高 20、宽迁移 10（既有绿链锁存）。
    let (doc, root) = layout(&format!(
        "<body><div style=\"{CONTAINER}\"><canvas width=30 height=60 style=\"height:stretch\"></canvas></div></body>"
    ));
    assert_eq!(find_first(&doc, &root, "canvas"), Some((10.0, 20.0)));
}

#[test]
fn k210_stretch_border_frame_strip() {
    // 垂直边框 2+4：stretch 边框盒 20 → content 14 → 迁移宽 7 → 边框盒 7+3+5=15。
    let (doc, root) = layout(&format!(
        "<body><div style=\"{CONTAINER}\"><canvas width=30 height=60 style=\"height:stretch;{BORDER}\"></canvas></div></body>"
    ));
    assert_eq!(find_first(&doc, &root, "canvas"), Some((15.0, 20.0)));
}

#[test]
fn k210_stretch_padding_frame_strip() {
    // 垂直 padding 2+4：同剥 frame 口径 → 15×20。
    let (doc, root) = layout(&format!(
        "<body><div style=\"{CONTAINER}\"><canvas width=30 height=60 style=\"height:stretch;{PADDING}\"></canvas></div></body>"
    ));
    assert_eq!(find_first(&doc, &root, "canvas"), Some((15.0, 20.0)));
}

#[test]
fn k210_stretch_px_margin_subtract() {
    // 垂直 margin 1+3：stretch = 20−4 = 16 → 迁移宽 8（无 frame → 边框盒 8）。
    let (doc, root) = layout(&format!(
        "<body><div style=\"{CONTAINER}\"><canvas width=30 height=60 style=\"height:stretch;{PX_MARGIN}\"></canvas></div></body>"
    ));
    assert_eq!(find_first(&doc, &root, "canvas"), Some((8.0, 16.0)));
}

#[test]
fn k210_stretch_pct_margin_subtract() {
    // margin % 相对 CB inline size：5%/15% × 20 = 1/3px，同 px 形 8×16。
    let (doc, root) = layout(&format!(
        "<body><div style=\"{CONTAINER}\"><canvas width=30 height=60 style=\"height:stretch;{PCT_MARGIN}\"></canvas></div></body>"
    ));
    assert_eq!(find_first(&doc, &root, "canvas"), Some((8.0, 16.0)));
}

#[test]
fn k210_stretch_kw_min_fit_content() {
    // width:1px + min-width:fit-content：迁移 content 宽 10 地板（css-sizing-3 §5.2）。
    let (doc, root) = layout(&format!(
        "<body><div style=\"{CONTAINER}\"><canvas width=30 height=60 style=\"height:stretch;width:1px;min-width:fit-content\"></canvas></div></body>"
    ));
    assert_eq!(find_first(&doc, &root, "canvas"), Some((10.0, 20.0)));
}

#[test]
fn k210_stretch_kw_max_fit_content() {
    // width:100px + max-width:fit-content：迁移 content 宽 10 上限。
    let (doc, root) = layout(&format!(
        "<body><div style=\"{CONTAINER}\"><canvas width=30 height=60 style=\"height:stretch;width:100px;max-width:fit-content\"></canvas></div></body>"
    ));
    assert_eq!(find_first(&doc, &root, "canvas"), Some((10.0, 20.0)));
}

#[test]
fn k210_stretch_border_kw_min_fit_content() {
    // k210 solo 判例（canvas 8）：border frame 使 b.width=9 膨胀，min 臂比较口径
    // 须同 slot 语义维（剥 frame_h）——迁移 content 宽 7 地板 → 边框盒 15。
    let (doc, root) = layout(&format!(
        "<body><div style=\"{CONTAINER}\"><canvas width=30 height=60 style=\"height:stretch;{BORDER};width:1px;min-width:fit-content\"></canvas></div></body>"
    ));
    assert_eq!(find_first(&doc, &root, "canvas"), Some((15.0, 20.0)));
}

#[test]
fn k210_stretch_padding_kw_max_fit_content() {
    // padding frame 同口径 max 臂：迁移 content 宽 7 上限 → 15。
    let (doc, root) = layout(&format!(
        "<body><div style=\"{CONTAINER}\"><canvas width=30 height=60 style=\"height:stretch;{PADDING};width:100px;max-width:fit-content\"></canvas></div></body>"
    ));
    assert_eq!(find_first(&doc, &root, "canvas"), Some((15.0, 20.0)));
}

#[test]
fn k210_stretch_indefinite_cb_falls_back_natural() {
    // 容器 height:auto → 父高 indefinite → stretch 退 auto：双 auto 自然 30×60
    //（宽非块填充；css-sizing-4 §5.2 + css2 §10.3.2）。
    let (doc, root) = layout(&format!(
        "<body><div style=\"{CONTAINER};height:auto\"><canvas width=30 height=60 style=\"height:stretch\"></canvas></div></body>"
    ));
    assert_eq!(find_first(&doc, &root, "canvas"), Some((30.0, 60.0)));
}
