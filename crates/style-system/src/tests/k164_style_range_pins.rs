//! k164 常驻钉测（2026-11-29）：style() Range 数学比较域（css-conditional-5
//! `<style-test>` range 形 + css-values-4 §10.3，wptfyi-css 判据页
//! query-evaluation-style Range 组端到端）——单位换算／零 number 跨类规则／
//! custom/var()/calc()/env() 操作数／双操作符链／attr() invalid 保形锚。
//! R1 parse 树形；R2-R10 判据形端到端。
//! https://drafts.csswg.org/css-values-4/#math-comparison
use zero_css_parser::ast::{ContainerCondition, Rule};

/// 抽首个 @container 条件（parse_style_condition Function 臂产出树形）。
fn k164_range_cond(css: &str) -> ContainerCondition {
    let sheet = zero_css_parser::Parser::parse_stylesheet(css);
    for rule in &sheet.rules {
        if let Rule::Container(c) = rule {
            return c.condition.clone();
        }
    }
    panic!("k164 pin: no @container rule");
}

/// 页面判据形端到端：@container style(<query>) 染 #inner 的 --applied
///（custom 属性经 setProperty 通道注入 #container style 块）。
fn k164_applied(query: &str, container_decls: &str) -> String {
    let doc = zero_dom::parse_html("<html><body><div id=container><div id=inner></div></div></body></html>");
    let inner = doc.query_selector(doc.root(), "#inner").expect("inner");
    let css = format!(
        "#container {{ --applied: false; {container_decls} }} \
         @container style({query}) {{ #inner {{ --applied: true; }} }}"
    );
    let sheets = vec![zero_css_parser::Parser::parse_stylesheet(&css)];
    let mut sys = crate::StyleSystem::new();
    sys.set_viewport(1280.0, 720.0);
    let styles = sys.compute_styles(&doc, &sheets);
    styles
        .get(&inner)
        .expect("inner style")
        .custom_properties
        .get("--applied")
        .cloned()
        .expect("--applied resolved")
}

#[test]
fn test_k164_range_parse_pins() {
    // R1：Range 叶落 StyleRange 变体（链形源序保形——k163 前 Unknown/等值叶
    // miss 恒 false 直证修复形态）。
    let cond = k164_range_cond("@container style(10px <= 10px < 11px) { #inner { --x: 1; } }");
    let ContainerCondition::StyleRange {
        left,
        ops,
        rights,
        negated,
    } = &cond
    else {
        panic!("R1 expect StyleRange, got {:?}", cond);
    };
    assert_eq!(left, "10px", "R1 left");
    assert_eq!(ops, &["<=".to_string(), "<".to_string()], "R1 ops chain");
    assert_eq!(rights, &["10px".to_string(), "11px".to_string()], "R1 rights");
    assert!(!negated, "R1 not negated");

    // R1b：`==` 双等形不属 mf 比较——落 Unknown 保形（k160 收账注先例）。
    let cond = k164_range_cond("@container style(3 == 3) { #inner { --x: 1; } }");
    assert!(
        matches!(&cond, ContainerCondition::Unknown(_)),
        "R1b eqeq unknown, got {:?}",
        cond
    );
}

#[test]
fn test_k164_range_literal_pins() {
    // R2：字面量比较+单位换算（页面 Range 字面量组判据）。
    assert_eq!(k164_applied("5 >= 3", ""), "true", "R2 number");
    assert_eq!(k164_applied("5 >= calc(3 + 1)", ""), "true", "R2 calc number");
    assert_eq!(k164_applied("1em > 1px", ""), "true", "R2 em vs px");
    assert_eq!(k164_applied("3turn > 3deg", ""), "true", "R2 turn vs deg");
    assert_eq!(k164_applied("3s > 3ms", ""), "true", "R2 s vs ms");
    assert_eq!(k164_applied("3dppx > 96dpi", ""), "true", "R2 dppx vs dpi");
    assert_eq!(k164_applied("3px > 3px", ""), "false", "R2 eq not gt");
    assert_eq!(k164_applied("1em <= 1px", ""), "false", "R2 em not le px");

    // R3：零 number 仅与 length 跨类可比（`0 = 0px` true 而 `0 = 0deg` false——
    // css-values-4 零 number 跨类规则页判据）。
    assert_eq!(k164_applied("0 = 0px", ""), "true", "R3 zero num length");
    assert_eq!(k164_applied("0 >= 0px", ""), "true", "R3 zero ge length");
    assert_eq!(k164_applied("0 < 3px", ""), "true", "R3 zero lt length");
    assert_eq!(k164_applied("0 = 0deg", ""), "false", "R3 zero num angle invalid");

    // R4：跨类型 invalid = false（查询不应用）。
    assert_eq!(k164_applied("3px > 3", ""), "false", "R4 nonzero num vs length");
    assert_eq!(k164_applied("3em > 3deg", ""), "false", "R4 length vs angle");
    assert_eq!(k164_applied("1px >= 1%", ""), "false", "R4 length vs pct");
}

