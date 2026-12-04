//! R5467 缺陷 2¹⁰ 钉：正交反向域（父 htb → 子 vertical-rl）含**流内块级子**容器
//! 物理高写回——taffy 交换帧把容器高转置成 Σ子宽（junk），本臂以子盒终局物理
//! extent（max 子 y+h + 纵向 frame）双向覆写。
//!
//! oracle（chrome headless，/tmp/zw-oracle6/block-child-div*.html，2026-12-04）：
//! 单块 30×70 → 容器 30×70；双块 30×70+20×40 → 50×70（块流向水平堆列：宽 Σ列宽、
//! 高 max 子高）；双块 30×20×2 → 60×20（junk 60 > 真值 20，双向覆写证据）。
//!
//! 域守卫：htb 孪生（正常块堆叠）与 definite-height 容器零触及；混排（inline-level
//! 子）bail；kill-switch `ZW_ORTHO_REVERSE_EXTENT=0` 见
//! r5467_orthog_atomic_inline_extent_kill_switch.rs。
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
fn block_child_single_assembly() {
    let html = r#"<html><body style="margin:0"><div id="p" style="writing-mode:vertical-rl;margin:0;font-size:16px;line-height:1.25"><div style="width:30px;height:70px;background:#ddd"></div></div></body></html>"#;
    let (doc, r) = compute(html);
    let p = find_by_id(&r.root, "p", &doc).expect("容器在树");
    assert!(
        (p.width - 30.0).abs() < 0.5 && (p.height - 70.0).abs() < 0.5,
        "单块容器应 30×70（junk 高 30 双向覆写），实得 {}x{}",
        p.width,
        p.height
    );
    let child = p.children.first().expect("块子盒在列");
    assert!(
        (child.width - 30.0).abs() < 0.5
            && (child.height - 70.0).abs() < 0.5
            && (child.x - 0.0).abs() < 0.5
            && (child.y - 0.0).abs() < 0.5,
        "子盒应 30×70@(0,0)，实得 {}x{}@({},{})",
        child.width,
        child.height,
        child.x,
        child.y
    );
}

#[test]
fn block_child_two_stacked_assembly() {
    let html = r#"<html><body style="margin:0"><div id="p" style="writing-mode:vertical-rl;margin:0;font-size:16px;line-height:1.25"><div style="width:30px;height:70px;background:#ddd"></div><div style="width:20px;height:40px;background:#ccc"></div></div></body></html>"#;
    let (doc, r) = compute(html);
    let p = find_by_id(&r.root, "p", &doc).expect("容器在树");
    assert!(
        (p.width - 50.0).abs() < 0.5 && (p.height - 70.0).abs() < 0.5,
        "双块容器应 50×70（junk 高 Σ子宽 50 双向覆写为 max 子高 70），实得 {}x{}",
        p.width,
        p.height
    );
    let b1 = &p.children[0];
    let b2 = &p.children[1];
    assert!(
        (b1.width - 30.0).abs() < 0.5 && (b1.height - 70.0).abs() < 0.5 && (b1.x - 20.0).abs() < 0.5,
        "第一块右列 30×70@x=20（vertical-rl 右起堆列），实得 {}x{}@({},{})",
        b1.width,
        b1.height,
        b1.x,
        b1.y
    );
    assert!(
        (b2.width - 20.0).abs() < 0.5 && (b2.height - 40.0).abs() < 0.5 && (b2.x - 0.0).abs() < 0.5,
        "第二块左列 20×40@x=0，实得 {}x{}@({},{})",
        b2.width,
        b2.height,
        b2.x,
        b2.y
    );
}

#[test]
fn block_child_overshoot_bidirectional() {
    // junk（Σ子宽 60）> 真值（max 子高 20）：only-grow 回不去，双向覆写证据钉。
    let html = r#"<html><body style="margin:0"><div id="p" style="writing-mode:vertical-rl;margin:0;font-size:16px;line-height:1.25"><div style="width:30px;height:20px;background:#ddd"></div><div style="width:30px;height:20px;background:#ccc"></div></div></body></html>"#;
    let (doc, r) = compute(html);
    let p = find_by_id(&r.root, "p", &doc).expect("容器在树");
    assert!(
        (p.width - 60.0).abs() < 0.5 && (p.height - 20.0).abs() < 0.5,
        "overshoot 域容器应 60×20（junk 高 60 收缩回真值 20），实得 {}x{}",
        p.width,
        p.height
    );
}

#[test]
fn horizontal_twin_identity_guard() {
    // htb 孪生（正常块纵向堆叠）不在臂域：宽度=子宽、高度=Σ子高，物理流零触及。
    let html = r#"<html><body style="margin:0"><div id="p" style="margin:0;font-size:16px;line-height:1.25"><div style="width:30px;height:70px;background:#ddd"></div><div style="width:20px;height:40px;background:#ccc"></div></div></body></html>"#;
    let (doc, r) = compute(html);
    let p = find_by_id(&r.root, "p", &doc).expect("容器在树");
    assert!(
        (p.width - 800.0).abs() < 0.5 && (p.height - 110.0).abs() < 0.5,
        "htb 孪生应 800×110（块级宽度填充 CB＋块流纵向堆叠 70+40），实得 {}x{}",
        p.width,
        p.height
    );
}

#[test]
fn definite_height_identity_guard() {
    // 显式 height 域不触（junk 高不覆写用户定值）。
    let html = r#"<html><body style="margin:0"><div id="p" style="writing-mode:vertical-rl;margin:0;height:80px;font-size:16px;line-height:1.25"><div style="width:30px;height:70px;background:#ddd"></div></div></body></html>"#;
    let (doc, r) = compute(html);
    let p = find_by_id(&r.root, "p", &doc).expect("容器在树");
    assert!(
        (p.height - 80.0).abs() < 0.5,
        "definite height 80 零触及，实得 {}",
        p.height
    );
}

#[test]
fn mixed_inline_level_child_bails() {
    // 混排（块子＋inline-level 子）保守 bail：extent 不读 inline 子盒（原子子盒
    // 转置域由 2⁶/2⁹ 臂负责）。块子 30×70 + img：容器高不因本臂越权改动（ stays
    // junk 或原子臂值均接受——本钉只锁「不崩、块子仍在列」的域界）。
    let html = r#"<html><body style="margin:0"><div id="p" style="writing-mode:vertical-rl;margin:0;font-size:16px;line-height:1.25"><div style="width:30px;height:70px;background:#ddd"></div><img width="50" height="30"></div></body></html>"#;
    let (doc, r) = compute(html);
    let p = find_by_id(&r.root, "p", &doc).expect("容器在树");
    assert!(
        p.height.is_finite() && p.height > 0.5,
        "混排域 bail：容器高有限非塌，实得 {}",
        p.height
    );
    assert!(
        p.children.iter().any(|ch| (ch.width - 30.0).abs() < 0.5),
        "块子盒仍在列"
    );
}
