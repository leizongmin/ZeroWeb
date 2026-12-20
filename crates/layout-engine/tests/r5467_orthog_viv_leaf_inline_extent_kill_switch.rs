//! R5467 缺陷 2¹⁸ kill-switch 钉：`ZW_MIXED_EXTENT=0`（2¹⁷ 域 A/域 2 同臂门）
//! 关臂入口 → 域 B/C 回修复前 junk 签名（span 叶 20×800 交换帧直通、definite
//! height 叶逐字断列 Σ360）。独立 bin：env 进程级单读域（R3858/R5152），
//! set_var 须 unsafe（edition 2024）。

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

#[test]
fn kill_switch_restores_pre_218_junk_signatures() {
    // SAFETY: 测试进程单线程初始化前设 env，kill-switch OnceLock 未读（先例
    // 2¹⁰/2¹⁴/2¹⁷）。域 B/C 与 2¹⁷ 域 A/域 2 同臂门，kill 后各域一并回 junk。
    unsafe {
        std::env::set_var("ZW_MIXED_EXTENT", "0");
    }
    // 域 C junk 签名（m7）：content_height 20 作列断深度逐字断列 Σ360。
    let html7 = r#"<html><body style="margin:0"><div id="p" style="writing-mode:vertical-rl;margin:0;font-size:16px;line-height:1.25"><div id="d" style="height:20px;background:#eee">两行内容测试文本更长一些用于溢出观察</div></div></body></html>"#;
    let doc7 = zero_dom::parse_html(html7);
    let mut sys7 = zero_style_system::StyleSystem::new();
    sys7.set_viewport(800.0, 600.0);
    let styles7 = sys7.compute_styles(&doc7, &[]);
    let mut engine7 = LayoutEngine::new(800.0, 600.0);
    let r7 = engine7.compute(&doc7, &styles7);
    let d7 = find_by_id(&r7.root, "d", &doc7).expect("盒在树");
    assert!(
        (d7.width - 360.0).abs() < 0.5,
        "kill 后 m7 d 宽应回逐字断列 junk 360，实得 {}",
        d7.width
    );
    // 域 B junk 签名（m8）：taffy 交换帧 800 物理直通。
    let html8 = r#"<html><body style="margin:0"><div id="p" style="writing-mode:vertical-rl;margin:0;font-size:16px;line-height:1.25"><div id="d" style="background:#eee"><span id="s">span包裹文本</span></div></div></body></html>"#;
    let doc8 = zero_dom::parse_html(html8);
    let mut sys8 = zero_style_system::StyleSystem::new();
    sys8.set_viewport(800.0, 600.0);
    let styles8 = sys8.compute_styles(&doc8, &[]);
    let mut engine8 = LayoutEngine::new(800.0, 600.0);
    let r8 = engine8.compute(&doc8, &styles8);
    let d8 = find_by_id(&r8.root, "d", &doc8).expect("盒在树");
    assert!(
        (d8.height - 800.0).abs() < 0.5,
        "kill 后 m8 d 高应回交换帧 junk 800，实得 {}",
        d8.height
    );
    drop(sys7);
    drop(sys8);
    unsafe {
        std::env::remove_var("ZW_MIXED_EXTENT");
    }
}
