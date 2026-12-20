//! R4450：principal writing mode body 传播臂＋根盒字段对齐。
//!
//! css-writing-modes-3 §8 #principal-flow：根元素有第一个 body element 子时，
//! principal writing mode **无条件**取其 writing-mode（html 自身值不参与裁决）。
//! chrome oracle（/tmp/zw-tmp/p4450，2026-12-05，headless 780×493）双案定谳：
//! html 无声明与显式 horizontal-tb 均传播（032/032b：div 100×100 贴右上角
//! x≈658＝右缘-滚动条 gutter），body 自身布局保持不变（BODY 100×395 不重置）。
//!
//! ZW 链路：root_cb_writing_mode 传播臂（tree.rs）→ 根 available space 转置
//!（R5498，engine.rs）→ 根盒 writing_mode 字段对齐 principal mode（本刀
//! engine.rs——normalize_vertical_root_extent / anchor_vrl·vlr·slr_root_* 全链
//! gate 信源）→ 根 extent 归位 ICB 宽（R4437）→ vrl 子右缘锚定（R4429）。
//!
//! 案形用单 div 页（032 主形）；body 带 `margin:0` 规避 UA margin 域 viv 多子
//! 病理（多子页 d 拉伸/列 gap 差属 viv sizing 既有域，显式页同形复现——挂账，
//! 非本刀语义域）。
use zero_layout_engine::{LayoutEngine, LayoutResult};
use zero_style_system::property::types::WritingModeValue;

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

/// ① 032 形：html 无声明＋body vertical-rl＋div 100×100。
/// principal mode = vrl（body 传播）→ 根帧转置、根 extent shrink 锚右
///（R4464 re-domain：taffy shrink 100 + anchor_vrl_root_box delta 680）、
/// body 铺满根 content（局部 x=0，abs 680）、div 贴 body 右缘起点（相对 x=0）。
#[test]
fn r4450_body_vrl_propagates_root_frame() {
    let (doc, r) = compute(
        r#"<html><body id="bd" style="writing-mode:vertical-rl;margin:0"><div id="d" style="width:100px;height:100px;background:blue"></div></body></html>"#,
    );
    assert!(
        matches!(r.root.writing_mode, WritingModeValue::VerticalRl),
        "root box 字段应对齐 principal mode vrl，got {:?}",
        r.root.writing_mode
    );
    assert_h("root w", r.root.width, 100.0);
    assert_h("root h", r.root.height, 493.0);
    assert_h("root x (右缘锚定)", r.root.x, 680.0);
    let bd = find_by_id(&r.root, "bd", &doc).unwrap();
    assert_h("body w", bd.width, 100.0);
    assert_h("body x rel root (局部)", bd.x, 0.0);
    let d = find_by_id(&r.root, "d", &doc).unwrap();
    assert_h("d w", d.width, 100.0);
    // d 坐标相对 body（LayoutBox.x 相对父）——块流起点＝body 右缘处相对 0。
    assert_h("d x rel body", d.x, 0.0);
    assert_h("d y rel body", d.y, 0.0);
}

/// ② 032b 形：html **显式 horizontal-tb** 不阻断传播——spec #principal-flow
/// 根元素自身值不参与裁决（chrome oracle 与 ① 同位）。
#[test]
fn r4450_explicit_htb_root_does_not_block_propagation() {
    let (doc, r) = compute(
        r#"<html style="writing-mode:horizontal-tb"><body id="bd" style="writing-mode:vertical-rl;margin:0"><div id="d" style="width:100px;height:100px;background:blue"></div></body></html>"#,
    );
    assert!(
        matches!(r.root.writing_mode, WritingModeValue::VerticalRl),
        "显式 htb 根仍应传播 body vrl，got {:?}",
        r.root.writing_mode
    );
    assert_h("root w", r.root.width, 100.0);
    assert_h("root x (右缘锚定)", r.root.x, 680.0);
    let bd = find_by_id(&r.root, "bd", &doc).unwrap();
    assert_h("body x rel root (局部)", bd.x, 0.0);
    let d = find_by_id(&r.root, "d", &doc).unwrap();
    assert_h("d x rel body", d.x, 0.0);
}

