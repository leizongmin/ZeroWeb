//! Vertical inline extent stays in the physical height axis when the optional
//! unconstrained VIV remeasurement is disabled.

use zero_layout_engine::LayoutEngine;
use zero_layout_engine::types::LayoutBox;

fn find_by_id<'a>(b: &'a LayoutBox, id: &str, doc: &zero_dom::Document) -> Option<&'a LayoutBox> {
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

#[test]
fn constrained_measurement_preserves_the_vertical_inline_extent() {
    // Rust 2024：set_var unsafe（进程级全局态）。
    unsafe {
        std::env::set_var("ZW_VIV_SIZING", "0");
    }
    let html = r#"<html><body style="font-size:16px;line-height:1.25;margin:0"><div id="fl" style="float:left"><p id="p2" style="writing-mode:vertical-rl;margin:0">Hello.</p></div></body></html>"#;
    let doc = zero_dom::parse_html(html);
    let mut sys = zero_style_system::StyleSystem::new();
    sys.set_viewport(800.0, 600.0);
    let styles = sys.compute_styles(&doc, &[]);
    let mut engine = LayoutEngine::new(800.0, 600.0);
    let r = engine.compute(&doc, &styles);

    let p = find_by_id(&r.root, "p2", &doc).expect("float 内竖排 p 在树");
    assert!(
        (p.content_height - 50.4).abs() < 0.5,
        "关闭无约束重测后仍应按物理高度保存行内文本深度，实得 {}",
        p.content_height
    );
}
