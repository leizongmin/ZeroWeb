//! R5467 缺陷 2¹⁶ 钉：vertical-in-vertical 容器行内轴 extent 塌 ICB 修复
//! （css-writing-modes-3 §7.1 viv）——layout-time sizing 单子门不开（R5498 只给
//! postprocess 传）＋postprocess 无 taffy 重跑不补高 → 单叶 viv 容器高 800
//! 直通，外层 reverse 臂（2¹⁰）读未矫值连锁塌。修复臂 orthog_viv_block_extent
//! bottom-up 递归（子先矫父后读，调用点在 reverse walk 之前），extent
//! =max(子 y+h+mb) + frame_v（2¹⁰/2¹⁴ 同口径）。
//!
//! oracle（chrome headless，/tmp/zw-oracle216/，2026-12-05）：n1 P/IN 30×20、
//! n2 P/IN 50×40（layout-time width-set 已对域恒等零扰动）、nmb P/IN 30×30。
//!
//! 域守卫：kill-switch `ZW_VIV_EXTENT=0`（见 r5467_orthog_viv_extent_kill_switch.rs）。
//!
//! env 进程级单读域（R3858/R5152 教训）：本 bin 不设 env，默认臂开。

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

fn compute(html: &str) -> (zero_dom::Document, zero_layout_engine::types::LayoutResult) {
    let doc = zero_dom::parse_html(html);
    let mut sys = zero_style_system::StyleSystem::new();
    sys.set_viewport(800.0, 600.0);
    let styles = sys.compute_styles(&doc, &[]);
    let mut engine = LayoutEngine::new(800.0, 600.0);
    let r = engine.compute(&doc, &styles);
    (doc, r)
}

#[test]
fn single_leaf_extent_icb_collapse_healed() {
    // chrome n1：P/IN 30×20（修复前 IN 高 800＝ICB junk、P 连锁 800）。
    let html = r#"<html><body style="margin:0"><div id="p" style="writing-mode:vertical-rl;margin:0;font-size:16px;line-height:1.25"><div id="inner" style="writing-mode:vertical-rl;margin:0;font-size:16px;line-height:1.25"><div id="d" style="width:30px;height:20px;background:#eee"></div></div></div></body></html>"#;
    let (doc, r) = compute(html);
    let p = find_by_id(&r.root, "p", &doc).expect("外层在树");
    let inner = find_by_id(&r.root, "inner", &doc).expect("内层在树");
    assert!(
        (inner.width - 30.0).abs() < 0.5 && (inner.height - 20.0).abs() < 0.5,
        "内层单叶 viv 容器应 30×20（修复前高 800＝ICB junk），实得 {}x{}",
        inner.width,
        inner.height
    );
    assert!(
        (p.width - 30.0).abs() < 0.5 && (p.height - 20.0).abs() < 0.5,
        "外层 extent 应读已矫内层 30×20（2¹⁰ 链），实得 {}x{}",
        p.width,
        p.height
    );
}

#[test]
fn two_leaf_layout_time_domain_identity() {
    // chrome n2：P/IN 50×40（layout-time width-set 已对域——本臂恒等写守卫）。
    let html = r#"<html><body style="margin:0"><div id="p" style="writing-mode:vertical-rl;margin:0;font-size:16px;line-height:1.25"><div id="inner" style="writing-mode:vertical-rl;margin:0;font-size:16px;line-height:1.25"><div id="d1" style="width:30px;height:20px;background:#eee"></div><div id="d2" style="width:20px;height:40px;background:#ddd"></div></div></div></body></html>"#;
    let (doc, r) = compute(html);
    let p = find_by_id(&r.root, "p", &doc).expect("外层在树");
    let inner = find_by_id(&r.root, "inner", &doc).expect("内层在树");
    assert!(
        (inner.width - 50.0).abs() < 0.5 && (inner.height - 40.0).abs() < 0.5,
        "双叶 viv 容器应 50×40（既有域恒等），实得 {}x{}",
        inner.width,
        inner.height
    );
    assert!(
        (p.width - 50.0).abs() < 0.5 && (p.height - 40.0).abs() < 0.5,
        "外层应 50×40，实得 {}x{}",
        p.width,
        p.height
    );
}

#[test]
fn trailing_margin_fold_propagates() {
    // chrome nmb：P/IN 30×30（叶 mb:10 → 内层 extent 30＝2¹⁴ fold 同式，外层透传）。
    let html = r#"<html><body style="margin:0"><div id="p" style="writing-mode:vertical-rl;margin:0;font-size:16px;line-height:1.25"><div id="inner" style="writing-mode:vertical-rl;margin:0;font-size:16px;line-height:1.25"><div id="d" style="width:30px;height:20px;margin-bottom:10px;background:#eee"></div></div></div></body></html>"#;
    let (doc, r) = compute(html);
    let p = find_by_id(&r.root, "p", &doc).expect("外层在树");
    let inner = find_by_id(&r.root, "inner", &doc).expect("内层在树");
    assert!(
        (inner.height - 30.0).abs() < 0.5,
        "内层应 30×30（extent 含叶 trailing mb；修复前 800），实得 {}",
        inner.height
    );
    assert!((p.height - 30.0).abs() < 0.5, "外层透传应 30×30，实得 {}", p.height);
}

#[test]
fn htb_twin_identity_guard() {
    // 横排孪生（无 writing-mode）：30×20 透传恒等——非 viv 域零扰动。
    let html = r#"<html><body style="margin:0"><div id="p" style="margin:0;font-size:16px;line-height:1.25"><div id="inner" style="margin:0;font-size:16px;line-height:1.25"><div id="d" style="width:30px;height:20px;background:#eee"></div></div></div></body></html>"#;
    let (doc, r) = compute(html);
    let p = find_by_id(&r.root, "p", &doc).expect("外层在树");
    let inner = find_by_id(&r.root, "inner", &doc).expect("内层在树");
    assert!(
        (inner.width - 800.0).abs() < 0.5 && (inner.height - 20.0).abs() < 0.5,
        "htb 内层块宽 fill 视口（800×20 既有语义），实得 {}x{}",
        inner.width,
        inner.height
    );
    assert!((p.height - 20.0).abs() < 0.5, "htb 外层高 20 恒等，实得 {}", p.height);
}
