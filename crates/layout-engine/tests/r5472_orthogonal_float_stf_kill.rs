//! R5472 kill-switch 回退锚（独立测试进程、单 test 串行——进程内 set_var
//! 与并行单测互踩，R3858/R5470/R5471 教训）。
//! `ZW_ORTHO_FLOAT_STF=0`（①' 回退）：正交 float 行内轴塌陷 heal 消失——
//! 浮子与块级子复现 h=inf（WPT vrl-006 修复前实态）。主态真值见
//! r5472_orthogonal_float_stf.rs。
#[test]
fn kill_switch_restores_pre_r5472_inf_collapse() {
    fn compute(html: &str) -> zero_layout_engine::LayoutResult {
        let doc: zero_dom::Document = zero_dom::parse_html(html);
        let mut sys = zero_style_system::StyleSystem::new();
        sys.set_viewport(800.0_f64, 600.0);
        let styles = sys.compute_styles(&doc, &[]);
        let mut engine = zero_layout_engine::LayoutEngine::new(800.0, 600.0);
        engine.compute(&doc, &styles)
    }
    fn box_h_of(doc: &zero_dom::Document, id: &str, r: &zero_layout_engine::LayoutResult) -> f32 {
        fn walk(b: &zero_layout_engine::types::LayoutBox, doc: &zero_dom::Document, id: &str, out: &mut Option<f32>) {
            if out.is_none()
                && b.node_id
                    .is_some_and(|nid| doc.get_attribute(nid, "id").as_deref() == Some(id))
            {
                *out = Some(b.height);
            }
            for c in &b.children {
                walk(c, doc, id, out);
            }
        }
        let mut out = None;
        walk(&r.root, doc, id, &mut out);
        out.unwrap_or_else(|| panic!("box {id} 不在树"))
    }

    unsafe { std::env::set_var("ZW_ORTHO_FLOAT_STF", "0") };
    let html = r#"<html><body><div id="float" style="float:left;writing-mode:vertical-rl;border-top:20px solid blue;border-bottom:20px solid blue;border-left:20px solid blue"><div id="c1">eeee&nbsp;&nbsp;</div><div id="c2">kkkkkkk</div></div></body></html>"#;
    let doc: zero_dom::Document = zero_dom::parse_html(html);
    let r = compute(html);
    let float_h = box_h_of(&doc, "float", &r);
    let c1_h = box_h_of(&doc, "c1", &r);
    assert!(
        float_h.is_infinite(),
        "kill ORTHO_FLOAT_STF=0：浮子复现 h=inf，实得 {float_h}"
    );
    assert!(c1_h.is_infinite(), "kill ORTHO_FLOAT_STF=0：子复现 h=inf，实得 {c1_h}");
    // 清理：恢复主态旗标（防同进程后续干扰；本 bin 单 test 无后续，防御性）。
    unsafe { std::env::remove_var("ZW_ORTHO_FLOAT_STF") };
}
