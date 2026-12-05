//! k292：注册属性 IACVT inherit 臂钉面（css-properties-values-api-1 §2.4
//! <https://drafts.css-houdini.org/css-properties-values-api-1/#compute-the-value>
//! × css-variables-2 §invalid-at-computed-value-time）。
//!
//! 勘形定谳：注册属性声明值分型失败（直写非法值/替换失败/替换产物不合
//! syntax）＝invalid at computed-value time，计算值按 `inherits` 分路——
//! `inherits: true` 取父表计算态值、`inherits: false` 回落 initial。HEAD
//! 三站皆缺 inherit 臂：k248 站直写失败一概删键（读面回落 initial）、
//! k288 站替换失败一概 initial 回填、替换产物分型无门（raw 直通读面
//! initial）。语料判例：registered-property-cssom test4「--color: hello」
//! inherits:true 应得继承父值 rgb(0,0,255)（got ''）、invalid-at-computed-
//! value-time 页「--p3/--p5/--p7 → 42px」「--p6 → 0px」判例。钉值断言
//! gather 站后 custom_properties 表（计算态承载表——gCS 读面分型串化
//! 「pink→rgb(255,192,203)」registered-property-cssom test8 既有绿）。

use super::super::*;
use super::helpers::make_test_dom;
use zero_css_parser::Parser as CssParser;

/// test4 判例形：`<color>` 直写非法值 inherits:true → 表值恢复父计算态
/// 'blue'（HEAD 保 raw 'hello'＝红）。
#[test]
fn k292_color_direct_invalid_inherits_true() {
    let (mut doc, _html, _body, div, p) = make_test_dom();
    doc.set_attribute(div, "id", "outer");
    doc.set_attribute(p, "id", "inner");
    let css = "@property --k292c { syntax: \"<color>\"; inherits: true; initial-value: white; }\n#outer { --k292c: blue; }\n#inner { --k292c: hello; }";
    let mut sys = StyleSystem::new();
    let styles = sys.compute_styles(&doc, &[CssParser::parse_stylesheet(css)]);
    let outer = doc.query_selector(doc.root(), "#outer").expect("outer");
    let inner = doc.query_selector(doc.root(), "#inner").expect("inner");
    assert_eq!(
        styles
            .get(&inner)
            .unwrap()
            .custom_properties
            .get("--k292c")
            .map(String::as_str),
        Some("blue"),
        "IACVT inherits:true 应取父表计算态值（HEAD raw 'hello'＝红）"
    );
    assert_eq!(
        styles
            .get(&outer)
            .unwrap()
            .custom_properties
            .get("--k292c")
            .map(String::as_str),
        Some("blue"),
        "父表合法值不受扰"
    );
}

/// inherits:false 直写非法值 → 删键（读面 initial 兜底既有「banana→0px」
/// 判例域不变；HEAD 保 raw＝红）。
#[test]
fn k292_color_direct_invalid_inherits_false_dropped() {
    let (mut doc, _html, _body, div, p) = make_test_dom();
    doc.set_attribute(div, "id", "outer");
    doc.set_attribute(p, "id", "inner");
    let css = "@property --k292d { syntax: \"<color>\"; inherits: false; initial-value: white; }\n#outer { --k292d: blue; }\n#inner { --k292d: hello; }";
    let mut sys = StyleSystem::new();
    let styles = sys.compute_styles(&doc, &[CssParser::parse_stylesheet(css)]);
    let inner = doc.query_selector(doc.root(), "#inner").expect("inner");
    assert_eq!(
        styles
            .get(&inner)
            .unwrap()
            .custom_properties
            .get("--k292d")
            .map(String::as_str),
        None,
        "IACVT inherits:false 删键（gather 步骤 3 initial 兜底）"
    );
}

/// invalid-at-computed-value-time「--p3 → 42px」判例形：`<length>` 替换
/// 失败 inherits:true → 表值恢复父计算态 '42px'（HEAD k288 initial 回填
/// '0px'＝红）。
#[test]
fn k292_length_var_undefined_inherits_true() {
    let (mut doc, _html, _body, div, p) = make_test_dom();
    doc.set_attribute(div, "id", "outer");
    doc.set_attribute(p, "id", "inner");
    let css = "@property --k292p3 { syntax: \"<length>\"; inherits: true; initial-value: 0px; }\n#outer { --k292p3: 42px; }\n#inner { --k292p3: var(--k292undef); }";
    let mut sys = StyleSystem::new();
    let styles = sys.compute_styles(&doc, &[CssParser::parse_stylesheet(css)]);
    let inner = doc.query_selector(doc.root(), "#inner").expect("inner");
    assert_eq!(
        styles
            .get(&inner)
            .unwrap()
            .custom_properties
            .get("--k292p3")
            .map(String::as_str),
        Some("42px"),
        "替换失败 IACVT inherits:true 取父值（HEAD initial '0px'＝红）"
    );
}

