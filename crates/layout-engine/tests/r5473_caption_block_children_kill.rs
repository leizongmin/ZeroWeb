//! R5473 kill-switch 钉：`ZW_CAPTION_VBLOCK=0` 关闭 layout_vertical_caption_with_
//! block_children 后复现旧病理（空网格 shrink_table_to_block_content 按 htb 语义
//! 收缩——cap 块轴 extent 塌单列、vrl 子列左起向右堆方向反）。单 test 串行
//! set_var 复现（R5472 kill bin 同式）。
#[test]
fn r5473_kill_switch_restores_htb_shrink_pathology() {
    // 保存/恢复进程级 env，避免污染同 bin 其他测试（本 bin 单 test）。
    unsafe { std::env::set_var("ZW_CAPTION_VBLOCK", "0") };
    let html = r#"<html><body style="margin:0"><div id="cap" style="display:table-caption;writing-mode:vertical-rl"><div id="s1" style="width:20px;height:100px;background:blue">AAAA</div><div id="s2" style="width:20px;height:100px;background:blue">BBBB</div><div id="s3" style="width:20px;height:100px;background:blue">CCCC</div></div></body></html>"#;
    let doc: zero_dom::Document = zero_dom::parse_html(html);
    let mut sys = zero_style_system::StyleSystem::new();
    sys.set_viewport(800.0_f64, 600.0);
    let styles = sys.compute_styles(&doc, &[]);
    let mut engine = zero_layout_engine::LayoutEngine::new(800.0, 600.0);
    let r = engine.compute(&doc, &styles);
    unsafe { std::env::remove_var("ZW_CAPTION_VBLOCK") };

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

    let cap = box_of(&doc, &r, "cap");
    // 旧径（htb shrink）：cap 块轴 extent 塌单列 20（修复后 60）。
    assert_eq!(cap.width, 20.0, "kill 后旧径 cap 块轴 extent 塌单列（heal 后 60）");
    // 旧径：vrl 子列左起向右堆，方向反（修复后 s1 x=40 右起左堆）。
    let s1 = box_of(&doc, &r, "s1");
    assert_eq!(s1.x, 0.0, "kill 后旧径首子 x=0 左起（heal 后 40）");
}
