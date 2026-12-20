//! R5475 kill-switch 钉：`ZW_ORTHO_VFIX=0` 关闭 fix_orthogonal_forward_stretch 后
//! 复现旧病理（交换帧 taffy 把 vertical 父下 htb 子 auto 行内轴＝物理高拉到父
//! 传导值 junk——mid h=body content width、outer h 同链拉伸、body 残撑）。单 test
//! 串行 set_var 复现（R5473/R5474 kill bin 同式）。
#[test]
fn r5475_kill_switch_restores_taffy_stretch_junk() {
    // 保存/恢复进程级 env，避免污染同 bin 其他测试（本 bin 单 test）。
    unsafe { std::env::set_var("ZW_ORTHO_VFIX", "0") };
    let html = r#"<html style="margin:0;padding:0"><body style="margin:0;padding:0"><div id="outer" style="writing-mode:vertical-lr"><div id="mid" style="writing-mode:horizontal-tb"><div id="inner" style="writing-mode:vertical-rl;height:100px">&nbsp;</div></div></div></body></html>"#;
    let doc: zero_dom::Document = zero_dom::parse_html(html);
    let mut sys = zero_style_system::StyleSystem::new();
    sys.set_viewport(800.0_f64, 600.0);
    let styles = sys.compute_styles(&doc, &[]);
    let mut engine = zero_layout_engine::LayoutEngine::new(800.0, 600.0);
    let r = engine.compute(&doc, &styles);
    unsafe { std::env::remove_var("ZW_ORTHO_VFIX") };

    fn box_of<'a>(
        doc: &'a zero_dom::Document,
        r: &'a zero_layout_engine::LayoutResult,
        id: &str,
    ) -> &'a zero_layout_engine::types::LayoutBox {
        fn walk<'a>(
            b: &'a zero_layout_engine::types::LayoutBox,
            doc: &zero_dom::Document,
            id: &str,
            out: &mut Option<&'a zero_layout_engine::types::LayoutBox>,
        ) {
            if out.is_none()
                && b.node_id
                    .is_some_and(|nid| doc.get_attribute(nid, "id").as_deref() == Some(id))
            {
                *out = Some(b);
            }
            for c in &b.children {
                walk(c, doc, id, out);
            }
        }
        let mut out = None;
        walk(&r.root, doc, id, &mut out);
        out.unwrap_or_else(|| panic!("box {id} 不在树"))
    }

    // 旧径（taffy stretch junk）：mid h = body content width 800，outer h 同链
    // 拉伸 800，body 残撑 800（heal 后全 100）。
    let mid = box_of(&doc, &r, "mid");
    assert_eq!(mid.height, 800.0, "kill 后旧径 mid h＝传导 junk 800（heal 后 100）");
    let outer = box_of(&doc, &r, "outer");
    assert_eq!(outer.height, 800.0, "kill 后旧径 outer h＝链拉伸 800（heal 后 100）");
    let body = &r.root.children.last().expect("body 在树");
    assert_eq!(body.height, 800.0, "kill 后旧径 body 残撑 800（heal 后 100）");
}
