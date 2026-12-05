//! k289：惰性求值函数域槽级不判死钉测（css-values-5 random-item/ident）。
//!
//! 语料锚：cv ident-function-substitution.html 2F（sibling-index() in the
//! ident() argument ×2）＋random-computed.tentative.html 2F＋
//! random-item-unresolvable-argument.html 1F——k288 槽级 IACVT 站把值统一
//! 路由 resolve_var_checked（尾部 k279 ident 求值 None ctx＋var() 全文硬
//! 检），ident(sibling-index())/ident(…random()) 声明提前判死弃置、
//! random-item 未选分支 var(--missing) 硬检失败弃置（arb 双代定谳 P2F=5）。
//! 判据：惰性域值保 raw 直通下游（random-item 选元后代入选中分支；ident()
//! 带上下文于消费面求值），其余值仍 checked＋弃置。
//! <https://drafts.csswg.org/css-values-5/#funcdef-random-item>

use super::super::*;
use super::helpers::make_test_dom;
use zero_css_parser::Parser as CssParser;

#[test]
fn k289_random_item_unselected_branch_var_kept_at_slot() {
    // random-item 未选分支 var(--missing) 不构成槽级 IACVT：声明保 raw 直通
    // 下游（b0 判例选中可解析项得 rgb(1,2,3)；k288 统一 checked 路由曾弃置）。
    let cascaded: HashMap<String, String> = [(
        "color".to_string(),
        "random-item(fixed 0.999, var(--missing), rgb(1, 2, 3))".to_string(),
    )]
    .into_iter()
    .collect();
    let out = resolve_var_in_cascaded(&cascaded, &HashMap::new(), &HashMap::new());
    assert!(
        out.contains_key("color"),
        "random-item lazy branch var() failure must not drop the declaration"
    );
}

#[test]
fn k289_ident_no_ctx_kept_at_slot() {
    // ident() 求值需 sibling/font 上下文（k279 语义），槽级站 None ctx 判死
    // 曾弃置 ident(sibling-index()) 声明（cv view-transition-name 得 none）。
    // 惰性域保 raw 直通＝声明不弃置。
    let cascaded: HashMap<String, String> = [(
        "view-transition-name".to_string(),
        "ident(\"vtl-\" sibling-index())".to_string(),
    )]
    .into_iter()
    .collect();
    let out = resolve_var_in_cascaded(&cascaded, &HashMap::new(), &HashMap::new());
    assert!(
        out.contains_key("view-transition-name"),
        "ident() without ctx must not be judged dead at the slot station"
    );
}

#[test]
fn k289_plain_var_fail_dropped_and_success_substituted() {
    // k288 槽级裁定保留：普通 var() 代入失败 → 弃置（unset 语义）；成功 →
    // 代入值。惰性域分路不回退本判据。
    let cascaded: HashMap<String, String> = [
        ("color".to_string(), "var(--undef)".to_string()),
        ("background-color".to_string(), "var(--def)".to_string()),
    ]
    .into_iter()
    .collect();
    let custom: HashMap<String, String> = [("--def".to_string(), "rgb(1, 2, 3)".to_string())]
        .into_iter()
        .collect();
    let out = resolve_var_in_cascaded(&cascaded, &custom, &HashMap::new());
    assert!(!out.contains_key("color"), "plain var() failure still drops");
    assert_eq!(
        out.get("background-color").map(String::as_str),
        Some("rgb(1, 2, 3)"),
        "plain var() success still substitutes"
    );
}

#[test]
fn k289_random_item_pipeline_selected_item_resolves() {
    // 管线级判例（random-item-unresolvable-argument 固定索引形）：选中分支
    // var(--missing) 缺席 → rgb(1, 2, 3) 生效（k288 曾弃置 → initial 黑）。
    let (mut doc, _html, _body, _div, p) = make_test_dom();
    doc.set_attribute(p, "id", "actual");
    let css = "#actual { color: random-item(fixed 0.999, var(--missing), rgb(1, 2, 3)); }";
    let mut sys = StyleSystem::new();
    let styles = sys.compute_styles(&doc, &[CssParser::parse_stylesheet(css)]);
    let st = styles.get(&p).expect("p style");
    assert_eq!(
        st.color,
        ColorValue::Rgba(1, 2, 3, 255),
        "selected resolvable item wins despite unselected branch var(--missing)"
    );
}
