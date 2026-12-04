//! R5467 缺陷 2¹⁹ 钉：viv 叶 IFC 断列深度不约束标记集（`ZW_MIXED_EXTENT` 臂）。
//!
//! 集语义（`LayoutResult::viv_leaf_ifc_unconstrained_node_ids`）：mixed 竖排
//! walk 在 extent heal（2¹⁷/2¹⁸）门全过点标记 viv 叶——parent vertical + 自身
//! style vertical + 无流内块子。paint 侧（text.rs ifc_width pick）命中集切
//! INFINITY 单列。本钉锁成员边界：
//! - 入集：域 A（裸文本 auto 叶 m2）、域 B（span 元素子叶 m8）、域 C（definite
//!   height 叶 m7）——chrome oracle /tmp/zw-oracle217|218/ 十案定谳域；
//! - 不入：htb 自身 wm 叶（m9/m10，真混排域）、2¹⁶ 块子 fold 容器、域 B 的
//!   span 子盒（标记对象＝叶容器非行内子）、reverse 域叶（htb 父，2⁸ 载重——
//!   该域 col_ctx 深度=content_height 是修好的换行语义，钉 157.6）。

use zero_layout_engine::LayoutEngine;
use zero_layout_engine::types::LayoutBox;

fn find_by_id<'a>(b: &'a LayoutBox, id: &str, doc: &zero_dom::Document) -> Option<&'a LayoutBox> {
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

fn compute_body(inner: &str) -> (zero_dom::Document, zero_layout_engine::LayoutResult) {
    let html = format!(
        r#"<html><body style="margin:0"><div id="p" style="writing-mode:vertical-rl;margin:0;font-size:16px;line-height:1.25">{inner}</div></body></html>"#
    );
    let doc = zero_dom::parse_html(&html);
    let mut sys = zero_style_system::StyleSystem::new();
    sys.set_viewport(800.0, 600.0);
    let styles = sys.compute_styles(&doc, &[]);
    let mut engine = LayoutEngine::new(800.0, 600.0);
    let r = engine.compute(&doc, &styles);
    (doc, r)
}

fn assert_membership(doc: &zero_dom::Document, r: &zero_layout_engine::LayoutResult, id: &str, expected: bool) {
    let b = find_by_id(&r.root, id, doc).unwrap_or_else(|| panic!("{id} 盒在树"));
    let nid = b.node_id.expect("NodeId 在树");
    assert_eq!(
        r.viv_leaf_ifc_unconstrained_node_ids.contains(&nid),
        expected,
        "{id} 标记集成员应为 {expected}，实得 {}",
        r.viv_leaf_ifc_unconstrained_node_ids.contains(&nid)
    );
}

#[test]
fn viv_leaf_heal_domains_marked() {
    // 域 C（m7 definite height 叶）入集。
    let (doc, r) =
        compute_body(r#"<div id="d" style="height:20px;background:#eee">两行内容测试文本更长一些用于溢出观察</div>"#);
    assert_membership(&doc, &r, "d", true);
    // 域 B（m8 span 元素子叶）入集；span 子盒不入（标记对象＝叶容器）。
    let (doc, r) = compute_body(r#"<div id="d" style="background:#eee"><span id="s">span包裹文本</span></div>"#);
    assert_membership(&doc, &r, "d", true);
    assert_membership(&doc, &r, "s", false);
    // 域 A（m2 裸文本 auto 叶，chrome 塌 0 域）入集。
    let (doc, r) = compute_body(r#"<div id="d" style="background:#eee">两行内容测试文本更长一些用于溢出观察</div>"#);
    assert_membership(&doc, &r, "d", true);
}

#[test]
fn non_viv_leaf_domains_not_marked() {
    // htb 自身 wm 叶（m10 显式尺寸恒等域）不入集。
    let (doc, r) = compute_body(
        r#"<div id="d" style="writing-mode:horizontal-tb;width:30px;height:20px;background:#eee">文本</div>"#,
    );
    assert_membership(&doc, &r, "d", false);
    // htb 自身 wm auto 叶（m9 shrink-to-fit 恒等域）不入集。
    let (doc, r) = compute_body(
        r#"<div id="d" style="writing-mode:horizontal-tb;background:#eee">两行内容测试文本更长一些用于溢出观察</div>"#,
    );
    assert_membership(&doc, &r, "d", false);
    // 2¹⁶ 块子 fold 容器不入集（块子 g 为域 A viv 叶、入集属预期）。
    let (doc, r) = compute_body(
        r#"<div id="c" style="background:#eee"><div id="g" style="height:30px;background:#ddd">块内文本</div></div>"#,
    );
    assert_membership(&doc, &r, "c", false);
}

#[test]
fn reverse_domain_leaf_not_marked() {
    // reverse 域（htb 父 + vertical 子，R5467 缺陷 2 已修域）：pstyle 非 vertical
    // → 永不入集。该域 col_ctx 深度=content_height 是修好的换行语义（Σ列宽钉
    // 157.6），换 INFINITY 毁 2⁸——本钉为载重保护。
    let html = r#"<html><body style="margin:0"><div id="p" style="writing-mode:vertical-rl;margin:0;font-size:16px;line-height:1.25">单列纵排文本</div></body></html>"#;
    let doc = zero_dom::parse_html(html);
    let mut sys = zero_style_system::StyleSystem::new();
    sys.set_viewport(800.0, 600.0);
    let styles = sys.compute_styles(&doc, &[]);
    let mut engine = LayoutEngine::new(800.0, 600.0);
    let r = engine.compute(&doc, &styles);
    let b = find_by_id(&r.root, "p", &doc).expect("盒在树");
    let nid = b.node_id.expect("NodeId 在树");
    assert!(
        !r.viv_leaf_ifc_unconstrained_node_ids.contains(&nid),
        "reverse 域叶（htb 父）不得入集（2⁸ 载重）"
    );
    // 盒面语义不变（2⁸ 同构）：宽 = 单列 line_height。
    assert!(
        (b.width - 20.0).abs() < 0.5,
        "reverse 域叶宽应保持单列 20，实得 {}",
        b.width
    );
}
