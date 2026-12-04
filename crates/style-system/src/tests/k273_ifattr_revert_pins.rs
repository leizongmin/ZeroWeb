//! k273（css-values-5 §if-notation＋§attr-notations＋css-cascade-5 §7.3.6）：
//! if()/attr() 替换产物 revert 族关键字按消费声明级联重选钉。
//!
//! 语料锚：if-function-revert-rule.html「works as a branch in if()（earlier
//! return）」两键／attr-revert-rule.html「works in an attr() fallback」键。
//! 管线＝级联 if() 窄放行臂（[`crate::cascade::is_cascade_value_valid`]）→
//! 4.76 S5 第二凭据进站求值 → 4.77 站产物关键字重选（旁表登记 k273 加宽）；
//! attr 形走预级联站产物豁免（is_css_wide_keyword_value 入列）＋级联字面
//! revert-rule 胜者既有 4.53 消费。
//! <https://drafts.csswg.org/css-values-5/#if-notation>
//! <https://drafts.csswg.org/css-values-5/#attr-notations>
//! <https://drafts.csswg.org/css-cascade-5/#revert-rule-keyword>

use super::super::*;
use zero_css_parser::Parser as CssParser;

/// 双规则表单元素视图：sheet → #t computed color。
fn color_with_sheet(sheet: &str) -> crate::property::ColorValue {
    let html = r#"<html><head></head><body><p id="t"></p></body></html>"#;
    let doc = zero_dom::parse_html(html);
    let mut sys = StyleSystem::new();
    let styles = sys.compute_styles(&doc, &[CssParser::parse_stylesheet(sheet)]);
    let p = doc.query_selector(doc.root(), "#t").expect("#t");
    styles.get(&p).expect("#t style").color.clone()
}

#[test]
fn k273_if_else_branch_revert_rule_rolls_back_rule() {
    // if-function-revert-rule test1：else 支路产物 revert-rule → 规则粒度
    // 回退（前规则 green 胜）。
    let c = color_with_sheet(
        "#t { color: green; } #t { color: red; --x: 3; color: if(style(--x:1000):red; else:revert-rule); }",
    );
    assert_eq!(
        c,
        crate::property::ColorValue::Rgba(0, 128, 0, 255),
        "else 支路 revert-rule 回退前规则"
    );
}

#[test]
fn k273_if_taken_branch_revert_rule_rolls_back_rule() {
    // if-function-revert-rule test2：命中支路产物 revert-rule（earlier
    // return）→ 同链回退前规则 green。
    let c = color_with_sheet(
        "#t { color: green; } #t { color: red; --x: 1000; color: if(style(--x:1000):revert-rule; else:red); }",
    );
    assert_eq!(
        c,
        crate::property::ColorValue::Rgba(0, 128, 0, 255),
        "命中支路 revert-rule 回退前规则"
    );
}

#[test]
fn k273_attr_fallback_revert_rule_rolls_back_rule() {
    // attr-revert-rule：attr() fallback 产物 revert-rule → 预级联站产物豁免
    //（is_css_wide_keyword_value 入列）→ 级联字面 revert-rule 胜者 4.53 站
    // 规则粒度重选 → 前规则 green。
    let c = color_with_sheet("#t { color: green; } #t { color: red; color: attr(data-unknown, revert-rule); }");
    assert_eq!(
        c,
        crate::property::ColorValue::Rgba(0, 128, 0, 255),
        "attr fallback revert-rule 回退前规则"
    );
}

#[test]
fn k273_plain_if_decl_still_dropped_at_cascade() {
    // 零漂移守卫：无 revert 关键字的 if() 常规属性声明维持级联丢弃
    //（attr-security-if 空洞 skip／if-supports-quirks 判定稳持——FIXME(k154+)
    // 全值域放开前窄域不变）。
    let c = color_with_sheet("#t { color: red; color: if(style(--x):red; else:blue); }");
    assert_eq!(
        c,
        crate::property::ColorValue::Rgba(255, 0, 0, 255),
        "plain if() 维持丢弃，前声明 red 胜"
    );
}

#[test]
fn k273_attr_product_csswide_keyword_table_includes_revert_rule() {
    // 产物豁免表 revert-rule 入列（预级联站/4.75 重裁站共用——deferred 形
    // attr(var(--y), revert-rule) 产物经 4.77 站重选）。
    assert!(is_css_wide_keyword_value("revert-rule"));
    assert!(is_css_wide_keyword_value("REVERT-RULE"));
    // 关键字族原臂保持。
    assert!(is_css_wide_keyword_value("inherit"));
    assert!(!is_css_wide_keyword_value("10px"));
}

#[test]
fn k273_contains_revert_family_keyword_token_scan() {
    // 词元级扫描：ident 边界切分（非 ident 连续段不误并——`revert-rule` 整
    // 词元命中；`datarevert` 词中不命中）。
    assert!(contains_revert_family_keyword(
        "if(style(--x:1000):red; else:revert-rule)"
    ));
    assert!(contains_revert_family_keyword("revert"));
    assert!(contains_revert_family_keyword("REVERT-LAYER"));
    assert!(contains_revert_family_keyword("attr(data-x, revert-rule)"));
    assert!(!contains_revert_family_keyword("if(style(--x):red; else:blue)"));
    assert!(!contains_revert_family_keyword("datarevert"));
    assert!(!contains_revert_family_keyword("10px"));
}
