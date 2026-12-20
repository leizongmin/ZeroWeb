//! R4457 kill-switch 钉（独立测试 bin 防环境变量竞态）：`ZW_VERT_FLOAT_COL=0`
//! 时列模型臂关闭——旧链 float 走 htb earliest-fit 横向路径：全叠 content 右缘
//! 单列（x=300、y 齐平）、容器 extent 不收缩（w=400=Σ 全浮；臂开形对照见
//! r4457_vert_float_col_tests.rs ①）。

use zero_layout_engine::LayoutEngine;

fn container<'a>(
    b: &'a zero_layout_engine::types::LayoutBox,
    doc: &zero_dom::Document,
) -> Option<&'a zero_layout_engine::types::LayoutBox> {
    if b.node_id
        .is_some_and(|nid| doc.get_attribute(nid, "class").as_deref() == Some("c"))
    {
        return Some(b);
    }
    for c in &b.children {
        if let Some(hit) = container(c, doc) {
            return Some(hit);
        }
    }
    None
}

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
fn r4457_vert_float_col_kill_switch_off() {
    // SAFETY: 测试进程单线程初始化前设 env，kill-switch 直读 env（先例 2¹⁰/2¹⁴/2¹⁵）。
    unsafe { std::env::set_var("ZW_VERT_FLOAT_COL", "0") };
    let f = r#"<div class="f" style="float:left;width:100px;height:100px;background:red"></div>"#;
    let html = format!(
        r#"<html><body style="margin:0"><div class="c" style="height:299px;writing-mode:vertical-rl">{0}{0}{0}{0}</div></body></html>"#,
        f,
    );
    let doc = zero_dom::parse_html(&html);
    let mut sys = zero_style_system::StyleSystem::new();
    sys.set_viewport(800.0_f64, 600.0);
    let styles = sys.compute_styles(&doc, &[]);
    let mut engine = LayoutEngine::new(800.0, 600.0);
    let r = engine.compute(&doc, &styles);

    let fs = floats(&r.root, &doc);
    assert_eq!(fs.len(), 4, "4 个 float 在树");
    // 旧链（2026-12-05 实测）：earliest-fit 全部判「放不下」叠 content 右缘
    // x=300（容器 Σ 宽 400 − 浮宽 100），y 齐平无换列；5.5 事后缩 w=400 已无人
    // 重锚。臂开形对照：右→左两列 x=100/0、y 阶梯 0/100（主钉测试 ①）。
    for (i, f) in fs.iter().enumerate() {
        assert_close(&format!("ks i{i} x（旧链全叠右缘）"), f.x, 300.0);
        assert_close(&format!("ks i{i} y（齐平无换列）"), f.y, 0.0);
    }
    let d = container(&r.root, &doc).expect("容器 div 不在树");
    assert_close("ks 容器 extent（Σ 全浮不缩）", d.width, 400.0);
}
