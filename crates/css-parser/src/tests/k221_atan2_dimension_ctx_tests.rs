//! k221 atan2 实参维度 ctx 刀钉测：atan2 实参时间维度开窗（css-values-4
//! §10.6 <time> 属同族维度族）＋rotate 槽 eval 默认基准（ex/ch/视口，
//! 对称 ±X 同单位对角度与基准值无关）。WPT css-values 桶
//! acos-asin-atan-atan2-computed/serialize 语料 ex/ch/vh/vw/s/ms 7F＋
//! `atan2(1s, 1000ms)` serialize 2F 驱动。

use crate::values::{MathFoldKind, TransformFunction, fold_math_specified, parse_individual_rotate};

fn rot_deg(v: &str) -> Option<f64> {
    match parse_individual_rotate(v, None, None) {
        Some(TransformFunction::RotateZ(a)) => Some(a),
        _ => None,
    }
}

#[test]
fn k221_atan2_time_dimension_args() {
    // §10.6 atan2(Y, X) 同族维度含 <time>：共享 calc 入口 allow_time=false
    // 拒 time 原子，仅 Atan2 实参跨度内开窗；对称形任意正基准 135deg，
    // 非对称跨单位形按 1s=1000ms 同量比值 45deg。
    assert!((rot_deg("atan2(1s, -1s)").expect("time 实参应解析") - 135.0).abs() < 1e-9);
    assert!((rot_deg("atan2(1ms, -1ms)").expect("ms 实参应解析") - 135.0).abs() < 1e-9);
    assert!((rot_deg("atan2(1s, 1000ms)").expect("跨单位 time 实参应解析") - 45.0).abs() < 1e-9);
    // 开窗仅限 Atan2：共享 calc 入口 time 原子照拒、单参 trig time 照拒。
    assert!(parse_individual_rotate("calc(1s + 1s)", None, None).is_none());
    assert!(parse_individual_rotate("acos(1s)", None, None).is_none());
}

#[test]
fn k221_atan2_font_viewport_eval_basis() {
    // eval 层默认基准（k221）：ex/ch（16px 约定 ×0.5=8px）＋vh/vw
    // （runner 默认视口 800×600）；对称 ±X 同单位对角度与基准值无关，
    // 仅受「能求值」门控。混合 vh+px 形同角。
    assert!((rot_deg("atan2(1ex, -1ex)").expect("ex 实参应求值") - 135.0).abs() < 1e-9);
    assert!((rot_deg("atan2(1ch, -1ch)").expect("ch 实参应求值") - 135.0).abs() < 1e-9);
    assert!((rot_deg("atan2(1vh, -1vh)").expect("vh 实参应求值") - 135.0).abs() < 1e-9);
    assert!((rot_deg("atan2(1vw, -1vw)").expect("vw 实参应求值") - 135.0).abs() < 1e-9);
    assert!((rot_deg("atan2(1vh + 0px, -1vh + 0px)").expect("混合形应求值") - 135.0).abs() < 1e-9);
    // px 基线（k220 E1 回退守卫）。
    assert!((rot_deg("atan2(1px, -1px)").expect("px 基线") - 135.0).abs() < 1e-9);
    // vh 属 <length>（css-values-4 §6.2 视口百分比长度），atan2(1vh, 1px)
    // (length,length) 型合法——E-B 后按 800×600 基准 1vh=6px 求值 80.54deg
    //（WPT 参考视口同口径）。
    assert!((rot_deg("atan2(1vh, 1px)").expect("vh×px length 族应求值") - 80.53767779197439).abs() < 1e-6);
    // 型别门照拒：number×维度混型。
    assert!(parse_individual_rotate("atan2(2, 1px)", None, None).is_none());
}

#[test]
fn k221_atan2_time_serialize_fold() {
    // §10.11 specified 折叠：parse 门放开后 `atan2(1s, 1000ms)` 自然折叠
    // `calc(45deg)`（Time 叶 eval ctx 无关，types.rs Time 臂）。
    assert_eq!(
        fold_math_specified("atan2(1s, 1000ms)", MathFoldKind::Angle),
        Some("calc(45deg)".to_string())
    );
    assert_eq!(
        fold_math_specified("atan2(1s, -1s)", MathFoldKind::Angle),
        Some("calc(135deg)".to_string())
    );
}
