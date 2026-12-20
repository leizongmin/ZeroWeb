//! R4438 钉：vlr 根多子链左锚——根 margin 不折叠（CSS2 §8.3.1）＋相邻缘 max 折叠。
//!
//! taffy 交换帧把 vlr 根首子 border-box 贴 content 左缘（起缘 ml 被吞：d1.x 0
//! vs chrome 3，d2 同步左移 3）。定谳律（chrome oracle /tmp/zw-oracle4438/，
//! 2026-12-05，四案）：根元素 margin 不与子折叠 → 首子起缘 ml 留内部带
//!（border-box x = ml，auto/definite 根同值）；相邻子物理相邻缘 max 折叠
//!（R4435 同律）；根盒 extent auto = taffy shrink（R4464 re-domain：chrome vlr
//! 根块轴 shrink 63（探针 /tmp/zw-p4443/absprobe4437/d1d2vlr.xhtml：HTML
//! 0x0x63x513、d1 3/d2 39 逐位）＝taffy 逐位同，旧 R4437 归位 780 臂已移除），vrl definite 根右缘
//! 锚定（x 680 = 780−100）由既有 anchor_vrl_root_box 覆盖。kill 签名
//! ZW_VRL_PAIR=0 raw Σ d2.x 44（探针 /tmp/zw-p4438/probe-kill.log）。
//!
//! 四案 oracle 值：vlr 根 auto × child-wm vlr/htb 同值 d1.x 3、d2.x 39
//!（= 3+30+fold(mr5, ml6)）；vlr 根 definite 100 x0 同链；vrl 根 definite
//! 100 x680，子链 content 局部 d1 65/d2 41（chrome 页位 745/721 − 根 x 680）。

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

fn compute_root(html: &str) -> (Document, LayoutResult) {
    let doc = zero_dom::parse_html(html);
    let mut sys = zero_style_system::StyleSystem::new();
    sys.set_viewport(780.0_f64, 600.0);
    let styles = sys.compute_styles(&doc, &[]);
    let mut engine = LayoutEngine::new(780.0, 600.0);
    let r = engine.compute(&doc, &styles);
    (doc, r)
}

fn assert_rect(b: Option<&LayoutBox>, w: f32, x: f32) {
    let b = b.expect("box present");
    assert!((b.width - w).abs() < 0.5, "width {} != {w}", b.width);
    assert!((b.x - x).abs() < 0.5, "x {} != {x}", b.x);
}

fn assert_root_html(r: &LayoutResult, doc: &Document, w: f32, x: f32) {
    let root_tag = r.root.node_id.and_then(|nid| doc.get(nid)).and_then(|n| match &n.kind {
        zero_dom::NodeKind::Element(e) => Some(e.local_name().to_string()),
        _ => None,
    });
    assert_eq!(root_tag.as_deref(), Some("html"), "根盒 = html 元素");
    assert!((r.root.width - w).abs() < 0.5, "root width {} != {w}", r.root.width);
    assert!((r.root.x - x).abs() < 0.5, "root x {} != {x}", r.root.x);
}

fn d1d2_html(child_style: &str) -> String {
    format!(
        r#"<div id="d1" style="{child_style}width:30px;height:40px;margin-left:3px;margin-right:5px;background:#eee"></div><div id="d2" style="{child_style}width:20px;height:30px;margin-left:6px;margin-right:4px;background:#ccc"></div>"#
    )
}

#[test]
fn vlr_root_auto_children_left_anchored_interior_start_margin() {
    let (doc, r) = compute_root(&format!(
        r#"<html style="writing-mode:vertical-lr;margin:0;overflow:hidden"><body style="display:contents;margin:0">{}</body></html>"#,
        d1d2_html("writing-mode:vertical-lr;")
    ));
    let f = |id| find_by_id(&r.root, id, &doc);
    assert_root_html(&r, &doc, 63.0, 0.0);
    assert_rect(f("d1"), 30.0, 3.0);
    assert_rect(f("d2"), 20.0, 39.0);
}

#[test]
fn vlr_root_children_chain_wm_agnostic() {
    // htb 子物理 ml/mr 同样入链（R4435 物理缘律）——oracle 与 vlr 子同值。
    let (doc, r) = compute_root(&format!(
        r#"<html style="writing-mode:vertical-lr;margin:0;overflow:hidden"><body style="display:contents;margin:0">{}</body></html>"#,
        d1d2_html("")
    ));
    let f = |id| find_by_id(&r.root, id, &doc);
    assert_root_html(&r, &doc, 63.0, 0.0);
    assert_rect(f("d1"), 30.0, 3.0);
    assert_rect(f("d2"), 20.0, 39.0);
}

#[test]
fn vlr_root_definite_width_same_interior_chain() {
    // definite 100 根：不迁移（根 margin 不折叠），链与 auto 同值。
    let (doc, r) = compute_root(&format!(
        r#"<html style="writing-mode:vertical-lr;margin:0;overflow:hidden;width:100px"><body style="display:contents;margin:0">{}</body></html>"#,
        d1d2_html("")
    ));
    let f = |id| find_by_id(&r.root, id, &doc);
    assert_root_html(&r, &doc, 100.0, 0.0);
    assert_rect(f("d1"), 30.0, 3.0);
    assert_rect(f("d2"), 20.0, 39.0);
}

#[test]
fn vrl_root_definite_width_right_anchored_chain() {
    // vrl definite 100 根右缘锚定 x=680（anchor_vrl_root_box）；子链 content
    // 局部 65/41（chrome 页位 745/721 − 根 x 680）。
    let (doc, r) = compute_root(&format!(
        r#"<html style="writing-mode:vertical-rl;margin:0;overflow:hidden;width:100px"><body style="display:contents;margin:0">{}</body></html>"#,
        d1d2_html("")
    ));
    let f = |id| find_by_id(&r.root, id, &doc);
    assert_root_html(&r, &doc, 100.0, 680.0);
    assert_rect(f("d1"), 30.0, 65.0);
    assert_rect(f("d2"), 20.0, 41.0);
}