/// ③ body vertical-lr 传播：根帧 vlr、根 extent 归位 780、body 贴左缘（vlr
/// 块流左起）、div 相对 body (0,0)。
#[test]
fn r4450_body_vlr_propagates_left_anchor() {
    let (doc, r) = compute(
        r#"<html><body id="bd" style="writing-mode:vertical-lr;margin:0"><div id="d" style="width:100px;height:100px;background:blue"></div></body></html>"#,
    );
    assert!(matches!(r.root.writing_mode, WritingModeValue::VerticalLr));
    // R4464 re-domain：vlr 根 auto 块轴 shrink（taffy 100），左锚 x=0。
    assert_h("root w", r.root.width, 100.0);
    let bd = find_by_id(&r.root, "bd", &doc).unwrap();
    assert_h("body x (左缘)", bd.x, 0.0);
    let d = find_by_id(&r.root, "d", &doc).unwrap();
    assert_h("d w", d.width, 100.0);
    assert_h("d x rel body", d.x, 0.0);
}

/// ④ 不扰案：body 无 vertical（全 htb 页）→ 传播臂不进，普通 htb 布局
///（root 780×493、body 顶左、div 垂直堆叠）。
#[test]
fn r4450_htb_page_untouched() {
    let (doc, r) = compute(
        r#"<html><body id="bd" style="margin:0"><div id="d" style="width:100px;height:100px;background:blue"></div></body></html>"#,
    );
    assert!(matches!(r.root.writing_mode, WritingModeValue::HorizontalTb));
    assert_h("root w", r.root.width, 780.0);
    let bd = find_by_id(&r.root, "bd", &doc).unwrap();
    assert_h("body x", bd.x, 0.0);
    assert_h("body y", bd.y, 0.0);
    let d = find_by_id(&r.root, "d", &doc).unwrap();
    assert_h("d w", d.width, 100.0);
    assert_h("d y rel body", d.y, 0.0);
}

/// ⑤ 不扰案：根无 body element 子（html>div 直挂）→ 传播臂不进（无 body 可
/// 传播，回落根元素臂）。
#[test]
fn r4450_no_body_child_untouched() {
    let (doc, r) = compute(r#"<html><div id="d" style="width:100px;height:100px;background:blue"></div></html>"#);
    assert!(matches!(r.root.writing_mode, WritingModeValue::HorizontalTb));
    assert_h("root w", r.root.width, 780.0);
    let d = find_by_id(&r.root, "d", &doc).unwrap();
    assert_h("d w", d.width, 100.0);
    assert_h("d x", d.x, 0.0);
    assert_h("d y", d.y, 0.0);
}

/// ⑥ 显式 vrl 根回归防护：html 自身 vertical-rl（既有绿案域）→ 传播臂与字段
/// 写入均 no-op（root_cb_wm == 自身值）。R4464 re-domain 后根 shrink 锚右
///（100@680），body 铺满 content（局部 0）——chrome 两形探针同律
///（/tmp/zw-p4443/absprobe4437/cbody.xhtml：HTML 720x0x60 锚右）。
#[test]
fn r4450_explicit_vrl_root_unchanged() {
    let (doc, r) = compute(
        r#"<html style="writing-mode:vertical-rl"><body id="bd" style="margin:0"><div id="d" style="width:100px;height:100px;background:blue"></div></body></html>"#,
    );
    assert!(matches!(r.root.writing_mode, WritingModeValue::VerticalRl));
    assert_h("root w", r.root.width, 100.0);
    assert_h("root x (右缘锚定)", r.root.x, 680.0);
    let bd = find_by_id(&r.root, "bd", &doc).unwrap();
    assert_h("body x rel root (局部)", bd.x, 0.0);
    let d = find_by_id(&r.root, "d", &doc).unwrap();
    assert_h("d x rel body", d.x, 0.0);
}

/// ⑦ body 显式 horizontal-tb 不传播：html 无声明＋body htb → 非 vertical 不进
/// 传播臂，root 保持 htb 形。
#[test]
fn r4450_explicit_htb_body_no_propagation() {
    let (doc, r) = compute(
        r#"<html><body id="bd" style="writing-mode:horizontal-tb;margin:0"><div id="d" style="width:100px;height:100px;background:blue"></div></body></html>"#,
    );
    assert!(matches!(r.root.writing_mode, WritingModeValue::HorizontalTb));
    assert_h("root w", r.root.width, 780.0);
    let bd = find_by_id(&r.root, "bd", &doc).unwrap();
    assert_h("body x", bd.x, 0.0);
    let d = find_by_id(&r.root, "d", &doc).unwrap();
    assert_h("d w", d.width, 100.0);
    assert_h("d y rel body", d.y, 0.0);
}
