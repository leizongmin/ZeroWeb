// wptfyi-css 刀 k188 常驻钉测（2026-11-30）：逻辑尺寸属性支持性注册面——
// known_properties 补六属性（css-logical-1 §5 dimension properties）。此前
// decl_supported 尾门 `known_properties().contains` 对族恒 false，
// interpolation-testcommon 每 test 以 `CSS.supports(prop, from/to)` 前置门把
// interpolate-size-logical-properties 页 144F 全灭于门（写面 apply 臂 R5128
// writing-mode 定轴在先、插值链经物理字段映射全通——入册后 solo 144/144
// 单点解锁实证）。钉 CSS.supports 页六家族值族＋css-wide 关键字＋文法外拒
// ＋物理组回归锚。
// https://drafts.csswg.org/css-logical-1/#dimension-properties
#[test]
fn test_k188_logical_size_supports_registration() {
    use crate::js_dom_bridge::css_supports;
    // 页六家族 from/to 前置门实际查询值（interpolate-size-logical-properties
    // -interpolation.html 六 test_interpolation 的非 neutralKeyframe 端点）。
    assert!(
        css_supports("block-size", Some("max-content")),
        "block-size intrinsic 关键字"
    );
    assert!(
        css_supports("inline-size", Some("max-content")),
        "inline-size intrinsic 关键字"
    );
    assert!(
        css_supports("max-block-size", Some("fit-content")),
        "max-block-size fit-content 关键字"
    );
    assert!(
        css_supports("max-inline-size", Some("100px")),
        "max-inline-size plain px"
    );
    assert!(
        css_supports("min-block-size", Some("200px")),
        "min-block-size plain px"
    );
    assert!(
        css_supports("min-block-size", Some("min-content")),
        "min-block-size intrinsic 关键字"
    );
    assert!(
        css_supports("min-inline-size", Some("100px")),
        "min-inline-size plain px"
    );
    // css-wide 关键字（cascade-5 置顶臂：known-property 恒真——入册后面生效）。
    assert!(css_supports("block-size", Some("inherit")));
    assert!(css_supports("min-inline-size", Some("unset")));
    // 文法外值拒（apply 拒收同源）。
    assert!(!css_supports("block-size", Some("garbage")));
    // 物理组回归锚（k182 在册语义保持）。
    assert!(css_supports("width", Some("max-content")));
    assert!(css_supports("max-width", Some("fit-content")));
}
