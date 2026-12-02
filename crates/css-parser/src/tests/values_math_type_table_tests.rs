//! CSS Values 4 §10.5 型别表 + §10.9 IEEE 语义 + §10.8 hypot 变参 + §10.11
//! scale 族折叠测试（WPT css-values signs-abs / hypot-pow-sqrt / serialize 桶
//! 驱动的 specified 层契约）。

use crate::values::parse_extended::{calc_expr_is_length_percentage, calc_expr_is_number, calc_expr_math_type};
use crate::values::serialize_math::{
    MathFoldKind, fold_decl_specified, fold_math_specified, fold_transform_math_specified,
};
use crate::values::{CalcMathType, eval_calc, parse_math_function};

#[test]
fn sign_result_is_number_for_any_argument_type() {
    // §10.5 型别表：sign(X) 结果恒 <number>，实参任意型别
    //（signs-abs-computed `sign(1px)` → 1 等 30 案驱动——number 槽位 scale/
    // z-index 合法）。
    for src in [
        "sign(1)",
        "sign(1px)",
        "sign(-1cm)",
        "sign(10%)",
        "sign(1em - 16px)",
        "sign(abs(1px))",
        "sign(hypot(3px, 4px))",
    ] {
        let expr = parse_math_function(src).unwrap_or_else(|| panic!("{src} 应解析"));
        assert!(
            calc_expr_is_number(&expr),
            "{src} 结果应为 <number>（§10.5 sign 恒 number）"
        );
    }
}

#[test]
fn abs_round_hypot_result_follows_argument_family() {
    // §10.5：abs(A)/round/mod/rem/hypot 结果随同族实参——长度族实参在
    // <length-percentage> 槽合法（signs-abs-computed `abs(10%)`/`abs(10px + 10%)`
    // 案驱动）；number 族实参在 number 槽合法。
    for src in [
        "abs(10px)",
        "abs(-10%)",
        "hypot(3px, 4px)",
        "round(10px, 5px)",
        "mod(10px, 3%)",
    ] {
        let expr = parse_math_function(src).unwrap_or_else(|| panic!("{src} 应解析"));
        assert!(
            calc_expr_is_length_percentage(&expr),
            "{src} 结果应为 <length-percentage>"
        );
        assert!(!calc_expr_is_number(&expr), "{src} 非 <number>");
    }
    for src in ["abs(1)", "hypot(3, 4)", "round(10, 5)", "rem(10, 3)"] {
        let expr = parse_math_function(src).unwrap_or_else(|| panic!("{src} 应解析"));
        assert!(calc_expr_is_number(&expr), "{src} 结果应为 <number>");
    }
    // 混族实参整式无效（§8.1）。
    for src in ["hypot(2px, 3)", "round(10px, 5)", "abs(1px + 1)"] {
        let expr = parse_math_function(src).unwrap_or_else(|| panic!("{src} 应解析"));
        assert!(
            calc_expr_math_type(&expr) == CalcMathType::Invalid,
            "{src} 混族应为 Invalid"
        );
    }
}

#[test]
fn dimension_arithmetic_number_times_length_is_length() {
    // §8.1 维度算术：number·length=length、length/number=length
    //（signs-abs-computed `calc((1em + 1px) * (sign(...) + 1))`、
    // calc-infinity-nan `calc(1em / sign(...))` 案驱动）；同族相加守恒；
    // number+length 混加无效。
    let cases = [
        ("calc(2 * 10px)", CalcMathType::LengthPercentage),
        ("calc(10px * 2)", CalcMathType::LengthPercentage),
        ("calc(10px / 2)", CalcMathType::LengthPercentage),
        ("calc(10px + 10%)", CalcMathType::LengthPercentage),
        ("calc(10px + 1)", CalcMathType::Invalid),
        ("calc(1 / 2)", CalcMathType::Number),
        ("calc(asin(0.5) * 1)", CalcMathType::Angle),
        ("calc(asin(0.5) + 30deg)", CalcMathType::Invalid),
    ];
    for (src, want) in cases {
        let expr = parse_math_function(src).unwrap_or_else(|| panic!("{src} 应解析"));
        assert_eq!(calc_expr_math_type(&expr), want, "{src}");
    }
}

