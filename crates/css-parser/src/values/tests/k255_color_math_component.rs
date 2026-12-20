// k255 色函数 math 分量臂钉（css-values-4 §10.8 数学函数可用于 <number>|
// <percentage> 分量槽＋§comp-func clamp none 实参语义；§percentage-value sign
// 内 % 不可消解整计算 invalid）。通道＝parse_color 单点（CSS.supports decl_supported
// 探针站＋样式表级联两通道同源）；shim k254 写门边界镜像——legacy 逗号形只收
// calc( 包裹（裸 math 拒零漂移），alpha 槽不扩（FIXME 挂账）。

use super::super::*;

fn rgb(v: &str) -> Option<(u8, u8, u8, u8)> {
    match parse_color(v) {
        Some(ColorValue::Rgba(r, g, b, a)) => Some((r, g, b, a)),
        _ => None,
    }
}

/// s1：clamp-color-computed plain 现代形 6 键（CSS.supports 前置门语料原文）。
/// none 恒等语义：min/max 忽略 none 实参、clamp MIN/MAX 位省界（VAL 位 none 拒
/// 由 n1 钉）。
#[test]
fn test_k255_clamp_plain_modern_forms() {
    assert_eq!(rgb("rgb(clamp(10, 20, 30) 0 0)"), Some((20, 0, 0, 255)));
    assert_eq!(rgb("rgb(clamp(none, 30, 33) 0 0)"), Some((30, 0, 0, 255)));
    assert_eq!(rgb("rgb(clamp(none, 33, 30) 0 0)"), Some((30, 0, 0, 255)));
    assert_eq!(rgb("rgb(clamp(30, 33, none) 0 0)"), Some((33, 0, 0, 255)));
    assert_eq!(rgb("rgb(clamp(33, 30, none) 0 0)"), Some((33, 0, 0, 255)));
    assert_eq!(rgb("rgb(clamp(none, 30, none) 0 0)"), Some((30, 0, 0, 255)));
}

/// s2：legacy 逗号形 calc 包裹分量（css-values-3 语料：calc-rgb-percent-001
/// 样式表通道 expected rgb(51,51,51)＋calc-in-color-001 整数形）。
#[test]
fn test_k255_legacy_calc_wrapped_forms() {
    assert_eq!(
        rgb("rgb(calc(5% + 15%), calc(40% / 2), calc(5% * 4))"),
        Some((51, 51, 51, 255))
    );
    assert_eq!(
        rgb("rgb(calc(0), calc(255 + 0), calc(140 - 139 - 1))"),
        Some((0, 255, 0, 255))
    );
}

/// s3：现代形 calc 包裹分量（number 域＋depth-0 '/' 斜杠判别——calc 内除号
/// 不作 alpha 分隔）＋% 型 math 分量（%±%、%×标量同型百分比运算基准消去，
/// 100 合成基折 0-255 域）。
#[test]
fn test_k255_modern_calc_forms() {
    assert_eq!(rgb("rgb(calc(10) 0 0)"), Some((10, 0, 0, 255)));
    assert_eq!(rgb("rgb(calc(10 / 2) 0 0)"), Some((5, 0, 0, 255)));
    assert_eq!(rgb("rgb(calc(5% + 15%) 40% 0)"), Some((51, 102, 0, 255)));
    // math 主分量＋plain slash alpha（alpha 槽不扩 math——仍走 plain 文法）。
    assert_eq!(rgb("rgb(clamp(10, 20, 30) 0 0 / 0.5)"), Some((20, 0, 0, 128)));
}

/// s4：±∞ 钳制（§10.6 IEEE 除零 ±∞；分量域钳 0-255 与 R34xx 溢出口径同式）。
#[test]
fn test_k255_infinity_clamps() {
    assert_eq!(rgb("rgb(calc(1 / 0) 0 0)"), Some((255, 0, 0, 255)));
    assert_eq!(rgb("rgb(calc(0 - 1 / 0) 0 0)"), Some((0, 0, 0, 255)));
}

/// r1：既有文法零漂移（plain/legacy/%/none/slash alpha 形逐字锚）。
#[test]
fn test_k255_plain_forms_undrifted() {
    assert_eq!(rgb("rgb(10, 20, 30)"), Some((10, 20, 30, 255)));
    assert_eq!(rgb("rgb(0% 100% 0%)"), Some((0, 255, 0, 255)));
    assert_eq!(rgb("rgb(none 0 0)"), Some((0, 0, 0, 255)));
    assert_eq!(rgb("rgb(20 0 0 / 0.5)"), Some((20, 0, 0, 128)));
    assert_eq!(rgb("rgba(10, 20, 30, 0.5)"), Some((10, 20, 30, 128)));
}

/// n1：invalid 语料 14 形在色槽恒拒（none VAL 位/算术内 none/-none/abs/sign/
/// progress 内 none——§comp-func none 仅 min/max 实参与 clamp MIN/MAX 位合法）。
#[test]
fn test_k255_none_position_negatives() {
    for v in [
        "rgb(clamp(10, -none, 20) 0 0)",
        "rgb(clamp(10, none, 20) 0 0)",
        "rgb(clamp(10, 15 + none, 20) 0 0)",
        "rgb(clamp(none + 10, 15, 20) 0 0)",
        "rgb(clamp(none / 10, 15, 20) 0 0)",
        "rgb(clamp(-none, 15, 20) 0 0)",
        "rgb(clamp(-none, -none, -none) 0 0)",
        "rgb(clamp(10, abs(none), 20) 0 0)",
        "rgb(clamp(10, 15, abs(none)) 0 0)",
        "rgb(clamp(10, abs(none + 15), 20) 0 0)",
        "rgb(clamp(10, sign(none), 20) 0 0)",
        "rgb(clamp(10, sign(none + 1), 20) 0 0)",
        "rgb(clamp(10, progress(none, none, none), 20) 0 0)",
        "rgb(clamp(10, progress(none + 1, none + 1, none + 1), 20) 0 0)",
    ] {
        assert_eq!(rgb(v), None, "must reject: {v}");
    }
}

/// n2：型别/边界负形——长度混入（§10.5 型表 number/percentage 槽拒 <length>）、
/// sign 内 %（§percentage-value 整计算 invalid）、混维度 %±px、legacy 裸 math
/// （shim k254 写门边界镜像）、% 乘积指数族（%² 非 percentage 型）。
#[test]
fn test_k255_type_negatives() {
    for v in [
        "rgb(clamp(10, 20, 30px) 0 0)",
        "rgb(calc(sign(50%) * 1) 0 0)",
        "rgb(calc(10px + 5%) 0 0)",
        "rgb(clamp(10, 20, 30), 0, 0)",
        "rgb(calc(5% * 20%) 0 0)",
    ] {
        assert_eq!(rgb(v), None, "must reject: {v}");
    }
}

/// n3：NaN 拒（§10.6 0/0=NaN；CSS 数值须有限——R34xx NaN SyntaxError 同口径）。
#[test]
fn test_k255_nan_rejects() {
    assert_eq!(rgb("rgb(calc(0 / 0) 0 0)"), None);
    assert_eq!(rgb("rgb(clamp(0, calc(0 * infinity), 0) 0 0)"), None);
}
