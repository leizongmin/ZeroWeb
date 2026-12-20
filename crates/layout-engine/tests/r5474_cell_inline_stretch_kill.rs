//! R5474 kill-switch 钉：`ZW_CELL_VFIX=0` 关闭 fix_vertical_table_cell_inline_
//! stretch 后复现旧病理（taffy 匿名块包装层 vs cell htb 帧错配行内轴 stretch
//! junk——子 h = CB 行内 content + 自身纵向 frame 双计 h=220=180+40、ch=180，
//! cell 被 junk 撑 220）。单 test 串行 set_var 复现（R5473 kill bin 同式）。
#[test]
fn r5474_kill_switch_restores_taffy_stretch_junk() {
    // 保存/恢复进程级 env，避免污染同 bin 其他测试（本 bin 单 test）。
    unsafe { std::env::set_var("ZW_CELL_VFIX", "0") };
    let html = r#"<html><body style="margin:0"><div id="cell" style="display:table-cell;writing-mode:vertical-lr;height:180px"><div id="s1" style="width:20px;border-top:20px solid #00f;border-bottom:20px solid #00f;background:blue">AAAA</div></div></body></html>"#;
    let doc: zero_dom::Document = zero_dom::parse_html(html);
    let mut sys = zero_style_system::StyleSystem::new();
    sys.set_viewport(800.0_f64, 600.0);
    let styles = sys.compute_styles(&doc, &[]);
    let mut engine = zero_layout_engine::LayoutEngine::new(800.0, 600.0);
    let r = engine.compute(&doc, &styles);
    unsafe { std::env::remove_var("ZW_CELL_VFIX") };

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

    let s1 = box_of(&doc, &r, "s1");
    // 旧径（taffy stretch junk）：子 h 双计 180 CB 行内 content + 40 frame
    //（修复后 180/ch=140）。
    assert_eq!(s1.height, 220.0, "kill 后旧径子 h 双计 180+40（heal 后 180）");
    assert_eq!(s1.content_height, 180.0, "kill 后旧径子 ch=180（heal 后 140）");
    let cell = box_of(&doc, &r, "cell");
    assert_eq!(cell.height, 220.0, "kill 后旧径 cell 被 junk 撑 220（heal 后 180）");
}
