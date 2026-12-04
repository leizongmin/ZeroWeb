//! k246：inherit(--name[, fallback]) 函数（css-values-5 §inherit-notation）。
//!
//! 覆盖：写面实参文法门（`inherit(!!, foo)`/`inherit(, foo)` 拒、空参/
//! `--name`/fallback 形放行——invalid 页 2F）、查值站父级 pre-merge 语义
//! （元素自身同名声明不参与——`--v: e2 inherit(--v)` 链式自引用环消解，
//! z-index: inherit(--z) 读父 2 而非自身 13）、fallback 代入、查无其名无
//! fallback → IACVT 丢声明、引号字面/未闭合调用不触发。

use super::super::*;

use std::collections::HashMap;

/// k246-s1：写面文法门——invalid 页两形整拒（left 表外槽同收口）。
#[test]
fn k246_inherit_gate_rejects_malformed_args() {
    assert!(!validate_decl_value("left", "inherit(!!, foo)"));
    assert!(!validate_decl_value("left", "inherit(, foo)"));
    assert!(!validate_decl_value("left", "INHERIT(1px + )"));
}

/// k246-s2：写面文法门——有效形放行（空参/`--name`/fallback；白名单槽
/// z-index 经 NEEDLES 豁免走延迟替换）。
#[test]
fn k246_inherit_gate_accepts_valid_forms() {
    assert!(validate_decl_value("left", "inherit(--z, 4)"));
    assert!(validate_decl_value("left", "inherit(--z)"));
    assert!(validate_decl_value("z-index", "inherit(--z, 4)"));
    assert!(validate_decl_value("z-index", "inherit()"));
}

/// k246-s3：查值站——父级 pre-merge 语义（自身同名声明不参与）＋fallback
/// ＋IACVT Err 三臂。
#[test]
fn k246_substitute_reads_parent_map_not_own() {
    let mut inherited = HashMap::new();
    inherited.insert("--z".to_string(), "2".to_string());
    // 命中：代入父值原文。
    assert_eq!(
        substitute_inherit_calls("inherit(--z)", &inherited),
        Ok("2".to_string())
    );
    // 父值夹嵌文本形（`a inherit(--z) b`）。
    assert_eq!(
        substitute_inherit_calls("0 inherit(--z) 1", &inherited),
        Ok("0 2 1".to_string())
    );
    // fallback：查无其名 → fallback 原文。
    assert_eq!(
        substitute_inherit_calls("inherit(--missing, 4)", &inherited),
        Ok("4".to_string())
    );
    // IACVT：查无其名且无 fallback。
    assert_eq!(substitute_inherit_calls("inherit(--missing)", &inherited), Err(()));
}

/// k246-s4：链式累积——gather 站 own 值解析只查 inherited 表（e2 自引用环
/// 消解）；三级链 e1→e2→e3 逐级累积。
#[test]
fn k246_gather_accumulates_chain_against_parent_map() {
    // e2 站：inherited = {--v: "e1"}，own = "e2 inherit(--v)" → "e2 e1"。
    let mut e1_map = HashMap::new();
    e1_map.insert("--v".to_string(), "e1".to_string());
    let e2_own: HashMap<String, String> = [("--v".to_string(), "e2 inherit(--v)".to_string())].into();
    let registered: HashMap<String, RegisteredProperty> = HashMap::new();
    let e2_map = gather_custom_properties(&e2_own, &e1_map, &registered, &HashMap::new());
    assert_eq!(e2_map.get("--v").map(String::as_str), Some("e2 e1"));

    // e3 站：inherited = e2 计算表，own = "e3 inherit(--v)" → "e3 e2 e1"。
    let e3_own: HashMap<String, String> = [("--v".to_string(), "e3 inherit(--v)".to_string())].into();
    let e3_map = gather_custom_properties(&e3_own, &e2_map, &registered, &HashMap::new());
    assert_eq!(e3_map.get("--v").map(String::as_str), Some("e3 e2 e1"));

    // IACVT：own 查无其名且无 fallback → 键回落 inherited 同名（丢自身项）。
    let own_missing: HashMap<String, String> = [("--w".to_string(), "x inherit(--nope)".to_string())].into();
    let dropped = gather_custom_properties(&own_missing, &e1_map, &registered, &HashMap::new());
    assert!(!dropped.contains_key("--w"));
}

/// k246-s5：引号字面与未闭合调用不触发替换（`"inherit(--z)"` 文本原样）。
#[test]
fn k246_quote_literal_and_unclosed_untouched() {
    let inherited = HashMap::new();
    // 引号字面内函数名不识别——整值原样。
    assert_eq!(
        substitute_inherit_calls(r#"content: "inherit(--z)""#, &inherited),
        Ok(r#"content: "inherit(--z)""#.to_string())
    );
    // 未闭合调用 → 扫描 None → Err（IACVT 兜底——写门已先行拒面）。
    assert_eq!(substitute_inherit_calls("inherit(--z", &inherited), Err(()));
}
