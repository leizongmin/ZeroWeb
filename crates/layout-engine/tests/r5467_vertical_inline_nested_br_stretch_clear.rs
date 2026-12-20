//! R5467 挂账⑦ 钉：竖排域含元素子的 inline 元素（span>br）交换帧 stretch 泄漏——
//! 5.4b 臂 `shrink_vertical_stretched_inline_extents` 旧 `is_inline_leaf` 门要求
//! 「无元素子」，span>br 在 `!is_atomic → return` 被跳过：taffy 交换帧 cross 槽把
//! 其物理高 stretch 到容器可用深（800），无清臂兜底（无元素子 inline 叶走 strut
//! 清臂，本域 return 保留垃圾）。
//!
//! 病理（探针＋chrome headless oracle 2026-12-04）：`<p vertical-rl><span>a<br>b
//! </span></p>` chrome span 37×8（br 断列两列）；ZW 旧 span 40×800（800=可用深泄漏，
//! 40=两列宽为测量闭包真值）。
//!
//! 修复：`!is_atomic` 臂改与 inline 叶同款 strut 清除（行高口径 20）。单向收缩门
//!（`new_h+0.5 < b.height`）与泄漏锚门（`|h − 父 content_width| ≤ 0.5`）不变，
//! 仅非泄漏态不触发。
//!
//! 挂账（非本刀域）：strut 20 vs chrome 内容深 8 属字体度量残差（R4468 叶臂同款
//! 挂账④族）；p auto 高 40（= 子块轴 extent，taffy 转置分支 sizing）待 R4431
//! viv 转置 slice。kill-switch `ZW_VIV_SIZING=0`（5.4b 既有开关）。

use zero_layout_engine::types::LayoutBox;
use zero_layout_engine::{LayoutEngine, LayoutResult};

fn compute(html: &str) -> LayoutResult {
    let doc = zero_dom::parse_html(html);
    let mut sys = zero_style_system::StyleSystem::new();
    sys.set_viewport(800.0, 600.0);
    let styles = sys.compute_styles(&doc, &[]);
    let mut engine = LayoutEngine::new(800.0, 600.0);
    engine.compute(&doc, &styles)
}

/// 按 DOM id 找盒（深度优先）。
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

#[test]
fn span_with_br_stretch_leak_cleared_to_strut() {
    // chrome oracle：span 37×8（两列）；修复前 ZW span 40×800（物理高=容器可用深
    // 泄漏）。修后物理高清到 strut（行高 20），宽保持测量闭包两列真值 40。
    let r = compute(
        r#"<html><body style="margin:0"><div><p id="p" style="writing-mode:vertical-rl;margin:0;font-size:16px;line-height:1.25"><span id="s">a<br>b</span></p></div></body></html>"#,
    );
    let doc = zero_dom::parse_html(r#"<html><body><div><p id="p"><span id="s">a<br>b</span></p></div></body></html>"#);
    let s = find_by_id(&r.root, "s", &doc).expect("span 盒在树");
    assert!(
        (s.height - 20.0).abs() < 0.5,
        "span>br 物理高应清到 strut 20（修复前 800=可用深泄漏），实得 {}",
        s.height
    );
    assert!(
        (s.width - 40.0).abs() < 0.5,
        "span>br 块轴宽应保持两列 40（测量闭包真值，br 断列），实得 {}",
        s.width
    );
    let p = find_by_id(&r.root, "p", &doc).expect("竖排 p 在树");
    assert!(
        (p.width - 40.0).abs() < 0.5,
        "p 块轴宽应收缩到内容 40（5.5 臂既有域），实得 {}",
        p.width
    );
}

#[test]
fn childless_span_strut_identity_unchanged() {
    // 回归守卫：无元素子 inline 叶（R4468 既有清臂域）恒等 20×20——门扩展不扰动。
    let r = compute(
        r#"<html><body style="margin:0"><div><p id="p" style="writing-mode:vertical-rl;margin:0;font-size:16px;line-height:1.25"><span id="s">a</span></p></div></body></html>"#,
    );
    let doc = zero_dom::parse_html(r#"<html><body><div><p id="p"><span id="s">a</span></p></div></body></html>"#);
    let s = find_by_id(&r.root, "s", &doc).expect("span 盒在树");
    assert!(
        (s.height - 20.0).abs() < 0.5 && (s.width - 20.0).abs() < 0.5,
        "无元素子叶应保持 strut 20×20（R4468 既有域恒等），实得 {}x{}",
        s.width,
        s.height
    );
}

#[test]
fn nested_inline_element_child_also_cleared() {
    // 泛化守卫：嵌套 inline 元素子（span>b，无 br）同门清除——旧 return 域整族
    // 收口为 strut（同为泄漏态锚门限定，非泄漏态不触发）。
    let r = compute(
        r#"<html><body style="margin:0"><div><p id="p" style="writing-mode:vertical-rl;margin:0;font-size:16px;line-height:1.25"><span id="s"><b>a</b></span></p></div></body></html>"#,
    );
    let doc =
        zero_dom::parse_html(r#"<html><body><div><p id="p"><span id="s"><b>a</b></span></p></div></body></html>"#);
    let s = find_by_id(&r.root, "s", &doc).expect("span 盒在树");
    assert!(
        (s.height - 20.0).abs() < 0.5,
        "span>b 物理高应清到 strut 20（修复前同款可用深泄漏），实得 {}",
        s.height
    );
}
