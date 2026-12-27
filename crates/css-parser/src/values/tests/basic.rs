// Auto-generated test file — split from values.rs
use super::super::*;
use crate::values::canonicalize_background_image_specified as canon;

#[test]
fn test_parse_timing_function_keywords() {
    assert_eq!(parse_timing_function("ease"), Some(TimingFunctionValue::Ease));
    assert_eq!(parse_timing_function("linear"), Some(TimingFunctionValue::Linear));
    assert_eq!(parse_timing_function("ease-in"), Some(TimingFunctionValue::EaseIn));
    assert_eq!(parse_timing_function("ease-out"), Some(TimingFunctionValue::EaseOut));
    assert_eq!(
        parse_timing_function("ease-in-out"),
        Some(TimingFunctionValue::EaseInOut)
    );
    assert_eq!(
        parse_timing_function("step-start"),
        Some(TimingFunctionValue::StepStart)
    );
    assert_eq!(parse_timing_function("step-end"), Some(TimingFunctionValue::StepEnd));
}

#[test]
fn test_parse_timing_function_cubic_bezier() {
    let result = parse_timing_function("cubic-bezier(0.25, 0.1, 0.25, 1.0)");
    assert_eq!(result, Some(TimingFunctionValue::CubicBezier(0.25, 0.1, 0.25, 1.0)));
}

#[test]
fn test_parse_timing_function_steps() {
    assert_eq!(
        parse_timing_function("steps(4)"),
        Some(TimingFunctionValue::Steps(4, None))
    );
    assert_eq!(
        parse_timing_function("steps(4, end)"),
        Some(TimingFunctionValue::Steps(4, Some(StepPosition::End)))
    );
    assert_eq!(
        parse_timing_function("steps(4, start)"),
        Some(TimingFunctionValue::Steps(4, Some(StepPosition::Start)))
    );
    assert_eq!(
        parse_timing_function("steps(2, jump-both)"),
        Some(TimingFunctionValue::Steps(2, Some(StepPosition::Both)))
    );
}

#[test]
fn test_parse_timing_function_invalid() {
    assert_eq!(parse_timing_function("invalid"), None);
}

// ── parse_time ──

#[test]
fn test_parse_time_seconds() {
    assert_eq!(parse_time("0.3s"), Some(0.3));
    assert_eq!(parse_time("1s"), Some(1.0));
    assert_eq!(parse_time("2.5s"), Some(2.5));
}

#[test]
fn test_parse_time_milliseconds() {
    assert_eq!(parse_time("200ms"), Some(0.2));
    assert_eq!(parse_time("1000ms"), Some(1.0));
    assert_eq!(parse_time("50ms"), Some(0.05));
}

#[test]
fn test_parse_time_invalid() {
    assert_eq!(parse_time("10"), None);
    assert_eq!(parse_time("abc"), None);
    assert_eq!(parse_time("infs"), None);
    assert_eq!(parse_time("NaNs"), None);
    assert_eq!(parse_time("infms"), None);
}

#[test]
fn test_parse_time_zero() {
    assert_eq!(parse_time("0s"), Some(0.0));
    assert_eq!(parse_time("0ms"), Some(0.0));
}

// ── parse_calc ──

#[test]
fn test_parse_calc_percentage_minus_px() {
    let expr = parse_calc("calc(100% - 20px)");
    let expr = expr.expect("should parse calc(100% - 20px)");
    match &expr {
        CalcExpr::BinaryOp(left, op, right) => {
            assert_eq!(**left, CalcExpr::Length(LengthValue::Percentage(100.0)));
            assert_eq!(*op, CalcOp::Subtract);
            assert_eq!(**right, CalcExpr::Length(LengthValue::Px(20.0)));
        }
        _ => panic!("expected BinaryOp, got {expr:?}"),
    }
}

#[test]
fn test_parse_calc_percentage_plus_px() {
    let expr = parse_calc("calc(50% + 10px)");
    let expr = expr.expect("should parse calc(50% + 10px)");
    match &expr {
        CalcExpr::BinaryOp(left, op, right) => {
            assert_eq!(**left, CalcExpr::Length(LengthValue::Percentage(50.0)));
            assert_eq!(*op, CalcOp::Add);
            assert_eq!(**right, CalcExpr::Length(LengthValue::Px(10.0)));
        }
        _ => panic!("expected BinaryOp, got {expr:?}"),
    }
}

#[test]
fn test_parse_calc_multiply() {
    let expr = parse_calc("calc(2 * 10px)");
    let expr = expr.expect("should parse calc(2 * 10px)");
    match &expr {
        CalcExpr::BinaryOp(left, op, right) => {
            assert_eq!(**left, CalcExpr::Number(2.0));
            assert_eq!(*op, CalcOp::Multiply);
            assert_eq!(**right, CalcExpr::Length(LengthValue::Px(10.0)));
        }
        _ => panic!("expected BinaryOp, got {expr:?}"),
    }
}

#[test]
fn test_parse_calc_divide() {
    let expr = parse_calc("calc(100px / 2)");
    let expr = expr.expect("should parse calc(100px / 2)");
    match &expr {
        CalcExpr::BinaryOp(left, op, right) => {
            assert_eq!(**left, CalcExpr::Length(LengthValue::Px(100.0)));
            assert_eq!(*op, CalcOp::Divide);
            assert_eq!(**right, CalcExpr::Number(2.0));
        }
        _ => panic!("expected BinaryOp, got {expr:?}"),
    }
}

#[test]
fn test_eval_calc_percentage_minus_px() {
    let expr = parse_calc("calc(100% - 20px)").unwrap();
    let result = eval_calc(&expr, Some(200.0));
    assert_eq!(result, Some(180.0));
}

#[test]
fn test_eval_calc_percentage_plus_px() {
    let expr = parse_calc("calc(50% + 10px)").unwrap();
    let result = eval_calc(&expr, Some(200.0));
    assert_eq!(result, Some(110.0));
}

#[test]
fn test_eval_calc_multiply() {
    let expr = parse_calc("calc(2 * 10px)").unwrap();
    let result = eval_calc(&expr, None);
    assert_eq!(result, Some(20.0));
}

#[test]
fn test_eval_calc_divide() {
    let expr = parse_calc("calc(100px / 2)").unwrap();
    let result = eval_calc(&expr, None);
    assert_eq!(result, Some(50.0));
}

#[test]
fn test_parse_calc_invalid() {
    assert_eq!(parse_calc("calc()"), None);
    assert_eq!(parse_calc("calc("), None);
    assert_eq!(parse_calc("not-a-calc"), None);
    assert_eq!(parse_calc(""), None);
}

#[test]
fn test_eval_calc_percentage_without_parent() {
    let expr = parse_calc("calc(50% + 10px)").unwrap();
    // 百分比没有 parent_length，应返回 None
    assert_eq!(eval_calc(&expr, None), None);
}

#[test]
/// R2279：CSS Values L4 单参数数学函数 abs/sign/sqrt/exp/log + 常量 pi/e/infinity/NaN 求值。
fn test_eval_calc_unary_math() {
    let eval = |s: &str| eval_calc(&parse_math_function(s).unwrap(), None);
    assert_eq!(eval("calc(abs(-5))"), Some(5.0));
    assert_eq!(eval("calc(abs(5))"), Some(5.0));
    assert_eq!(eval("calc(sign(-5))"), Some(-1.0));
    assert_eq!(eval("calc(sign(0))"), Some(0.0));
    assert_eq!(eval("calc(sign(42))"), Some(1.0));
    assert_eq!(eval("calc(sqrt(16))"), Some(4.0));
    assert_eq!(eval("calc(exp(0))"), Some(1.0));
    assert!((eval("calc(log(e))").unwrap() - 1.0).abs() < 1e-9, "log(e) = 1");
    // 常量（parse_atom 阶段归一为 Number）
    assert!((eval("calc(pi)").unwrap() - std::f64::consts::PI).abs() < 1e-9, "pi");
    assert!((eval("calc(e)").unwrap() - std::f64::consts::E).abs() < 1e-9, "e");
    assert_eq!(eval("calc(infinity)"), Some(f64::INFINITY));
    assert_eq!(eval("calc(-infinity)"), Some(f64::NEG_INFINITY), "-infinity");
    assert!(eval("calc(nan)").unwrap().is_nan(), "NaN");
    // 嵌套 + 组合
    assert_eq!(eval("calc(sqrt(9) + 1)"), Some(4.0));
    assert_eq!(eval("calc(abs(3 - 10))"), Some(7.0));
    // 无效：sqrt(负) → None（CSS IACVT 无效）；log(0) = -∞（k224 §10.9
    // 域门翻转——非有限合法，§10.10 口径）。
    assert_eq!(eval("calc(sqrt(-4))"), None, "sqrt(负) → None");
    assert_eq!(eval("calc(log(0))"), Some(f64::NEG_INFINITY), "log(0) → -∞");
}

#[test]
/// R2279：CSS Values L4 数学函数 AST 结构 + 未知函数 defer。
fn test_parse_calc_unary_math() {
    use crate::values::{CalcExpr, UnaryMathOp};
    assert!(matches!(
        parse_math_function("calc(sqrt(16))").unwrap(),
        CalcExpr::UnaryOp(UnaryMathOp::Sqrt, _)
    ));
    assert!(matches!(
        parse_math_function("calc(abs(-5))").unwrap(),
        CalcExpr::UnaryOp(UnaryMathOp::Abs, _)
    ));
    // 常量归一为 Number
    assert!(matches!(
        parse_math_function("calc(pi)").unwrap(),
        CalcExpr::Number(n) if (n - std::f64::consts::PI).abs() < 1e-9
    ));
    // 未知函数 → calc 解析失败 None。
    assert!(parse_math_function("calc(unknownmath(0))").is_none());
}

#[test]
/// R2280：CSS Values L4 双参数数学函数 pow/hypot/round/mod/rem 求值。
fn test_eval_calc_binary_math() {
    let eval = |s: &str| eval_calc(&parse_math_function(s).unwrap(), None);
    assert_eq!(eval("calc(pow(2, 3))"), Some(8.0));
    assert_eq!(eval("calc(pow(2, -1))"), Some(0.5));
    assert_eq!(eval("calc(hypot(3, 4))"), Some(5.0));
    // round：nearest 策略，半值远离零。
    assert_eq!(eval("calc(round(1.5, 1))"), Some(2.0));
    assert_eq!(eval("calc(round(2.5, 1))"), Some(3.0), "2.5 半值远离零 → 3");
    assert_eq!(eval("calc(round(7, 5))"), Some(5.0), "7 → 最近 5 的倍数");
    assert_eq!(eval("calc(round(8, 5))"), Some(10.0), "8 → 最近 10 的倍数");
    // round：B=0 → NaN（css-values-4 §round-func；WPT round-function
    // round(5, 0) ≡ calc(NaN)——旧码 `round(x, 0) = x` 特判已撤，g6b 定谳）。
    assert!(
        eval("calc(round(1.4, 0))").map(|v| v.is_nan()).unwrap_or(false),
        "round(x, 0) = NaN"
    );
    // mod：floor 除法，结果符号同 b。
    assert_eq!(eval("calc(mod(-1, 3))"), Some(2.0), "mod(-1,3)=2（符号同 3）");
    assert_eq!(eval("calc(mod(4, 3))"), Some(1.0));
    assert_eq!(eval("calc(mod(1, -3))"), Some(-2.0), "mod(1,-3)=-2（符号同 -3）");
    // rem：trunc 除法，结果符号同 a。
    assert_eq!(eval("calc(rem(-1, 3))"), Some(-1.0), "rem(-1,3)=-1（符号同 -1）");
    assert_eq!(eval("calc(rem(4, 3))"), Some(1.0));
    assert_eq!(eval("calc(rem(1, -3))"), Some(1.0), "rem(1,-3)=1（符号同 1）");
    // 无效：pow 产生 NaN（负底非整指数）→ None；mod/rem 除零 → NaN（§10.5
    // "If B is 0, the result is NaN."——WPT round-mod-rem-computed
    // mod(4, 0)/rem(4, 0) ≡ calc(NaN) 等价类驱动）。
    assert_eq!(eval("calc(pow(-2, 0.5))"), None, "pow(-2,0.5)=NaN → None");
    assert!(
        eval("calc(mod(1, 0))").map(|v| v.is_nan()).unwrap_or(false),
        "mod(x,0) → NaN"
    );
    assert!(
        eval("calc(rem(1, 0))").map(|v| v.is_nan()).unwrap_or(false),
        "rem(x,0) → NaN"
    );
    // 嵌套：pow(round(2.4,1)=2, 3) = 8。
    assert_eq!(eval("calc(pow(round(2.4, 1), 3))"), Some(8.0));
}

#[test]
/// R2280：CSS Values L4 双参数数学函数 AST 结构 + 参数数校验。
fn test_parse_calc_binary_math() {
    use crate::values::{BinaryMathOp, CalcExpr};
    assert!(matches!(
        parse_math_function("calc(pow(2, 3))").unwrap(),
        CalcExpr::BinaryMathOp(BinaryMathOp::Pow, _, _)
    ));
    assert!(matches!(
        parse_math_function("calc(mod(4, 3))").unwrap(),
        CalcExpr::BinaryMathOp(BinaryMathOp::Mod, _, _)
    ));
    // 参数数 ≠ 2 → None（hypot 例外：§10.8 变参 1+，≥3 参嵌套求值）。
    assert!(parse_math_function("calc(pow(2))").is_none());
    let hypot3 = parse_math_function("calc(hypot(1, 2, 3))").expect("hypot 变参应解析");
    let v = eval_calc(&hypot3, None).unwrap();
    assert!((v - 14_f64.sqrt()).abs() < 1e-9, "hypot(1,2,3) = √14，实际 {v}");
}

#[test]
/// R2281：CSS Values L4 三角函数 sin/cos/tan/asin/acos/atan/atan2 + <angle> 单位解析。
fn test_eval_calc_trig() {
    let eval = |s: &str| eval_calc(&parse_math_function(s).unwrap(), None);
    let approx = |a: Option<f64>, b: f64, tol: f64| (a.unwrap() - b).abs() < tol;
    // 裸数字 = 弧度。
    assert!(approx(eval("calc(sin(0))"), 0.0, 1e-9));
    assert!(approx(eval("calc(sin(1.5707963267948966))"), 1.0, 1e-9), "sin(π/2)=1");
    assert!(approx(eval("calc(cos(0))"), 1.0, 1e-9));
    assert!(approx(eval("calc(tan(0.7853981633974483))"), 1.0, 1e-9), "tan(π/4)=1");
    // <angle> 单位 → 弧度（parse_angle_to_radians）。
    assert!(approx(eval("calc(sin(90deg))"), 1.0, 1e-9), "sin(90°)=1");
    assert!(approx(eval("calc(cos(180deg))"), -1.0, 1e-9), "cos(180°)=-1");
    assert!(approx(eval("calc(sin(0.5turn))"), 0.0, 1e-9), "sin(π)=0");
    assert!(approx(eval("calc(sin(100grad))"), 1.0, 1e-9), "sin(100grad)=sin(π/2)=1");
    assert!(
        approx(eval("calc(sin(1.5707963267948966rad))"), 1.0, 1e-9),
        "sin(π/2 rad)=1"
    );
    // 反三角（返回弧度）。
    assert!(
        approx(eval("calc(asin(1))"), std::f64::consts::PI / 2.0, 1e-9),
        "asin(1)=π/2"
    );
    assert!(approx(eval("calc(acos(1))"), 0.0, 1e-9), "acos(1)=0");
    assert!(
        approx(eval("calc(atan(1))"), std::f64::consts::PI / 4.0, 1e-9),
        "atan(1)=π/4"
    );
    assert!(
        approx(eval("calc(atan2(1, 1))"), std::f64::consts::PI / 4.0, 1e-9),
        "atan2(1,1)=π/4"
    );
    // 域外：asin/acos 对 |v|>1 产生 NaN → 合法（CSS Values 4 §10.10：NaN 非
    // invalid，serialize `calc(NaN)`——WPT acos serialize 页驱动；原 None 口径
    // 随 §10.10 对齐作废）。
    assert!(eval("calc(asin(2))").unwrap().is_nan(), "asin(2) → NaN");
    assert!(eval("calc(acos(-2))").unwrap().is_nan(), "acos(-2) → NaN");
    // pi 常量 + trig 组合：sin(pi / 2) = 1。
    assert!(approx(eval("calc(sin(pi / 2))"), 1.0, 1e-9), "sin(pi/2)=1");
}

#[test]
fn test_parse_angle_to_radians_rejects_non_finite_values() {
    assert!(parse_angle_to_radians("1e999deg").is_none());
    assert!(parse_angle_to_radians("-1e999rad").is_none());
    assert!(parse_angle_to_radians("NaNturn").is_none());
    assert!(parse_angle_to_radians("1.7976931348623157e308turn").is_none());
}

// ── parse_calc 嵌套与优先级 ──

#[test]
/// 测试 calc() 基本嵌套：calc(calc(100% - 20px) / 2)
fn test_calc_nested_basic() {
    let expr = parse_calc("calc(calc(100% - 20px) / 2)");
    let expr = expr.expect("should parse nested calc");
    // 整体结构：外层除法，左操作数为内层减法
    match &expr {
        CalcExpr::BinaryOp(left, op, right) => {
            assert_eq!(*op, CalcOp::Divide);
            assert_eq!(**right, CalcExpr::Number(2.0));
            // 内层 calc(100% - 20px)
            match left.as_ref() {
                CalcExpr::BinaryOp(inner_left, inner_op, inner_right) => {
                    assert_eq!(**inner_left, CalcExpr::Length(LengthValue::Percentage(100.0)));
                    assert_eq!(*inner_op, CalcOp::Subtract);
                    assert_eq!(**inner_right, CalcExpr::Length(LengthValue::Px(20.0)));
                }
                _ => panic!("expected inner BinaryOp, got {left:?}"),
            }
        }
        _ => panic!("expected outer BinaryOp, got {expr:?}"),
    }

    // 求值验证：parent_length=200, 100%-20px=180, 180/2=90
    let result = eval_calc(&expr, Some(200.0));
    assert_eq!(result, Some(90.0));
}

#[test]
/// 测试 calc() 双重嵌套：calc(calc(10px + 5px) * calc(2))
fn test_calc_double_nesting() {
    let expr = parse_calc("calc(calc(10px + 5px) * calc(2))");
    let expr = expr.expect("should parse double nested calc");
    // 外层乘法
    match &expr {
        CalcExpr::BinaryOp(left, op, right) => {
            assert_eq!(*op, CalcOp::Multiply);
            // 左侧 calc(10px + 5px)
            match left.as_ref() {
                CalcExpr::BinaryOp(il, io, ir) => {
                    assert_eq!(**il, CalcExpr::Length(LengthValue::Px(10.0)));
                    assert_eq!(*io, CalcOp::Add);
                    assert_eq!(**ir, CalcExpr::Length(LengthValue::Px(5.0)));
                }
                _ => panic!("expected left inner BinaryOp, got {left:?}"),
            }
            // 右侧 calc(2)
            match right.as_ref() {
                CalcExpr::Number(n) => assert_eq!(*n, 2.0),
                _ => panic!("expected right Number, got {right:?}"),
            }
        }
        _ => panic!("expected outer BinaryOp, got {expr:?}"),
    }

    // 求值：(10+5)*2=30
    let result = eval_calc(&expr, None);
    assert_eq!(result, Some(30.0));
}

