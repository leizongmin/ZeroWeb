//! k248：`@property` 注册 custom property typed `<length>` 求值站钉面
//!（CSS Properties and Values API）。
//!
//! gather 站后 typed 求值站（lib.rs）：注册 `<length>` 键值解算成 px 串
//!（em＝元素自身 font 基、calc 上下文求值），var() 消费端与 getComputedStyle
//! 见 typed 产物；语法外值删键回落（guaranteed-invalid）；未消解替换函数
//! 残形原样保留（既有 raw 直通行零变）。
//!
//! driving: wptfyi-css inherit-function-basic「inherit(), accumulating
//! font-size」页形态（k247 收账残键）。
//!
//! <https://drafts.css-houdini.org/css-properties-values-api/#registering-custom-properties>

use zero_dom::parse_html;

/// 全管线求值 helper：HTML＋CSS → 目标元素计算态 custom property 表值。
fn computed_custom(html: &str, css: &str, selector: &str, name: &str) -> Option<String> {
    let doc = parse_html(html);
    let stylesheets = vec![zero_css_parser::Parser::parse_stylesheet(css)];
    let mut sys = crate::StyleSystem::new();
    sys.set_viewport(800.0, 600.0);
    let styles = sys.compute_styles(&doc, &stylesheets);
    let el = doc.query_selector(doc.root(), selector).expect(selector);
    styles.get(&el).expect("style").custom_properties.get(name).cloned()
}

/// k248-s1：accumulating font-size 页形态全管线——e1 `--f: 1em` 按自身
/// font 3px 解算 3px；e2 `calc(1em + inherit(--f))`＝5px＋3px＝8px；e3＝
/// 7px＋8px＝15px（4.45 站 inherit() 查父表已 typed 的 px 串）。
#[test]
fn k248_accumulating_font_size_pipeline() {
    let css = r#"
        @property --f { syntax: "<length>"; inherits: false; initial-value: 0px; }
        #e1 { font-size: 3px; --f: 1em; }
        #e2 { font-size: 5px; --f: calc(1em + inherit(--f)); }
        #e3 { font-size: 7px; --f: calc(1em + inherit(--f)); }
    "#;
    let html = r#"<html><head></head><body>
        <div id="e1"><div id="e2"><div id="e3"></div></div></div>
    </body></html>"#;
    assert_eq!(computed_custom(html, css, "#e1", "--f").as_deref(), Some("3px"));
    assert_eq!(computed_custom(html, css, "#e2", "--f").as_deref(), Some("8px"));
    assert_eq!(computed_custom(html, css, "#e3", "--f").as_deref(), Some("15px"));
}

/// k248-s2：px/em/calc 形 typed 产物（em＝元素自身 font 基，calc 上下文
/// 求值；px 串重解幂等）。
#[test]
fn k248_typed_px_em_calc_forms() {
    let css = r#"
        @property --a { syntax: "<length>"; inherits: true; initial-value: 0px; }
        @property --b { syntax: "<length>"; inherits: true; initial-value: 0px; }
        @property --c { syntax: "<length>"; inherits: true; initial-value: 0px; }
        #t { font-size: 20px; --a: 10px; --b: 2em; --c: calc(2em + 5px); }
    "#;
    let html = r#"<html><head></head><body><div id="t"></div></body></html>"#;
    assert_eq!(computed_custom(html, css, "#t", "--a").as_deref(), Some("10px"));
    assert_eq!(computed_custom(html, css, "#t", "--b").as_deref(), Some("40px"));
    assert_eq!(computed_custom(html, css, "#t", "--c").as_deref(), Some("45px"));
}

/// k248-s3：`<length>` 语法外值（percentage——`<length-percentage>` 才含）
/// → 删键（guaranteed-invalid，表内无该键）。
#[test]
fn k248_invalid_percent_dropped() {
    let css = r#"
        @property --x { syntax: "<length>"; inherits: true; initial-value: 0px; }
        #t { --x: 50%; }
    "#;
    let html = r#"<html><head></head><body><div id="t"></div></body></html>"#;
    assert_eq!(computed_custom(html, css, "#t", "--x"), None);
}

/// k248-s4：未消解替换函数残形（var(...)）原样保留——typed 站不触碰，
/// 消费端经 4.5 传递解析（既有行为零变）。
#[test]
fn k248_substitution_residue_stays_raw() {
    let css = r#"
        @property --x { syntax: "<length>"; inherits: true; initial-value: 0px; }
        #t { --y: 12px; --x: var(--y); }
    "#;
    let html = r#"<html><head></head><body><div id="t"></div></body></html>"#;
    assert_eq!(computed_custom(html, css, "#t", "--x").as_deref(), Some("var(--y)"));
}

/// k248-s5：em 环守卫——font-size 胜者 var() 形（font-property-unit-cycles
/// 「uses parent em」消费端语义本站不可复现）→ 含 em 值原样保留 raw。
#[test]
fn k248_em_cycle_font_size_var_stays_raw() {
    let css = r#"
        @property --x { syntax: "<length>"; inherits: true; initial-value: 0px; }
        #t { --x: 1em; font-size: calc(var(--x) * 2); }
    "#;
    let html = r#"<html><head></head><body><div id="t"></div></body></html>"#;
    assert_eq!(computed_custom(html, css, "#t", "--x").as_deref(), Some("1em"));
}

/// k248-s6：字体度量单位（ch/ex/cap/ic——resolve_length 默认度量产 0，
/// 消费端 font-metrics 语义）→ 原样保留 raw。
#[test]
fn k248_font_metric_units_stay_raw() {
    let css = r#"
        @property --a { syntax: "<length>"; inherits: true; initial-value: 0px; }
        @property --b { syntax: "<length>"; inherits: true; initial-value: 0px; }
        #t { font-size: 20px; --a: 1ch; --b: 1ex; }
    "#;
    let html = r#"<html><head></head><body><div id="t"></div></body></html>"#;
    assert_eq!(computed_custom(html, css, "#t", "--a").as_deref(), Some("1ch"));
    assert_eq!(computed_custom(html, css, "#t", "--b").as_deref(), Some("1ex"));
}
