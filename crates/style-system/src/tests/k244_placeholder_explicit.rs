//! k244：::placeholder 槽 font 存储位 + 作者 color 显式性位（css-pseudo-4 §4
//! placeholder-pseudo）。
//!
//! 覆盖：font-only 规则存槽（k135 bg 位/k242 first-letter/line/k243 marker 同型——
//! attr-pseudo-elem-invalidation-2 ::placeholder 键根因＝attr()% font-only 声明
//! 不存槽 → gCS 回落宿主）、显式性位三臂（color 规则 authored=true；font-only/
//! bg-only authored=false——paint 消费门按位回落 UA 灰，槽 Some 不再蕴含作者
//! color）、值域门（非法 color 值不升 authored——R5321 invalid 族教训）。

use super::super::*;
use super::helpers::*;
use zero_css_parser::Parser;

fn parse(css: &str) -> Vec<zero_css_parser::Stylesheet> {
    vec![Parser::parse_stylesheet(css)]
}

/// 组装页：html > body > input#i（type=text + 非空 placeholder 属性——宿主门）。
fn make_placeholder_page() -> (Document, NodeId) {
    let mut doc = Document::new();
    let root = doc.root();
    let html = doc.create_element("html");
    doc.append_child(root, html).unwrap();
    let body = doc.create_element("body");
    doc.append_child(html, body).unwrap();
    let input = doc.create_element("input");
    doc.set_attribute(input, "id", "i");
    doc.set_attribute(input, "type", "text");
    doc.set_attribute(input, "placeholder", "Enter text");
    doc.append_child(body, input).unwrap();
    (doc, input)
}

/// font-only 规则存槽（k244 font 位）且显式性位 false（无作者 color）。
#[test]
fn test_k244_font_only_slot_stored_not_authored() {
    let (doc, input) = make_placeholder_page();
    let mut sys = StyleSystem::new();
    let styles = sys.compute_styles(&doc, &parse("#i::placeholder { font-size: 24px; font-weight: 300; }"));
    let st = styles.get(&input).expect("元素样式应在表内");
    let ph = st
        .placeholder_pseudo
        .as_ref()
        .expect("font-only ::placeholder 应存槽（k244 font 位）");
    assert_eq!(ph.font_size, LengthValue::Px(24.0), "槽 font_size 应存 24px");
    assert!(
        !st.placeholder_color_authored,
        "font-only 页形显式性位应为 false（无作者 color 声明）"
    );
}

/// color 规则页形显式性位 true（值差臂——R5051 既有存储行为加位零漂移）。
#[test]
fn test_k244_color_rule_authored_true() {
    let (doc, input) = make_placeholder_page();
    let mut sys = StyleSystem::new();
    let styles = sys.compute_styles(&doc, &parse("#i::placeholder { color: green; }"));
    let st = styles.get(&input).expect("元素样式应在表内");
    assert!(st.placeholder_color_authored, "color 规则（值差）应升显式性位");
    assert!(st.placeholder_pseudo.is_some(), "color 规则存槽（R5051 既有行为）");
}

/// bg-only 规则页形存槽（k135 既有行为）且显式性位 false（槽 Some 携宿主继承色，
/// paint 回落 UA 灰——chromium ::placeholder UA origin 同形）。
#[test]
fn test_k244_bg_only_slot_not_authored() {
    let (doc, input) = make_placeholder_page();
    let mut sys = StyleSystem::new();
    let styles = sys.compute_styles(&doc, &parse("#i::placeholder { background-color: green; }"));
    let st = styles.get(&input).expect("元素样式应在表内");
    assert!(
        st.placeholder_pseudo.is_some(),
        "bg-only ::placeholder 应存槽（k135 门扩面既有行为）"
    );
    assert!(
        !st.placeholder_color_authored,
        "bg-only 页形显式性位应为 false（无作者 color 声明）"
    );
}

/// color+font 组合规则页形双真：槽携 font 位存储且显式性位 true（值差臂免探针）。
#[test]
fn test_k244_color_and_font_both() {
    let (doc, input) = make_placeholder_page();
    let mut sys = StyleSystem::new();
    let styles = sys.compute_styles(&doc, &parse("#i::placeholder { color: green; font-size: 24px; }"));
    let st = styles.get(&input).expect("元素样式应在表内");
    let ph = st.placeholder_pseudo.as_ref().expect("组合规则应存槽");
    assert_eq!(ph.font_size, LengthValue::Px(24.0));
    assert!(st.placeholder_color_authored, "color 值差应升显式性位");
}

/// 同值 color 规则页形走 collect 探针升位（值差臂不中——探针判作者声明存在性，
/// R5321 ::selection 位同构）。宿主 color 默认黑，`color: black` 同值不触发值差，
/// 但作者声明在场 → authored=true。
#[test]
fn test_k244_same_value_color_probe_authored() {
    let (doc, input) = make_placeholder_page();
    let mut sys = StyleSystem::new();
    let styles = sys.compute_styles(
        &doc,
        &parse("body { color: black; } #i::placeholder { color: black; font-size: 24px; }"),
    );
    let st = styles.get(&input).expect("元素样式应在表内");
    assert!(
        st.placeholder_pseudo.is_some(),
        "同值 color + font 组合应存槽（font 位）"
    );
    assert!(st.placeholder_color_authored, "同值 color 应经 collect 探针升显式性位");
}

/// 值域门：非法 color 值不升 authored（R5321 invalid 族教训——探针按值域
/// parse_color 判，`color: qqq` 级联期丢弃不构成作者 color）。
#[test]
fn test_k244_invalid_color_value_not_authored() {
    let (doc, input) = make_placeholder_page();
    let mut sys = StyleSystem::new();
    let styles = sys.compute_styles(&doc, &parse("#i::placeholder { color: qqq; font-size: 24px; }"));
    let st = styles.get(&input).expect("元素样式应在表内");
    assert!(st.placeholder_pseudo.is_some(), "font 位应存槽（font-size 差异）");
    assert!(
        !st.placeholder_color_authored,
        "非法 color 值不应升显式性位（paint 回落 UA 灰）"
    );
}

/// 无 ::placeholder 规则页形槽 None 且显式性位 false（缺省臂零漂移）。
#[test]
fn test_k244_no_rule_slot_none_bit_false() {
    let (doc, input) = make_placeholder_page();
    let mut sys = StyleSystem::new();
    let styles = sys.compute_styles(&doc, &parse("#i { color: green; }"));
    let st = styles.get(&input).expect("元素样式应在表内");
    assert!(st.placeholder_pseudo.is_none(), "无规则不存槽");
    assert!(!st.placeholder_color_authored, "无规则显式性位 false");
}
