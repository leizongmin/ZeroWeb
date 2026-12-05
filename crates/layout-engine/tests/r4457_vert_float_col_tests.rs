//! R4457：vertical 容器（vrl/vlr）内 float 子的列模型定位。
//!
//! spec（css-writing-modes-3 §7.1 + CSS2 §9.5.1 轴映射）：vrl/vlr 容器内 float
//! 沿容器行内轴（=容器 block 轴正交的维度）堆列：列内沿容器块轴方向累积
//!（left → 行内起点侧向下/右下，right → 行内终点侧向上/左上），列内放不下换列，
//! 列序恒按容器块轴方向（vrl 右→左、vlr 左→右）；容器块轴跨度 shrink-to-fit
//! ＝ 实际列数 × 列宽。chrome oracle 四象限实证
//!（/tmp/zw-p4443/oracle-float/fc002{,r,vlr,vlrr}.html，2026-12-05，
//! content-rel：vrl+left i0=(100,0)/i1=(100,100)/i2=(0,0)/i3=(0,100)；
//! vrl+right i0=(100,199)/i1=(100,99)；vlr+left i0=(0,0)/i2=(100,0)；
//! vlr+right i0=(0,199)/i2=(100,199)；容器 d=0x0x200x299）。
//!
//! 修码：`layout_floats_in_vertical_container`（float_positioning.rs，step 5 前置
/// 臂，两趟列模型）——旧链 float 走 htb earliest-fit 横向路径，全叠 content 右缘
/// 单列无换列、容器 extent 不收缩（w=400=Σ 全浮）。kill-switch
/// `ZW_VERT_FLOAT_COL=0`（见 r4457_vert_float_col_kill_switch.rs）。
use zero_layout_engine::{LayoutEngine, LayoutResult};

fn compute(html: &str) -> (zero_dom::Document, LayoutResult) {
    let doc = zero_dom::parse_html(html);
    let mut sys = zero_style_system::StyleSystem::new();
    sys.set_viewport(800.0_f64, 600.0);
    let styles = sys.compute_styles(&doc, &[]);
    let mut engine = LayoutEngine::new(800.0, 600.0);
    let r = engine.compute(&doc, &styles);
    (doc, r)
}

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

const F: &str = r#"<div class="f" style="float:{side};width:100px;height:100px;background:red"></div>"#;

/// oracle 形（fc-002：299 高容器 × 4 个 100 浮子 → 2 列，每列 2 个）。
fn col_html(wm: &str, side: &str) -> String {
    let f = |s: &str| F.replace("{side}", s);
    format!(
        r#"<html><body style="margin:0"><div class="c" style="height:299px;writing-mode:{wm}">{0}{1}{2}{3}</div></body></html>"#,
        f(side),
        f(side),
        f(side),
        f(side),
    )
}

/// ① oracle vrl+left（fc002.html）：行内起点侧向下堆叠——首列贴 content 右缘
///（vrl 块轴右→左），列内 y 自顶向下；i2/i3 溢出换次列（x=0）。容器 extent
/// shrink-to-fit = 2 列 × 100 = 200（旧链 w=400 Σ 全浮不缩）。
#[test]
fn r4457_vrl_left_two_columns() {
    let (doc, r) = compute(&col_html("vertical-rl", "left"));
    let fs = floats(&r.root, &doc);
    assert_eq!(fs.len(), 4, "4 个 float 在树");
    let want = [(100.0, 0.0), (100.0, 100.0), (0.0, 0.0), (0.0, 100.0)];
    for (i, f) in fs.iter().enumerate() {
        assert_close(&format!("vrl-left i{i} x"), f.x, want[i].0);
        assert_close(&format!("vrl-left i{i} y"), f.y, want[i].1);
    }
    let d = container(&r.root, &doc).expect("容器 div 不在树");
    assert_close("vrl-left 容器 extent（2 列×100）", d.width, 200.0);
}

/// ② oracle vrl+right（fc002r.html）：行内终点侧向上堆叠——列内 y 自容器 content
/// 底（299）向上累积（i0 y=199、i1 y=99），列序同 vrl 右→左。
#[test]
fn r4457_vrl_right_two_columns() {
    let (doc, r) = compute(&col_html("vertical-rl", "right"));
    let fs = floats(&r.root, &doc);
    assert_eq!(fs.len(), 4, "4 个 float 在树");
    let want = [(100.0, 199.0), (100.0, 99.0), (0.0, 199.0), (0.0, 99.0)];
    for (i, f) in fs.iter().enumerate() {
        assert_close(&format!("vrl-right i{i} x"), f.x, want[i].0);
        assert_close(&format!("vrl-right i{i} y"), f.y, want[i].1);
    }
    let d = container(&r.root, &doc).expect("容器 div 不在树");
    assert_close("vrl-right 容器 extent（2 列×100）", d.width, 200.0);
}

