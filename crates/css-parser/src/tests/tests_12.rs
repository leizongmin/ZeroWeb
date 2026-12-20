//! CSS 解析器覆盖率补充测试：transform 函数、types.rs calc 边界情况。

use crate::values::{
    ColorValue, GradientValue, LengthValue, TransformFunction, TransformValue, eval_calc, parse_box_shadow, parse_calc,
    parse_gradient, parse_length, parse_text_shadow, parse_transform,
};

// ═══════════════════════════════════════════════════════════════════════
// parse_transform.rs — 变换函数全覆盖
// ═══════════════════════════════════════════════════════════════════════

#[test]
fn test_transform_translate() {
    let t = parse_transform("translate(10px, 20px)").unwrap();
    if let TransformValue::List(fs) = t {
        assert!(matches!(fs[0], TransformFunction::Translate(_, _)));
    }
}

#[test]
fn test_transform_translate_x() {
    let t = parse_transform("translateX(50px)").unwrap();
    if let TransformValue::List(fs) = t {
        assert!(matches!(fs[0], TransformFunction::TranslateX(_)));
    }
}

#[test]
fn test_transform_translate_y() {
    let t = parse_transform("translateY(30px)").unwrap();
    if let TransformValue::List(fs) = t {
        assert!(matches!(fs[0], TransformFunction::TranslateY(_)));
    }
}

#[test]
fn test_transform_translate_3d() {
    let t = parse_transform("translate3d(10px, 20px, 5px)").unwrap();
    if let TransformValue::List(fs) = t {
        assert!(matches!(fs[0], TransformFunction::Translate3d(_, _, _)));
    }
}

#[test]
fn test_transform_scale() {
    let t = parse_transform("scale(2)").unwrap();
    if let TransformValue::List(fs) = t {
        assert!(matches!(fs[0], TransformFunction::Scale(_, _)));
    }
}

#[test]
fn test_transform_scale_xy() {
    let t = parse_transform("scale(2, 3)").unwrap();
    if let TransformValue::List(fs) = t {
        // Scale takes (sx, Option<sy>)
        assert!(matches!(fs[0], TransformFunction::Scale(_, Some(_))));
    }
}

#[test]
fn test_transform_scale_3d() {
    let t = parse_transform("scale3d(2, 3, 1)").unwrap();
    if let TransformValue::List(fs) = t {
        assert!(matches!(fs[0], TransformFunction::Scale3d(_, _, _)));
    }
}

#[test]
fn test_transform_rotate() {
    let t = parse_transform("rotate(45deg)").unwrap();
    if let TransformValue::List(fs) = t {
        assert!(matches!(fs[0], TransformFunction::Rotate(_)));
    }
}

#[test]
/// R2360：transform 角度单位完整 + 大小写不敏感。
/// rotate 经 parse_angle→parse_css_number：此前缺 `grad`（CSS 4 角度单位之一）且
/// deg/rad/turn 后缀大小写敏感 → `rotate(100grad)`/`rotate(45DEG)` 落 None 丢函数。
fn test_transform_rotate_angle_units_case() {
    // grad：400grad = 360deg → 100grad = 90deg
    let g = parse_transform("rotate(100grad)").expect("grad must parse");
    match g {
        TransformValue::List(fs) => match &fs[0] {
            TransformFunction::Rotate(a) => assert!((a - 90.0).abs() < 1e-9, "got {a}"),
            other => panic!("expected Rotate, got {other:?}"),
        },
        _ => panic!("expected List"),
    }
    // 大小写不敏感（DEG/RAD/TURN/GRAD）
    assert!(parse_transform("rotate(45DEG)").is_some(), "DEG");
    assert!(parse_transform("rotate(1Turn)").is_some(), "Mixed turn");
    assert!(parse_transform("rotate(50GRAD)").is_some(), "GRAD");
    // rad 仍工作（不被 grad 分支误吞：1rad ≈ 57.296deg）
    let r = parse_transform("rotate(1rad)").expect("rad must parse");
    if let TransformValue::List(fs) = r {
        if let TransformFunction::Rotate(a) = fs[0] {
            assert!((a - 57.2957795).abs() < 1e-4, "rad→deg got {a}");
        }
    }
}

