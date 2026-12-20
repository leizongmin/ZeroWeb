// wptfyi-css 刀 k271 常驻钉测（2026-12-04）：简写属性 css-wide 关键字支持面——
// decl_supported 关键字臂补 is_shorthand_property（css-cascade-5 §css-wide-
// keywords：关键字对简写同受理；known_properties() 仅长手注册表不含简写名）。
// 此前 CSS.supports('margin:revert-rule') 恒 false，revert-rule-in-fallback
// in-shorthand 键前置门灭。
// https://drafts.csswg.org/css-cascade-5/#default-keyword
#[test]
fn test_k271_shorthand_csswide_supports() {
    use crate::js_dom_bridge::css_supports;
    // 驱动键前置门（revert-rule-in-fallback `CSS.supports('margin:revert-rule')`）。
    assert!(
        css_supports("margin", Some("revert-rule")),
        "margin shorthand accepts revert-rule"
    );
    assert!(
        css_supports("padding", Some("revert-rule")),
        "padding shorthand accepts revert-rule"
    );
    // 关键字族全臂（同 pending 表域简写）。
    assert!(css_supports("margin", Some("revert")));
    assert!(css_supports("margin", Some("inherit")));
    assert!(css_supports("background", Some("initial")));
    assert!(css_supports("font", Some("unset")));
    // 长手回归锚（k270 域保持——known_properties 臂先行命中）。
    assert!(css_supports("margin-left", Some("revert-rule")));
    // custom property 臂置顶不回退（k264 域；`--` 名不在两注册表）。
    assert!(css_supports("--x", Some("revert-rule")));
    // 未知属性仍拒（非简写非长手——文法外回落 false）。
    assert!(!css_supports("nosuchprop", Some("revert")));
}
