//! k220 typed calc 刀钉测：atan2 同族型别条件豁免（§10.6）、同族维度除法
//! →<number>（css-values-5 typed arithmetic）、±0 tie 语义（§10.9 IEEE）、
//! round 裸单参 number 型（§10.8）、atan2 实参跨度 provenance 门、steps
//! <integer> 双路径（calc 数形取整／裸 token 严格）。WPT css-values 桶
//! acos-asin-atan-atan2-* / typed_arithmetic / signed-zero / round-function /
//! calc-rounds-to-integer 语料驱动。

use crate::values::TransformFunction;
use crate::values::{
    CalcMathType, TimingFunctionValue, calc_expr_has_length, calc_expr_math_type, eval_calc, parse_individual_rotate,
    parse_math_function, parse_timing_function,
};

#[test]
fn k220_atan2_same_family_exempt_from_has_length() {
    // §10.6 型表：atan2(Y, X) 同族维度实参合法，length 性不外泄角度结果树
    //（rotate 槽 `atan2(1px, -1px)`=135deg 驱动）；混型（number×length/number×%）
    // 型别表 Invalid，length 性照常外泄拒收（invalid 页 should-not-set 钉面）。
    assert!(matches!(
        parse_individual_rotate("atan2(1px, -1px)", None, None),
        Some(TransformFunction::RotateZ(a)) if (a - 135.0).abs() < 1e-9
    ));
    assert!(matches!(
        parse_individual_rotate("atan2(1px, 1px)", None, None),
        Some(TransformFunction::RotateZ(a)) if (a - 45.0).abs() < 1e-9
    ));
    assert!(parse_individual_rotate("atan2(2, 1px)", None, None).is_none());
    assert!(parse_individual_rotate("atan2(2, 1%)", None, None).is_none());
    let ok = parse_math_function("atan2(1px, -1px)").expect("同族 atan2 应解析");
    assert!(!calc_expr_has_length(&ok), "同族 atan2 不外泄 length 性");
    let mixed = parse_math_function("atan2(2, 1px)").expect("混型 atan2 仍解析为树");
    assert!(calc_expr_has_length(&mixed), "混型 atan2 length 性照常外泄");
    assert_eq!(calc_expr_math_type(&mixed), CalcMathType::Invalid);
}

#[test]
fn k220_atan2_angle_span_provenance_gate() {
    // atan2 实参跨度 provenance 门：一角一度（Number 化）混纯 number 实参
    // invalid（`atan2(30deg + 1.0471967rad, 0)` should-not-set 钉面）；trig
    // 掩码内角度叶不计跨度（`atan2(sin(45deg), 0)` 合法）。
    assert!(parse_individual_rotate("atan2(30deg + 1.0471967rad, 0)", None, None).is_none());
    assert!(parse_individual_rotate("atan2(sin(45deg), 0)", None, None).is_some());
}

#[test]
fn k220_same_family_dimension_division_is_number() {
    // css-values-5 typed arithmetic：同族维度相除 → <number>（比值基准消去
    //——`calc(10px / 1px)`=10、`calc(50% / 10%)`=5；typed_arithmetic.html 驱动）。
    let len = parse_math_function("calc(10px / 1px)").expect("px/px 应解析");
    assert_eq!(calc_expr_math_type(&len), CalcMathType::Number);
    assert_eq!(eval_calc(&len, None), Some(10.0));
    let pct = parse_math_function("calc(50% / 10%)").expect("%/% 应解析");
    // %/% 型别归 number（css-values-5）；上下文无关比值消解在引擎槽 eval
    // 路径（eval_number_ratio_pct_free），裸 eval_calc 无 ctx 返 None。
    assert_eq!(calc_expr_math_type(&pct), CalcMathType::Number);
    let ang = parse_math_function("calc(90deg / 1deg)").expect("deg/deg 应解析");
    assert_eq!(calc_expr_math_type(&ang), CalcMathType::Number);
}

#[test]
fn k220_signed_zero_tie_semantics() {
    // §10.9 IEEE：±0 tie——min 取 −0、max 取 +0；mod 零结果符号同 B。
    //（signed-zero.html 语料驱动。）
    let min = eval_calc(&parse_math_function("min(-0, 0)").expect("应解析"), None).expect("应求值");
    assert!(min == 0.0 && min.is_sign_negative(), "min(±0) 应取 −0，got {min:?}");
    let max = eval_calc(&parse_math_function("max(-0, 0)").expect("应解析"), None).expect("应求值");
    assert!(max == 0.0 && max.is_sign_positive(), "max(±0) 应取 +0，got {max:?}");
    let mod_neg = eval_calc(&parse_math_function("mod(5, -5)").expect("应解析"), None).expect("应求值");
    assert!(
        mod_neg == 0.0 && mod_neg.is_sign_negative(),
        "mod(5,-5) 零结果符号应同 B（−0）"
    );
    let mod_pos = eval_calc(&parse_math_function("mod(-5, 5)").expect("应解析"), None).expect("应求值");
    assert!(
        mod_pos == 0.0 && mod_pos.is_sign_positive(),
        "mod(-5,5) 零结果符号应同 B（+0）"
    );
}

#[test]
fn k220_round_bare_single_arg_number_only() {
    // §10.8 round()：裸单参仅 <number> 型合法（维度单参 invalid）；tie 半值
    // 向 +∞（round(1.5)=2）。
    let r = parse_math_function("round(1.5)").expect("number 单参应解析");
    assert_eq!(eval_calc(&r, None), Some(2.0));
    assert!(parse_math_function("round(1.5px)").is_none(), "维度单参 invalid");
    assert!(parse_math_function("round(50%)").is_none(), "percent 单参 invalid");
}

#[test]
fn k220_steps_integer_dual_path() {
    // steps(<integer>)：calc 数形受理并按最近整数取整；裸 token 维持
    // <integer> 文法严格形（分数/科学计数拒收——should-not-accept 钉面）。
    // https://drafts.csswg.org/css-values-4/#step-easing
    assert!(matches!(
        parse_timing_function("steps(calc(10.1))"),
        Some(TimingFunctionValue::Steps(10, None))
    ));
    assert!(matches!(
        parse_timing_function("steps(calc(1e1))"),
        Some(TimingFunctionValue::Steps(10, None))
    ));
    assert!(matches!(
        parse_timing_function("steps(10)"),
        Some(TimingFunctionValue::Steps(10, None))
    ));
    assert!(parse_timing_function("steps(10.1)").is_none());
    assert!(parse_timing_function("steps(1e1)").is_none());
    assert!(parse_timing_function("steps(1.1e1)").is_none());
}