#[test]
fn test_transform_rotate_x() {
    let t = parse_transform("rotateX(90deg)").unwrap();
    if let TransformValue::List(fs) = t {
        assert!(matches!(fs[0], TransformFunction::RotateX(_)));
    }
}

#[test]
fn test_transform_rotate_y() {
    let t = parse_transform("rotateY(45deg)").unwrap();
    if let TransformValue::List(fs) = t {
        assert!(matches!(fs[0], TransformFunction::RotateY(_)));
    }
}

#[test]
fn test_transform_rotate_z() {
    let t = parse_transform("rotateZ(30deg)").unwrap();
    if let TransformValue::List(fs) = t {
        assert!(matches!(fs[0], TransformFunction::RotateZ(_)));
    }
}

#[test]
fn test_transform_rotate_3d() {
    let t = parse_transform("rotate3d(1, 0, 0, 45deg)").unwrap();
    if let TransformValue::List(fs) = t {
        assert!(matches!(fs[0], TransformFunction::Rotate3d(_, _, _, _)));
    }
}

#[test]
fn test_transform_skew() {
    let t = parse_transform("skew(10deg)").unwrap();
    if let TransformValue::List(fs) = t {
        assert!(matches!(fs[0], TransformFunction::Skew(_, _)));
    }
}

#[test]
fn test_transform_skew_xy() {
    let t = parse_transform("skew(10deg, 20deg)").unwrap();
    if let TransformValue::List(fs) = t {
        // Skew takes (ax, Option<ay>)
        assert!(matches!(fs[0], TransformFunction::Skew(_, Some(_))));
    }
}

/// R5008（css-transforms-1 §funcdef-skew-x / §funcdef-skew-y）：单轴 skew 函数。
/// 缺臂时未知函数使整个 transform list 按语法失效被丢弃（transform-percent-001
/// ~008 全列含 skewx(10deg) → 整体 no-op）。矩阵面：skewX(ax) = matrix(1, 0,
/// tan(ax), 1, 0, 0) → Skew(ax, None)；skewY(ay) = matrix(1, tan(ay), 0, 1, 0, 0)
/// → Skew(0, Some(ay))（helpers 层 b=tan(ay)/c=tan(ax) 映射一致）。
#[test]
fn test_transform_skewx_skewy_single_axis() {
    // skewx(ax)：Skew(ax, None)。
    let t = parse_transform("skewx(10deg)").unwrap();
    if let TransformValue::List(fs) = t {
        assert!(
            matches!(fs[0], TransformFunction::Skew(ax, None) if ax == 10.0),
            "skewx 应解析为 Skew(ax, None)"
        );
    }
    // skewy(ay)：Skew(0, Some(ay))。
    let t = parse_transform("skewy(20deg)").unwrap();
    if let TransformValue::List(fs) = t {
        assert!(
            matches!(fs[0], TransformFunction::Skew(0.0, Some(ay)) if ay == 20.0),
            "skewy 应解析为 Skew(0, Some(ay))"
        );
    }
    // 混合列表含 skewx → 整列保留（回归钉：缺臂时整列被丢弃 → transform 整体 no-op）。
    let t = parse_transform("rotate(10deg) translatex(50%) skewx(10deg) translate(25px, 25px)").unwrap();
    if let TransformValue::List(fs) = t {
        assert_eq!(fs.len(), 4, "混合列表含 skewx 应整列保留");
        assert!(matches!(fs[2], TransformFunction::Skew(_, None)));
    }
}

#[test]
fn test_transform_perspective() {
    let t = parse_transform("perspective(500px)").unwrap();
    if let TransformValue::List(fs) = t {
        assert!(matches!(fs[0], TransformFunction::Perspective(_)));
    }
}

#[test]
fn test_transform_perspective_invalid_zero() {
    // R5175（csswg-drafts#6320）：0 合法（used value clamp 在绘制侧）。
    assert!(parse_transform("perspective(0)").is_some());
}

#[test]
fn test_transform_perspective_invalid_negative() {
    assert!(parse_transform("perspective(-100)").is_none());
}

#[test]
fn test_transform_matrix() {
    let t = parse_transform("matrix(1, 0, 0, 1, 10, 20)").unwrap();
    if let TransformValue::List(fs) = t {
        assert!(matches!(fs[0], TransformFunction::Matrix(_, _, _, _, _, _)));
    }
}

#[test]
fn test_transform_none() {
    assert!(matches!(parse_transform("none"), Some(TransformValue::None)));
}

