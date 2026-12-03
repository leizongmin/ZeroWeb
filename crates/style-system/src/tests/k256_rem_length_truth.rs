//! k256：rem 根真值长度槽钉面（resolve 阶段）。
//!
//! [`RootRelativeMetrics`] 新增 `font_size` 位（resolve 入口从 k252
//! `ComputedStyle.root_font_size` 环境位注入）→ `resolve_length_inner` Rem 臂
//! ＋line-height Rem 臂＋CalcContext.root_font_size——此前恒 16px 约定，
//! `:root{font-size:50px}` 下 `margin-left: 2rem` 解 32 而应 100。
//! font-size 属性自身 rem＝initial 16 例外（同节）不受影响。
//!
//! driving: wptfyi-css k256（css-values rem-unit-root-element 3 键直靶：
//! margin/padding/line-height 2rem 应 100px；update-subpixel-rem-unit
//! ＋progress-computed rem-in-calc 键群同通道）。

use crate::ComputedStyle;
use zero_css_parser::values::LengthValue;
use zero_dom::parse_html;

fn compute_styles_for(html: &str, stylesheets: &[&str]) -> (ComputedStyle, ComputedStyle) {
    let doc = parse_html(html);
    let sheets: Vec<_> = stylesheets
        .iter()
        .map(|s| zero_css_parser::Parser::parse_stylesheet(s))
        .collect();
    let mut sys = crate::StyleSystem::new();
    sys.set_viewport(800.0, 600.0);
    let styles = sys.compute_styles(&doc, &sheets);
    let root = doc.query_selector(doc.root(), "html").expect("html element");
    let t = doc.query_selector(doc.root(), "#t").expect("#t");
    (
        styles.get(&root).expect("root style").clone(),
        styles.get(&t).expect("#t style").clone(),
    )
}

/// s1：rem 基随 :root 真值——root 50px、`margin-left: 2rem` = 100
///（rem-unit-root-element marginLeft 镜像；k256 前按 16 基解 32）。
#[test]
fn s1_margin_rem_root_truth() {
    let (_, t) = compute_styles_for(
        r#"<html><head></head><body><div id="t"></div></body></html>"#,
        &[":root { font-size: 50px; }", "#t { margin-left: 2rem; }"],
    );
    assert_eq!(t.margin_left, LengthValue::Px(100.0));
}

/// s2：padding 同通道——root 50px、`padding-top: 2rem` = 100。
#[test]
fn s2_padding_rem_root_truth() {
    let (_, t) = compute_styles_for(
        r#"<html><head></head><body><div id="t"></div></body></html>"#,
        &[":root { font-size: 50px; }", "#t { padding-top: 2rem; }"],
    );
    assert_eq!(t.padding_top, LengthValue::Px(100.0));
}

/// s3：line-height Rem 臂同真值——root 50px、`line-height: 2rem` = 100
///（此前臂内恒 16）。
#[test]
fn s3_line_height_rem_root_truth() {
    let (_, t) = compute_styles_for(
        r#"<html><head></head><body><div id="t"></div></body></html>"#,
        &[":root { font-size: 50px; }", "#t { line-height: 2rem; }"],
    );
    assert_eq!(
        t.line_height,
        crate::property::types::LineHeightValue::Length(LengthValue::Px(100.0))
    );
}

/// s4：根元素自身属性同真值（页直靶元素即 :root）——root 50px、
/// 根自身 `margin-left: 2rem` = 100（环境位在 font-size 预应用后已写自身 Px）。
#[test]
fn s4_root_own_margin_rem_truth() {
    let (root, _) = compute_styles_for(
        r#"<html><head></head><body><div id="t"></div></body></html>"#,
        &[":root { font-size: 50px; margin-left: 2rem; }"],
    );
    assert_eq!(root.margin_left, LengthValue::Px(100.0));
}

/// s5：calc 内 rem 叶同根真值基——root 10px、`width: calc(2rem + 2px)` = 22。
#[test]
fn s5_calc_rem_root_truth() {
    let (_, t) = compute_styles_for(
        r#"<html><head></head><body><div id="t"></div></body></html>"#,
        &[":root { font-size: 10px; }", "#t { width: calc(2rem + 2px); }"],
    );
    assert_eq!(t.width, LengthValue::Px(22.0));
}

/// s6：未声明 :root font-size（initial 16 形）回落旧约定零漂移——
/// `margin-left: 2rem` = 32（k256 前行为恒等）。
#[test]
fn s6_initial_root_falls_back_16() {
    let (_, t) = compute_styles_for(
        r#"<html><head></head><body><div id="t"></div></body></html>"#,
        &["", "#t { margin-left: 2rem; }"],
    );
    assert_eq!(t.margin_left, LengthValue::Px(32.0));
}

/// r1：em（own）/rem（root）基准分离——root 10px、#t font-size 2em = 20px、
/// `margin-left: 1rem` = 10（≠ em 基 20，两基准非同值巧合）。
#[test]
fn r1_em_rem_basis_separation() {
    let (_, t) = compute_styles_for(
        r#"<html><head></head><body><div id="t"></div></body></html>"#,
        &[
            ":root { font-size: 10px; }",
            "#t { font-size: 2em; margin-left: 1rem; }",
        ],
    );
    assert_eq!(t.margin_left, LengthValue::Px(10.0));
    assert_eq!(t.font_size, LengthValue::Px(20.0));
}

/// r2：font-size 属性自身 rem＝initial 16 例外（css-values-4 §rem 同节）——
/// `:root { font-size: 2rem }` 根自身字号 = 32（16 基），非循环自引。
#[test]
fn r2_font_size_rem_initial_base() {
    let (root, _) = compute_styles_for(
        r#"<html><head></head><body><div id="t"></div></body></html>"#,
        &[":root { font-size: 2rem; }"],
    );
    assert_eq!(root.font_size, LengthValue::Px(32.0));
}

/// r3：根 font-size 非 Px 形（2rem 未归一化）→ 环境位 None → 子孙 rem
/// 回落 16 约定（既有行为记档；Rem 形 font-size 归一化挂账 FIXME）。
#[test]
fn r3_rem_form_font_size_fallback() {
    let (_, t) = compute_styles_for(
        r#"<html><head></head><body><div id="t"></div></body></html>"#,
        &[":root { font-size: 2rem; }", "#t { margin-left: 2rem; }"],
    );
    assert_eq!(t.margin_left, LengthValue::Px(32.0));
}

/// r4：16px 显式声明与真值恒等面——root 16px、`margin-left: 2rem` = 32
///（真值 = 约定值，无漂移）。
#[test]
fn r4_declared_16_identity() {
    let (_, t) = compute_styles_for(
        r#"<html><head></head><body><div id="t"></div></body></html>"#,
        &[":root { font-size: 16px; }", "#t { margin-left: 2rem; }"],
    );
    assert_eq!(t.margin_left, LengthValue::Px(32.0));
}
