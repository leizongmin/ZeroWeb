//! k263（css-properties-values-api-1 §2.7.1 font 相对单位环基＋§2.4 数值
//! syntax 计算值）：settings math 位解析钉、注册属性数值 syntax typed 基钉
//!（父基/自身基）、读面直通幂等钉、unit-cycles plain 形不扰钉。
//!
//! 语料锚：font-property-unit-cycles.tentative.html 65F——settings 10 腿
//! （split_font_settings_list 函数实参逗号破形）、var 族 30 腿＋G3 22 腿
//! （注册数值 syntax 表值未 typed，读面空）。
//! <https://drafts.css-houdini.org/css-properties-values-api-1/#dependency-cycles-via-relative-units>

use super::super::*;
use super::helpers::make_test_dom;
use zero_css_parser::Parser as CssParser;

const MATH_NUMBER: &str = "calc(1 * tan(atan2(1em, 1px)))";

/// 表值数值前缀解（f64 trig 产物带尾差——断言走容差，字符串形按 typed 通道
/// 直通语义另有精确钉）。
fn num_of(v: Option<&String>) -> f64 {
    let s = v.expect("table value");
    let t = s.trim();
    let end = t[..]
        .find(|c: char| !(c.is_ascii_digit() || c == '.' || c == '-' || c == '+'))
        .unwrap_or(t.len());
    t[..end].parse::<f64>().expect("numeric prefix")
}

fn tbl_f64(sys: &StyleSystem, k: &str) -> f64 {
    num_of(sys.custom_properties.get(k))
}

