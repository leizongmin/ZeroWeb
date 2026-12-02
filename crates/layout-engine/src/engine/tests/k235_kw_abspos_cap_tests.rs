//! 刀 k235：kw-abspos H4 三键（max/min_height 内容关键字＋in-flow 子）直子
//! 权威臂真值钉（css-sizing-3 §5.1）。R2057 直子测量扣 content_top 双扣
//! border+padding 偏移（taffy child location 为 content-origin 相对），R5562
//! 按 y+height 正确口径权威覆写。塌 0 与 content_top=0 已绿形为恒等绿守卫。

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

/// kw-abspos H4 页形（.cb 100×100 relative＋.test abspos inset:0 margin5 border3
/// pad2＋canvas display:block，attr 10×20 比 0.5）。height 实长声明＋max_height
/// 内容关键字＋canvas height:100%（R2057 直子测量域形）。
fn abspos_form(t_style: &str) -> String {
    format!(
        r#"<div style="position:relative;width:100px;height:100px"><div id="t" style="position:absolute;inset:0;margin:5px;border:3px solid;padding:2px;{t_style}"><canvas id="c" width="10" height="20" style="display:block;height:100%"></canvas></div></div>"#
    )
}

/// H4 主形（kw-abspos .test 57/58/59 同构）：height:500px＋max_height 关键字
/// ＋canvas height:100%。taffy 首趟 canvas 高 500 但 y=0（content-origin），
/// R2057 扣 content_top=5 错帽 505；R5562 权威重测 500 → t 510/500，
/// 随后 R5561 按终 CB content 500 重解 canvas 250×500。
#[test]
fn r5562_max_height_kw_cap_content_origin() {
    let (doc, root) = layout(&abspos_form("height:500px;max-height:min-content"));
    let t = find_id(&doc, &root, "t").expect("test box");
    let c = find_id(&doc, &root, "c").expect("canvas box");
    assert!(
        (t.height - 510.0).abs() < 0.5 && (t.content_height - 500.0).abs() < 0.5,
        "max-height:min-content cap re-measures canvas at content origin (500), got t={}x{}",
        t.height,
        t.content_height
    );
    assert!(
        (c.width - 250.0).abs() < 0.5 && (c.height - 500.0).abs() < 0.5,
        "canvas re-resolves against corrected CB content 500, got {}x{}",
        c.width,
        c.height
    );
}

/// 塌 0 绿守卫（恒等，kw-abspos .test 51 形）：height:0＋min-height:min-content
/// → content 0，测值 0不入域（≤0.5），R2057 现状保持，canvas 仍 0×0。
#[test]
fn r5562_green_guard_min_height_zero_content() {
    let (doc, root) = layout(&abspos_form("height:0px;min-height:min-content"));
    let t = find_id(&doc, &root, "t").expect("test box");
    let c = find_id(&doc, &root, "c").expect("canvas box");
    assert!(
        (t.height - 10.0).abs() < 0.5,
        "zero-content box keeps R2057 status quo height 10 (pb), got {}",
        t.height
    );
    assert!(
        (c.width - 0.0).abs() < 0.5 && (c.height - 0.0).abs() < 0.5,
        "zero-content canvas stays 0x0, got {}x{}",
        c.width,
        c.height
    );
}

/// content_top=0 恒等绿守卫：无 border/padding 时 R2057 扣减本就为零、与
/// R5562 口径重合（同值 500），权威重写不发生（|diff|≤0.5）——证明本臂
/// 仅修正偏移形、不双写重合域。
#[test]
fn r5562_green_guard_content_top_zero_agrees_with_r2057() {
    let html = r#"<div style="position:relative;width:100px;height:100px"><div id="t" style="position:absolute;inset:0;height:500px;max-height:min-content"><canvas id="c" width="10" height="20" style="display:block;height:100%"></canvas></div></div>"#;
    let (doc, root) = layout(html);
    let t = find_id(&doc, &root, "t").expect("test box");
    let c = find_id(&doc, &root, "c").expect("canvas box");
    assert!(
        (t.height - 500.0).abs() < 0.5 && (t.content_height - 500.0).abs() < 0.5,
        "content_top=0 box: R2057 and R5562 agree at 500, got t={}x{}",
        t.height,
        t.content_height
    );
    assert!(
        (c.width - 250.0).abs() < 0.5 && (c.height - 500.0).abs() < 0.5,
        "canvas resolves 250x500, got {}x{}",
        c.width,
        c.height
    );
}
