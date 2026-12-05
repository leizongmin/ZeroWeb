//! R4440 钉：BLC 阻断父子 margin 折叠穿透＋正交单子 restack 放开。
//!
//! vlr-017 病灶双层（chrome oracle /tmp/zw-oracle4440/ 四页＋/tmp/zw-oracle4440b/
//! 四页，2026-12-05，探针 x 均相对父 content）：
//! 1. 正交（htb 父）vlr/vrl definite 容器**单子**域 restack 不进（indices gate
//!    ≥2/viv-only）→ taffy 交换帧消费对交叉轴 margin 偏移丢失（子 x 滞 junk 0，
//!    chrome x=ml=100）。修复＝`single_child_orthog_ok` 放开（`ZW_ORTHOG_SINGLE`
//!    default-on，float 子树排除同 R4428）；offset[0]=0 → x = offset + ml 回
//!    内部带。vrl 同律（oracle /tmp/zw-oracle4440b/vrl-single x=100 定谳）。
//! 2. R4430/R4434 穿透臂无 BLC 门：overflow 非 visible 建立新 BFC 的盒不与其子
//!    折叠（CSS2 §8.3.1）——vlr-017 overflow:hidden 页 nested ml 应留内部带
//!    （页面 x=200）却被迁出（x=100/0）。修复＝`blc_blocks_through` 阻断整臂
//!    （margin 保持 taffy 回填真值）；noblc 页穿透照旧（嵌套 ml 吞没 x=100）。
//!
//! kill 签名：ZW_ORTHOG_SINGLE=0 → 正交单子 overflow.x 滞 0；ZW_VRL_PAIR=0 →
//! noblc 页 nested 局部回 100（页面 200，探针
//! /tmp/zw-p4440/probe-zw-noblc-pair0.log）。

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

fn compute(body_html: &str) -> (Document, LayoutResult) {
    let html = format!(r#"<html><body style="margin:0">{body_html}</body></html>"#);
    let doc = zero_dom::parse_html(&html);
    let mut sys = zero_style_system::StyleSystem::new();
    sys.set_viewport(780.0_f64, 493.0_f64);
    let styles = sys.compute_styles(&doc, &[]);
    let mut engine = LayoutEngine::new(780.0, 493.0);
    let r = engine.compute(&doc, &styles);
    (doc, r)
}

fn assert_rect(b: Option<&LayoutBox>, w: f32, x: f32) {
    let b = b.expect("box present");
    assert!((b.width - w).abs() < 0.5, "width {} != {w}", b.width);
    assert!((b.x - x).abs() < 0.5, "x {} != {x}", b.x);
}

#[test]
fn blc_blocks_parent_child_through_chrome_parity() {
    // chrome /tmp/zw-oracle4440/vlr017.html：wrapper 0 / overflow 页面 100 / nested
    // 页面 200（相对父：overflow x=100、nested x=100 = ml 留内部带）。
    let (doc, r) = compute(
        r#"<div id="wrapper" style="writing-mode:vertical-lr;width:200px"><div id="overflow" style="margin-left:100px;overflow:hidden;width:100px;height:100px"><div id="nested" style="margin-left:100px;width:100px;height:100px"></div></div></div>"#,
    );
    let f = |id| find_by_id(&r.root, id, &doc);
    assert_rect(f("wrapper"), 200.0, 0.0);
    assert_rect(f("overflow"), 100.0, 100.0);
    assert_rect(f("nested"), 100.0, 100.0);
}

#[test]
fn noblc_through_swallows_nested_margin_chrome_parity() {
    // chrome /tmp/zw-oracle4440/vlr-noblc.html：nested 页面 100（相对父 x=0，
    // 嵌套 ml 与 overflow.ml 折叠吞没）。
    let (doc, r) = compute(
        r#"<div id="wrapper" style="writing-mode:vertical-lr;width:200px"><div id="overflow" style="margin-left:100px;width:100px;height:100px"><div id="nested" style="margin-left:100px;width:100px;height:100px"></div></div></div>"#,
    );
    let f = |id| find_by_id(&r.root, id, &doc);
    assert_rect(f("wrapper"), 200.0, 0.0);
    assert_rect(f("overflow"), 100.0, 100.0);
    assert_rect(f("nested"), 100.0, 0.0);
}

#[test]
fn orthog_single_child_margin_band_vlr_vrl_chrome_parity() {
    // chrome /tmp/zw-oracle4440b/{vlr,vrl}-single.html：单子 x=100（=ml 内部带，
    // vlr/vrl 同值——outer 恰填满容器域）。
    let (doc, r) = compute(
        r#"<div id="wrapper" style="writing-mode:vertical-lr;width:200px"><div id="simple" style="margin-left:100px;width:100px;height:100px"></div></div>"#,
    );
    let f = |id| find_by_id(&r.root, id, &doc);
    assert_rect(f("wrapper"), 200.0, 0.0);
    assert_rect(f("simple"), 100.0, 100.0);
    let (doc, r) = compute(
        r#"<div id="wrapper" style="writing-mode:vertical-rl;width:200px"><div id="simple" style="margin-left:100px;width:100px;height:100px"></div></div>"#,
    );
    let f = |id| find_by_id(&r.root, id, &doc);
    assert_rect(f("wrapper"), 200.0, 0.0);
    assert_rect(f("simple"), 100.0, 100.0);
}

#[test]
fn container_blc_keeps_child_margin_band_chrome_parity() {
    // chrome /tmp/zw-oracle4440b/vlr-blc-root-child.html：容器自身 BLC 不改子 ml
    // 内部带落点（x=100 与无 BLC 同）。
    let (doc, r) = compute(
        r#"<div id="wrapper" style="writing-mode:vertical-lr;overflow:hidden;width:200px"><div id="simple" style="margin-left:100px;width:100px;height:100px"></div></div>"#,
    );
    let f = |id| find_by_id(&r.root, id, &doc);
    assert_rect(f("wrapper"), 200.0, 0.0);
    assert_rect(f("simple"), 100.0, 100.0);
}
