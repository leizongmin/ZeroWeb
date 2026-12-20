//! k224 exp-log serialize 刀钉面：log 求值域门翻转（css-values-4 §10.9
//! log(0) = -∞、log(<0) = NaN，§10.10 非有限合法——Asin/Acos 无门形口径）
//! ＋log(A, B) 两参底数形展开树（Div(Log(A), Log(B))，零 enum/eval 改动）。
//! WPT exp-log-serialize `calc(log(0))` 2F（opacity verbatim＋transform 写面
//! 拒）＋exp-log-compute `log(10, 10)` 族语料驱动。

use crate::values::{MathFoldKind, fold_decl_specified, fold_math_specified, parse_transform};

#[test]
fn k224_log_zero_infinity_fold() {
    // §10.9：log(0) = -∞（number 位裸形 `calc(-infinity)`）；transform 槽写面
    // parse_finite_number_math 走同一 eval 门，翻转即双槽落地。
    assert_eq!(
        fold_math_specified("calc(log(0))", MathFoldKind::Number),
        Some("calc(-infinity)".to_string())
    );
    assert_eq!(
        fold_math_specified("calc(log(0) + 1)", MathFoldKind::Number),
        Some("calc(-infinity)".to_string())
    );
    assert_eq!(
        fold_decl_specified("opacity", "calc(log(0))"),
        Some("calc(-infinity)".to_string())
    );
    assert_eq!(
        fold_decl_specified("transform", "scale(calc(log(0)))"),
        Some("scale(calc(-infinity))".to_string())
    );
    assert!(parse_transform("scale(calc(log(0)))").is_some());
    // log(<0) = NaN（§10.10 合法非 invalid，序列化 `calc(NaN)`）。
    assert_eq!(
        fold_math_specified("calc(log(-1))", MathFoldKind::Number),
        Some("calc(NaN)".to_string())
    );
}

#[test]
fn k224_two_arg_log_base_expansion() {
    // §10.9 log(A, B) = log(A)/log(B)：展开树复用 Div 求值臂。
    assert_eq!(
        fold_math_specified("calc(log(10, 10))", MathFoldKind::Number),
        Some("calc(1)".to_string())
    );
    assert_eq!(
        fold_math_specified("calc(log(e, e))", MathFoldKind::Number),
        Some("calc(1)".to_string())
    );
    assert_eq!(
        fold_math_specified("calc(log(8, 2))", MathFoldKind::Number),
        Some("calc(3)".to_string())
    );
    assert_eq!(
        fold_math_specified("calc(log(1, e))", MathFoldKind::Number),
        Some("calc(0)".to_string())
    );
    assert_eq!(
        fold_math_specified("calc(log(0, 10))", MathFoldKind::Number),
        Some("calc(-infinity)".to_string())
    );
    assert!(parse_transform("scale(calc(log(8, 2)))").is_some());
}

#[test]
fn k224_log_finite_and_neighbors_unchanged() {
    // 有限形防回退：ln 精度、exp 独立域、sqrt 既有形。
    let ln10 = fold_math_specified("calc(log(10))", MathFoldKind::Number).unwrap();
    assert!(ln10.starts_with("calc(2.30258"), "{ln10}");
    assert_eq!(
        fold_math_specified("calc(exp(0))", MathFoldKind::Number),
        Some("calc(1)".to_string())
    );
    assert_eq!(
        fold_math_specified("calc(log(1))", MathFoldKind::Number),
        Some("calc(0)".to_string())
    );
    assert_eq!(
        fold_math_specified("calc(sqrt(1))", MathFoldKind::Number),
        Some("calc(1)".to_string())
    );
    assert!(parse_transform("scale(calc(exp(0)))").is_some());
}
