//! R4439 钉：sideways-lr 根 x 链——与 vlr 同律（根 margin 不折叠＋相邻缘 max 折叠）。
//!
//! R4438 期初版 anchor_vlr_root_children 排除 slr 根（x 链待 oracle）；本刀
//! oracle（/tmp/zw-oracle4439/，2026-12-05）定谳 slr 根 x 链同律：d1.x 3、
//! d2.x 39（= 3+30+fold(mr5, ml6)）；y 453/463 = 既有 anchor_slr_root_children
//! 底锚（ICB 高 − h）逐位同——headless dump-dom 环境 ICB 恒 780×493（htb 平页
//! 同值，非 wm 特有），探针/钉帧对齐 493。kill 签名 ZW_VRL_PAIR=0 raw Σ
//! d2.x 44（探针 /tmp/zw-p4439/probe-kill.log）。

use zero_dom::Document;
use zero_layout_engine::LayoutEngine;
use zero_layout_engine::types::LayoutBox;

fn find_by_id<'a>(b: &'a LayoutBox, id: &str, doc: &Document) -> Option<&'a LayoutBox> {
    if b.node_id
        .is_some_and(|nid| doc.get_attribute(nid, "id").as_deref() == Some(id))
    {
        return Some(b);
    }
    for c in &b.children {
        if let Some(f) = find_by_id(c, id, doc) {
            return Some(f);
        }
    }
    None
}

fn assert_rect(b: Option<&LayoutBox>, w: f32, x: f32, y: f32) {
    let b = b.expect("box present");
    assert!((b.width - w).abs() < 0.5, "width {} != {w}", b.width);
    assert!((b.x - x).abs() < 0.5, "x {} != {x}", b.x);
    assert!((b.y - y).abs() < 0.5, "y {} != {y}", b.y);
}

#[test]
fn slr_root_children_left_chain_and_bottom_anchor_chrome_parity() {
    let html = r#"<html style="writing-mode:sideways-lr;margin:0;overflow:hidden"><body style="display:contents;margin:0"><div id="d1" style="width:30px;height:40px;margin-left:3px;margin-right:5px;background:#eee"></div><div id="d2" style="width:20px;height:30px;margin-left:6px;margin-right:4px;background:#ccc"></div></body></html>"#;
    let doc = zero_dom::parse_html(html);
    let mut sys = zero_style_system::StyleSystem::new();
    sys.set_viewport(780.0_f64, 493.0_f64);
    let styles = sys.compute_styles(&doc, &[]);
    let mut engine = LayoutEngine::new(780.0, 493.0);
    let r = engine.compute(&doc, &styles);
    let f = |id| find_by_id(&r.root, id, &doc);
    // 根盒 extent 归位 780/x0（R4437 normalize 覆盖 VerticalLr 含 slr）。
    assert!(
        (r.root.width - 780.0).abs() < 0.5 && r.root.x.abs() < 0.5,
        "root w {} x {}",
        r.root.width,
        r.root.x
    );
    // x 链（anchor_vlr_root_children slr 纳入）＋y 底锚（R4444，ICB 493）。
    assert_rect(f("d1"), 30.0, 3.0, 453.0);
    assert_rect(f("d2"), 20.0, 39.0, 463.0);
}
