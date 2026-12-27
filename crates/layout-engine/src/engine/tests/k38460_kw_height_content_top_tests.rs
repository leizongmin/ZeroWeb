//! K38460（[css-flexbox-1 §9.9.2](https://drafts.csswg.org/css-flexbox-1/#intrinsic-cross-sizes)
//! × [css-sizing-3 §5.2](https://drafts.csswg.org/css-sizing-3/#valdef-sizing-min-content)）：
//! 块轴 min/max-height content 关键字钳制（postprocess R4012 `1b)` 臂）的内容高
//! 测量坐标口径钉测。in-flow 子 y 经 extract htb 臂统一换算为父**内容盒相对**
//!（engine.rs `child.y -= content_y`），extent 直接取 `c.y + c.height`——旧式
//! `− content_top` 双重扣除使带 border/padding-top 的容器短测 content_top
//!（flex-container-min/max-content-002 `.flex min/max` 全族 16F 恒 −5 实录）。
//!
//! chromium oracle＝flex-container-max-content-002.tentative.html：容器 5px border、
//! item 25×25 + 5px border → 容器 max-content 高 = 25 + 2×5(item border) + 2×5(容器
//! border) = 45；两 item column 堆叠 = 2×35 + 10 = 80。

use crate::engine::LayoutEngine;
use crate::types::LayoutBox;
use std::collections::HashMap;
use zero_dom::NodeId;
use zero_style_system::StyleSystem;

fn find_box(root: &LayoutBox, node_id: NodeId) -> Option<(f32, f32)> {
    let mut stack = vec![root];
    while let Some(b) = stack.pop() {
        if b.node_id == Some(node_id) {
            return Some((b.width, b.height));
        }
        stack.extend(b.children.iter());
    }
    None
}

fn compute(css: &str, html: &str, target_id: &str) -> (f32, f32) {
    let doc = zero_dom::parse_html(html);
    let stylesheet = zero_css_parser::Parser::parse_stylesheet(css);
    let mut sys = StyleSystem::new();
    sys.set_viewport(800.0, 600.0);
    let styles = sys.compute_styles(&doc, &[stylesheet]);
    let target = doc.get_element_by_id(target_id).expect("target element");
    let mut engine = LayoutEngine::new(800.0, 600.0);
    let result = engine.compute_with_img_sizes(&doc, &styles, HashMap::new(), HashMap::new());
    find_box(&result.root, target).expect("target box found")
}

/// row nowrap 单 item：`height:0 + min-height:max-content` 应 floor 到内容 35 + 容器
/// border 10 = 45（旧式短测 border_top → 40）。
#[test]
fn k38460_flex_min_height_kw_includes_container_border_top() {
    let css = "#box { display: inline-flex; flex-flow: row nowrap; width: 0; height: 0; min-width: max-content; min-height: max-content; border: 5px solid magenta; } #box > div { width: 25px; height: 25px; flex-shrink: 0; border: 5px solid cyan; }";
    let html = r#"<html><body style="margin:0"><div id="box"><div></div></div></body></html>"#;
    let (_w, h) = compute(css, html, "box");
    assert!(
        (h - 45.0).abs() < 1.0,
        "k38460: min-height:max-content 应 floor 内容 35+border 10=45，got {h}"
    );
}

/// `height:200px + max-height:max-content` 应 cap 到同 45（同坐标口径 max 臂）。
#[test]
fn k38460_flex_max_height_kw_caps_at_intrinsic() {
    let css = "#box { display: inline-flex; flex-flow: row nowrap; width: 200px; height: 200px; max-width: max-content; max-height: max-content; border: 5px solid magenta; } #box > div { width: 25px; height: 25px; flex-shrink: 0; border: 5px solid cyan; }";
    let html = r#"<html><body style="margin:0"><div id="box"><div></div></div></body></html>"#;
    let (_w, h) = compute(css, html, "box");
    assert!(
        (h - 45.0).abs() < 1.0,
        "k38460: max-height:max-content 应 cap 内容 35+border 10=45，got {h}"
    );
}

/// column nowrap 双 item 堆叠：内容 2×35=70 + 容器 border 10 = 80（旧式 75）。
#[test]
fn k38460_flex_column_stacked_extent_sums_both_items() {
    let css = "#box { display: inline-flex; flex-flow: column nowrap; width: 0; height: 0; min-width: max-content; min-height: max-content; border: 5px solid magenta; } #box > div { width: 25px; height: 25px; flex-shrink: 0; border: 5px solid cyan; }";
    let html = r#"<html><body style="margin:0"><div id="box"><div></div><div></div></div></body></html>"#;
    let (_w, h) = compute(css, html, "box");
    assert!(
        (h - 80.0).abs() < 1.0,
        "k38460: column 双 item extent 和 70+border 10=80，got {h}"
    );
}

/// 块盒同口径回归钉：border-top 容器 + `height:0 + min-height:max-content` 应
/// floor 内容 50 + border 10 = 60（旧式短测 border_top → 55）。
#[test]
fn k38460_block_min_height_kw_includes_container_border_top() {
    let css = "#box { width: 100px; height: 0; min-height: max-content; border: 5px solid magenta; } #box > div { height: 50px; flex-shrink: 0; }";
    let html = r#"<html><body style="margin:0"><div id="box"><div></div></div></body></html>"#;
    let (_w, h) = compute(css, html, "box");
    assert!(
        (h - 60.0).abs() < 1.0,
        "k38460: 块盒 min-height:max-content 应 floor 内容 50+border 10=60，got {h}"
    );
}
