//! k288：var() 引用环全判据＋注册属性 IACVT 计算值兜底钉测
//!（css-variables-1 §3.4 Cycles × css-properties-values-api-1 §3 compute
//! the value）。
//!
//! 语料锚：pva var-reference-registered-properties-cycles.html 4F（test2/3/4/5）
//! ＋var-reference-registered-properties.html「Empty universal」1F。判据：
//! 环成员注册维分路（typed → initial、universal/未注册 → guaranteed-invalid
//! 除名）；消费端注册属性代入失败（IACVT）typed → initial（消费端引用按
//! 计算值替换成功）、universal → guaranteed-invalid（gCS 直读 ''）；
//! `--x:;` 空值声明合法（custom 值文法 `<declaration-value>?`）。
//! 红先行：钉以 @property 规则通道驱动（HEAD 可编译、HEAD 红）。
//! <https://drafts.csswg.org/css-variables-1/#cycles>
//! <https://drafts.css-houdini.org/css-properties-values-api-1/#compute-the-value>

use super::super::*;
use super::helpers::make_test_dom;
use zero_css_parser::Parser as CssParser;

fn table_of(st: &ComputedStyle) -> &std::collections::HashMap<String, String> {
    &st.custom_properties
}

/// 注册 `<length>` @property 规则文本（inherits:false——消费元素从 initial 起算）。
fn reg_len(name: &str, init: &str) -> String {
    format!("@property {name} {{ syntax: \"<length>\"; inherits: false; initial-value: {init}; }}")
}

/// 注册 universal `*` @property 规则文本（initial 可缺省——仅 typed 形强制）。
fn reg_universal(name: &str, init: Option<&str>) -> String {
    let iv = init.map(|v| format!(" initial-value: {v};")).unwrap_or_default();
    format!("@property {name} {{ syntax: \"*\"; inherits: false;{iv} }}")
}

#[test]
fn k288_cycle_typed_member_stamped_and_consumed() {
    // 注册∧未注册环（cycles 页 test2 域）：--k2a(typed)↔--k2ua(未注册) 成环
    // → typed 成员裁 initial 1px（消费端 var() 引用按计算值替换成功——b/c
    // 得 1px 非 fallback 30px）、未注册成员除名（消费端走 fallback/IACVT）；
    // 无 fallback 的 typed 消费端 --k2e 代入失败 → initial 5px。
    let (mut doc, _html, _body, _div, p) = make_test_dom();
    doc.set_attribute(p, "id", "actual");
    let css = format!(
        "{} {}\n#actual {{ --k2a: var(--k2ua, 10px); --k2ua: var(--k2a, 20px);\n\
         --k2b: var(--k2a, 30px); --k2d: var(--k2ua, 40px); --k2e: var(--k2ua); }}",
        reg_len("--k2a", "1px"),
        reg_len("--k2e", "5px")
    );
    let mut sys = StyleSystem::new();
    let styles = sys.compute_styles(&doc, &[CssParser::parse_stylesheet(&css)]);
    let st = styles.get(&p).expect("p style");
    let t = table_of(st);
    assert_eq!(
        t.get("--k2a").map(String::as_str),
        Some("1px"),
        "typed cycle member → initial"
    );
    assert!(!t.contains_key("--k2ua"), "unregistered cycle member removed");
    assert_eq!(
        resolve_var_checked(t.get("--k2b").expect("k2b raw"), t).as_deref(),
        Some("1px"),
        "consumer substitutes member computed value (not fallback)"
    );
    assert_eq!(
        resolve_var_checked("var(--k2ua, 40px)", t).as_deref(),
        Some("40px"),
        "removed member reference → fallback"
    );
    assert_eq!(
        t.get("--k2e").map(String::as_str),
        Some("5px"),
        "typed IACVT consumer → initial"
    );
}

#[test]
fn k288_unreg_cycle_typed_consumer_initial() {
    // 双未注册环（cycles 页 test3 域）：--k3ua↔--k3ub 成环双除名 → 消费端
    // typed 属性无 fallback 代入失败 → initial 回填（--k3b 表值 2px＝top
    // 槽引用得 2px 的表级判据）、带 fallback 消费端维持 fallback 消费。
    let (mut doc, _html, _body, _div, p) = make_test_dom();
    doc.set_attribute(p, "id", "actual");
    let css = format!(
        "{} {}\n#actual {{ --k3ua: var(--k3ub, 10px); --k3ub: var(--k3ua, 20px);\n\
         --k3a: var(--k3ua, 30px); --k3b: var(--k3ua); --k3d: var(--k3ub, 40px); }}",
        reg_len("--k3b", "2px"),
        reg_len("--k3d", "4px")
    );
    let mut sys = StyleSystem::new();
    let styles = sys.compute_styles(&doc, &[CssParser::parse_stylesheet(&css)]);
    let st = styles.get(&p).expect("p style");
    let t = table_of(st);
    assert!(!t.contains_key("--k3ua"), "unregistered cycle member removed");
    assert!(!t.contains_key("--k3ub"), "unregistered cycle member removed");
    assert_eq!(
        resolve_var_checked(t.get("--k3a").expect("k3a raw"), t).as_deref(),
        Some("30px"),
        "fallback consumer keeps fallback"
    );
    assert_eq!(
        t.get("--k3b").map(String::as_str),
        Some("2px"),
        "typed IACVT consumer → initial"
    );
    assert_eq!(
        resolve_var_checked(t.get("--k3d").expect("k3d raw"), t).as_deref(),
        Some("40px"),
        "chained fallback consumer resolves"
    );
}

