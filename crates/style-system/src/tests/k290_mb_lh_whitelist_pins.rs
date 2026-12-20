//! k290：margin/inset 族 lh 放行＋字段 Normal 基 1.2 收口钉面（css-values-4
//! §6.2 <https://drafts.csswg.org/css-values-4/#lh>）。
//!
//! 勘形定谳：`positioned_offset_length_is_valid` 白名单此前只放行 Rlh——
//! margin 声明 `10lh` 解析出 `LengthValue::Lh` 后被此门弃置，槽回落默认
//! `Px(0.0)`，gCS 读 0px；unit-cycles 语料四个判例的期望通道全走
//! `compute_margin_bottom(<lh 形>, …)`，故 expected 侧全线塌 0。刀两处＝
//! ① 白名单补 Lh 臂（弃置→落槽）；② 级联字段站 `resolve_lh_field` Normal
//! 基 1.164→1.2——判例双通道自洽（expected＝margin 字段、actual＝
//! font-size/line-height 槽），槽侧 k287 绝对化站＝1.2 域（76.8 锚），
//! 字段侧 1.164 使同元素两通道差 3% 恒异侧。钉值全部锚定语料判例期望
//! 通道（16px normal 行高 ×1.2＝19.2 基）。

use super::super::*;
use super::helpers::make_test_dom;
use zero_css_parser::Parser as CssParser;

/// margin-bottom: 10lh 字面形落槽＋解析 192（判例 1 'unregistered-lh' 期望
/// 通道锚：parent mb 10lh → 192px；刀前＝弃置 Px(0.0)）。
#[test]
fn k290_mb_literal_lh_lands() {
    let (mut doc, _html, _body, div, _p) = make_test_dom();
    doc.set_attribute(div, "id", "a");
    let css = "#a { margin-bottom: 10lh; }";
    let mut sys = StyleSystem::new();
    let styles = sys.compute_styles(&doc, &[CssParser::parse_stylesheet(css)]);
    let st = styles.get(&div).unwrap();
    assert_eq!(
        st.margin_bottom,
        LengthValue::Px(192.0),
        "10lh @16px 1.2 基＝192px（判例 1 期望锚；弃置形＝Px(0)）"
    );
}

/// mb 2lh → 38.4（判例 2 'font-size-lh-universal' 期望通道锚：
/// `compute_margin_bottom('2lh', parent)`）。
#[test]
fn k290_mb_2lh_approx_basis() {
    let (mut doc, _html, _body, div, _p) = make_test_dom();
    doc.set_attribute(div, "id", "a");
    let css = "#a { margin-bottom: 2lh; }";
    let mut sys = StyleSystem::new();
    let styles = sys.compute_styles(&doc, &[CssParser::parse_stylesheet(css)]);
    let st = styles.get(&div).unwrap();
    assert_eq!(st.margin_bottom, LengthValue::Px(38.4), "2lh @16px＝38.4px");
}

/// var() 介导形（`--u: 10lh`）与 calc+env 产物形（`--u-env: calc(10lh +
/// env(test, 0px))`）落槽解析 192（判例 1/3 期望通道 var/calc-env 形）。
#[test]
fn k290_mb_var_and_env_forms_land() {
    let (mut doc, _html, _body, div, _p) = make_test_dom();
    doc.set_attribute(div, "id", "a");
    let css = ":root { --u: 10lh; --u-env: calc(10lh + env(test, 0px)); }\n\
               #a { margin-bottom: var(--u); margin-top: var(--u-env); }";
    let mut sys = StyleSystem::new();
    let styles = sys.compute_styles(&doc, &[CssParser::parse_stylesheet(css)]);
    let st = styles.get(&div).unwrap();
    assert_eq!(
        st.margin_bottom,
        LengthValue::Px(192.0),
        "var(--u) 介导 10lh 应落槽解析 192px"
    );
    assert_eq!(
        resolve_length(&st.margin_top, 16.0, None, None),
        192.0,
        "calc(10lh+env) 产物形应解析 192px（env(test,0px)＝0 叶）"
    );
}

/// 4lh @ font unset 基＝76.8（判例 4 期望通道锚：
/// `compute_dimension('4lh', 'unset')`＝ref 16px normal 行高 ×1.2）。
#[test]
fn k290_mb_4lh_unset_basis() {
    let (mut doc, _html, _body, div, _p) = make_test_dom();
    doc.set_attribute(div, "id", "ref");
    let css = "#ref { margin-bottom: 4lh; }";
    let mut sys = StyleSystem::new();
    let styles = sys.compute_styles(&doc, &[CssParser::parse_stylesheet(css)]);
    let st = styles.get(&div).unwrap();
    assert_eq!(
        st.margin_bottom,
        LengthValue::Px(76.8),
        "4lh @16px＝76.8px（判例 4 期望锚）"
    );
}

/// inset 共享门同域放行：`top: 2lh` 落槽解析 38.4（刀前弃置回落默认）。
/// 门为 margin/inset 共享路径，放行域随门一刀收口。
#[test]
fn k290_inset_top_lh_lands() {
    let (mut doc, _html, _body, div, _p) = make_test_dom();
    doc.set_attribute(div, "id", "a");
    let css = "#a { position: absolute; top: 2lh; }";
    let mut sys = StyleSystem::new();
    let styles = sys.compute_styles(&doc, &[CssParser::parse_stylesheet(css)]);
    let st = styles.get(&div).unwrap();
    assert_eq!(st.top, LengthValue::Px(38.4), "top: 2lh @16px＝38.4px");
}