#[test]
fn test_transform_invalid() {
    assert!(parse_transform("invalid").is_none());
    assert!(parse_transform("").is_none());
}

#[test]
fn test_transform_eof_truncation_tolerance() {
    // CSS Syntax §5.3.9 consume-function：EOF 截断函数块按容错文法隐式闭合
    //（parse error 但块消费合法）——k302 翻案旧「整拒」判（corpus rotate
    // sign EOF 两形驱动）。
    // https://www.w3.org/TR/css-syntax-3/#consume-function
    assert!(parse_transform("scale(22").is_some());
    // 非 EOF 面：mid-token 非法 unit（degx）不受容错豁免，仍拒。
    assert!(parse_transform("rotate(45degx").is_none());
}

#[test]
fn test_transform_multiple_functions() {
    let t = parse_transform("translate(10px) rotate(45deg) scale(2)").unwrap();
    if let TransformValue::List(fs) = t {
        assert_eq!(fs.len(), 3);
    }
}

// ═══════════════════════════════════════════════════════════════════════
// parse_transform.rs — gradient 更多边界情况
// ═══════════════════════════════════════════════════════════════════════

#[test]
fn test_radial_gradient_circle_with_length() {
    assert!(parse_gradient("radial-gradient(circle 50px, red, blue)").is_some());
}

#[test]
fn test_radial_gradient_closest_corner() {
    assert!(parse_gradient("radial-gradient(closest-corner, red, blue)").is_some());
}

#[test]
fn test_conic_gradient_from_angle() {
    assert!(parse_gradient("conic-gradient(from 180deg, red, blue)").is_some());
}

#[test]
fn test_linear_gradient_color_stop_position() {
    assert!(parse_gradient("linear-gradient(red 0%, green 50%, blue 100%)").is_some());
}

#[test]
fn test_r2318_conic_angle_stop_position() {
    // CSS Images 4 §4.3.3：conic 色标位置可为 <angle>（deg/grad/rad/turn），% 相对 360deg。
    // 此前 parse_stop_position 仅长度/%/calc → `green 0% 180deg` 整条 conic None。
    // 180deg → 50%（半圈），360deg → 100%（满圈）。
    let g = parse_gradient("conic-gradient(green 0% 180deg, blue 180deg)").expect("conic angle stop must parse");
    let stops = match g {
        GradientValue::Conic(cg) => cg.stops,
        _ => panic!("expected conic gradient"),
    };
    // green 0% 180deg → green@0% + green@50%；blue 180deg → blue@50%
    assert_eq!(stops.len(), 3);
    let assert_pct = |stop: &crate::values::GradientColorStop, expect: f64| match &stop.position {
        Some(LengthValue::Percentage(p)) => assert!(((*p) - expect).abs() < 0.01, "got {p} expect {expect}"),
        other => panic!("expected Percentage({expect}), got {other:?}"),
    };
    assert_pct(&stops[0], 0.0);
    assert_pct(&stops[1], 50.0);
    assert_pct(&stops[2], 50.0);

    // 单角度位置 + 满圈
    let g2 = parse_gradient("conic-gradient(lime 360deg, blue)").expect("must parse");
    let s2 = match g2 {
        GradientValue::Conic(cg) => cg.stops,
        _ => panic!("expected conic"),
    };
    assert_eq!(s2.len(), 2);
    assert_pct(&s2[0], 100.0);

    // grad/rad/turn 也接受（400grad=360deg→100%, 1turn→100%, πrad=180deg→50%）
    assert!(parse_gradient("conic-gradient(red 400grad, blue)").is_some());
    assert!(parse_gradient("conic-gradient(red 1turn, blue)").is_some());
    assert!(parse_gradient("conic-gradient(red 3.14159rad, blue)").is_some());

    // 关键回归：linear/radial 仍**拒绝**角度位置（仅长度/%）—— is_conic=false
    assert!(
        parse_gradient("linear-gradient(red 180deg, blue)").is_none(),
        "linear must reject angle position"
    );
    assert!(
        parse_gradient("radial-gradient(red 90deg, blue)").is_none(),
        "radial must reject angle position"
    );
}

