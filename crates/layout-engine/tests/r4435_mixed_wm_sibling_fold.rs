//! R4435 钉：mixed wm 兄弟折叠对口径（oracle 销案钉，无代码修复）。
//!
//! R4434 期挂账假说「正交兄弟不 collapse，需为折叠对加 wm 门」被 chrome oracle
//! 证伪：竖排容器内相邻子（无论各子书写模式）的物理相邻缘照常 max 折叠——
//! vrl 链对 = (prev.ml, next.mr)、vlr 链对 = (prev.mr, next.ml)，htb 子的
//! 物理 ml/mr 同样入对（正交子 inline 轴 margin 也参与 max 折叠）；正交容器
//! 与 htb 祖先无 margin collapse（css-writing-modes-3 §7.3），故首/末子缘带
//! 留在容器 extent 内（R4430 正交域律同口径）。本钉把四案 oracle 定谳值
//! 常驻化，锁死折叠对的无条件语义——防未来误加 wm 门。
//! oracle /tmp/zw-oracle4435/（2026-12-05 chrome 四案定谳，局部 x = 页位 −
//! 祖先 content 原点）：
//!
//! - orth-mid-vrl（d1 vrl/d2 htb/d3 vrl）：P 112 = 38+50+30−fold(3,2)−fold(8,4)、
//!   D1 77（mr5 内部带不迁出）、D2 34（gap 3 = max(3,2)）、D3 6（gap 8 = max(8,4)）；
//! - orth-edge-vrl（e1 htb 居首）：P 71、E1 39（mr7 内部带）、E2 9（gap 10 = max(10,5)）；
//! - orth-only-vrl（g1 htb 独子）：P 42 = 25+10+7（无折叠全内部带）、G1 10；
//! - orth-mid-vlr（f1/f3 vlr、f2 htb 镜像）：P 112、F1 5（ml5 内部带）、
//!   F2 38（gap 3 = max(3,2)）、F3 86（gap 8 = max(8,4)）。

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

fn compute_body(body: &str) -> (Document, LayoutResult) {
    let html = format!(r#"<html><body style="margin:0">{body}</body></html>"#);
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

/// chrome oracle /tmp/zw-oracle4435/ 逐位断言（盒面 w/x 局部坐标，0.5 容差）。
fn assert_rect(r: &LayoutResult, doc: &Document, id: &str, w: f32, x: f32, label: &str) {
    let b = box_of(r, doc, id);
    assert!((b.width - w).abs() < 0.5, "{label} {id}.width 应 {w}，实得 {}", b.width);
    assert!((b.x - x).abs() < 0.5, "{label} {id}.x 应 {x}，实得 {}", b.x);
}

#[test]
fn vrl_parent_folds_across_orthogonal_htb_sibling() {
    // orth-mid-vrl：d2 htb 夹在 d1/d3 vrl 之间——P 112、D1 77、D2 34、D3 6。
    let (doc, r) = compute_body(
        r#"<div id="p" style="writing-mode:vertical-rl;margin:0"><div id="d1" style="writing-mode:vertical-rl;width:30px;height:40px;margin-left:3px;margin-right:5px;background:#eee"></div><div id="d2" style="width:40px;height:50px;margin-left:8px;margin-right:2px;background:#ddd"></div><div id="d3" style="writing-mode:vertical-rl;width:20px;height:30px;margin-left:6px;margin-right:4px;background:#ccc"></div></div>"#,
    );
    assert_rect(&r, &doc, "p", 112.0, 0.0, "orth-mid-vrl");
    assert_rect(&r, &doc, "d1", 30.0, 77.0, "orth-mid-vrl");
    assert_rect(&r, &doc, "d2", 40.0, 34.0, "orth-mid-vrl");
    assert_rect(&r, &doc, "d3", 20.0, 6.0, "orth-mid-vrl");
}

#[test]
fn vrl_parent_keeps_htb_first_child_start_band_interior() {
    // orth-edge-vrl：e1 htb 居首——P 71、E1 39（mr7 内部带不迁出）、E2 9。
    let (doc, r) = compute_body(
        r#"<div id="p2" style="writing-mode:vertical-rl;margin:0"><div id="e1" style="width:25px;height:40px;margin-left:10px;margin-right:7px;background:#eee"></div><div id="e2" style="writing-mode:vertical-rl;width:20px;height:30px;margin-left:9px;margin-right:5px;background:#ddd"></div></div>"#,
    );
    assert_rect(&r, &doc, "p2", 71.0, 0.0, "orth-edge-vrl");
    assert_rect(&r, &doc, "e1", 25.0, 39.0, "orth-edge-vrl");
    assert_rect(&r, &doc, "e2", 20.0, 9.0, "orth-edge-vrl");
}

#[test]
fn vrl_parent_htb_only_child_raw_outer_extent() {
    // orth-only-vrl：g1 htb 独子——P 42 = 25+10+7（无折叠全内部带）、G1 10。
    let (doc, r) = compute_body(
        r#"<div id="p4" style="writing-mode:vertical-rl;margin:0"><div id="g1" style="width:25px;height:30px;margin-left:10px;margin-right:7px;background:#eee"></div></div>"#,
    );
    assert_rect(&r, &doc, "p4", 42.0, 0.0, "orth-only-vrl");
    assert_rect(&r, &doc, "g1", 25.0, 10.0, "orth-only-vrl");
}

#[test]
fn vlr_parent_folds_across_orthogonal_htb_sibling() {
    // orth-mid-vlr：f2 htb 夹在 f1/f3 vlr 之间（镜像）——P 112、F1 5、F2 38、F3 86。
    let (doc, r) = compute_body(
        r#"<div id="p3" style="writing-mode:vertical-lr;margin:0"><div id="f1" style="writing-mode:vertical-lr;width:30px;height:40px;margin-left:5px;margin-right:3px;background:#eee"></div><div id="f2" style="width:40px;height:50px;margin-left:2px;margin-right:8px;background:#ddd"></div><div id="f3" style="writing-mode:vertical-lr;width:20px;height:30px;margin-left:4px;margin-right:6px;background:#ccc"></div></div>"#,
    );
    assert_rect(&r, &doc, "p3", 112.0, 0.0, "orth-mid-vlr");
    assert_rect(&r, &doc, "f1", 30.0, 5.0, "orth-mid-vlr");
    assert_rect(&r, &doc, "f2", 40.0, 38.0, "orth-mid-vlr");
    assert_rect(&r, &doc, "f3", 20.0, 86.0, "orth-mid-vlr");
}
