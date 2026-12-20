//! R5467 缺陷 2¹⁷ kill-switch 守卫：`ZW_MIXED_EXTENT=0` 关臂后纯文本 auto 叶
//! 回旧径（taffy 交换帧 fill 值 800 直通，20×800 junk 签名）——证明钉测试红
//! 来自本臂而非上游既有行为。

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
fn kill_switch_restores_junk_signature() {
    // SAFETY: 测试进程内单次设置进程级 kill 开关；env 在臂入口单读域，
    // 测试 bin 内无并发读者（R3858/R5152 env 进程级单读域惯例）。
    unsafe { std::env::set_var("ZW_MIXED_EXTENT", "0") };
    let html = r#"<html><body style="margin:0"><div id="p" style="writing-mode:vertical-rl;margin:0;font-size:16px;line-height:1.25"><div id="d" style="background:#eee">文本内容测试</div></div></body></html>"#;
    let doc = zero_dom::parse_html(html);
    let mut sys = zero_style_system::StyleSystem::new();
    sys.set_viewport(800.0, 600.0);
    let styles = sys.compute_styles(&doc, &[]);
    let mut engine = LayoutEngine::new(800.0, 600.0);
    let r = engine.compute(&doc, &styles);
    let d = find_by_id(&r.root, "d", &doc).expect("叶容器在树");
    assert!(
        (d.height - 800.0).abs() < 0.5,
        "kill 后应回旧径 junk 签名 20×800（直通），实得 {}x{}",
        d.width,
        d.height
    );
    // SAFETY: 同上，恢复默认臂开状态避免进程级串扰。
    unsafe { std::env::remove_var("ZW_MIXED_EXTENT") };
}
