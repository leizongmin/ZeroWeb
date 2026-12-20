//! k285：§2.7.1 相对单位环真值臂＋JS `CSS.registerProperty` 注册镜像桥钉测
//!（css-properties-values-api-1 §dependency-cycles-via-relative-units）。
//!
//! 语料锚：css-values attr-cycle.html attr 33 1F——注册 `<length>` plain em
//! 值＋font-size 经 attr fallback var() 引用＝环 → font-size IACVT 继承回退
//! 16px（与 k263 calc 形「uses parent <unit>」父基旁路分裂——两判例并立）。
//! 红先行：环真值臂钉以 `@property` 规则通道驱动（HEAD 可编译、HEAD 红），
//! JS 桥钉为 face 层新增 API 绿测（语料页 JS 通道由 solo 双臂与电池 e2e 直证）。
//! <https://drafts.css-houdini.org/css-properties-values-api-1/#dependency-cycles-via-relative-units>

use super::super::*;
use super::helpers::make_test_dom;
use zero_css_parser::Parser as CssParser;

const REG_LENGTH: &str = "@property --zzb { syntax: \"<length>\"; inherits: false; initial-value: 4px; }";

#[test]
fn k285_reg_em_cycle_var_ref_font_size_inherits() {
    // plain em 环真值臂：注册 <length> 值 3em＋font-size var() 引用本属性
    // ＝环 → font-size IACVT 继承回退 16px（HEAD 判 48px＝红）。
    let (mut doc, _html, _body, _div, p) = make_test_dom();
    doc.set_attribute(p, "id", "actual");
    let css = format!("{REG_LENGTH}\n#actual {{ --zzb: 3em; font-size: var(--zzb); }}");
    let mut sys = StyleSystem::new();
    let styles = sys.compute_styles(&doc, &[CssParser::parse_stylesheet(&css)]);
    match &styles.get(&p).expect("p style").font_size {
        zero_css_parser::values::LengthValue::Px(v) => assert_eq!(*v, 16.0, "cycle → inherit 16px"),
        other => panic!("expected px font-size, got {other:?}"),
    }
}

#[test]
fn k285_reg_em_cycle_attr_fallback_ref_inherits() {
    // attr-cycle attr 33 原形：font-size 经 attr fallback 引 var(--zzb)
    //（3em）＝同一环 → font-size IACVT 16px（HEAD 判 48px＝红）。
    let (mut doc, _html, _body, _div, p) = make_test_dom();
    doc.set_attribute(p, "id", "actual");
    let css = format!("{REG_LENGTH}\n#actual {{ --zzb: 3em; font-size: attr(unknown type(*), var(--zzb)); }}");
    let mut sys = StyleSystem::new();
    let styles = sys.compute_styles(&doc, &[CssParser::parse_stylesheet(&css)]);
    match &styles.get(&p).expect("p style").font_size {
        zero_css_parser::values::LengthValue::Px(v) => assert_eq!(*v, 16.0, "cycle → inherit 16px"),
        other => panic!("expected px font-size, got {other:?}"),
    }
}

#[test]
fn k285_unregistered_var_ref_no_cycle() {
    // 控制锚（attr 34 通道）：--zzb 未注册 → em 对继承基解析（16×3）非环
    // → 48px 恒同。
    let (mut doc, _html, _body, _div, p) = make_test_dom();
    doc.set_attribute(p, "id", "actual");
    let css = "#actual { --zzb: 3em; font-size: var(--zzb); }";
    let mut sys = StyleSystem::new();
    let styles = sys.compute_styles(&doc, &[CssParser::parse_stylesheet(css)]);
    match &styles.get(&p).expect("p style").font_size {
        zero_css_parser::values::LengthValue::Px(v) => assert_eq!(*v, 48.0, "no registration → 48px"),
        other => panic!("expected px font-size, got {other:?}"),
    }
}

#[test]
fn k285_rem_ref_no_cycle() {
    // rem 根基非 font 相对环（§2.7.1 只 font 相对单位连边 font-size）：
    // 2rem → 32px 恒同（词边界精度——`contains("em")` 子串会误连）。
    let (mut doc, _html, _body, _div, p) = make_test_dom();
    doc.set_attribute(p, "id", "actual");
    let css = "@property --zzr { syntax: \"<length>\"; inherits: false; initial-value: 0px; }\n#actual { --zzr: 2rem; font-size: var(--zzr); }";
    let mut sys = StyleSystem::new();
    let styles = sys.compute_styles(&doc, &[CssParser::parse_stylesheet(css)]);
    match &styles.get(&p).expect("p style").font_size {
        zero_css_parser::values::LengthValue::Px(v) => assert_eq!(*v, 32.0, "rem ≠ font cycle → 32px"),
        other => panic!("expected px font-size, got {other:?}"),
    }
}

#[test]
fn k285_calc_form_parent_basis_anchor() {
    // k263 calc 形判例锚恒同（「uses parent <unit>」父基旁路非环——calc 臂
    // 先离开，环真值臂不劫持）：calc(2em) 父基 16px → 32px。
    let (mut doc, _html, _body, _div, p) = make_test_dom();
    doc.set_attribute(p, "id", "actual");
    let css = format!("{REG_LENGTH}\n#actual {{ --zzb: calc(2em); font-size: var(--zzb); }}");
    let mut sys = StyleSystem::new();
    let styles = sys.compute_styles(&doc, &[CssParser::parse_stylesheet(&css)]);
    match &styles.get(&p).expect("p style").font_size {
        zero_css_parser::values::LengthValue::Px(v) => assert_eq!(*v, 32.0, "calc arm parent basis → 32px"),
        other => panic!("expected px font-size, got {other:?}"),
    }
}

