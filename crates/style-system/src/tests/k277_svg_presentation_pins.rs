//! k277（SVG 2 Appendix M presentation attributes）：SVG presentation 属性
//! specified 承载表 + cursor 8 向恒等枚举钉。
//!
//! 语料锚：variable-presentation-attribute.html 32F——刀前 20 属性 gCS 表外
//! 返 ""（gCS 硬编码暴露表无此名）、stroke-width typed 槽无 gCS 臂、cursor
//! e-resize 折叠 ew-resize 回显失配、opacity inline var() 声明写面整丢
//!（JS 色管线 var 词不识别 null 拒——shim 面，本钉只锚 style-system 侧）。
//! <https://drafts.fxtf.org/svg2/attendee.html#presentation-attributes>

use super::super::*;

/// 单元素表：body 级声明集 → p 的 svg_presentation_decl 表（Arc 解引用克隆）。
fn svg_table_with(decls: &str) -> std::collections::HashMap<String, String> {
    let html = format!(r#"<html><head></head><body><p style="{decls}"></p></body></html>"#);
    let doc = zero_dom::parse_html(&html);
    let mut sys = StyleSystem::new();
    let styles = sys.compute_styles(&doc, &[]);
    let p = doc.query_selector(doc.root(), "p").expect("p");
    styles.get(&p).expect("p style").svg_presentation_decl.as_ref().clone()
}

/// 钉①：var() 替换产物进表（4.5 后指定值——非 var 原文）。
#[test]
fn k277_var_resolved_value_lands_in_table() {
    let t = svg_table_with("--v: 0.8; fill-opacity: var(--v);");
    assert_eq!(t.get("fill-opacity").map(String::as_str), Some("0.8"));
}

/// 钉②：关键字/% 形原文保形回存（echo 面）。
#[test]
fn k277_specified_form_preserved() {
    let t = svg_table_with("text-anchor: middle; stroke-dashoffset: 14%;");
    assert_eq!(t.get("text-anchor").map(String::as_str), Some("middle"));
    assert_eq!(t.get("stroke-dashoffset").map(String::as_str), Some("14%"));
}

/// 钉③：20 名单逐键命中（名单笔误防）。
#[test]
fn k277_full_roster_lands() {
    let roster: [(&str, &str); 20] = [
        ("alignment-baseline", "middle"),
        ("baseline-shift", "sub"),
        ("color-interpolation-filters", "sRGB"),
        ("dominant-baseline", "middle"),
        ("fill-opacity", "0.8"),
        ("fill-rule", "evenodd"),
        ("flood-color", "green"),
        ("flood-opacity", "0.7"),
        ("glyph-orientation-vertical", "19deg"),
        ("kerning", "15"),
        ("lighting-color", "pink"),
        ("stop-color", "maroon"),
        ("stop-opacity", "0.225"),
        ("stroke-dasharray", "2px"),
        ("stroke-dashoffset", "98px"),
        ("stroke-linecap", "round"),
        ("stroke-linejoin", "bevel"),
        ("stroke-miterlimit", "2"),
        ("stroke-opacity", "0.221"),
        ("text-anchor", "end"),
    ];
    let decls = roster
        .iter()
        .map(|(n, v)| format!("{n}: {v};"))
        .collect::<Vec<_>>()
        .concat();
    let t = svg_table_with(&decls);
    for (name, value) in roster {
        assert_eq!(
            t.get(name).map(String::as_str),
            Some(value),
            "roster key must land: {name}"
        );
    }
    assert_eq!(t.len(), 20, "table must hold exactly the roster");
}

/// 钉④：CSS-wide 关键字不进表（lone 关键字交主循环 keyword 臂）。
#[test]
fn k277_csswide_keyword_excluded() {
    let t = svg_table_with("kerning: inherit; stop-opacity: initial;");
    assert!(!t.contains_key("kerning"));
    assert!(!t.contains_key("stop-opacity"));
    assert!(t.is_empty(), "no other keys expected: {t:?}");
}

/// 钉⑤：无声明 → 共享空表；typed 槽属性不进表（stroke-width 走 apply 臂）。
#[test]
fn k277_empty_and_typed_slot_excluded() {
    assert!(svg_table_with("color: red;").is_empty(), "typed slot prop excluded");
    let t = svg_table_with("stroke-width: 31px;");
    assert!(!t.contains_key("stroke-width"), "typed slot prop excluded");
    assert!(t.is_empty());
}

/// 钉⑥：cursor 8 向恒等枚举（style-system parse + css-parser 映射双向）。
#[test]
fn k277_cursor_directional_identity() {
    use crate::property::parse::{map_css_cursor, parse_cursor};
    let pairs = [
        ("n-resize", CursorValue::NResize),
        ("s-resize", CursorValue::SResize),
        ("e-resize", CursorValue::EResize),
        ("w-resize", CursorValue::WResize),
        ("ne-resize", CursorValue::NeResize),
        ("nw-resize", CursorValue::NwResize),
        ("se-resize", CursorValue::SeResize),
        ("sw-resize", CursorValue::SwResize),
    ];
    for (kw, want) in pairs {
        assert_eq!(parse_cursor(kw), Some(want.clone()), "parse: {kw}");
    }
    use zero_css_parser::values::CursorValue as Cv;
    assert_eq!(map_css_cursor(Cv::EResize), CursorValue::EResize);
    assert_eq!(map_css_cursor(Cv::SwResize), CursorValue::SwResize);
    // 既有双向族映射不变（ns/ew 关键字仍恒等）。
    assert_eq!(map_css_cursor(Cv::NResize), CursorValue::NResize);
}

/// 钉⑦：stroke-width typed 槽 % 形保形承载（gCS typed 臂数据源）。
#[test]
fn k277_stroke_width_typed_percentage() {
    use zero_css_parser::values::LengthValue;
    let mut style = ComputedStyle::default();
    assert!(crate::property::apply::apply_property_value(
        &mut style,
        "stroke-width",
        "88%"
    ));
    assert_eq!(style.stroke_width, LengthValue::Percentage(88.0));
}