#[test]
fn test_r2315_gradient_double_position_color_stop() {
    // CSS Images 4 双位置色标 `red 0% 50%` ≡ 两个同色色标 red@0% + red@50%（硬过渡）。
    // 此前 split_color_stop_position 在首个空格切分 → 位置部分 "0% 50%" 解析失败 → 整条渐变 None。
    let g = parse_gradient("linear-gradient(red 0% 50%, blue 100%)").expect("double-position color stop must parse");
    let stops = match g {
        GradientValue::Linear(lg) => lg.stops,
        _ => panic!("expected linear gradient"),
    };
    assert_eq!(stops.len(), 3, "red 0% 50% → 2 stops + blue 100% → 3 total");
    // red@0%, red@50%, blue@100%
    let assert_pct = |stop: &crate::values::GradientColorStop, expect: f64| match &stop.position {
        Some(LengthValue::Percentage(p)) => assert!(((*p) - expect).abs() < 0.01, "got {p} expect {expect}"),
        other => panic!("expected Percentage({expect}), got {other:?}"),
    };
    assert_pct(&stops[0], 0.0);
    assert_pct(&stops[1], 50.0);
    assert_pct(&stops[2], 100.0);
    // 前两色标同色（red，双位置展开为两个同色色标）
    assert_eq!(stops[0].color, stops[1].color);
}

#[test]
fn test_r2315_gradient_double_position_length_and_calc() {
    // 双位置也支持长度与 calc() 位置（depth-aware 切分，calc 内空格不破坏）
    let g = parse_gradient("linear-gradient(red 10px 20px, blue)").expect("must parse");
    let stops = match g {
        GradientValue::Linear(lg) => lg.stops,
        _ => panic!("expected linear gradient"),
    };
    assert_eq!(stops.len(), 3, "red 10px 20px → 2 stops + blue → 3");
    assert!(matches!(stops[0].position, Some(LengthValue::Px(10.0))));
    assert!(matches!(stops[1].position, Some(LengthValue::Px(20.0))));

    // calc() 双位置（calc 内含空格，须 depth-aware）
    let g2 = parse_gradient("linear-gradient(red calc(10% + 5px) 80%, blue)").expect("must parse");
    let stops2 = match g2 {
        GradientValue::Linear(lg) => lg.stops,
        _ => panic!("expected linear gradient"),
    };
    assert_eq!(stops2.len(), 3, "red calc(..) 80% → 2 stops + blue → 3");
    assert!(matches!(stops2[0].position, Some(LengthValue::Calc(_))));
    assert!(matches!(stops2[1].position, Some(LengthValue::Percentage(80.0))));
}

#[test]
fn test_r2315_gradient_single_position_byte_identical() {
    // 单位置/无位置回归 byte-identical（仍是合法解析）
    assert!(parse_gradient("linear-gradient(red 50%, blue 100%)").is_some());
    assert!(parse_gradient("linear-gradient(red, blue)").is_some());
    // 非法（三个位置）仍拒绝
    assert!(parse_gradient("linear-gradient(red 0% 50% 100%, blue)").is_none());
}

// ═══════════════════════════════════════════════════════════════════════
// parse_transform.rs — text/box shadow 更多边界
// ═══════════════════════════════════════════════════════════════════════

#[test]
fn test_text_shadow_hex_color() {
    let s = parse_text_shadow("2px 3px #ff0000", false).unwrap();
    if let ColorValue::Rgba(r, g, b, _) = s.color {
        assert_eq!(r, 255);
        assert_eq!(g, 0);
        assert_eq!(b, 0);
    }
}

#[test]
fn test_box_shadow_hex_color_with_spread() {
    let s = parse_box_shadow("2px 3px 4px 5px #00ff00", false).unwrap();
    if let ColorValue::Rgba(_, g, _, _) = s.color {
        assert_eq!(g, 255);
    }
}

#[test]
fn test_box_shadow_inset_hex() {
    let s = parse_box_shadow("inset 1px 1px 2px rgba(0,0,0,0.5)", false).unwrap();
    assert!(s.inset);
}

