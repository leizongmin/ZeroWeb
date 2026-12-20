//! R4452：根帧 effective wm——R5498 根帧转置＋R4450 principal 传播组合下，
//! 根元素（html）computed 仍 htb、而 ICB/根帧 wm 已传播为 body 的 vertical。
//! 建树与提取两端递归传「子代帧」时根元素须按 effective wm（root_cb_wm），
//! 按 computed 传会使 body 与根异帧（混合帧对，R5497 缺陷 4 同型）：taffy 把
//! 首子列 gap margin 错折进物理 y（body y=16/chrome 8，探针 zz_probe4452 Q1
//! vs Q4 taffy 布局逐位恒等而提取分叉实证）。
//!
//! chrome oracle（/mnt/c/zw-tmp/p4451，2026-12-05，headless 800×600）：
//! `<ol>` UA margin-block 1em→vlr 列 gap ml/mr=16，与 body margin 8 collapse
//! max(8,16)=16 挪到 body 块轴外侧（x=16），body margin-top 8 物理保留
//!（y=8）；html 显式 vertical-rl 形（Q4）与传播形（Q1）同构。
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

fn assert_h(label: &str, got: f32, want: f32) {
    assert!((got - want).abs() < 0.5, "{label}: got {got}, want {want}");
}

/// ① 传播形（html 无声明＋body 显式 vlr＋ol）：body 与首子 ol 的 UA margin
/// collapse（vlr 块轴=x）——body x=16（collapse max(8,16) 挪块轴外侧）、y=8
///（margin-top 8 物理保留）、mt=8（consumed 值在物理槽）、ml=16（collapse
/// consumed 值）。修码前 body y=16 且四边 margin 全 16（混合帧对错折）。
#[test]
fn r4452_propagated_root_frame_body_collapse_geometry() {
    let (doc, r) =
        compute(r#"<html><body id="bd" style="writing-mode:vertical-lr"><ol id="ol"><li>x</li></ol></body></html>"#);
    let bd = find_by_id(&r.root, "bd", &doc).unwrap();
    assert_h("body x (collapse 后块轴起点)", bd.x, 16.0);
    assert_h("body y (margin-top 物理保留)", bd.y, 8.0);
    assert_h("body margin_top (物理槽)", bd.margin_top, 8.0);
    assert_h("body margin_left (collapse consumed)", bd.margin_left, 16.0);
    assert_h("body margin_right (列 gap)", bd.margin_right, 16.0);
    let ol = find_by_id(&r.root, "ol", &doc).unwrap();
    assert_h("ol x rel body (首列)", ol.x, 0.0);
    assert_h("ol y rel body", ol.y, 0.0);
}

/// ② 显式形对照（html 自身 vlr）：同一几何——修码对 html 显式 vertical 页
/// 零变化（root_cb_wm==html computed，Q4 基线即正确）。
#[test]
fn r4452_explicit_html_vlr_same_geometry() {
    let (doc, r) =
        compute(r#"<html style="writing-mode:vertical-lr"><body id="bd"><ol id="ol"><li>x</li></ol></body></html>"#);
    let bd = find_by_id(&r.root, "bd", &doc).unwrap();
    assert_h("body x", bd.x, 16.0);
    assert_h("body y", bd.y, 8.0);
    assert_h("body margin_top", bd.margin_top, 8.0);
    assert_h("body margin_left", bd.margin_left, 16.0);
}

/// ③ 无 collapse 形对照（body vlr＋div 无 margin）：body margin 8 物理四边
/// 直落（x=8 y=8）——修码不触碰非 collapse 形（Q3 基线即正确）。
#[test]
fn r4452_no_collapse_form_unchanged() {
    let (doc, r) = compute(
        r#"<html><body id="bd" style="writing-mode:vertical-lr"><div id="d" style="width:100px;height:100px"></div></body></html>"#,
    );
    let bd = find_by_id(&r.root, "bd", &doc).unwrap();
    assert_h("body x", bd.x, 8.0);
    assert_h("body y", bd.y, 8.0);
    assert_h("body margin_top", bd.margin_top, 8.0);
    assert_h("body margin_left", bd.margin_left, 8.0);
    let d = find_by_id(&r.root, "d", &doc).unwrap();
    assert_h("div x rel body", d.x, 0.0);
    assert_h("div y rel body", d.y, 0.0);
}
