//! k252：rem 根真值穿线（z-index 整数槽）钉面。
//!
//! [`ComputedStyle::root_font_size`] 环境位（inheritance 预应用段注入：根元素
//! 写自身最终 Px、子孙继承父链位）→ apply 面 z-index 臂 →
//! `eval_int_math_value` CalcContext.root_font_size——此前恒 16px 约定，页面
//! `:root{font-size:10px}` 下 `calc(10em / 1rem)` 解 160/16=6 而应 10。
//!
//! driving: wptfyi-css k252（css-values typed_arithmetic rem 族 F2P 靶：
//! [38] sign 链 + [40] `calc(10em / 1rem)`）。

use crate::ComputedStyle;
use zero_css_parser::values::eval_calc_with_context;
use zero_dom::parse_html;

fn compute_decls_with_root(root_decls: &str, decls: &str) -> ComputedStyle {
    let html = r#"<html><head></head><body><div><p id="t"></p></div></body></html>"#;
    let doc = parse_html(html);
    let stylesheets = vec![
        zero_css_parser::Parser::parse_stylesheet(&format!(":root {{ {root_decls} }}")),
        zero_css_parser::Parser::parse_stylesheet(&format!("#t {{ {decls} }}")),
    ];
    let mut sys = crate::StyleSystem::new();
    sys.set_viewport(800.0, 600.0);
    let styles = sys.compute_styles(&doc, &stylesheets);
    let t = doc.query_selector(doc.root(), "#t").expect("#t");
    styles.get(&t).expect("style").clone()
}

use crate::property::types::ZIndexValue;

/// s1：rem 基随 :root 真值（typed_arithmetic [40]）——root 10px、#t 继承
/// 10px，`calc(10em / 1rem)` = 100/10 应 10（k252 前按 16 基解 6）。
#[test]
fn s1_rem_root_truth() {
    let style = compute_decls_with_root("font-size: 10px;", "z-index: calc(10em / 1rem);");
    assert_eq!(style.z_index, ZIndexValue::Integer(10));
}

/// s2：sign 链随 rem 真值（[38]）——`10px / 1rem` = 1（root 10px）→
/// `sign(1) - sign(1em + 1px)` = 1 - 1 = 0 → `sign(0)` = 0 → 3。
#[test]
fn s2_sign_chain_root_truth() {
    let style = compute_decls_with_root(
        "font-size: 10px;",
        "z-index: calc(3 + sign(10px / 1rem - sign(1em + 1px)));",
    );
    assert_eq!(style.z_index, ZIndexValue::Integer(3));
}

/// s3：em（own）/rem（root）分型验证——root 10px、#t font-size 2em = 20px，
/// `calc(10em / 1rem)` = 200/10 应 20（两基准分离，非同值巧合）。
#[test]
fn s3_em_rem_basis_separation() {
    let style = compute_decls_with_root("font-size: 10px;", "font-size: 2em; z-index: calc(10em / 1rem);");
    assert_eq!(style.z_index, ZIndexValue::Integer(20));
}

/// s4：未声明 :root font-size（initial 16 形）回落旧约定零漂移——
/// 160/16 = 10（k251 前行为恒等）。
#[test]
fn s4_initial_root_falls_back_16() {
    let style = compute_decls_with_root("", "z-index: calc(10em / 1rem);");
    assert_eq!(style.z_index, ZIndexValue::Integer(10));
}

/// s5：显式 :root 16px 声明与 initial 形同值（真值=约定值恒等面）。
#[test]
fn s5_declared_16_same_as_initial() {
    let style = compute_decls_with_root("font-size: 16px;", "z-index: calc(10em / 1rem);");
    assert_eq!(style.z_index, ZIndexValue::Integer(10));
}

/// r1：k250 em 基准不受本刀扰动——font_size ctx 臂独立（own 10px，
/// `calc(10em / 1px)` = 100）。
#[test]
fn r1_em_basis_unaffected() {
    let style = compute_decls_with_root("font-size: 10px;", "z-index: calc(10em / 1px);");
    assert_eq!(style.z_index, ZIndexValue::Integer(100));
}

/// r2：探测面 None 回落 16px 约定（`eval_int_math_value` 直调无环境位——
/// root 10px 不泄漏进独立求值：own 10px × 10 = 100px，1rem 按 16 基 →
/// 100/16 = 6.25 → round 6）。
#[test]
fn r2_probe_face_none_fallback() {
    let v = crate::property::parse::eval_int_math_value("calc(10em / 1rem)", None, Some(10.0), None, None, None)
        .expect("应解析");
    assert_eq!(v, 6, "None rem 基走 16px 约定：100/16=6.25→6");
}

/// r3：CalcContext 真值注入直证——root_font_px Some(10) 时 10em(own 10px)
/// /1rem(10px) = 10。
#[test]
fn r3_ctx_root_truth_direct() {
    let expr = zero_css_parser::values::parse_math_function("calc(10em / 1rem)").expect("应解析");
    let ctx = zero_css_parser::values::CalcContext {
        font_size: Some(10.0),
        root_font_size: Some(10.0),
        ..Default::default()
    };
    assert_eq!(eval_calc_with_context(&expr, &ctx), Some(10.0));
}
