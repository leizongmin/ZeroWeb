// wptfyi-css 刀k336 常驻钉测（2026-12-10）：offset-path 动画 canonicalize
// 写达面（css-motion-1 §offset-path × web-animations-1 §keyframes 转换）——
// apply_single_property offset-path 臂直走 parse_clip_path（无 ray 臂）曾使
// ray() 插值产出在 canonicalize 串化往返 ser1==ser0 恒 None：js_anim/cssa/
// transition 三咨询通道 gCS 恒回落级联静态值（interpolation-005 neutral↔ray
// 全挂、ray↔none 离散翻转 ray 侧全挂勘形定谳）。修复后与静态 apply 同文法
// 裁决单点（parse_offset_path_decl）。钉面：
// ① ray→ray 中程采纳；② none 翻转采纳；③ 非法 ray 拒收（槽位不动恒 None，
//    宁缺勿错契约）；④ 单引号 path canonical（插值发射形）采纳；⑤ 双引号
//    声明原文（离散翻转 verbatim 形）采纳；⑥ 基 none 时 ray 终值采纳。
// https://drafts.fxtf.org/css-motion-1/#offset-path-property

// include! 同模块作用域：canonicalize/ComputedStyle 复用 part193 顶部导入
//（重复 use = E0252）。

fn base_ray() -> ComputedStyle {
    let mut s = ComputedStyle::default();
    s.offset_path = Some("ray(10deg closest-side)".to_string());
    s
}

#[test]
fn test_k336_offset_path_canonicalize_ray_midpoint_adopted() {
    let base = base_ray();
    assert_eq!(
        canonicalize("offset-path", "ray(15deg closest-side)", &base, None).as_deref(),
        Some("ray(15deg closest-side)")
    );
}

#[test]
fn test_k336_offset_path_canonicalize_none_flip_adopted() {
    let base = base_ray();
    assert_eq!(canonicalize("offset-path", "none", &base, None).as_deref(), Some("none"));
}

#[test]
fn test_k336_offset_path_canonicalize_invalid_ray_declined() {
    // 非法 ray（语法裁决单点 parse_offset_path_decl 拒收）→ 槽位不动 →
    // ser1==ser0 → None 回落既有通道（宁缺勿错契约）。
    let base = base_ray();
    assert_eq!(canonicalize("offset-path", "ray(bogus)", &base, None), None);
    assert_eq!(canonicalize("offset-path", "ray(45deg bogus-size)", &base, None), None);
}

#[test]
fn test_k336_offset_path_canonicalize_path_forms_adopted() {
    let base = base_ray();
    // 插值发射形：chrome-canonical 单引号 path('...')。
    assert!(canonicalize("offset-path", "path('M 50 60 H 70')", &base, None).is_some());
    // 离散翻转 verbatim 形：声明双引号原文。
    assert!(canonicalize("offset-path", "path(\"M10 10 h 5\")", &base, None).is_some());
}

#[test]
fn test_k336_offset_path_canonicalize_from_none_base_adopted() {
    // 基样式 offset-path 缺省（none）时 ray 终值采纳（neutral↔ray 对的 ray
    // 侧中程/端点形；neutral 端点解析为 underlying=none 走既有通道）。
    let base = ComputedStyle::default();
    assert_eq!(
        canonicalize("offset-path", "ray(20deg closest-side)", &base, None).as_deref(),
        Some("ray(20deg closest-side)")
    );
}
