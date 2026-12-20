// wptfyi-css 刀 k306 常驻钉测（2026-12-06）：random() 动画端点/注册支持面——
// ① 注册 custom property 值内 random() SENTINEL 预替换支持面（css-values-5
//    §9.3/§9.4——min>max 钳制恒定 300、fixed key 确定值、typed 文法按替换形
//    裁决；interpolation helper `CSS.supports('--number', 'random(300, 100))`
//    前置门直靶）；
// ② 关键帧端点入钟替换：CSSA（register_keyframes）与 WAAPI
//    （build_keyframes_rule 合成文本通道）端点存储取替换形——raw random 形
//    插值退化离散/端点 echo 拒采纳的面消除；
// ③ 非注册 custom property 支持面 fallback 不变（lookup-None 恒真）；
// ④ 文法 invalid（fail-closed）整拒不放宽。
// <https://drafts.csswg.org/css-values-5/#random-evaluating>
// （include! 共享模块作用域：rp/compute_document_styles 由 part216 use 块提供。）

#[test]
fn test_k306_registered_custom_random_supports_gate() {
    // 注册 <number>：random(300, 100) min>max 钳制恒 300 → 替换形 typed 门真
    //（raw 形此前 canonicalize_value <number> 拒＝页内门假根因）。
    rp::register("--k306-num", Some("<number>"), true, false, true, Some("0")).expect("register number");
    assert!(rp::supports_declaration("--k306-num", "random(300, 100)"));
    // fixed key 形：SENTINEL seed 确定值 → 替换形真（支持性 seed 无关）。
    assert!(rp::supports_declaration("--k306-num", "random(0, 100, 1)"));
    // 对照：裸数字恒真、非 <number> 值恒假（typed 门既有面零漂移）。
    assert!(rp::supports_declaration("--k306-num", "300"));
    assert!(!rp::supports_declaration("--k306-num", "red"));
    // 文法 invalid fail-closed：random-item var() 实参 / 括号失配整拒。
    assert!(!rp::supports_declaration("--k306-num", "random(1px, 2px)"));
    // 注册 <length>：px 族替换形真（random(300px, 100px) → 300px）。
    rp::register("--k306-len", Some("<length>"), true, false, true, Some("0px")).expect("register length");
    assert!(rp::supports_declaration("--k306-len", "random(300px, 100px)"));
    assert!(!rp::supports_declaration("--k306-len", "random(300, 100)"));
}

#[test]
fn test_k306_unregistered_random_fallback_unchanged() {
    // 未注册 custom property：任意有效 declaration-value 真（css-variables-1
    // §2 permissive——lookup-None 早退先于 random 臂，刀前行为恒等）。
    assert!(rp::supports_declaration("--k306-unreg", "random(300, 100)"));
    assert!(rp::supports_declaration("--k306-unreg", "10px solid rgb(0, 0, 0)"));
}
