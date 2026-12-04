//! R5467 缺陷 2¹² 钉：正交链交换帧 % 尺寸解析基址错位——taffy 把子 % 对父 taffy
//! 槽可用空间解析（junk：img height:50% 竖排 auto p → 400＝50%×ICB 宽 800），
//! 交换前按轴映射预解析：物理高 % 对父 CSS height Px 定值、物理宽 % 对父 CSS
//! width Px 定值；indefinite → 0（css-sizing-3 §5.2.2：% 对 auto 高 CB → auto →
//! replaced 无固有/attr 信号 → 用值 0；taffy auto 路径实测塌向可用空间非 0，直写）。
//!
//! oracle（chrome headless，/tmp/zw-oracle212/，2026-12-04）：indefinite CB →
//! IMG 40×0、definite CB 200 → IMG 40×100、attr height=30 + CSS 50% → IMG 40×0
//! （presentational hint 被 CSS 覆盖）、width:50% 块轴 auto CB → IMG 0×30。
//!
//! 域守卫：htb 孪生（横排 % → 0 既有口径）与 kill-switch `ZW_ORTHO_PCT_AXIS=0`
//! （见 r5467_orthog_pct_axis_kill_switch.rs）。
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
fn pct_indefinite_cb_height() {
    // 竖排 auto p（嵌 h:300 div 隔离 body 高链），img height:50% → auto → 0。
    let html = r#"<html><body style="margin:0"><div style="height:300px"><p id="p" style="writing-mode:vertical-rl;margin:0;font-size:16px;line-height:1.25"><img id="img" style="width:40px;height:50%"></p></div></body></html>"#;
    let (doc, r) = compute(html);
    let p = find_by_id(&r.root, "p", &doc).expect("容器在树");
    let img = p.children.first().expect("img 盒在列");
    assert!(
        (img.width - 40.0).abs() < 0.5 && (img.height - 0.0).abs() < 0.5,
        "img height:50% 对 indefinite CB 应 40×0（chrome oracle；旧径 % 对 ICB junk 400），实得 {}x{}",
        img.width,
        img.height
    );
}

#[test]
fn pct_definite_cb_height() {
    // 竖排 p 定高 200（竖排行内轴＝物理高），img height:50% → 100。
    let html = r#"<html><body style="margin:0"><p id="p" style="writing-mode:vertical-rl;margin:0;height:200px;font-size:16px;line-height:1.25"><img id="img" style="width:40px;height:50%"></p></body></html>"#;
    let (doc, r) = compute(html);
    let p = find_by_id(&r.root, "p", &doc).expect("容器在树");
    let img = p.children.first().expect("img 盒在列");
    assert!(
        (img.width - 40.0).abs() < 0.5 && (img.height - 100.0).abs() < 0.5,
        "img height:50% 对 definite CB 200 应 40×100（50%×200，chrome oracle），实得 {}x{}",
        img.width,
        img.height
    );
}

#[test]
fn attr_overridden_by_css_pct() {
    // attr height=30 被 CSS height:50% 覆盖（presentational hint 优先级），
    // 50% 对 indefinite CB → 0；attr 注入门（双 auto）不触。
    let html = r#"<html><body style="margin:0"><div style="height:300px"><p id="p" style="writing-mode:vertical-rl;margin:0;font-size:16px;line-height:1.25"><img id="img" height="30" style="width:40px;height:50%"></p></div></body></html>"#;
    let (doc, r) = compute(html);
    let p = find_by_id(&r.root, "p", &doc).expect("容器在树");
    let img = p.children.first().expect("img 盒在列");
    assert!(
        (img.width - 40.0).abs() < 0.5 && (img.height - 0.0).abs() < 0.5,
        "attr height=30 + CSS height:50% 应 40×0（CSS 覆盖 attr，chrome oracle），实得 {}x{}",
        img.width,
        img.height
    );
}

#[test]
fn pct_width_block_axis_indefinite() {
    // 竖排 auto p，img width:50%（块轴）对 content-dependent CB 宽 → auto → 0，
    // height:30px 定值不受扰（chrome oracle IMG 0×30）。
    let html = r#"<html><body style="margin:0"><p id="p" style="writing-mode:vertical-rl;margin:0;font-size:16px;line-height:1.25"><img id="img" style="width:50%;height:30px"></p></body></html>"#;
    let (doc, r) = compute(html);
    let p = find_by_id(&r.root, "p", &doc).expect("容器在树");
    let img = p.children.first().expect("img 盒在列");
    assert!(
        (img.width - 0.0).abs() < 0.5 && (img.height - 30.0).abs() < 0.5,
        "img width:50% 对 auto CB 宽应 0×30（chrome oracle），实得 {}x{}",
        img.width,
        img.height
    );
}

#[test]
fn htb_twin_identity_guard() {
    // 横排孪生零触及（% → auto → 0 既有口径，R5467 域外）。
    let html = r#"<html><body style="margin:0"><p id="p" style="margin:0;font-size:16px;line-height:1.25"><img id="img" style="width:40px;height:50%"></p></body></html>"#;
    let (doc, r) = compute(html);
    let p = find_by_id(&r.root, "p", &doc).expect("容器在树");
    let img = p.children.first().expect("img 盒在列");
    assert!(
        (img.width - 40.0).abs() < 0.5 && (img.height - 0.0).abs() < 0.5,
        "htb 孪生 img 应 40×0（横排 % 对 auto 高既有口径），实得 {}x{}",
        img.width,
        img.height
    );
}