#[test]
fn sqrt_exp_log_pow_args_must_be_number() {
    // §10.5：sqrt/exp/log/pow 实参仅 <number>（hypot-pow-sqrt-invalid
    // `pow(2px, 3px)` 案驱动）；sin/cos/tan 角度实参 parse 期弧度归一后同门。
    for src in ["sqrt(100px)", "exp(1px)", "log(1%)", "pow(2px, 3px)", "pow(1, 2px)"] {
        let expr = parse_math_function(src).unwrap_or_else(|| panic!("{src} 应解析"));
        assert_eq!(
            calc_expr_math_type(&expr),
            CalcMathType::Invalid,
            "{src} 非 number 实参无效"
        );
    }
}

#[test]
fn eval_sign_ieee_signed_zero_and_nan() {
    // §10.9：sign(NaN)=NaN；sign(-0)=-0（IEEE 符号位传零，非 -1）。
    let nan = eval_calc(&parse_math_function("sign(1 * NaN)").unwrap(), None).unwrap();
    assert!(nan.is_nan(), "sign(NaN) 应为 NaN");
    let neg_zero = eval_calc(&parse_math_function("sign(-0)").unwrap(), None).unwrap();
    assert_eq!(neg_zero, 0.0);
    assert!(neg_zero.is_sign_negative(), "sign(-0) 应为 -0");
    assert_eq!(eval_calc(&parse_math_function("sign(0)").unwrap(), None), Some(0.0));
    assert!(
        eval_calc(&parse_math_function("sign(0)").unwrap(), None)
            .unwrap()
            .is_sign_positive()
    );
    assert_eq!(eval_calc(&parse_math_function("sign(5)").unwrap(), None), Some(1.0));
    assert_eq!(eval_calc(&parse_math_function("sign(-5)").unwrap(), None), Some(-1.0));
    // 嵌套：sign(sign(-0)) = -0；1/sign(sign(-0)) = -∞；clamp → -1
    //（signs-abs-computed `clamp(-1, calc(1 / sign(sign(-0))), 1)` 驱动）。
    let div = eval_calc(&parse_math_function("calc(1 / sign(sign(-0)))").unwrap(), None).unwrap();
    assert!(
        div.is_infinite() && div.is_sign_negative(),
        "1 / -0 应为 -∞，实际 {div}"
    );
    let clamp = eval_calc(
        &parse_math_function("clamp(-1, calc(1 / sign(sign(-0))), 1)").unwrap(),
        None,
    );
    assert_eq!(clamp, Some(-1.0));
    let clamp_pos = eval_calc(
        &parse_math_function("clamp(-1, calc(1 / sign(sign(0))), 1)").unwrap(),
        None,
    );
    assert_eq!(clamp_pos, Some(1.0));
}

#[test]
fn eval_divide_by_zero_is_ieee_infinity() {
    // §10.6：除零 ±∞ 非无效值。
    let pos = eval_calc(&parse_math_function("calc(1 / 0)").unwrap(), None).unwrap();
    assert!(pos.is_infinite() && pos.is_sign_positive());
    let neg = eval_calc(&parse_math_function("calc(1 / -0)").unwrap(), None).unwrap();
    assert!(neg.is_infinite() && neg.is_sign_negative());
    assert!(
        eval_calc(&parse_math_function("calc(0 / 0)").unwrap(), None)
            .unwrap()
            .is_nan()
    );
    // 常规除法不受影响。
    assert_eq!(
        eval_calc(&parse_math_function("calc(10px / 4)").unwrap(), None),
        Some(2.5)
    );
}

#[test]
fn hypot_variadic_single_arg_folds_to_abs() {
    // §10.8：hypot(A) 单参形合法（≡ |A|）；≥3 参嵌套表示求值等价
    //（hypot-pow-sqrt-serialize `hypot(1)`、hypot-pow-sqrt-invalid
    // `hypot()` 拒绝驱动）。
    assert_eq!(eval_calc(&parse_math_function("hypot(3)").unwrap(), None), Some(3.0));
    assert_eq!(eval_calc(&parse_math_function("hypot(-3)").unwrap(), None), Some(3.0));
    // hypot(3, 4, 12) = 13（5-12-13 三角嵌套求值）。
    assert_eq!(
        eval_calc(&parse_math_function("hypot(3, 4, 12)").unwrap(), None),
        Some(13.0)
    );
    // 0 参仍拒绝；非 hypot 函数裸单参仍拒绝——round 例外：k220 §round-func
    // number 单参 B=1 缺省合法（round-function.html `round(1.5)` 驱动）。
    assert!(parse_math_function("hypot()").is_none());
    assert!(parse_math_function("pow(1)").is_none());
    assert!(parse_math_function("round(1)").is_some());
    // 型别表对嵌套 hypot 同口径。
    let expr = parse_math_function("hypot(1px, 2px, 3px)").unwrap();
    assert!(calc_expr_is_length_percentage(&expr));
}

