// wptfyi-css 刀k378 常驻钉测（2026-12-14）：width/height 动画 echo 纯 px 中间
// 值按静态 used 口径 half-down 整数化（cssom-1 §resolved value 特例 gCS
// width/height 返 used——期望元素 setProperty 后静态读回整数 px，动画 echo
// format_num 保小数使插值页亚位恒差：width-interpolation `1em→10vw` at(0.3)
// expected "35px" got "35.2px" 8F）。canonicalize 为 CT/CSSA/WAAPI 三通道
// echo 共享单点（transition_registry/cssa_registry 均 use 本函数）。钉面：
// ① 亚位 half-down（frac≤0.5 下取整、>0.5 上取整，与静态
//    format_used_px_half_down 同约定）；② 整数/0 端点恒等零漂；
// ③ min-width 域排除（resolved = computed 字面保小数）；
// ④ % 形排除；⑤ 负值回落既有臂（静态 used 侧钳 0、负域即布局伪值）；
// ⑥ sizing 关键字透传门不受影响（kfold 既有行为）。
// https://drafts.csswg.org/cssom-1/#resolved-value-special-case-property-width-height

// include! 同模块作用域：canonicalize/ComputedStyle 复用 part193 顶部导入
//（重复 use = E0252）。

#[test]
fn test_k378_width_echo_half_down_subpixel() {
    // 亚位下取整：frac ≤ 0.5（C1 锚行 at(0.3) = 35.20px）。
    assert_eq!(
        canonicalize("width", "35.20px", &ComputedStyle::default(), None).as_deref(),
        Some("35px")
    );
    assert_eq!(
        canonicalize("width", "54.4px", &ComputedStyle::default(), None).as_deref(),
        Some("54px")
    );
}

#[test]
fn test_k378_width_echo_half_down_boundary_and_up() {
    // half-down 边界：x.5 下取整（与静态 format_used_px_half_down 同形）；
    // frac > 0.5 上取整。
    assert_eq!(
        canonicalize("width", "35.5px", &ComputedStyle::default(), None).as_deref(),
        Some("35px")
    );
    assert_eq!(
        canonicalize("width", "35.6px", &ComputedStyle::default(), None).as_deref(),
        Some("36px")
    );
}

#[test]
fn test_k378_width_echo_integer_and_zero_no_drift() {
    // 整数格点与 0 端点恒等零漂移（at(0)/钳 0 行既有输出形态不变）。
    assert_eq!(
        canonicalize("width", "16px", &ComputedStyle::default(), None).as_deref(),
        Some("16px")
    );
    assert_eq!(
        canonicalize("height", "0.00px", &ComputedStyle::default(), None).as_deref(),
        Some("0px")
    );
}

#[test]
fn test_k378_height_echo_integerized_same_gate() {
    // height 同门（css-sizing height-interp 家族同口径）；100.8 frac>0.5 上取整。
    assert_eq!(
        canonicalize("height", "100.8px", &ComputedStyle::default(), None).as_deref(),
        Some("101px")
    );
}

#[test]
fn test_k378_min_width_excluded_computed_literal() {
    // min/max 域排除：resolved value = computed 字面保小数（插值页 366P/0F
    // 双侧保小数既有口径），整数化只限 width/height。
    assert_eq!(
        canonicalize("min-width", "12.6px", &ComputedStyle::default(), None).as_deref(),
        Some("12.6px")
    );
}

#[test]
fn test_k378_percentage_form_not_integerized() {
    // % 形不匹配纯 px 门：回落 apply+串化既有臂（% 保留）。
    assert_eq!(
        canonicalize("width", "50%", &ComputedStyle::default(), None).as_deref(),
        Some("50%")
    );
}

#[test]
fn test_k378_negative_falls_through_no_integerize() {
    // 负值回落既有臂：静态 used 侧钳 0、动画插值负外推钳 0，echo 层不产
    // 负整数 px 形。
    let got = canonicalize("width", "-5.6px", &ComputedStyle::default(), None);
    assert_ne!(got.as_deref(), Some("-5px"));
    assert_ne!(got.as_deref(), Some("-6px"));
}

#[test]
fn test_k378_sizing_keyword_passthrough_unchanged() {
    // sizing 关键字透传门（kfold 既有行为）在整数化臂之前，不受影响。
    assert_eq!(
        canonicalize("width", "stretch", &ComputedStyle::default(), None).as_deref(),
        Some("stretch")
    );
}
