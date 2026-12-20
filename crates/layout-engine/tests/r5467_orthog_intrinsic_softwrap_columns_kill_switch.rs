//! R5467 缺陷 2‴ 修复 kill-switch 钉：`ZW_ORTHO_INTRINSIC_VERTICAL=0` 时定深软换域
//! 回落旧水平文本 advance 口径——容器宽显著大于折列值（estimate 逐字和 ~200 域 vs
//! 修复域 80，不精确锚定空格 estimate 常数，以「显著大于 4 列 80」为病理签名）。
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
fn kill_switch_reverts_soft_wrap_container_to_advance_sum_domain() {
    // Rust 2024：set_var unsafe（进程级全局态）。
    unsafe {
        std::env::set_var("ZW_ORTHO_INTRINSIC_VERTICAL", "0");
    }
    let html = r#"<html><body style="margin:0"><div id="ib" style="display:inline-block"><p id="p" style="writing-mode:vertical-rl;height:40px;margin:0;font-size:16px;line-height:1.25">Hello World Example Text</p></div></body></html>"#;
    let doc = zero_dom::parse_html(html);
    let mut sys = zero_style_system::StyleSystem::new();
    sys.set_viewport(800.0, 600.0);
    let styles = sys.compute_styles(&doc, &[]);
    let mut engine = LayoutEngine::new(800.0, 600.0);
    let r = engine.compute(&doc, &styles);

    let ib = find_by_id(&r.root, "ib", &doc).expect("inline-block 容器在树");
    assert!(
        ib.width > 100.0,
        "kill-switch 下容器应回落水平 advance 口径（estimate 逐字和，显著大于 4 列 80；2′ 前病理域同族），实得 {}",
        ib.width
    );
}
