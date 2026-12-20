//! R5480 kill-switch 钉：`ZW_ORTHO_WFIX=0` 关闭 fix_orthogonal_cross_width_stretch
//! 后复现旧病理（交换帧 taffy fill 环——parent w=784 body 传导 junk、orth/outer
//! w=79 互拉环）。单 test 串行 set_var 复现（R5473/R5474/R5475 kill bin 同式）。
#[test]
fn r5480_kill_switch_restores_cross_width_junk() {
    // 保存/恢复进程级 env，避免污染同 bin 其他测试（本 bin 单 test）。
    unsafe { std::env::set_var("ZW_ORTHO_WFIX", "0") };
    let html = r#"<html style="margin:0;padding:0"><body style="margin:0;padding:0"><div id="outer" style="writing-mode:vertical-lr"><div id="orth" style="writing-mode:horizontal-tb"><div id="parent" style="height:79px;overflow:auto"><div id="content" style="width:10px;height:80px"></div></div></div></div></body></html>"#;
    let doc: zero_dom::Document = zero_dom::parse_html(html);
    let mut sys = zero_style_system::StyleSystem::new();
    sys.set_viewport(800.0_f64, 600.0);
    let styles = sys.compute_styles(&doc, &[]);
    let mut engine = zero_layout_engine::LayoutEngine::new(800.0, 600.0);
    let r = engine.compute(&doc, &styles);
    unsafe { std::env::remove_var("ZW_ORTHO_WFIX") };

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

    // 旧径（taffy fill 环 junk）：parent w=800（fixture body margin 0＝ICB 全宽）、
    // orth/outer w=79（heal 后全 10）。
    let parent = box_of(&doc, &r, "parent");
    assert_eq!(parent.width, 800.0, "kill 后旧径 parent w＝传导 junk 800（heal 后 10）");
    let orth = box_of(&doc, &r, "orth");
    assert_eq!(orth.width, 79.0, "kill 后旧径 orth w＝fill 环 79（heal 后 10）");
    let outer = box_of(&doc, &r, "outer");
    assert_eq!(outer.width, 79.0, "kill 后旧径 outer w＝环值 79（heal 后 10）");
}
