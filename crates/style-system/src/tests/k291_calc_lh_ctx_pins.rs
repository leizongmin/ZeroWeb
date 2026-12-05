//! k291：resolve_length Calc 臂 lh/rlh 叶基钉面（css-values-4 §6.2
//! <https://drafts.csswg.org/css-values-4/#lh>）。
//!
//! 勘形定谳：`resolve_length_inner` Calc 臂构建的 CalcContext 缺
//! `line_height`——calc 内 Lh 叶求值 None → 全式 fail-closed 0（NaN censor
//! `unwrap_or(0.0)`）。字段通道（margin 等）不受扰：`resolve_lh_field` 经
//! `rewrite_calc_lh` 在求值前把树内 Lh 预改写 Px；font-size 槽等非字段消费
//! 面先于 line-height 解析走本 Calc 臂。unit-cycles「Font-dependent
//! unregistered variables referencing env() can be used in font-size」
//! `font-size: calc(10lh + env(test, 0px))` expected "192px" got "0px" 判例
//! ＝双通道一致性缺口（expected 走 margin 字段 192、actual 走 fs 槽 0）。
//! 钉值锚定 16px normal 行高 ×1.2＝19.2 基（与直解 Lh 臂同源）。

use super::super::*;
use super::helpers::make_test_dom;
use zero_css_parser::Parser as CssParser;

/// font-size: calc(10lh + 2px) → 194（HEAD Calc 臂 Lh 叶 fail-closed 0＝红）。
#[test]
fn k291_fs_calc_lh_plus_px() {
    let (mut doc, _html, _body, _div, p) = make_test_dom();
    doc.set_attribute(p, "id", "actual");
    let css = "#actual { font-size: calc(10lh + 2px); }";
    let mut sys = StyleSystem::new();
    let styles = sys.compute_styles(&doc, &[CssParser::parse_stylesheet(css)]);
    match &styles.get(&p).expect("p style").font_size {
        zero_css_parser::values::LengthValue::Px(v) => {
            assert_eq!(
                *v, 194.0,
                "calc(10lh + 2px) @16px 1.2 基＝194px（fs 槽 fail-closed 0 形＝红）"
            )
        }
        other => panic!("expected px font-size, got {other:?}"),
    }
}

/// 语料判例 3 全形：未注册属性值 `calc(10lh + env(test, 0px))` 经 var() 代入
/// font-size 槽 → 192（env fallback 0px；HEAD 槽侧 0px＝红）。
#[test]
fn k291_fs_calc_env_lh_unregistered_var() {
    let (mut doc, _html, _body, div, p) = make_test_dom();
    doc.set_attribute(p, "id", "actual");
    let css = "#main { --zzlh-env: calc(10lh + env(test, 0px)); }\n#actual { font-size: var(--zzlh-env); }";
    let mut sys = StyleSystem::new();
    let styles = sys.compute_styles(&doc, &[CssParser::parse_stylesheet(css)]);
    match &styles.get(&p).expect("p style").font_size {
        zero_css_parser::values::LengthValue::Px(v) => {
            assert_eq!(
                *v, 192.0,
                "calc(10lh + env(test, 0px)) @ parent 16＝192px（unit-cycles 判例 3 期望锚）"
            )
        }
        other => panic!("expected px font-size, got {other:?}"),
    }
}

/// calc 内 rlh 叶同臂收口：`calc(2rlh + 1px)` → 37（2×18 根基＋1；ctx
/// root_line_height 臂与直解 Rlh 臂 unwrap_or 同源；HEAD 0＝红）。
#[test]
fn k291_fs_calc_rlh_leaf() {
    let (mut doc, _html, _body, _div, p) = make_test_dom();
    doc.set_attribute(p, "id", "actual");
    let css = "#actual { font-size: calc(2rlh + 1px); }";
    let mut sys = StyleSystem::new();
    let styles = sys.compute_styles(&doc, &[CssParser::parse_stylesheet(css)]);
    match &styles.get(&p).expect("p style").font_size {
        zero_css_parser::values::LengthValue::Px(v) => {
            assert_eq!(*v, 37.0, "calc(2rlh + 1px) @ 根基 18＝37px")
        }
        other => panic!("expected px font-size, got {other:?}"),
    }
}

/// 控制锚：plain `10lh` 直解臂既有绿（fs 槽 1.2em 近似基＝192）。
#[test]
fn k291_fs_plain_lh_control() {
    let (mut doc, _html, _body, _div, p) = make_test_dom();
    doc.set_attribute(p, "id", "actual");
    let css = "#actual { font-size: 10lh; }";
    let mut sys = StyleSystem::new();
    let styles = sys.compute_styles(&doc, &[CssParser::parse_stylesheet(css)]);
    match &styles.get(&p).expect("p style").font_size {
        zero_css_parser::values::LengthValue::Px(v) => {
            assert_eq!(*v, 192.0, "plain 10lh @16px＝192px（直解臂既有绿）")
        }
        other => panic!("expected px font-size, got {other:?}"),
    }
}

/// 双通道一致性控制锚：margin-bottom `calc(10lh + 0px)` 字段通道既有绿
///（resolve_lh_field rewrite_calc_lh 预改写路径——k290 域）＝判例 expected
/// 侧锚，与 fs 槽 actual 侧同值。
#[test]
fn k291_mb_calc_lh_field_channel_control() {
    let (mut doc, _html, _body, _div, p) = make_test_dom();
    doc.set_attribute(p, "id", "actual");
    let css = "#actual { margin-bottom: calc(10lh + 0px); }";
    let mut sys = StyleSystem::new();
    let styles = sys.compute_styles(&doc, &[CssParser::parse_stylesheet(css)]);
    let st = styles.get(&p).unwrap();
    assert_eq!(
        st.margin_bottom,
        LengthValue::Px(192.0),
        "margin 字段通道 calc(10lh)＝192px（expected 侧锚）"
    );
}