#[test]
fn test_k164_range_custom_var_calc_pins() {
    // R5：custom 快照直读比较（test_query_with_custom_properties 判据形）。
    assert_eq!(k164_applied("--x >= 3", "--x: 3;"), "true", "R5 custom num");
    assert_eq!(k164_applied("3 <= --x", "--x: 3;"), "true", "R5 reversed operands");
    assert_eq!(k164_applied("--x >= --y", "--x: 3; --y: 3;"), "true", "R5 custom pair");
    assert_eq!(
        k164_applied("--length > 3px", "--length: 11px;"),
        "true",
        "R5 custom length"
    );
    assert_eq!(
        k164_applied("--percentage > 3%", "--percentage: 5%;"),
        "true",
        "R5 custom pct"
    );
    assert_eq!(
        k164_applied("--angle < 1turn", "--angle: 1deg;"),
        "true",
        "R5 custom angle"
    );
    assert_eq!(
        k164_applied("--time <= 1000ms", "--time: 1s;"),
        "true",
        "R5 custom time"
    );
    assert_eq!(
        k164_applied("3dppx > --resolution", "--resolution: 96dpi;"),
        "true",
        "R5 custom resolution"
    );

    // R6：var()/calc() 操作数（一层查表+缺省+substitution）。
    assert_eq!(
        k164_applied("var(--prop, 5px) > 10px", "--prop: 15px;"),
        "true",
        "R6 var hit"
    );
    assert_eq!(
        k164_applied("var(--unknown-prop, 20px) > 10px", ""),
        "true",
        "R6 var default"
    );
    assert_eq!(
        k164_applied("--x >= calc(3px + 3px)", "--x: 7px;"),
        "true",
        "R6 calc length"
    );
    assert_eq!(k164_applied("--x <= var(--x)", "--x: 3;"), "true", "R6 var self");
    assert_eq!(
        k164_applied("calc(var(--x) + 1) >= var(--y)", "--x: 5; --y: 3;"),
        "true",
        "R6 calc var subst"
    );

    // R7：calc 内裸 --x 非法操作数 = invalid false（页判据 false 组）。
    assert_eq!(
        k164_applied("calc(--x + 1) >= --y", "--x: 5; --y: 3;"),
        "false",
        "R7 bare custom in calc"
    );
    assert_eq!(
        k164_applied("--x + 1 >= --y", "--x: 5; --y: 3;"),
        "false",
        "R7 unparenthesized sum"
    );
}

#[test]
fn test_k164_range_chain_env_attr_pins() {
    // R8：双操作符链（源序两两比较 AND——右操作数滚为下一段左操作数）。
    assert_eq!(k164_applied("10px <= 10px < 11px", ""), "true", "R8 literal chain");
    assert_eq!(k164_applied("3 < --x <= 5", "--x: 5;"), "true", "R8 mixed chain");
    assert_eq!(
        k164_applied("--x >= --y > --z", "--x: 3; --y: 3; --z: 1;"),
        "true",
        "R8 custom chain"
    );
    assert_eq!(k164_applied("10px <= 10px < 9px", ""), "false", "R8 chain second false");

    // R9：env(safe-area-inset-*) 0px 缺省（无 viewport insets 模型页判据双键）。
    assert_eq!(
        k164_applied("0px <= env(safe-area-inset-top)", ""),
        "true",
        "R9 env top"
    );
    assert_eq!(
        k164_applied("0px > env(safe-area-inset-bottom)", ""),
        "false",
        "R9 env bottom"
    );

    // R10：attr() invalid 保形锚（FIXME(k165)——untyped attr 解析 string 非
    // length 查询 false；typed attr substitution 域 k165 收口）。
    assert_eq!(
        k164_applied("1px < attr(xyzzy) < 10px", ""),
        "false",
        "R10 attr untyped"
    );
}
