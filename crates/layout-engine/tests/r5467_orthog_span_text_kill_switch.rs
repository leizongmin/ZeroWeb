//! R5467 缺陷 2⁸ kill-switch 钉（2026-12-23 勘验刀改锚）：`ZW_VIV_INLINE_LEAF_EXTENT=0`
//! 回退世界守卫。原钉断言回退 = strut 病理终局 60×20（stored IFC 每词断列 3 列，
//! 2026-12-05 探针定谳）；k38391-final（27030d84a）前某刀已结构性修掉病理——回退
//! 世界变为健康单列 20×157.6（Chromium 族 20×140 同带），且开/关两世界实测恒等
//!（机件对本 fixture 观测性失效）。本钉改锚：关开关不得退回 60×20 strut 病理
//!（宽 ≈ 单列线高、高 = 真实文本 extent）。独立 bin 设置 env（Rust 2024
//! `unsafe { std::env::set_var }`，测试并行进程隔离）。

use zero_layout_engine::{LayoutEngine, LayoutResult};

fn layout(inner: &str) -> (LayoutResult, zero_dom::Document) {
    let html = format!(r#"<html><body style="margin:0">{}</body>"#, inner);
    let doc = zero_dom::parse_html(&html);
    let mut sys = zero_style_system::StyleSystem::new();
    sys.set_viewport(800.0, 600.0);
    let styles = sys.compute_styles(&doc, &[]);
    let mut engine = LayoutEngine::new(800.0, 600.0);
    let result: LayoutResult = engine.compute(&doc, &styles);
    (result, doc)
}

fn find_by_id<'a>(
    b: &'a zero_layout_engine::types::LayoutBox,
    id: &str,
    doc: &zero_dom::Document,
) -> Option<&'a zero_layout_engine::types::LayoutBox> {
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
fn viv_inline_leaf_extent_off_revert_world_healthy() {
    // SAFETY: 测试进程独占，先于任何布局线程设置。
    unsafe { std::env::set_var("ZW_VIV_INLINE_LEAF_EXTENT", "0") };
    let (r, doc) = layout(
        r#"<p id="p" style="writing-mode:vertical-rl;margin:0;font-size:16px;line-height:1.25"><span>Hello World Example</span></p>"#,
    );
    let p = find_by_id(&r.root, "p", &doc).expect("p 在树");
    assert!(
        (p.width - 20.0).abs() <= 1.0 && p.height >= 100.0,
        "kill-switch 回退世界应健康单列（宽≈线高 20，高=文本 extent），got {}×{}（strut 病理 60×20 回潮）",
        p.width,
        p.height
    );
}
