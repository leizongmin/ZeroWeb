//! 刀 k276（css-variables-1 §2 `<declaration-value>?` + css-syntax-3 §5.4.4）：
//! custom property 值文法钉。
//!
//! 根因修复的常驻锚（行为面＝`peek_starts_nested_rule` 声明起始判别 ＋
//! 值收集 `{}` 简单块深度跟踪 ＋ closer 失配丢弃门——语料锚
//! test_variable_legal_values.html：`{ }`/`@foobar {}`/`@media {}` 值此前
//! 被误判为嵌套规则整声明丢失；`]`/`)`/`(])`/`[)]`/`(})` unbalanced 形此前
//! 原文放行 store）。
//! <https://drafts.csswg.org/css-variables-1/#syntax>

use zero_css_parser::Parser;
use zero_css_parser::ast::Rule;

/// 单规则块声明视图（首条样式规则的 (属性, 值) 表）。
fn decls_of(sheet: &str) -> Vec<(String, String)> {
    let sheet = Parser::parse_stylesheet(sheet);
    sheet
        .rules
        .iter()
        .find_map(|r| match r {
            Rule::Style(s) => Some(
                s.declarations
                    .iter()
                    .map(|d| (d.property.clone(), d.value.clone()))
                    .collect::<Vec<_>>(),
            ),
            _ => None,
        })
        .unwrap_or_default()
}

fn style_rule_count(sheet: &str) -> usize {
    Parser::parse_stylesheet(sheet)
        .rules
        .iter()
        .filter(|r| matches!(r, Rule::Style(_)))
        .count()
}

/// 钉①：`{ }` 块值物化（刀前整声明丢失）。
#[test]
fn custom_block_value_materializes() {
    assert_eq!(decls_of("#t { --t: { } }"), vec![("--t".into(), "{ }".into())]);
}

/// 钉②：`@media {}` 值物化（AtKeyword + 块；刀前误判嵌套 @规则丢失）。
#[test]
fn custom_at_block_value_materializes() {
    assert_eq!(
        decls_of("#t { --t: @media {} }"),
        vec![("--t".into(), "@media {}".into())]
    );
}

/// 钉③：括号内块值完整收集（既有 () 跟踪 × 新 {} 跟踪复合）。
#[test]
fn custom_block_in_parens_value_kept() {
    assert_eq!(decls_of("#t { --t: ({ }) }"), vec![("--t".into(), "({ })".into())]);
}

/// 钉④：未闭合 opener（`--t: {` @EOF）不是 closer 失配——值放行 store。
#[test]
fn custom_unclosed_block_at_eof_kept() {
    assert_eq!(decls_of("#t { --t: {"), vec![("--t".into(), "{".into())]);
}

/// 钉⑤：顶层 unbalanced closer（`]`）整声明丢弃（刀前原文放行）。
#[test]
fn custom_top_level_closer_dropped() {
    assert!(decls_of("#t { --t: ] }").is_empty());
    assert!(decls_of("#t { --t: ) }").is_empty());
    assert!(decls_of("#t { --t: (}) }").is_empty());
}

/// 钉⑥：嵌套异型失配（`(])`/`[)]`）整声明丢弃——closer 须与栈顶同型。
#[test]
fn custom_mismatched_inner_closer_dropped() {
    assert!(decls_of("#t { --t: (]) }").is_empty());
    assert!(decls_of("#t { --t: [)] }").is_empty());
}

/// 钉⑦：语料恢复形——`--t: red; --t: ];` 丢弃坏声明、后邻声明存活。
#[test]
fn custom_bad_decl_recovery_next_survives() {
    assert_eq!(
        decls_of("#t { --t: red; --t: ]; color: blue }"),
        vec![("--t".into(), "red".into()), ("color".into(), "blue".into())]
    );
}

/// 钉⑧：转义 closer 是 ident 不是 closer——`\]` 值放行（tokenizer 归类）。
#[test]
fn custom_escaped_closer_is_ident_kept() {
    let d = decls_of("#t { --t: \\] }");
    assert_eq!(d.len(), 1, "escaped closer must keep declaration: {d:?}");
    assert_eq!(d[0].0, "--t");
}

/// 钉⑨：standard 属性 `}` 混入值 → 值在规则边界干净截断，后继规则存活
///（刀前 `}` 不减深度吞掉后继全部规则到 EOF）。
#[test]
fn ordinary_value_rule_boundary_recovery() {
    let sheet = "#t { width: calc(1px } } #u { color: red }";
    assert_eq!(style_rule_count(sheet), 2, "#u must survive: {sheet}");
    let sheet_ast = Parser::parse_stylesheet(sheet);
    let u = sheet_ast
        .rules
        .iter()
        .find_map(|r| match r {
            Rule::Style(s) if s.declarations.iter().any(|d| d.property == "color") => {
                Some(s.declarations.iter().map(|d| d.value.clone()).collect::<Vec<_>>())
            }
            _ => None,
        })
        .expect("#u color decl must survive");
    assert_eq!(u, vec!["red".to_string()], "{u:?}");
}

/// 钉⑩：普通嵌套规则零漂移——type selector（`b c {`）与伪类（`b:hover {`）
/// 起始的嵌套规则不受声明判别影响（判别仅限 `--` 前缀 Ident+`:`）。
#[test]
fn nested_type_selector_rules_unaffected() {
    assert_eq!(style_rule_count(".a { color: red; b c { color: green } }"), 2);
    assert_eq!(style_rule_count(".a { b:hover { color: green } }"), 2);
    assert_eq!(style_rule_count(".a { color: red; &:hover { color: green } }"), 2);
}

/// 钉⑪：custom property `!important` 不受 {} 跟踪影响。
#[test]
fn custom_important_flag_preserved() {
    let sheet = Parser::parse_stylesheet("#t { --t: red !important }");
    let decl = sheet.rules.iter().find_map(|r| match r {
        Rule::Style(s) => s.declarations.first(),
        _ => None,
    });
    let d = decl.expect("--t must materialize");
    assert_eq!(
        (d.property.as_str(), d.value.as_str(), d.important),
        ("--t", "red", true)
    );
}
