//! k248：`@property` 注册 custom property typed `<length>` 求值站钉面
//!（CSS Properties and Values API）。
//!
//! gather 站后 typed 求值站（lib.rs）：注册 `<length>` 键值解算成 px 串
//!（em＝元素自身 font 基、calc 上下文求值），var() 消费端与 getComputedStyle
//! 见 typed 产物；语法外值删键回落（guaranteed-invalid）；var() 残形经
//! k288 站代入计算值落表（k293——继承面传计算值）。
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
/// → IACVT（css-properties-values-api-1 §2.4）。k292 起 inherits:true 取
/// 父表计算态值（父无声明＝gather 步骤 3 initial 兜底 '0px'——invalid-at-
/// computed-value-time 页判据：注册属性计算值不落 guaranteed-invalid）。
#[test]
fn k248_invalid_percent_dropped() {
    let css = r#"
        @property --x { syntax: "<length>"; inherits: true; initial-value: 0px; }
        #t { --x: 50%; }
    "#;
    let html = r#"<html><head></head><body><div id="t"></div></body></html>"#;
    assert_eq!(computed_custom(html, css, "#t", "--x").as_deref(), Some("0px"));
}

/// k248-s4（k293 裁定取代）：未消解替换函数残形（var(...)）经 k288 站
/// 代入后**计算值落表**（css-properties-values-api-1 §2.3 computed value
/// ＝变量替换后形态，声明元素一次完成——继承面传计算值不再逐读重代；
/// 同元素 gCS 读面串化恒等零漂）。旧契约「残形原样保留 raw 直通」随
/// registered-properties-inheritance test1 判例（继承面不得后代表重代）
/// 收口取代。
#[test]
fn k248_substitution_residue_stays_raw() {
    let css = r#"
        @property --x { syntax: "<length>"; inherits: true; initial-value: 0px; }
        #t { --y: 12px; --x: var(--y); }
    "#;
    let html = r#"<html><head></head><body><div id="t"></div></body></html>"#;
    assert_eq!(computed_custom(html, css, "#t", "--x").as_deref(), Some("12px"));
}

/// k248-s5（k287 裁定取代）：slot calc 形引用 em 注册属性（font-size:
/// calc(var(--x) * 2)）＝font-size 依赖 --x、--x 含 em 依赖 font-size →
/// §2.7.1 环成员 → 表值裁 initial（k287 环站走查；旧契约「保 raw」按
/// unit-cycles normative 环判据取代）。
#[test]
fn k248_em_slot_calc_ref_cycle_stamped_initial() {
    let css = r#"
        @property --x { syntax: "<length>"; inherits: true; initial-value: 0px; }
        #t { --x: 1em; font-size: calc(var(--x) * 2); }
    "#;
    let html = r#"<html><head></head><body><div id="t"></div></body></html>"#;
    assert_eq!(computed_custom(html, css, "#t", "--x").as_deref(), Some("0px"));
}

/// k248-s6（k287 裁定取代）：字体度量单位 ch/ex——font-size 槽已解（字面
/// 20px）非环域 → typed 声明元素绝对化（1ch＝'0' advance 1.0×、1ex＝
/// 0.8×Ahem 口径——k287 单位分路；旧契约「resolve_length 度量产 0 保 raw」
/// 随槽臂/typed 基收口取代）。
#[test]
fn k248_font_metric_units_absolutized() {
    let css = r#"
        @property --a { syntax: "<length>"; inherits: true; initial-value: 0px; }
        @property --b { syntax: "<length>"; inherits: true; initial-value: 0px; }
        #t { font-size: 20px; --a: 1ch; --b: 1ex; }
    "#;
    let html = r#"<html><head></head><body><div id="t"></div></body></html>"#;
    assert_eq!(computed_custom(html, css, "#t", "--a").as_deref(), Some("20px"));
    assert_eq!(computed_custom(html, css, "#t", "--b").as_deref(), Some("16px"));
}