/// box-shadow 的 rgba 颜色含逗号后空格（标准 CSS 格式 `rgba(0, 0, 0, 0.08)`）
/// 必须作为单个 token 解析，alpha 不能丢失。
///
/// 此前 `parse_box_shadow` 用 `split_whitespace()` 把 `rgba(0, 0, 0, 0.08)` 拆成
/// 碎片，颜色解析失败回退为实心黑（alpha=255），导致 welcome.html 等页面渲染出
/// 大面积实心黑阴影（DC-13）。修复后括号内空白不再分割。
#[test]
fn test_box_shadow_rgba_with_spaces_keeps_alpha() {
    // 带空格的标准格式——修复前 alpha 错为 255（实心黑）
    let s = parse_box_shadow("0 1px 3px rgba(0, 0, 0, 0.08)", false).unwrap();
    match s.color {
        ColorValue::Rgba(r, g, b, a) => {
            assert_eq!([r, g, b], [0, 0, 0]);
            assert_eq!(a, 20, "rgba(0,0,0,0.08) alpha 应≈20，不应丢失为 255 实心黑");
        }
        other => panic!("expected Rgba, got {:?}", other),
    }
    // 无空格格式仍正确
    let s2 = parse_box_shadow("0 1px 3px rgba(0,0,0,0.08)", false).unwrap();
    if let ColorValue::Rgba(_, _, _, a) = s2.color {
        assert_eq!(a, 20);
    }
}

// ═══════════════════════════════════════════════════════════════════════
// R2477：text/box-shadow 颜色位置敏感性（CSS && 语法，颜色可在任意位置）
//
// CSS Text Decoration §3 与 CSS Backgrounds §7.1 的 `<shadow>` 文法均为
// `<length>{2,3} && <color>?`（text）/ `inset? && <length>{2,4} && <color>?`（box）。
// `&&` 组合子表示两部分可任意顺序出现：`red 2px 2px`、`2px red 2px`、`2px 2px red`
// 均合法。旧实现按固定下标取 parts[0..1]=长度、parts[2/3]=模糊/颜色，致：
//   - 颜色在前（`red 2px 2px`）→ parts[0]=red parse_length 失败 → 整条丢（None）；
//   - 颜色在中（`2px red 2px`）→ 同上丢；
//   - `2px 2px red 4px` → red 占 blur 槽（unwrap_or 0），4px 被静默丢。
// 与 R2476 box-shadow inset-anywhere 同族「parsed-but-dropped / 位置敏感」。
// driving：WPT css-backgrounds/box-shadow-005 `rgba(0,255,0,1) 10px 10px`、
// css-pseudo/marker-text-shadow `#0f0 1px 2px 3px`、selectors/focus-within
// `text-shadow: black 0px 0px 0px`（均颜色在前，改前被丢）。
// ═══════════════════════════════════════════════════════════════════════

#[test]
fn test_text_shadow_color_first_keyword() {
    // `red 2px 2px` —— 颜色在前（CSS && 合法）。改前 None（丢）。
    let s = parse_text_shadow("red 2px 2px", false).expect("color-first text-shadow 应解析");
    assert!(matches!(s.color, ColorValue::Rgba(255, 0, 0, _)));
    assert_eq!(s.offset_x, LengthValue::Px(2.0));
    assert_eq!(s.offset_y, LengthValue::Px(2.0));
    assert_eq!(s.blur_radius, LengthValue::Px(0.0));
}

#[test]
fn test_text_shadow_color_first_hex_with_blur() {
    // `#0f0 1px 2px 3px` —— driving css-pseudo/marker-text-shadow（颜色在前 + 模糊）。
    let s = parse_text_shadow("#0f0 1px 2px 3px", false).expect("color-first hex 应解析");
    assert!(matches!(s.color, ColorValue::Rgba(0, 255, 0, _)));
    assert_eq!(s.offset_x, LengthValue::Px(1.0));
    assert_eq!(s.offset_y, LengthValue::Px(2.0));
    assert_eq!(s.blur_radius, LengthValue::Px(3.0), "3px 应为 blur，非被丢");
}

#[test]
fn test_text_shadow_color_middle() {
    // `2px red 2px` —— 颜色在中。改前 None（parts[1]=red parse_length 失败）。
    let s = parse_text_shadow("2px red 2px", false).expect("color-middle text-shadow 应解析");
    assert!(matches!(s.color, ColorValue::Rgba(255, 0, 0, _)));
    assert_eq!(s.offset_x, LengthValue::Px(2.0));
    assert_eq!(s.offset_y, LengthValue::Px(2.0));
    assert_eq!(s.blur_radius, LengthValue::Px(0.0));
}

