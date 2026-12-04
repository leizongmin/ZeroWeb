//! R5467 缺陷 2⁶ 修复 kill-switch 钉：`ZW_ORTHO_REVERSE_EXTENT=0` 时 12.0 臂整体
//! 跳过（含缺陷 2⁶ 高写）。原子行内子容器物理高停留 taffy 转置伪影值（修复前病理
//! 签名：img 50×30 → 容器高 50 = 子物理宽，应 30）。
//!
//! 2⁹ 翻臂注记（2026-12-04）：缺陷 2⁹ 刀（5.6 R4469 臂列断深度/行内 extent 写回，
//! `ZW_ORTHO_MIXED_ASSEMBLY`）与 2⁶ 12.0 臂在同一病理域独立修复——单关 2⁶ 不再复现
//! 伪迹（2⁹ 臂先期愈合并写回真值 30）。本钉改 **双 kill**（2⁶+2⁹ 同关）验证两开关
//! 均真实回退：同关后 5.6 深度回落 junk（taffy 堆叠高 50）、12.0 高写臂跳过，
//! 容器高停留伪迹 50。
//!
//! env 进程级单读域（R3858/R5152 教训）：开关在 `orthog_reverse_block_extent` 入口
//! 与 `orthog_mixed_assembly_enabled`（OnceLock）读取，本 bin 独立进程内置位后再
//! compute。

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
fn kill_switch_reverts_atomic_container_height_to_transposition_artifact() {
    // Rust 2024：set_var unsafe（进程级全局态）。
    unsafe {
        std::env::set_var("ZW_ORTHO_REVERSE_EXTENT", "0");
        std::env::set_var("ZW_ORTHO_MIXED_ASSEMBLY", "0");
    }
    let html = r#"<html><body style="margin:0"><p id="p" style="writing-mode:vertical-rl;margin:0;font-size:16px;line-height:1.25"><img width="50" height="30"></p></body></html>"#;
    let doc = zero_dom::parse_html(html);
    let mut sys = zero_style_system::StyleSystem::new();
    sys.set_viewport(800.0, 600.0);
    let styles = sys.compute_styles(&doc, &[]);
    let mut engine = LayoutEngine::new(800.0, 600.0);
    let r = engine.compute(&doc, &styles);

    let p = find_by_id(&r.root, "p", &doc).expect("竖排 p 在树");
    assert!(
        (p.height - 50.0).abs() < 0.5,
        "双 kill（2⁶+2⁹）下容器物理高应停留 taffy 转置伪影值 50（= 子物理宽，修复前病理域），实得 {}",
        p.height
    );
}
