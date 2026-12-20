//! R5467 缺陷 2¹⁵ 钉：正交竖排块子容器物理宽（块轴）计子 margin-box Σ
//! （css-writing-modes-3 §7.1 × CSS2 §10.3.3）——taffy 交换帧对该反向边块轴无
//! 测量臂，junk 直通（ml-only 30 应 40、ma 40 应 50、ml/mr 分侧排列 x 恒 0）。
//! 修复臂在 2¹⁰ 块子分支内（orthog_reverse_extent_child），vrl restack 到
//! margin-box 列位（盒 x = content 右缘 − mr − w）。
//!
//! oracle（chrome headless，/tmp/zw-oracle215/，2026-12-05）：m-l P 40×20 D@x=10、
//! m-r P 40×20 D@x=0、m-a P 50×40 D@(10,10)、m-lr P 50×20 D@x=5。双块案折叠
//! 债（69 案 d1.x 3px 偏）不入钉。
//!
//! 域守卫：mt 行内轴恒等与 kill-switch `ZW_ORTHO_REVERSE_EXTENT=0`
//!（见 r5467_orthog_block_axis_margin_width_kill_switch.rs，臂入口门同 2¹⁰）。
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
fn margin_left_counts_and_displaces() {
    // chrome m-l：P 40×20，ml 10 计入宽且推盒 x=10。
    let html = r#"<html><body style="margin:0"><div id="p" style="writing-mode:vertical-rl;margin:0;font-size:16px;line-height:1.25"><div id="d" style="width:30px;height:20px;margin-left:10px;background:#eee"></div></div></body></html>"#;
    let (doc, r) = compute(html);
    let p = find_by_id(&r.root, "p", &doc).expect("容器在树");
    assert!(
        (p.width - 40.0).abs() < 0.5 && (p.height - 20.0).abs() < 0.5,
        "ml 块子容器应 40×20（Σ margin-box＝10+30+0；旧径 30），实得 {}x{}",
        p.width,
        p.height
    );
    let d = p.children.first().expect("子盒在列");
    assert!(
        (d.x - 10.0).abs() < 0.5,
        "ml 子盒应 x=10（vrl restack：40−mr0−w30），实得 {}",
        d.x
    );
}

#[test]
fn margin_right_counts_at_column_edge() {
    // chrome m-r：P 40×20，mr 10 计入宽、盒贴左 x=0。
    let html = r#"<html><body style="margin:0"><div id="p" style="writing-mode:vertical-rl;margin:0;font-size:16px;line-height:1.25"><div id="d" style="width:30px;height:20px;margin-right:10px;background:#eee"></div></div></body></html>"#;
    let (doc, r) = compute(html);
    let p = find_by_id(&r.root, "p", &doc).expect("容器在树");
    assert!(
        (p.width - 40.0).abs() < 0.5 && (p.height - 20.0).abs() < 0.5,
        "mr 块子容器应 40×20（Σ margin-box＝0+30+10；旧径 40 无 restack 时 x 偏），实得 {}x{}",
        p.width,
        p.height
    );
    let d = p.children.first().expect("子盒在列");
    assert!((d.x).abs() < 0.5, "mr 子盒应 x=0（盒贴列左、右隙 10），实得 {}", d.x);
}

#[test]
fn both_axes_full_margin_box() {
    // chrome m-a：P 50×40，子 @(10,10)——块轴 10+30+10、行内轴 10+20+10（2¹⁴）。
    let html = r#"<html><body style="margin:0"><div id="p" style="writing-mode:vertical-rl;margin:0;font-size:16px;line-height:1.25"><div id="d" style="width:30px;height:20px;margin:10px;background:#eee"></div></div></body></html>"#;
    let (doc, r) = compute(html);
    let p = find_by_id(&r.root, "p", &doc).expect("容器在树");
    assert!(
        (p.width - 50.0).abs() < 0.5 && (p.height - 40.0).abs() < 0.5,
        "ma 块子容器应 50×40（块轴 2¹⁵ + 行内轴 2¹⁴ 恒等 chrome），实得 {}x{}",
        p.width,
        p.height
    );
    let d = p.children.first().expect("子盒在列");
    assert!(
        (d.x - 10.0).abs() < 0.5 && (d.y - 10.0).abs() < 0.5,
        "ma 子盒应 @(10,10)，实得 @({},{})",
        d.x,
        d.y
    );
}

#[test]
fn asymmetric_margins_side_accurate() {
    // chrome m-lr（ml:5 mr:15）：P 50×20，盒 x=5（列右缘 50−mr 15−盒 30）。
    let html = r#"<html><body style="margin:0"><div id="p" style="writing-mode:vertical-rl;margin:0;font-size:16px;line-height:1.25"><div id="d" style="width:30px;height:20px;margin-left:5px;margin-right:15px;background:#eee"></div></div></body></html>"#;
    let (doc, r) = compute(html);
    let p = find_by_id(&r.root, "p", &doc).expect("容器在树");
    assert!(
        (p.width - 50.0).abs() < 0.5 && (p.height - 20.0).abs() < 0.5,
        "ml/mr 异值容器应 50×20，实得 {}x{}",
        p.width,
        p.height
    );
    let d = p.children.first().expect("子盒在列");
    assert!((d.x - 5.0).abs() < 0.5, "异值子盒应 x=5，实得 {}", d.x);
}

#[test]
fn inline_axis_margin_identity_guard() {
    // mt-only：块轴无 margin（宽 30 恒等 taffy 原生），行内轴 y=10 位移既有口径。
    let html = r#"<html><body style="margin:0"><div id="p" style="writing-mode:vertical-rl;margin:0;font-size:16px;line-height:1.25"><div id="d" style="width:30px;height:20px;margin-top:10px;background:#eee"></div></div></body></html>"#;
    let (doc, r) = compute(html);
    let p = find_by_id(&r.root, "p", &doc).expect("容器在树");
    assert!(
        (p.width - 30.0).abs() < 0.5 && (p.height - 30.0).abs() < 0.5,
        "mt 容器应 30×30（宽 30＝无块轴 margin 恒等；高 30＝2¹⁴ 行内轴），实得 {}x{}",
        p.width,
        p.height
    );
    let d = p.children.first().expect("子盒在列");
    assert!(
        (d.y - 10.0).abs() < 0.5 && d.x.abs() < 0.5,
        "mt 子盒应 @(0,10)，实得 @({},{})",
        d.x,
        d.y
    );
}