#[test]
fn scale_family_fold_in_transform_wrapper() {
    // §10.11：transform scale 族 number 实参常量折叠（hypot-pow-sqrt-serialize
    // `scale(pow(1,1))` → `scale(calc(1))`、signs-abs-serialize `scale(abs(1))`
    // → `scale(calc(1))` 案驱动）。
    let cases = [
        ("scale(abs(1))", "scale(calc(1))"),
        ("scale(sign(.1))", "scale(calc(1))"),
        ("scale(pow(1,1))", "scale(calc(1))"),
        ("scale(hypot(1))", "scale(calc(1))"),
        ("scale(sqrt(1))", "scale(calc(1))"),
        ("scalex(abs(1))", "scalex(calc(1))"),
        ("scale(calc(sign(.1) + sign(.2)))", "scale(calc(2))"),
        ("scale(calc(sign(-1 * NaN)))", "scale(calc(NaN))"),
        ("scale(calc(abs(infinity)))", "scale(calc(infinity))"),
        ("scale(calc(sign(infinity)))", "scale(calc(1))"),
        ("scale3d(pow(1,1), 2, sqrt(4))", "scale3d(calc(1), 2, calc(2))"),
        // 非 math 实参原样（无折叠 → None 保留原文）。
    ];
    for (src, want) in cases {
        assert_eq!(
            fold_transform_math_specified(src).as_deref(),
            Some(want),
            "{src} 应折叠为 {want}"
        );
    }
    assert_eq!(fold_transform_math_specified("scale(2) translateX(10px)"), None);
    // 与 fold_decl_dispatch 合流：transform 声明值入口。
    assert_eq!(
        fold_decl_specified("transform", "scale(abs(1))").as_deref(),
        Some("scale(calc(1))")
    );
}

#[test]
fn fold_number_kind_sign_abs_length_free() {
    // fold_math_specified Number 位：sign/abs 纯 number 式折叠（§10.5 表放行
    // 后 `scale(abs(1))` 链路入口直折叠）。
    use MathFoldKind::Number;
    assert_eq!(fold_math_specified("sign(.1)", Number).as_deref(), Some("calc(1)"));
    assert_eq!(
        fold_math_specified("abs(1 + 2 + 3)", Number).as_deref(),
        Some("calc(6)")
    );
    assert_eq!(
        fold_math_specified("sign(1 * NaN)", Number).as_deref(),
        Some("calc(NaN)")
    );
    // 含长度叶：abs() 保维度（§10.5 表 abs(X)→X 的型）——length 叶仍在树
    // 上，<number> 位拒折；sign() 实参维度内消解不外泄（§10.5 表
    // sign(X)→<number>，dimension_suffix Sign 臂 None 同 progress 先例），
    // 常量形可折 `calc(1)`。
    assert_eq!(fold_math_specified("abs(1px)", Number), None);
    assert_eq!(fold_math_specified("sign(1px)", Number).as_deref(), Some("calc(1)"));
}