/// ③ oracle vlr+left（fc002vlr.html）：列序镜像 vlr 左→右——首列 x=0、次列 x=100，
/// 列内 y 自顶向下与 ① 同。
#[test]
fn r4457_vlr_left_two_columns() {
    let (doc, r) = compute(&col_html("vertical-lr", "left"));
    let fs = floats(&r.root, &doc);
    assert_eq!(fs.len(), 4, "4 个 float 在树");
    let want = [(0.0, 0.0), (0.0, 100.0), (100.0, 0.0), (100.0, 100.0)];
    for (i, f) in fs.iter().enumerate() {
        assert_close(&format!("vlr-left i{i} x"), f.x, want[i].0);
        assert_close(&format!("vlr-left i{i} y"), f.y, want[i].1);
    }
    let d = container(&r.root, &doc).expect("容器 div 不在树");
    assert_close("vlr-left 容器 extent（2 列×100）", d.width, 200.0);
}

/// ④ oracle vlr+right（fc002vlrr.html）：vlr 镜像 + right 侧向上堆叠（y=199/99）。
#[test]
fn r4457_vlr_right_two_columns() {
    let (doc, r) = compute(&col_html("vertical-lr", "right"));
    let fs = floats(&r.root, &doc);
    assert_eq!(fs.len(), 4, "4 个 float 在树");
    let want = [(0.0, 199.0), (0.0, 99.0), (100.0, 199.0), (100.0, 99.0)];
    for (i, f) in fs.iter().enumerate() {
        assert_close(&format!("vlr-right i{i} x"), f.x, want[i].0);
        assert_close(&format!("vlr-right i{i} y"), f.y, want[i].1);
    }
    let d = container(&r.root, &doc).expect("容器 div 不在树");
    assert_close("vlr-right 容器 extent（2 列×100）", d.width, 200.0);
}

/// ⑤ 不换列形（容器 400 高 = 4×100 全容）：单列，vrl 首列贴 content 右缘
///（x = 100−100 = 0），列内 y 0/100/200/300 齐步；extent = 1 列 × 100。
#[test]
fn r4457_single_column_no_break() {
    let f = F.replace("{side}", "left");
    let html = format!(
        r#"<html><body style="margin:0"><div class="c" style="height:400px;writing-mode:vertical-rl">{0}{0}{0}{0}</div></body></html>"#,
        f,
    );
    let (doc, r) = compute(&html);
    let fs = floats(&r.root, &doc);
    assert_eq!(fs.len(), 4, "4 个 float 在树");
    for (i, f) in fs.iter().enumerate() {
        assert_close(&format!("single-col i{i} x（单列贴右缘）"), f.x, 0.0);
        assert_close(&format!("single-col i{i} y"), f.y, 100.0 * i as f32);
    }
    let d = container(&r.root, &doc).expect("容器 div 不在树");
    assert_close("single-col 容器 extent（1 列×100）", d.width, 100.0);
}

/// ⑥ htb 容器 noop 控制：臂域门（writing-mode vrl/vlr）外零扰动——htb 标准 float
/// 横向邻接（800 宽容器容得下 4×100：x=100i、y 齐平）保持，容器 auto 宽不收缩
///（extent 写回仅 vertical 域）。
#[test]
fn r4457_htb_container_noop() {
    let f = F.replace("{side}", "left");
    let html = format!(
        r#"<html><body style="margin:0"><div class="c" style="height:299px">{0}{0}{0}{0}</div></body></html>"#,
        f,
    );
    let (doc, r) = compute(&html);
    let fs = floats(&r.root, &doc);
    assert_eq!(fs.len(), 4, "4 个 float 在树");
    for (i, f) in fs.iter().enumerate() {
        assert_close(&format!("htb i{i} x（htb float 横向邻接）"), f.x, 100.0 * i as f32);
        assert_close(&format!("htb i{i} y"), f.y, 0.0);
    }
    let d = container(&r.root, &doc).expect("容器 div 不在树");
    assert_close("htb 容器 auto 宽（不收缩）", d.width, 800.0);
}

/// ⑦ 混合树排除（wpt initial-letter-float-001-vlr 判例，2026-12-05 全量差分翻红
/// 定谳）：vlr definite 容器内 float 与流内块级子并存——臂整树回退旧行为，
/// extent 不写回（写回会改容器跨度扰动文本流）。
#[test]
fn r4457_mixed_tree_falls_back() {
    let html = r#"<html><body style="margin:0"><div class="c" style="width:300px;height:299px;writing-mode:vertical-lr"><div class="f" style="float:left;width:100px;height:100px;background:red"></div><div style="width:20px;height:20px;background:navy"></div></div></body></html>"#;
    let (doc, r) = compute(html);
    let d = container(&r.root, &doc).expect("容器 div 不在树");
    assert_close("mixed 容器显式宽（extent 不写回）", d.width, 300.0);
    let fs = floats(&r.root, &doc);
    assert_eq!(fs.len(), 1, "1 个 float 在树");
}
