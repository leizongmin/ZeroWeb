//! R5467 缺陷 2′ 修复 kill-switch 钉：`ZW_ORTHO_INTRINSIC_VERTICAL=0` 时竖排块盒
//! intrinsic 物理宽回落水平文本 advance 口径，inline-block shrink-to-fit 容器停留
//! 虚撑 137.6（单测 estimate 域逐字和，修复前病理域锚定）。
//!
//! env 进程级单读域（R3858/R5152 教训）：开关在 `vertical_block_extent_intrinsic_width`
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
fn kill_switch_reverts_inline_block_width_to_horizontal_advance_sum() {
    // Rust 2024：set_var unsafe（进程级全局态）。
    unsafe {
        std::env::set_var("ZW_ORTHO_INTRINSIC_VERTICAL", "0");
    }
    let html = r#"<html><body style="font-size:16px;line-height:1.25;margin:0"><div id="ib" style="display:inline-block"><p id="p1" style="writing-mode:vertical-rl;margin:1em 0">Sentence&nbsp;before.</p></div></body></html>"#;
    let doc = zero_dom::parse_html(html);
    let mut sys = zero_style_system::StyleSystem::new();
    sys.set_viewport(800.0, 600.0);
    let styles = sys.compute_styles(&doc, &[]);
    let mut engine = LayoutEngine::new(800.0, 600.0);
    let r = engine.compute(&doc, &styles);

    let ib = find_by_id(&r.root, "ib", &doc).expect("inline-block 容器在树");
    assert!(
        (ib.width - 137.6).abs() < 0.5,
        "kill-switch 下容器应停留水平文本 advance 口径 137.6（修复前病理域：estimate 逐字和），实得 {}",
        ib.width
    );
}
