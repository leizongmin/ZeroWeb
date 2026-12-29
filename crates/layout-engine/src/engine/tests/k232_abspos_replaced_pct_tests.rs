//! 刀 k232：abspos 替换叶裸 % 尺寸终解真值钉（css-sizing-3 §5.1＋css-sizing-4 §4.2）。
//! driving: kw-abspos 残 10F 高轴 8＋H2w 2——abspos 尺寸修形链（stretch/k214 height
//! 关键字/R4987 AR）覆写 used 尺寸后子 % 未重解（首趟基线伪影：stretch 族读 .cb
//! 100、max 族读 declared 500、height 关键字族读塌 0）；R5561 按最终 CB content
//! 重解＋autoish 对轴比传递。initial/塌 0 已绿形为恒等绿守卫。

use crate::engine::LayoutEngine;
use crate::types::LayoutBox;
use std::sync::Arc;
use zero_dom::NodeKind;
use zero_style_system::StyleSystem;

fn find_id<'a>(doc: &zero_dom::Document, root: &'a LayoutBox, id: &str) -> Option<&'a LayoutBox> {
    let mut stack: Vec<&LayoutBox> = vec![root];
    while let Some(b) = stack.pop() {
        let hit = b
            .node_id
            .and_then(|nid| doc.get(nid))
            .map(|n| {
                matches!(
                    &n.kind,
                    NodeKind::Element(e) if e.get_attribute("id").as_deref() == Some(id)
                )
            })
            .unwrap_or(false);
        if hit {
            return Some(b);
        }
        stack.extend(&b.children);
    }
    None
}

fn layout(body: &str) -> (zero_dom::Document, LayoutBox) {
    let html = format!("<!DOCTYPE html>\n<body>{body}</body>");
    let doc = zero_dom::parse_html(&html);
    let mut sys = StyleSystem::new();
    sys.set_viewport(800.0, 600.0);
    let styles = sys.compute_styles(&doc, &[]);
    let mut engine = LayoutEngine::new(800.0, 600.0);
    let result = engine.compute(&doc, &styles);
    (doc, Arc::try_unwrap(result.root).unwrap_or_else(|arc| (*arc).clone()))
}

/// kw-abspos 页形（.cb 100×100 relative＋.test abspos inset:0 margin5 border3 pad2
/// ＋canvas display:block）。height 族 canvas attr 10×20（比 0.5）；width 族 20×10（比 2）。
fn abspos_form(canvas_attrs: &str, t_style: &str, canvas_extra: &str) -> String {
    format!(
        r#"<div style="position:relative;width:100px;height:100px"><div id="t" style="position:absolute;inset:0;margin:5px;border:3px solid;padding:2px;{t_style}"><canvas id="c" {canvas_attrs} style="display:block;{canvas_extra}"></canvas></div></div>"#
    )
}

/// H2 形（kw-abspos .test 55）：height:0＋min-height:stretch → t 90×90 content 80，
/// canvas height:100% = 80、auto 宽 AR 传递 = 40（修前读 .cb stretch 100 → 50×100）。
#[test]
fn r5561_min_height_stretch_canvas() {
    let (doc, root) = layout(&abspos_form(
        r#"width="10" height="20""#,
        "height:0px;min-height:stretch",
        "height:100%",
    ));
    let c = find_id(&doc, &root, "c").expect("canvas box");
    assert!(
        (c.width - 40.0).abs() < 0.5 && (c.height - 80.0).abs() < 0.5,
        "min-height:stretch canvas re-resolves against final CB content 80, got {}x{}",
        c.width,
        c.height
    );
}

/// H3 形（kw-abspos .test 60）：height:500px＋max-height:stretch → t 定稿 80 content，
/// canvas height:100% = 80（修前读 declared 500 → 250×500）。
#[test]
fn r5561_max_height_stretch_canvas() {
    let (doc, root) = layout(&abspos_form(
        r#"width="10" height="20""#,
        "height:500px;max-height:stretch",
        "height:100%",
    ));
    let c = find_id(&doc, &root, "c").expect("canvas box");
    assert!(
        (c.width - 40.0).abs() < 0.5 && (c.height - 80.0).abs() < 0.5,
        "max-height:stretch canvas re-resolves against final CB content 80, got {}x{}",
        c.width,
        c.height
    );
}

/// H2w 形（kw-abspos .test 25 宽轴）：width:0＋min-width:stretch → t 90×90 content 80，
/// canvas width:100% = 80、auto 高 AR 传递 = 40（修前读 .cb 100 → 100×50）。
#[test]
fn r5561_min_width_stretch_canvas() {
    let (doc, root) = layout(&abspos_form(
        r#"width="20" height="10""#,
        "width:0px;min-width:stretch",
        "width:100%",
    ));
    let c = find_id(&doc, &root, "c").expect("canvas box");
    assert!(
        (c.width - 80.0).abs() < 0.5 && (c.height - 40.0).abs() < 0.5,
        "min-width:stretch canvas re-resolves against final CB content 80, got {}x{}",
        c.width,
        c.height
    );
}

/// H1 形（kw-abspos .test 47）：height:min-content → k214 lift t content 20，
/// canvas height:100% = 20、auto 宽 AR = 10（修前读 keyword 塌 0 → 0×0）。
#[test]
fn r5561_height_min_content_canvas() {
    let (doc, root) = layout(&abspos_form(
        r#"width="10" height="20""#,
        "height:min-content",
        "height:100%",
    ));
    let c = find_id(&doc, &root, "c").expect("canvas box");
    let t = find_id(&doc, &root, "t").expect("test box");
    assert!(
        (t.content_height - 20.0).abs() < 0.5,
        "repeated sizing must keep the same content height"
    );
    assert!(
        (c.width - 10.0).abs() < 0.5 && (c.height - 20.0).abs() < 0.5,
        "height:min-content canvas re-resolves against measured content 20, got {}x{}; t={}x{} content={}x{}",
        c.width,
        c.height,
        t.width,
        t.height,
        t.content_width,
        t.content_height
    );
}

/// 绿守卫（恒等，kw-abspos .test 46）：height:initial → abspos inset:0 拉伸 content
/// 80，taffy 已按正确基线解 40×80，重解同值。
#[test]
fn r5561_green_guard_height_initial() {
    let (doc, root) = layout(&abspos_form(
        r#"width="10" height="20""#,
        "height:initial",
        "height:100%",
    ));
    let c = find_id(&doc, &root, "c").expect("canvas box");
    assert!(
        (c.width - 40.0).abs() < 0.5 && (c.height - 80.0).abs() < 0.5,
        "height:initial canvas stays 40x80, got {}x{}",
        c.width,
        c.height
    );
}

/// 绿守卫（塌 0 恒等，kw-abspos .test 51）：min-height:initial → content 0，
/// canvas 重解仍 0×0。
#[test]
fn r5561_green_guard_min_height_initial_zero() {
    let (doc, root) = layout(&abspos_form(
        r#"width="10" height="20""#,
        "height:0px;min-height:initial",
        "height:100%",
    ));
    let c = find_id(&doc, &root, "c").expect("canvas box");
    assert!(
        (c.width - 0.0).abs() < 0.5 && (c.height - 0.0).abs() < 0.5,
        "zero-content canvas stays 0x0, got {}x{}",
        c.width,
        c.height
    );
}
