//! R5467 缺陷 2⁶ 钉：竖排反向正交域**原子行内子**（img/inline-block）容器物理高
//! ——行内 extent = 最深列深（css-writing-modes-4 §7.1 交换帧轴约定）。
//!
//! 塌陷机制（ZW_VPROBE_DBG 插桩定谳 2026-12-04）：原子子有 taffy 子盒 → 容器测量
//! 闭包不触发（文本-only 容器走 R4437 测量臂双轴正确）；子帧按「父书写模式」转置
//!（tree.rs 轴交换 gate=父 wm：子帧 taffy h = 物理宽），父帧按「父的父 htb」不转置
//!（taffy h = 物理高）——子盒以转置尺寸堆进未转置父帧，容器 taffy 高槽吃到子的
//! 物理宽。修复前病理：img 50×30 → 容器高 50（应 30）；ib 30×70 → 高 30（应 70）；
//! img CSS 40×60 → 高 40（应 60）。
//!
//! chrome headless oracle（2026-12-04，/tmp/zw-oracle5）：img-only h=30、ib h=70、
//! img-css h=60、img-mixed h=45.11（ZW 文本 advance 估算余差 ≈2.5 = 字体度量跨源
//! 挂账③族，钉容差域）。修复臂 = 12.0 臂扩高度写（col_ctx 重测 inline_extent =
//! max(f.y+f.height)，双向覆写；文本-only 域零扰动——无原子子不触）。

use zero_layout_engine::types::LayoutBox;
use zero_layout_engine::{LayoutEngine, LayoutResult};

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

fn layout(inner: &str) -> (LayoutResult, zero_dom::Document) {
    let html = format!(r#"<html><body style="margin:0">{}</body></html>"#, inner);
    let doc = zero_dom::parse_html(&html);
    let mut sys = zero_style_system::StyleSystem::new();
    sys.set_viewport(800.0, 600.0);
    let styles = sys.compute_styles(&doc, &[]);
    let mut engine = LayoutEngine::new(800.0, 600.0);
    let r: LayoutResult = engine.compute(&doc, &styles);
    let doc2 = zero_dom::parse_html(&html);
    (r, doc2)
}

#[test]
fn img_only_container_height_is_atom_depth() {
    // oracle h=30：img 50×30 原子深度 = 物理高；宽恒 = Σ列宽 50（12.0 臂既有域恒等）。
    let (r, doc2) = layout(
        r#"<p id="p" style="writing-mode:vertical-rl;margin:0;font-size:16px;line-height:1.25"><img width="50" height="30"></p>"#,
    );
    let p = find_by_id(&r.root, "p", &doc2).expect("p 在树");
    assert!(
        (p.height - 30.0).abs() < 0.5,
        "img-only 容器物理高应 = 原子深度 30（oracle 同值），实得 {}",
        p.height
    );
    assert!(
        (p.width - 50.0).abs() < 0.5,
        "img-only 容器物理宽应 = Σ列宽 50（缺陷 2 既有域恒等），实得 {}",
        p.width
    );
}

#[test]
fn inline_block_container_height_is_atom_depth() {
    // oracle h=70：inline-block 30×70 → 容器物理高 = 70（修复前塌 30 = 转置伪影）。
    let (r, doc2) = layout(
        r#"<p id="p" style="writing-mode:vertical-rl;margin:0;font-size:16px;line-height:1.25"><span style="display:inline-block;width:30px;height:70px;background:#eee"></span></p>"#,
    );
    let p = find_by_id(&r.root, "p", &doc2).expect("p 在树");
    assert!(
        (p.height - 70.0).abs() < 0.5,
        "inline-block 容器物理高应 = 原子深度 70（oracle 同值），实得 {}",
        p.height
    );
    assert!(
        (p.width - 30.0).abs() < 0.5,
        "inline-block 容器物理宽应 = Σ列宽 30，实得 {}",
        p.width
    );
}

#[test]
fn img_css_sizing_container_height_is_atom_depth() {
    // oracle h=60：img CSS width:40/height:60（grow 域——修复前塌 40 = 子物理宽）。
    let (r, doc2) = layout(
        r#"<p id="p" style="writing-mode:vertical-rl;margin:0;font-size:16px;line-height:1.25"><img style="width:40px;height:60px"></p>"#,
    );
    let p = find_by_id(&r.root, "p", &doc2).expect("p 在树");
    assert!(
        (p.height - 60.0).abs() < 0.5,
        "img CSS 40×60 容器物理高应 = 60（oracle 同值），实得 {}",
        p.height
    );
}

#[test]
fn img_with_text_mixed_extent_within_font_metric_tolerance() {
    // oracle h=45.11：文本 a/b advance（估算 47.6）+ img 深度 30 同列。跨源字体度量
    // 余差（挂账③族）钉容差域 [44, 51]；修复前病理 50 落在域内不可分辨——以宽恒
    // 50 与其余三钉共同锚定本刀。
    let (r, doc2) = layout(
        r#"<p id="p" style="writing-mode:vertical-rl;margin:0;font-size:16px;line-height:1.25">a<img width="50" height="30">b</p>"#,
    );
    let p = find_by_id(&r.root, "p", &doc2).expect("p 在树");
    assert!(
        (44.0..=51.0).contains(&p.height),
        "img+文本容器物理高应 = 30+文本 advance（oracle 45.11），实得 {}",
        p.height
    );
    assert!(
        (p.width - 50.0).abs() < 0.5,
        "img+文本容器物理宽应 = Σ列宽 50，实得 {}",
        p.width
    );
}

#[test]
fn text_only_container_height_identity_guard() {
    // 回归守卫：文本-only 域零扰动（无原子子不触高写，R4437 测量臂现状维持）。
    // ZW 文本 advance = 158（本钉零扰动值）；chrome oracle 实测 139.72
    //（/tmp/zw-oracle5 vlr case，2026-12-04 勘误——原注 "158.44" 无证据档案支持，
    // 系误写；差 ≈18px 归挂账③字体度量族）。
    let (r, doc2) = layout(
        r#"<p id="p" style="writing-mode:vertical-rl;margin:0;font-size:16px;line-height:1.25">Hello World Example</p>"#,
    );
    let p = find_by_id(&r.root, "p", &doc2).expect("p 在树");
    assert!(
        (p.height - 158.0).abs() < 0.5,
        "文本-only 容器物理高应维持 158（零扰动），实得 {}",
        p.height
    );
}

#[test]
fn definite_height_gate_untouched_by_atomic_children() {
    // 回归守卫：显式 height（50% of 300 = 150）不触本臂（高写门 height:auto 限定）。
    let (r, doc2) = layout(
        r#"<div style="height:300px"><p id="p" style="writing-mode:vertical-rl;margin:0;font-size:16px;line-height:1.25;height:50%"><img width="50" height="30"></p></div>"#,
    );
    let p = find_by_id(&r.root, "p", &doc2).expect("p 在树");
    assert!(
        (p.height - 150.0).abs() < 0.5,
        "显式 height:50% 应恒 150（definite 域不触），实得 {}",
        p.height
    );
}
