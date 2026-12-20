//! R4451：UA 默认 margin 逻辑化——chromium UA html.css `margin-block` /
//! `margin-inline` 同构（css-writing-modes-3 + css-logical-1）。
//!
//! 修码前 ZW UA 表用物理 `margin: 1em 0`：vrl 页默认 margin 滞留物理
//! top/bottom（inline 轴错误偏移＋无块轴列 gap）；逻辑化后经
//! apply_logical_margin 按 writing mode 映射——htb 页 top/bottom 同值
//!（字节恒等），vrl 页 margin-block 物化为 right/left（块轴列 gap 生效）、
//! margin-inline 物化为 top/bottom。
//!
//! chrome oracle（/mnt/c/zw-tmp/p4450，2026-12-05，headless 780×493）：
//! wm-propagation-body-032 案形（body vrl、div 100×100、p 359×36 无 margin
//! 声明）BODY 475、d 贴右缘、p 与 d 间 16px 列 gap、p 与 d 同顶；作者显式
//! margin-top:16px 形 chrome 仍消费物理 y=16（物理声明恒物理，逻辑化只改
//! UA 默认声明形态）。
use zero_layout_engine::{LayoutEngine, LayoutResult};

fn compute(html: &str) -> (zero_dom::Document, LayoutResult) {
    let doc = zero_dom::parse_html(html);
    let mut sys = zero_style_system::StyleSystem::new();
    sys.set_viewport(780.0_f64, 493.0);
    let styles = sys.compute_styles(&doc, &[]);
    let mut engine = LayoutEngine::new(780.0, 493.0);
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

/// ① htb 恒等面：p 的 UA margin-block-start/end 1em 映射物理 top/bottom
/// 16px（root font-size 16px），inline 轴 0——与修码前 `margin: 1em 0` 同值。
#[test]
fn r4451_htb_ua_margin_block_maps_top_bottom() {
    let (doc, r) = compute(r#"<html><body style="margin:0"><p id="p">x</p></body></html>"#);
    let p = find_by_id(&r.root, "p", &doc).unwrap();
    assert_h("p margin_top (block-start)", p.margin_top, 16.0);
    assert_h("p margin_bottom (block-end)", p.margin_bottom, 16.0);
    assert_h("p margin_left", p.margin_left, 0.0);
    assert_h("p margin_right", p.margin_right, 0.0);
}

/// ② htb inline 组面：dd 的 UA margin-inline-start 40px 映射物理 left，
/// block 轴 0。
#[test]
fn r4451_htb_ua_margin_inline_start_maps_left() {
    let (doc, r) = compute(r#"<html><body style="margin:0"><dl><dd id="dd">x</dd></dl></body></html>"#);
    let dd = find_by_id(&r.root, "dd", &doc).unwrap();
    assert_h("dd margin_left (inline-start)", dd.margin_left, 40.0);
    assert_h("dd margin_right", dd.margin_right, 0.0);
    assert_h("dd margin_top", dd.margin_top, 0.0);
    assert_h("dd margin_bottom", dd.margin_bottom, 0.0);
}

/// ③ vrl 块轴面：显式 vrl 页 p 的 UA margin-block 1em（start/end 两侧各 1em）
/// 映射物理 right（block-start）/left（block-end），inline 轴（物理垂直）0。
/// 两侧 computed margin 均 16；末子 block-end margin collapse 出 body 不计入
/// body shrink 宽（chrome BODY 475=100+16+359 同构），几何消费面由 ⑤ 钉死。
#[test]
fn r4451_vrl_ua_margin_block_maps_right_left() {
    let (doc, r) =
        compute(r#"<html style="writing-mode:vertical-rl"><body style="margin:0"><p id="p">x</p></body></html>"#);
    let p = find_by_id(&r.root, "p", &doc).unwrap();
    assert_h("p margin_right (block-start)", p.margin_right, 16.0);
    assert_h("p margin_left (block-end)", p.margin_left, 16.0);
    assert_h("p margin_top", p.margin_top, 0.0);
    assert_h("p margin_bottom", p.margin_bottom, 0.0);
}

/// ④ vrl inline 组面：blockquote 的 UA margin-block 1em＋margin-inline 40px
/// 全映射——vrl inline 轴=物理垂直（inline-start=top），四边 16/16/40/40。
#[test]
fn r4451_vrl_ua_margin_inline_maps_top_bottom() {
    let (doc, r) = compute(
        r#"<html style="writing-mode:vertical-rl"><body style="margin:0"><blockquote id="q">x</blockquote></body></html>"#,
    );
    let q = find_by_id(&r.root, "q", &doc).unwrap();
    assert_h("q margin_top (inline-start)", q.margin_top, 40.0);
    assert_h("q margin_bottom (inline-end)", q.margin_bottom, 40.0);
    assert_h("q margin_right (block-start)", q.margin_right, 16.0);
    assert_h("q margin_left (block-end)", q.margin_left, 16.0);
}

/// ⑤ 032 案形几何（body 传播页）：div 100×100＋p 359×36 均无 margin 声明
///（p 走 UA margin-block 1em）→ body 宽 475（100＋16 列 gap＋359）、d 贴
/// body 右缘（相对 x=375）、p 列占左侧（相对 x=0）、p 与 d 同顶、p
/// margin_right=16。chrome oracle 同构（BODY 475、gap 16、同顶 y=0）。
#[test]
fn r4451_propagation_column_gap_geometry() {
    let (doc, r) = compute(
        r#"<html><body id="bd" style="writing-mode:vertical-rl;margin:0"><div id="d" style="width:100px;height:100px;background:blue"></div><p id="p" style="width:359px;height:36px"></p></body></html>"#,
    );
    let bd = find_by_id(&r.root, "bd", &doc).unwrap();
    assert_h("body w (outer Σ)", bd.width, 475.0);
    let d = find_by_id(&r.root, "d", &doc).unwrap();
    let p = find_by_id(&r.root, "p", &doc).unwrap();
    assert_h("d x rel body (右缘)", d.x, 375.0);
    assert_h("p x rel body (左列)", p.x, 0.0);
    assert_h("d y rel body", d.y, 0.0);
    assert_h("p y rel body (与 d 同顶)", p.y, 0.0);
    assert_h("p margin_right (列 gap)", p.margin_right, 16.0);
}
