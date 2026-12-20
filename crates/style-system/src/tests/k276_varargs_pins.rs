//! 刀 k276（css-variables-2 §funcdef-var + css-values-5 §component-function-commas）：
//! var() 写面实参文法钉。
//!
//! 根因修复的常驻锚（行为面＝validate_decl_value var() 前置臂——语料锚
//! var-parsing.html：18 形写面此前无门，7 个 invalid 形经白名单槽原文透传
//! store 回显即 Fail；11 个 valid 形零漂移）。
//! <https://drafts.csswg.org/css-variables-2/#funcdef-var>

use super::super::*;

/// 钉①：var-parsing 语料 11 个 valid 形全放行（width 槽）。
#[test]
fn k276_var_parsing_valid_forms_pass() {
    let valid = [
        "var(--x)",
        "var(--x,)",
        "var(--x, )",
        "var(--x ())",
        "var(--x () )",
        "var(--x() )",
        "var(--x (),)",
        "var(--x(),)",
        "var({--x})",
        "var({--x}, 10px)",
        "var({--x, --y})",
    ];
    for v in valid {
        assert!(validate_decl_value("width", v), "valid form must pass: {v}");
    }
}

/// 钉②：var-parsing 语料 7 个 invalid 形全拒（width 槽）。
#[test]
fn k276_var_parsing_invalid_forms_rejected() {
    let invalid = [
        "var()",
        "var({})",
        "var({}, 10px)",
        "var(, 10px)",
        "var(--x {--y})",
        "var({--x} --y)",
        "var(--x {--y}, 10px)",
    ];
    for v in invalid {
        assert!(!validate_decl_value("width", v), "invalid form must reject: {v}");
    }
}

/// 钉③：内嵌 var() 递归裁决（外层合法 fallback 内坏调用整拒）＋合法嵌套放行。
#[test]
fn k276_var_nested_calls_recurse() {
    assert!(!validate_decl_value("width", "var(--x, var())"));
    assert!(!validate_decl_value("width", "var(--x, var(--y {--z}))"));
    assert!(validate_decl_value("width", "var(--x, var(--y, red))"));
    assert!(validate_decl_value("width", "calc(1px + var(--x))"));
}

/// 钉④：表外槽同收口（门置白名单检查之前——k246 inherit 门口径）＋
/// 字符串字面内 `)`/`var(` 不参与文法。
#[test]
fn k276_var_gate_off_whitelist_and_string_aware() {
    // 表外属性同样拒坏形（未知槽族仅文法门放行口径不变——invalid 形仍拒）。
    assert!(!validate_decl_value("unknown-prop-x", "var()"));
    assert!(validate_decl_value("unknown-prop-x", "var(--x)"));
    // 引号字面内的括号不配平（fallback `"v)"` 合法）。
    assert!(validate_decl_value("width", r#"var(--x, "v)")"#));
    // 大小写不敏感调用名。
    assert!(!validate_decl_value("width", "VAR()"));
}

/// 钉⑤：custom property 值任意文法豁免（合法性在 var() 替换期判
/// guaranteed-invalid——math/DFN 门豁免口径）。
#[test]
fn k276_custom_property_values_exempt() {
    assert!(validate_decl_value("--x", "var(--y {--z})"));
    assert!(validate_decl_value("--x", "anything ] (] whatever"));
}