#[test]
/// 测试 calc() 混合运算（运算符优先级与从左到右）：
/// calc(100% - 10px + 5px) 应按从左到右顺序求值
fn test_calc_mixed_operations() {
    let expr = parse_calc("calc(100% - 10px + 5px)");
    let expr = expr.expect("should parse mixed operations");
    // + 和 - 同优先级，从左到右：(100% - 10px) + 5px
    match &expr {
        CalcExpr::BinaryOp(left, op, right) => {
            assert_eq!(*op, CalcOp::Add);
            assert_eq!(**right, CalcExpr::Length(LengthValue::Px(5.0)));
            match left.as_ref() {
                CalcExpr::BinaryOp(ll, lo, lr) => {
                    assert_eq!(**ll, CalcExpr::Length(LengthValue::Percentage(100.0)));
                    assert_eq!(*lo, CalcOp::Subtract);
                    assert_eq!(**lr, CalcExpr::Length(LengthValue::Px(10.0)));
                }
                _ => panic!("expected left BinaryOp, got {left:?}"),
            }
        }
        _ => panic!("expected BinaryOp, got {expr:?}"),
    }

    // 求值：parent_length=200, (200-10)+5=195
    let result = eval_calc(&expr, Some(200.0));
    assert_eq!(result, Some(195.0));
}

// ── min() / max() / clamp() 解析与求值 ──

/// 测试 min() 基本解析。
#[test]
fn test_parse_min_basic() {
    let expr = parse_min("min(100px, 50%)").unwrap();
    match &expr {
        CalcExpr::Min(args) => assert_eq!(args.len(), 2),
        _ => panic!("expected Min, got {expr:?}"),
    }
}

/// 测试 min() 多参数。
#[test]
fn test_parse_min_three_args() {
    let expr = parse_min("min(100px, 50%, 200px)").unwrap();
    match &expr {
        CalcExpr::Min(args) => assert_eq!(args.len(), 3),
        _ => panic!("expected Min, got {expr:?}"),
    }
}

/// 测试 min() 求值：取最小值。
#[test]
fn test_eval_min_basic() {
    let expr = parse_min("min(100px, 50%)").unwrap();
    // parent_length=300, 50%=150, min(100,150)=100
    let result = eval_calc(&expr, Some(300.0));
    assert_eq!(result, Some(100.0));
}

/// 测试 min() 求值：百分比更小。
#[test]
fn test_eval_min_percentage_smaller() {
    let expr = parse_min("min(200px, 25%)").unwrap();
    // parent_length=400, 25%=100, min(200,100)=100
    let result = eval_calc(&expr, Some(400.0));
    assert_eq!(result, Some(100.0));
}

/// 测试 min() 包含 calc() 嵌套。
#[test]
fn test_parse_min_with_calc() {
    let expr = parse_min("min(calc(100% - 20px), 300px)").unwrap();
    // parent_length=400, 100%-20px=380, min(380,300)=300
    let result = eval_calc(&expr, Some(400.0));
    assert_eq!(result, Some(300.0));
}

/// 测试 max() 基本解析。
#[test]
fn test_parse_max_basic() {
    let expr = parse_max("max(100px, 50%)").unwrap();
    match &expr {
        CalcExpr::Max(args) => assert_eq!(args.len(), 2),
        _ => panic!("expected Max, got {expr:?}"),
    }
}

/// 测试 max() 求值：取最大值。
#[test]
fn test_eval_max_basic() {
    let expr = parse_max("max(100px, 50%)").unwrap();
    // parent_length=300, 50%=150, max(100,150)=150
    let result = eval_calc(&expr, Some(300.0));
    assert_eq!(result, Some(150.0));
}

/// 测试 max() 三参数求值。
#[test]
fn test_eval_max_three_args() {
    let expr = parse_max("max(10px, 20px, 15px)").unwrap();
    let result = eval_calc(&expr, None);
    assert_eq!(result, Some(20.0));
}

/// 测试 clamp() 基本解析。
#[test]
fn test_parse_clamp_basic() {
    let expr = parse_clamp("clamp(100px, 50%, 300px)").unwrap();
    match &expr {
        CalcExpr::Clamp { min, val, max } => {
            assert_eq!(**min, CalcExpr::Length(LengthValue::Px(100.0)));
            assert_eq!(**val, CalcExpr::Length(LengthValue::Percentage(50.0)));
            assert_eq!(**max, CalcExpr::Length(LengthValue::Px(300.0)));
        }
        _ => panic!("expected Clamp, got {expr:?}"),
    }
}

/// 测试 clamp() 求值：val 在范围内。
#[test]
fn test_eval_clamp_in_range() {
    let expr = parse_clamp("clamp(100px, 50%, 300px)").unwrap();
    // parent_length=400, 50%=200, clamp(100,200,300)=200
    let result = eval_calc(&expr, Some(400.0));
    assert_eq!(result, Some(200.0));
}

/// 测试 clamp() 求值：val 小于 min，结果为 min。
#[test]
fn test_eval_clamp_below_min() {
    let expr = parse_clamp("clamp(100px, 10%, 300px)").unwrap();
    // parent_length=400, 10%=40, clamp(100,40,300)=100
    let result = eval_calc(&expr, Some(400.0));
    assert_eq!(result, Some(100.0));
}

/// 测试 clamp() 求值：val 大于 max，结果为 max。
#[test]
fn test_eval_clamp_above_max() {
    let expr = parse_clamp("clamp(100px, 80%, 300px)").unwrap();
    // parent_length=400, 80%=320, clamp(100,320,300)=300
    let result = eval_calc(&expr, Some(400.0));
    assert_eq!(result, Some(300.0));
}

/// 测试 parse_math_function 分发。
#[test]
fn test_parse_math_function_dispatch() {
    assert!(parse_math_function("calc(100px + 10px)").is_some());
    assert!(parse_math_function("min(100px, 50%)").is_some());
    assert!(parse_math_function("max(100px, 50%)").is_some());
    assert!(parse_math_function("clamp(100px, 50%, 300px)").is_some());
    assert!(parse_math_function("invalid(100px)").is_none());
}

/// 测试 min()/max()/clamp() 无效输入。
#[test]
fn test_parse_min_max_clamp_invalid() {
    assert_eq!(parse_min(""), None);
    assert_eq!(parse_min("min()"), None);
    assert_eq!(parse_min("min("), None);
    assert_eq!(parse_max(""), None);
    assert_eq!(parse_max("max()"), None);
    assert_eq!(parse_clamp(""), None);
    assert_eq!(parse_clamp("clamp()"), None);
    assert_eq!(parse_clamp("clamp(100px, 50%)"), None); // 缺少第三个参数
}

/// 测试 min()/max() 嵌套使用。
#[test]
fn test_parse_min_nested_max() {
    let expr = parse_min("min(max(100px, 50%), 300px)").unwrap();
    // parent_length=200, max(100,100)=100, min(100,300)=100
    let result = eval_calc(&expr, Some(200.0));
    assert_eq!(result, Some(100.0));
}

/// 测试 clamp() 内部使用 calc()。
#[test]
fn test_parse_clamp_with_calc() {
    let expr = parse_clamp("clamp(50px, calc(100% - 20px), 500px)").unwrap();
    // parent_length=400, 100%-20px=380, clamp(50,380,500)=380
    let result = eval_calc(&expr, Some(400.0));
    assert_eq!(result, Some(380.0));
}

// ── float/clear 解析测试 ──

#[test]
fn test_parse_float_values() {
    assert_eq!(parse_float("left"), Some(FloatValue::Left));
    assert_eq!(parse_float("right"), Some(FloatValue::Right));
    assert_eq!(parse_float("none"), Some(FloatValue::None));
    assert_eq!(parse_float("inline-start"), Some(FloatValue::InlineStart));
    assert_eq!(parse_float("inline-end"), Some(FloatValue::InlineEnd));
    assert_eq!(parse_float("center"), None);
    assert_eq!(parse_float(""), None);
}

#[test]
fn test_parse_clear_values() {
    assert_eq!(parse_clear("left"), Some(ClearValue::Left));
    assert_eq!(parse_clear("right"), Some(ClearValue::Right));
    assert_eq!(parse_clear("both"), Some(ClearValue::Both));
    assert_eq!(parse_clear("none"), Some(ClearValue::None));
    assert_eq!(parse_clear("inline-start"), Some(ClearValue::InlineStart));
    assert_eq!(parse_clear("inline-end"), Some(ClearValue::InlineEnd));
    assert_eq!(parse_clear("all"), None);
}

#[test]
fn test_parse_float_case_insensitive() {
    // CSS 关键字不区分大小写
    assert_eq!(parse_float("LEFT"), Some(FloatValue::Left));
    assert_eq!(parse_float(" Left "), Some(FloatValue::Left));
    assert_eq!(parse_float("None"), Some(FloatValue::None));
}

#[test]
fn test_parse_clear_whitespace() {
    assert_eq!(parse_clear("  both  "), Some(ClearValue::Both));
}

// ── list-style 解析测试 ──

#[test]
fn test_parse_list_style_type_values() {
    assert_eq!(parse_list_style_type("disc"), Some(ListStyleTypeValue::Disc));
    assert_eq!(parse_list_style_type("circle"), Some(ListStyleTypeValue::Circle));
    assert_eq!(parse_list_style_type("square"), Some(ListStyleTypeValue::Square));
    assert_eq!(parse_list_style_type("decimal"), Some(ListStyleTypeValue::Decimal));
    assert_eq!(
        parse_list_style_type("decimal-leading-zero"),
        Some(ListStyleTypeValue::DecimalLeadingZero)
    );
    assert_eq!(
        parse_list_style_type("lower-roman"),
        Some(ListStyleTypeValue::LowerRoman)
    );
    assert_eq!(
        parse_list_style_type("upper-roman"),
        Some(ListStyleTypeValue::UpperRoman)
    );
    assert_eq!(
        parse_list_style_type("lower-alpha"),
        Some(ListStyleTypeValue::LowerAlpha)
    );
    assert_eq!(
        parse_list_style_type("lower-latin"),
        Some(ListStyleTypeValue::LowerAlpha)
    );
    assert_eq!(
        parse_list_style_type("upper-alpha"),
        Some(ListStyleTypeValue::UpperAlpha)
    );
    assert_eq!(
        parse_list_style_type("disclosure-open"),
        Some(ListStyleTypeValue::DisclosureOpen)
    );
    assert_eq!(
        parse_list_style_type("disclosure-closed"),
        Some(ListStyleTypeValue::DisclosureClosed)
    );
    assert_eq!(parse_list_style_type("none"), Some(ListStyleTypeValue::None));
    // R2392：合法 custom-ident 名 → Custom（render 走 decimal fallback）。
    assert_eq!(
        parse_list_style_type("invalid"),
        Some(ListStyleTypeValue::Custom("invalid".to_string()))
    );
}

#[test]
fn test_parse_list_style_type_case_insensitive() {
    assert_eq!(parse_list_style_type("DISC"), Some(ListStyleTypeValue::Disc));
    assert_eq!(parse_list_style_type("Decimal"), Some(ListStyleTypeValue::Decimal));
}

#[test]
fn test_parse_list_style_position_values() {
    assert_eq!(
        parse_list_style_position("outside"),
        Some(ListStylePositionValue::Outside)
    );
    assert_eq!(
        parse_list_style_position("inside"),
        Some(ListStylePositionValue::Inside)
    );
    assert_eq!(parse_list_style_position("center"), None);
}

// ── parse_grid_area 测试 ──

#[test]
/// 测试 grid-area 单个命名区域
fn test_parse_grid_area_named_area() {
    let result = parse_grid_area("header").unwrap();
    assert_eq!(
        result,
        (
            "header".to_string(),
            "header".to_string(),
            "header".to_string(),
            "header".to_string()
        )
    );
}

#[test]
/// 测试 grid-area auto
fn test_parse_grid_area_auto() {
    let result = parse_grid_area("auto").unwrap();
    assert_eq!(
        result,
        (
            "auto".to_string(),
            "auto".to_string(),
            "auto".to_string(),
            "auto".to_string()
        )
    );
}

#[test]
/// 测试 grid-area 四值斜杠分隔
fn test_parse_grid_area_four_values() {
    let result = parse_grid_area("1 / 2 / 3 / 4").unwrap();
    assert_eq!(
        result,
        ("1".to_string(), "2".to_string(), "3".to_string(), "4".to_string())
    );
}

#[test]
/// 测试 grid-area 两值斜杠分隔（row-start / col-start）
fn test_parse_grid_area_two_values() {
    let result = parse_grid_area("1 / 3").unwrap();
    assert_eq!(
        result,
        ("1".to_string(), "auto".to_string(), "3".to_string(), "auto".to_string())
    );
}

#[test]
/// 测试 grid-area 三值斜杠分隔
fn test_parse_grid_area_three_values() {
    let result = parse_grid_area("1 / 2 / 3").unwrap();
    assert_eq!(
        result,
        ("1".to_string(), "2".to_string(), "3".to_string(), "auto".to_string())
    );
}

#[test]
/// 测试 grid-area 包含 span 关键字
fn test_parse_grid_area_span() {
    let result = parse_grid_area("span 2 / span 3 / span 1 / span 4").unwrap();
    assert_eq!(
        result,
        (
            "span 2".to_string(),
            "span 3".to_string(),
            "span 1".to_string(),
            "span 4".to_string()
        )
    );
}

#[test]
/// 测试 grid-area 带空白
fn test_parse_grid_area_whitespace() {
    let result = parse_grid_area("  header  ").unwrap();
    assert_eq!(
        result,
        (
            "header".to_string(),
            "header".to_string(),
            "header".to_string(),
            "header".to_string()
        )
    );

    let result = parse_grid_area("  1  /  2  /  3  /  4  ").unwrap();
    assert_eq!(
        result,
        ("1".to_string(), "2".to_string(), "3".to_string(), "4".to_string())
    );
}

#[test]
/// 测试 grid-area 无效输入
fn test_parse_grid_area_invalid() {
    assert_eq!(parse_grid_area(""), None);
    assert_eq!(parse_grid_area("   "), None);
}

// ── parse_word_break 测试 ──

#[test]
fn test_parse_word_break_normal() {
    assert_eq!(parse_word_break("normal"), Some(WordBreakValue::Normal));
}

#[test]
fn test_parse_word_break_break_all() {
    assert_eq!(parse_word_break("break-all"), Some(WordBreakValue::BreakAll));
}

#[test]
fn test_parse_word_break_keep_all() {
    assert_eq!(parse_word_break("keep-all"), Some(WordBreakValue::KeepAll));
}

#[test]
fn test_parse_word_break_invalid() {
    assert_eq!(parse_word_break("invalid"), None);
}

// ═══════════════════════════════════════════════════════════════════
// 3D Transform 函数解析测试
// ═══════════════════════════════════════════════════════════════════

#[test]
/// 测试 rotateX(45deg) 解析
fn test_parse_rotate_x() {
    let result = parse_transform("rotateX(45deg)").unwrap();
    match result {
        TransformValue::List(fns) => {
            assert_eq!(fns.len(), 1);
            assert_eq!(fns[0], TransformFunction::RotateX(45.0));
        }
        _ => panic!("expected TransformValue::List, got {result:?}"),
    }
}

#[test]
/// 测试 rotateY(-90deg) 使用 rad 单位
fn test_parse_rotate_y() {
    // -π/2 rad ≈ -90°
    let result = parse_transform("rotateY(-1.5708rad)").unwrap();
    match result {
        TransformValue::List(fns) => {
            assert_eq!(fns.len(), 1);
            let angle = match &fns[0] {
                TransformFunction::RotateY(a) => *a,
                other => panic!("expected RotateY, got {other:?}"),
            };
            assert!((angle - (-90.0)).abs() < 1.0, "angle should be near -90, got {angle}");
        }
        _ => panic!("expected TransformValue::List, got {result:?}"),
    }
}

#[test]
/// 测试 rotateZ(0.5turn) 解析（0.5 圈 = 180°）
fn test_parse_rotate_z() {
    let result = parse_transform("rotateZ(0.5turn)").unwrap();
    match result {
        TransformValue::List(fns) => {
            assert_eq!(fns.len(), 1);
            assert_eq!(fns[0], TransformFunction::RotateZ(180.0));
        }
        _ => panic!("expected TransformValue::List, got {result:?}"),
    }
}

#[test]
/// 测试 translate3d(10px, 20px, 30px) 解析
fn test_parse_translate_3d() {
    let result = parse_transform("translate3d(10px, 20px, 30px)").unwrap();
    match result {
        TransformValue::List(fns) => {
            assert_eq!(fns.len(), 1);
            assert_eq!(fns[0], TransformFunction::Translate3d(10.0, 20.0, 30.0));
        }
        _ => panic!("expected TransformValue::List, got {result:?}"),
    }
}

#[test]
/// 测试 scale3d(1, 2, 3) 解析
fn test_parse_scale_3d() {
    let result = parse_transform("scale3d(1, 2, 3)").unwrap();
    match result {
        TransformValue::List(fns) => {
            assert_eq!(fns.len(), 1);
            assert_eq!(fns[0], TransformFunction::Scale3d(1.0, 2.0, 3.0));
        }
        _ => panic!("expected TransformValue::List, got {result:?}"),
    }
}

#[test]
/// 测试 rotate3d(1, 0, 0, 45deg) 解析
fn test_parse_rotate_3d() {
    let result = parse_transform("rotate3d(1, 0, 0, 45deg)").unwrap();
    match result {
        TransformValue::List(fns) => {
            assert_eq!(fns.len(), 1);
            assert_eq!(fns[0], TransformFunction::Rotate3d(1.0, 0.0, 0.0, 45.0));
        }
        _ => panic!("expected TransformValue::List, got {result:?}"),
    }
}

#[test]
/// 测试 perspective(500px) 解析
fn test_parse_perspective_func() {
    let result = parse_transform("perspective(500px)").unwrap();
    match result {
        TransformValue::List(fns) => {
            assert_eq!(fns.len(), 1);
            assert_eq!(fns[0], TransformFunction::Perspective(500.0));
        }
        _ => panic!("expected TransformValue::List, got {result:?}"),
    }

    // R5175（csswg-drafts#6320）：perspective(0) 合法（clamp 在绘制侧）
    assert!(parse_transform("perspective(0)").is_some());
    // perspective(-100) 应返回 None（<length [0,∞)>，负值语法无效）
    assert!(parse_transform("perspective(-100)").is_none());
}

#[test]
/// 测试 matrix(1, 0, 0, 1, 10, 20) 解析
fn test_parse_matrix() {
    let result = parse_transform("matrix(1, 0, 0, 1, 10, 20)").unwrap();
    match result {
        TransformValue::List(fns) => {
            assert_eq!(fns.len(), 1);
            assert_eq!(fns[0], TransformFunction::Matrix(1.0, 0.0, 0.0, 1.0, 10.0, 20.0));
        }
        _ => panic!("expected TransformValue::List, got {result:?}"),
    }

    // matrix 需要 6 个参数
    assert!(parse_transform("matrix(1, 0, 0)").is_none());
}

