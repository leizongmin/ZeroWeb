//! R5467 缺陷 2¹² kill-switch 钉：`ZW_ORTHO_PCT_AXIS=0` 关闭交换前轴映射预解析，
//! 交换帧 junk 复现（img height:50% 竖排 auto p → taffy 对可用空间解析 400，
//! 侦察轮 6 oracle 定量 400 vs 0 的病理签名），证明钉测的是本缺陷臂。
//!
//! env 进程级单读域（R3858/R5152 教训）：独立 bin，test 起点先设 env 再布局。

#[test]
fn kill_switch_restores_junk() {
    // Rust 2024：set_var unsafe（进程级全局态）。
    unsafe {
        std::env::set_var("ZW_ORTHO_PCT_AXIS", "0");
    }
    let html = r#"<html><body style="margin:0"><div style="height:300px"><p id="p" style="writing-mode:vertical-rl;margin:0;font-size:16px;line-height:1.25"><img id="img" style="width:40px;height:50%"></p></div></body></html>"#;
    let doc = zero_dom::parse_html(html);
    let mut sys = zero_style_system::StyleSystem::new();
    sys.set_viewport(800.0, 600.0);
    let styles = sys.compute_styles(&doc, &[]);
    let mut engine = zero_layout_engine::LayoutEngine::new(800.0, 600.0);
    let r = engine.compute(&doc, &styles);
    fn find_by_id<'a>(
        b: &'a zero_layout_engine::types::LayoutBox,
        id: &str,
        doc: &zero_dom::Document,
    ) -> Option<&'a zero_layout_engine::types::LayoutBox> {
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
    let img = find_by_id(&r.root, "img", &doc).expect("img 盒在树");
    assert!(
        (img.width - 40.0).abs() < 0.5 && (img.height - 400.0).abs() < 0.5,
        "kill 后应复现交换帧 junk 40×400（50%×ICB 宽 800；侦察轮 6 病理签名），实得 {}x{}",
        img.width,
        img.height
    );
}
