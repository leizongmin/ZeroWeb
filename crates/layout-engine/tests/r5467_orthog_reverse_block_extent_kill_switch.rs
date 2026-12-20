//! R5467 缺陷 2 修复 kill-switch 钉：`ZW_ORTHO_REVERSE_EXTENT=0` 时反向正交补宽
//! 臂整体跳过，竖排 p 物理宽停留 taffy 塌值 0（病理域锚定，修复前行为）。
//!
//! env 进程级单读域（R3858/R5152 教训）：开关在 `orthog_reverse_block_extent`
//! 入口读取，本 bin 独立进程内置位后再 compute。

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
fn kill_switch_reverts_reverse_orthog_width_to_collapsed() {
    // Rust 2024：set_var unsafe（进程级全局态）。
    unsafe {
        std::env::set_var("ZW_ORTHO_REVERSE_EXTENT", "0");
    }
    let html = r#"<html><body style="font-size:16px;line-height:1.25;margin:0"><table id="t" style="border-spacing:0;padding:0;width:200px"><tr><td id="c" style="padding:0"><p id="p1" style="writing-mode:vertical-rl;margin:1em 0">Sentence&nbsp;before.</p></td></tr></table></body></html>"#;
    let doc = zero_dom::parse_html(html);
    let mut sys = zero_style_system::StyleSystem::new();
    sys.set_viewport(800.0, 600.0);
    let styles = sys.compute_styles(&doc, &[]);
    let mut engine = LayoutEngine::new(800.0, 600.0);
    let r = engine.compute(&doc, &styles);

    let p = find_by_id(&r.root, "p1", &doc).expect("竖排 p 在树");
    assert!(
        (p.width - 0.0).abs() < 0.5,
        "kill-switch 下竖排 p 应停留 taffy 塌值 0（修复前病理域），实得 {}",
        p.width
    );
}
