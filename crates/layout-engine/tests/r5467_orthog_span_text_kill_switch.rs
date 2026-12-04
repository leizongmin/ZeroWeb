//! R5467 缺陷 2⁸ kill-switch 钉：`ZW_VIV_INLINE_LEAF_EXTENT=0` 回退 strut 现状
//!（测量臂＋5.4b 盒级＋orthog_reverse_extent_child 容器愈三处同挂一开关）。
//!
//! 回退签名 = p content_height 停留子帧转置伪影 20 → stored IFC 每词断列 3 列
//! → Σ列宽 60 写宽（60×20，2026-12-05 探针定谳的病理终局）。独立 bin 设置 env
//!（Rust 2024 `unsafe { std::env::set_var }`，测试并行进程隔离）。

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
fn viv_inline_leaf_extent_off_reverts_to_strut_artifact() {
    // SAFETY: 测试进程独占，先于任何布局线程设置。
    unsafe { std::env::set_var("ZW_VIV_INLINE_LEAF_EXTENT", "0") };
    let (r, doc) = layout(
        r#"<p id="p" style="writing-mode:vertical-rl;margin:0;font-size:16px;line-height:1.25"><span>Hello World Example</span></p>"#,
    );
    let p = find_by_id(&r.root, "p", &doc).expect("p 在树");
    assert!(
        (p.width - 60.0).abs() <= 1.0 && (p.height - 20.0).abs() <= 1.0,
        "kill-switch 回退签名应 60×20，got {}×{}",
        p.width,
        p.height
    );
}
