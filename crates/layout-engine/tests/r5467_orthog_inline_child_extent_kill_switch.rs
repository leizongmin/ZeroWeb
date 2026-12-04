//! R5467 缺陷 2⁵ 修复 kill-switch 钉：`ZW_ORTHO_REVERSE_EXTENT=0` 关闭 12.0 臂后，
//! span 包裹定深软换域回落 taffy 交换帧塌缩（extent 塌单列行高域，不精确锚定
//! taffy 内部值，以「显著小于 4 列 80」为病理签名）。
//!
//! env 进程级单读域（R3858/R5152 教训）：独立测试 bin 置位后再 compute。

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
fn kill_switch_reverts_span_domain_to_taffy_collapse() {
    // Rust 2024：set_var unsafe（进程级全局态）。
    unsafe {
        std::env::set_var("ZW_ORTHO_REVERSE_EXTENT", "0");
    }
    let html = r#"<html><body style="margin:0"><div><p id="p" style="writing-mode:vertical-rl;height:40px;margin:0;font-size:16px;line-height:1.25"><span>Hello World Example Text</span></p></div></body></html>"#;
    let doc = zero_dom::parse_html(html);
    let mut sys = zero_style_system::StyleSystem::new();
    sys.set_viewport(800.0, 600.0);
    let styles = sys.compute_styles(&doc, &[]);
    let mut engine = LayoutEngine::new(800.0, 600.0);
    let r = engine.compute(&doc, &styles);

    let p = find_by_id(&r.root, "p", &doc).expect("竖排 p 在树");
    assert!(
        p.width < 30.0,
        "kill-switch 下 span 域应回落 taffy 交换帧塌缩（显著小于 4 列 80＝修复前病理域），实得 {}",
        p.width
    );
}
