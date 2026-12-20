//! R5467 缺陷 2¹³ kill-switch 钉：`ZW_IMG_ATOM_BORDER_BOX=0` 关闭 border-box extra
//!（content-box 旧行为），「收集/重测不同源」病理复现——竖排原子 extent 读裸 CSS
//! 60×24 而绘制盒 taffy 终盒 68×32（侦察轮 6 input-atomic 68×24 vs 66×32 签名）。
//!
//! env 进程级单读域（R3858/R5152 教训）：独立 bin，test 起点先设 env 再布局。

#[test]
fn kill_switch_restores_content_box_split() {
    // Rust 2024：set_var unsafe（进程级全局态）。
    unsafe {
        std::env::set_var("ZW_IMG_ATOM_BORDER_BOX", "0");
    }
    let html = r#"<html><body style="margin:0"><p id="p" style="writing-mode:vertical-rl;margin:0;font-size:16px;line-height:1.25"><input id="in" style="width:60px;height:24px"></p></body></html>"#;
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
    let p = find_by_id(&r.root, "p", &doc).expect("容器在树");
    assert!(
        (p.width - 68.0).abs() < 0.5 && (p.height - 24.0).abs() < 0.5,
        "kill 后应复现分裂签名 68×24（extent 读裸 CSS 高 24；绘制盒仍 68×32），实得 {}x{}",
        p.width,
        p.height
    );
    let input = p.children.first().expect("input 盒在列");
    assert!(
        (input.width - 68.0).abs() < 0.5 && (input.height - 32.0).abs() < 0.5,
        "kill 后绘制盒仍 68×32（taffy 层不受本开关影响），实得 {}x{}",
        input.width,
        input.height
    );
}