// —— k285 face 层：JS 注册镜像桥钉（新 API，face 才可编译；语料 JS 通道
// 由 attr-cycle solo 双臂与电池 e2e 直证）。镜像为线程局部——每腿显式
// clear 起手（--test-threads=1 单线程串行防串味）。

#[test]
fn k285_js_note_cycle_var_ref_inherits() {
    // JS 注册镜像并入重建表后环真值臂同形生效（attr 33 JS 通道钉面）。
    clear_js_registered_properties();
    note_js_registered_property(
        "--zzj".to_string(),
        Some("<length>".to_string()),
        false,
        Some("4px".to_string()),
    );
    let (mut doc, _html, _body, _div, p) = make_test_dom();
    doc.set_attribute(p, "id", "actual");
    let css = "#actual { --zzj: 3em; font-size: var(--zzj); }";
    let mut sys = StyleSystem::new();
    let styles = sys.compute_styles(&doc, &[CssParser::parse_stylesheet(css)]);
    match &styles.get(&p).expect("p style").font_size {
        zero_css_parser::values::LengthValue::Px(v) => assert_eq!(*v, 16.0, "JS-registered cycle → 16px"),
        other => panic!("expected px font-size, got {other:?}"),
    }
}

#[test]
fn k285_js_clear_reverts_no_cycle() {
    // 文档重置清空镜像 → 未注册行为回归（48px；attr 34 通道）。
    clear_js_registered_properties();
    note_js_registered_property(
        "--zzj".to_string(),
        Some("<length>".to_string()),
        false,
        Some("4px".to_string()),
    );
    clear_js_registered_properties();
    let (mut doc, _html, _body, _div, p) = make_test_dom();
    doc.set_attribute(p, "id", "actual");
    let css = "#actual { --zzj: 3em; font-size: var(--zzj); }";
    let mut sys = StyleSystem::new();
    let styles = sys.compute_styles(&doc, &[CssParser::parse_stylesheet(css)]);
    match &styles.get(&p).expect("p style").font_size {
        zero_css_parser::values::LengthValue::Px(v) => assert_eq!(*v, 48.0, "cleared → 48px"),
        other => panic!("expected px font-size, got {other:?}"),
    }
}

#[test]
fn k285_js_registration_wins_over_property_rule() {
    // 同名双通道：@property 声明 <angle> 后 JS 重注册 <length> → JS 胜出
    //（重建 extend 次序＝注册序近似）→ <length> 环臂生效 16px；若规则胜出
    // 则 <angle> 域不触发环臂（48px 判别面）。
    clear_js_registered_properties();
    note_js_registered_property(
        "--zzk".to_string(),
        Some("<length>".to_string()),
        false,
        Some("4px".to_string()),
    );
    let (mut doc, _html, _body, _div, p) = make_test_dom();
    doc.set_attribute(p, "id", "actual");
    let css = "@property --zzk { syntax: \"<angle>\"; inherits: false; initial-value: 0deg; }\n#actual { --zzk: 3em; font-size: var(--zzk); }";
    let mut sys = StyleSystem::new();
    let styles = sys.compute_styles(&doc, &[CssParser::parse_stylesheet(css)]);
    match &styles.get(&p).expect("p style").font_size {
        zero_css_parser::values::LengthValue::Px(v) => assert_eq!(*v, 16.0, "JS wins → <length> cycle arm → 16px"),
        other => panic!("expected px font-size, got {other:?}"),
    }
}

#[test]
fn k285_marker_invalid_decl_stamped() {
    // marker 数据面钉：typed 分型失败（注册 <length> 声明 red）→ 键裁除＋
    // typed_invalid_custom_props 记名（engine gCS 直读据此落 computed_value
    // initial 兜底＝registered-property-cssom「banana→0px」判例；替换视图
    // 剔除该名＝消费端 var() IACVT 传播，var-reference-registered-properties
    // 判例「空串」）。
    let (mut doc, _html, _body, _div, p) = make_test_dom();
    doc.set_attribute(p, "id", "actual");
    let css = format!("{REG_LENGTH}\n#actual {{ --zzb: red; }}");
    let mut sys = StyleSystem::new();
    let styles = sys.compute_styles(&doc, &[CssParser::parse_stylesheet(&css)]);
    let st = styles.get(&p).expect("p style");
    assert!(
        st.typed_invalid_custom_props.iter().any(|n| n == "--zzb"),
        "invalid decl stamped into side table"
    );
    assert!(
        !st.custom_properties.contains_key("--zzb"),
        "invalid decl key dropped from table"
    );
}

#[test]
fn k285_marker_valid_decl_not_stamped() {
    // 控制锚：合法 <length> 声明不装订标记（旁表恒空、表键保留）。
    let (mut doc, _html, _body, _div, p) = make_test_dom();
    doc.set_attribute(p, "id", "actual");
    let css = format!("{REG_LENGTH}\n#actual {{ --zzb: 5px; }}");
    let mut sys = StyleSystem::new();
    let styles = sys.compute_styles(&doc, &[CssParser::parse_stylesheet(&css)]);
    let st = styles.get(&p).expect("p style");
    assert!(
        st.typed_invalid_custom_props.is_empty(),
        "valid decl must not stamp side table"
    );
    assert!(st.custom_properties.contains_key("--zzb"), "valid decl key kept");
}