#[test]
/// 测试组合 3D 变换：translate3d(10px, 0, 0) rotateY(45deg)
fn test_parse_combined_3d_transforms() {
    let result = parse_transform("translate3d(10px, 0, 0) rotateY(45deg)").unwrap();
    match result {
        TransformValue::List(fns) => {
            assert_eq!(fns.len(), 2);
            assert_eq!(fns[0], TransformFunction::Translate3d(10.0, 0.0, 0.0));
            assert_eq!(fns[1], TransformFunction::RotateY(45.0));
        }
        _ => panic!("expected TransformValue::List, got {result:?}"),
    }
}

#[test]
/// 测试 transform: none 返回 None 变体
fn test_parse_transform_none() {
    let result = parse_transform("none").unwrap();
    assert_eq!(result, TransformValue::None);
}

#[test]
/// 测试 transform 无效输入
fn test_parse_transform_invalid() {
    assert!(parse_transform("").is_none());
    assert!(parse_transform("unknown(10px)").is_none());
}

// ═══════════════════════════════════════════════════════════════════
// Counter / Content / Quotes 解析测试
// ═══════════════════════════════════════════════════════════════════

#[test]
fn test_parse_counter_action_name_only() {
    let result = parse_counter_action("section").unwrap();
    assert_eq!(result.name, "section");
    assert_eq!(result.value, None);
}

#[test]
fn test_parse_counter_action_with_value() {
    let result = parse_counter_action("section 5").unwrap();
    assert_eq!(result.name, "section");
    assert_eq!(result.value, Some(5));
}

#[test]
fn test_parse_counter_action_negative() {
    let result = parse_counter_action("counter -3").unwrap();
    assert_eq!(result.name, "counter");
    assert_eq!(result.value, Some(-3));
}

#[test]
fn test_parse_counter_action_none_rejected() {
    assert_eq!(parse_counter_action("none"), None);
    assert_eq!(parse_counter_action(""), None);
}

#[test]
fn test_parse_counter_list_none() {
    let result = parse_counter_list("none").unwrap();
    assert!(result.is_empty());
}

#[test]
fn test_parse_counter_list_single() {
    let result = parse_counter_list("section").unwrap();
    assert_eq!(result.len(), 1);
    assert_eq!(result[0].name, "section");
    assert_eq!(result[0].value, None);
}

#[test]
fn test_parse_counter_list_multiple() {
    let result = parse_counter_list("section 1 subsection").unwrap();
    assert_eq!(result.len(), 2);
    assert_eq!(result[0].name, "section");
    assert_eq!(result[0].value, Some(1));
    assert_eq!(result[1].name, "subsection");
    assert_eq!(result[1].value, None);
}

#[test]
fn test_parse_counter_list_invalid() {
    assert_eq!(parse_counter_list(""), None);
    assert_eq!(parse_counter_list("section 1.5"), None);
    assert_eq!(parse_counter_list("1section"), None);
    assert_eq!(parse_counter_list("section +"), None);
}

#[test]
fn test_parse_counter_list_grammar_invalid_page_forms() {
    // css-lists parsing counter-increment-invalid 语料 13 形逐拒
    //（css-lists-3 §counter-increment `[ <counter-name> <integer>? ]#`）。
    assert_eq!(parse_counter_list_grammar("none chapter"), None);
    assert_eq!(parse_counter_list_grammar("reversed(none)"), None);
    assert_eq!(parse_counter_list_grammar("reversed(chapter)"), None);
    assert_eq!(parse_counter_list_grammar("3"), None);
    assert_eq!(parse_counter_list_grammar("99 imagenum"), None);
    // 顶层逗号分隔（counter 文法无逗号）。
    assert_eq!(parse_counter_list_grammar("section -1, imagenum 99"), None);
    // 非整数槽（3.14 非字面 <integer>、非 math 形）。
    assert_eq!(parse_counter_list_grammar("section 3.14"), None);
    // css-wide 关键字带后缀 + default 保留（css-counter-styles-3
    // §counter-style-name）。
    for kw in ["inherit", "initial", "unset", "default", "revert", "revert-layer"] {
        assert_eq!(parse_counter_list_grammar(&format!("{kw} 1")), None, "{kw} 1");
    }
}

#[test]
fn test_parse_counter_list_grammar_valid_page_forms() {
    // valid 语料形态逐放行（文法门不求值——math 形 value 位 None）。
    assert!(parse_counter_list_grammar("none").unwrap().is_empty());
    assert_eq!(parse_counter_list_grammar("chapter").unwrap().len(), 1);
    assert_eq!(parse_counter_list_grammar("section -1").unwrap().len(), 1);
    assert_eq!(parse_counter_list_grammar("first -1 second third 99").unwrap().len(), 3);
    // math 形整数位（型别 <number>；`reversed(` 非数学函数名单形拒）。
    assert!(parse_counter_list_grammar("section calc(1)").is_some());
    assert!(parse_counter_list_grammar("section calc(-2.5)").is_some());
    assert!(parse_counter_list_grammar("section calc(10 + (5 * sign(2cqw - 10px)))").is_some());
    assert_eq!(parse_counter_list_grammar("section reversed(chapter)"), None);
    // 重复名合法；多名列表；转义空格名超 top-level 分词面（写面站豁免，
    // 文法门拒——fold None 保留原文）。
    assert!(parse_counter_list_grammar("a 1 b 2 c 3 a 4 b 5").is_some());
    assert_eq!(parse_counter_list_grammar("a\\ 8 9"), None);
}

#[test]
fn test_parse_content_normal() {
    assert_eq!(parse_content("normal"), Some(ContentValue::Normal));
}

#[test]
fn test_parse_content_none() {
    assert_eq!(parse_content("none"), Some(ContentValue::None));
}

#[test]
/// R3754：非 ASCII 前缀/后缀的 content 值不得 panic（char-boundary 安全切片）。
/// `"中文"url(x.png)` 首引号串 + 尾多字节字符 + ')' 曾在 `input[..fn_open.len()]`
/// 与 `input[..len-1]` 字节切片处 panic（renderer 崩溃）。
fn r3754_parse_content_non_ascii_boundary_safety() {
    // 非 ASCII 前缀 + url( 单函数：不 panic，正常解析或拒绝均可。
    let _ = parse_content("\u{0081}url(x.png)");
    let _ = parse_content("中文url(x.png)");
    // 非 ASCII 后缀 + counters(：尾 ')' 前是多字节字符。
    let _ = parse_content("counters(c, \".\") 中");
    let _ = parse_content("attr(名)");
    // 正常路径不受影响。
    assert!(parse_content("url(x.png)").is_some());
    assert!(parse_content("counter(c)").is_some());
}

#[test]
fn test_parse_content_string_double_quotes() {
    assert_eq!(
        parse_content("\"Hello\""),
        Some(ContentValue::String("Hello".to_string()))
    );
}

#[test]
fn test_parse_content_string_single_quotes() {
    assert_eq!(
        parse_content("'World'"),
        Some(ContentValue::String("World".to_string()))
    );
}

#[test]
fn test_parse_content_attr() {
    assert_eq!(
        parse_content("attr(data-label)"),
        Some(ContentValue::Attr("data-label".to_string()))
    );
}

#[test]
fn test_parse_content_counter_no_style() {
    let result = parse_content("counter(section)").unwrap();
    match result {
        ContentValue::Counter { name, style } => {
            assert_eq!(name, "section");
            assert_eq!(style, None);
        }
        _ => panic!("expected Counter variant"),
    }
}

#[test]
fn test_parse_content_counter_with_style() {
    let result = parse_content("counter(section, upper-roman)").unwrap();
    match result {
        ContentValue::Counter { name, style } => {
            assert_eq!(name, "section");
            assert_eq!(style, Some("upper-roman".to_string()));
        }
        _ => panic!("expected Counter variant"),
    }
}

#[test]
fn test_parse_content_invalid() {
    assert_eq!(parse_content("unknown-value"), None);
    assert_eq!(parse_content(""), None);
    assert_eq!(parse_content("counter(1section)"), None);
    assert_eq!(parse_content("counter(section, upper-roman, extra)"), None);
    assert_eq!(parse_content("counter(section,)"), None);
    assert_eq!(parse_content("counters(1section, \".\")"), None);
}

#[test]
fn test_parse_quotes_none() {
    assert_eq!(parse_quotes("none"), Some(QuotesValue::None));
}

#[test]
fn test_parse_quotes_auto() {
    assert_eq!(parse_quotes("auto"), Some(QuotesValue::Auto));
}

