//! k260（css-values-5 §attr-notations）：attr() 替换产物 oracle ＋ fallback
//! 强制臂、裸关键字严格语义钉测（全管线观测）。
//!
//! 语料锚：attr-all-types 18F 勘形——width `attr(data-foo xx, 3px)` 产物
//! `10xx` → fallback `3px`、animation-name `type(*), anim` 产物 `attr(` →
//! `anim`、font-weight bare number `calc(1 + 3)` IACVT（严格）。
//! <https://drafts.csswg.org/css-values-5/#attr-notations>

use super::super::*;
use super::helpers::make_test_dom;
use zero_css_parser::Parser as CssParser;

#[test]
fn k260_attr_font_family_missing_attr_iacvt() {
    // 缺属性无 fallback → IACVT 丢声明 → 家族槽空（gCS ''——shim plain 臂
    // attr 文本不回显为 JS 侧钉，级联观测此处钉）。
    let (mut doc, _html, _body, _div, p) = make_test_dom();
    doc.set_attribute(p, "id", "actual");
    let css = "#actual { font-family: attr(non-existent); }";
    let mut sys = StyleSystem::new();
    let styles = sys.compute_styles(&doc, &[CssParser::parse_stylesheet(css)]);
    assert!(styles.get(&p).expect("p style").font_family.is_empty());
}

#[test]
fn k260_attr_bg_color_substitution() {
    let (mut doc, _html, _body, _div, p) = make_test_dom();
    doc.set_attribute(p, "id", "actual");
    doc.set_attribute(p, "data-foo", "red");
    let css = "#actual { background-color: attr(data-foo type(<color>)); }";
    let mut sys = StyleSystem::new();
    let styles = sys.compute_styles(&doc, &[CssParser::parse_stylesheet(css)]);
    let st = styles.get(&p).expect("p style");
    assert_eq!(
        st.background_color,
        crate::property::types::ColorValue::Rgba(255, 0, 0, 255)
    );
}

#[test]
fn k260_attr_unit_unknown_falls_back() {
    let (mut doc, _html, _body, _div, p) = make_test_dom();
    doc.set_attribute(p, "id", "actual");
    doc.set_attribute(p, "data-foo", "10");
    let css = "#actual { width: attr(data-foo xx, 3px); }";
    let mut sys = StyleSystem::new();
    let styles = sys.compute_styles(&doc, &[CssParser::parse_stylesheet(css)]);
    let st = styles.get(&p).expect("p style");
    assert_eq!(st.width, LengthValue::Px(3.0));
}

#[test]
fn k260_attr_bare_number_strict_iacvt() {
    let (mut doc, _html, _body, _div, p) = make_test_dom();
    doc.set_attribute(p, "id", "actual");
    doc.set_attribute(p, "data-foo", "calc(1 + 3)");
    let css = "#actual { font-weight: attr(data-foo number); }";
    let mut sys = StyleSystem::new();
    let styles = sys.compute_styles(&doc, &[CssParser::parse_stylesheet(css)]);
    let st = styles.get(&p).expect("p style");
    // 严格语义：bare number 不折叠 math → IACVT → 初始 normal(400)。
    assert_eq!(st.font_weight, crate::property::types::FontWeightValue::Normal);
}

#[test]
fn k260_attr_invalid_product_falls_back() {
    let (mut doc, _html, _body, _div, p) = make_test_dom();
    doc.set_attribute(p, "id", "actual");
    doc.set_attribute(p, "data-foo", "attr(");
    let css = "#actual { animation-name: attr(data-foo type(*), anim); }";
    let mut sys = StyleSystem::new();
    let styles = sys.compute_styles(&doc, &[CssParser::parse_stylesheet(css)]);
    let st = styles.get(&p).expect("p style");
    assert_eq!(st.animation_name, vec!["anim".to_string()]);
}

#[test]
fn k260_attr_custom_prop_url_taint_guaranteed_invalid() {
    // css-values-5 §attr-notations：url 污染产物入 custom property →
    // guaranteed-invalid（attr-all-types `--x: attr(data-foo type(<url>))`
    // 行 expected unset 钉面——级联丢弃后 var() 消费走 fallback）。
    // https://drafts.csswg.org/css-values-5/#attr-notations
    let (mut doc, _html, _body, _div, p) = make_test_dom();
    doc.set_attribute(p, "id", "actual");
    doc.set_attribute(p, "data-foo", "url(\"https://does-not-exist.test/404.png\")");
    let css = "#actual { --x: attr(data-foo type(<url>)); width: var(--x, 7px); }";
    let mut sys = StyleSystem::new();
    let styles = sys.compute_styles(&doc, &[CssParser::parse_stylesheet(css)]);
    // --x guaranteed-invalid → var(--x, 7px) 走 fallback。
    assert_eq!(styles.get(&p).expect("p style").width, LengthValue::Px(7.0));
}

#[test]
fn k261_attr_font_size_em_cycle_via_attr_iacvt() {
    // css-properties-values-api-1 §2.7.1 Dependency Cycles via Relative
    // Units（attr 通道形）：attr 产物引入 var() 引用注册 font 相对单位自订
    // 属性——计算值 em↔元素 font-size 连边与 font-size 声明闭环 → IACVT
    // （unset→继承父基 16px；attr-cycle「Cycle in non-custom property」钉面）。
    // 窄域缘由见 lib.rs 环站注（注册表 engine 侧不可见，var 引入位代理）。
    // https://drafts.css-houdini.org/css-properties-values-api-1/#dependency-cycles-via-relative-units
    let (mut doc, _html, _body, _div, p) = make_test_dom();
    doc.set_attribute(p, "id", "actual");
    doc.set_attribute(p, "data-foo", "var(--data-baz)");
    let css = "#actual { font-size: attr(data-foo type(*)); }";
    let mut sys = StyleSystem::new();
    let styles = sys.compute_styles(&doc, &[CssParser::parse_stylesheet(css)]);
    assert_eq!(styles.get(&p).expect("p style").font_size, LengthValue::Px(16.0));
}

#[test]
fn k261_attr_font_size_no_cycle_fallback_var_resolves() {
    // 保护臂（attr-cycle「No cycle in non-custom property」48px 钉面）：
    // var() 在声明 fallback 位＝非环引入——attr 级失败走 fallback，var 解析
    // 未注册自订项 raw 直通，font-size em 父基 16→48px。
    let (mut doc, _html, _body, _div, p) = make_test_dom();
    doc.set_attribute(p, "id", "actual");
    doc.set_attribute(p, "data-foo", "");
    let css = "#actual { --bar: 3em; font-size: attr(unknown, var(--bar)); }";
    let mut sys = StyleSystem::new();
    let styles = sys.compute_styles(&doc, &[CssParser::parse_stylesheet(css)]);
    assert_eq!(styles.get(&p).expect("p style").font_size, LengthValue::Px(48.0));
}
