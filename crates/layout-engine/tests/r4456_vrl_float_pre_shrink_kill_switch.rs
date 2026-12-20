//! R4456 kill-switch 钉（独立测试 bin 防环境变量竞态）：`ZW_VRL_FLOAT_STF_PRE=0`
//! 时前置收缩臂关闭——step 5 earliest-fit 以 taffy 转置放置宽步进（≠收缩宽 100），
//! 相邻 float 重叠（旧链病理，R5368 域门遗留；真案文本形同根呈现为 y 阶梯）。

use zero_layout_engine::LayoutEngine;

fn floats<'a>(
    b: &'a zero_layout_engine::types::LayoutBox,
    doc: &zero_dom::Document,
) -> Vec<&'a zero_layout_engine::types::LayoutBox> {
    let mut hit = Vec::new();
    if b.node_id
        .is_some_and(|nid| doc.get_attribute(nid, "class").as_deref() == Some("f"))
    {
        hit.push(b);
    }
    for c in &b.children {
        hit.extend(floats(c, doc));
    }
    hit
}

fn assert_close(label: &str, got: f32, want: f32) {
    assert!((got - want).abs() < 0.5, "{label}: got {got}, want {want}");
}

#[test]
fn r4456_vrl_float_pre_shrink_kill_switch_off() {
    // SAFETY: 测试进程单线程初始化前设 env，kill-switch 直读 env（先例 2¹⁰/2¹⁴/2¹⁵）。
    unsafe { std::env::set_var("ZW_VRL_FLOAT_STF_PRE", "0") };
    const COL: &str = r#"<div style="width:20px;height:120px;background:navy"></div>"#;
    let float = format!(
        r#"<div class="f" style="float:left;writing-mode:vertical-rl;border-top:20px solid blue;border-left:20px solid blue;border-bottom:20px solid blue">{}</div>"#,
        COL.repeat(4)
    );
    let html = format!(r#"<html><body style="margin:0">{f}{f}{f}{f}</body></html>"#, f = float);
    let doc = zero_dom::parse_html(&html);
    let mut sys = zero_style_system::StyleSystem::new();
    sys.set_viewport(800.0_f64, 600.0);
    let styles = sys.compute_styles(&doc, &[]);
    let mut engine = LayoutEngine::new(800.0, 600.0);
    let r = engine.compute(&doc, &styles);

    let fs = floats(&r.root, &doc);
    assert_eq!(fs.len(), 4, "4 个 float 在树");
    // 旧链（2026-12-05 实测 ks-diag）：step 5 earliest-fit 以 taffy 转置放置宽 60 步进
    // → 相邻 float 重叠 40px（0-100/60-160/…）；5.5 shrink_vertical_blocks_to_content
    // 事后把 w 缩到 100 但无人重锚 x——放置宽≠收缩宽病理在本形的呈现（真案 vrl-006
    // 文本形同根呈现为 y 阶梯）。臂开形对照：x 步进 100 无重叠（见主钉测试 ②）。
    for (i, f) in fs.iter().enumerate() {
        assert_close(&format!("ks f{i} x (旧链步进 60)"), f.x, 60.0 * i as f32);
        assert_close(&format!("ks f{i} y (齐平)"), f.y, 0.0);
        assert_close(&format!("ks f{i} w (5.5 事后缩)"), f.width, 100.0);
    }
}
