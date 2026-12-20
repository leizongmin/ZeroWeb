//! R5467 挂账⑦ 修复 kill-switch 钉：`ZW_VIV_SIZING=0` 关闭 5.4b 臂
//!（`shrink_vertical_stretched_inline_extents`，含本刀扩展的含元素子 inline 清臂）
//! 后，span>br 域回落交换帧 stretch 泄漏（物理高=容器可用深，以「显著大于 strut」
//! 为病理签名；taffy 内部值不精确锚定）。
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
fn kill_switch_reverts_nested_br_domain_to_stretch_leak() {
    // Rust 2024：set_var unsafe（进程级全局态）。
    unsafe {
        std::env::set_var("ZW_VIV_SIZING", "0");
    }
    let html = r#"<html><body style="margin:0"><div><p id="p" style="writing-mode:vertical-rl;margin:0;font-size:16px;line-height:1.25"><span id="s">a<br>b</span></p></div></body></html>"#;
    let doc = zero_dom::parse_html(html);
    let mut sys = zero_style_system::StyleSystem::new();
    sys.set_viewport(800.0, 600.0);
    let styles = sys.compute_styles(&doc, &[]);
    let mut engine = LayoutEngine::new(800.0, 600.0);
    let r = engine.compute(&doc, &styles);

    let s = find_by_id(&r.root, "s", &doc).expect("span 盒在树");
    assert!(
        s.height > 400.0,
        "kill-switch 下 span>br 应回落交换帧 stretch 泄漏（显著大于 strut 20＝修复前病理域），实得 {}",
        s.height
    );
}