#[test]
fn pct_product_exponent_algebra_typed_arithmetic() {
    // css-values-5 typed arithmetic % 乘积指数代数（css-values-4 §10.9
    // percent-hint 模型；typed_arithmetic.html 五键钉面 + 槽族拒面保守形）。
    // 指数 1 归一 <length-percentage>（normalize_product 构造点单点）：
    // typed_arithmetic `calc(1% * 100% / 10%)`=10%（[11]，gCS 双侧自洽——
    // 参考侧 `line-height: 10%` 同折 Px(1px)）、`calc((10% * 1%) / 1px)`
    // margin-left（[13]）、`calc(10% * 10% / 1px * 1deg / 1deg)`（[15]）、
    // typed_arithmetic should-set `calc(1px * 10em / 0em)`、
    // getComputedStyle-calc-mixed-units-003 `calc(5px * 10lh / 1px)`、
    // register 门形 `calc(5px * 3px / 6px)`。
    // https://drafts.csswg.org/css-values-5/#typed-arithmetic
    for src in [
        "calc(1% * 100% / 10%)",
        "calc((10% * 1%) / 1px)",
        "calc(10% * 10% / 1px * 1deg / 1deg)",
        "calc(1px * 10em / 0em)",
        "calc(1px * 10em / -0em)",
        "calc(5px * 10lh / 1px)",
        "calc(5px * 3px / 6px)",
        "calc(100px * 1px / 1px / 1)",
    ] {
        let expr = parse_math_function(src).unwrap_or_else(|| panic!("{src} 应解析"));
        assert!(
            calc_expr_is_length_percentage(&expr),
            "{src} 应为 <length-percentage>（% 指数 1 归一）"
        );
    }
    // 指数 0 归一 <number>：typed_arithmetic `calc(10% * 10% / 1px * 10deg /
    // 1deg / 10px)`=1（[14]，line-height number 臂）。
    for src in [
        "calc(10% * 10% / 1px * 10deg / 1deg / 10px)",
        "calc(10% / 1px * 1px / 1%)",
    ] {
        let expr = parse_math_function(src).unwrap_or_else(|| panic!("{src} 应解析"));
        assert!(calc_expr_is_number(&expr), "{src} 应为 <number>（% 指数 0 归一）");
    }
    // 未归一指数保留积族（i32 指数直证）：typed_arithmetic invalid
    // `calc((1% * 1% * 1%) / 1px)`（[20]，槽族门拒面）、invalid 积
    // `calc(2px * 1px)`（calc-unit-analysis margin-left 钉）、倒数维
    // `calc(1px / (1% * 1%))`（指数 −1，非文法族）。
    for (src, exp) in [
        ("calc((1% * 1% * 1%) / 1px)", 2),
        ("calc(2px * 1px)", 2),
        ("calc(1px / (1% * 1%))", -1),
    ] {
        let expr = parse_math_function(src).unwrap_or_else(|| panic!("{src} 应解析"));
        assert_eq!(
            calc_expr_math_type(&expr),
            CalcMathType::LengthProduct(exp),
            "{src} 型别应为 LengthProduct({exp})"
        );
    }
    // 保守面零漂移：跨族积（Time 叶——共享入口拒 time 原子，经
    // parse_time_calc time 槽入口构造）维持 Invalid（'/' 逃生口径消费方
    // 不变）；积族与 LP 混和差无效。
    {
        let expr = crate::values::parse_time_calc("calc(1px * 1s / 1ms)")
            .unwrap_or_else(|| panic!("time 入口应解析 calc(1px * 1s / 1ms)"));
        assert!(
            calc_expr_math_type(&expr) == CalcMathType::Invalid,
            "LP×Time 跨族积应维持 Invalid"
        );
    }
    for src in ["calc(1% * 1% + 1px)", "calc(1% * 1% - 1%)"] {
        let expr = parse_math_function(src).unwrap_or_else(|| panic!("{src} 应解析"));
        assert!(
            calc_expr_math_type(&expr) == CalcMathType::Invalid,
            "{src} 应维持 Invalid（积族混和差）"
        );
    }
    // number 透传：乘除 number 不改指数（typed_arithmetic
    // `calc(1% * 1% * 3)` 同 `calc(1% * 1%)`）。
    for src in ["calc(1% * 1% * 3)", "calc(1% * 1% / 0.5)"] {
        let expr = parse_math_function(src).unwrap_or_else(|| panic!("{src} 应解析"));
        assert_eq!(
            calc_expr_math_type(&expr),
            CalcMathType::LengthProduct(2),
            "{src} number 因子透传不改指数"
        );
    }
    // progress() 文法位拒 % 乘积族实参（progress-invalid
    // `progress(10px * 10px, 10px * 10px, 10px * 10px)` should-not-set
    // 语料钉面——三实参同为 LengthProduct 判「一致」误放行，b0 判 Invalid
    // 整拒；k251 首轮电池 P2F=1 揭穿，progress 一致型别门补拒）。
    for src in [
        "progress(10px * 10px, 10px * 10px, 10px * 10px)",
        "progress(1% * 100%, 1% * 100%, 1% * 100%)",
    ] {
        assert!(parse_math_function(src).is_none(), "{src} progress 积族实参应整式无效");
    }
    // progress() 纯 <length-percentage> 实参不受扰（b0 既有放行面）。
    let expr = parse_math_function("progress(1%, 2%, 3%)").unwrap_or_else(|| panic!("progress(1%, 2%, 3%) 应解析"));
    assert!(calc_expr_is_number(&expr), "progress 纯 LP 实参结果恒 <number>");
}