#[test]
fn k288_universal_cycle_consumer_removed_marked() {
    // universal∧未注册环（cycles 页 test4 域）：--k4a('*' 无 initial)↔--k4ua
    // 成环 → 成员维持除名；消费端 universal --k4c 代入失败 → 除名＋IACVT
    // 标记旁表（gCS 直读 guaranteed-invalid ''——initial 'circle' 不兜底）；
    // 带 fallback 消费端 --k4b 维持 fallback 消费。
    let (mut doc, _html, _body, _div, p) = make_test_dom();
    doc.set_attribute(p, "id", "actual");
    let css = format!(
        "{}\n#actual {{ --k4a: var(--k4ua, hello); --k4ua: var(--k4a, world);\n\
         --k4b: var(--k4ua, meow); --k4c: var(--k4ua); }}",
        reg_universal("--k4a", None),
    );
    let css2 = reg_universal("--k4c", Some("circle"));
    let mut sys = StyleSystem::new();
    let styles = sys.compute_styles(
        &doc,
        &[CssParser::parse_stylesheet(&css), CssParser::parse_stylesheet(&css2)],
    );
    let st = styles.get(&p).expect("p style");
    let t = table_of(st);
    assert!(!t.contains_key("--k4a"), "universal cycle member removed");
    assert!(!t.contains_key("--k4c"), "universal IACVT consumer removed");
    assert!(
        st.typed_invalid_custom_props.iter().any(|n| n == "--k4c"),
        "universal IACVT consumer marked"
    );
    assert_eq!(
        resolve_var_checked(t.get("--k4b").expect("k4b raw"), t).as_deref(),
        Some("meow"),
        "fallback consumer keeps fallback"
    );
}

#[test]
fn k288_universal_iacvt_color_unset_inherit() {
    // universal inherits 环（cycles 页 test5 域）：--k5a↔--k5b 成环双除名；
    // 消费端 --k5c（引用环成员）/--k5e（引用未知名）代入失败 → 除名＋标记；
    // color 槽 var(--k5e) 失败 → unset 继承父绿（非 initial 黑）。
    let (mut doc, _html, _body, div, p) = make_test_dom();
    doc.set_attribute(div, "id", "main");
    doc.set_attribute(p, "id", "actual");
    let css = format!(
        "{} {} {}\n#main {{ color: green; }}\n#actual {{ --k5a: var(--k5b, hello); --k5b: var(--k5a, world);\n\
         --k5c: var(--k5a); --k5e: var(--k5unknown); color: var(--k5e); }}",
        reg_universal("--k5a", None),
        reg_universal("--k5c", None),
        reg_universal("--k5e", None)
    );
    let mut sys = StyleSystem::new();
    let styles = sys.compute_styles(&doc, &[CssParser::parse_stylesheet(&css)]);
    let st = styles.get(&p).expect("p style");
    let t = table_of(st);
    assert!(!t.contains_key("--k5a"), "universal cycle member removed");
    assert!(!t.contains_key("--k5c"), "universal IACVT consumer removed");
    assert!(
        st.typed_invalid_custom_props.iter().any(|n| n == "--k5c"),
        "universal IACVT consumer marked"
    );
    assert!(
        st.typed_invalid_custom_props.iter().any(|n| n == "--k5e"),
        "universal IACVT consumer marked"
    );
    assert!(!t.contains_key("--k5e"), "universal IACVT consumer removed");
    assert_eq!(
        st.color,
        ColorValue::Rgba(0, 128, 0, 255),
        "color slot IACVT → inherit parent green"
    );
    let _ = div;
}

#[test]
fn k288_empty_custom_value_inline_kept() {
    // 空值声明合法（var-reference-registered-properties「Empty universal」1F）：
    // inline `--zzempty: ;`（custom 值文法 `<declaration-value>?`）落表＋color
    // 槽 var() 代入 → 'red' 生效（HEAD 空值声明丢弃＝红）。
    // k295 修订：落表值由 '' 改单空格（css-variables-1 §2 序列化形，WPT
    // variable-definition「white space value」判例期望 " "）——判例实质（空值
    // 声明保留＋var() 代入实值不断 fallback）不变，token 等价零漂。
    let (mut doc, _html, _body, _div, p) = make_test_dom();
    doc.set_attribute(p, "id", "actual");
    doc.set_attribute(p, "style", "--zzempty: ;color: var(--zzempty) red");
    let mut sys = StyleSystem::new();
    let styles = sys.compute_styles(&doc, &[CssParser::parse_stylesheet("")]);
    let st = styles.get(&p).expect("p style");
    assert_eq!(
        table_of(st).get("--zzempty").map(String::as_str),
        Some(" "),
        "empty custom declaration kept (k295: single-space serialization)"
    );
    assert_eq!(
        st.color,
        ColorValue::Rgba(255, 0, 0, 255),
        "empty substitution → 'red' slot"
    );
}
