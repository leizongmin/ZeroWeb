//! R4429 钉：vrl 块轴相邻 sibling margin 折叠（CSS2 §8.3.1）。
//!
//! 修复前求和口径（R4429 既有 FIXME）：双正对 sum ≠ max（69 案 P 72/d1.x 37，
//! chrome 69/34，d1.x 3px 偏）；双负对 sum ≠ min。折叠 = [`collapse_two_margins`]
//! 语义：双正 max、双负 min、异号和。oracle /tmp/zw-oracle4429/（2026-12-05
//! chrome 分型定谳）：
//! - 相邻对折叠双向（pos-max 73/38/8、neg-neg 57/22/8、mixed 61/26/8 双口径恒等
//!   守卫、three-chain 81/46/20/2 传递性）；
//! - 边 margin（首子 mr、末子 ml）不入对：orthog flow root extent 含边（69 案
//!   5/30/6/20/8 逐位）；
//! - viv 同律（viv-twin 69/34/8 与 orthog 恒等）；
//! - viv 容器 collapse-through（viv-nested：chrome Q w=56/P=69，edge 子 margin 迁出
//!   容器 margin-box）＝独立债域不入本刀——ZW 现状三层纠缠（taffy 交换帧
//!   collapse-through 镜像配对 ml←d1.ml/mr←d2.mr、viv extent postprocess 覆写、
//!   2¹⁵ 读 12.0b 时 stale q 58+3+6=67），oracle 已存 /tmp/zw-oracle4429/
//!   viv-nested.html 挂账下刀；
//! - 单边对（他侧 0）sum == max（58 案 58/23/0 恒等守卫）。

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
        r#"<html><body style="margin:0"><div id="p" style="writing-mode:vertical-rl;margin:0">{inner}</div></body></html>"#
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

/// chrome oracle /tmp/zw-oracle4429/ 逐位断言（盒面 w/x，0.5 容差）。
fn assert_rect(r: &LayoutResult, doc: &Document, id: &str, w: f32, x: f32, label: &str) {
    let b = box_of(r, doc, id);
    assert!((b.width - w).abs() < 0.5, "{label} {id}.width 应 {w}，实得 {}", b.width);
    assert!((b.x - x).abs() < 0.5, "{label} {id}.x 应 {x}，实得 {}", b.x);
}

const D1: &str =
    r#"<div id="d1" style="width:30px;height:20px;margin-left:3px;margin-right:5px;background:#eee"></div>"#;
const D2_MR6_ML8: &str =
    r#"<div id="d2" style="width:20px;height:10px;margin-left:8px;margin-right:6px;background:#ddd"></div>"#;

#[test]
fn positive_pair_collapses_to_max() {
    // pos-max：对 (ml1 10, mr2 4) → 10（求和口径 14 → P 77/d1.x 42 旧 junk）。
    let (doc, r) = compute_body(
        r#"<div id="d1" style="width:30px;height:20px;margin-left:10px;margin-right:5px;background:#eee"></div><div id="d2" style="width:20px;height:10px;margin-left:8px;margin-right:4px;background:#ddd"></div>"#,
    );
    assert_rect(&r, &doc, "p", 73.0, 0.0, "pos-max");
    assert_rect(&r, &doc, "d1", 30.0, 38.0, "pos-max");
    assert_rect(&r, &doc, "d2", 20.0, 8.0, "pos-max");
}

#[test]
fn negative_pair_collapses_to_min() {
    // neg-neg：对 (ml1 −3, mr2 −6) → −6（求和口径 −9 → P 54/d1.x 19 旧 junk）。
    let (doc, r) = compute_body(
        r#"<div id="d1" style="width:30px;height:20px;margin-left:-3px;margin-right:5px;background:#eee"></div><div id="d2" style="width:20px;height:10px;margin-left:8px;margin-right:-6px;background:#ddd"></div>"#,
    );
    assert_rect(&r, &doc, "p", 57.0, 0.0, "neg-neg");
    assert_rect(&r, &doc, "d1", 30.0, 22.0, "neg-neg");
    assert_rect(&r, &doc, "d2", 20.0, 8.0, "neg-neg");
}

