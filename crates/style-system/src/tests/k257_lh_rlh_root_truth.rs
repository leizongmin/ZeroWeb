//! k257：line-height 白名单 Lh/Rlh 放行＋根行高真值位钉面。
//!
//! [`line_height_length_is_valid`] 白名单补 Lh/Rlh 臂（此前 `line-height: 1lh`
//! 写门拒收＝lh-rlh-on-root-001 8F 根因，T2/T3 探针 rlh=normal 实证）；
//! resolve 站 line-height 特殊臂 / font-size 特殊臂根例外（initial 度量基
//! `floor(16×1.164)=18.0`，与 layout `ZW_INT_FONT_METRICS` 默认开同式）；
//! R3766 长度字段 Rlh 臂＋泛型 Rlh 臂接根真值位（k257 环境位——根按
//! cascaded 胜者串预落自身 used line-height，子孙继承）。
//!
//! driving: wptfyi-css k257（css-values lh-rlh-on-root-001 8 键＋
//! rlh-on-root-lengths padding-left 2rlh 直靶；lh-unit-005 保持绿）。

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

/// p1：白名单放行＋根例外基——`:root { line-height: 1lh }` 根自身
/// ＝ initial 度量基 18.0（k257 前写门拒收，line_height 留 Normal）。
#[test]
fn p1_line_height_1lh_root_accepted() {
    let (root, _) = compute_styles_for(
        r#"<html><head></head><body><div id="t"></div></body></html>"#,
        &[":root { line-height: 1lh; }"],
    );
    assert_eq!(
        root.line_height,
        crate::property::types::LineHeightValue::Length(LengthValue::Px(18.0))
    );
}

/// p2：倍数线性——`:root { line-height: 2lh }` = 36.0（非 fallback 单倍）。
#[test]
fn p2_line_height_2lh_root_linear() {
    let (root, _) = compute_styles_for(
        r#"<html><head></head><body><div id="t"></div></body></html>"#,
        &[":root { line-height: 2lh; }"],
    );
    assert_eq!(
        root.line_height,
        crate::property::types::LineHeightValue::Length(LengthValue::Px(36.0))
    );
}

/// p3：rlh 同通道——`:root { line-height: 1rlh }` = 18.0、`2rlh` = 36.0。
#[test]
fn p3_line_height_rlh_root() {
    let (root, _) = compute_styles_for(
        r#"<html><head></head><body><div id="t"></div></body></html>"#,
        &[":root { line-height: 2rlh; }"],
    );
    assert_eq!(
        root.line_height,
        crate::property::types::LineHeightValue::Length(LengthValue::Px(36.0))
    );
}

/// p4：font-size 属性自身 lh/rlh 根例外（css-values-4 同节）——
/// `:root { font-size: 2lh }` = 36.0（k257 前泛型 1.2em 臂解 38.4）。
#[test]
fn p4_font_size_lh_root_exception() {
    let (root, _) = compute_styles_for(
        r#"<html><head></head><body><div id="t"></div></body></html>"#,
        &[":root { font-size: 2lh; }"],
    );
    assert_eq!(root.font_size, LengthValue::Px(36.0));
}

/// p5：rlh-on-root-lengths 直靶镜像——根 73px 行高、根自身
/// `padding-left: 2rlh` = 146（位＝自身 used 73）；子孙同基（继承位）。
#[test]
fn p5_rlh_length_field_root_truth() {
    let (root, t) = compute_styles_for(
        r#"<html><head></head><body><div id="t"></div></body></html>"#,
        &[
            ":root { line-height: 73px; padding-left: 2rlh; }",
            "#t { padding-left: 2rlh; }",
        ],
    );
    assert_eq!(root.padding_left, LengthValue::Px(146.0));
    assert_eq!(t.padding_left, LengthValue::Px(146.0));
}

/// p6：根未声明行高（initial Normal 形）——位＝initial 基 18.0，
/// 子孙 `padding-left: 2rlh` = 36.0（k257 前 19.2 基解 38.4）。
#[test]
fn p6_initial_root_rlh_base() {
    let (_, t) = compute_styles_for(
        r#"<html><head></head><body><div id="t"></div></body></html>"#,
        &["", "#t { padding-left: 2rlh; }"],
    );
    assert_eq!(t.padding_left, LengthValue::Px(36.0));
}

/// p7：Number 形根行高位——`:root { font-size: 20px; line-height: 2 }`，
/// used = 40，子孙 `padding-left: 1rlh` = 40（layout Number 路径精确式同源）。
#[test]
fn p7_number_root_line_height_bit() {
    let (_, t) = compute_styles_for(
        r#"<html><head></head><body><div id="t"></div></body></html>"#,
        &[
            ":root { font-size: 20px; line-height: 2; }",
            "#t { padding-left: 1rlh; }",
        ],
    );
    assert_eq!(t.padding_left, LengthValue::Px(40.0));
}

/// p8（保持绿镜像，b0 亦绿）：非根长度字段 lh 走 R3766 既有臂——
/// `#t { line-height: 50px; height: 1lh }` = 50（本刀只增 Rlh 臂，不动 Lh 臂）。
#[test]
fn p8_nonroot_lh_field_unchanged() {
    let (_, t) = compute_styles_for(
        r#"<html><head></head><body><div id="t"></div></body></html>"#,
        &["#t { line-height: 50px; height: 1lh; }"],
    );
    assert_eq!(t.height, LengthValue::Px(50.0));
}

/// p9：根显式 normal 行高——computed 值保持 Normal（gCS 口径），
/// 位＝floor(16×1.164)=18，子孙 2rlh = 36。
#[test]
fn p9_root_normal_keeps_keyword_and_bit() {
    let (root, t) = compute_styles_for(
        r#"<html><head></head><body><div id="t"></div></body></html>"#,
        &[":root { line-height: normal; }", "#t { padding-left: 2rlh; }"],
    );
    assert_eq!(root.line_height, crate::property::types::LineHeightValue::Normal);
    assert_eq!(t.padding_left, LengthValue::Px(36.0));
}

/// p10：泛型 Rlh 臂无根上下文回落 initial 常数——独立 resolve_length
/// `Rlh(2)` @16 = 36（消费端 unwrap_or 同源口径）。
#[test]
fn p10_generic_rlh_fallback_initial_base() {
    let px = crate::computed::resolve_length(&LengthValue::Rlh(2.0), 16.0, None, None);
    assert_eq!(px, 36.0);
}
