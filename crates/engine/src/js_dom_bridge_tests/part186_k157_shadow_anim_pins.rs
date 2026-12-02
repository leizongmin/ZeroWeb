// wptfyi-css k157 刀 常驻钉测（2026-11-29）：shadow @keyframes 注册站字面化
// ＋动画 custom property 写达臂——function-shadow-animations 三键判据链单元
// 直证（shadow DOM 端到端由 corpus battery 覆盖）：
// P1 style-system literalize_keyframes_rule（scope 链查表 `--pf()`→'0px'；
//   无函数调用/未知函数名恒等守卫）；
// P2 cssa 咨询链（note_keyframes_literalized 喂入 → width t=0.4 '40px'）；
// P3 写达臂（typed --length 分型 '40px'／untyped 离散 flip t=0.4→'0px'、
//   t=0.6→'100px'）；
// P4 无动画元素咨询 None O(1) 回落（零回归方向守卫）。
// https://drafts.csswg.org/css-mixins-1/#using-custom-functions
// https://drafts.css-houdini.org/css-properties-values-api-1/#animation-of-custom-properties
use zero_css_parser::ast::Rule;

/// 从 fixture 文本抽取首个 @keyframes 规则（钉测辅助；无规则 panic）。
fn k157_extract_keyframes(css: &str) -> zero_css_parser::ast::KeyframesRule {
    let sheet = zero_css_parser::Parser::parse_stylesheet(css);
    for rule in &sheet.rules {
        if let Rule::Keyframes(kf) = rule {
            return kf.clone();
        }
    }
    panic!("k157 pin: no @keyframes in fixture");
}

/// 判据形动画配置（1000s linear paused-forwards 语义——delay 决定 progress）。
fn k157_anim_style(name: &str, delay: f64) -> ComputedStyle {
    let mut s = ComputedStyle::default();
    s.animation_name = vec![name.to_string()];
    s.animation_duration = vec![1000.0];
    s.animation_delay = vec![delay];
    s.animation_timing_function = vec![zero_css_parser::values::TimingFunctionValue::Linear];
    s.animation_fill_mode = vec![zero_css_parser::values::AnimationFillModeValue::Forwards];
    s
}

#[test]
fn test_k157_literalize_keyframes_pins() {
    let doc = parse_html("<html><body><div></div></body></html>");
    let sheets = vec![zero_css_parser::Parser::parse_stylesheet(
        "@function --pf() { result: 0px; } @function --pt() { result: 100px; } div { color: red; }",
    )];
    let mut sys = zero_style_system::StyleSystem::new();
    sys.set_viewport(1280.0, 720.0);
    let _ = sys.compute_styles(&doc, &sheets);

    // 字面化靶：width 臂形＋custom 属性形，from/to 全量求值。
    let mut kf = k157_extract_keyframes(
        "@keyframes --k { from { width: --pf(); --c: --pf(); } to { width: --pt(); --c: --pt(); } }",
    );
    sys.literalize_keyframes_rule(&doc, None, &mut kf);
    let (from, to) = (&kf.keyframes[0], &kf.keyframes[1]);
    assert_eq!(from.declarations[0].value, "0px", "P1 width from literalized");
    assert_eq!(from.declarations[1].value, "0px", "P1 custom from literalized");
    assert_eq!(to.declarations[0].value, "100px", "P1 width to literalized");
    assert_eq!(to.declarations[1].value, "100px", "P1 custom to literalized");

    // 恒等守卫：无函数调用值与未知函数名保持原字面（保守零回归）。
    let mut kf2 = k157_extract_keyframes(
        "@keyframes --k2 { from { width: 10px; --u: --nosuch(); } to { width: 20px; } }",
    );
    sys.literalize_keyframes_rule(&doc, None, &mut kf2);
    assert_eq!(kf2.keyframes[0].declarations[0].value, "10px", "P1 literal unchanged");
    assert_eq!(
        kf2.keyframes[0].declarations[1].value, "--nosuch()",
        "P1 unknown fn unchanged"
    );
}

