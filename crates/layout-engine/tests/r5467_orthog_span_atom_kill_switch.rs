//! R5467 缺陷 2⁷ 修复 kill-switch 钉：`ZW_ORTHO_SPAN_ATOM_WALK=0` 时 R1576 嵌套
//! 原子递归臂回退竖排拦截（span 落 flatten 零收集），span>img 容器物理高回落
//! taffy 转置伪影值（修复前病理签名：img 50×30 → 容器高 50 = 子物理宽，应 30）。
//!
//! env 进程级单读域（R3858/R5152 教训；std::sync::LazyLock 静态在 collect_items
//! R1576 臂内读取）：本 bin 独立进程内置位后再 compute。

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
fn kill_switch_reverts_span_atom_walk_to_transposition_artifact() {
    // Rust 2024：set_var unsafe（进程级全局态）。
    unsafe {
        std::env::set_var("ZW_ORTHO_SPAN_ATOM_WALK", "0");
    }
    let html = r#"<html><body style="margin:0"><p id="p" style="writing-mode:vertical-rl;margin:0;font-size:16px;line-height:1.25"><span><img width="50" height="30"></span></p></body></html>"#;
    let doc = zero_dom::parse_html(html);
    let mut sys = zero_style_system::StyleSystem::new();
    sys.set_viewport(800.0, 600.0);
    let styles = sys.compute_styles(&doc, &[]);
    let mut engine = LayoutEngine::new(800.0, 600.0);
    let r = engine.compute(&doc, &styles);

    let p = find_by_id(&r.root, "p", &doc).expect("竖排 p 在树");
    assert!(
        (p.height - 50.0).abs() < 0.5,
        "kill-switch 下 span>img 容器物理高应回落 taffy 转置伪影值 50（span 落 flatten 零收集，修复前病理域），实得 {}",
        p.height
    );
}
