//! R5467 缺陷 2″ 修复 kill-switch 钉：`ZW_VIV_SIZING=0` 关闭 viv 无约束测深臂后，
//! float 子树内正交竖排文本盒回落步 6.5 约束测深（= content_width）跨轴误测——
//! 物理高塌单列行高（修复前病理域锚定 50.4→20）。
//!
//! env 进程级单读域（R3858/R5152 教训）：独立测试 bin 置位后再 compute，不与他测
//! 共进程（ZW_VIV_SIZING 同时门控 R4428/R4459 既有臂）。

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
fn kill_switch_reverts_float_domain_to_constrained_depth_collapse() {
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
        (p.content_height - 20.0).abs() < 0.5,
        "kill-switch 下 p content_height 应塌回步 6.5 约束测深跨轴误测值 20（修复前病理域锚定），实得 {}",
        p.content_height
    );
}
