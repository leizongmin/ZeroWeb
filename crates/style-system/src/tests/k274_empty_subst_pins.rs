//! k274（css-variables-1 §substitute-a-var＋css-variables-2 §defining-variables）：
//! 空值替换产物简写 pending 重展开 trim 钉。
//!
//! 语料锚：variable-css-wide-keywords-after-substitution.html「revert-layer
//! after var() substitution takes effect on the cascade」键——`--x` 经
//! revert-layer 回退层 a 空值后，`background: var(--x) green` 的替换产物
//! 以空白起始（" green"），4.6 站重展开被 R2127 首尾空白守卫误拒 → 长属性
//! 移除 → 透明。根因＝守卫约束的是级联声明原文（deferred-ws 不变式），
//! 替换产物不受约束——trim 后交 [`crate::shorthand::expand_one`]。
//! <https://drafts.csswg.org/css-variables-1/#substitute-a-var>

use super::super::*;
use zero_css_parser::Parser as CssParser;

/// 单元素 background-color 视图。
fn bg_color_with_sheet(sheet: &str) -> crate::property::types::ColorValue {
    let html = r#"<html><head></head><body><p id="t"></p></body></html>"#;
    let doc = zero_dom::parse_html(html);
    let mut sys = StyleSystem::new();
    let styles = sys.compute_styles(&doc, &[CssParser::parse_stylesheet(sheet)]);
    let p = doc.query_selector(doc.root(), "#t").expect("#t");
    styles.get(&p).expect("#t style").background_color.clone()
}

#[test]
fn k274_empty_subst_shorthand_consumption_green() {
    // 探针 H 形：空值自定义属性 + 简写消费（尾随字面 token）→ green。
    let c = bg_color_with_sheet("#t { --e: ; background: var(--e) green; }");
    assert_eq!(
        c,
        crate::property::types::ColorValue::Rgba(0, 128, 0, 255),
        "空值替换产物简写重展开落 background-color green"
    );
}

#[test]
fn k274_deferred_revert_layer_wpt_shape_green() {
    // WPT 语料形：@layer 层 a 空值 --x、层 b deferred 形（var() 产物
    // revert-layer）——gather 步骤 2.5 关键字臂（k159 槽 1 目标）回退层 a
    // 空值后，简写消费 `background: var(--x) green` 落 green。
    let c = bg_color_with_sheet(
        "#t { --e2: ; @layer la { --x: ; } @layer lb { --x: var(--e2) revert-layer; } background: var(--x) green; }",
    );
    assert_eq!(
        c,
        crate::property::types::ColorValue::Rgba(0, 128, 0, 255),
        "deferred revert-layer 回退空值后简写消费 green"
    );
}

#[test]
fn k274_empty_only_substitution_removes_longhand() {
    // 零漂移守卫：替换产物整值空白/空 → 简写解析失败 → 长属性移除
    //（IACVT——background-color 非继承 → initial transparent）。
    let c = bg_color_with_sheet("#t { --e: ; background: var(--e); }");
    assert_eq!(
        c,
        crate::property::types::ColorValue::Transparent,
        "空值-only 替换产物维持 IACVT 透明"
    );
}

#[test]
fn k274_pending_reexpansion_trims_leading_ws_payload() {
    // 单元面：4.6 重展开 payload 以空白起始（空值代入产物形）→ trim 后
    // 正常展开；R2127 守卫只约束级联声明原文，不拒替换产物。
    let mut resolved = std::collections::HashMap::new();
    let sentinel = format!("{}background\x01 green", shorthand::ZWSP_SENTINEL_PREFIX);
    resolved.insert("background-color".to_string(), sentinel);
    let out = shorthand::expand_pending_shorthands(resolved);
    assert_eq!(out.get("background-color").map(String::as_str), Some("green"));
}

#[test]
fn k274_pending_reexpansion_trailing_ws_payload_expands() {
    // 单元面：尾随空白产物形（`green var(--e)` 代入形）同放行。
    let mut resolved = std::collections::HashMap::new();
    let sentinel = format!("{}background-color\x01green ", shorthand::ZWSP_SENTINEL_PREFIX);
    resolved.insert("background-color".to_string(), sentinel);
    let out = shorthand::expand_pending_shorthands(resolved);
    assert_eq!(out.get("background-color").map(String::as_str), Some("green"));
}

#[test]
fn k274_pending_reexpansion_invalid_with_ws_still_rejected() {
    // 零漂移守卫：trim 不放行非法值——带空白的垃圾产物维持移除（IACVT）。
    let mut resolved = std::collections::HashMap::new();
    let sentinel = format!("{}font\x01 !!!garbage", shorthand::ZWSP_SENTINEL_PREFIX);
    resolved.insert("font-family".to_string(), sentinel);
    let out = shorthand::expand_pending_shorthands(resolved);
    assert!(!out.contains_key("font-family"));
}

#[test]
fn k274_escaped_ws_shorthand_still_dropped_at_cascade_expand() {
    // R2127 面零漂移：转义首部空白形（级联声明原文域）维持整条丢弃
    //（expands-escapes 驱动形；值串首字符空白＝转义产物，chromium 同判非法）。
    let out = shorthand::expand_shorthands(&[("background".to_string(), " red".to_string(), false, (0, 0, 0))]);
    assert!(out.is_empty(), "声明原文域首部空白守卫不变");
}
