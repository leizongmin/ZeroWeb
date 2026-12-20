// wptfyi-css 刀 k273 常驻钉测（2026-12-04）：attr() fallback 含 revert 族
// 关键字的支持面窄门（css-values-5 §attr-notations＋css-cascade-5 §7.3.6）。
// decl_supported attr 臂：attr_calls_valid 文法受理＋属性注册表/简写表在册，
// 仅当值内出现 revert 族关键字时放行（attr-revert-rule 页前置门
// `CSS.supports('color:attr(data-unknown, revert-rule)')`）。
// https://drafts.csswg.org/css-values-5/#attr-notations
#[test]
fn test_k273_attr_fallback_revert_rule_supports() {
    use crate::js_dom_bridge::css_supports;
    // attr-revert-rule 页前置门。
    assert!(
        css_supports("color", Some("attr(data-unknown, revert-rule)")),
        "attr() fallback revert-rule 应受理（revert 族关键字窄门）"
    );
    assert!(css_supports("color", Some("attr(data-unknown, revert)")));
    assert!(css_supports("color", Some("attr(data-unknown, revert-layer)")));
    // 守卫：无 revert 关键字的 attr() 维持现行为（门外零漂移——attr-security
    // 页 raw/数值形 fallback 不经本臂）。
    assert!(!css_supports("color", Some("attr(data-unknown, 10px)")));
    assert!(!css_supports("color", Some("attr(data-unknown)")));
    // 文法 invalid（fallback 外形不符 attr_calls_valid）仍拒。
    assert!(!css_supports("color", Some("attr(!, revert-rule)")));
    // 未注册属性仍拒（门不扩属性域）。
    assert!(!css_supports("nosuchprop", Some("attr(data-unknown, revert-rule)")));
}
