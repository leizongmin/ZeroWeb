//! R5467 挂账⑤ 钉：竖排反向域 width 块轴关键字 extent——12.0 臂
//! `orthog_reverse_block_extent` 旧门 `width:Auto` 限定把 min-content/max-content/
//! fit-content(L) 全 bail：正交交换帧对反向边无测量臂，关键字域无恢复路径，
//! taffy 塌值 0 直通终局（kill-switch 探针实得 0，含 fit-content(100px)）。
//!
//! chrome headless oracle（2026-12-04，/tmp/zw-oracle3）：块轴关键字 = 内容 extent，
//! fit-content arg 无钳语义（w5 fit-content(10px)→20、m4 fit-content(50px)→60，
//! min-content≡max-content≡auto≡Σ列宽；css-sizing-3 §5.2 块轴 min/max-content =
//! content block size，fit-content 公式的 min-content 地板=extent 恒压过 arg）。
//!
//! 修复：门收编三关键字（is_width_keyword）→ 同一 IFC Σ列宽 action，**双向写**
//!（converter 映射值不可信，撤 only-grow；Auto 域 only-grow 口径不变）；
//! min/max-width Px 钳与显式 Px/% 不触口径维持。
//!
//! 挂账（非本刀域）：h 值 197 vs oracle 171.64 = estimate-vs-real 字体度量跨源
//!（挂账③族）；显式宽/stretch 域维持 FIXME。

use zero_layout_engine::types::LayoutBox;
use zero_layout_engine::{LayoutEngine, LayoutResult};

fn compute_width(style: &str, text: &str) -> f32 {
    let html = format!(
        r#"<html><body style="margin:0"><div><p id="p" style="writing-mode:vertical-rl;margin:0;font-size:16px;line-height:1.25;{}">{}</p></div></body></html>"#,
        style, text
    );
    let doc = zero_dom::parse_html(&html);
    let mut sys = zero_style_system::StyleSystem::new();
    sys.set_viewport(800.0, 600.0);
    let styles = sys.compute_styles(&doc, &[]);
    let mut engine = LayoutEngine::new(800.0, 600.0);
    let r: LayoutResult = engine.compute(&doc, &styles);
    let doc2 = zero_dom::parse_html(&html);
    find_by_id(&r.root, "p", &doc2).expect("p 在树").width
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
fn single_line_keyword_widths_equal_content_extent() {
    // oracle 同值：min/max/fit-content(100px)/fit-content(10px) 单行全 = 20。
    // 修复前病理：关键字全族塌 0（交换帧反向边无测量臂，arm 外无恢复路径）。
    for (sty, tag) in [
        ("width:min-content", "min-content"),
        ("width:max-content", "max-content"),
        ("width:fit-content(100px)", "fit-content(100px)"),
        ("width:fit-content(10px)", "fit-content(10px)"),
    ] {
        let w = compute_width(sty, "Hello World Example Text");
        assert!(
            (w - 20.0).abs() < 0.5,
            "单行 {} 块轴宽应 = 内容 extent 20（oracle 同值），实得 {}",
            tag,
            w
        );
    }
}

#[test]
fn multiline_br_keyword_widths_three_columns() {
    // oracle 同值：a<br>b<br>c 三列 min/max/fit-content(50px) 全 = 60（arg 50 不钳）。
    for (sty, tag) in [
        ("width:min-content", "min-content"),
        ("width:max-content", "max-content"),
        ("width:fit-content(50px)", "fit-content(50px)"),
    ] {
        let w = compute_width(sty, "a<br>b<br>c");
        assert!(
            (w - 60.0).abs() < 0.5,
            "三列 {} 块轴宽应 = 3×行高 60（oracle 同值，arg 不钳），实得 {}",
            tag,
            w
        );
    }
}

#[test]
fn explicit_px_width_regression_guard() {
    // 回归守卫：显式 width:40px 不触本臂（taffy definite 正确），恒 40。
    let w = compute_width("width:40px", "Hello World Example Text");
    assert!(
        (w - 40.0).abs() < 0.5,
        "显式 40px 应恒 40（definite 域不触），实得 {}",
        w
    );
}

#[test]
fn auto_width_only_grow_identity() {
    // 回归守卫：Auto 域 only-grow 口径不变（R5467 缺陷 2 域），单行恒 20。
    let w = compute_width("width:auto", "Hello World Example Text");
    assert!(
        (w - 20.0).abs() < 0.5,
        "Auto 域应保持 20（缺陷 2 既有域恒等），实得 {}",
        w
    );
}
