//! R5467 缺陷 2¹¹ 钉：竖排 IFC 原子子行内轴（物理 Y）margin 三处断链接通——
//! fragment y 计 leading margin_top、margin 字段随项值落盘（旧径硬编码 0.0，
//! 挂账 img-margin 原话）、extent 读 y+h+margin_bottom 计 trailing。
//!
//! oracle（chrome headless，/tmp/zw-oracle211/，2026-12-04）：img margin:5px →
//! 容器 60×40（＝5+30+5）、img-margin-bottom:5px → 50×35、双图 margin:5px →
//! 60×70（单列堆叠游标 5+30+5+5+20+5）、inline-block margin:5px → 40×80。
//!
//! 域守卫：htb 孪生（横排行盒 margin box 既有口径 800×40）与 kill-switch
//! `ZW_ORTHO_FRAG_MARGIN=0`（见 r5467_orthog_frag_margin_kill_switch.rs）。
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
fn img_margin_assembly() {
    let html = r#"<html><body style="margin:0"><p id="p" style="writing-mode:vertical-rl;margin:0;font-size:16px;line-height:1.25"><img width="50" height="30" style="margin:5px"></p></body></html>"#;
    let (doc, r) = compute(html);
    let p = find_by_id(&r.root, "p", &doc).expect("容器在树");
    assert!(
        (p.width - 60.0).abs() < 0.5 && (p.height - 40.0).abs() < 0.5,
        "img margin:5px 容器应 60×40（chrome oracle 恒等；旧径 60×30），实得 {}x{}",
        p.width,
        p.height
    );
    let img = p.children.first().expect("img 盒在列");
    assert!(
        (img.width - 50.0).abs() < 0.5 && (img.height - 30.0).abs() < 0.5 && (img.y - 5.0).abs() < 0.5,
        "img 盒应 50×30 且 y=5（leading margin_top 位移），实得 {}x{}@({},{})",
        img.width,
        img.height,
        img.x,
        img.y
    );
}

#[test]
fn trailing_margin_only_extent() {
    let html = r#"<html><body style="margin:0"><p id="p" style="writing-mode:vertical-rl;margin:0;font-size:16px;line-height:1.25"><img width="50" height="30" style="margin-bottom:5px"></p></body></html>"#;
    let (doc, r) = compute(html);
    let p = find_by_id(&r.root, "p", &doc).expect("容器在树");
    assert!(
        (p.width - 50.0).abs() < 0.5 && (p.height - 35.0).abs() < 0.5,
        "margin-bottom:5px 容器应 50×35（trailing margin 计入 extent），实得 {}x{}",
        p.width,
        p.height
    );
}

#[test]
fn two_atomic_stacked_margins() {
    let html = r#"<html><body style="margin:0"><p id="p" style="writing-mode:vertical-rl;margin:0;font-size:16px;line-height:1.25"><img width="50" height="30" style="margin:5px"><img width="40" height="20" style="margin:5px"></p></body></html>"#;
    let (doc, r) = compute(html);
    let p = find_by_id(&r.root, "p", &doc).expect("容器在树");
    assert!(
        (p.width - 60.0).abs() < 0.5 && (p.height - 70.0).abs() < 0.5,
        "双图 margin:5px 容器应 60×70（单列堆叠游标 5+30+5+5+20+5），实得 {}x{}",
        p.width,
        p.height
    );
    let img2 = &p.children[1];
    assert!(
        (img2.width - 40.0).abs() < 0.5 && (img2.y - 45.0).abs() < 0.5,
        "第二图应 40 宽 @y=45（游标 advance＋leading margin），实得 {}x{}@({},{})",
        img2.width,
        img2.height,
        img2.x,
        img2.y
    );
}

#[test]
fn inline_block_margins() {
    let html = r#"<html><body style="margin:0"><p id="p" style="writing-mode:vertical-rl;margin:0;font-size:16px;line-height:1.25"><span style="display:inline-block;width:30px;height:70px;margin:5px;background:#eee"></span></p></body></html>"#;
    let (doc, r) = compute(html);
    let p = find_by_id(&r.root, "p", &doc).expect("容器在树");
    assert!(
        (p.width - 40.0).abs() < 0.5 && (p.height - 80.0).abs() < 0.5,
        "inline-block margin:5px 容器应 40×80（chrome oracle 恒等），实得 {}x{}",
        p.width,
        p.height
    );
}

#[test]
fn htb_twin_identity_guard() {
    // 横排行盒 margin box 既有口径零触及（R536/R1719 域）。
    let html = r#"<html><body style="margin:0"><p id="p" style="margin:0;font-size:16px;line-height:1.25"><img width="50" height="30" style="margin:5px"></p></body></html>"#;
    let (doc, r) = compute(html);
    let p = find_by_id(&r.root, "p", &doc).expect("容器在树");
    assert!(
        (p.height - 40.0).abs() < 0.5,
        "htb 孪生行高应 40（margin box 30+5+5 既有口径），实得 {}",
        p.height
    );
}