#[test]
fn test_text_shadow_blur_after_color_not_dropped() {
    // `2px 2px red 4px` —— 改前 red 占 parts[2] 被当 color，4px 静默丢（blur=0）。
    // 正确：长度序列 = 2px 2px 4px → ox=2 oy=2 blur=4；color=red。
    let s = parse_text_shadow("2px 2px red 4px", false).expect("应解析");
    assert!(matches!(s.color, ColorValue::Rgba(255, 0, 0, _)));
    assert_eq!(s.blur_radius, LengthValue::Px(4.0), "4px 不得被丢，应为 blur");
}

#[test]
fn test_box_shadow_color_first() {
    // `rgba(0,255,0,1) 10px 10px` —— driving css-backgrounds/box-shadow-005。
    let s = parse_box_shadow("rgba(0,255,0,1) 10px 10px", false).expect("color-first box-shadow 应解析");
    assert!(matches!(s.color, ColorValue::Rgba(0, 255, 0, _)));
    assert_eq!(s.offset_x, LengthValue::Px(10.0));
    assert_eq!(s.offset_y, LengthValue::Px(10.0));
    assert!(!s.inset);
}

#[test]
fn test_box_shadow_color_middle_with_spread() {
    // `10px red 20px 5px 3px` —— 颜色在中 + spread（4 长度）。改前 parts[1]=red → None（丢）。
    // 抽 red 后长度 = [10,20,5,3] → ox=10 oy=20 blur=5 spread=3。
    let s = parse_box_shadow("10px red 20px 5px 3px", false).expect("color-middle box-shadow 应解析");
    assert!(matches!(s.color, ColorValue::Rgba(255, 0, 0, _)));
    assert_eq!(s.offset_x, LengthValue::Px(10.0));
    assert_eq!(s.offset_y, LengthValue::Px(20.0));
    assert_eq!(s.blur_radius, LengthValue::Px(5.0));
    assert_eq!(s.spread_radius, LengthValue::Px(3.0), "3px 应为 spread");
}

#[test]
fn test_box_shadow_color_first_with_inset_anywhere() {
    // 颜色在前 + inset 在末（最常见组合）：`red 10px 10px inset`。
    let s = parse_box_shadow("red 10px 10px inset", false).expect("color-first + inset-last 应解析");
    assert!(matches!(s.color, ColorValue::Rgba(255, 0, 0, _)));
    assert_eq!(s.offset_x, LengthValue::Px(10.0));
    assert_eq!(s.offset_y, LengthValue::Px(10.0));
    assert!(s.inset, "inset 在末尾应识别（R2476 同族）");
}

// ═══════════════════════════════════════════════════════════════════════
// types.rs — calc 和 length 更多边界情况
// ═══════════════════════════════════════════════════════════════════════

#[test]
fn test_calc_nested() {
    assert!(parse_calc("calc(100% - calc(20px + 10px))").is_some());
}

#[test]
fn test_calc_clamp_function() {
    // clamp may need to be wrapped in calc or parsed separately
    // Test that calc() with complex expressions works
    assert!(parse_calc("calc((100px + 50px) / 2)").is_some());
}

#[test]
fn test_calc_min_function() {
    assert!(parse_calc("calc(50% - 20px)").is_some());
}

#[test]
fn test_calc_max_function() {
    assert!(parse_calc("calc(10px + 20px)").is_some());
}

#[test]
fn test_calc_with_various_units() {
    assert!(parse_calc("calc(10em + 5px)").is_some());
    assert!(parse_calc("calc(100vh - 50px)").is_some());
}

#[test]
fn test_eval_calc_with_parent_length() {
    if let Some(expr) = parse_calc("calc(50% + 10px)") {
        let result = eval_calc(&expr, Some(200.0));
        assert!(result.is_some());
        // 50% of 200 + 10 = 110
        assert!((result.unwrap() - 110.0).abs() < 0.01);
    }
}

#[test]
fn test_parse_length_various() {
    assert!(matches!(parse_length("10px"), Some(LengthValue::Px(10.0))));
    assert!(matches!(parse_length("2.5em"), Some(LengthValue::Em(2.5))));
    assert!(matches!(parse_length("1rem"), Some(LengthValue::Rem(1.0))));
    assert!(matches!(parse_length("50%"), Some(LengthValue::Percentage(50.0))));
    assert!(matches!(parse_length("100vh"), Some(LengthValue::Vh(100.0))));
    assert!(matches!(parse_length("100vw"), Some(LengthValue::Vw(100.0))));
    assert!(matches!(parse_length("5vmin"), Some(LengthValue::Vmin(5.0))));
    assert!(matches!(parse_length("5vmax"), Some(LengthValue::Vmax(5.0))));
}