/// 「--p5 → 42px」判例形：替换成功但产物不合 `<length>` inherits:true →
/// 表值恢复父计算态 '42px'（HEAD raw 直通＝红）。
#[test]
fn k292_length_var_incompatible_inherits_true() {
    let (mut doc, _html, _body, div, p) = make_test_dom();
    doc.set_attribute(div, "id", "outer");
    doc.set_attribute(p, "id", "inner");
    let css = "@property --k292p5 { syntax: \"<length>\"; inherits: true; initial-value: 0px; }\n#k292inc { --k292inc: nolength; }\n#outer { --k292p5: 42px; }\n#inner { --k292inc: nolength; --k292p5: var(--k292inc); }";
    let mut sys = StyleSystem::new();
    let styles = sys.compute_styles(&doc, &[CssParser::parse_stylesheet(css)]);
    let inner = doc.query_selector(doc.root(), "#inner").expect("inner");
    assert_eq!(
        styles
            .get(&inner)
            .unwrap()
            .custom_properties
            .get("--k292p5")
            .map(String::as_str),
        Some("42px"),
        "产物分型失败 IACVT inherits:true 取父值（HEAD raw 'nolength' 直通＝红）"
    );
}

/// 「--p6 → 0px」判例形：产物不合 syntax inherits:false → initial 回填
///（HEAD raw 直通＝红；读面 initial 兜底值同但表载面不同——消费端 var()
/// 见 initial 计算值）。
#[test]
fn k292_length_var_incompatible_inherits_false() {
    let (mut doc, _html, _body, div, p) = make_test_dom();
    doc.set_attribute(div, "id", "outer");
    doc.set_attribute(p, "id", "inner");
    let css = "@property --k292p6 { syntax: \"<length>\"; inherits: false; initial-value: 0px; }\n#outer { --k292p6: 42px; }\n#inner { --k292inc: nolength; --k292p6: var(--k292inc); }";
    let mut sys = StyleSystem::new();
    let styles = sys.compute_styles(&doc, &[CssParser::parse_stylesheet(css)]);
    let inner = doc.query_selector(doc.root(), "#inner").expect("inner");
    assert_eq!(
        styles
            .get(&inner)
            .unwrap()
            .custom_properties
            .get("--k292p6")
            .map(String::as_str),
        Some("0px"),
        "产物分型失败 IACVT inherits:false 回落 initial（HEAD raw 直通＝红）"
    );
}

/// 控制锚：「--p4 → 0px」替换失败 inherits:false → initial 回填既有绿
///（k288 臂 inherits:false 域不受 k292 扰）。
#[test]
fn k292_control_var_undefined_inherits_false_initial() {
    let (mut doc, _html, _body, div, p) = make_test_dom();
    doc.set_attribute(div, "id", "outer");
    doc.set_attribute(p, "id", "inner");
    let css = "@property --k292p4 { syntax: \"<length>\"; inherits: false; initial-value: 0px; }\n#outer { --k292p4: 42px; }\n#inner { --k292p4: var(--k292undef); }";
    let mut sys = StyleSystem::new();
    let styles = sys.compute_styles(&doc, &[CssParser::parse_stylesheet(css)]);
    let inner = doc.query_selector(doc.root(), "#inner").expect("inner");
    assert_eq!(
        styles
            .get(&inner)
            .unwrap()
            .custom_properties
            .get("--k292p4")
            .map(String::as_str),
        Some("0px"),
        "替换失败 inherits:false initial 回填（k288 既有绿）"
    );
}

/// 控制锚：根元素 inherits:true 替换失败（无父值）→ initial 回填
///（invalid-at-computed-value-time test5「--p9 → 0px」判例既有绿——
/// IACVT 链无父可继承端不落 guaranteed-invalid）。
#[test]
fn k292_control_root_var_undefined_inherits_true_initial() {
    let (doc, html, _body, _div, _p) = make_test_dom();
    let css = "@property --k292p9 { syntax: \"<length>\"; inherits: true; initial-value: 0px; }\nhtml { --k292p9: var(--k292undef); }";
    let mut sys = StyleSystem::new();
    let styles = sys.compute_styles(&doc, &[CssParser::parse_stylesheet(css)]);
    assert_eq!(
        styles
            .get(&html)
            .unwrap()
            .custom_properties
            .get("--k292p9")
            .map(String::as_str),
        Some("0px"),
        "根无父值 IACVT 回落 initial（test5 判例既有绿）"
    );
}

/// 控制锚：`<color>` 合法值保 raw 直通（读面分型串化既有绿——
/// registered-property-cssom test8「pink」判例域不受 k292 扰）。
#[test]
fn k292_control_color_valid_kept_raw() {
    let (mut doc, _html, _body, _div, p) = make_test_dom();
    doc.set_attribute(p, "id", "inner");
    let css =
        "@property --k292v { syntax: \"<color>\"; inherits: true; initial-value: white; }\n#inner { --k292v: pink; }";
    let mut sys = StyleSystem::new();
    let styles = sys.compute_styles(&doc, &[CssParser::parse_stylesheet(css)]);
    let inner = doc.query_selector(doc.root(), "#inner").expect("inner");
    assert_eq!(
        styles
            .get(&inner)
            .unwrap()
            .custom_properties
            .get("--k292v")
            .map(String::as_str),
        Some("pink"),
        "合法值保 raw（读面串化通道既有绿）"
    );
}
