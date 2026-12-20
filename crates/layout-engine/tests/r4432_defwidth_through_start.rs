//! R4432 钉：viv definite 宽容器起缘 collapse-through（CSS2 §8.3.1 分缘 size 律）。
//!
//! R4430 整臂 width-Auto 门过严的修正域：起缘（vrl 右）collapse-through 不
//! conditioned on auto size，迄缘（vrl 左）维持 width Auto 门（CSS2 §8.3.1
//! 首子缘无条件律 + 末子缘 height:auto 律的块轴镜像）。oracle
//! /tmp/zw-oracle4432/（2026-12-05 chrome 三案定谳，页位坐标；body margin 0
//! 且 p.x=0，局部 x 即页位）：
//! - q-defwidth（width:65px）：P 70 = 65+eff_mr 5（起缘迁出合并，eff_ml 0
//!   迄缘不迁）、Q 65·x0、D1 35 = 65−30（首子 border-box 右缘贴 content 右
//!   缘）、D2 9 = 折叠 gap max(3,6) 左推；
//! - q-defwidth-border（width:65px+border-right 3px，content-box → border-box
//!   68）：起缘 border 阻断 → P 68 = 68+0（mr 5 留内，D1 30 = 65−5−30）、
//!   迄缘不迁 → Q 68·x0；
//! - q-defwidth-narrow（width:40px 溢出域）：P 45 = 40+5、Q 40·x0、D1 10、
//!   D2 −16（迄端负溢出不钳亦不迁——definite 末子缘不 collapse-through）。
//!
//! definite 内锚 = content 右缘（cursor 链 origin = content_width，
//! column_cb_anchor dx 恒 0）；2¹⁴ 读算侧 helper 分缘同律（definite 贡献
//! border-box = ch.width）。kill-switch 随 ZW_VRL_PAIR
//!（r4432_defwidth_kill_switch 独立进程钉）。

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

const TWINS: &str = r#"<div id="d1" style="width:30px;height:20px;margin-left:3px;margin-right:5px;background:#eee"></div><div id="d2" style="width:20px;height:10px;margin-left:8px;margin-right:6px;background:#ddd"></div>"#;

fn compute_body(q_style: &str) -> (Document, LayoutResult) {
    let html = format!(
        r#"<html><body style="margin:0"><div id="p" style="writing-mode:vertical-rl;margin:0"><div id="q" style="writing-mode:vertical-rl;{q_style}">{TWINS}</div></div></body></html>"#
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

/// chrome oracle /tmp/zw-oracle4432/ 逐位断言（盒面 w/x 局部坐标，0.5 容差）。
fn assert_rect(r: &LayoutResult, doc: &Document, id: &str, w: f32, x: f32, label: &str) {
    let b = box_of(r, doc, id);
    assert!((b.width - w).abs() < 0.5, "{label} {id}.width 应 {w}，实得 {}", b.width);
    assert!((b.x - x).abs() < 0.5, "{label} {id}.x 应 {x}，实得 {}", b.x);
}

#[test]
fn definite_width_start_edge_collapses_through() {
    // q-defwidth：P 70 = 65+5、Q 65·x0、D1 35、D2 9。
    let (doc, r) = compute_body("width:65px");
    assert_rect(&r, &doc, "p", 70.0, 0.0, "defwidth");
    assert_rect(&r, &doc, "q", 65.0, 0.0, "defwidth");
    assert_rect(&r, &doc, "d1", 30.0, 35.0, "defwidth");
    assert_rect(&r, &doc, "d2", 20.0, 9.0, "defwidth");
}

#[test]
fn definite_width_start_border_blocks_merge() {
    // q-defwidth-border：起缘 border 阻断 → P 68 = 68+0（mr 留内 D1 30 =
    // 65−5−30）、迄缘不迁 → Q 68·x0（content-box 65 + border 3）。
    let (doc, r) = compute_body("width:65px;border-right:3px solid #080");
    assert_rect(&r, &doc, "p", 68.0, 0.0, "defwidth-border");
    assert_rect(&r, &doc, "q", 68.0, 0.0, "defwidth-border");
    assert_rect(&r, &doc, "d1", 30.0, 30.0, "defwidth-border");
    assert_rect(&r, &doc, "d2", 20.0, 4.0, "defwidth-border");
}

#[test]
fn definite_width_end_edge_never_migrates_under_overflow() {
    // q-defwidth-narrow：溢出域迄端负溢出不钳亦不迁——P 45 = 40+5、Q 40·x0、
    // D1 10、D2 −16。
    let (doc, r) = compute_body("width:40px");
    assert_rect(&r, &doc, "p", 45.0, 0.0, "defwidth-narrow");
    assert_rect(&r, &doc, "q", 40.0, 0.0, "defwidth-narrow");
    assert_rect(&r, &doc, "d1", 30.0, 10.0, "defwidth-narrow");
    assert_rect(&r, &doc, "d2", 20.0, -16.0, "defwidth-narrow");
}