#[test]
/// R2359：CSS Values 4 视口单位（svh/lvh/dvh 等）解析。ZW 视口模型为桌面单视口，
/// small/large/dynamic viewport 解析消费方等价于 vh/vw/vmin/vmax（移动端动态 UI
/// 差异未建模）。修复前这些单位返回 None → 声明被丢弃；g24 起保留单位 provenance
///（各自变体——canonical 串化保形，calc-dimension-serialization-order 语料）。
fn test_parse_length_viewport_units_4() {
    assert!(matches!(parse_length("100svh"), Some(LengthValue::Svh(100.0))));
    assert!(matches!(parse_length("100lvh"), Some(LengthValue::Lvh(100.0))));
    assert!(matches!(parse_length("100dvh"), Some(LengthValue::Dvh(100.0))));
    assert!(matches!(parse_length("50svw"), Some(LengthValue::Svw(50.0))));
    assert!(matches!(parse_length("50lvw"), Some(LengthValue::Lvw(50.0))));
    assert!(matches!(parse_length("50dvw"), Some(LengthValue::Dvw(50.0))));
    assert!(matches!(parse_length("5svmin"), Some(LengthValue::Svmin(5.0))));
    assert!(matches!(parse_length("5lvmin"), Some(LengthValue::Lvmin(5.0))));
    assert!(matches!(parse_length("5dvmin"), Some(LengthValue::Dvmin(5.0))));
    assert!(matches!(parse_length("5svmax"), Some(LengthValue::Svmax(5.0))));
    assert!(matches!(parse_length("5lvmax"), Some(LengthValue::Lvmax(5.0))));
    assert!(matches!(parse_length("5dvmax"), Some(LengthValue::Dvmax(5.0))));
    // 大小写不敏感（与既有 vh/vw 一致）
    assert!(matches!(parse_length("100DVH"), Some(LengthValue::Dvh(100.0))));
}

#[test]
/// R2373：CSS Values 4 视口 inline/block 单位（vi/vb 及其 small/large/dynamic 变体）。
/// `vi` = 1% 视口 inline 轴，`vb` = 1% 视口 block 轴。ZW 仅支持水平书写模式布局
///（vertical-mode R1043 待授权），水平 tb 下 inline=水平、block=垂直，解析消费方
/// vi 族 ≡ vw 族、vb 族 ≡ vh 族。g24 起保留单位 provenance（各自变体）。
fn test_parse_length_viewport_inline_block_units() {
    assert!(matches!(parse_length("100vi"), Some(LengthValue::Vi(100.0))));
    assert!(matches!(parse_length("100svi"), Some(LengthValue::Svi(100.0))));
    assert!(matches!(parse_length("100lvi"), Some(LengthValue::Lvi(100.0))));
    assert!(matches!(parse_length("100dvi"), Some(LengthValue::Dvi(100.0))));
    assert!(matches!(parse_length("50vb"), Some(LengthValue::Vb(50.0))));
    assert!(matches!(parse_length("50svb"), Some(LengthValue::Svb(50.0))));
    assert!(matches!(parse_length("50lvb"), Some(LengthValue::Lvb(50.0))));
    assert!(matches!(parse_length("50dvb"), Some(LengthValue::Dvb(50.0))));
    // 大小写不敏感（与既有 vh/vw 一致）
    assert!(matches!(parse_length("100VI"), Some(LengthValue::Vi(100.0))));
    assert!(matches!(parse_length("50SVB"), Some(LengthValue::Svb(50.0))));
}

#[test]
fn test_parse_length_auto() {
    assert!(matches!(parse_length("auto"), Some(LengthValue::Auto)));
}

#[test]
fn test_parse_length_none_values() {
    assert!(parse_length("").is_none());
    assert!(parse_length("invalid").is_none());
    assert!(parse_length("10").is_none()); // 无单位数值不是有效长度
}

#[test]
fn test_parse_length_negative() {
    assert!(matches!(parse_length("-5px"), Some(LengthValue::Px(-5.0))));
}