#[test]
fn mixed_pair_sum_equals_collapse() {
    // mixed：对 (ml1 4, mr2 −6) → −2＝求和口径（双口径恒等守卫，行为不迁移）。
    let (doc, r) = compute_body(
        r#"<div id="d1" style="width:30px;height:20px;margin-left:4px;margin-right:5px;background:#eee"></div><div id="d2" style="width:20px;height:10px;margin-left:8px;margin-right:-6px;background:#ddd"></div>"#,
    );
    assert_rect(&r, &doc, "p", 61.0, 0.0, "mixed");
    assert_rect(&r, &doc, "d1", 30.0, 26.0, "mixed");
    assert_rect(&r, &doc, "d2", 20.0, 8.0, "mixed");
}

#[test]
fn three_chain_transitive_pairs() {
    // three-chain：对 (3,6)→6、(8,1)→8 各自独立折叠（P 81 = 5/30/6/20/8/10/2）。
    let (doc, r) = compute_body(&format!(
        r#"{D1}{D2_MR6_ML8}<div id="d3" style="width:10px;height:10px;margin-left:2px;margin-right:1px;background:#ccc"></div>"#
    ));
    assert_rect(&r, &doc, "p", 81.0, 0.0, "three-chain");
    assert_rect(&r, &doc, "d1", 30.0, 46.0, "three-chain");
    assert_rect(&r, &doc, "d2", 20.0, 20.0, "three-chain");
    assert_rect(&r, &doc, "d3", 10.0, 2.0, "three-chain");
}

#[test]
fn orthog_flow_root_keeps_edge_margins() {
    // 69 案（2¹⁵ 期挂账驱动）：边 margin 首子 mr 5、末子 ml 8 不入对，extent
    // = 5+30+max(3,6)+20+8 = 69；d1.x = 34（旧求和口径 72/37）。
    let (doc, r) = compute_body(&format!("{D1}{D2_MR6_ML8}"));
    assert_rect(&r, &doc, "p", 69.0, 0.0, "69 案");
    assert_rect(&r, &doc, "d1", 30.0, 34.0, "69 案");
    assert_rect(&r, &doc, "d2", 20.0, 8.0, "69 案");
}

#[test]
fn viv_children_same_collapse() {
    // viv-twin：子自身 vrl，折叠面与 orthog 恒等（chrome viv-twin 69/34/8）。
    let (doc, r) = compute_body(
        r#"<div id="d1" style="writing-mode:vertical-rl;width:30px;height:20px;margin-left:3px;margin-right:5px;background:#eee"></div><div id="d2" style="writing-mode:vertical-rl;width:20px;height:10px;margin-left:8px;margin-right:6px;background:#ddd"></div>"#,
    );
    assert_rect(&r, &doc, "p", 69.0, 0.0, "viv-twin");
    assert_rect(&r, &doc, "d1", 30.0, 34.0, "viv-twin");
    assert_rect(&r, &doc, "d2", 20.0, 8.0, "viv-twin");
}

#[test]
fn single_sided_pair_unchanged() {
    // 58 案：d2 仅行内轴 margin（mt/mb），块轴他侧 0——sum == max 恒等守卫
    //（折叠迁移零扰动，chrome 58/23/0）。
    let (doc, r) = compute_body(&format!(
        r#"{D1}<div id="d2" style="width:20px;height:10px;margin-top:2px;margin-bottom:4px;background:#ddd"></div>"#
    ));
    assert_rect(&r, &doc, "p", 58.0, 0.0, "58 案");
    assert_rect(&r, &doc, "d1", 30.0, 23.0, "58 案");
    assert_rect(&r, &doc, "d2", 20.0, 0.0, "58 案");
}
