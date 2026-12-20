//! k121（kc5r121）：dashed-function 产物元素级 CSS 宽关键字落地钉测。
//!
//! WPT 判据「left unresolved on result descriptor」族（dashed-function-eval）：
//! 求值端对 result 产物关键字字面透传，消费元素按 custom property 语义落地。
//! 四臂：initial/revert＝guaranteed-invalid（表移除兑现 var 回退）；
//! inherit/unset＝父计算值代入；revert-layer/revert-rule 需级联回溯架构持
//! 字面。整值才认关键字；大小写不敏感；落表保原文零漂移。

use super::super::*;
use super::helpers::make_test_dom;
use zero_css_parser::Parser as CssParser;

#[test]
/// result: initial → 产物整值关键字 → 表移除（guaranteed-invalid）。
fn keyword_initial_product_becomes_absent() {
    let (doc, _html, _body, div, _p) = make_test_dom();
    let css = "@function --f() { result: initial; } #main { --tmp: --f(); }";
    let mut sys = StyleSystem::new();
    let styles = sys.compute_styles(&doc, &[CssParser::parse_stylesheet(css)]);
    let cp = &styles.get(&div).expect("div 应有计算样式").custom_properties;
    assert!(cp.get("--tmp").is_none(), "--tmp 应缺席（guaranteed-invalid）");
}

#[test]
/// result: revert → 回退 author origin 声明后按继承性质取父计算值
///（探针一代定谳：custom property 无 author 声明时值＝inherited 非
/// guaranteed-invalid）。
fn keyword_revert_product_takes_parent_value() {
    let (doc, _html, _body, _div, p) = make_test_dom();
    let css = "@function --f() { result: revert; } #main { --tmp: PASS; } p.text { --tmp: --f(); }";
    let mut sys = StyleSystem::new();
    let styles = sys.compute_styles(&doc, &[CssParser::parse_stylesheet(css)]);
    let cp = &styles.get(&p).expect("p 应有计算样式").custom_properties;
    assert_eq!(cp.get("--tmp").map(String::as_str), Some("PASS"));
}

#[test]
/// result: revert → 缺席父值（无继承源）→ guaranteed-invalid（absent）。
fn keyword_revert_without_parent_is_absent() {
    let (doc, _html, _body, div, _p) = make_test_dom();
    let css = "@function --f() { result: revert; } #main { --tmp: --f(); }";
    let mut sys = StyleSystem::new();
    let styles = sys.compute_styles(&doc, &[CssParser::parse_stylesheet(css)]);
    let cp = &styles.get(&div).expect("div 应有计算样式").custom_properties;
    assert!(cp.get("--tmp").is_none(), "--tmp 应缺席（guaranteed-invalid）");
}

#[test]
/// result: inherit → 父元素计算值代入（custom property 继承传递）。
fn keyword_inherit_product_takes_parent_value() {
    let (doc, _html, _body, div, p) = make_test_dom();
    let css = "@function --f() { result: inherit; } #main { --tmp: PASS; } p.text { --tmp: --f(); }";
    let mut sys = StyleSystem::new();
    let styles = sys.compute_styles(&doc, &[CssParser::parse_stylesheet(css)]);
    let cp = &styles.get(&p).expect("p 应有计算样式").custom_properties;
    assert_eq!(cp.get("--tmp").map(String::as_str), Some("PASS"));
    let _ = div;
}

#[test]
/// result: unset → custom property 继承传递 → 同 inherit（父值代入）。
fn keyword_unset_product_takes_parent_value() {
    let (doc, _html, _body, _div, p) = make_test_dom();
    let css = "@function --f() { result: unset; } #main { --tmp: PASS; } p.text { --tmp: --f(); }";
    let mut sys = StyleSystem::new();
    let styles = sys.compute_styles(&doc, &[CssParser::parse_stylesheet(css)]);
    let cp = &styles.get(&p).expect("p 应有计算样式").custom_properties;
    assert_eq!(cp.get("--tmp").map(String::as_str), Some("PASS"));
}

