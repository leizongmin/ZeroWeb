//! R5472 正交 float 行内轴 inf 塌陷 heal 主钉（WPT block-flow-direction-vrl-006/
//! srl-046 同构案体：htb body 下 float vertical-rl BFC 根，蓝底 border 1em，4 个
//! 单行竖排文本子）。病理：taffy 交换帧对 CB（body 高 indefinite → 可用行内空间
//! 无穷）行内轴 stretch → 浮子 h=inf、子 h=inf。修后（vertical_block_flow.rs
//! walk_vertical_float ①'）：
//! - 浮子 shrink-to-fit：max 用 IFC 实测 content_height（列深 max-content 代理），
//!   h = max_child_outer + 纵向 frame（css-writing-modes-3 §7.3 + CSS2 §10.3.5）；
//! - 子 fill：块级 in-flow inf 子 h = 浮子新行内尺寸（css-writing-modes-3 §7.1），
//!   content_height 同步。
//!
//! 断言用相对恒等（字体无关）：测试进程回退字体列深与 runner Ahem 分叉
//!（R5471 教训），钉结构关系不钉绝对列深。
#[test]
fn r5472_orthogonal_float_shrink_to_fit_and_child_fill() {
    fn compute(html: &str) -> zero_layout_engine::LayoutResult {
        let doc: zero_dom::Document = zero_dom::parse_html(html);
        let mut sys = zero_style_system::StyleSystem::new();
        sys.set_viewport(800.0_f64, 600.0);
        let styles = sys.compute_styles(&doc, &[]);
        let mut engine = zero_layout_engine::LayoutEngine::new(800.0, 600.0);
        engine.compute(&doc, &styles)
    }
    fn box_of<'a>(
        doc: &'a zero_dom::Document,
        id: &str,
        r: &'a zero_layout_engine::LayoutResult,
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

    let html = r#"<html><body><div id="float" style="float:left;writing-mode:vertical-rl;border-top:20px solid blue;border-bottom:20px solid blue;border-left:20px solid blue"><div id="c1">eeee&nbsp;&nbsp;</div><div id="c2">f&nbsp; g&nbsp;&nbsp;</div><div id="c3">h&nbsp; j&nbsp;&nbsp;</div><div id="c4">kkkkkkk</div></div></body></html>"#;
    let doc: zero_dom::Document = zero_dom::parse_html(html);
    let r = compute(html);

    let float = box_of(&doc, "float", &r);
    assert!(
        float.height.is_finite(),
        "浮子 h 应有限（heal 前 inf），实得 {}",
        float.height
    );
    let frame_v = float.border_top + float.border_bottom + float.padding_top + float.padding_bottom;
    assert_eq!(frame_v, 40.0, "纵向 frame = 上下 border 20+20");
    assert!(
        (float.height - (float.content_height + frame_v)).abs() < 0.5,
        "浮子 shrink-to-fit：h = content_height + frame_v（{} vs {}+{frame_v}）",
        float.height,
        float.content_height
    );
    assert!(float.content_height > 0.0, "浮子 content_height 应为实测列深，非 0");

    let content_inline = float.content_height;
    for id in ["c1", "c2", "c3", "c4"] {
        let c = box_of(&doc, id, &r);
        assert!(
            c.height.is_finite(),
            "子 {id} h 应有限（heal 前 inf），实得 {}",
            c.height
        );
        let child_frame_raw = c.border_top + c.border_bottom + c.padding_top + c.padding_bottom;
        // taffy unbounded 域 border/padding NaN junk 与主代码 fill 同口径防护。
        let child_frame = if child_frame_raw.is_finite() {
            child_frame_raw
        } else {
            0.0
        };
        assert!(
            (c.height + c.margin_top + c.margin_bottom - content_inline).abs() < 0.5,
            "子 {id} fill：outer = 浮子行内尺寸 {content_inline}，实得 {}",
            c.height + c.margin_top + c.margin_bottom
        );
        assert!(
            (c.content_height - (c.height - child_frame)).abs() < 0.5,
            "子 {id} content_height 与盒高-frame 恒等（{} vs {}-{child_frame}；bt={} bb={} pt={} pb={}）",
            c.content_height,
            c.height,
            c.border_top,
            c.border_bottom,
            c.padding_top,
            c.padding_bottom
        );
    }
}
