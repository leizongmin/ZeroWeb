//! k159 常驻钉测（2026-11-29）：@function result descriptor 域 revert-layer/
//! revert-rule 关键字回退臂（csswg-drafts#10443「left unresolved」判据页端到端）：
//! P1 revert-rule＝消费声明回退到 cascade 序紧邻次条（同元素前规则块）；
//! P2 revert-layer＝回退到更低 cascade context（@layer one 值）；
//! P3 无次条 → 同 unset（fn_kw_absent 表移除 → var() 回落）；
//! P4 既有 k121 臂 initial＝guaranteed-invalid 语义回归哨（新臂不误伤）。
//! https://drafts.csswg.org/css-mixins-1/#function-rule
//! https://github.com/w3c/csswg-drafts/issues/10443
use zero_css_parser::Parser;

/// 两页共用判据模型：--tmp 次优声明 PASS，winner 声明 --tmp: --f()，
/// --actual: var(--tmp, FAIL)（回退成功读 PASS，未回退读产物字面量）。
#[allow(clippy::too_many_lines)]
fn k159_actual(extra_css: &str) -> String {
    let doc = zero_dom::parse_html("<html><body><div id=target></div></body></html>");
    let target = doc.query_selector(doc.root(), "#target").expect("target");
    let sheets = vec![Parser::parse_stylesheet(extra_css)];
    let mut sys = crate::StyleSystem::new();
    sys.set_viewport(1280.0, 720.0);
    let styles = sys.compute_styles(&doc, &sheets);
    let props = &styles.get(&target).expect("target style").custom_properties;
    // gCS 读侧同通道（js_dom_bridge computed_style --* 读取臂）：--* 表值
    // var() 不在收集期预解析，读侧 resolve_var_checked 解析（判据页观测形）。
    let raw = props.get("--actual").cloned().expect("--actual declared");
    crate::computed::resolve_var_checked(&raw, props).unwrap_or(raw)
}

#[test]
fn test_k159_revert_rule_rolls_back_to_previous_declaration() {
    // P1：csswg#10443 revert-rule 判据页——#target 块 1 --tmp: PASS，块 2
    // --tmp: --f()（result: revert-rule）。回退目标＝块 1 的 PASS。
    let actual = k159_actual(
        "@function --f() { result: revert-rule; } \
         #target { --tmp: PASS; } \
         #target { --tmp: --f(); --actual: var(--tmp, FAIL); --expected: PASS; }",
    );
    assert_eq!(actual, "PASS", "P1 revert-rule rolls back to previous declaration");
}

#[test]
fn test_k159_revert_layer_rolls_back_to_lower_cascade_layer() {
    // P2：csswg#10443 revert-layer 判据页——@layer one --tmp: PASS，
    // @layer two --tmp: --f()（result: revert-layer）。回退目标＝layer one。
    let actual = k159_actual(
        "@function --f() { result: revert-layer; } \
         @layer one { #target { --tmp: PASS; } } \
         @layer two { #target { --tmp: --f(); --actual: var(--tmp, FAIL); --expected: PASS; } }",
    );
    assert_eq!(actual, "PASS", "P2 revert-layer rolls back to lower layer");
}

#[test]
fn test_k159_no_fallback_falls_back_to_var_alternative() {
    // P3：无次条（仅 winner 一条声明）→ fn_kw_absent 表移除 → var() 回落 FAIL
    //（custom property guaranteed-invalid，同 unset 语义）。
    let actual = k159_actual(
        "@function --f() { result: revert-rule; } \
         #target { --tmp: --f(); --actual: var(--tmp, FAIL); }",
    );
    assert_eq!(
        actual, "FAIL",
        "P3 no previous declaration falls back to var alternative"
    );
}

#[test]
fn test_k159_initial_result_keyword_lands_as_absent() {
    // P4 回归哨（既有 k121 臂语义不误伤）：result 产物 CSS 宽关键字 initial
    // ＝guaranteed-invalid（表移除）→ var() 回落 FAIL——k121 落地臂电池
    // 验证形（「Keyword can be returned...」键族）。非 revert 关键字不经
    // k159 臂（新臂只认 revert-layer/revert-rule 两词）。
    let actual = k159_actual(
        "@function --f() { result: initial; } \
         #target { --tmp: --f(); --actual: var(--tmp, FAIL); }",
    );
    assert_eq!(
        actual, "FAIL",
        "P4 initial result lands as guaranteed-invalid, var falls back"
    );
}
