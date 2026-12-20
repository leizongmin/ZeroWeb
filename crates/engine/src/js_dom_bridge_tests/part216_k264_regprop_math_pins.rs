// wptfyi-css 刀 k264 常驻钉测（2026-12-04）：注册 custom property math 函数族
// 三站收敛（variables-animation-math-functions 36F ＋ register-property-sign-
// mixed-lengths 6F 域）——
// ① RegisterCalcParser sign()/abs() 叶（css-values-4 §10.10 sign-funcs：结果恒
//    <number>/abs 随同族实参；Pct/MixedLenPct fail-closed）——经 interpolate
//    strict 面（fold_math_endpoint css-parser 通道）与 computed 串化面双通道钉；
// ② math-function 端点折叠（css-parser deg 原子 parse 侧 Number 化弧度 → deg
//    折回；Angle 槽族判＋角单位记号兜底，裸 number 形不认）；
// ③ supports_declaration（css-variables-1 §2 未注册通用接值 ＋ 注册文法
//    canonicalize lenient 面 ＋ math 族判；decl_supported `--` 置顶臂消费面）；
// ④ computed 通道 canonicalize_scalar Angle css-parser 兜底（font-relative rem
//    计算面折 ctx font——注册门拒收面不变，strict 先行零漂移）；
// ⑤ transition strict 车道 `--` 臂（interpolate_property_value_strict 委托
//    registered_properties::interpolate）＋ transition-property dashed-ident
//    文法（style-system apply_property_value pub 面钉）。
// <https://drafts.csswg.org/css-values-4/#sign-funcs>
// <https://drafts.css-houdini.org/css-properties-values-api-1/#animation-of-custom-properties>

use super::super::animation::interpolate_property_value_strict;
use super::super::js_dom_bridge::registered_properties as rp;

fn k264_register_angle(name: &str) {
    rp::register(name, Some("<angle>"), true, false, true, Some("0deg")).expect("register angle");
}

#[test]
fn test_k264_interpolate_sign_angle_endpoints() {
    k264_register_angle("--k264-ang");
    // WPT variables-animation-math-functions 锚定端点对：fold → 裸 deg → lerp。
    assert_eq!(
        rp::interpolate("--k264-ang", "100deg", "calc(sign(20rem - 20px) * 180deg)", 0.5, 16.0).as_deref(),
        Some("140deg")
    );
    // 外推臂（createEasing b=(8y-1)/6 eased t=at）：at(-1)=20deg、at(2)=260deg。
    assert_eq!(
        rp::interpolate("--k264-ang", "calc(sign(20rem - 20px) * 100deg)", "calc(sign(20rem - 20px) * 180deg)", -1.0, 16.0)
            .as_deref(),
        Some("20deg")
    );
    assert_eq!(
        rp::interpolate("--k264-ang", "100deg", "calc(sign(20rem - 20px) * 180deg)", 2.0, 16.0).as_deref(),
        Some("260deg")
    );
    assert_eq!(
        rp::interpolate("--k264-ang", "100deg", "calc(sign(20rem - 20px) * 180deg)", 0.125, 16.0).as_deref(),
        Some("110deg")
    );
}

#[test]
fn test_k264_interpolate_sign_number_and_abs() {
    rp::register("--k264-num", Some("<number>"), true, false, true, Some("0")).expect("register number");
    // sign() 产物恒 <number>（MTNumber 直匹——无单位记号兜底参与）。
    assert_eq!(
        rp::interpolate("--k264-num", "10", "calc(sign(20rem - 20px) * 20)", 0.5, 16.0).as_deref(),
        Some("15")
    );
    // abs() 随同族实参（deg 原子 Number 化弧度 → 角单位记号兜底认角族）。
    k264_register_angle("--k264-abs");
    assert_eq!(
        rp::interpolate("--k264-abs", "0deg", "calc(abs(-15deg) * 2)", 1.0, 16.0).as_deref(),
        Some("30deg")
    );
}

#[test]
fn test_k264_strict_lane_custom_property() {
    k264_register_angle("--k264-ct");
    // transition strict 车道 `--` 臂：plain 对与 math 端点对均 Some。
    assert_eq!(
        interpolate_property_value_strict("--k264-ct", "100deg", "200deg", 0.5).as_deref(),
        Some("150deg")
    );
    assert_eq!(
        interpolate_property_value_strict("--k264-ct", "100deg", "calc(sign(20rem - 20px) * 180deg)", 0.5).as_deref(),
        Some("140deg")
    );
    // 未注册 custom property：interpolate None（strict 同）＝过渡不启动。
    assert!(interpolate_property_value_strict("--k264-none", "100deg", "200deg", 0.5).is_none());
}

#[cfg(feature = "script-runtime")]
#[test]
fn test_k264_supports_custom_property() {
    // `--` 空名保留（css-variables-1 §2 custom-property：dashed-ident 除
    // `--` 本身 reserved——WPT variable-empty-name-reserved
    // `assert_false(CSS.supports("--", "initial"))` 锚定；k264b P2F 收口）。
    assert!(!rp::supports_declaration("--", "initial"));
    assert!(!rp::supports_declaration("--", "10px"));
    // 未注册：任意有效 declaration-value 真；括号失衡亦真（css-variables-1
    // 值面 permissive——upstream register-property-syntax-parsing
    // `assert_valid("*", "unmatched opening bracket is valid :(")` 同锚）。
    assert!(rp::supports_declaration("--k264-sup-x", "10px solid rgb(0, 0, 0)"));
    assert!(rp::supports_declaration("--k264-sup-x", "calc(1px"));
    // 注册 <angle>：裸角真、math 角族真（单位记号兜底）、px 假、裸 number 假。
    k264_register_angle("--k264-sup");
    assert!(rp::supports_declaration("--k264-sup", "100deg"));
    assert!(rp::supports_declaration("--k264-sup", "calc(sign(20rem - 20px) * 180deg)"));
    assert!(!rp::supports_declaration("--k264-sup", "100px"));
    assert!(!rp::supports_declaration("--k264-sup", "calc(5)"));
    // CSS-wide 关键字：注册 custom property 亦受理（Cascade 5 §css-wide-keywords）。
    assert!(rp::supports_declaration("--k264-sup", "inherit"));
    // var() 占位：声明文法面放行（替换后验证）。
    assert!(rp::supports_declaration("--k264-sup", "var(--unk)"));
}

#[test]
fn test_k264_computed_angle_rem_sign_canonical() {
    k264_register_angle("--k264-can");
    let mut map = std::collections::HashMap::new();
    map.insert("--k264-can".to_string(), "calc(sign(20rem - 20px) * 180deg)".to_string());
    // computed 串化面：font-relative rem 计算通道折 ctx font（strict 门拒收面
    // 不变——计算值语义 css-values-4 §6 rem=根字号）。
    let ctx = rp::RegCtx::with_font(16.0);
    assert_eq!(
        rp::computed_value("--k264-can", &map, ctx).as_deref(),
        Some("180deg")
    );
}

#[test]
fn test_k264_transition_property_dashed_ident() {
    // transition-property <custom-ident> 含 dashed-ident（WPT CT 法锚定）——
    // CSSOM 写面文法门 validate_decl_value（shim setProperty 消费面）。
    assert!(zero_style_system::property::apply::validate_decl_value(
        "transition-property",
        "--my-angle, color"
    ));
    // 非 dashed 单 `-` 前缀维持既有拒收面（本刀不扩——首字符门预存语义）。
    assert!(!zero_style_system::property::apply::validate_decl_value(
        "transition-property",
        "-invalid"
    ));
}
