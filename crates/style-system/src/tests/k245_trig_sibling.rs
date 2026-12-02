//! k245：rotate/scale 独立属性 trig 域 sibling 通道钉面（CSS Values 5
//! §tree-counting）。
//!
//! apply_advanced rotate/scale 槽此前四参不带 sibling → TreeCounting 叶
//! eval fail-closed None → `sin-cos-tan-computed` 6 键 + `acos-asin-atan-
//! atan2-computed` 4 键 got 'none'。修复＝parse_individual_rotate/scale →
//! parse_angle_or_math/parse_finite_number_math → eval_calc_with_font 三参
//! sibling 穿线；animation/transform() 函数臂等其余消费方保持 None 口径
//! （行为零变）。
//!
//! #t 为父 div 第 2 个元素子（共 2 个）→ sibling-index()=2：
//! sin(2π)≈−2.4e-16、cos(2π)=1、tan(2π)≈0；acos(cos(360deg))=0deg、
//! asin(sin(360deg))≈0deg、atan(tan(360deg))≈0deg。EOF 缺收括号形按
//! css-syntax-3 §5.3.11 consume-function 容错文法受理（paren_fix）。
//!
//! driving: wptfyi-css k245（rotate-scale trig 10 键）。

use crate::ComputedStyle;
use zero_css_parser::values::TransformFunction;
use zero_dom::parse_html;

fn compute_decls(decls: &str) -> ComputedStyle {
    let html = format!(
        r#"<html><head><style>#t {{ {decls} }}</style></head><body><div><div></div><div id="t"></div></div></body></html>"#
    );
    let doc = parse_html(&html);
    let stylesheets = vec![zero_css_parser::Parser::parse_stylesheet(&format!("#t {{ {decls} }}"))];
    let mut sys = crate::StyleSystem::new();
    sys.set_viewport(800.0, 600.0);
    let styles = sys.compute_styles(&doc, &stylesheets);
    let t = doc.query_selector(doc.root(), "#t").expect("#t");
    styles.get(&t).expect("style").clone()
}

/// scale 槽数学函数快路径（`Scale(n, Some(n))`）sibling 真值：index=2 →
/// `calc(sibling-index())`=2、`sin(pi * sibling-index())`≈0、`cos(...)`=1、
/// `tan(...)`≈0（sin-cos-tan-computed 页形，type number 槽）。
#[test]
fn scale_trig_sibling_truth() {
    let s = compute_decls("scale: calc(sibling-index());");
    assert!(
        matches!(s.individual_scale, Some(TransformFunction::Scale(n, Some(sy))) if n == 2.0 && sy == 2.0),
        "scale 应 2（sibling-index()=2），got {:?}",
        s.individual_scale
    );
    let s = compute_decls("scale: calc(sin(pi * sibling-index()));");
    assert!(
        matches!(s.individual_scale, Some(TransformFunction::Scale(n, Some(_))) if n.abs() < 1e-9),
        "scale 应 ≈0（sin(2π)），got {:?}",
        s.individual_scale
    );
    let s = compute_decls("scale: calc(cos(pi * sibling-index()));");
    assert!(
        matches!(s.individual_scale, Some(TransformFunction::Scale(n, Some(_))) if (n - 1.0).abs() < 1e-9),
        "scale 应 1（cos(2π)），got {:?}",
        s.individual_scale
    );
    let s = compute_decls("scale: calc(tan(pi * sibling-index()));");
    assert!(
        matches!(s.individual_scale, Some(TransformFunction::Scale(n, Some(_))) if n.abs() < 1e-9),
        "scale 应 ≈0（tan(2π)），got {:?}",
        s.individual_scale
    );
}

