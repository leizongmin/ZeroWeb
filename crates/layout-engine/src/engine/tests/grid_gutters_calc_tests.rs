//! CSS Grid 1 §11.1 / CSS Box Alignment 3 §8.3：混合 `calc(px + %)` gap 与多行定宽
//! `inline-grid` 固有宽度回归测试（grid-gutters-009..016）。

use crate::engine::LayoutEngine;
use crate::types::LayoutBox;
use zero_dom::NodeId;
use zero_style_system::StyleSystem;

fn find(root: &LayoutBox, id: NodeId) -> Option<LayoutBox> {
    let mut stack = vec![root.clone()];
    while let Some(b) = stack.pop() {
        if b.node_id == Some(id) {
            return Some(b);
        }
        stack.extend(b.children.iter().cloned());
    }
    None
}

fn layout_id(html: &str, id: &str) -> LayoutBox {
    let doc = zero_dom::parse_html(html);
    let mut sys = StyleSystem::new();
    sys.set_viewport(800.0, 600.0);
    let styles = sys.compute_styles(&doc, &[]);
    let mut engine = LayoutEngine::new(800.0, 600.0);
    let result = engine.compute(&doc, &styles);
    let nid = doc.get_element_by_id(id).expect("element id");
    find(&result.root, nid).expect("layout box")
}

/// 不定宽高的 2×2 `inline-grid` + `gap: calc(20px + 5%)`（grid-gutters-009 形态）：
/// 初始固有尺寸为 `90 + 20 + 90 = 200px`，随后按 `200px` 二次解析 `calc(20px + 5%) = 30px`，
/// 第 2 列/第 2 行子项起点落在 `(120, 120)`。
#[test]
fn inline_grid_indefinite_calc_gap_resolves_two_pass() {
    let html = r#"<html><body style="margin:0">
<div id="g" style="display:inline-grid; width:auto; grid-template-columns:90px 90px; grid-template-rows:90px 90px; gap:calc(20px + 5%);">
  <div></div><div></div><div></div><div id="c4"></div>
</div>
</body></html>"#;
    let g = layout_id(html, "g");
    assert!(
        (g.width - 200.0).abs() < 0.5 && (g.height - 200.0).abs() < 0.5,
        "2×2 inline-grid 尺寸应为 200×200，实际 ({},{})",
        g.width,
        g.height
    );
    let c4 = layout_id(html, "c4");
    assert!(
        (c4.x - 120.0).abs() < 0.5 && (c4.y - 120.0).abs() < 0.5,
        "第 2 行第 2 列起点应为 (120,120)，实际 ({},{})",
        c4.x,
        c4.y
    );
}

/// 定宽定高 grid + 非对称混合 `gap: calc(15% + 7px) calc(10px + 5%)`（grid-gutters-011 形态）：
/// `row-gap = 15% * 220 + 7 = 40px`，`column-gap = 10 + 5% * 200 = 20px`。
#[test]
fn grid_definite_mixed_calc_gap_resolves_both_axes() {
    let html = r#"<html><body style="margin:0">
<div style="display:grid; width:200px; height:220px; grid-template-columns:90px 90px; grid-template-rows:90px 90px; gap:calc(15% + 7px) calc(10px + 5%);">
  <div></div><div></div><div></div><div id="c4"></div>
</div>
</body></html>"#;
    let c4 = layout_id(html, "c4");
    assert!(
        (c4.x - 110.0).abs() < 0.5 && (c4.y - 130.0).abs() < 0.5,
        "第 2 行第 2 列起点应为 (110,130)，实际 ({},{})",
        c4.x,
        c4.y
    );
}
