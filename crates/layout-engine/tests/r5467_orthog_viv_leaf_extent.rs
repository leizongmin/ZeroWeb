//! R5467 缺陷 2¹⁷ 钉：viv 叶容器行内轴 extent 塌 ICB（css-writing-modes-3 §7.1）
//! ——writing-mode 为继承属性，竖排容器内未显式声明子块 style wm 随父（vrl），
//! 纯文本 auto 叶 chrome 塌 0（ZW 旧径 800 直通）；min/max_height Px 钳生效；
//! 显式 height/显式 htb 子恒等守卫。
//!
//! oracle（chrome headless，/tmp/zw-oracle217/，2026-12-05，virtual-time 复核）：
//! 纯文本叶 → d/p 20×0、min-height:20 → 20×20、显式 height → 直通、显式 htb
//! 纯文本 → 96×20（shrink-to-fit 恒等守卫）。
//!
//! 域守卫：显式尺寸/显式 htb/span 子恒等与 kill-switch `ZW_MIXED_EXTENT=0`
//!（见 r5467_orthog_viv_leaf_extent_kill_switch.rs，臂入口门）。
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
fn viv_leaf_text_auto_extent_collapses_to_zero() {
    // chrome oracle m2：p/d 20×0（纯文本 auto 叶 chrome 塌 0；旧径 20×800 直通）。
    let html = r#"<html><body style="margin:0"><div id="p" style="writing-mode:vertical-rl;margin:0;font-size:16px;line-height:1.25"><div id="d" style="background:#eee">文本内容测试</div></div></body></html>"#;
    let (doc, r) = compute(html);
    let d = find_by_id(&r.root, "d", &doc).expect("叶容器在树");
    assert!(
        (d.width - 20.0).abs() < 0.5 && (d.height - 0.0).abs() < 0.5,
        "viv 叶纯文本 auto 应 20×0（chrome 塌 0 语义；旧径 20×800），实得 {}x{}",
        d.width,
        d.height
    );
    let p = find_by_id(&r.root, "p", &doc).expect("容器在树");
    assert!(
        (p.width - 20.0).abs() < 0.5 && (p.height - 0.0).abs() < 0.5,
        "容器 extent 应随叶 20×0（域 2 fold），实得 {}x{}",
        p.width,
        p.height
    );
}

#[test]
fn viv_leaf_multiline_text_same_collapse() {
    // chrome oracle m5：多行文本叶同样塌 0（0 与内容量无关）。
    let html = r#"<html><body style="margin:0"><div id="p" style="writing-mode:vertical-rl;margin:0;font-size:16px;line-height:1.25"><div id="d" style="background:#eee">多行文本内容测试一段较长的文字用于观察换行行为</div></div></body></html>"#;
    let (doc, r) = compute(html);
    let d = find_by_id(&r.root, "d", &doc).expect("叶容器在树");
    assert!(
        (d.width - 20.0).abs() < 0.5 && (d.height - 0.0).abs() < 0.5,
        "多行文本叶应 20×0（chrome 塌 0 与内容量无关），实得 {}x{}",
        d.width,
        d.height
    );
}

#[test]
fn viv_leaf_min_height_clamps_collapse() {
    // chrome oracle m6：min-height:20px 钳生效 → 20×20。
    let html = r#"<html><body style="margin:0"><div id="p" style="writing-mode:vertical-rl;margin:0;font-size:16px;line-height:1.25"><div id="d" style="min-height:20px;background:#eee">文本内容测试</div></div></body></html>"#;
    let (doc, r) = compute(html);
    let d = find_by_id(&r.root, "d", &doc).expect("叶容器在树");
    assert!(
        (d.width - 20.0).abs() < 0.5 && (d.height - 20.0).abs() < 0.5,
        "min-height:20 应钳塌 0 至 20×20，实得 {}x{}",
        d.width,
        d.height
    );
    let p = find_by_id(&r.root, "p", &doc).expect("容器在树");
    assert!(
        (p.height - 20.0).abs() < 0.5,
        "容器 extent 应随钳后叶 20，实得 {}",
        p.height
    );
}

#[test]
fn explicit_height_and_htb_child_identity() {
    // chrome oracle m4/m9/m10 恒等守卫：显式 height 直通（30×40）、显式 htb 子
    // shrink-to-fit 恒等（96×20）、显式 htb 显式尺寸恒等（30×20）。
    let cases = [
        (
            r#"<div id="d" style="width:30px;height:40px;background:#eee"></div>"#,
            30.0,
            40.0,
        ),
        (
            r#"<div id="d" style="writing-mode:horizontal-tb;background:#eee">文本内容测试</div>"#,
            96.0,
            20.0,
        ),
        (
            r#"<div id="d" style="writing-mode:horizontal-tb;width:30px;height:20px;background:#eee"></div>"#,
            30.0,
            20.0,
        ),
    ];
    for (inner, w, h) in cases {
        let html = format!(
            r#"<html><body style="margin:0"><div id="p" style="writing-mode:vertical-rl;margin:0;font-size:16px;line-height:1.25">{inner}</div></body></html>"#
        );
        let (doc, r) = compute(&html);
        let d = find_by_id(&r.root, "d", &doc).expect("子块在树");
        assert!(
            (d.width - w).abs() < 0.5 && (d.height - h).abs() < 0.5,
            "显式域恒等守卫应 {w}x{h}，实得 {}x{}（inner 片段 {}）",
            d.width,
            d.height,
            &inner[..24]
        );
    }
}