#[test]
fn test_parse_quotes_single_pair() {
    let result = parse_quotes(r#""«" "»""#).unwrap();
    match result {
        QuotesValue::Pairs(pairs) => {
            assert_eq!(pairs.len(), 1);
            assert_eq!(pairs[0], ("«".to_string(), "»".to_string()));
        }
        _ => panic!("expected Pairs"),
    }
}

#[test]
fn test_parse_quotes_two_pairs() {
    let result = parse_quotes(r#""«" "»" "‹" "›""#).unwrap();
    match result {
        QuotesValue::Pairs(pairs) => {
            assert_eq!(pairs.len(), 2);
            assert_eq!(pairs[0], ("«".to_string(), "»".to_string()));
            assert_eq!(pairs[1], ("‹".to_string(), "›".to_string()));
        }
        _ => panic!("expected Pairs"),
    }
}

#[test]
fn test_parse_quotes_single_quotes() {
    let result = parse_quotes("'\"' '\"'").unwrap();
    match result {
        QuotesValue::Pairs(pairs) => {
            assert_eq!(pairs.len(), 1);
            assert_eq!(pairs[0], ("\"".to_string(), "\"".to_string()));
        }
        _ => panic!("expected Pairs"),
    }
}

#[test]
fn test_parse_quotes_invalid() {
    assert_eq!(parse_quotes(""), None);
    assert_eq!(parse_quotes("random"), None);
}

// ── Page Break 测试 ──

#[test]
fn test_parse_page_break_auto() {
    assert_eq!(parse_page_break("auto"), Some(PageBreakValue::Auto));
}

#[test]
fn test_parse_page_break_always() {
    assert_eq!(parse_page_break("always"), Some(PageBreakValue::Always));
}

#[test]
fn test_parse_page_break_avoid() {
    assert_eq!(parse_page_break("avoid"), Some(PageBreakValue::Avoid));
}

#[test]
fn test_parse_page_break_left_right() {
    assert_eq!(parse_page_break("left"), Some(PageBreakValue::Left));
    assert_eq!(parse_page_break("right"), Some(PageBreakValue::Right));
}

#[test]
fn test_parse_page_break_invalid() {
    assert_eq!(parse_page_break("invalid"), None);
}

// ── BoxDecorationBreak 测试 ──

#[test]
fn test_parse_box_decoration_break() {
    assert_eq!(
        parse_box_decoration_break("slice"),
        Some(BoxDecorationBreakValue::Slice)
    );
    assert_eq!(
        parse_box_decoration_break("clone"),
        Some(BoxDecorationBreakValue::Clone)
    );
    assert_eq!(parse_box_decoration_break("invalid"), None);
}

// ── ImageRendering 测试 ──

#[test]
fn test_parse_image_rendering() {
    assert_eq!(parse_image_rendering("auto"), Some(ImageRenderingValue::Auto));
    assert_eq!(parse_image_rendering("smooth"), Some(ImageRenderingValue::Smooth));
    assert_eq!(
        parse_image_rendering("high-quality"),
        Some(ImageRenderingValue::HighQuality)
    );
    assert_eq!(parse_image_rendering("pixelated"), Some(ImageRenderingValue::Pixelated));
    assert_eq!(
        parse_image_rendering("crisp-edges"),
        Some(ImageRenderingValue::CrispEdges)
    );
    assert_eq!(parse_image_rendering("invalid"), None);
}

// ── Isolation 测试 ──

#[test]
fn test_parse_isolation() {
    assert_eq!(parse_isolation("auto"), Some(IsolationValue::Auto));
    assert_eq!(parse_isolation("isolate"), Some(IsolationValue::Isolate));
    assert_eq!(parse_isolation("invalid"), None);
}

// ── OverscrollBehavior 测试 ──

#[test]
fn test_parse_overscroll_behavior() {
    assert_eq!(parse_overscroll_behavior("auto"), Some(OverscrollBehaviorValue::Auto));
    assert_eq!(
        parse_overscroll_behavior("contain"),
        Some(OverscrollBehaviorValue::Contain)
    );
    assert_eq!(parse_overscroll_behavior("none"), Some(OverscrollBehaviorValue::None));
    assert_eq!(parse_overscroll_behavior("invalid"), None);
}

#[test]
fn test_parse_overscroll_behavior_case_insensitive() {
    assert_eq!(parse_overscroll_behavior("AUTO"), Some(OverscrollBehaviorValue::Auto));
    assert_eq!(
        parse_overscroll_behavior(" Contain "),
        Some(OverscrollBehaviorValue::Contain)
    );
}

// ── TouchAction 测试 ──

#[test]
fn test_parse_touch_action() {
    assert_eq!(parse_touch_action("auto"), Some(TouchActionValue::Auto));
    assert_eq!(parse_touch_action("none"), Some(TouchActionValue::None));
    assert_eq!(parse_touch_action("pan-x"), Some(TouchActionValue::PanX));
    assert_eq!(parse_touch_action("pan-y"), Some(TouchActionValue::PanY));
    assert_eq!(parse_touch_action("manipulation"), Some(TouchActionValue::Manipulation));
    assert_eq!(parse_touch_action("invalid"), None);
}

#[test]
fn test_parse_touch_action_pan_both() {
    assert_eq!(parse_touch_action("pan-x pan-y"), Some(TouchActionValue::PanXPanY));
    assert_eq!(parse_touch_action("pan-y pan-x"), Some(TouchActionValue::PanXPanY));
}

// ── UserSelect 测试 ──

#[test]
fn test_parse_user_select() {
    assert_eq!(parse_user_select("auto"), Some(UserSelectValue::Auto));
    assert_eq!(parse_user_select("text"), Some(UserSelectValue::Text));
    assert_eq!(parse_user_select("none"), Some(UserSelectValue::None));
    assert_eq!(parse_user_select("all"), Some(UserSelectValue::All));
    assert_eq!(parse_user_select("contain"), Some(UserSelectValue::Contain));
    assert_eq!(parse_user_select("invalid"), None);
}

// ── WillChange 测试 ──

#[test]
fn test_parse_will_change() {
    assert_eq!(parse_will_change("auto"), Some(WillChangeValue::Auto));
    assert_eq!(
        parse_will_change("scroll-position"),
        Some(WillChangeValue::ScrollPosition)
    );
    assert_eq!(parse_will_change("contents"), Some(WillChangeValue::Contents));
    assert_eq!(
        parse_will_change("transform"),
        Some(WillChangeValue::Custom("transform".to_string()))
    );
    assert_eq!(
        parse_will_change("opacity"),
        Some(WillChangeValue::Custom("opacity".to_string()))
    );
    assert_eq!(parse_will_change(""), None);
}

#[test]
fn test_parse_will_change_list_rejects_invalid_separators() {
    assert!(matches!(
        parse_will_change_list("opacity, transform").as_deref(),
        Some([WillChangeValue::Custom(a), WillChangeValue::Custom(b)]) if a == "opacity" && b == "transform"
    ));
    assert_eq!(parse_will_change_list("opacity transform"), None);
    assert_eq!(parse_will_change_list("opacity,"), None);
    assert_eq!(parse_will_change_list("opacity,,transform"), None);
}

// ── PointerEvents 测试 ──

#[test]
fn test_parse_pointer_events() {
    assert_eq!(parse_pointer_events("auto"), Some(PointerEventsValue::Auto));
    assert_eq!(parse_pointer_events("none"), Some(PointerEventsValue::None));
    assert_eq!(
        parse_pointer_events("visiblePainted"),
        Some(PointerEventsValue::VisiblePainted)
    );
    assert_eq!(
        parse_pointer_events("visibleFill"),
        Some(PointerEventsValue::VisibleFill)
    );
    assert_eq!(
        parse_pointer_events("visibleStroke"),
        Some(PointerEventsValue::VisibleStroke)
    );
    assert_eq!(parse_pointer_events("visible"), Some(PointerEventsValue::Visible));
    assert_eq!(parse_pointer_events("painted"), Some(PointerEventsValue::Painted));
    assert_eq!(parse_pointer_events("fill"), Some(PointerEventsValue::Fill));
    assert_eq!(parse_pointer_events("stroke"), Some(PointerEventsValue::Stroke));
    assert_eq!(parse_pointer_events("all"), Some(PointerEventsValue::All));
    assert_eq!(parse_pointer_events("inherit"), Some(PointerEventsValue::Inherit));
    assert_eq!(parse_pointer_events("invalid"), None);
}

#[test]
fn test_parse_pointer_events_case_insensitive() {
    assert_eq!(parse_pointer_events("NONE"), Some(PointerEventsValue::None));
    assert_eq!(
        parse_pointer_events(" VisiblePainted "),
        Some(PointerEventsValue::VisiblePainted)
    );
}

// ── OverflowWrap 测试 ──

#[test]
fn test_parse_overflow_wrap_normal() {
    assert_eq!(parse_overflow_wrap("normal"), Some(OverflowWrapValue::Normal));
}

#[test]
fn test_parse_overflow_wrap_break_word() {
    assert_eq!(parse_overflow_wrap("break-word"), Some(OverflowWrapValue::BreakWord));
}

#[test]
fn test_parse_overflow_wrap_anywhere() {
    assert_eq!(parse_overflow_wrap("anywhere"), Some(OverflowWrapValue::Anywhere));
}

#[test]
fn test_parse_overflow_wrap_invalid() {
    assert_eq!(parse_overflow_wrap("invalid"), None);
}

#[test]
fn test_parse_overflow_wrap_case_insensitive() {
    assert_eq!(parse_overflow_wrap("BREAK-WORD"), Some(OverflowWrapValue::BreakWord));
    assert_eq!(parse_overflow_wrap(" Anywhere "), Some(OverflowWrapValue::Anywhere));
}

// ── TextAlignLast 测试 ──

#[test]
fn test_parse_text_align_last_auto() {
    assert_eq!(parse_text_align_last("auto"), Some(TextAlignLastValue::Auto));
}

#[test]
fn test_parse_text_align_last_start_end() {
    assert_eq!(parse_text_align_last("start"), Some(TextAlignLastValue::Start));
    assert_eq!(parse_text_align_last("end"), Some(TextAlignLastValue::End));
}

#[test]
fn test_parse_text_align_last_left_right_center() {
    assert_eq!(parse_text_align_last("left"), Some(TextAlignLastValue::Left));
    assert_eq!(parse_text_align_last("right"), Some(TextAlignLastValue::Right));
    assert_eq!(parse_text_align_last("center"), Some(TextAlignLastValue::Center));
}

#[test]
fn test_parse_text_align_last_justify() {
    assert_eq!(parse_text_align_last("justify"), Some(TextAlignLastValue::Justify));
}

// 刀 k38374：match-parent 文法接受钉（css-text-3 §6.2）——decl_supported/写面
// 文法单源；断点唯在 apply oracle 近似（engine 侧前置臂，见 js_dom_bridge）。
#[test]
fn test_parse_text_align_last_match_parent() {
    assert_eq!(
        parse_text_align_last("match-parent"),
        Some(TextAlignLastValue::MatchParent)
    );
    assert_eq!(
        parse_text_align_last(" MATCH-PARENT "),
        Some(TextAlignLastValue::MatchParent)
    );
}

#[test]
fn test_parse_text_align_last_invalid() {
    assert_eq!(parse_text_align_last("invalid"), None);
}

#[test]
fn test_parse_text_align_last_case_insensitive() {
    assert_eq!(parse_text_align_last("JUSTIFY"), Some(TextAlignLastValue::Justify));
    assert_eq!(parse_text_align_last(" Center "), Some(TextAlignLastValue::Center));
}

// ── TextGroupAlign 测试（R4213）──

#[test]
fn test_parse_text_group_align_none() {
    assert_eq!(parse_text_group_align("none"), Some(TextGroupAlignValue::None));
}

#[test]
fn test_parse_text_group_align_start_end() {
    assert_eq!(parse_text_group_align("start"), Some(TextGroupAlignValue::Start));
    assert_eq!(parse_text_group_align("end"), Some(TextGroupAlignValue::End));
}

#[test]
fn test_parse_text_group_align_left_right_center() {
    assert_eq!(parse_text_group_align("left"), Some(TextGroupAlignValue::Left));
    assert_eq!(parse_text_group_align("right"), Some(TextGroupAlignValue::Right));
    assert_eq!(parse_text_group_align("center"), Some(TextGroupAlignValue::Center));
}

#[test]
fn test_parse_text_group_align_invalid() {
    assert_eq!(parse_text_group_align("invalid"), None);
    // 刀 k38373：页 oracle reject 集——对齐/继承系关键字非本属性值域，
    // 双关键字与长度整拒（单关键字文法，text-group-align-invalid 语料）。
    assert_eq!(parse_text_group_align("auto"), None);
    assert_eq!(parse_text_group_align("match-parent"), None);
    assert_eq!(parse_text_group_align("justify"), None);
    assert_eq!(parse_text_group_align("wrap"), None);
    assert_eq!(parse_text_group_align("start end"), None);
    assert_eq!(parse_text_group_align("5px"), None);
}

#[test]
fn test_parse_text_group_align_case_insensitive() {
    assert_eq!(parse_text_group_align("NONE"), Some(TextGroupAlignValue::None));
    assert_eq!(parse_text_group_align(" Center "), Some(TextGroupAlignValue::Center));
}

// ── FontVariantNumeric 测试 ──

#[test]
fn test_parse_font_variant_numeric_normal() {
    assert_eq!(
        parse_font_variant_numeric("normal"),
        Some(FontVariantNumericValue::Normal)
    );
}

#[test]
fn test_parse_font_variant_numeric_ordinal() {
    assert_eq!(
        parse_font_variant_numeric("ordinal"),
        Some(FontVariantNumericValue::Ordinal)
    );
}

#[test]
fn test_parse_font_variant_numeric_slashed_zero() {
    assert_eq!(
        parse_font_variant_numeric("slashed-zero"),
        Some(FontVariantNumericValue::SlashedZero)
    );
}

#[test]
fn test_parse_font_variant_numeric_num_styles() {
    assert_eq!(
        parse_font_variant_numeric("lining-nums"),
        Some(FontVariantNumericValue::LiningNums)
    );
    assert_eq!(
        parse_font_variant_numeric("oldstyle-nums"),
        Some(FontVariantNumericValue::OldstyleNums)
    );
    assert_eq!(
        parse_font_variant_numeric("proportional-nums"),
        Some(FontVariantNumericValue::ProportionalNums)
    );
    assert_eq!(
        parse_font_variant_numeric("tabular-nums"),
        Some(FontVariantNumericValue::TabularNums)
    );
}

#[test]
fn test_parse_font_variant_numeric_fractions() {
    assert_eq!(
        parse_font_variant_numeric("diagonal-fractions"),
        Some(FontVariantNumericValue::DiagonalFractions)
    );
    assert_eq!(
        parse_font_variant_numeric("stacked-fractions"),
        Some(FontVariantNumericValue::StackedFractions)
    );
}

#[test]
fn test_parse_font_variant_numeric_invalid() {
    assert_eq!(parse_font_variant_numeric("invalid"), None);
}

#[test]
fn test_parse_font_variant_numeric_case_insensitive() {
    assert_eq!(
        parse_font_variant_numeric("ORDINAL"),
        Some(FontVariantNumericValue::Ordinal)
    );
    assert_eq!(
        parse_font_variant_numeric(" Lining-Nums "),
        Some(FontVariantNumericValue::LiningNums)
    );
}

#[test]
fn test_parse_font_feature_settings() {
    assert_eq!(
        parse_font_feature_settings("normal"),
        Some(FontFeatureSettingsValue::Normal)
    );
    assert_eq!(
        parse_font_feature_settings("'liga' off, \"kern\" 2"),
        Some(FontFeatureSettingsValue::Features(vec![
            FontFeatureSetting {
                tag: *b"liga",
                value: 0,
            },
            FontFeatureSetting {
                tag: *b"kern",
                value: 2,
            },
        ]))
    );
    assert_eq!(
        parse_font_feature_settings("'liga'"),
        Some(FontFeatureSettingsValue::Features(vec![FontFeatureSetting {
            tag: *b"liga",
            value: 1,
        }]))
    );
    assert!(parse_font_feature_settings("liga on").is_none());
    assert!(parse_font_feature_settings("'long-tag' on").is_none());
}

#[test]
fn test_parse_font_variation_settings() {
    assert_eq!(
        parse_font_variation_settings("normal"),
        Some(FontVariationSettingsValue::Normal)
    );
    assert_eq!(
        parse_font_variation_settings("'wght' 600.7, \"slnt\" -12"),
        Some(FontVariationSettingsValue::Settings(vec![
            FontVariationSetting {
                tag: *b"wght",
                value: 600.7,
            },
            FontVariationSetting {
                tag: *b"slnt",
                value: -12.0,
            },
        ]))
    );
    assert!(parse_font_variation_settings("wght 600").is_none());
    assert!(parse_font_variation_settings("'weight' 600").is_none());
    assert!(parse_font_variation_settings("'wght' NaN").is_none());
    assert!(parse_font_variation_settings("'wght' 600 trailing").is_none());
}

#[test]
fn test_parse_font_variant_ligatures() {
    assert_eq!(
        parse_font_variant_ligatures("normal"),
        Some(FontVariantLigaturesValue::default())
    );
    assert_eq!(
        parse_font_variant_ligatures("none"),
        Some(FontVariantLigaturesValue {
            common: Some(false),
            discretionary: Some(false),
            historical: Some(false),
            contextual: Some(false),
        })
    );
    assert_eq!(
        parse_font_variant_ligatures("common-ligatures no-discretionary-ligatures contextual"),
        Some(FontVariantLigaturesValue {
            common: Some(true),
            discretionary: Some(false),
            historical: None,
            contextual: Some(true),
        })
    );
    assert!(parse_font_variant_ligatures("common-ligatures no-common-ligatures").is_none());
    assert!(parse_font_variant_ligatures("normal common-ligatures").is_none());
}

// ── Direction 测试 ──

#[test]
fn test_parse_direction_ltr() {
    assert_eq!(parse_direction("ltr"), Some(DirectionValue::Ltr));
}

#[test]
fn test_parse_direction_rtl() {
    assert_eq!(parse_direction("rtl"), Some(DirectionValue::Rtl));
}

#[test]
fn test_parse_direction_case_insensitive() {
    assert_eq!(parse_direction("LTR"), Some(DirectionValue::Ltr));
    assert_eq!(parse_direction("Rtl"), Some(DirectionValue::Rtl));
    assert_eq!(parse_direction("  ltr  "), Some(DirectionValue::Ltr));
}

#[test]
fn test_parse_direction_invalid() {
    assert_eq!(parse_direction("invalid"), None);
    assert_eq!(parse_direction(""), None);
}

// ── UnicodeBidi 测试 ──

#[test]
fn test_parse_unicode_bidi_normal() {
    assert_eq!(parse_unicode_bidi("normal"), Some(UnicodeBidiValue::Normal));
}

#[test]
fn test_parse_unicode_bidi_all_values() {
    assert_eq!(parse_unicode_bidi("embed"), Some(UnicodeBidiValue::Embed));
    assert_eq!(parse_unicode_bidi("isolate"), Some(UnicodeBidiValue::Isolate));
    assert_eq!(
        parse_unicode_bidi("bidi-override"),
        Some(UnicodeBidiValue::BidiOverride)
    );
    assert_eq!(
        parse_unicode_bidi("isolate-override"),
        Some(UnicodeBidiValue::IsolateOverride)
    );
    assert_eq!(parse_unicode_bidi("plaintext"), Some(UnicodeBidiValue::Plaintext));
}

#[test]
fn test_parse_unicode_bidi_case_insensitive() {
    assert_eq!(parse_unicode_bidi("NORMAL"), Some(UnicodeBidiValue::Normal));
    assert_eq!(parse_unicode_bidi("  Embed  "), Some(UnicodeBidiValue::Embed));
}

#[test]
fn test_parse_unicode_bidi_invalid() {
    assert_eq!(parse_unicode_bidi("invalid"), None);
    assert_eq!(parse_unicode_bidi(""), None);
}

// ── TabSize 测试 ──

#[test]
fn test_parse_tab_size_number() {
    assert_eq!(parse_tab_size("4"), Some(TabSizeValue::Number(4.0)));
    assert_eq!(parse_tab_size("8"), Some(TabSizeValue::Number(8.0)));
    assert_eq!(parse_tab_size("0"), Some(TabSizeValue::Number(0.0)));
}

#[test]
fn test_parse_tab_size_length() {
    assert_eq!(
        parse_tab_size("20px"),
        Some(TabSizeValue::Length(LengthValue::Px(20.0)))
    );
    assert_eq!(parse_tab_size("1em"), Some(TabSizeValue::Length(LengthValue::Em(1.0))));
}

#[test]
fn test_parse_tab_size_case_insensitive() {
    assert_eq!(parse_tab_size("  4  "), Some(TabSizeValue::Number(4.0)));
}

// ── parse_length_quirks ──────────────────────────────────────────────

#[test]
fn test_parse_length_quirks_standard_still_works() {
    // 标准格式在 quirks mode 下仍然正常解析
    assert_eq!(parse_length_quirks("10px"), Some(LengthValue::Px(10.0)));
    assert_eq!(parse_length_quirks("1.5em"), Some(LengthValue::Em(1.5)));
    assert_eq!(parse_length_quirks("auto"), Some(LengthValue::Auto));
    assert_eq!(parse_length_quirks("0"), Some(LengthValue::Px(0.0)));
}

#[test]
fn test_parse_length_ex_preserves_font_metric_unit() {
    // `ex` must remain structured until the first available font is known.
    assert_eq!(parse_length("1ex"), Some(LengthValue::Ex(1.0)));
    assert_eq!(parse_length("6ex"), Some(LengthValue::Ex(6.0)));
    assert_eq!(parse_length("0ex"), Some(LengthValue::Ex(0.0)));
}

#[test]
fn test_parse_and_evaluate_root_font_units() {
    assert_eq!(parse_length("1.5rex"), Some(LengthValue::Rex(1.5)));
    assert_eq!(parse_length("1.5rch"), Some(LengthValue::Rch(1.5)));
    assert_eq!(parse_length("1.5cap"), Some(LengthValue::Cap(1.5)));
    assert_eq!(parse_length("1.5rcap"), Some(LengthValue::Rcap(1.5)));
    assert_eq!(parse_length("1.5ic"), Some(LengthValue::Ic(1.5)));
    assert_eq!(parse_length("1.5ric"), Some(LengthValue::Ric(1.5)));
    let expr = parse_calc("calc(2rex + 3rch + 1cap + 2rcap + 1ic + 2ric + 1px)").unwrap();
    let context = CalcContext {
        root_x_height: Some(5.0),
        root_ch_width: Some(2.0),
        cap_height: Some(3.0),
        root_cap_height: Some(4.0),
        ic_width: Some(3.0),
        root_ic_width: Some(4.0),
        ..Default::default()
    };
    assert_eq!(eval_calc_with_context(&expr, &context), Some(39.0));
}

#[test]
fn test_parse_length_quirks_unitless_number() {
    // 裸数字在 quirks mode 下视为 px
    assert_eq!(parse_length_quirks("100"), Some(LengthValue::Px(100.0)));
    assert_eq!(parse_length_quirks("50"), Some(LengthValue::Px(50.0)));
    assert_eq!(parse_length_quirks("0"), Some(LengthValue::Px(0.0)));
}

#[test]
fn test_parse_length_quirks_rejects_non_finite_unitless_number() {
    assert_eq!(parse_length_quirks("1e999"), None);
    assert_eq!(parse_length_quirks("-1e999"), None);
    assert_eq!(parse_length_quirks("NaN"), None);
}

#[test]
fn test_parse_length_quirks_invalid_still_none() {
    assert_eq!(parse_length_quirks("abc"), None);
    assert_eq!(parse_length_quirks(""), None);
    assert_eq!(parse_length_quirks("10abc"), None);
}

#[test]
/// R2267：color-mix(in srgb, ...) 解析为 ColorValue::Mix（保留 currentColor 未解析）。
fn test_parse_color_mix_srgb() {
    use crate::values::{ColorMixSpace, ColorValue};
    // 双省略百分比 → 各 None（解析层不归一化，paint 时按 spec 默认 50/50）
    let c = super::super::parse_color("color-mix(in srgb, currentColor 50%, green)").unwrap();
    match c {
        ColorValue::Mix(spec) => {
            assert_eq!(spec.sides.len(), 2);
            assert!(matches!(spec.sides[0].color, ColorValue::CurrentColor));
            assert_eq!(spec.sides[0].percentage, Some(50.0));
            // green 在 parse_color 阶段已解析为 Rgba(0,128,0)
            assert!(matches!(spec.sides[1].color, ColorValue::Rgba(0, 128, 0, 255)));
            assert_eq!(spec.sides[1].percentage, None); // 第二分量省略 → None（权重在求值侧归一）
            assert_eq!(spec.space, ColorMixSpace::Srgb);
        }
        other => panic!("应为 Mix，实际: {:?}", other),
    }
    // N≥3 变参形（css-color-5；driving: color-computed-color-mix-function N 参行——
    // 旧硬编码两分量致 N≥3 整值拒收 → inline 声明丢弃黑默认）。
    let c4 = super::super::parse_color("color-mix(in srgb, red 60%, green, white, blue 50%)").unwrap();
    match c4 {
        ColorValue::Mix(spec) => {
            assert_eq!(spec.sides.len(), 4, "四分量应逐段解析");
            assert!(matches!(spec.sides[0].color, ColorValue::Rgba(255, 0, 0, 255)));
            assert_eq!(spec.sides[0].percentage, Some(60.0));
            assert_eq!(spec.sides[1].percentage, None);
            assert!(matches!(spec.sides[2].color, ColorValue::Rgba(255, 255, 255, 255)));
            assert_eq!(spec.sides[3].percentage, Some(50.0));
        }
        other => panic!("四参应为 Mix，实际: {:?}", other),
    }
    // 单参形合法（N ≥ 1）。
    assert!(matches!(
        super::super::parse_color("color-mix(in srgb, red 0%)"),
        Some(ColorValue::Mix(ref s)) if s.sides.len() == 1
    ));
    // R2273：in lch 解析为 Mix(space=Lch)。
    let lch = super::super::parse_color("color-mix(in lch, purple, plum)").unwrap();
    match lch {
        ColorValue::Mix(spec) => {
            assert_eq!(spec.space, ColorMixSpace::Lch);
            assert!(matches!(spec.sides[0].color, ColorValue::Rgba(128, 0, 128, 255))); // purple
        }
        other => panic!("in lch 应为 Mix，实际: {:?}", other),
    }
    // R2376：in oklch 现解析为 Mix(space=OkLch)（此前 defer→None）。
    let oklch = super::super::parse_color("color-mix(in oklch, red, blue)").unwrap();
    match oklch {
        ColorValue::Mix(spec) => assert_eq!(spec.space, ColorMixSpace::OkLch),
        other => panic!("in oklch 应为 Mix，实际: {:?}", other),
    }
    // R2377：in srgb-linear 现解析为 Mix(space=SrgbLinear)（此前 defer→None）。
    let lin = super::super::parse_color("color-mix(in srgb-linear, red, blue)").unwrap();
    match lin {
        ColorValue::Mix(spec) => assert_eq!(spec.space, ColorMixSpace::SrgbLinear),
        other => panic!("in srgb-linear 应为 Mix，实际: {:?}", other),
    }
    // R2378：in xyz 现解析为 Mix(space=Xyz)（此前 defer→None）。
    let xyz = super::super::parse_color("color-mix(in xyz, red, blue)").unwrap();
    match xyz {
        ColorValue::Mix(spec) => assert_eq!(spec.space, ColorMixSpace::Xyz),
        other => panic!("in xyz 应为 Mix，实际: {:?}", other),
    }
    // 未知空间 → None（defer）
    assert!(super::super::parse_color("color-mix(in nonsuch, red, blue)").is_none());
}

#[test]
fn test_parse_color_mix_rejects_non_finite_percentages() {
    assert!(super::super::parse_color("color-mix(in srgb, red 1e999%, blue)").is_none());
    assert!(super::super::parse_color("color-mix(in srgb, red NaN%, blue)").is_none());
    assert!(super::super::parse_color("color-mix(in srgb, red, blue 1e999%)").is_none());
}

#[test]
/// 刀k38438：color-mix 分量内 `light-dark()` 按 scheme 取支（dark 传播——此前分量
/// 恒经 parse_color 静态取 light 支）。driving: color-mix-variadic-computed-integration
/// light-dark-dark 行 / color-mix-variadic-invalidation color-scheme 行。
fn test_parse_color_mix_light_dark_scheme() {
    use crate::values::ColorValue;
    // dark=false（light）→ 分量取 light 支（既有行为）。
    let light = super::super::parse_color("color-mix(in srgb, light-dark(black, red), white)").unwrap();
    let ColorValue::Mix(spec) = &light else {
        panic!("应为 Mix")
    };
    assert_eq!(spec.sides[0].color, super::super::parse_color("black").unwrap());
    // dark=true → 分量取 dark 支。
    let dark =
        super::super::parse_color_with_scheme("color-mix(in srgb, light-dark(black, red), white)", true).unwrap();
    let ColorValue::Mix(spec) = &dark else {
        panic!("应为 Mix")
    };
    assert_eq!(spec.sides[0].color, super::super::parse_color("red").unwrap());
    // 嵌套 light-dark 同样传播。
    let nested = super::super::parse_color_with_scheme(
        "color-mix(in srgb, light-dark(black, light-dark(blue, green)), white)",
        true,
    )
    .unwrap();
    let ColorValue::Mix(spec) = &nested else {
        panic!("应为 Mix")
    };
    assert_eq!(spec.sides[0].color, super::super::parse_color("green").unwrap());
}

#[test]
/// 刀k38438：RCS origin 内 `light-dark()`/`color-mix()` 按 scheme 取支（dark 传播）。
fn test_parse_relative_color_origin_scheme() {
    use crate::values::ColorValue;
    // identity 形：origin light-dark 取 dark 支 → 结果 = 选中支。
    let dark = super::super::parse_color_with_scheme("rgb(from light-dark(black, red) r g b)", true).unwrap();
    assert_eq!(dark, super::super::parse_color("red").unwrap());
    let light = super::super::parse_color_with_scheme("rgb(from light-dark(black, red) r g b)", false).unwrap();
    assert_eq!(light, super::super::parse_color("black").unwrap());
    // 非 identity 形（通道置换）：origin color-mix 分量内 light-dark 取 dark 支
    //（origin 保留未解析 Mix）。
    let mix_origin = super::super::parse_color_with_scheme(
        "rgb(from color-mix(in srgb, light-dark(black, red), white) g r b)",
        true,
    )
    .unwrap();
    let ColorValue::RelativeColor(spec) = &mix_origin else {
        panic!("应为 RelativeColor")
    };
    let ColorValue::Mix(origin) = &spec.origin else {
        panic!("origin 应为 Mix")
    };
    assert_eq!(origin.sides[0].color, super::super::parse_color("red").unwrap());
}

#[test]
/// R2268：RCS 相对色 identity 快捷——`<func>(from currentColor <自然关键字>)` → CurrentColor。
/// driving: css-color relative-currentcolor-*（14 identity 案）。
fn test_parse_relative_color_identity() {
    use crate::values::ColorValue;
    // identity：channels = 函数自然关键字 → origin（currentColor）
    for identity in [
        "rgb(from currentColor r g b)",
        "hsl(from currentColor h s l)",
        "hwb(from currentColor h w b)",
        "lab(from currentColor l a b)",
        "lch(from currentColor l c h)",
        "oklab(from currentColor l a b)",
        "oklch(from currentColor l c h)",
        "color(from currentColor a98-rgb r g b)",
        "color(from currentColor display-p3 r g b)",
        "color(from currentColor prophoto-rgb r g b)",
        "color(from currentColor rec2020 r g b)",
        "color(from currentColor xyz-d50 x y z)",
        "color(from currentColor xyz-d65 x y z)",
    ] {
        assert!(
            matches!(super::super::parse_color(identity), Some(ColorValue::CurrentColor)),
            "identity {identity:?} 应解析为 CurrentColor"
        );
    }
    // 非 identity（channel 覆盖/swap）现由 parse_relative_color 处理（R2271，见
    // test_parse_relative_color_non_identity）；不再返回 None。
    // 非 currentColor origin + identity → origin 颜色（currentColor 经 parse_color）
    // 常规 rgb（无 from）不受影响
    assert!(matches!(
        super::super::parse_color("rgb(0, 128, 0)"),
        Some(ColorValue::Rgba(0, 128, 0, 255))
    ));
}

#[test]
/// R2271：RCS 非 identity（channel 置换/覆盖）解析为 ColorValue::RelativeColor（保留 currentColor
/// origin 未解析，paint 时按元素色解析）。driving: relative-currentcolor-rgb-02（g r b 置换）/ hsl-02（120 s l）。
fn test_parse_relative_color_non_identity() {
    use crate::values::{ColorValue, RcsAlpha, RcsChannel, RelativeColorFunc};
    // rgb 置换：`rgb(from currentColor g r b)` —— 首通道引用 origin green(=1)，次引用 red(=0)。
    let c = super::super::parse_color("rgb(from currentColor g r b)").unwrap();
    match c {
        ColorValue::RelativeColor(spec) => {
            assert_eq!(spec.func, RelativeColorFunc::Rgb);
            assert!(matches!(spec.origin, ColorValue::CurrentColor));
            assert!(matches!(spec.channels[0], RcsChannel::Ref(1)), "g → Ref(1)");
            assert!(matches!(spec.channels[1], RcsChannel::Ref(0)), "r → Ref(0)");
            assert!(matches!(spec.channels[2], RcsChannel::Ref(2)), "b → Ref(2)");
            assert_eq!(spec.alpha, RcsAlpha::Origin);
        }
        other => panic!("rgb 置换应为 RelativeColor，实际: {:?}", other),
    }
    // hsl 覆盖：`hsl(from currentColor 120 s l)` —— h=字面量 120，s/l 引用 origin。
    let c = super::super::parse_color("hsl(from currentColor 120 s l)").unwrap();
    match c {
        ColorValue::RelativeColor(spec) => {
            assert_eq!(spec.func, RelativeColorFunc::Hsl);
            assert!(matches!(spec.origin, ColorValue::CurrentColor));
            assert!(matches!(spec.channels[0], RcsChannel::Num(120.0)), "h → Num(120)");
            assert!(matches!(spec.channels[1], RcsChannel::Ref(1)), "s → Ref(1)");
            assert!(matches!(spec.channels[2], RcsChannel::Ref(2)), "l → Ref(2)");
        }
        other => panic!("hsl 覆盖应为 RelativeColor，实际: {:?}", other),
    }
    // color() 非 identity 现解析为 RelativeColor（R2277；space + r/g/b 通道；identity 仍短路为 origin）。
    let c = super::super::parse_color("color(from currentColor srgb 0.1 0.2 0.3)").unwrap();
    match c {
        ColorValue::RelativeColor(spec) => {
            assert_eq!(spec.func, RelativeColorFunc::Color);
            assert_eq!(spec.space.as_deref(), Some("srgb"));
        }
        other => panic!("color() 非 identity 应为 RelativeColor，实际: {:?}", other),
    }
    // 非 from 形式不受影响（常规 rgb）。
    assert!(matches!(
        super::super::parse_color("rgb(1 2 3)"),
        Some(ColorValue::Rgba(1, 2, 3, 255))
    ));
    assert!(super::super::parse_color("rgb(from currentColor g, r, b,)").is_none());
    assert!(super::super::parse_color("rgb(from currentColor g,, b)").is_none());
}

#[test]
/// R2274：wide-gamut RCS（lab/lch/oklab/oklch）非 identity 解析——通道关键字引用 + 数字覆盖。
/// driving: lab/lch/oklab/oklch 通道置换/覆盖（identity 仍在 parse 阶段短路为 origin，见 test_parse_relative_color_identity）。
fn test_parse_relative_color_wide_gamut() {
    use crate::values::{ColorValue, RcsAlpha, RcsChannel, RelativeColorFunc};
    // lab 覆盖：`lab(from red 50 a b)` —— L=字面量 50，a/b 引用 origin。
    let c = super::super::parse_color("lab(from red 50 a b)").unwrap();
    match c {
        ColorValue::RelativeColor(spec) => {
            assert_eq!(spec.func, RelativeColorFunc::Lab);
            assert!(matches!(spec.channels[0], RcsChannel::Num(50.0)), "L → Num(50)");
            assert!(matches!(spec.channels[1], RcsChannel::Ref(1)), "a → Ref(1)");
            assert!(matches!(spec.channels[2], RcsChannel::Ref(2)), "b → Ref(2)");
            assert_eq!(spec.alpha, RcsAlpha::Origin);
        }
        other => panic!("lab 覆盖应为 RelativeColor，实际: {:?}", other),
    }
    // lab L 百分比：`lab(from red 50% a b)` —— 50% of 100 = 50。
    let c = super::super::parse_color("lab(from red 50% a b)").unwrap();
    match c {
        ColorValue::RelativeColor(spec) => {
            assert_eq!(spec.func, RelativeColorFunc::Lab);
            assert!(
                matches!(spec.channels[0], RcsChannel::Num(v) if (v - 50.0).abs() < 1e-9),
                "50% → Num(50)"
            );
        }
        other => panic!("lab %% 应为 RelativeColor，实际: {:?}", other),
    }
    // lch 色相覆盖：`lch(from blue l c 240)` —— l/c 引用 origin，h=字面量 240。
    let c = super::super::parse_color("lch(from blue l c 240)").unwrap();
    match c {
        ColorValue::RelativeColor(spec) => {
            assert_eq!(spec.func, RelativeColorFunc::Lch);
            assert!(matches!(spec.channels[0], RcsChannel::Ref(0)), "l → Ref(0)");
            assert!(matches!(spec.channels[1], RcsChannel::Ref(1)), "c → Ref(1)");
            assert!(matches!(spec.channels[2], RcsChannel::Num(240.0)), "h → Num(240)");
        }
        other => panic!("lch 色相覆盖应为 RelativeColor，实际: {:?}", other),
    }
    // oklch 色相覆盖（角度单位）：`oklch(from green l c 0.5turn)` → h=180。
    let c = super::super::parse_color("oklch(from green l c 0.5turn)").unwrap();
    match c {
        ColorValue::RelativeColor(spec) => {
            assert_eq!(spec.func, RelativeColorFunc::Oklch);
            assert!(
                matches!(spec.channels[2], RcsChannel::Num(v) if (v - 180.0).abs() < 1e-9),
                "0.5turn → Num(180)"
            );
        }
        other => panic!("oklch 色相覆盖应为 RelativeColor，实际: {:?}", other),
    }
    // identity（channels 恰为自然关键字）仍短路为 origin，不产生 RelativeColor。
    assert!(matches!(
        super::super::parse_color("oklch(from red l c h)"),
        Some(ColorValue::Rgba(255, 0, 0, 255))
    ));
    // 通道数 ≠ 3 → None。
    assert!(super::super::parse_color("lab(from red 50 a)").is_none());
}

#[test]
/// R2277：color() RCS 非 identity 解析——色彩空间名 + r/g/b|x/y/z 通道引用 + 0-1 数字/% 覆盖。
fn test_parse_relative_color_color_function() {
    use crate::values::{ColorValue, RcsAlpha, RcsChannel, RelativeColorFunc};
    // color(from red display-p3 0.5 g b) —— space=display-p3，r=0.5 覆盖，g/b 引用 origin。
    let c = super::super::parse_color("color(from red display-p3 0.5 g b)").unwrap();
    match c {
        ColorValue::RelativeColor(spec) => {
            assert_eq!(spec.func, RelativeColorFunc::Color);
            assert_eq!(spec.space.as_deref(), Some("display-p3"));
            assert!(
                matches!(spec.channels[0], RcsChannel::Num(v) if (v - 0.5).abs() < 1e-9),
                "r → Num(0.5)"
            );
            assert!(matches!(spec.channels[1], RcsChannel::Ref(1)), "g → Ref(1)");
            assert!(matches!(spec.channels[2], RcsChannel::Ref(2)), "b → Ref(2)");
            assert_eq!(spec.alpha, RcsAlpha::Origin);
        }
        other => panic!("color() RCS 应为 RelativeColor，实际: {:?}", other),
    }
    // xyz 关键字（非 identity）：color(from blue xyz-d50 x y 0.3) —— x/y 引用，z=0.3 覆盖。
    let c = super::super::parse_color("color(from blue xyz-d50 x y 0.3)").unwrap();
    match c {
        ColorValue::RelativeColor(spec) => {
            assert_eq!(spec.space.as_deref(), Some("xyz-d50"));
            assert!(matches!(spec.channels[0], RcsChannel::Ref(0)), "x → Ref(0)");
            assert!(matches!(spec.channels[1], RcsChannel::Ref(1)), "y → Ref(1)");
            assert!(
                matches!(spec.channels[2], RcsChannel::Num(v) if (v - 0.3).abs() < 1e-9),
                "z → Num(0.3)"
            );
        }
        other => panic!("xyz color() RCS 应为 RelativeColor，实际: {:?}", other),
    }
    // 百分比：50% of 1 = 0.5。
    let c = super::super::parse_color("color(from red srgb 50% g b)").unwrap();
    match c {
        ColorValue::RelativeColor(spec) => {
            assert!(
                matches!(spec.channels[0], RcsChannel::Num(v) if (v - 0.5).abs() < 1e-9),
                "50% → Num(0.5)"
            );
        }
        other => panic!("百分比 color() RCS 应为 RelativeColor，实际: {:?}", other),
    }
    // identity（channels 恰为 r g b）仍短路为 origin，不产生 RelativeColor。
    assert!(matches!(
        super::super::parse_color("color(from red srgb r g b)"),
        Some(ColorValue::Rgba(255, 0, 0, 255))
    ));
    // 通道数 ≠ 3 → None。
    assert!(super::super::parse_color("color(from red display-p3 0.5 g)").is_none());
}

#[test]
/// R3692：RCS 显式数字通道与 slash alpha 必须拒绝非有限 CSS number。
fn test_parse_relative_color_rejects_non_finite_components() {
    assert!(super::super::parse_color("rgb(from red 1e999 g b)").is_none());
    assert!(super::super::parse_color("hsl(from red 1e999deg s l)").is_none());
    assert!(super::super::parse_color("lab(from red 50% 1e999 b)").is_none());
    assert!(super::super::parse_color("oklch(from red l c 1e999turn)").is_none());
    assert!(super::super::parse_color("color(from red srgb 1e999 g b)").is_none());
    assert!(super::super::parse_color("rgb(from red r g b / 1e999)").is_none());
    assert!(super::super::parse_color("rgb(from red r g b / bogus)").is_none());
    assert!(super::super::parse_color("rgb(from red 300 -10 b / 150%)").is_some());
    assert!(super::super::parse_color("color(from red display-p3 150% -10% b / 50%)").is_some());
}

#[test]
/// R2269：lab()/lch()/oklab()/oklch() → sRGB（green #008000 各空间值经 WPT 注释验证）。
fn test_parse_lab_lch_oklab_oklch() {
    use crate::values::ColorValue;
    // green = (0,128,0)。WPT 注释提供各空间转换值。
    let g = |c: &str| super::super::parse_color(c);
    assert!(matches!(
        g("lab(46.2775% -47.5621 48.5837)"),
        Some(ColorValue::Rgba(0, 128, 0, 255))
    ));
    assert!(matches!(
        g("lch(46.2775% 67.9892 134.3912)"),
        Some(ColorValue::Rgba(0, 128, 0, 255))
    ));
    assert!(matches!(
        g("oklab(51.975% -0.1403 0.10768)"),
        Some(ColorValue::Rgba(0, 128, 0, 255))
    ));
    assert!(matches!(
        g("oklch(51.975% 0.17686 142.495)"),
        Some(ColorValue::Rgba(0, 128, 0, 255))
    ));
    // L>100/L>1 钳制：lab(150 150 20) == lab(100 150 20)（driving: lab-l-over-100-*）。
    assert_eq!(g("lab(150 150 20)"), g("lab(100 150 20)"), "L>100 应钳制到 100");
    assert_eq!(g("oklch(150% 0.17686 142.495)"), g("oklch(100% 0.17686 142.495)"));
    // 非 3 分量 → None
    assert!(g("lab(50% 40)").is_none());
    assert!(g("lab(50%,,40,30)").is_none());
    assert!(g("lab(50% 40 30 20)").is_none());
    assert!(g("lch(50% 40 120 20)").is_none());
    assert!(g("oklab(0.5 0.1 0.1 0.2)").is_none());
    assert!(g("oklch(50% 0.1 120 20)").is_none());
}

#[test]
/// R2272：rebeccapurple（CSS Color 4 新增命名颜色）解析。driving: css-color named-001。
fn test_parse_rebeccapurple() {
    use crate::values::ColorValue;
    assert!(matches!(
        super::super::parse_color("rebeccapurple"),
        Some(ColorValue::Rgba(102, 51, 153, 255))
    ));
    // 大小写不敏感
    assert!(matches!(
        super::super::parse_color("RebeccaPurple"),
        Some(ColorValue::Rgba(102, 51, 153, 255))
    ));
}

#[test]
/// R2270：CSS Color 4 线性光变体（display-p3-linear 等）——跳过 gamma decode。
fn test_parse_linear_color_spaces() {
    use crate::values::ColorValue;
    // display-p3-linear green（WPT 线性 display-p3 值）→ (0,128,0)。g42 起 parse
    // 保留 ColorFunction 模型（computed 序列化保真），渲染等价经 to_srgb_rgba 断言。
    let spec = match super::super::parse_color("color(display-p3-linear 0.0383 0.2087 0.0156)") {
        Some(ColorValue::ColorFunction(s)) => s,
        other => panic!("expected ColorFunction, got {other:?}"),
    };
    assert_eq!(spec.space.as_ref(), "display-p3-linear");
    assert_eq!(spec.to_srgb_rgba(), Some((0, 128, 0, 255)));
    // 常规 display-p3（gamma）仍工作（green 在 display-p3 略不同，但 a98-rgb green 已 R2255 验证）
    assert!(matches!(
        super::super::parse_color("color(display-p3 0 0.5 0)"),
        Some(ColorValue::ColorFunction(_))
    ));
}

#[test]
/// T47：brown / blueviolet（CSS Color 4 §6.1 命名色）解析——补表前两者返 None（声明
/// 被拒、元素回落继承/初始色），Chrome 154 活体 getComputedStyle brown=rgb(165, 42, 42)、
/// blueviolet=rgb(138, 43, 226)（evidence t47-blink-oracle-result.txt brown-computed/
/// blueviolet-computed）。仅补此两键（T46 双审查记池点名缺项），不扩其他键。
/// https://www.w3.org/TR/css-color-4/#named-colors
fn test_parse_named_color_brown_blueviolet_t47() {
    use crate::values::ColorValue;
    assert!(matches!(
        super::super::parse_color("brown"),
        Some(ColorValue::Rgba(165, 42, 42, 255))
    ));
    // 大小写不敏感（§6.1 "ASCII case-insensitive"）
    assert!(matches!(
        super::super::parse_color("BROWN"),
        Some(ColorValue::Rgba(165, 42, 42, 255))
    ));
    assert!(matches!(
        super::super::parse_color("blueviolet"),
        Some(ColorValue::Rgba(138, 43, 226, 255))
    ));
    assert!(matches!(
        super::super::parse_color("BlueViolet"),
        Some(ColorValue::Rgba(138, 43, 226, 255))
    ));
}

// ── CSS Values 4 §11.3 裸数学函数（无 calc() 包裹，wptfyi-css DC-2 values trig 批）──
// `round(23px, 10px)` 等裸形在任意 calc() 合法槽位等价可用；分派走
// parse_math_function → CalcParser 全文解析（操作数链构建 UnaryOp/BinaryMathOp）。

#[test]
fn test_parse_math_function_bare_round() {
    let expr = parse_math_function("round(23px, 10px)");
    let expr = expr.expect("bare round() should parse");
    match &expr {
        CalcExpr::BinaryMathOp(op, a, b) => {
            assert_eq!(*op, BinaryMathOp::Round);
            assert_eq!(**a, CalcExpr::Length(LengthValue::Px(23.0)));
            assert_eq!(**b, CalcExpr::Length(LengthValue::Px(10.0)));
        }
        _ => panic!("expected BinaryMathOp, got {expr:?}"),
    }
}

#[test]
fn test_parse_math_function_bare_trig_eval() {
    // sin(0) = 0（弧度 number 入参）
    let expr = parse_math_function("sin(0)").expect("bare sin() should parse");
    assert!(matches!(&expr, CalcExpr::UnaryOp(UnaryMathOp::Sin, _)));
    assert_eq!(eval_calc(&expr, None), Some(0.0));
    // pow(2, 10) = 1024
    let expr = parse_math_function("pow(2, 10)").expect("bare pow() should parse");
    assert!(matches!(&expr, CalcExpr::BinaryMathOp(BinaryMathOp::Pow, _, _)));
    assert_eq!(eval_calc(&expr, None), Some(1024.0));
}

#[test]
fn test_parse_math_function_round_div_zero_nan() {
    // css-values-4 §round-func：B=0 → NaN（非实参原值回退）——WPT
    // round-function `round(5, 0) ≡ calc(NaN)` 与 round-mod-rem-serialize
    // `calc(round(1, 0))` 期望 calc(NaN)/censor 0 驱动。
    for (src, strategy) in [
        ("round(5, 0)", "nearest"),
        ("round(up, 1, 0)", "up"),
        ("round(down, 1, 0)", "down"),
        ("round(to-zero, 1, 0)", "to-zero"),
    ] {
        let expr = parse_math_function(src).expect("bare round should parse");
        let v = eval_calc(&expr, None);
        assert!(v.map(|x| x.is_nan()).unwrap_or(false), "{strategy}: {v:?}");
    }
}

#[test]
fn test_parse_math_function_atan_atan2_prefix_distinct() {
    // `atan(` 与 `atan2(` 由后继字符 `(` 检查区分——两形各自命中。
    let expr = parse_math_function("atan(0)").expect("bare atan() should parse");
    assert!(matches!(&expr, CalcExpr::UnaryOp(UnaryMathOp::Atan, _)));
    let expr = parse_math_function("atan2(0, 0)").expect("bare atan2() should parse");
    assert!(matches!(&expr, CalcExpr::BinaryMathOp(BinaryMathOp::Atan2, _, _)));
}

#[test]
fn test_parse_math_function_bare_round_eval() {
    // round(23px, 10px) = 20px（BinaryMathOp 求值取最近倍数）
    let expr = parse_math_function("round(23px, 10px)").expect("bare round() should parse");
    match eval_calc(&expr, None) {
        Some(v) => assert!((v - 20.0).abs() < 1e-9, "round(23px, 10px) -> 20px, got {v}"),
        None => panic!("bare round() should evaluate"),
    }
}

#[test]
fn test_parse_math_function_nested_in_calc_still_works() {
    // calc() 包裹的 L4 函数嵌套（既有语义不回归）
    let expr = parse_math_function("calc(sin(0) + 1px)").expect("nested trig in calc() should parse");
    assert!(matches!(expr, CalcExpr::BinaryOp(_, CalcOp::Add, _)));
}

#[test]
fn test_parse_math_function_plain_values_still_rejected() {
    // 非数学函数值不误分派
    assert!(parse_math_function("10px").is_none());
    assert!(parse_math_function("roundish(1px, 2px)").is_none());
}

#[test]
fn test_parse_time_calc_math_over_time_units() {
    // css-values-4 §10.5/§11 数学形 over <time>——transition-delay used-value
    // 等价类驱动：round(10s,6s)=12s、mod(10s,6s)=4s、rem(10s,6000ms)=4s、
    // s/ms 混型归一秒。
    let cases = [
        ("round(10s, 6s)", 12.0),
        ("mod(10s, 6s)", 4.0),
        ("rem(10s, 6s)", 4.0),
        ("round(10000ms, 6s)", 12.0),
        ("mod(10s, 6000ms)", 4.0),
        ("rem(10000ms, 6s)", 4.0),
    ];
    for (src, want) in cases {
        let expr = parse_time_calc(src).unwrap_or_else(|| panic!("{src} should parse"));
        assert!(calc_expr_is_pure_time(&expr), "{src} is pure-time");
        let v = eval_calc(&expr, None).unwrap_or_else(|| panic!("{src} should eval"));
        assert!((v - want).abs() < 1e-9, "{src} -> {want}s, got {v}");
    }
}

#[test]
fn test_parse_time_calc_rejects_mixed_and_shared_entry_stays_closed() {
    // 型门：裸 Number 混型叶拒（time±number spec invalid）；共享 calc 入口
    // 不受 allow_time 影响（length 槽 `calc(10s)` 恒 invalid 零漂移）。
    let expr = parse_time_calc("calc(10s + 1)").expect("parses structurally");
    assert!(!calc_expr_is_pure_time(&expr), "time+number mixed leaf rejected");
    assert!(
        parse_time_calc("10px").is_none() || {
            // Length 叶结构性可解析（parse_length 臂）但纯 Time 门拒。
            let e = parse_time_calc("10px").expect("10px parses as Length leaf");
            !calc_expr_is_pure_time(&e)
        }
    );
    assert!(parse_calc("10s").is_none(), "shared calc entry stays time-closed");
    assert!(
        parse_calc("calc(10s + 5s)").is_none(),
        "shared calc entry stays time-closed (nested)"
    );
}

#[test]
fn test_parse_time_math_forms_via_parse_time() {
    // transition-delay/duration 槽入口端到端：数学形翻绿、裸形零漂移、
    // 非法形恒拒。
    assert_eq!(parse_time("round(10s,6s)"), Some(12.0));
    assert_eq!(parse_time("mod(10ms,6ms)"), Some(4.0e-3));
    assert_eq!(parse_time("6000ms"), Some(6.0));
    assert_eq!(parse_time("0.5s"), Some(0.5));
    assert_eq!(parse_time("10px"), None);
    assert_eq!(parse_time("calc(10s + 1)"), None);
}

#[test]
fn test_parse_opacity_math_function_forms() {
    // css-values-4 §5.1 <opacity> 数学形放行（round-mod-rem-serialize
    // opacity specified 等价类）+ §10.12 NaN censor-to-zero 入库 + number
    // 型门拒混型。
    assert_eq!(parse_opacity("round(1.1,1)"), Some(1.0));
    assert_eq!(parse_opacity("mod(1,1)"), Some(0.0));
    assert_eq!(parse_opacity("rem(1,1)"), Some(0.0));
    assert_eq!(parse_opacity("round(1,0)"), Some(0.0), "NaN censors to 0");
    assert_eq!(parse_opacity("clamp(0, 0.5, 1)"), Some(0.5));
    // 越界 clamp [0,1]（used-value Range Checking 同语义）。
    assert_eq!(parse_opacity("round(2.5,1)"), Some(1.0));
    // 型门：length/angle/time 槽混型拒。
    assert_eq!(parse_opacity("calc(1px + 2px)"), None);
    assert_eq!(parse_opacity("round(10s,6s)"), None);
    // 裸 number/% 既有路径零漂移。
    assert_eq!(parse_opacity("0.25"), Some(0.25));
    assert_eq!(parse_opacity("50%"), Some(0.5));
}

#[test]
fn test_parse_resolution_units_normalize_to_dppx() {
    // css-values-4 §6.4 <resolution> 维度归一：x/dppx 恒等、dpi÷96、
    // dpcm×2.54/96（1in=96px=2.54cm）——calc-infinity-nan-serialize-resolution
    // 语料桶前置刀。
    let cases: [(&str, f64); 5] = [
        ("calc(2x)", 2.0),
        ("calc(3dppx)", 3.0),
        ("calc(96dpi)", 1.0),
        ("calc(192dpi)", 2.0),
        ("calc(96dpcm)", 96.0 * 2.54 / 96.0),
    ];
    for (src, want) in cases {
        let expr = parse_resolution_calc(src).unwrap_or_else(|| panic!("{src} should parse"));
        assert!(calc_expr_is_pure_resolution(&expr), "{src} is pure-resolution");
        let v = eval_calc(&expr, None).unwrap_or_else(|| panic!("{src} should eval"));
        assert!((v - want).abs() < 1e-9, "{src} -> {want}dppx, got {v}");
    }
}

#[test]
fn test_parse_resolution_math_forms_and_nan_infinity() {
    // §10.5/§10.6 数学形 over <resolution>：标量乘除、NaN/±∞ 求值毒保留
    //（§10.6 canonical 发射面由 fold 臂消费——image-set 桶语料形态）。
    let expr = parse_resolution_calc("calc(1x * NaN)").expect("parses");
    assert!(eval_calc(&expr, None).is_some_and(|v| v.is_nan()), "NaN poison kept");
    let expr = parse_resolution_calc("calc(1dppx * infinity)").expect("parses");
    assert!(eval_calc(&expr, None).is_some_and(|v| v.is_infinite()), "∞ kept");
    let expr = parse_resolution_calc("calc(1dppx * 1/infinity)").expect("parses");
    assert_eq!(eval_calc(&expr, None), Some(0.0), "1/∞ = 0");
    // clamp/min/max 混 NaN 毒（g12 f64 eval 毒化）。
    let expr = parse_resolution_calc("calc(1dppx * clamp(-infinity, infinity, 10))").expect("parses");
    assert_eq!(eval_calc(&expr, None), Some(10.0));
    let expr = parse_resolution_calc("calc(1 * max(NaN * 3dppx, 0dppx))").expect("parses");
    assert!(eval_calc(&expr, None).is_some_and(|v| v.is_nan()), "min/max NaN poison");
}

#[test]
fn test_parse_resolution_purity_and_shared_entry_closed() {
    // 型门：resolution±number 混型拒（§10.1）；共享 calc 入口零漂移；
    // math type 表行（§10.5）：number·resolution=resolution、resolution/number。
    assert!(!calc_expr_is_pure_resolution(
        &parse_resolution_calc("calc(1dppx + 1)").expect("parses structurally")
    ));
    assert!(
        parse_calc("calc(1dppx)").is_none(),
        "shared calc entry stays resolution-closed"
    );
    // 型别表行：`calc(2 * 1dppx)` 型别 resolution（纯门放行）。
    assert!(calc_expr_is_pure_resolution(
        &parse_resolution_calc("calc(2 * 1dppx)").expect("parses")
    ));
    assert!(calc_expr_is_pure_resolution(
        &parse_resolution_calc("calc(1dppx / 2)").expect("parses")
    ));
    // 非法乘法形态（resolution² 无量纲型别）：纯门拒。
    assert!(!calc_expr_is_pure_resolution(
        &parse_resolution_calc("calc(1dppx * 1dppx)").expect("parses structurally")
    ));
    // 大小写不敏感维度字面（INFinity 语料形同口径）。
    assert!(parse_resolution_calc("calc(2X)").is_some(), "x case-insensitive");
}

#[test]
fn test_fold_background_image_set_resolution_serialize() {
    // 端到端 fold_decl_specified("background-image", …)：
    // §10.6 canonical 发射（NaN/±∞ * 1<unit>）、单位归一恒 dppx、幂等、
    // 非 image-set/无 calc 原文保留（fail-closed）。
    let cases = [
        (
            "image-set(url(\"a\") calc(1x * NaN), url(\"b\") 2x)",
            "image-set(url(\"a\") calc(NaN * 1dppx), url(\"b\") 2x)",
        ),
        (
            "image-set(url(\"a\") calc(1dppx * infinity), url(\"b\") 2x)",
            "image-set(url(\"a\") calc(infinity * 1dppx), url(\"b\") 2x)",
        ),
        (
            "image-set(url(\"a\") calc(1dppx * 1/infinity), url(\"b\") 2x)",
            "image-set(url(\"a\") calc(0dppx), url(\"b\") 2x)",
        ),
        (
            "image-set(url(\"a\") calc(1 * max(INFinity*3dppx, 0dppx)), url(\"b\") 2x)",
            "image-set(url(\"a\") calc(infinity * 1dppx), url(\"b\") 2x)",
        ),
        (
            "image-set(url(\"a\") calc(1dppx * clamp(-inFinity, infinity, 10)), url(\"b\") 2x)",
            "image-set(url(\"a\") calc(10dppx), url(\"b\") 2x)",
        ),
        (
            "image-set(url(\"a\") calc(96dpi * NaN), url(\"b\") 2x)",
            "image-set(url(\"a\") calc(NaN * 1dppx), url(\"b\") 2x)",
        ),
    ];
    for (src, want) in cases {
        let got = fold_decl_specified("background-image", src).unwrap_or_else(|| panic!("{src} should fold"));
        assert_eq!(got, want, "{src}");
        // 幂等：折叠产物二次折叠恒等（g45 起 canonicalize 接管 image-set 面
        // ——投影语义恒 Some(canonical)，None passthrough 仅余非图像集面）。
        assert_eq!(
            fold_decl_specified("background-image", &got),
            Some(got.clone()),
            "folded form is canonical (idempotent)"
        );
    }
    // fail-closed 面：非 image-set 原文、混型整值 None、括号未闭合 None。
    assert_eq!(
        fold_decl_specified("background-image", "url(\"a\") calc(1dppx * NaN)"),
        None,
        "non-image-set untouched"
    );
    assert_eq!(
        fold_decl_specified("background-image", "image-set(url(\"a\") calc(1dppx + 1))"),
        None,
        "mixed-type tree keeps original"
    );
    // g45 起 canonicalize 接管 image-set 面：无 calc 形走投影串化恒等
    //（Some(canonical)），None passthrough 仅余非图像集面。
    assert_eq!(
        fold_decl_specified("background-image", "image-set(url(\"a\") 2x)"),
        Some("image-set(url(\"a\") 2x)".to_string()),
        "no-calc form projects canonically"
    );
    // 多字节 URL 前缀不越界（char boundary 安全）。
    assert_eq!(
        fold_decl_specified(
            "background-image",
            "image-set(url(\"图.png\") calc(1dppx * NaN), url(\"b\") 2x)"
        ),
        Some("image-set(url(\"图.png\") calc(NaN * 1dppx), url(\"b\") 2x)".to_string()),
        "multibyte url prefix safe"
    );
}

// ── g41 渐变声明值 canonical 串化（css-images-4 §serializing-gradients）──

#[test]
fn test_gradient_specified_canonical_reorder() {
    // 配置前置、`in <method>` 后置（两种输入序归一同一 canonical）。
    assert_eq!(
        canon("linear-gradient(in lab 30deg, red, blue)").as_deref(),
        Some("linear-gradient(30deg in lab, red, blue)")
    );
    assert_eq!(
        canon("linear-gradient(30deg in lab, red, blue)").as_deref(),
        Some("linear-gradient(30deg in lab, red, blue)"),
        "already-canonical stays (idempotent)"
    );
    assert_eq!(
        canon("linear-gradient(in lab to right bottom, red, blue)").as_deref(),
        Some("linear-gradient(to right bottom in lab, red, blue)"),
        "corner word order preserved as-written"
    );
    // conic：from/at 配置前置，方法词贪心消费（含 hue 法）。
    assert_eq!(
        canon("conic-gradient(in hsl decreasing hue from 30deg, red, blue)").as_deref(),
        Some("conic-gradient(from 30deg in hsl decreasing hue, red, blue)")
    );
    assert_eq!(
        canon("conic-gradient(in hsl increasing hue at right center, red, blue)").as_deref(),
        Some("conic-gradient(at right center in hsl increasing hue, red, blue)")
    );
    // radial：配置原文前置（FIXME: 4-token 位置 `at left 10px top 50em` 走
    // parse_position_pair 仅 1-2 token 缺口，归 gradient-position 刀，不在本切片）。
    assert_eq!(
        canon("radial-gradient(in hwb at right center, red, blue)").as_deref(),
        Some("radial-gradient(at right center in hwb, red, blue)")
    );
    assert_eq!(
        canon("radial-gradient(in hwb 50px, red, blue)").as_deref(),
        Some("radial-gradient(50px in hwb, red, blue)")
    );
}

#[test]
fn test_gradient_specified_method_redundancy_and_alias() {
    // 冗余省略：站型隐含缺省法（legacy 站 → srgb；predefined 站 → oklab）。
    assert_eq!(
        canon("linear-gradient(in srgb, red, blue)").as_deref(),
        Some("linear-gradient(red, blue)"),
        "srgb + legacy stops omitted"
    );
    assert_eq!(
        canon("linear-gradient(in oklab, color(srgb 1 0 0), blue)").as_deref(),
        Some("linear-gradient(color(srgb 1 0 0), blue)"),
        "oklab + predefined stops omitted"
    );
    assert_eq!(
        canon("linear-gradient(in oklab, red, blue)").as_deref(),
        Some("linear-gradient(in oklab, red, blue)"),
        "oklab + legacy stops kept"
    );
    assert_eq!(
        canon("linear-gradient(in srgb 30deg, color(srgb 1 0 0), blue)").as_deref(),
        Some("linear-gradient(30deg in srgb, color(srgb 1 0 0), blue)"),
        "srgb + predefined stops kept"
    );
    // shorter hue 缺省省略、非缺省 hue 法保留。
    assert_eq!(
        canon("linear-gradient(in hsl shorter hue, red, blue)").as_deref(),
        Some("linear-gradient(in hsl, red, blue)")
    );
    assert_eq!(
        canon("linear-gradient(to right in lch longer hue, red, blue)").as_deref(),
        Some("linear-gradient(to right in lch longer hue, red, blue)")
    );
    // xyz → xyz-d65 别名展开（css-color-4 §9.1）。
    assert_eq!(
        canon("linear-gradient(in xyz, red, blue)").as_deref(),
        Some("linear-gradient(in xyz-d65, red, blue)")
    );
    assert_eq!(
        canon("linear-gradient(in display-p3, red, blue)").as_deref(),
        Some("linear-gradient(in display-p3, red, blue)"),
        "wide-gamut canonical text preserved"
    );
}

#[test]
fn test_gradient_specified_passthrough_faces() {
    // 未识别空间 → None passthrough（渲染回退语义不变，R2288）。
    assert_eq!(canon("linear-gradient(in bogus, red, blue)"), None);
    // 非渐变面整值 passthrough（url/none/多层混合/文法 invalid）。
    assert_eq!(canon("none"), None);
    assert_eq!(canon("url(a.png)"), None);
    assert_eq!(canon("linear-gradient(red, blue), url(a.png)"), None);
    assert_eq!(
        canon("linear-gradient(, red, blue)"),
        None,
        "invalid gradient passthrough (A-knife rejects later)"
    );
    assert_eq!(canon("light-dark(url(a), url(b))"), None);
    // 多层全渐变逐层串化。
    assert_eq!(
        canon("linear-gradient(in srgb, red, blue), linear-gradient(red, blue)").as_deref(),
        Some("linear-gradient(red, blue), linear-gradient(red, blue)")
    );
}

#[test]
fn test_gradient_specified_identity_and_whitespace() {
    // 无方法既有 canonical 形恒等（当前 raw echo 通过面零回归前提）。
    assert_eq!(
        canon("linear-gradient(red, blue)").as_deref(),
        Some("linear-gradient(red, blue)")
    );
    assert_eq!(
        canon("linear-gradient(30deg, red, 50%, blue)").as_deref(),
        Some("linear-gradient(30deg, red, 50%, blue)"),
        "interpolation hint stop preserved"
    );
    assert_eq!(
        canon("linear-gradient(to right, red, blue)").as_deref(),
        Some("linear-gradient(to right, red, blue)")
    );
    // 空白归一：连续空白折叠单空格、顶层逗号归一 `, `。
    assert_eq!(
        canon("linear-gradient(  red ,  blue )").as_deref(),
        Some("linear-gradient(red, blue)")
    );
    assert_eq!(
        canon("linear-gradient(red,blue)").as_deref(),
        Some("linear-gradient(red, blue)")
    );
}

#[test]
fn test_fold_background_image_gradient_canonical_dispatch() {
    // g41 单点接线：fold_decl_specified background-image 分派 = 渐变 canonical
    // 串化（写面四站 + mutation replay 三站共享消费）→ image-set calc 折叠回落。
    assert_eq!(
        fold_decl_specified("background-image", "linear-gradient(in lab 30deg, red, blue)").as_deref(),
        Some("linear-gradient(30deg in lab, red, blue)")
    );
    // image-set 面回落 g40 折叠臂（canonicalize None → fold_image_set_specified）。
    assert_eq!(
        fold_decl_specified("background-image", "image-set(url(\"a\") calc(1dppx * NaN))").as_deref(),
        Some("image-set(url(\"a\") calc(NaN * 1dppx))")
    );
    // 非渐变非 image-set 面 None 原文。
    assert_eq!(fold_decl_specified("background-image", "url(a.png)"), None);
}

#[test]
fn test_g42_radial_head_canonical_and_size_only_parse() {
    // css-images-4 §serializing-gradients：`ellipse <length-percentage>{2}` 双长度形
    // 省略形状关键字（g42 driving: gradient-interpolation-method-valid）。
    assert_eq!(
        canon("radial-gradient(ellipse 50% 40em, red, blue)").as_deref(),
        Some("radial-gradient(50% 40em, red, blue)")
    );
    // ellipse + 关键字 size（非双长度）不省略。
    assert_eq!(
        canon("radial-gradient(ellipse closest-side, red, blue)").as_deref(),
        Some("radial-gradient(ellipse closest-side, red, blue)")
    );
    // ellipse + 双长度 + at 位置：仅省略 ellipse，余配置原样。
    assert_eq!(
        canon("radial-gradient(ellipse 50px 40px at 25% 30%, red, blue)").as_deref(),
        Some("radial-gradient(50px 40px at 25% 30%, red, blue)")
    );
    // circle 单长度：ending shape 由单长度隐含，canonical 省略 `circle`
    // （engine part04 computed oracle `circle 50px` → `50px`）。
    assert_eq!(
        canon("radial-gradient(circle 50px, red, blue)").as_deref(),
        Some("radial-gradient(50px, red, blue)")
    );
    // circle + 单长度 + at 位：仅省略 circle，余配置原样。
    assert_eq!(
        canon("radial-gradient(circle 50px at 25% 30%, red, blue)").as_deref(),
        Some("radial-gradient(50px at 25% 30%, red, blue)")
    );
    // circle + 关键字 size（非单长度半径）不省略。
    assert_eq!(
        canon("radial-gradient(circle closest-side, red, blue)").as_deref(),
        Some("radial-gradient(circle closest-side, red, blue)")
    );
    // size-only 纯长度首参（无 shape 关键字）解析为 size 配置（computed 语料
    // `radial-gradient(50px in lab, …)` oracle 面）。
    let g = parse_gradient("radial-gradient(50px, red, blue)").expect("size-only radial must parse");
    let GradientValue::Radial(r) = &g else {
        panic!("expected radial, got {g:?}");
    };
    assert_eq!(r.size, RadialSize::Length(LengthValue::Px(50.0)));
    assert_eq!(r.specified.as_ref().and_then(|s| s.head.as_deref()), Some("50px"));
    // 双长度 size-only（无 ellipse 关键字）同样解析，head 原样（canonical 不加
    // 关键字）。
    let g2 = parse_gradient("radial-gradient(50% 40em, red, blue)").expect("two-length size-only must parse");
    let GradientValue::Radial(r2) = &g2 else {
        panic!("expected radial, got {g2:?}");
    };
    assert_eq!(r2.specified.as_ref().and_then(|s| s.head.as_deref()), Some("50% 40em"));
}

#[test]
fn test_g42_position_edge_offset_pairs() {
    // css-values-4 §position 缘偏移对（4-token）：`at left 10px top 50em`。
    // computed/valid 语料 driving（conic/radial `at left Npx top Nem` 形）。
    let g = parse_gradient("conic-gradient(at left 10px top 50em, red, blue)").expect("4-token position must parse");
    let GradientValue::Conic(c) = &g else {
        panic!("expected conic, got {g:?}");
    };
    assert_eq!(c.position_x, LengthValue::Px(10.0));
    assert_eq!(c.position_y, LengthValue::Em(50.0));
    assert_eq!(
        canon("conic-gradient(at left 10px top 50em, red, blue)").as_deref(),
        Some("conic-gradient(at left 10px top 50em, red, blue)"),
        "as-written head passthrough"
    );
    // 3-token 缘偏移（对 + 裸关键字）：csswg#2140 后全禁（g48 driving:
    // gradient-position-invalid `at left 4px top` 等 8 案 oracle，g42 旧钉
    // 按旧容错模型记过，此处翻转为 None）。
    assert!(
        parse_gradient("radial-gradient(at left 10px top, red, blue)").is_none(),
        "3-token 混搭形必须拒收（csswg#2140）"
    );
}

// g48：gradient `at` 位置子句文法位 + canonical 序（css-values-4 §position，
// csswg#2140 后行为；oracle 全取自 tests/wpt-runner/wpt-data/css/css-images/
// parsing/gradient-position-{invalid,valid,computed}.html）。
#[test]
fn test_g48_gradient_position_grammar_and_canonical() {
    // invalid 组（#2140 弃的混搭形）：V 前导 + 偏移、3 值对 + 裸关键字、
    // 对 + center 混用。
    for bad in [
        "radial-gradient(at top 0px, red, blue)",
        "radial-gradient(at left 4px top, red, blue)",
        "radial-gradient(at right top 5px, red, blue)",
        "radial-gradient(at bottom 7% left, red, blue)",
        "radial-gradient(at bottom right 8%, red, blue)",
        "radial-gradient(at center left 1px, red, blue)",
        "radial-gradient(at right 3% center, red, blue)",
    ] {
        assert!(parse_background_image(bad).is_none(), "legacy 混搭形必须拒收：{bad}");
    }
    // canonical 指定值：双裸关键字/双偏移对 V 前导 → H V 重排。
    assert_eq!(
        canonicalize_background_image_specified("radial-gradient(at bottom 10% right 20%, red, blue)"),
        Some("radial-gradient(at right 20% bottom 10%, red, blue)".to_string())
    );
    assert_eq!(
        canonicalize_background_image_specified("radial-gradient(at bottom right, red, blue)"),
        Some("radial-gradient(at right bottom, red, blue)".to_string())
    );
    assert_eq!(
        canonicalize_background_image_specified("radial-gradient(at center left, red, blue)"),
        Some("radial-gradient(at left center, red, blue)".to_string())
    );
    // 标准序 as-written 保形（css-images-4 serializing-gradients + soundness 集）。
    for asis in [
        "radial-gradient(at 10%, red, blue)",
        "radial-gradient(at right 40%, red, blue)",
        "radial-gradient(at 40px top, red, blue)",
        "radial-gradient(at center 50px, red, blue)",
        "radial-gradient(at right 30% top 60px, red, blue)",
        "conic-gradient(at left top, red, blue)",
    ] {
        assert_eq!(
            canonicalize_background_image_specified(asis),
            Some(asis.to_string()),
            "标准序 as-written：{asis}"
        );
    }
    // conic V 前导双裸关键字同重排。
    assert_eq!(
        canonicalize_background_image_specified("conic-gradient(at top left, red, blue)"),
        Some("conic-gradient(at left top, red, blue)".to_string())
    );
    // 4 值缘偏移对解析折叠：right/bottom 百分比偏移 100−x（指定值文本保形，
    // 折算只发生在 resolve 侧 pair 模型）。
    let g = parse_gradient("radial-gradient(at right 30% top 60px, red, blue)").expect("4 值对必须解析");
    let GradientValue::Radial(r) = &g else {
        panic!("expected radial, got {g:?}");
    };
    assert_eq!(r.position_x, LengthValue::Percentage(70.0));
    assert_eq!(r.position_y, LengthValue::Px(60.0));
    // 1 值裸垂直关键字 → y=该值 x=center；1 值 lp → x=该值 y=center。
    let g1 = parse_gradient("radial-gradient(at top, red, blue)").expect("1 值必须解析");
    let GradientValue::Radial(r1) = &g1 else {
        panic!("expected radial, got {g1:?}");
    };
    assert_eq!(r1.position_x, LengthValue::Percentage(50.0));
    assert_eq!(r1.position_y, LengthValue::Percentage(0.0));
    let g2 = parse_gradient("radial-gradient(at 10%, red, blue)").expect("1 值 lp 必须解析");
    let GradientValue::Radial(r2) = &g2 else {
        panic!("expected radial, got {g2:?}");
    };
    assert_eq!(r2.position_x, LengthValue::Percentage(10.0));
    assert_eq!(r2.position_y, LengthValue::Percentage(50.0));
}

#[test]
fn test_g42_interpolation_space_model_identity() {
    // g42：hsl/hwb/xyz-d50/xyz-d65 模型身份保留（computed 序列化保真）；渲染端
    // 映射仍回退 Srgb（engine paint map_interpolation 臂，R2288 口径不变）。
    let g = parse_gradient("linear-gradient(in hsl longer hue, red, blue)").unwrap();
    let GradientValue::Linear(l) = &g else {
        panic!("expected linear, got {g:?}");
    };
    assert_eq!(l.interpolation.space, ColorInterpolationSpace::Hsl);
    assert_eq!(l.interpolation.hue, ColorHueMethod::Longer);
    let g2 = parse_gradient("linear-gradient(in xyz-d50, red, blue)").unwrap();
    let GradientValue::Linear(l2) = &g2 else {
        panic!("expected linear, got {g2:?}");
    };
    assert_eq!(l2.interpolation.space, ColorInterpolationSpace::XyzD50);
    // canonical 文本行为不变（xyz 别名展开、shorter 缺省省略）。
    assert_eq!(
        canon("linear-gradient(in xyz, red, blue)").as_deref(),
        Some("linear-gradient(in xyz-d65, red, blue)")
    );
    assert_eq!(
        canon("linear-gradient(in hwb shorter hue, red, blue)").as_deref(),
        Some("linear-gradient(in hwb, red, blue)")
    );
    // display-p3 等余 wide-gamut 仍归一 Srgb（身份保留 defer）。
    let g3 = parse_gradient("linear-gradient(in display-p3, red, blue)").unwrap();
    let GradientValue::Linear(l3) = &g3 else {
        panic!("expected linear, got {g3:?}");
    };
    assert_eq!(l3.interpolation.space, ColorInterpolationSpace::Srgb);
}

#[test]
fn test_g43_malformed_in_clause_rejects_gradient() {
    // g43（css-images-4 文法）：`in` 子句一旦出现必须携带合法
    // <color-interpolation-method>——极坐标缺 `hue` 后缀 / `in` 后倒置配置 /
    // 未知空间均整渐变拒收（此前宽松降级为无方法渐变接受）。
    for css in [
        "linear-gradient(in hsl longer, red, blue)",
        "linear-gradient(in hsl shorter, red, blue)",
        "linear-gradient(in hsl increasing, red, blue)",
        "linear-gradient(to right in hsl decreasing, red, blue)",
        "linear-gradient(in to right, red, blue)",
        "linear-gradient(in 45deg, red, blue)",
        "linear-gradient(in bogus, red, blue)",
        "conic-gradient(in from 90deg, red, blue)",
        "radial-gradient(in bogus, red, blue)",
    ] {
        assert!(parse_gradient(css).is_none(), "malformed in-clause must reject: {css}");
    }
    // 合法形零误伤：完整 hue 法 / 纯空间词仍 parse 成功。
    assert!(parse_gradient("linear-gradient(in hsl longer hue, red, blue)").is_some());
    assert!(parse_gradient("linear-gradient(in oklab, red, blue)").is_some());
    assert!(parse_gradient("conic-gradient(from 90deg in oklab, red, blue)").is_some());
}

#[test]
fn test_g43_background_image_decl_invalid_judge() {
    // g43 写面拒收判定：渐变前缀 + parse 失败 → invalid；非渐变面/合法渐变恒 false。
    let bad = [
        "linear-gradient(lab lab, red, blue)",
        "linear-gradient(hsl shorter, red, blue)",
        "linear-gradient(red, blue, lab)",
        "linear-gradient(, red, blue)",
        "linear-gradient(45deg in, black, transparent)",
        "conic-gradient(in from 90deg, black, transparent)",
    ];
    for css in bad {
        assert!(
            background_image_decl_invalid(css),
            "gradient-prefixed parse-fail must judge invalid: {css}"
        );
    }
    let ok = [
        "linear-gradient(red, blue)",
        "linear-gradient(in oklab, red, blue)",
        "radial-gradient(50px in lab, red, blue)",
        "none",
        "url(a.png)",
    ];
    for css in ok {
        assert!(
            !background_image_decl_invalid(css),
            "valid/non-gradient must not judge invalid: {css}"
        );
    }
    // 多层：任一层渐变 invalid → 整值拒；全 valid / 渐变+url 混合 → false。
    assert!(background_image_decl_invalid(
        "url(a.png), linear-gradient(lab lab, red, blue)"
    ));
    assert!(!background_image_decl_invalid("linear-gradient(red, blue), url(a.png)"));
    // canonical 串化对 invalid 形保持 None（passthrough 语义不变，拒收在回调哨兵层）。
    assert_eq!(canon("linear-gradient(, red, blue)"), None);
}

// g44 色标文法位约束（css-images-4 §color-stop-syntax）：hint 只允许夹在两色标之间、
// 空段非法、尾 hint 悬挂非法；单色标表合法（css-images-4 放宽，非 css-images-3 {2,}）。
// driving: wpt css-images gradient/color-stops-parsing.html（33 形 × 6 渐变函数，
// 页面 parse 期望逐形镜像）。
#[test]
fn test_g44_color_stops_parsing_page_forms() {
    // 页面 invalid 10 形——六函数全拒收（repeating/conic 变体同文法）。
    let invalid = [
        "",
        "black, 25%",
        "black, invalid",
        "black, , white",
        "black, white, 75%",
        "black, 25% 50%, white",
        "black, 25%, 50%, white",
        "black 10% 25% 50%, white",
        ",black, white",
        "0%, black, white",
    ];
    // 页面 valid 23 形中代表面——单色标、unitless 0 位置、hint 单插、连续 hint 交替
    //（`15%`/`60%` 各夹两 stop 间）、双位置、kitchen sink calc。六函数全接受。
    let valid = [
        "black",
        "black 0%",
        "black, white",
        "black 0, white",
        "black 0%, white",
        "black 0%, white 100%",
        "black, green, white",
        "black 0%, green 50%, white 100%",
        "black 50%, green 10%, white 100%",
        "black, 25%, white",
        "black 0%, 25%, white 100%",
        "black 0%, 15%, green 50%, 60%, white 100%",
        "black 0% 50%, white",
        "black 0% 50%, white 50% 100%",
        "black 0% 50%, green 25% 75%, white 50% 100%",
        "black 0% calc(100% / 5), 25%, green 30% 60%, calc(100% * 3 / 4), white calc(100% - 20%) 100%",
    ];
    for f in [
        "linear-gradient",
        "repeating-linear-gradient",
        "radial-gradient",
        "repeating-radial-gradient",
        "conic-gradient",
        "repeating-conic-gradient",
    ] {
        for s in invalid {
            assert_eq!(canon(&format!("{f}({s})")), None, "{f}({s}) 应拒收（页面 parse:false）");
        }
        for s in valid {
            assert!(
                canon(&format!("{f}({s})")).is_some(),
                "{f}({s}) 应接受（页面 parse:true）"
            );
        }
    }
    // 页面 lots-of-stops 形（500 段 stop/hint 交替单插）接受——hint 文法位约束
    // 不误杀合法交替。
    let mut long = String::from("linear-gradient(");
    for x in 0..500 {
        long.push_str(&format!(
            "white {}%, {}%, ",
            f64::from(x) / 500.0,
            f64::from(2 * x + 1) / 1000.0
        ));
    }
    long.push_str("black)");
    assert!(canon(&long).is_some(), "500-stop 交替 hint 长表应接受");
}

// g45 image-set 指定值 canonical 串化 + 拒收（css-images-4 §image-set-nota）：
// driving: wpt css-images image-set/image-set-parsing.html（66 canonical 形 +
// 48 拒收形）与 image-set-computed.sub.html 支持面（36 形）——页面期望逐形镜像。
#[test]
fn test_g45_image_set_specified_page_forms() {
    // ── canonical 串化（页面 serialization 应为 canonical 断言）──
    // url 引号化 + -webkit- 前缀落标准形（css-images-4 #deprecated parse 期别名）。
    assert_eq!(
        canon("image-set(url(example.png) 1x)"),
        Some("image-set(url(\"example.png\") 1x)".to_string())
    );
    assert_eq!(
        canon("-webkit-image-set(url(example.png) 1x)"),
        Some("image-set(url(\"example.png\") 1x)".to_string())
    );
    // 字符串图像 → url() 双引号。
    assert_eq!(
        canon("image-set('example.jpg' 1x)"),
        Some("image-set(url(\"example.jpg\") 1x)".to_string())
    );
    // 多选项混合 + 字符串图像。
    assert_eq!(
        canon("image-set(url(example.png) 1x, 'example.png' 2x)"),
        Some("image-set(url(\"example.png\") 1x, url(\"example.png\") 2x)".to_string())
    );
    // 明文分辨率原文保形（指定面不做单位归一）。
    assert_eq!(
        canon("image-set(url(example.png) 1dpcm, 'example.png' 2x)"),
        Some("image-set(url(\"example.png\") 1dpcm, url(\"example.png\") 2x)".to_string())
    );
    // 缺省分辨率补 1x（页面 `image-set(url(foo))` 组）。
    assert_eq!(
        canon("image-set(url(foo))"),
        Some("image-set(url(\"foo\") 1x)".to_string())
    );
    assert_eq!(
        canon("image-set(url(foo), url(bar))"),
        Some("image-set(url(\"foo\") 1x, url(\"bar\") 1x)".to_string())
    );
    assert_eq!(
        canon("image-set(url(foo) 1x, url(bar), url(baz) 2x)"),
        Some("image-set(url(\"foo\") 1x, url(\"bar\") 1x, url(\"baz\") 2x)".to_string())
    );
    // calc 字面折叠（dppx 基归一；dpcm ×2.54/96 语料 oracle 形）。
    assert_eq!(
        canon("image-set(url(\"example.png\") calc(2x * 3))"),
        Some("image-set(url(\"example.png\") calc(6dppx))".to_string())
    );
    assert_eq!(
        canon("image-set(url(\"example.png\") calc(96dpi * 2))"),
        Some("image-set(url(\"example.png\") calc(2dppx))".to_string())
    );
    assert_eq!(
        canon("image-set(url(\"example.png\") calc(1dpcm * 96/2.54))"),
        Some("image-set(url(\"example.png\") calc(1dppx))".to_string())
    );
    assert_eq!(
        canon("image-set(url(\"example.png\") calc(1 * 96dpi))"),
        Some("image-set(url(\"example.png\") calc(1dppx))".to_string())
    );
    assert_eq!(
        canon("image-set(url(\"example.png\") calc(-1 * 1x))"),
        Some("image-set(url(\"example.png\") calc(-1dppx))".to_string())
    );
    assert_eq!(
        canon("image-set(url(\"example.png\") calc(1x + -1x))"),
        Some("image-set(url(\"example.png\") calc(0dppx))".to_string())
    );
    assert_eq!(
        canon("image-set(url(\"example.png\") calc(1dppx * sign(10px)))"),
        Some("image-set(url(\"example.png\") calc(1dppx))".to_string())
    );
    // 非纯树 calc 原文保形（sibling-index()/长度 sign 不折叠）。
    assert_eq!(
        canon("image-set(url(\"example.png\") calc(1dppx * sibling-index()))"),
        Some("image-set(url(\"example.png\") calc(1dppx * sibling-index()))".to_string())
    );
    assert_eq!(
        canon("image-set(url(\"example.png\") calc(1dppx * sign(1em - 10px)))"),
        Some("image-set(url(\"example.png\") calc(1dppx * sign(1em - 10px)))".to_string())
    );
    // 零分辨率字面保形。
    assert_eq!(
        canon("image-set(url(\"example.png\") 0x)"),
        Some("image-set(url(\"example.png\") 0x)".to_string())
    );
    assert_eq!(
        canon("image-set(url(\"example.png\") 0dpcm)"),
        Some("image-set(url(\"example.png\") 0dpcm)".to_string())
    );
    // type()：重引号双引号 + canonical 序（resolution 前、type 后）。
    assert_eq!(
        canon("image-set(url(example.png) type('image/png'))"),
        Some("image-set(url(\"example.png\") 1x type(\"image/png\"))".to_string())
    );
    assert_eq!(
        canon("image-set(url(example.png) type('image/png') 1x)"),
        Some("image-set(url(\"example.png\") 1x type(\"image/png\"))".to_string())
    );
    assert_eq!(
        canon("image-set(url(\"example.png\") 1x type('image/jpeg'))"),
        Some("image-set(url(\"example.png\") 1x type(\"image/jpeg\"))".to_string())
    );
    // type() 转义 round-trip（`a\"` 原文保形）。
    assert_eq!(
        canon("image-set(url(\"x\") 1x type(\"a\\\"\"))"),
        Some("image-set(url(\"x\") 1x type(\"a\\\"\"))".to_string())
    );
    // 渐变选项（g41-g44 canonical 复用）+ 前缀剥除。
    assert_eq!(
        canon("-webkit-image-set(linear-gradient(black, white) 1x)"),
        Some("image-set(linear-gradient(black, white) 1x)".to_string())
    );
    assert_eq!(
        canon("-webkit-image-set(linear-gradient(red) 1x)"),
        Some("image-set(linear-gradient(red) 1x)".to_string())
    );
    // calc-infinity-nan 语料回归守卫（§10.6 NaN canonical，接管后行为恒等）。
    assert_eq!(
        canon("image-set(url(\"\") calc(1x * NaN))"),
        Some("image-set(url(\"\") calc(NaN * 1dppx))".to_string())
    );
    // parse 面放行（CSS.supports → apply 链门）。
    assert!(parse_background_image("image-set(url(example.png) 1x)").is_some());
    assert!(parse_background_image("-webkit-image-set(url(\"example.png\") 1x)").is_some());
    // dppx 折算（image-set-computed oracle：dpi ÷96、dpcm ×2.54/96）。
    match parse_background_image("image-set(url(a.png) 48dpi)") {
        Some(crate::values::BackgroundImageValue::ImageSet(is)) => match &is.options[0].resolution {
            Some(crate::values::ImageSetResolution::Plain { dppx, .. }) => {
                assert_eq!(*dppx, 0.5, "48dpi → 0.5dppx");
            }
            other => panic!("48dpi 应为 Plain 分辨率，得 {other:?}"),
        },
        other => panic!("48dpi image-set 应解析，得 {other:?}"),
    }
    match parse_background_image("image-set(url(a.png) 2400dpcm)") {
        Some(crate::values::BackgroundImageValue::ImageSet(is)) => match &is.options[0].resolution {
            Some(crate::values::ImageSetResolution::Plain { dppx, .. }) => {
                assert_eq!(*dppx, 63.5, "2400dpcm → 63.5dppx（语料 oracle 因子）");
            }
            other => panic!("2400dpcm 应为 Plain 分辨率，得 {other:?}"),
        },
        other => panic!("2400dpcm image-set 应解析，得 {other:?}"),
    }

    // ── 拒收形（页面 should-not-set 24 形；standard/-webkit- 双前缀同拒）──
    let invalid = [
        "image-set(url(\"example.png\") -1x)",
        "-webkit-image-set(url(\"example.png\") -20x)",
        "image-set(url(\"example.png\") -3dppx)",
        "image-set(url(\"example.png\") -96dpi)",
        "-webkit-image-set(url(\"example.png\") -113dpcm)",
        "image-set(none, url(example.png) 1x)",
        "image-set()",
        "image-set('example.jpeg' 92pid url(example.png) 1x)",
        "image-set(url(example.png) 1x url(example.jpeg))",
        "image-set(url(example.png) 1x 2x)",
        "image-set(url(\"example.png\") 1invalidResUnit)",
        "image-set(url(\"example.png\") calc(3 * 4))",
        "image-set(url(\"example.png\") calc(2 - 1))",
        "image-set(url(\"example.png\") calc(2x - 1))",
        "image-set(url(\"example.png\") calc(1 + 4dpi))",
        "image-set(url(example.png) type(image/png))",
        "image-set(url(example.png) type('image/png') type('image/png'))",
        "image-set(url(example.png) type('image/png' 'image/png'))",
        "image-set(url(example.png) type(url('image/png')))",
        "image-set(url(example.png) 1xtype('image/png'))",
        "image-set(type('image/png') url(example.png) 1x)",
        "image-set(image-set(url(example.png) 1x) 2x)",
        "image-set(image(image-set(url(example.png) 1x)) 2x)",
    ];
    for v in &invalid {
        assert_eq!(canon(v), None, "{v} 应拒收（页面 should-not-set）");
        assert!(
            crate::values::background_image_decl_invalid(v),
            "{v} 应判 invalid（写面拒收哨兵）"
        );
    }
    // 渐变拒收哨兵回归守卫（g43 面）：渐变前缀 + 文法 invalid。
    assert!(crate::values::background_image_decl_invalid(
        "linear-gradient(black, 25%)"
    ));
    assert!(!crate::values::background_image_decl_invalid("url(a.png)"));
    assert!(!crate::values::background_image_decl_invalid("none"));
}

#[test]
fn test_g45_image_set_specified_canonical_page_forms() {
    // image-set-parsing.html 指定面 canonical oracle 逐形镜像（g45）：
    // url 引号化、字符串图像 url 化、`-webkit-` 别名落标准形、缺省分辨率补
    // `1x`、明文分辨率原文保形、calc 字面折叠 `calc(<n>dppx)`、type() 重引号
    // 置后、渐变选项 g41 canonical 复用。
    let cases = [
        // url 引号化 + webkit 前缀剥除。
        ("image-set(url(example.png) 1x)", "image-set(url(\"example.png\") 1x)"),
        (
            "-webkit-image-set(url(example.png) 1x)",
            "image-set(url(\"example.png\") 1x)",
        ),
        // 字符串图像 → url()。
        ("image-set('example.jpg' 1x)", "image-set(url(\"example.jpg\") 1x)"),
        // 多选项混合形态。
        (
            "image-set(url(example.png) 1x, 'example.png' 2x)",
            "image-set(url(\"example.png\") 1x, url(\"example.png\") 2x)",
        ),
        (
            "image-set('example.jpeg' 222dpi, url(example.png) 3.5x)",
            "image-set(url(\"example.jpeg\") 222dpi, url(\"example.png\") 3.5x)",
        ),
        // 缺省分辨率补 1x。
        ("image-set(url(foo))", "image-set(url(\"foo\") 1x)"),
        (
            "image-set(url(foo), url(bar))",
            "image-set(url(\"foo\") 1x, url(\"bar\") 1x)",
        ),
        (
            "image-set(url(foo) 1x, url(bar), url(baz) 2x)",
            "image-set(url(\"foo\") 1x, url(\"bar\") 1x, url(\"baz\") 2x)",
        ),
        // 明文分辨率原文保形（指定面不做单位归一）。
        (
            "-webkit-image-set(url(\"example.png\") 1dppx)",
            "image-set(url(\"example.png\") 1dppx)",
        ),
        (
            "-webkit-image-set(url(\"example.png\") 1dpi)",
            "image-set(url(\"example.png\") 1dpi)",
        ),
        (
            "-webkit-image-set(url(\"example.png\") 1dpcm)",
            "image-set(url(\"example.png\") 1dpcm)",
        ),
        (
            "-webkit-image-set(url(\"example.png\") 0x)",
            "image-set(url(\"example.png\") 0x)",
        ),
        (
            "-webkit-image-set(url(\"example.png\") 0dpcm)",
            "image-set(url(\"example.png\") 0dpcm)",
        ),
        // calc 字面树折叠 dppx 基（语料 dpcm 折算因子 ×2.54/96 仓库约定）。
        (
            "-webkit-image-set(url(\"example.png\") calc(2x * 3))",
            "image-set(url(\"example.png\") calc(6dppx))",
        ),
        (
            "image-set(url(\"example.png\") calc(96dpi * 2))",
            "image-set(url(\"example.png\") calc(2dppx))",
        ),
        (
            "image-set(url(\"example.png\") calc(1dpcm * 96/2.54))",
            "image-set(url(\"example.png\") calc(1dppx))",
        ),
        (
            "image-set(url(\"example.png\") calc(1 * 96dpi))",
            "image-set(url(\"example.png\") calc(1dppx))",
        ),
        (
            "-webkit-image-set(url(\"example.png\") calc(-1 * 1x))",
            "image-set(url(\"example.png\") calc(-1dppx))",
        ),
        (
            "image-set(url(\"example.png\") calc(1x + -1x))",
            "image-set(url(\"example.png\") calc(0dppx))",
        ),
        (
            "-webkit-image-set(url(\"example.png\") calc(1dppx * sign(10px)))",
            "image-set(url(\"example.png\") calc(1dppx))",
        ),
        // 静态不可折叠 calc 原文保形。
        (
            "-webkit-image-set(url(\"example.png\") calc(1dppx * sibling-index()))",
            "image-set(url(\"example.png\") calc(1dppx * sibling-index()))",
        ),
        (
            "-webkit-image-set(url(\"example.png\") calc(1dppx * sign(1em - 10px)))",
            "image-set(url(\"example.png\") calc(1dppx * sign(1em - 10px)))",
        ),
        // type()：引号归一双引号 + canonical 序（分辨率前置）。
        (
            "image-set(url(example.png) type('image/png'))",
            "image-set(url(\"example.png\") 1x type(\"image/png\"))",
        ),
        (
            "image-set(url(example.png) type('image/png') 1x)",
            "image-set(url(\"example.png\") 1x type(\"image/png\"))",
        ),
        (
            "image-set(url(example.png) 1x type('image/jpeg'))",
            "image-set(url(\"example.png\") 1x type(\"image/jpeg\"))",
        ),
        // type() 串内转义原文保形回放。
        (
            "-webkit-image-set(url(\"x\") 1x type(\"a\\\"\"))",
            "image-set(url(\"x\") 1x type(\"a\\\"\"))",
        ),
        // 渐变选项：webkit 前缀剥除 + g41 canonical 复用。
        (
            "-webkit-image-set(linear-gradient(black, white) 1x)",
            "image-set(linear-gradient(black, white) 1x)",
        ),
        (
            "-webkit-image-set(repeating-radial-gradient(red, blue 25%) 1x)",
            "image-set(repeating-radial-gradient(red, blue 25%) 1x)",
        ),
        (
            "-webkit-image-set(url(\"example.png\") 1x type(\"image/png\"))",
            "image-set(url(\"example.png\") 1x type(\"image/png\"))",
        ),
    ];
    for (input, expected) in &cases {
        assert_eq!(
            crate::values::canonicalize_background_image_specified(input).as_deref(),
            Some(*expected),
            "input: {input}"
        );
    }
}

#[test]
fn test_g45_image_set_invalid_page_forms_rejected() {
    // image-set-parsing.html invalid 24 形（standard + `-webkit-` 双前缀同拒，
    // 镜像代表面）——`background_image_decl_invalid` 真（拒写哨兵）、
    // canonicalize None（不接管 invalid 面）。
    let invalid_values = [
        "image-set(url(\"example.png\") -20x)",
        "image-set(none, url(example.png) 1x)",
        "image-set()",
        "image-set('example.jpeg' 92pid url(example.png) 1x)",
        "image-set(url(example.png) 1x url(example.jpeg))",
        "image-set(url(example.png) 1x 2x)",
        "image-set(url(\"example.png\") 1invalidResUnit)",
        "image-set(url(\"example.png\") calc(3 * 4))",
        "image-set(url(\"example.png\") calc(2 - 1))",
        "image-set(url(\"example.png\") calc(2x - 1))",
        "image-set(url(\"example.png\") calc(1 + 4dpi))",
        "image-set(url(\"example.png\") -1x)",
        "image-set(url(\"example.png\") -96dpi)",
        "image-set(url(example.png) type(image/png))",
        "image-set(url(example.png) type('image/png') type('image/png'))",
        "image-set(url(example.png) type('image/png' 'image/png'))",
        "image-set(url(example.png) type(url('image/png')))",
        "image-set(url(example.png) 1xtype('image/png'))",
        "image-set(type('image/png') url(example.png) 1x)",
        "image-set(image-set(url(\"example.png\") 1x) 2x)",
        "image(image-set(url(\"example.png\") 1x) 2x)",
        // webkit 前缀别名同拒。
        "-webkit-image-set(url(\"example.png\") -3dppx)",
        "-webkit-image-set(url(example.png) type('image/png') 1x 2x)",
        "-webkit-image-set()",
    ];
    for v in &invalid_values {
        assert!(
            crate::values::background_image_decl_invalid(v),
            "decl_invalid must be true: {v}"
        );
    }
    // 合法面不误拒：image-set 子串撞 url 文件名等。
    assert!(!crate::values::background_image_decl_invalid(
        "url(\"image-set(x).png\")"
    ));
    assert!(!crate::values::background_image_decl_invalid(
        "image-set(url(\"example.png\") 1x)"
    ));
}

// g46：calc 负分辨率存储形回读刀（image-set-computed `calc(-1 * 1x)` → `0dppx`
// 链修复）——calc 内一元负号维度字面保族重写 `0dppx - x` 后纯 Resolution 维度
// 门可达，canonical 存储形 `calc(-1dppx)` 求值期再解析不再丢属性。
#[test]
fn test_g46_negative_calc_resolution_roundtrip() {
    use crate::values::parse_extended_visual::parse_image_set_value;
    // 折叠层：负维度字面与负乘积形同基折叠。
    assert_eq!(
        crate::values::serialize_math::fold_resolution_typed("-1dppx"),
        Some(Some(-1.0))
    );
    assert_eq!(
        crate::values::serialize_math::fold_resolution_typed("-1 * 1x"),
        Some(Some(-1.0))
    );
    // 原始形 parse + 拒收判定通过（写面接受）。
    assert!(parse_background_image("image-set(url('http://127.0.0.1:8000/example.png') calc(-1 * 1x))").is_some());
    assert!(!background_image_decl_invalid(
        "image-set(url('http://127.0.0.1:8000/example.png') calc(-1 * 1x))"
    ));
    // canonical 存储形（`calc(-1dppx)`）回读再解析——g45 前丢属性 "none" 的根因点。
    assert!(parse_background_image("image-set(url(\"http://127.0.0.1:8000/example.png\") calc(-1dppx))").is_some());
    // 指定值 canonical 投影保持（calc 折叠形发射）。
    assert_eq!(
        canonicalize_background_image_specified("image-set(url('http://127.0.0.1:8000/example.png') calc(-1 * 1x))"),
        Some("image-set(url(\"http://127.0.0.1:8000/example.png\") calc(-1dppx))".to_string())
    );
    // 语义分界（css-values-4 §10.1）：字面 `calc(0 - 1dppx)` number−resolution
    // 混型仍 invalid——保族重写只对一元负号臂生效，不放宽混型门。
    assert_eq!(crate::values::serialize_math::fold_resolution_typed("0 - 1dppx"), None);
    // content `<image>` 域（css-content-3 content-list）：image-set 单实现点复用，
    // 192dpi Plain 保形 + dppx 2.0；渐变选项缺省分辨率 None。
    let c = parse_content("image-set(url('http://{{host}}/example.png') 192dpi, linear-gradient(black, white) 1x)")
        .expect("content image-set must parse");
    match c {
        ContentValue::ImageSet(is) => {
            assert_eq!(is.options.len(), 2);
            assert!(matches!(*is.options[0].image, BackgroundImageValue::Url(_)));
            match &is.options[0].resolution {
                Some(ImageSetResolution::Plain { text, dppx }) => {
                    assert_eq!(text, "192dpi");
                    assert_eq!(*dppx, 2.0);
                }
                other => panic!("expected plain 192dpi, got {other:?}"),
            }
            assert!(matches!(&is.options[0].mime, None));
            assert!(matches!(&*is.options[1].image, BackgroundImageValue::Gradient(_)));
            match &is.options[1].resolution {
                Some(ImageSetResolution::Plain { text, dppx }) => {
                    assert_eq!(text, "1x");
                    assert_eq!(*dppx, 1.0);
                }
                other => panic!("expected plain 1x, got {other:?}"),
            }
        }
        other => panic!("expected ImageSet, got {other:?}"),
    }
    // `-webkit-` 别名 content 同剥除。
    assert!(matches!(
        parse_content("-webkit-image-set(url(a.png) 1x)"),
        Some(ContentValue::ImageSet(_))
    ));
    // content 负字面分辨率仍拒收（g45 文法位不变）。
    assert_eq!(parse_content("image-set(url(a.png) -1x)"), None);
    // filter() 图像函数内层接受 image-set（`<image>` 语法域）。
    assert!(matches!(
        parse_content("filter(image-set(url(a.png) 2x))"),
        Some(ContentValue::Filtered { .. })
    ));
    // content 串化单实现点：parse_image_set_value 与 background-image 层臂同源。
    assert!(parse_image_set_value("image-set(url(a.png) 1x)").is_some());
    assert_eq!(parse_image_set_value("url(a.png)"), None);
}

// 刀 k38459：CSS number/integer 词元文法钉（css-syntax-3 §consume a number）。
// Rust f64 宽收而 CSS 拒的尾点形是 flex-grow-invalid `1.` 钉面根因。
#[test]
fn test_parse_css_number_token() {
    // valid 全形（含 valid 语料 canonical 前形）。
    for s in [
        "1", "0", ".0", ".5", "23.4e5", "+.678E9", "-0.5", "1e3", "1E3", "+5", "0.0",
    ] {
        assert!(parse_css_number_token(s).is_some(), "{s} 须受理");
    }
    // Rust parse::<f64> 宽收而 CSS 拒：尾点无数字/指数前小数位空。
    for s in [
        "1.", "5.", "1.e2", ".", "", "NaN", "infinity", "1.5.2", "1s", "10px", "auto", "6 7",
    ] {
        assert!(parse_css_number_token(s).is_none(), "{s} 须拒收");
    }
}

#[test]
fn test_parse_css_integer_token() {
    for s in ["0", "123", "-45", "+5", "1"] {
        assert!(parse_css_integer_token(s).is_some(), "{s} 须受理");
    }
    for s in ["123.45", "1.0", "1.", ".5", "auto", "", "12 3", "order"] {
        assert!(parse_css_integer_token(s).is_none(), "{s} 须拒收");
    }
}
