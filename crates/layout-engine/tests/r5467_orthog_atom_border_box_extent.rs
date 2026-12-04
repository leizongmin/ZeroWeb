//! R5467 缺陷 2¹³ 钉：原子行内盒参排口径 content→border box 统一（非 img 扩展）——
//! measure Path B 尺寸表与 collect 原子臂对非 img inline-block 补 padding+border
//!（img_atom_border_box_extra 复用，border-box 声明豁免/none 边框/kill-switch 内建），
//! 消除「收集/重测不同源」：竖排原子 extent 读裸 CSS 高（input 60×24）而绘制盒是
//! taffy 终盒（68×32，UA frame 8×8）——extent 与绘制盒分裂（CSS2 §10.8.1 原子以
//! margin box 参排行盒；R5317 已立 img 同口径先例）。
//!
//! oracle（chrome headless，/tmp/zw-oracle213/，2026-12-04）：input 60×24 → 66×32
//!（chrome UA frame 6×8；本引擎 UA frame 8×8 → 68×32，UA stylesheet 校准差 2px
//! 挂账 style-system 域）、author frame span 68×32 逐字节恒等、无框 span 60×24。
//!
//! 域守卫：htb 孪生与 kill-switch `ZW_IMG_ATOM_BORDER_BOX=0`
//!（见 r5467_orthog_atom_border_box_extent_kill_switch.rs）。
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
fn input_border_box_extent_unified() {
    // UA form control（input 默认框 8×8）：extent 须与绘制盒同源（旧径 extent 读
    // 裸 CSS 60×24、绘制盒 68×32 分裂）。
    let html = r#"<html><body style="margin:0"><p id="p" style="writing-mode:vertical-rl;margin:0;font-size:16px;line-height:1.25"><input id="in" style="width:60px;height:24px"></p></body></html>"#;
    let (doc, r) = compute(html);
    let p = find_by_id(&r.root, "p", &doc).expect("容器在树");
    assert!(
        (p.width - 68.0).abs() < 0.5 && (p.height - 32.0).abs() < 0.5,
        "input 竖排容器应 68×32（extent＝taffy 终盒 border box；chrome oracle 66×32
         ＝UA frame 校准差 2px 挂账；旧径 68×24 分裂），实得 {}x{}",
        p.width,
        p.height
    );
    let input = p.children.first().expect("input 盒在列");
    assert!(
        (input.width - 68.0).abs() < 0.5 && (input.height - 32.0).abs() < 0.5,
        "input 绘制盒应 68×32（UA frame 8×8），实得 {}x{}",
        input.width,
        input.height
    );
}

#[test]
fn author_frame_span_exact_oracle() {
    // author frame（padding:2px + border:2px）：chrome oracle 68×32 逐字节恒等。
    let html = r#"<html><body style="margin:0"><p id="p" style="writing-mode:vertical-rl;margin:0;font-size:16px;line-height:1.25"><span id="s" style="display:inline-block;width:60px;height:24px;padding:2px;border:2px solid black"></span></p></body></html>"#;
    let (doc, r) = compute(html);
    let p = find_by_id(&r.root, "p", &doc).expect("容器在树");
    assert!(
        (p.width - 68.0).abs() < 0.5 && (p.height - 32.0).abs() < 0.5,
        "author frame span 容器应 68×32（chrome oracle 恒等；旧径 60×24），实得 {}x{}",
        p.width,
        p.height
    );
    let span = p.children.first().expect("span 盒在列");
    assert!(
        (span.width - 68.0).abs() < 0.5 && (span.height - 32.0).abs() < 0.5,
        "span 绘制盒应 68×32，实得 {}x{}",
        span.width,
        span.height
    );
}

#[test]
fn frameless_ib_identity_guard() {
    // 无框 inline-block：extra (0,0) 恒等（旧径零扰动）。
    let html = r#"<html><body style="margin:0"><p id="p" style="writing-mode:vertical-rl;margin:0;font-size:16px;line-height:1.25"><span id="s" style="display:inline-block;width:60px;height:24px"></span></p></body></html>"#;
    let (doc, r) = compute(html);
    let p = find_by_id(&r.root, "p", &doc).expect("容器在树");
    assert!(
        (p.width - 60.0).abs() < 0.5 && (p.height - 24.0).abs() < 0.5,
        "无框 span 容器应 60×24 恒等，实得 {}x{}",
        p.width,
        p.height
    );
}

#[test]
fn htb_input_twin_identity_guard() {
    // 横排孪生：input 行盒 extent 既有口径（LayoutBox 源已 border box）零触及。
    let html = r#"<html><body style="margin:0"><p id="p" style="margin:0;font-size:16px;line-height:1.25"><input id="in" style="width:60px;height:24px"></p></body></html>"#;
    let (doc, r) = compute(html);
    let p = find_by_id(&r.root, "p", &doc).expect("容器在树");
    assert!(
        (p.height - 32.0).abs() < 0.5,
        "htb 孪生行高应 32（input border box 既有口径），实得 {}",
        p.height
    );
}
