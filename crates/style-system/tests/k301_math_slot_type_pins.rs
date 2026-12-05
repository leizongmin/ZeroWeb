//! k301 math 函数槽位 type 校验钉测——validate 写面判决全表＋apply 链拒收面。
//!
//! 根因面：math 函数在槽位（angle/length/hue）的型别校验缺失——
//! percentage-without-context 五案（sign(50%) 类 % 叶无解析语境）＋
//! minmax-angle-invalid 四案（聚合函数 number-result 不享受文法位 unitless
//! 宽容）＋hypot-pow-sqrt-invalid 两案（<length> 槽 number 结果拒）此前
//! 白名单外放行 store 即 Fail。修复＝①transform 白名单链聚合串级复裁
//!（css-parser [`angle_slot_aggregate_math_valid`]）＋②白名单外五属性
//! math 形前置域门（[`math_slot_domain_value_valid`]）＋③apply 链三站
//! % 叶/number-result 拒收门。
//!
//! 语料钉面：<https://drafts.csswg.org/css-values-4/#percentage-value>、
//! <https://drafts.csswg.org/css-values-4/#comp-func>、
//! <https://drafts.csswg.org/css-values-4/#calc-type-checking>。

use zero_style_system::property::apply::{apply_property_value, validate_decl_value};

/// (prop, value, WPT 期望 valid)——11 失败案形＋合法对照＋普查绿案形＋
/// 串级判据补充形全表。validate 层全表断言。
const PINS: &[(&str, &str, bool)] = &[
    // —— 11 失败案形（invalid 拒收）
    ("font-style", "oblique calc(sign(50%) * 1deg)", false),
    ("filter", "hue-rotate(calc(sign(50%) * 1deg))", false),
    ("offset-rotate", "calc(sign(50%) * 1deg)", false),
    ("offset-path", "ray(calc(sign(50%) * 1deg))", false),
    ("color", "hsl(calc(sign(50%) * 1deg) 82% 43%)", false),
    ("transform", "rotate(min(0))", false),
    ("transform", "rotate(min(1deg, 0))", false),
    ("transform", "rotate(max(0))", false),
    ("transform", "rotate(max(1deg, 0))", false),
    ("outline-offset", "hypot(1, 2)", false),
    ("outline-offset", "pow(1, 2)", false),
    // —— 合法对照形（过杀防回退）
    ("font-style", "oblique calc(10deg + 5deg)", true),
    ("filter", "hue-rotate(calc(45deg + 10deg))", true),
    ("offset-rotate", "calc(45deg + 10deg)", true),
    ("color", "hsl(calc(10deg + 20deg) 82% 43%)", true),
    ("transform", "rotate(min(0deg, 90deg))", true),
    ("transform", "rotate(max(1deg, 2deg))", true),
    ("outline-offset", "hypot(3px, 4px)", true),
    ("outline-offset", "calc(10px + 5px)", true),
    ("transform", "rotate(calc(min(1) * 1deg))", true),
    ("transform", "rotate(calc(45))", true),
    // —— 普查绿案形（域门零漂移——语料实证案形）
    ("outline-offset", "calc(3rem + 4vw)", true),
    ("font-style", "oblique calc(6 * 20deg)", true),
    ("font-style", "oblique calc(10grad + 5deg)", true),
    ("font-style", "oblique calc(sign(1rem - 1px) * 10deg)", true),
    ("font-style", "oblique calc(50deg)", true),
    ("color", "hsla(calc(10deg + 20deg), 82%, 43%)", true),
    ("color", "hsl(calc(45) 82% 43%)", true),
    ("color", "rgb(clamp(10, 15, 20) 0 0)", true),
    ("offset-path", "ray(calc(30deg) side calc(10px + 2%))", true),
    ("offset-path", "ray(calc(30deg) closest-side)", true),
    ("filter", "drop-shadow(calc(5px * 2) calc(5px * 2) calc(5px))", true),
    ("filter", "blur(5px) hue-rotate(90deg)", true),
    ("font-style", "italic", true),
    ("font-style", "oblique 10deg", true),
    ("filter", "blur(calc(2px * 2))", true),
    ("offset-path", "shape(from 50px calc(10px + 2px))", true),
    ("color", "oklch(0.5 0.2 calc(30deg * 2))", true),
    // —— 串级判据补充形（minmax-angle-invalid 全型别谱＋跨单位＋嵌套）
    ("transform", "rotate(min(0deg, 0))", false),
    ("transform", "rotate(min(0%))", false),
    ("transform", "rotate(min(0px))", false),
    ("transform", "rotate(min(0s))", false),
    ("transform", "rotate(clamp(0, 10deg, 20deg))", false),
    ("transform", "rotate(clamp(10deg, 20deg, 30deg))", true),
    ("transform", "rotate(min(90deg, 0.26turn))", true),
    ("transform", "rotate(min(270deg, max(0.25turn, 3.14rad)))", true),
    ("transform", "rotate(calc(min(1)))", false),
    ("transform", "rotate(calc(45deg))", true),
];