#[test]
fn k263_ffs_parse_math_with_font() {
    // css-parser settings math 整数位：None 基拒绝（纯字面域），16px 基可解
    //（split 顶层感知——atan2 实参逗号非项分隔；回归钉对
    // k263_font_settings_math_suffix_top_level_comma）。
    let v = format!(r#""tnum" {MATH_NUMBER}"#);
    assert!(zero_css_parser::values::parse_font_feature_settings(&v).is_none());
    let got = zero_css_parser::values::parse_font_feature_settings_with_font(&v, Some(16.0));
    assert!(got.is_some(), "16px basis must accept: {got:?}");
}

#[test]
fn k263_eval_font_slot_number_control() {
    // font-weight 槽数值 eval 同文本（probe 实证通道——回归钉）。
    assert_eq!(
        crate::property::apply::eval_font_slot_math_number(MATH_NUMBER, 16.0, None),
        Some(16.0)
    );
}

#[test]
fn k263_eval_calc_font_metric_ctx() {
    // metric ctx 形（font_slot_calc_context / font_settings_calc_context 同值
    // 口径）对 atan2 font 相对实参求值恒等——typed 核回归钉。
    let expr = zero_css_parser::values::parse_math_function(MATH_NUMBER).expect("parse");
    assert!(zero_css_parser::values::calc_expr_is_number(&expr));
    let slot = crate::property::parse::font_slot_calc_context(16.0);
    assert_eq!(
        zero_css_parser::values::eval_calc_with_context(&expr, &slot),
        Some(16.0)
    );
}

#[test]
fn k263_ffs_apply_dummy_math() {
    // apply-on-dummy（级联合法性门同式调用）接受 math settings 形。
    let mut dummy = ComputedStyle::default();
    let v = format!(r#""tnum" {MATH_NUMBER}"#);
    assert!(crate::property::apply::apply_property_value_with_quirks(
        &mut dummy,
        "font-feature-settings",
        &v,
        false,
        false,
        Some((1, 1)),
    ));
}

#[test]
fn k263_ffs_rule_computed_parent_basis() {
    // 全管线 stylesheet 规则：父 30px 基 → tnum 30（font_slot_font_px 父基
    // 约定，tentative「uses parent em」判例）。
    let (mut doc, _html, _body, _div, p) = make_test_dom();
    doc.set_attribute(p, "id", "actual");
    let css = "div { font-size: 30px; } #actual { font-feature-settings: \"tnum\" calc(1 * tan(atan2(1em, 1px))); }";
    let mut sys = StyleSystem::new();
    let styles = sys.compute_styles(&doc, &[CssParser::parse_stylesheet(css)]);
    let st = styles.get(&p).expect("p style");
    let zero_css_parser::values::FontFeatureSettingsValue::Features(fs) = &st.font_feature_settings else {
        panic!("expected applied settings, got {:?}", st.font_feature_settings);
    };
    assert_eq!(fs.len(), 1);
    assert_eq!(fs[0].tag, *b"tnum");
    assert_eq!(fs[0].value, 30);
}

#[test]
fn k263_number_reg_own_basis() {
    // G3 形：<number> 注册属性 calc em 无消费方 → 自身 font 基（10px）typed
    // 落表（读面 canonicalize 直通）。
    let (mut doc, _html, _body, _div, p) = make_test_dom();
    doc.set_attribute(p, "id", "actual");
    let css = format!(
        "@property --zzn {{ syntax: \"<number>\"; inherits: false; initial-value: 0; }}
        div {{ font-size: 30px; }}
        #actual {{ font-size: 10px; --zzn: {MATH_NUMBER}; }}"
    );
    let mut sys = StyleSystem::new();
    sys.compute_styles(&doc, &[CssParser::parse_stylesheet(&css)]);
    assert!((tbl_f64(&sys, "--zzn") - 10.0).abs() < 1e-6, "own basis table value");
}

#[test]
fn k263_number_reg_parent_basis_cycle() {
    // G2 形：font-weight var() 引用 → §2.7.1 环臂父基（30px）→ 表 "30"，
    // 槽消费 Absolute(30)。
    let (mut doc, _html, _body, _div, p) = make_test_dom();
    doc.set_attribute(p, "id", "actual");
    let css = format!(
        "@property --zzn {{ syntax: \"<number>\"; inherits: false; initial-value: 0; }}
        div {{ font-size: 30px; }}
        #actual {{ font-size: 10px; --zzn: {MATH_NUMBER}; font-weight: var(--zzn); }}"
    );
    let mut sys = StyleSystem::new();
    let styles = sys.compute_styles(&doc, &[CssParser::parse_stylesheet(&css)]);
    assert!((tbl_f64(&sys, "--zzn") - 30.0).abs() < 1e-6, "parent basis table value");
    assert_eq!(
        styles.get(&p).expect("p style").font_weight,
        crate::property::types::FontWeightValue::Absolute(30)
    );
}

#[test]
fn k263_integer_reg_rounds() {
    // <integer>：计算值非整数四舍五入（10.000…4 → 10）。
    let (mut doc, _html, _body, _div, p) = make_test_dom();
    doc.set_attribute(p, "id", "actual");
    let css = format!(
        "@property --zzi {{ syntax: \"<integer>\"; inherits: false; initial-value: 0; }}
        #actual {{ font-size: 10px; --zzi: {MATH_NUMBER}; }}"
    );
    let mut sys = StyleSystem::new();
    sys.compute_styles(&doc, &[CssParser::parse_stylesheet(&css)]);
    assert_eq!(sys.custom_properties.get("--zzi").map(String::as_str), Some("10"));
}

#[test]
fn k263_length_reg_ex_parent_basis_192_nail() {
    // G2 ex 形：19.2 双基分裂回归钉——font-size var() 引用 <length> calc ex
    // → 父基 0.8×30=24px（非 final-font 0.8×24=19.2）。
    let (mut doc, _html, _body, _div, p) = make_test_dom();
    doc.set_attribute(p, "id", "actual");
    let css = "@property --zzl { syntax: \"<length>\"; inherits: false; initial-value: 0px; }
        div { font-size: 30px; }
        #actual { --zzl: calc(1px * tan(atan2(1ex, 1px))); font-size: var(--zzl); }"
        .to_string();
    let mut sys = StyleSystem::new();
    let styles = sys.compute_styles(&doc, &[CssParser::parse_stylesheet(&css)]);
    assert!((tbl_f64(&sys, "--zzl") - 24.0).abs() < 1e-6, "parent basis ex");
    match &styles.get(&p).expect("p style").font_size {
        LengthValue::Px(v) => assert!((*v - 24.0).abs() < 1e-6, "font-size got {v}"),
        other => panic!("font-size {other:?}"),
    }
}

#[test]
fn k263_length_reg_cap_ic_own_basis() {
    // G3 cap/ic 形：metric ctx 缺口收口（cap 0.8×10=8px、ic 1.0×10=10px；
    // resolve_length 默认度量产 0 曾 NaN）。
    let (mut doc, _html, _body, _div, p) = make_test_dom();
    doc.set_attribute(p, "id", "actual");
    let css = "@property --zzc { syntax: \"<length>\"; inherits: false; initial-value: 0px; }
        @property --zzic { syntax: \"<length>\"; inherits: false; initial-value: 0px; }
        #actual { font-size: 10px; --zzc: calc(1px * tan(atan2(1cap, 1px))); --zzic: calc(1px * tan(atan2(1ic, 1px))); }";
    let mut sys = StyleSystem::new();
    sys.compute_styles(&doc, &[CssParser::parse_stylesheet(css)]);
    assert!((tbl_f64(&sys, "--zzc") - 8.0).abs() < 1e-6);
    assert!((tbl_f64(&sys, "--zzic") - 10.0).abs() < 1e-6);
}

#[test]
fn k263_length_reg_em_referenced_parent_basis() {
    // G2 em 形：font-size var() 引用 → 父基 30px（final-font 巧合值改判定
    // 性直通）。
    let (mut doc, _html, _body, _div, p) = make_test_dom();
    doc.set_attribute(p, "id", "actual");
    let css = format!(
        "@property --zzl2 {{ syntax: \"<length>\"; inherits: false; initial-value: 0px; }}
        div {{ font-size: 30px; }}
        #actual {{ --zzl2: {MATH_LENGTH_EM}; font-size: var(--zzl2); }}",
        MATH_LENGTH_EM = "calc(1px * tan(atan2(1em, 1px)))"
    );
    let mut sys = StyleSystem::new();
    let styles = sys.compute_styles(&doc, &[CssParser::parse_stylesheet(&css)]);
    assert!((tbl_f64(&sys, "--zzl2") - 30.0).abs() < 1e-6);
    match &styles.get(&p).expect("p style").font_size {
        LengthValue::Px(v) => assert!((*v - 30.0).abs() < 1e-6, "font-size got {v}"),
        other => panic!("font-size {other:?}"),
    }
}

#[test]
fn k263_angle_percentage_reg_basis() {
    // <angle>/<percentage>：自身基 10deg/10%、font-* 槽引用形父基 30deg/30%。
    let (mut doc, _html, _body, _div, p) = make_test_dom();
    doc.set_attribute(p, "id", "actual");
    let css = "@property --zza { syntax: \"<angle>\"; inherits: false; initial-value: 0deg; }
        @property --zzp { syntax: \"<percentage>\"; inherits: false; initial-value: 0%; }
        @property --zza2 { syntax: \"<angle>\"; inherits: false; initial-value: 0deg; }
        @property --zzp2 { syntax: \"<percentage>\"; inherits: false; initial-value: 0%; }
        div { font-size: 30px; }
        #actual { font-size: 10px;
            --zza: calc(1deg * tan(atan2(1em, 1px))); --zzp: calc(1% * tan(atan2(1em, 1px)));
            --zza2: calc(1deg * tan(atan2(1em, 1px))); --zzp2: calc(1% * tan(atan2(1em, 1px)));
            font-style: oblique var(--zza2); font-stretch: var(--zzp2); }";
    let mut sys = StyleSystem::new();
    sys.compute_styles(&doc, &[CssParser::parse_stylesheet(css)]);
    assert!((tbl_f64(&sys, "--zza") - 10.0).abs() < 1e-6);
    assert!((tbl_f64(&sys, "--zzp") - 10.0).abs() < 1e-6);
    assert!((tbl_f64(&sys, "--zza2") - 30.0).abs() < 1e-6, "referenced parent basis");
    assert!((tbl_f64(&sys, "--zzp2") - 30.0).abs() < 1e-6);
}

#[test]
fn k263_settings_var_consumption() {
    // fvs var() 消费形：表 typed "30" → 代入 `"xhgt" 30` → plain 位解析。
    let (mut doc, _html, _body, _div, p) = make_test_dom();
    doc.set_attribute(p, "id", "actual");
    let css = format!(
        "@property --zzn {{ syntax: \"<number>\"; inherits: false; initial-value: 0; }}
        div {{ font-size: 30px; }}
        #actual {{ font-size: 10px; --zzn: {MATH_NUMBER}; font-variation-settings: \"xhgt\" var(--zzn); }}"
    );
    let mut sys = StyleSystem::new();
    let styles = sys.compute_styles(&doc, &[CssParser::parse_stylesheet(&css)]);
    let zero_css_parser::values::FontVariationSettingsValue::Settings(axes) =
        &styles.get(&p).expect("p style").font_variation_settings
    else {
        panic!("expected applied variation settings");
    };
    assert_eq!(axes.len(), 1);
    assert_eq!(axes[0].tag, *b"xhgt");
    assert!((axes[0].value - 30.0).abs() < 1e-3, "got {}", axes[0].value);
}

#[test]
fn k263_typed_literal_passthrough() {
    // S3：typed 字面直通幂等——注册 <length>/<number> 字面值读面恒等。
    let (mut doc, _html, _body, _div, p) = make_test_dom();
    doc.set_attribute(p, "id", "actual");
    let css = "@property --zzpx { syntax: \"<length>\"; inherits: false; initial-value: 0px; }
        @property --zzq { syntax: \"<number>\"; inherits: false; initial-value: 0; }
        #actual { font-size: 10px; --zzpx: 42px; --zzq: 42; }";
    let mut sys = StyleSystem::new();
    sys.compute_styles(&doc, &[CssParser::parse_stylesheet(css)]);
    assert_eq!(sys.custom_properties.get("--zzpx").map(String::as_str), Some("42px"));
    assert_eq!(sys.custom_properties.get("--zzq").map(String::as_str), Some("42"));
}

#[test]
fn k263_unit_cycles_plain_forms_k287_superseded() {
    // k287 裁定取代（旧契约「plain 形不入环臂保 raw」）：--u 2em 被
    // font-size var() 引用＝环成员 → 表值裁 initial 0px；--v 2lh 无槽引用
    // ＝非环域 → typed 声明元素绝对化（font-size 胜者 var(--u) var 形窄解
    // 基＝根 16 → 2×16×1.2＝38.4；环裁定后元素终 font 同 16 一致）。
    let (mut doc, _html, _body, _div, p) = make_test_dom();
    doc.set_attribute(p, "id", "actual");
    let css = "@property --u { syntax: \"<length>\"; inherits: false; initial-value: 0px; }
        @property --v { syntax: \"<length>\"; inherits: false; initial-value: 0px; }
        #actual { font-size: 10px; --u: 2em; --v: 2lh; font-size: var(--u); }";
    let mut sys = StyleSystem::new();
    sys.compute_styles(&doc, &[CssParser::parse_stylesheet(css)]);
    assert_eq!(sys.custom_properties.get("--u").map(String::as_str), Some("0px"));
    assert_eq!(sys.custom_properties.get("--v").map(String::as_str), Some("38.4px"));
}

#[test]
fn k263_font_size_em_unresolved_noref_keeps_raw() {
    // 既有 em 环守卫域保护：calc em 非引用形＋font-size 未解（var 形）→
    // 保 raw（typed px 会抹 font-size em 环信号）。
    let (mut doc, _html, _body, _div, p) = make_test_dom();
    doc.set_attribute(p, "id", "actual");
    let css = format!(
        "@property --u2 {{ syntax: \"<length>\"; inherits: false; initial-value: 0px; }}
        #actual {{ --other: 12px; font-size: var(--other); --u2: {MATH_LENGTH}; }}",
        MATH_LENGTH = "calc(1px * tan(atan2(1em, 1px)))"
    );
    let mut sys = StyleSystem::new();
    sys.compute_styles(&doc, &[CssParser::parse_stylesheet(&css)]);
    assert_eq!(
        sys.custom_properties.get("--u2").map(String::as_str),
        Some("calc(1px * tan(atan2(1em, 1px)))"),
        "unresolved font-size em non-referenced keeps raw"
    );
}
