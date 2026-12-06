//! k250：typed arithmetic 整数槽（z-index）真值 ctx＋负零符号位钉面。
//!
//! `eval_int_math_value` 双臂统一 [`CalcContext`]（k250 前 sibling None 臂走
//! 16px 固定基准——真实级联 sibling None 时 `calc(10em / 1px)` 解 160 而页面
//! 10px 应 100）＋NaN/±∞ 不拒（饱和 cast：NaN→0、±∞→i64 极值→i32 clamp）；
//! css-parser 负 Length 叶零锚 `-0px`（`-0em` 保 -0 符号位——+0 锚折 +0，
//! `1 / sign(-0em / 1px)` 反号 +∞）。
//!
//! driving: wptfyi-css k250（css-values typed_arithmetic 8 键 F2P 靶：
//! [3][4][10][11][15][16][17][18]）。

use crate::ComputedStyle;
use zero_css_parser::values::{eval_calc_with_default_font, parse_math_function};
use zero_dom::parse_html;

fn compute_decls(decls: &str) -> ComputedStyle {
    let html = r#"<html><head></head><body><div><p id="t"></p></div></body></html>"#;
    let doc = parse_html(html);
    let stylesheets = vec![zero_css_parser::Parser::parse_stylesheet(&format!("#t {{ {decls} }}"))];
    let mut sys = crate::StyleSystem::new();
    sys.set_viewport(800.0, 600.0);
    let styles = sys.compute_styles(&doc, &stylesheets);
    let t = doc.query_selector(doc.root(), "#t").expect("#t");
    styles.get(&t).expect("style").clone()
}

use crate::property::types::ZIndexValue;

/// s1：em 基准随元素真值（typed_arithmetic [3]）——`#t` font 10px，
/// `calc(10em / 1px)` 应 100（k250 前走 16px 默认臂解 160）。
#[test]
fn s1_em_basis_own_font() {
    let style = compute_decls("font-size: 10px; z-index: calc(10em / 1px);");
    assert_eq!(style.z_index, ZIndexValue::Integer(100));
}

/// s2：NaN 整数槽 censor 0（css-values-4 §10.6/§10.12 口径；[4]）。
#[test]
fn s2_nan_censors_zero() {
    let style = compute_decls("font-size: 10px; z-index: calc(1px / 10em * NaN);");
    assert_eq!(style.z_index, ZIndexValue::Integer(0));
}

/// s3：±∞ 饱和 cast → i32 clamp 顶格（[11] `calc(10em / 0em)` ≥1e6 断言）。
#[test]
fn s3_infinity_clamps_i32_max() {
    let style = compute_decls("font-size: 10px; z-index: calc(10em / 0em);");
    assert_eq!(style.z_index, ZIndexValue::Integer(i32::MAX));
}

/// s4：负零符号位全链（[12]）——`-0em` 保 -0 → `sign` 产 -0 →
/// `1 / -0` = -∞ → clamp 顶 -1。
#[test]
fn s4_negative_zero_sign_chain() {
    let style = compute_decls("font-size: 10px; z-index: clamp(-1, 1 / sign(-0em / 1px), 1);");
    assert_eq!(style.z_index, ZIndexValue::Integer(-1));
}

/// s5：`sign(-0em / 1px)` used 值 0（test_zero 首行；round(-0)=0）。
#[test]
fn s5_sign_negative_zero_used_zero() {
    let style = compute_decls("font-size: 10px; z-index: sign(-0em / 1px);");
    assert_eq!(style.z_index, ZIndexValue::Integer(0));
}

/// s6：vh 视口 800×600 约定解禁（[17]/[18]）——`exp(-1vh / 0px)` =
/// exp(-∞) = 0 → sign 0；`1 / sign` = +∞ → clamp 顶 1。
#[test]
fn s6_vh_viewport_convention() {
    let style = compute_decls("font-size: 10px; z-index: sign(exp(-1vh / 0px));");
    assert_eq!(style.z_index, ZIndexValue::Integer(0));
    let style = compute_decls("font-size: 10px; z-index: clamp(-1, 1 / sign(exp(-1vh / 0px)), 1);");
    assert_eq!(style.z_index, ZIndexValue::Integer(1));
}

/// s7：cap 约定（computed.rs 0.8 系数）解禁＋负零（[15]/[16]）——
/// `atan2(-0cap / 1px, 0em / 1px)` = atan2(-0, +0) = -0 → clamp -1。
#[test]
fn s7_cap_basis_negative_zero_atan2() {
    let style = compute_decls("font-size: 10px; z-index: clamp(-1, 1 / sign(atan2(-0cap / 1px, 0em / 1px)), 1);");
    assert_eq!(style.z_index, ZIndexValue::Integer(-1));
}

/// r1：非零负长度重写回归——`-10em` 无 font 声明走 16px 默认 → -160。
#[test]
fn r1_nonzero_negative_length_rewrite() {
    let style = compute_decls("z-index: calc(-10em / 1px);");
    assert_eq!(style.z_index, ZIndexValue::Integer(-160));
}

/// r2：裸字面文法门仍在——`10.1` 非 <integer> 文法（§5.2 无分数形），
/// 不得借整数槽 eval 臂取整复活。
#[test]
fn r2_bare_literal_gate_intact() {
    assert_eq!(
        crate::property::parse::eval_int_math_value("10.1", None, None, None, None, None),
        None
    );
    assert_eq!(
        crate::property::parse::eval_int_math_value("1e1", None, None, None, None, None),
        None
    );
}

/// r3：css-parser 负零锚求值直钉——`calc(-0em)` default-font eval 保 -0
/// 符号位；非零 `-5em` 求值不变。
#[test]
fn r3_parser_negative_zero_anchor_eval() {
    let expr = parse_math_function("calc(-0em)").expect("parse calc(-0em)");
    let v = eval_calc_with_default_font(&expr).expect("eval");
    assert!(v == 0.0 && v.is_sign_negative(), "got {v}");
    let expr = parse_math_function("calc(-5em)").expect("parse calc(-5em)");
    assert_eq!(eval_calc_with_default_font(&expr), Some(-80.0));
}
