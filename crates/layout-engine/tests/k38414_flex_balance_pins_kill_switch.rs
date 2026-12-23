//! k38414 kill-switch 负证：`ZW_FLEX_WRAP_BALANCE=0` 回退非平衡贪心——
//! balance 容器回到 §9.1 收集（P2 期望 2 行的场景回 1 行）。
//!
//! 独立 bin 设置 env（Rust 2024 `unsafe { std::env::set_var }`，LazyLock 首读前
//! 生效，测试并行进程隔离）。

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

fn find_box<'a>(r: &'a LayoutResult, doc: &zero_dom::Document, id: &str) -> &'a zero_layout_engine::types::LayoutBox {
    fn walk<'a>(
        b: &'a zero_layout_engine::types::LayoutBox,
        id: &str,
        doc: &zero_dom::Document,
    ) -> Option<&'a zero_layout_engine::types::LayoutBox> {
        if b.node_id
            .is_some_and(|nid| doc.get_attribute(nid, "id").as_deref() == Some(id))
        {
            return Some(b);
        }
        b.children.iter().find_map(|c| walk(c, id, doc))
    }
    walk(&r.root, id, doc).unwrap_or_else(|| panic!("#{id} 在树"))
}

#[test]
fn kill_switch_balance_off_falls_back_to_greedy() {
    // SAFETY: 测试进程独占，先于任何布局调用（LazyLock 首读前）设置。
    unsafe { std::env::set_var("ZW_FLEX_WRAP_BALANCE", "0") };
    let (r, doc) = layout(
        r#"<div id="c" style="display:flex;flex-wrap:balance;flex-line-count:2;width:300px"><div id="i1" style="width:100px;height:25px"></div><div id="i2" style="width:100px;height:25px"></div><div id="i3" style="width:100px;height:25px"></div></div>"#,
    );
    let c = find_box(&r, &doc, "c");
    assert!(
        (c.height - 25.0).abs() <= 0.5,
        "开关=0：贪心 1 行（旧语义），容器高 got {}",
        c.height
    );
    let i3 = find_box(&r, &doc, "i3");
    assert!(
        (i3.y - 0.0).abs() <= 0.5 && (i3.x - 200.0).abs() <= 0.5,
        "开关=0：i3 单行行尾 (200,0)，got ({},{})",
        i3.x,
        i3.y
    );
}