/// k222 无穷角度聚合形防回退（串级 number 关键词证据——infinity/NaN 词元
/// 贡献 number 型别，angle 因子覆盖；css-values-4 §10.10）。
const INFINITY_PINS: &[(&str, &str, bool)] = &[
    ("transform", "rotate(calc(1deg * clamp(-inFinity, infinity, 10)))", true),
    ("transform", "rotate(calc(1 * max(INFinity*3deg, 0deg)))", true),
    (
        "transform",
        "rotate(calc(1deg * clamp(-INFINITY*20deg, 0deg, infiniTY*10deg)))",
        true,
    ),
];

/// 电池 recon P2F 修正钉（calc-infinity-nan-serialize-angle 三判例）：
/// 角度因子位 × 嵌套全 number 聚合——内层聚合本地父串剜除后未必剩角度词
/// 元，provenance 只裁顶层（css-values-4 §8.1 型别检查 + §comp-func）。
const NAN_NEST_PINS: &[(&str, &str, bool)] = &[
    ("transform", "rotate(calc(1deg * max(NaN, min(0,10))))", true),
    ("transform", "rotate(calc(1deg * max(0, min(10, NaN))))", true),
    ("transform", "rotate(calc(1deg * max(0, min(NaN, 10))))", true),
    // 过杀守卫：顶层全 number 聚合无角度因子仍拒（嵌套豁免不外溢顶层）
    ("transform", "rotate(calc(max(min(1), 2)))", false),
    ("transform", "rotate(calc(1 * min(max(1), 2)))", false),
];

#[test]
fn k301_validate_slot_type_pins() {
    for (prop, val, want) in PINS {
        assert_eq!(
            validate_decl_value(prop, val),
            *want,
            "validate {prop}: {val:?} 判决漂移"
        );
    }
}

#[test]
fn k301_infinity_aggregate_pins() {
    for (prop, val, want) in INFINITY_PINS {
        assert_eq!(
            validate_decl_value(prop, val),
            *want,
            "validate {prop}: {val:?} 无穷关键词聚合判决漂移"
        );
    }
}

#[test]
fn k301_nan_nested_provenance_pins() {
    for (prop, val, want) in NAN_NEST_PINS {
        assert_eq!(
            validate_decl_value(prop, val),
            *want,
            "validate {prop}: {val:?} 嵌套聚合 provenance 判决漂移"
        );
    }
}

/// apply 链拒收面（A 层）：11 失败案形在 apply_property_value(default ctx)
/// 恒拒（parse 链 % 叶门/槽族门/mt 门）；A 层既有 math 接入缺口形
///（hue-rotate/hsl 合法 math 形 apply 无接入）不入钉——另刀收口。
#[test]
fn k301_apply_reject_pins() {
    let reject_pins: Vec<(&str, &str)> = PINS.iter().filter(|(_, _, w)| !*w).map(|(p, v, _)| (*p, *v)).collect();
    for (prop, val) in reject_pins {
        let mut scratch = zero_style_system::ComputedStyle::default();
        assert!(
            !apply_property_value(&mut scratch, prop, val),
            "apply {prop}: {val:?} 应拒收"
        );
    }
}
