//! R4436 钉：apply_inner vlr 穿透臂 definite 分支（R4432 分缘 size 律 vlr 镜像
//! 的 oracle 销案钉，无代码修复）。
//!
//! R4434 落地的 vlr 臂起缘穿透不 conditioned on auto size（border-left 门）、
//! 迄缘 width Auto 门、链锚恒 content 左缘 0——definite 容器域（R4432 vrl 三案
//! 的镜像）此前无 oracle/单测。chrome oracle 三案定谳与 ZW 现状逐位全同
//!（局部 x = 页位 − 父 content 原点）：definite q 仍迁首子 ml（P 68 = 65+3 带、
//! Q x 3、D1 local 0）；border-left 阻起缘（Q 68 = 65+3、D1 local 3 = ml 内部）；
//! definite narrow 右溢出不钳不迁（P 43 = 40+3、D2 local 38 溢出 content 右缘）。
//! oracle /tmp/zw-oracle4436/（2026-12-05 chrome 三案定谳）。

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

fn compute_body(q_style: &str) -> (Document, LayoutResult) {
    let html = format!(
        r#"<html><body style="margin:0"><div id="p" style="writing-mode:vertical-lr;margin:0"><div id="q" style="writing-mode:vertical-lr;{q_style}"><div id="d1" style="width:30px;height:20px;margin-left:3px;margin-right:5px;background:#eee"></div><div id="d2" style="width:20px;height:10px;margin-left:8px;margin-right:6px;background:#ddd"></div></div></div></body></html>"#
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

/// chrome oracle /tmp/zw-oracle4436/ 逐位断言（盒面 w/x，x = 父 content 原点
/// 局部坐标，0.5 容差）。
fn assert_rect(r: &LayoutResult, doc: &Document, id: &str, w: f32, x: f32, label: &str) {
    let b = box_of(r, doc, id);
    assert!((b.width - w).abs() < 0.5, "{label} {id}.width 应 {w}，实得 {}", b.width);
    assert!((b.x - x).abs() < 0.5, "{label} {id}.x 应 {x}，实得 {}", b.x);
}

#[test]
fn vlr_definite_width_still_migrates_first_child_start_margin() {
    // defwidth-vlr：q definite 65 起缘穿透不 conditioned on auto——P 68、
    // Q 65·x3、D1 local 0（ml3 迁出）、D2 local 38。
    let (doc, r) = compute_body("width:65px");
    assert_rect(&r, &doc, "p", 68.0, 0.0, "defwidth-vlr");
    assert_rect(&r, &doc, "q", 65.0, 3.0, "defwidth-vlr");
    assert_rect(&r, &doc, "d1", 30.0, 0.0, "defwidth-vlr");
    assert_rect(&r, &doc, "d2", 20.0, 38.0, "defwidth-vlr");
}

#[test]
fn vlr_definite_start_border_blocks_first_child_migration() {
    // defwidth-border-vlr：border-left 阻起缘——P 68、Q 68·x0、D1 local 3
    //（ml3 留内部）、D2 local 41。
    let (doc, r) = compute_body("width:65px;border-left:3px solid #080");
    assert_rect(&r, &doc, "p", 68.0, 0.0, "defwidth-border-vlr");
    assert_rect(&r, &doc, "q", 68.0, 0.0, "defwidth-border-vlr");
    assert_rect(&r, &doc, "d1", 30.0, 3.0, "defwidth-border-vlr");
    assert_rect(&r, &doc, "d2", 20.0, 41.0, "defwidth-border-vlr");
}

#[test]
fn vlr_definite_narrow_overflow_right_unclamped_no_end_migration() {
    // defwidth-narrow-vlr：definite 40 < Σ 64 右溢出不钳、迄缘不迁——P 43、
    // Q 40·x3、D1 local 0、D2 local 38（越过 content 右缘 40）。
    let (doc, r) = compute_body("width:40px");
    assert_rect(&r, &doc, "p", 43.0, 0.0, "defwidth-narrow-vlr");
    assert_rect(&r, &doc, "q", 40.0, 3.0, "defwidth-narrow-vlr");
    assert_rect(&r, &doc, "d1", 30.0, 0.0, "defwidth-narrow-vlr");
    assert_rect(&r, &doc, "d2", 20.0, 38.0, "defwidth-narrow-vlr");
}
