//! 外层 inline 的右侧 margin/border/padding 在「末子为元素」形态下仍须参与行内推进
//! （CSS2 §8.4 inline box model）：`<span style="margin-right:5px"><span style="color:red">ab</span></span>`
//! 后接兄弟从右缘 5px 之后起排，而非紧贴内容末尾。
//!
//! https://www.w3.org/TR/CSS22/box.html#margin-properties

use crate::LayoutEngine;
use crate::types::InlineLayoutLine;

fn stored_lines(root: &crate::LayoutBox) -> Option<&Vec<InlineLayoutLine>> {
    if let Some(lines) = &root.inline_layout {
        return Some(lines);
    }
    root.children.iter().find_map(stored_lines)
}

#[test]
fn outer_inline_right_margin_advances_following_sibling_after_color_divergent_child() {
    let css = "div { font: 16px/16px Ahem; } span.red { color: red; }";
    let html = format!(
        r#"<html><head><style>{css}</style></head><body style="margin:0">
<div><span style="margin-left:1px;margin-right:5px"><span class="red">ab</span></span><span>cd</span></div>
</body></html>"#
    );
    let doc = zero_dom::parse_html(&html);
    let sheet = zero_css_parser::Parser::parse_stylesheet(css);
    let mut sys = zero_style_system::StyleSystem::new();
    sys.set_viewport(800.0, 600.0);
    let styles = sys.compute_styles(&doc, &[sheet]);
    let mut engine = LayoutEngine::new(800.0, 600.0);
    let result = engine.compute(&doc, &styles);
    let lines = stored_lines(&result.root).expect("div should have stored IFC");
    let cd_x = lines
        .iter()
        .flat_map(|line| line.fragments.iter())
        .find(|f| f.text == "cd")
        .map(|f| f.x)
        .expect("fragment cd");
    // Ahem 16px：ab = 32px；外层 margin-left 1 + ab 32 + margin-right 5 = 38。
    assert!(
        (cd_x - 38.0).abs() < 0.01,
        "following sibling should start after outer inline margin-right (expected x=38, got {cd_x})"
    );
}
