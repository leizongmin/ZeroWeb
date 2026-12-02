//! k253：容器基环境位穿线（z-index 整数槽 cq 单位）钉面。
//!
//! [`ComputedStyle::container_inline_size`] 环境位（inheritance 预应用段复制
//! 父链位＋主循环后容器臂写自身 content inline size）→ apply 面 z-index 臂 →
//! `eval_int_math_value` CalcContext.container_width——此前 cq 叶恒 None 拒式
//! （fail-closed），页面 `container: x / inline-size` 容器下 `calc(20cqw /
//! 1rem)` 拒式落 auto 而应 2。
//!
//! driving: wptfyi-css k253（css-values typed_arithmetic 容器族 F2P 靶：
//! [73] sign(0cqi/1px) + [74] clamp 链 + [77] `calc(20cqw / 1rem)`）。

use crate::ComputedStyle;
use zero_css_parser::values::eval_calc_with_context;
use zero_dom::parse_html;

fn compute_decls_with_container(root_decls: &str, container_decls: &str, decls: &str) -> ComputedStyle {
    let html = r#"<html><head></head><body><div id="c"><div id="t"></div></div></body></html>"#;
    let doc = parse_html(html);
    let stylesheets = vec![
        zero_css_parser::Parser::parse_stylesheet(&format!(":root {{ {root_decls} }}")),
        zero_css_parser::Parser::parse_stylesheet(&format!("#c {{ {container_decls} }}")),
        zero_css_parser::Parser::parse_stylesheet(&format!("#t {{ {decls} }}")),
    ];
    let mut sys = crate::StyleSystem::new();
    sys.set_viewport(800.0, 600.0);
    let styles = sys.compute_styles(&doc, &stylesheets);
    let t = doc.query_selector(doc.root(), "#t").expect("#t");
    styles.get(&t).expect("style").clone()
}

use crate::property::types::ZIndexValue;

/// s1：cq 基随容器真值（typed_arithmetic [77]）——容器 100px inline-size、
/// root 10px，`calc(20cqw / 1rem)` = 20×100/100/10 应 2（此前 cq 叶拒式）。
#[test]
fn s1_cqw_container_truth() {
    let style = compute_decls_with_container(
        "font-size: 10px;",
        "width: 100px; container-type: inline-size;",
        "z-index: calc(20cqw / 1rem);",
    );
    assert_eq!(style.z_index, ZIndexValue::Integer(2));
}

/// s2：cqi 零叶符号（[73]）——`sign(0cqi / 1px)`：0cqi = 0×容器基 = 0 →
/// 0/1px = +0 → sign = +0 应 0。
#[test]
fn s2_sign_zero_cqi() {
    let style = compute_decls_with_container(
        "font-size: 10px;",
        "width: 100px; container-type: inline-size;",
        "z-index: sign( 0cqi / 1px);",
    );
    assert_eq!(style.z_index, ZIndexValue::Integer(0));
}

/// s3：零符号夹逼链（[74]）——`clamp(-1, 1 / sign(0cqi/1px), 1)`：
/// sign = +0 → 1/+0 = +∞（css-values-4 §10.6 IEEE 除零）→ clamp 应 1。
#[test]
fn s3_clamp_zero_sign_chain() {
    let style = compute_decls_with_container(
        "font-size: 10px;",
        "width: 100px; container-type: inline-size;",
        "z-index: clamp(-1, 1 / sign( 0cqi / 1px), 1);",
    );
    assert_eq!(style.z_index, ZIndexValue::Integer(1));
}

/// s4：border-box 容器 content 差减——width 100px 含 padding 10px×2 →
/// content 80px，`calc(50cqw / 1rem)` = 50×80/100/10 应 4（content-box 同
/// 声明形应 5，差减分型非同值巧合）。
#[test]
fn s4_border_box_content_subtraction() {
    let style = compute_decls_with_container(
        "font-size: 10px;",
        "box-sizing: border-box; width: 100px; padding-left: 10px; padding-right: 10px; container-type: inline-size;",
        "z-index: calc(50cqw / 1rem);",
    );
    assert_eq!(style.z_index, ZIndexValue::Integer(4));
}

/// r1：链上无容器（container-type 缺省）维持 fail-closed 拒式零漂移——
/// cq 叶 None → 整式拒 → z_index 回落初值 Auto。
#[test]
fn r1_no_container_fail_closed() {
    let style = compute_decls_with_container("font-size: 10px;", "width: 100px;", "z-index: calc(20cqw / 1rem);");
    assert_eq!(style.z_index, ZIndexValue::Auto);
}

/// r2：容器 width 非 Px（percentage 形）静态不可判定 → None 拒式零漂移
///（不虚构 CB 基准——css-sizing-3 % 解析属布局期）。
#[test]
fn r2_percent_width_container_fail_closed() {
    let style = compute_decls_with_container(
        "font-size: 10px;",
        "width: 50%; container-type: inline-size;",
        "z-index: calc(20cqw / 1rem);",
    );
    assert_eq!(style.z_index, ZIndexValue::Auto);
}

/// r3：CalcContext 真值注入直证——container_width Some(100) 时
/// `calc(20cqw / 1rem)`（root 10px）= 2.0；None 时拒（拒面单证）。
#[test]
fn r3_ctx_container_truth_direct() {
    let expr = zero_css_parser::values::parse_math_function("calc(20cqw / 1rem)").expect("应解析");
    let ctx = zero_css_parser::values::CalcContext {
        root_font_size: Some(10.0),
        container_width: Some(100.0),
        ..Default::default()
    };
    assert_eq!(eval_calc_with_context(&expr, &ctx), Some(2.0));
    let ctx_none = zero_css_parser::values::CalcContext {
        root_font_size: Some(10.0),
        ..Default::default()
    };
    assert_eq!(eval_calc_with_context(&expr, &ctx_none), None);
}

/// r4：CSSOM 写门哨兵（validate_decl_value 尾部 apply-on-scratch 站）——
/// cq 形写面裁决过哨兵（文法/型别可解析即放行 store 原文），与级联
/// apply-on-dummy 哨兵同口径；typed_arithmetic `style.zIndex =
/// calc(20cqw / 1rem)` 写门拒绝=声明不落盘根因钉面（v1 电池 F2P=0 课）。
/// 真值仍由真实 apply 面承担——r1 无容器拒式不变即对照。
#[test]
fn r4_write_gate_cq_sentinel() {
    assert!(crate::property::apply::validate_decl_value(
        "z-index",
        "calc(20cqw / 1rem)"
    ));
    assert!(crate::property::apply::validate_decl_value(
        "z-index",
        "sign( 0cqi / 1px)"
    ));
    assert!(crate::property::apply::validate_decl_value(
        "z-index",
        "clamp(-1, 1 / sign( 0cqi / 1px), 1)"
    ));
    // 非 cq 形既有通过行零漂移（em/vw/字面）。
    assert!(crate::property::apply::validate_decl_value(
        "z-index",
        "calc(10em / 1rem)"
    ));
    assert!(crate::property::apply::validate_decl_value("z-index", "3"));
}
