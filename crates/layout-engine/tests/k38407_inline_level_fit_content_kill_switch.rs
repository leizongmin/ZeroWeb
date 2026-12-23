//! k38407 kill-switch 负证：`ZW_INLINE_LEVEL_FIT_CONTENT=0` 回退 R6921 原域
//!（仅 inline-flex/grid 豁免），行内级原子盒还原父块 stretch 宽继承。
//!
//! 回退签名＝0 宽 float 内原子盒全 0 宽（known.width=Some(0) 直喂 measure）、
//! 宽容器内空白折叠盒拉伸满宽 800×0。独立 bin 设置 env（Rust 2024
//! `unsafe { std::env::set_var }`，LazyLock 首读前生效，测试并行进程隔离）。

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

fn find_box<'a>(
    b: &'a zero_layout_engine::types::LayoutBox,
    id: &str,
    doc: &zero_dom::Document,
) -> Option<&'a zero_layout_engine::types::LayoutBox> {
    if b.node_id
        .is_some_and(|nid| doc.get_attribute(nid, "id").as_deref() == Some(id))
    {
        return Some(b);
    }
    b.children.iter().find_map(|c| find_box(c, id, doc))
}

#[test]
fn kill_switch_restores_stretch_inheritance() {
    // SAFETY: 测试进程独占，先于任何布局调用（LazyLock 首读前）设置。
    unsafe { std::env::set_var("ZW_INLINE_LEVEL_FIT_CONTENT", "0") };
    let (r, doc) = layout(
        r#"<div style="float:left;width:0;font:10px/1 Ahem"><div id="a" style="display:inline-block">X</div><div id="b" style="display:inline-block"> X</div><div id="c" style="display:inline-block;white-space:pre"> X</div><div id="d" style="display:inline-block"> </div></div><p style="margin:0;font:10px/1 Ahem"><span id="e" style="display:inline-block"> </span></p>"#,
    );
    let mut sizes = Vec::new();
    for id in ["a", "b", "c", "d", "e"] {
        let b = find_box(&r.root, id, &doc).unwrap_or_else(|| panic!("#{id} 在树"));
        sizes.push((id, b.width, b.height));
    }
    // 回退签名：narrow 四盒全 0 宽；`<p>` 内空白盒拉伸满宽 800×0。
    assert!(
        sizes.iter().take(4).all(|(_, w, _)| w.abs() <= 0.5)
            && sizes[4].1.abs() - 800.0 <= 0.5
            && sizes[4].2.abs() <= 0.5,
        "kill-switch 回退签名应 narrow 全 0 宽 + 空白盒 800×0，got {sizes:?}"
    );
}
