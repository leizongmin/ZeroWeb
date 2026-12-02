//! k222 非有限 serialize 刀钉面：±Infinity transform 槽 specified 级放行
//! （§10.10，parse_angle_or_math 拒收门翻案对齐 fold 层已翻案口径）＋
//! % 叶标量核证 100% 基准（0 基准把 `∞ * 1%` 0-乘成 NaN 的型别失真翻案）。
//! WPT calc-infinity-nan-serialize-angle 8F ＋ -serialize-length 2F 语料驱动。

use crate::values::{MathFoldKind, fold_decl_specified, fold_math_specified, parse_individual_rotate, parse_transform};

#[test]
fn k222_infinite_angle_specified_acceptance() {
    // §10.10：±∞ 求值结果 specified 级合法非 invalid（serialize
    // `calc(infinity * 1deg)` canonical；used/computed 期 censor 由消费面
    // 承担）。8 个 WPT F 形全放行。
    for v in [
        "rotate(calc(1deg * infinity))",
        "rotate(calc(1deg * -infinity))",
        "rotate(calc(1deg * iNFinIty))",
        "rotate(calc(1deg * (infinity + infinity)))",
        "rotate(calc(1deg * (-infinity + -infinity)))",
        "rotate(calc(1deg * infinity * infinity))",
        "rotate(calc(1deg * -infinity * -infinity))",
        "rotate(calc(1 * max(INFinity*3deg, 0deg)))",
    ] {
        assert!(parse_transform(v).is_some(), "{v} 应解析放行");
    }
    // 既有 passing 形防回退：NaN、inf/inf、0×inf、clamp 混合、1/inf 有限形。
    for v in [
        "rotate(calc(1deg * NaN))",
        "rotate(calc(1deg * infinity / infinity))",
        "rotate(calc(1deg * 0 * infinity))",
        "rotate(calc(1deg * (infinity - infinity)))",
        "rotate(calc(1deg * clamp(-INFINITY*20deg, 0deg, infiniTY*10deg)))",
        "rotate(calc(1deg * clamp(-inFinity, infinity, 10)))",
        "rotate(calc(1deg * 1/infinity))",
    ] {
        assert!(parse_transform(v).is_some(), "{v} 既有放行形须保持");
    }
    // individual rotate 共享同一 parse_angle_or_math 门，随刀同口径。
    assert!(parse_individual_rotate("calc(1deg * infinity)", None, None).is_some());
    // 有限形照常解析（非有限门不殃及常规路径）。
    assert!(parse_transform("rotate(calc(1deg))").is_some());
    assert!(parse_transform("rotate(calc(2deg * 3))").is_some());
}

#[test]
fn k222_percent_scalar_nonfinite_type_preservation() {
    // % 叶树 100% 参考核证：`1% × ±∞` 型别保真（0 基准 0×∞=NaN 失真翻案），
    // `1% × NaN` 仍 NaN。有限 % 式（50%×2、100%+50%）常规折叠口径不变。
    assert_eq!(
        fold_decl_specified("width", "calc(1% * infinity)"),
        Some("calc(infinity * 1%)".to_string())
    );
    assert_eq!(
        fold_decl_specified("width", "calc(1% * -infinity)"),
        Some("calc(-infinity * 1%)".to_string())
    );
    assert_eq!(
        fold_decl_specified("width", "calc(1% * NaN)"),
        Some("calc(NaN * 1%)".to_string())
    );
    // 混合 %/px 树 inf−inf=NaN 型别两基准恒等（P2F 表面对质钉面）。
    assert_eq!(
        fold_decl_specified("width", "calc(infinity * 1px - infinity * 1%)"),
        Some("calc(NaN * 1px)".to_string())
    );
    assert_eq!(
        fold_decl_specified("width", "calc(infinity * 1px - max(infinity * 1%, 0%))"),
        Some("calc(NaN * 1px)".to_string())
    );
    // px 基线（既有放行形）＋有限 % 折叠防回退。
    assert_eq!(
        fold_decl_specified("width", "calc(1px * infinity)"),
        Some("calc(infinity * 1px)".to_string())
    );
    assert_eq!(
        fold_decl_specified("width", "calc(50% * 2)"),
        Some("calc(100%)".to_string())
    );
    assert_eq!(
        fold_decl_specified("width", "calc(100% + 50%)"),
        Some("calc(150%)".to_string())
    );
}

#[test]
fn k222_progress_basis_independent_finite_fold_unchanged() {
    // progress % 相对消解（basis 无关有限形）：scalar_value ①级无 ctx 求值
    // 必须先行——参考基准分支不得拦截（recon progress-serialize 4P2F 判例，
    // 100% 基准误滤有限标量返 face 回归）。
    assert_eq!(
        fold_decl_specified("opacity", "progress(1%, (10% - 10%), 100%)"),
        Some("calc(0.01)".to_string())
    );
    assert_eq!(
        fold_decl_specified("opacity", "progress(no-clamp 1%, (10% - 10%), 100%)"),
        Some("calc(0.01)".to_string())
    );
    assert_eq!(
        fold_decl_specified("transform", "scale(progress(1%, (10% - 10%), 100%))"),
        Some("scale(calc(0.01))".to_string())
    );
    assert_eq!(
        fold_decl_specified("transform", "scale(progress(no-clamp 1%, (10% - 10%), 100%))"),
        Some("scale(calc(0.01))".to_string())
    );
}

#[test]
fn k222_infinite_serialize_readback_forms() {
    // 读面 canonical 串（写面放行后 readback 目标形态）＋Time 槽同族核证。
    assert_eq!(
        fold_decl_specified("transform", "rotate(calc(1deg * infinity))"),
        Some("rotate(calc(infinity * 1deg))".to_string())
    );
    assert_eq!(
        fold_decl_specified("transform", "rotate(calc(1deg * -infinity))"),
        Some("rotate(calc(-infinity * 1deg))".to_string())
    );
    assert_eq!(
        fold_decl_specified("transform", "rotate(calc(1deg * NaN))"),
        Some("rotate(calc(NaN * 1deg))".to_string())
    );
    assert_eq!(
        fold_math_specified("calc(1s * infinity)", MathFoldKind::Time),
        Some("calc(infinity * 1s)".to_string())
    );
}