#[test]
fn test_k157_shadow_anim_consult_pins() {
    // typed 注册源（判据页文档级 @property 形）。
    let psheet = zero_css_parser::Parser::parse_stylesheet(
        "@property --length { syntax: '<length>'; inherits: false; initial-value: 0px; }",
    );
    crate::js_dom_bridge::registered_properties::note_stylesheets(std::slice::from_ref(&psheet));

    // 预字面化 keyframes（face C 喂入形——字面化求值由 P1 钉测直证）。
    let kf = k157_extract_keyframes(
        "@keyframes --anim { from { width: 0px; --length: 0px; --untyped: 0px; } to { width: 100px; --length: 100px; --untyped: 100px; } }",
    );
    crate::js_dom_bridge::cssa_registry::note_keyframes_literalized(std::slice::from_ref(&kf));

    // P2 width：t=0.4 线性 '40px'；t=0 端点 '0px'。
    let v = crate::js_dom_bridge::cssa_registry::query_override_for_sel(
        "#k157w",
        "width",
        &k157_anim_style("--anim", -400.0),
        None,
        None,
    );
    assert_eq!(v.as_deref(), Some("40px"), "P2 width t=0.4");
    let v0 = crate::js_dom_bridge::cssa_registry::query_override_for_sel(
        "#k157w0",
        "width",
        &k157_anim_style("--anim", 0.0),
        None,
        None,
    );
    assert_eq!(v0.as_deref(), Some("0px"), "P2 width t=0");

    // P3 typed：写达臂落 custom_properties → registered computed_value 分型
    // 串化 t=0.4 → '40px'。
    let vt = crate::js_dom_bridge::cssa_registry::query_override_for_sel(
        "#k157l",
        "--length",
        &k157_anim_style("--anim", -400.0),
        None,
        None,
    );
    assert_eq!(vt.as_deref(), Some("40px"), "P3 typed t=0.4");

    // P3 untyped 离散 flip：t=0.4 → from '0px'；t=0.6 → to '100px'。
    let vu4 = crate::js_dom_bridge::cssa_registry::query_override_for_sel(
        "#k157u4",
        "--untyped",
        &k157_anim_style("--anim", -400.0),
        None,
        None,
    );
    assert_eq!(vu4.as_deref(), Some("0px"), "P3 untyped t=0.4 flip-from");
    let vu6 = crate::js_dom_bridge::cssa_registry::query_override_for_sel(
        "#k157u6",
        "--untyped",
        &k157_anim_style("--anim", -600.0),
        None,
        None,
    );
    assert_eq!(vu6.as_deref(), Some("100px"), "P3 untyped t=0.6 flip-to");

    // P4：无动画元素 O(1) None 回落（consult 零回归方向）。
    let quiet = ComputedStyle::default();
    let vn = crate::js_dom_bridge::cssa_registry::query_override_for_sel(
        "#k157q", "width", &quiet, None, None,
    );
    assert!(vn.is_none(), "P4 no-animation element consult None");
}

#[test]
fn test_k157_same_name_union_pin() {
    // P5 tree-scoped 同名并集（face B 合并形）：两 scope 同名 --anim 属性集
    // 互异（width＋--x）——registry 单名，无并集则互相覆盖仅末位存活；
    // 块序对齐声明并集后双属性咨询均命中（判据页三 shadow 同名 --anim 形）。
    let mut merged =
        k157_extract_keyframes("@keyframes --an { from { width: 0px; } to { width: 100px; } }");
    let kf2 = k157_extract_keyframes("@keyframes --an { from { --x: 0px; } to { --x: 100px; } }");
    for (b, s) in merged.keyframes.iter_mut().zip(kf2.keyframes.iter()) {
        b.declarations.extend(s.declarations.iter().cloned());
    }
    crate::js_dom_bridge::cssa_registry::note_keyframes_literalized(&[merged]);
    let vw = crate::js_dom_bridge::cssa_registry::query_override_for_sel(
        "#k157m",
        "width",
        &k157_anim_style("--an", -400.0),
        None,
        None,
    );
    assert_eq!(vw.as_deref(), Some("40px"), "P5 union width");
    let vx = crate::js_dom_bridge::cssa_registry::query_override_for_sel(
        "#k157mx",
        "--x",
        &k157_anim_style("--an", -600.0),
        None,
        None,
    );
    // --x 未注册＝离散 flip（css-values-4 §8.5.6 t≥0.5 → to）：t=0.6 → '100px'。
    assert_eq!(vx.as_deref(), Some("100px"), "P5 union custom flip");
}
