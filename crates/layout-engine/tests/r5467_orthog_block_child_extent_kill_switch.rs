//! R5467 缺陷 2¹⁰ kill-switch 钉：`ZW_ORTHO_REVERSE_EXTENT=0` 时 12.0 臂整体跳过
//! （含 2¹⁰ 块子容器物理高写回）。块子容器物理高停留 taffy 交换帧转置 junk
//!（Σ子宽：双块 30×20×2 → 高 60，应 20）。
//!
//! env 进程级单读域（R3858/R5152 教训）：开关在 `orthog_reverse_block_extent`
//! 入口读取，本 bin 独立进程内置位后再 compute；主钉（臂开）见
//! r5467_orthog_block_child_extent.rs。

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
fn kill_switch_keeps_block_child_container_at_transposition_junk() {
    // Rust 2024：set_var unsafe（进程级全局态）。2¹⁷ 域 2 fold（ZW_MIXED_EXTENT）
    // 同对象行内轴面——kill 集含之，隔离 2¹⁰ 臂贡献（链兜底会掩 junk 签名）。
    unsafe {
        std::env::set_var("ZW_ORTHO_REVERSE_EXTENT", "0");
        std::env::set_var("ZW_MIXED_EXTENT", "0");
    }
    let html = r#"<html><body style="margin:0"><div id="p" style="writing-mode:vertical-rl;margin:0;font-size:16px;line-height:1.25"><div style="width:30px;height:20px;background:#ddd"></div><div style="width:30px;height:20px;background:#ccc"></div></div></body></html>"#;
    let doc = zero_dom::parse_html(html);
    let mut sys = zero_style_system::StyleSystem::new();
    sys.set_viewport(800.0, 600.0);
    let styles = sys.compute_styles(&doc, &[]);
    let mut engine = LayoutEngine::new(800.0, 600.0);
    let r = engine.compute(&doc, &styles);

    let p = find_by_id(&r.root, "p", &doc).expect("容器在树");
    assert!(
        (p.height - 60.0).abs() < 0.5,
        "kill 下容器高应停留 taffy 转置 junk 60（Σ子宽，修复前病理域），实得 {}",
        p.height
    );
}