#[test]
/// inherit 臂父值缺席 → 同 absent（inherit guaranteed-invalid 链）。
fn keyword_inherit_with_absent_parent_is_absent() {
    let (doc, _html, _body, _div, p) = make_test_dom();
    let css = "@function --f() { result: inherit; } p.text { --tmp: --f(); }";
    let mut sys = StyleSystem::new();
    let styles = sys.compute_styles(&doc, &[CssParser::parse_stylesheet(css)]);
    let cp = &styles.get(&p).expect("p 应有计算样式").custom_properties;
    assert!(cp.get("--tmp").is_none(), "--tmp 应缺席（父值 absent 链）");
}

#[test]
/// 关键字 ASCII 大小写不敏感（css-syntax-3 关键字规则）。
fn keyword_match_is_ascii_case_insensitive() {
    let (doc, _html, _body, _div, p) = make_test_dom();
    let css = "@function --f() { result: INHERIT; } #main { --tmp: PASS; } p.text { --tmp: --f(); }";
    let mut sys = StyleSystem::new();
    let styles = sys.compute_styles(&doc, &[CssParser::parse_stylesheet(css)]);
    let cp = &styles.get(&p).expect("p 应有计算样式").custom_properties;
    assert_eq!(cp.get("--tmp").map(String::as_str), Some("PASS"));
}

#[test]
/// k159：revert-layer/revert-rule 产物走级联站预置回退臂（级联算法
/// compute_custom_kw_fallbacks 旁表＋k121 消费分支）——无次条 → 同 unset
///（fn_kw_absent 表移除）；有次条回退形见 k159_revert_result_pins。
fn keyword_revert_layer_rule_rollback_or_absent() {
    let (doc, _html, _body, div, p) = make_test_dom();
    let css = "@function --f() { result: revert-layer; } #main { --tmp: --f(); } \
               @function --g() { result: revert-rule; } p.text { --x: --g(); }";
    let mut sys = StyleSystem::new();
    let styles = sys.compute_styles(&doc, &[CssParser::parse_stylesheet(css)]);
    let cp = &styles.get(&div).expect("div 应有计算样式").custom_properties;
    assert_eq!(cp.get("--tmp").map(String::as_str), None);
    let cp = &styles.get(&p).expect("p 应有计算样式").custom_properties;
    assert_eq!(cp.get("--x").map(String::as_str), None);
}

#[test]
/// 部分值关键字不认：产物含前后缀时整值非关键字 → 保原文。
fn partial_value_keyword_stays_literal() {
    let (doc, _html, _body, div, _p) = make_test_dom();
    let css = "@function --f() { result: initial; } #main { --tmp: pre --f() post; }";
    let mut sys = StyleSystem::new();
    let styles = sys.compute_styles(&doc, &[CssParser::parse_stylesheet(css)]);
    let cp = &styles.get(&div).expect("div 应有计算样式").custom_properties;
    assert_eq!(cp.get("--tmp").map(String::as_str), Some("pre initial post"));
}

#[test]
/// 作者直书关键字路径（k121 窄刀界钉被 k266 有偿超越）：css-variables-1 §2
/// `--tmp: initial`（未注册）→ guaranteed-invalid 除名，不再保字面。
/// <https://drafts.csswg.org/css-variables-1/#guaranteed-invalid>
fn authored_keyword_without_substitution_stays_literal() {
    let (doc, _html, _body, div, _p) = make_test_dom();
    let css = "#main { --tmp: initial; }";
    let mut sys = StyleSystem::new();
    let styles = sys.compute_styles(&doc, &[CssParser::parse_stylesheet(css)]);
    let cp = &styles.get(&div).expect("div 应有计算样式").custom_properties;
    assert_eq!(cp.get("--tmp").map(String::as_str), None);
}
