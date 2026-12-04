//! R4431 钉：vlr 块流相邻 sibling margin 折叠（CSS2 §8.3.1，R4429 vrl 镜像）。
//!
//! vlr 块流左→右，物理相邻对 = (mr_i, ml_{i+1})，折叠同 [`collapse_two_margins`]
//!（双正 max/双负 min/异号和）。oracle /tmp/zw-oracle4431/（2026-12-05 chrome
//! 五案定谳，页位坐标；body margin 0 且 p.x=0，局部 x 即页位）：
//! - twin：P 67 = 3+30+max(5,8)+20+6（对 (mr 5, ml 8) 折 max 8；d1.x 3、d2.x 41
//!   = 折叠 offset 33 + ml 8）；
//! - pos-max：P 72 = 10+30+max(5,8)+20+4（d1.x 10、d2.x 48）；
//! - neg-neg：P 49 = −3+30+8+20−6（对 (5,8) 折 8，d1.mr 5 留 → 起缘 −3 溢出
//!   左不钳，d1.x −3；d2.x 35）；
//! - mixed：P 56 = 4+30+max(5,8)+20−6（d1.x 4、d2.x 42）；
//! - three-chain：P 78 = 3+30+max(5,8)+20+max(6,2)+10+1（折叠传递性逐位，
//!   d1.x 3 / d2.x 41 / d3.x 67）。
//!
//! 容器宽写回同链（collapsed_extent）；restack offset[k] = cursor 左起递增，
//! child.x = offset + ml。正交域（htb body 下的 vlr 容器）由 12.7 终局。
//! kill-switch 随 ZW_VRL_PAIR（r4431_vlr_fold_kill_switch 独立进程钉，=0
//! 双向回 raw Σ：twin P 72 / d2.x 46）。

use zero_dom::Document;
use zero_layout_engine::types::LayoutBox;
use zero_layout_engine::{LayoutEngine, LayoutResult};

fn find_by_id<'a>(b: &'a LayoutBox, id: &str, doc: &Document) -> Option<&'a LayoutBox> {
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

fn compute_body(inner: &str) -> (Document, LayoutResult) {
    let html = format!(
        r#"<html><body style="margin:0"><div id="p" style="writing-mode:vertical-lr;margin:0">{inner}</div></body></html>"#
    );
    let doc = zero_dom::parse_html(&html);
    let mut sys = zero_style_system::StyleSystem::new();
    sys.set_viewport(800.0, 600.0);
    let styles = sys.compute_styles(&doc, &[]);
    let mut engine = LayoutEngine::new(800.0, 600.0);
    let r = engine.compute(&doc, &styles);
    (doc, r)
}

fn box_of<'a>(r: &'a LayoutResult, doc: &Document, id: &str) -> &'a LayoutBox {
    find_by_id(&r.root, id, doc).unwrap_or_else(|| panic!("{id} 盒在树"))
}

/// chrome oracle /tmp/zw-oracle4431/ 逐位断言（盒面 w/x 局部坐标，0.5 容差）。
fn assert_rect(r: &LayoutResult, doc: &Document, id: &str, w: f32, x: f32, label: &str) {
    let b = box_of(r, doc, id);
    assert!((b.width - w).abs() < 0.5, "{label} {id}.width 应 {w}，实得 {}", b.width);
    assert!((b.x - x).abs() < 0.5, "{label} {id}.x 应 {x}，实得 {}", b.x);
}

const D1: &str =
    r#"<div id="d1" style="width:30px;height:20px;margin-left:3px;margin-right:5px;background:#eee"></div>"#;
const D2: &str =
    r#"<div id="d2" style="width:20px;height:10px;margin-left:8px;margin-right:6px;background:#ddd"></div>"#;

#[test]
fn twin_folds_positive_pair_max() {
    // twin：对 (mr 5, ml 8) 折 max 8，67 = 3+30+8+20+6。
    let (doc, r) = compute_body(&format!("{D1}{D2}"));
    assert_rect(&r, &doc, "p", 67.0, 0.0, "twin");
    assert_rect(&r, &doc, "d1", 30.0, 3.0, "twin");
    assert_rect(&r, &doc, "d2", 20.0, 41.0, "twin");
}

#[test]
fn pos_max_pair_independent_of_edge_margins() {
    // pos-max：起缘 10/迄缘 4 不入对，72 = 10+30+max(5,8)+20+4。
    let (doc, r) = compute_body(
        r#"<div id="d1" style="width:30px;height:20px;margin-left:10px;margin-right:5px;background:#eee"></div><div id="d2" style="width:20px;height:10px;margin-left:8px;margin-right:4px;background:#ddd"></div>"#,
    );
    assert_rect(&r, &doc, "p", 72.0, 0.0, "pos-max");
    assert_rect(&r, &doc, "d1", 30.0, 10.0, "pos-max");
    assert_rect(&r, &doc, "d2", 20.0, 48.0, "pos-max");
}

#[test]
fn neg_neg_overflows_left_unclamped() {
    // neg-neg：对 (5,8) 折 8，d1.mr 5 留 → 起缘负 margin 溢出左缘不钳。
    let (doc, r) = compute_body(
        r#"<div id="d1" style="width:30px;height:20px;margin-left:-3px;margin-right:5px;background:#eee"></div><div id="d2" style="width:20px;height:10px;margin-left:8px;margin-right:-6px;background:#ddd"></div>"#,
    );
    assert_rect(&r, &doc, "p", 49.0, 0.0, "neg-neg");
    assert_rect(&r, &doc, "d1", 30.0, -3.0, "neg-neg");
    assert_rect(&r, &doc, "d2", 20.0, 35.0, "neg-neg");
}

#[test]
fn mixed_signs_sum_pair() {
    // mixed：异号对 (5,8) 折 8（正侧吃满）+ 迄缘 −6 溢出右不钳。
    let (doc, r) = compute_body(
        r#"<div id="d1" style="width:30px;height:20px;margin-left:4px;margin-right:5px;background:#eee"></div><div id="d2" style="width:20px;height:10px;margin-left:8px;margin-right:-6px;background:#ddd"></div>"#,
    );
    assert_rect(&r, &doc, "p", 56.0, 0.0, "mixed");
    assert_rect(&r, &doc, "d1", 30.0, 4.0, "mixed");
    assert_rect(&r, &doc, "d2", 20.0, 42.0, "mixed");
}

#[test]
fn three_chain_folds_transitively() {
    // three-chain：对 (5,8)→8、(6,2)→6 传递折叠，78 = 3+30+8+20+6+10+1。
    let (doc, r) = compute_body(&format!(
        "{D1}{D2}<div id=\"d3\" style=\"width:10px;height:10px;margin-left:2px;margin-right:1px;background:#ccc\"></div>"
    ));
    assert_rect(&r, &doc, "p", 78.0, 0.0, "three-chain");
    assert_rect(&r, &doc, "d1", 30.0, 3.0, "three-chain");
    assert_rect(&r, &doc, "d2", 20.0, 41.0, "three-chain");
    assert_rect(&r, &doc, "d3", 10.0, 67.0, "three-chain");
}
