//! R5467 缺陷 2¹⁸ 钉：viv 叶容器行内内容 extent 两域（`ZW_MIXED_EXTENT` 臂，
//! 2¹⁷ 域 A 同门）。
//!
//! 病理（chrome headless oracle /tmp/zw-oracle217/ 十案＋/tmp/zw-oracle218/
//! 变体，2026-12-05 定谳，run.md 2¹⁸ 取证段）：
//! - 域 B（span 元素子）：span 有 taffy 子盒 → 测量闭包不触发 → viv 叶物理高
//!   直通 taffy 交换帧 junk 800。chrome m8 值 29.33 与内容无关（纯 latin
//!   "span" 同 29.33、纯 CJK "包裹文本" 塌 0）＝chrome viv 叶 IFC strut quirk
//!   域，无可跟随的 content-based oracle——ZW 取同源 IFC 无约束重测内容真值
//!   （INFINITY 单列 max-content，2⁸ viv_span_heal 同口径），销 800 junk。
//! - 域 C（definite height）：`height:20px` 作列断深度入测量闭包逐字断列
//!   18 列 Σ360 写宽；chrome 20×20——显式 height 不作列断深度，单列不折行
//!   溢出。分派键＝叶**自身** height（DBG218：误用父高时 m7 落域 A 面被门静默拒）。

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

fn compute_body(
    inner: &str,
) -> (
    zero_dom::Document,
    LayoutEngine,
    zero_layout_engine::LayoutResult,
    zero_style_system::StyleSystem,
) {
    let html = format!(
        r#"<html><body style="margin:0"><div id="p" style="writing-mode:vertical-rl;margin:0;font-size:16px;line-height:1.25">{inner}</div></body></html>"#
    );
    let doc = zero_dom::parse_html(&html);
    let mut sys = zero_style_system::StyleSystem::new();
    sys.set_viewport(800.0, 600.0);
    let styles = sys.compute_styles(&doc, &[]);
    let mut engine = LayoutEngine::new(800.0, 600.0);
    let r = engine.compute(&doc, &styles);
    (doc, engine, r, sys)
}

#[test]
fn viv_leaf_span_text_extends_to_content_depth() {
    // 域 B（oracle m8）：span 元素子叶 extent = 内容单列深度（ZW 真值 99.20，
    // chrome 29.33 quirk 挂账），销 taffy junk 800；p 随域 2 fold 跟进同值。
    let (_doc, _e, r, _s) =
        compute_body(r#"<div id="d" style="background:#eee"><span id="s">span包裹文本</span></div>"#);
    for id in ["p", "d"] {
        let b = find_by_id(&r.root, id, &_doc).expect("盒在树");
        assert!(
            (b.width - 20.0).abs() < 0.5 && (b.height - 99.2).abs() < 1.0,
            "{id} 应为 20x99.2（内容单列深度），实得 {}x{}",
            b.width,
            b.height
        );
    }
}

#[test]
fn viv_leaf_definite_height_single_column_width() {
    // 域 C（oracle m7 chrome 恒等 20×20）：显式 height 不作列断深度，宽 = 单列
    // line_height；p 随 2¹⁵ margin-box Σ 跟进。
    let (_doc, _e, r, _s) =
        compute_body(r#"<div id="d" style="height:20px;background:#eee">两行内容测试文本更长一些用于溢出观察</div>"#);
    for id in ["p", "d"] {
        let b = find_by_id(&r.root, id, &_doc).expect("盒在树");
        assert!(
            (b.width - 20.0).abs() < 0.5 && (b.height - 20.0).abs() < 0.5,
            "{id} 应为 20x20（单列宽+显式高），实得 {}x{}",
            b.width,
            b.height
        );
    }
}

#[test]
fn viv_leaf_explicit_size_identity_guards() {
    // 显式尺寸直通守卫（oracle m1/m4/m10 恒等域）：域 C 门 width Auto 限定，
    // 显式宽（含 htb 子）零扰动。
    for (label, inner, w, h) in [
        (
            "m1",
            r#"<div id="d" style="width:30px;height:20px;background:#eee"></div>"#,
            30.0,
            20.0,
        ),
        (
            "m4",
            r#"<div id="d" style="width:30px;height:40px;background:#eee"></div>"#,
            30.0,
            40.0,
        ),
        (
            "m10",
            r#"<div id="d" style="writing-mode:horizontal-tb;width:30px;height:20px;background:#eee"></div>"#,
            30.0,
            20.0,
        ),
    ] {
        let (doc, _e, r, _s) = compute_body(inner);
        let d = find_by_id(&r.root, "d", &doc).expect("盒在树");
        assert!(
            (d.width - w).abs() < 0.5 && (d.height - h).abs() < 0.5,
            "{label} 应恒等 {}x{}，实得 {}x{}",
            w,
            h,
            d.width,
            d.height
        );
    }
}
