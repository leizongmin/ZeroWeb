// wptfyi-css 刀k338 常驻钉测（2026-12-10）：offset-distance <length-percentage>
// 分项插值 canonicalize 写达面（css-values-4 §8.5.6 calc 合成 × css-motion-1
// §offset-distance）——apply 写回臂 parse_len_pct_val 只收裸形曾使 calc 对/
// 混合单位对插值产出写槽静默丢弃（ser1==ser0 → canonicalize None → gCS 恒
// 回落级联静态值，face1 offset-path 同类死点）；插值臂同窗升级分项 lerp
//（offset_distance_terms_css，发射约定镜 blend_rule_inset_lp double-gCS
// 通道）。钉面：
// ① 插值发射形（calc 混合）写达采纳；② 语料端点声明形（calc 双 term）写达
//    采纳；③ 非法 calc 拒收（槽位不动恒 None，宁缺勿错契约）；④ 零 % 项
//    保留发射（语料 at(0) `calc(0% + 10px)` 钉——纯 px 折叠形与 gCS 零 %
//    保留串化不收敛）＋ at(1) 纯 % 收敛；⑤ strict 臂分项 Some（transition
//    通道）；⑥ 不可解析端点（inherit）strict None ＋ loose 离散回落不变。
// https://drafts.fxtf.org/css-motion-1/#offset-distance-property
// https://drafts.csswg.org/css-values-4/#interpolation-calc

// include! 同模块作用域：canonicalize/ComputedStyle 复用 part193 顶部导入
//（重复 use = E0252）；animation 插值器与 LengthValue 走全限定路径。

fn base_distance_px(px: f64) -> ComputedStyle {
    let mut s = ComputedStyle::default();
    s.offset_distance = Some(zero_css_parser::values::LengthValue::Px(px));
    s
}

#[test]
fn test_k338_offset_distance_emission_form_canonicalize_adopted() {
    // 插值发射形（offset_distance_terms_css：`calc(P% + Xpx)`）写槽往返：
    // 修前 apply 臂只收裸形 → 槽不动 → ser1==ser0 → None。
    let base = base_distance_px(10.0);
    assert!(
        canonicalize("offset-distance", "calc(6.00% + 40.00px)", &base, None).is_some()
    );
    // 负 px 项发射形（`calc(P% - Xpx)`）。
    assert!(
        canonicalize("offset-distance", "calc(6.00% - 30.00px)", &base, None).is_some()
    );
}

#[test]
fn test_k338_offset_distance_endpoint_decl_canonicalize_adopted() {
    // 语料端点声明形（calc 双 term，% 先序/px 先序双形态）写槽采纳。
    let base = base_distance_px(10.0);
    assert!(canonicalize("offset-distance", "calc(20% - 30px)", &base, None).is_some());
    assert!(canonicalize("offset-distance", "calc(50px + 100%)", &base, None).is_some());
    // 纯 % 形（混合对 to 端点）。
    assert!(canonicalize("offset-distance", "100%", &base, None).is_some());
}

#[test]
fn test_k338_offset_distance_invalid_calc_declined() {
    // 非法 calc（语法裁决单点 parse_offset_distance_decl 拒收）→ 槽位不动 →
    // ser1==ser0 → None 回落既有通道（宁缺勿错契约）。
    let base = base_distance_px(10.0);
    assert_eq!(canonicalize("offset-distance", "calc(bogus)", &base, None), None);
    assert_eq!(canonicalize("offset-distance", "calc(10px +)", &base, None), None);
}

#[test]
fn test_k338_offset_distance_zero_pct_term_emission_pinned() {
    // 零 % 项保留发射（语料混合对 at(0) 钉 `calc(0% + 10px)`）：纯 px 折叠
    // 形与 expected 侧 gCS calc_computed_to_css 零 % 保留串化不收敛。
    assert_eq!(
        crate::animation::interpolate_property_value("offset-distance", "10px", "100%", 0.0),
        "calc(0.00% + 10.00px)"
    );
    // at(1) 纯 % 收敛（零 px 项折叠）。
    assert_eq!(
        crate::animation::interpolate_property_value("offset-distance", "10px", "100%", 1.0),
        "100.00%"
    );
}

#[test]
fn test_k338_offset_distance_strict_terms_some() {
    // strict 臂分项 lerp Some（transition 通道）；不可解析端点 None。
    assert_eq!(
        crate::animation::interpolate_property_value_strict("offset-distance", "10px", "100%", 0.3),
        Some("calc(30.00% + 7.00px)".to_string())
    );
    assert_eq!(
        crate::animation::interpolate_property_value_strict("offset-distance", "inherit", "20px", 0.3),
        None
    );
    // loose 臂离散回落不变（t<0.5 → from 原文）。
    assert_eq!(
        crate::animation::interpolate_property_value("offset-distance", "inherit", "20px", 0.4),
        "inherit"
    );
}
