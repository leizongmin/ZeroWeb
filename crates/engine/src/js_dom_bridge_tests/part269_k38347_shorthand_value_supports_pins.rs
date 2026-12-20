// wptfyi-css 刀 k38347 常驻钉测（2026-12-19）：CSS.supports 通道通用简写
// 值文法臂——decl_supported 尾门前置表内简写臂（展开 oracle 同
// `@supports` 通道 matcher/supports.rs shorthand_supported：简写支持性＝
// expand_shorthands 非空）。此前尾门 known_properties() 只列长手注册表，
// `CSS.supports('margin','10px')` 恒 false → interpolation-testcommon
// `CSS.supports(property, from/to)` 前置门整页翻红（margin/padding/
// border 族/逻辑简写插值页驱动）。
// https://drafts.csswg.org/css-conditional-3/#at-supports
#[test]
fn test_k38347_shorthand_value_supports() {
    use crate::js_dom_bridge::css_supports;
    // 驱动键（css-box margin/padding-interpolation 前置门值形）。
    assert!(css_supports("margin", Some("10px")), "margin length shorthand");
    assert!(css_supports("padding", Some("10px")), "padding length shorthand");
    assert!(css_supports("margin", Some("0")), "margin zero");
    // 逻辑简写同表域（css-logical margin-block/padding-inline 插值页）。
    assert!(css_supports("margin-block", Some("10px")), "logical margin-block");
    assert!(css_supports("padding-inline", Some("10px")), "logical padding-inline");
    // border 族（css-borders border-width/color/radius 插值页）。
    assert!(css_supports("border-width", Some("2px")), "border-width");
    assert!(css_supports("border-color", Some("red")), "border-color");
    assert!(css_supports("border-radius", Some("4px")), "border-radius");
    // var() pending 形恒真（at-supports-044 同语义——展开器 pending 臂放行）。
    assert!(css_supports("margin", Some("var(--x)")), "shorthand var() pending");
    // 非法值同拒（展开空 ⇒ false——与 @supports 通道一致）。
    assert!(!css_supports("margin", Some("nonsense")), "margin invalid rejected");
    assert!(!css_supports("border-radius", Some("10px 10px /")), "border-radius malformed rejected");
    // 未知属性仍拒（表外简写『all』与未知名同 false——表域 FIXME 挂账不变）。
    assert!(!css_supports("nosuchprop", Some("10px")));
    // 长手回归锚（尾门 apply 通道保持——长手不经简写臂）。
    assert!(css_supports("margin-left", Some("10px")));
}