/// rotate 槽角度快路径（`RotateZ(deg)`）sibling 真值：`45deg * index`=90deg、
/// acos(cos(180deg * index))=0deg、asin/atan 同 ≈0（acos-asin-atan-atan2-
/// computed 页形，type angle 槽）。
#[test]
fn rotate_trig_sibling_truth() {
    let s = compute_decls("rotate: calc(sibling-index() * 45deg);");
    assert!(
        matches!(s.individual_rotate, Some(TransformFunction::RotateZ(d)) if (d - 90.0).abs() < 1e-9),
        "rotate 应 90deg（45deg × sibling-index()=2），got {:?}",
        s.individual_rotate
    );
    let s = compute_decls("rotate: calc(acos(cos(180deg * sibling-index())));");
    assert!(
        matches!(s.individual_rotate, Some(TransformFunction::RotateZ(d)) if d.abs() < 1e-9),
        "rotate 应 0deg（acos(cos(360deg))），got {:?}",
        s.individual_rotate
    );
    let s = compute_decls("rotate: calc(asin(sin(180deg * sibling-index())));");
    assert!(
        matches!(s.individual_rotate, Some(TransformFunction::RotateZ(d)) if d.abs() < 1e-9),
        "rotate 应 ≈0deg（asin(sin(360deg))），got {:?}",
        s.individual_rotate
    );
    let s = compute_decls("rotate: calc(atan(tan(180deg * sibling-index())));");
    assert!(
        matches!(s.individual_rotate, Some(TransformFunction::RotateZ(d)) if d.abs() < 1e-9),
        "rotate 应 ≈0deg（atan(tan(360deg))），got {:?}",
        s.individual_rotate
    );
}

/// EOF 缺收括号形（WPT 页字面缺 `)`）经 paren_fix 容错文法受理，求值与
/// 平衡形一致。rotate 槽页形为反三角（angle 产出；sin/cos/tan 为 number
/// 产出，槽型别门按设计拒收——control 形不在此列）；scale 槽页形为 sin
///（number 槽合法受理，sin-cos-tan-computed 字面缺 `)` 驱动）。
#[test]
fn eof_paren_fix_sibling() {
    let s = compute_decls("rotate: calc(acos(cos(pi * sibling-index()));");
    assert!(
        matches!(s.individual_rotate, Some(TransformFunction::RotateZ(d)) if d.abs() < 1e-9),
        "rotate EOF 形应受理并求值 0deg（acos(cos(2π))），got {:?}",
        s.individual_rotate
    );
    let s = compute_decls("scale: calc(sin(pi * sibling-index());");
    assert!(
        matches!(s.individual_scale, Some(TransformFunction::Scale(n, Some(_))) if n.abs() < 1e-9),
        "scale EOF 形应受理并求值 ≈0（sin(2π)），got {:?}",
        s.individual_scale
    );
}

/// 控制形不回归：无 tree-counting 叶的既有形（`sin(pi)`、裸 `scale: 2`、
/// `rotate: 45deg`）与 animation 通道 None 口径不受本次穿线扰动。
#[test]
fn control_forms_unchanged() {
    let s = compute_decls("scale: calc(sin(pi));");
    assert!(
        matches!(s.individual_scale, Some(TransformFunction::Scale(n, Some(_))) if n.abs() < 1e-9),
        "控制形 sin(pi) 应 ≈0，got {:?}",
        s.individual_scale
    );
    let s = compute_decls("scale: 2; rotate: 45deg;");
    assert!(
        matches!(s.individual_scale, Some(TransformFunction::Scale(n, Some(sy))) if n == 2.0 && sy == 2.0),
        "裸 scale: 2 不回归，got {:?}",
        s.individual_scale
    );
    assert!(
        matches!(s.individual_rotate, Some(TransformFunction::RotateZ(d)) if (d - 45.0).abs() < 1e-9),
        "裸 rotate: 45deg 不回归，got {:?}",
        s.individual_rotate
    );
    // 不可求值叶（无 DOM 视图的消费方）维持 fail-closed：parse 层
    // parse_individual_scale(…, None) 拒 sibling 叶（animation 通道既有口径）。
    let parsed = zero_css_parser::values::parse_individual_scale("calc(sibling-index())", None, None);
    assert!(parsed.is_none(), "None 口径 sibling 叶应保持 fail-closed");
}
