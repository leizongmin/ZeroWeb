//! k258：line-height 依赖环消费站钉面（css-properties-values-api-1 §2.7.1）。
//!
//! 注册 `<length>` 自订属性值含 lh/rlh 单位 → 与 line-height 连边；
//! line-height 声明经 var() 引用后代入产物含 lh（原声明文本无）→ 环闭合 →
//! 整声明 IACVT（css-variables-1 §3：fallback 不触发，属性回 initial）。
//! 消费站拦截在 4.5 var 代入后、apply 前——typed 站（k248）③b 同时把
//! lh/rlh 形保 raw 直通（§2.7.1 两注册通道同规范）。
//!
//! driving: wptfyi-css k257 电池 pva P2F=2（unit-cycles.html「Fallback may
//! not use line-height-relative units」/「Fallback not triggered while
//! inside lh unit cycle」——k257 白名单放行使 b0 拒收偶然绿翻红）。

use crate::ComputedStyle;
use zero_css_parser::values::LengthValue;
use zero_dom::parse_html;

fn compute_style_for(html: &str, stylesheets: &[&str]) -> ComputedStyle {
    let doc = parse_html(html);
    let sheets: Vec<_> = stylesheets
        .iter()
        .map(|s| zero_css_parser::Parser::parse_stylesheet(s))
        .collect();
    let mut sys = crate::StyleSystem::new();
    sys.set_viewport(800.0, 600.0);
    let styles = sys.compute_styles(&doc, &sheets);
    let t = doc.query_selector(doc.root(), "#t").expect("#t");
    styles.get(&t).expect("#t style").clone()
}

const REG: &str = "@property --lhp { syntax: '<length>'; inherits: false; initial-value: 0px; }";

/// p1：环闭合主形——`--lhp: 2lh` 注册 `<length>` 值含 lh，line-height 经
/// var() 引用 → 整声明 IACVT → unset→inherit（line-height 继承属性）＝
/// body 13px（unit-cycles 形无祖先声明 → normal，同 unset 语义位）。
#[test]
fn p1_lh_cycle_var_reference_iacvt() {
    let t = compute_style_for(
        r#"<html><head></head><body><div id="t"></div></body></html>"#,
        &[
            REG,
            "body { font-size: 11px; line-height: 13px; }",
            "#t { --lhp: 2lh; line-height: var(--lhp); }",
        ],
    );
    assert_eq!(
        t.line_height,
        crate::property::types::LineHeightValue::Length(LengthValue::Px(13.0)),
        "lh 环闭合 → 声明 IACVT → unset 继承 body 13px（非 36/38.4 环解形）"
    );
}

/// p2：fallback 链内引用同环——`var(--nope, var(--lhp))` 代入产物含 lh
///（原声明文本无 lh 单位）→ IACVT → unset 继承 body 13px
///（unit-cycles「Fallback may not use line-height-relative units」形）。
#[test]
fn p2_lh_cycle_via_fallback_chain_iacvt() {
    let t = compute_style_for(
        r#"<html><head></head><body><div id="t"></div></body></html>"#,
        &[
            REG,
            "body { font-size: 11px; line-height: 13px; }",
            "#t { --lhp: 2lh; line-height: var(--nope, var(--lhp)); }",
        ],
    );
    assert_eq!(
        t.line_height,
        crate::property::types::LineHeightValue::Length(LengthValue::Px(13.0)),
        "fallback 链命中 lh 环 → 整声明 IACVT → 继承 13px"
    );
}

/// p3：环内 fallback 不触发——`var(--lhp, 42px)` 属性存在即代入（fallback
/// 不用）且代入产物含 lh → IACVT → 继承 13px（unit-cycles「Fallback not
/// triggered while inside lh unit cycle」形；非 42px）。
#[test]
fn p3_fallback_not_triggered_inside_lh_cycle() {
    let t = compute_style_for(
        r#"<html><head></head><body><div id="t"></div></body></html>"#,
        &[
            REG,
            "body { font-size: 11px; line-height: 13px; }",
            "#t { --lhp: 2lh; line-height: var(--lhp, 42px); }",
        ],
    );
    assert_eq!(
        t.line_height,
        crate::property::types::LineHeightValue::Length(LengthValue::Px(13.0)),
        "环内 fallback 42px 不触发 → IACVT 继承 13px"
    );
}

/// p3b：无祖先行高声明的 WPT 原形——unset 继承链到根 initial → Normal
///（unit-cycles 期望「normal」的直映形）。
#[test]
fn p3b_iacvt_inherits_to_initial_normal() {
    let t = compute_style_for(
        r#"<html><head></head><body><div id="t"></div></body></html>"#,
        &[REG, "#t { --lhp: 2lh; line-height: var(--lhp); }"],
    );
    assert_eq!(
        t.line_height,
        crate::property::types::LineHeightValue::Normal,
        "无祖先行高声明 → IACVT 继承链达 initial → normal"
    );
}

/// p4：直写 fallback（作者面 lh 已在声明文本内）不算环——
/// `var(--undef, 2lh)` 代入产物 lh 来自声明原文 → 保留解析（非 IACVT）。
/// 保护臂：基＝根真值位 18（k257 非根近似臂）→ 2lh = 36。
#[test]
fn p4_authored_fallback_lh_kept() {
    let t = compute_style_for(
        r#"<html><head></head><body><div id="t"></div></body></html>"#,
        &[
            "body { font-size: 11px; line-height: 13px; }",
            "#t { line-height: var(--undef, 2lh); }",
        ],
    );
    assert_eq!(
        t.line_height,
        crate::property::types::LineHeightValue::Length(LengthValue::Px(36.0)),
        "声明原文自带 lh＝作者直写（非环引入）→ 正常解析"
    );
}

/// p5：非 line-height 消费方不受环站影响——height: var(--lhp)（--lhp: 2lh）
/// 正常解析（§2.7.1 边只对 line-height/font-size 槽）。k287 裁定取代：非环
/// 域 typed 声明元素绝对化（2×11×1.2＝26.4，css-values-4 UA 惯例 1lh≈1.2em
/// 近似基——旧观测 25.608 为消费端 1.164 基残形）。
#[test]
fn p5_non_line_height_consumer_resolves() {
    let t = compute_style_for(
        r#"<html><head></head><body><div id="t"></div></body></html>"#,
        &[
            REG,
            "body { font-size: 11px; }",
            "#t { --lhp: 2lh; height: var(--lhp); }",
        ],
    );
    assert!(
        matches!(t.height, LengthValue::Px(v) if (v - 26.4).abs() < 0.05),
        "非 line-height 消费方无环边 → typed 绝对化 26.4，got {:?}",
        t.height
    );
}

/// p6：未注册链同收口——未注册 `--lhu: 3lh` 经 var() 代入 line-height
/// 产物含 lh → IACVT → unset 继承 body 13px（unit-cycles「detected via
/// var references」形——规范边按注册属性定义，代入文本级检测覆盖链式
/// 透传，测试期望即此形）。
#[test]
fn p6_unregistered_chain_still_iacvt() {
    let t = compute_style_for(
        r#"<html><head></head><body><div id="t"></div></body></html>"#,
        &[
            "body { font-size: 11px; line-height: 13px; }",
            "#t { --lhu: 3lh; line-height: var(--lhu); }",
        ],
    );
    assert_eq!(
        t.line_height,
        crate::property::types::LineHeightValue::Length(LengthValue::Px(13.0)),
        "未注册链代入产物含 lh → 同 IACVT → 继承 13px"
    );
}
