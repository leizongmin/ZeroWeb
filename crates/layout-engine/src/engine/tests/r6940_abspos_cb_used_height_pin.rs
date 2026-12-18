//! R6940 钉测：out-of-flow（abspos）CB 的 descendant relative inset 百分比对
//! **used** height 解析（css-position-3 §relpos-insets / CSS2 §10.1
//! containing-block-details：abspos 盒为 positioned CB，恒有 computed used
//! 尺寸）。k383⑭ display 块化把 inline abspos 落回
//! `apply_block_relative_percent_insets` 通道后暴露的缺口——style.height 为
//! Percentage 时旧 `height_definite` 门判 indefinite → cb_h=None →
//! top:50% 不解析（position-relative-016 case 6/7 翻面 witness；
//! zwprobe-k38340 A 形探针＋taffy dump 实证盒 used 200 已在）。四锚形：
//! A 块级 abspos height:100% + green top:50%、B display:inline abspos 同形
//! （k383⑭ 翻面页逐字形）、C 固定高 200px 对照（旧通道已通形）、D 相对 CB
//! 对照。比较按 WPT runner 整数语义 round。

use crate::engine::LayoutEngine;
use zero_css_parser::Parser;
use zero_style_system::StyleSystem;

const CSS: &str = "body{margin:0}\
.wrap{position:relative;height:200px;width:200px}\
.green{width:20px;height:20px;background:green;position:relative}";

/// 布局单 case 页，返回 green 盒相对其直接父盒的 y 偏移。
fn green_dy(cb_style: &str) -> f32 {
    let body: String = if cb_style.is_empty() {
        "<div class=\"wrap\"><div class=\"green\" style=\"top:50%\"></div></div>".to_string()
    } else {
        format!(
            "<div class=\"wrap\"><div class=\"cbx\" style=\"{cb_style}\"><div class=\"green\" style=\"top:50%\"></div></div></div>"
        )
    };
    let html = format!("<!DOCTYPE html><html><head><style>{CSS}</style></head><body>{body}</body></html>");
    let doc = zero_dom::parse_html(&html);
    let mut sys = StyleSystem::new();
    sys.set_viewport(800.0, 600.0);
    let styles = sys.compute_styles(&doc, &[Parser::parse_stylesheet(CSS)]);
    let mut engine = LayoutEngine::new(800.0, 600.0);
    let result = engine.compute(&doc, &styles);
    let mut stack: Vec<(&crate::types::LayoutBox, f32)> = vec![(result.root.as_ref(), 0.0)];
    while let Some((b, parent_y)) = stack.pop() {
        let is_green = b.node_id.and_then(|id| doc.get_attribute(id, "class")).as_deref() == Some("green");
        if is_green {
            return b.y - parent_y;
        }
        for c in b.children.iter().rev() {
            stack.push((c, b.y));
        }
    }
    unreachable!("green box exists");
}

/// 六锚：A 块级 abspos height:100%、B display:inline abspos（k383⑭ 翻面形）、
/// C 固定高 200px（旧通道已通）、D 相对 CB 对照、E 纯 auto 依内容 abspos
///（indefinite → top:50% 不解析，offset 0＝chrome 锚形）、F top:0 单 inset
/// auto 高 abspos（同 E indefinite 形）。
#[test]
fn r6940_abspos_cb_used_height_pct_inset() {
    let cases = [
        ("position:absolute;height:100%", 100.0),                // A probe 同源
        ("position:absolute;height:100%;display:inline", 100.0), // B 逐字翻面形
        ("position:absolute;height:200px", 100.0),               // C 对照（修复前已通）
        ("", 100.0),                                             // D relative CB 对照
        ("position:absolute", 0.0),                              // E auto 依内容 indefinite
        ("position:absolute;top:0", 0.0),                        // F 单 inset auto indefinite
    ];
    for (cb_style, want) in cases {
        let got = green_dy(cb_style);
        assert_eq!(
            got.round() as i32,
            want as i32,
            "green dy for cb_style={cb_style:?}: expected {want} but got {got}"
        );
    }
}
