//! R5467 缺陷 2¹⁴ 钉：竖排块子容器 extent 计子 trailing margin_bottom（CSS2
//! §10.6.2 auto 高含子 margin box）——2¹⁰ 臂 extent 读 y+h 漏尾 margin 挂账销案
//! （div 30×20 mb:10 → extent 20 应 30）。leading margin_top 已随子 y 位移计入
//! （mt 案两轴恒等，不属本刀）。
//!
//! oracle（chrome headless，/tmp/zw-oracle214/，2026-12-04）：mb → P 30×30、
//! mt → P 30×30 子 @y=10、ma → P 高 40（宽 50＝块轴 margin 另一族，本刀不涉）。
//!
//! 域守卫：无 margin 恒等与 kill-switch `ZW_ORTHO_REVERSE_EXTENT=0`
//!（见 r5467_orthog_block_child_margin_extent_kill_switch.rs，臂入口门同 2¹⁰）。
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
fn block_child_trailing_margin_extent() {
    // chrome oracle vdiv-mb：P 30×30（20+10），子 @y=0 不位移。
    let html = r#"<html><body style="margin:0"><div id="p" style="writing-mode:vertical-rl;margin:0;font-size:16px;line-height:1.25"><div id="d" style="width:30px;height:20px;margin-bottom:10px;background:#eee"></div></div></body></html>"#;
    let (doc, r) = compute(html);
    let p = find_by_id(&r.root, "p", &doc).expect("容器在树");
    assert!(
        (p.width - 30.0).abs() < 0.5 && (p.height - 30.0).abs() < 0.5,
        "mb 块子容器应 30×30（extent 含 trailing margin_bottom 10；旧径 30×20），实得 {}x{}",
        p.width,
        p.height
    );
}

#[test]
fn leading_margin_displacement_identity() {
    // chrome oracle vdiv-mt：P 30×30，子 @y=10（leading 位移既有口径零触及）。
    let html = r#"<html><body style="margin:0"><div id="p" style="writing-mode:vertical-rl;margin:0;font-size:16px;line-height:1.25"><div id="d" style="width:30px;height:20px;margin-top:10px;background:#eee"></div></div></body></html>"#;
    let (doc, r) = compute(html);
    let p = find_by_id(&r.root, "p", &doc).expect("容器在树");
    assert!(
        (p.width - 30.0).abs() < 0.5 && (p.height - 30.0).abs() < 0.5,
        "mt 块子容器应 30×30（既有口径），实得 {}x{}",
        p.width,
        p.height
    );
    let d = p.children.first().expect("子盒在列");
    assert!(
        (d.y - 10.0).abs() < 0.5,
        "mt 子盒应 @y=10（leading 位移既有口径），实得 {}",
        d.y
    );
}

#[test]
fn both_margins_height_matches_oracle() {
    // chrome oracle vdiv-ma：P 高 40（10+20+10）。宽 40 vs chrome 50＝块轴 margin
    // 列宽装配族另一挂账，本刀不涉（故只断高）。
    let html = r#"<html><body style="margin:0"><div id="p" style="writing-mode:vertical-rl;margin:0;font-size:16px;line-height:1.25"><div id="d" style="width:30px;height:20px;margin:10px;background:#eee"></div></div></body></html>"#;
    let (doc, r) = compute(html);
    let p = find_by_id(&r.root, "p", &doc).expect("容器在树");
    assert!(
        (p.height - 40.0).abs() < 0.5,
        "ma 块子容器高应 40（leading+box+trailing margin；旧径 30），实得 {}",
        p.height
    );
}

#[test]
fn bare_margin_identity_guard() {
    // 无 margin 恒等：30×20（旧径零扰动）。
    let html = r#"<html><body style="margin:0"><div id="p" style="writing-mode:vertical-rl;margin:0;font-size:16px;line-height:1.25"><div id="d" style="width:30px;height:20px;background:#eee"></div></div></body></html>"#;
    let (doc, r) = compute(html);
    let p = find_by_id(&r.root, "p", &doc).expect("容器在树");
    assert!(
        (p.width - 30.0).abs() < 0.5 && (p.height - 20.0).abs() < 0.5,
        "无 margin 容器应 30×20 恒等，实得 {}x{}",
        p.width,
        p.height
    );
}
