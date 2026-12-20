//! k163 常驻钉测（2026-11-29）：style-query 内层组合域（wptfyi-css 判据页
//! query-evaluation-style 端到端）——括号等值形／not 前缀／and/or 组合树／
//! unknown 整树污染守卫／Range 形 Unknown 保形锚。
//! S1 parse 树形（Or/And/Not/Unknown 落形，非整串 garbage property）；
//! S2-S9 求值端到端（true/false/unknown 三值语义，not 对 unknown 不解救）。
//! https://drafts.csswg.org/css-conditional-5/#container-rule
use zero_css_parser::ast::{ContainerCondition, Rule};

/// 抽首个 @container 条件（钉测辅助——prelude Function 臂 parse_style_condition 产出）。
fn k163_style_cond(css: &str) -> ContainerCondition {
    let sheet = zero_css_parser::Parser::parse_stylesheet(css);
    for rule in &sheet.rules {
        if let Rule::Container(c) = rule {
            return c.condition.clone();
        }
    }
    panic!("k163 pin: no @container rule");
}

/// 页面判据形端到端：#container 声明 --foo: bar，@container style(<query>) 染
/// #inner 的 --applied（WPT test_query 形——true＝规则应用）。
fn k163_applied(query: &str) -> String {
    let doc = zero_dom::parse_html("<html><body><div id=container><div id=inner></div></div></body></html>");
    let inner = doc.query_selector(doc.root(), "#inner").expect("inner");
    let css = format!(
        "#container {{ --applied: false; --foo: bar; }} \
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
fn test_k163_style_query_parse_pins() {
    // S1a：括号等值形落 Style 叶（k163 前整串 property `(--foo` 快照 miss 直证）。
    let cond = k163_style_cond("@container style((--foo: bar)) { #inner { --x: 1; } }");
    let ContainerCondition::Style {
        property,
        value,
        negated,
    } = &cond
    else {
        panic!("S1a expect Style, got {:?}", cond);
    };
    assert_eq!(property, "--foo", "S1a property bare");
    assert_eq!(value.as_deref(), Some("bar"), "S1a value");
    assert!(!negated, "S1a not negated");

    // S1b：not + 组合树落形——Not 包裹 Or 树（unknown 叶入 Unknown 变体）。
    let cond = k163_style_cond("@container style(not ((unknown) or (--foo: bar))) { #inner { --x: 1; } }");
    let ContainerCondition::Not(inner) = &cond else {
        panic!("S1b expect Not, got {:?}", cond);
    };
    let ContainerCondition::Or(l, r) = &**inner else {
        panic!("S1b expect Or, got {:?}", inner);
    };
    assert!(matches!(&**l, ContainerCondition::Unknown(_)), "S1b left unknown leaf");
    assert!(matches!(&**r, ContainerCondition::Style { .. }), "S1b right style leaf");

    // S1c：and 左结合链落形。
    let cond =
        k163_style_cond("@container style((--foo: bar) and (--foo: bar) and (--baz: qux)) { #inner { --x: 1; } }");
    let ContainerCondition::And(l, r) = &cond else {
        panic!("S1c expect And, got {:?}", cond);
    };
    assert!(matches!(&**l, ContainerCondition::Style { .. }), "S1c left style");
    assert!(matches!(&**r, ContainerCondition::And(_, _)), "S1c right nested and");

    // S1d：Range 数学比较形落 StyleRange 叶（k164 已接管扩叶——k163 时锚
    // Unknown 现状，域交接后换锚新树形）。
    let cond = k163_style_cond("@container style(5 >= 3) { #inner { --x: 1; } }");
    assert!(
        matches!(&cond, ContainerCondition::StyleRange { .. }),
        "S1d range StyleRange, got {:?}",
        cond
    );
}

#[test]
fn test_k163_style_query_eval_pins() {
    // S2：括号等值命中（页面首键——true 期望侧修复直证）。
    assert_eq!(k163_applied("(--foo: bar)"), "true", "S2 paren eq match");
    // S3：括号等值 miss。
    assert_eq!(k163_applied("(--baz: qux)"), "false", "S3 paren eq miss");
    // S4：not + miss → true。
    assert_eq!(k163_applied("not (--baz: qux)"), "true", "S4 not miss");
    // S5：not + 命中 → false。
    assert_eq!(k163_applied("not (--foo: bar)"), "false", "S5 not match");
    // S6：not unknown 不解救（整树污染守卫——not unknown ≠ true）。
    assert_eq!(k163_applied("not (unknown)"), "false", "S6 not unknown");
    // S7：and 三连命中。
    assert_eq!(
        k163_applied("(--foo: bar) and (--foo: bar) and (--foo: bar)"),
        "true",
        "S7 and chain"
    );
    // S8：and 混合 miss。
    assert_eq!(k163_applied("(--foo: bar) and (--baz: qux)"), "false", "S8 and mixed");
    // S9：or 混合命中。
    assert_eq!(k163_applied("(--baz: qux) or (--foo: bar)"), "true", "S9 or mixed");
    // S10：unknown or true 整树污染（css-conditional-5：unknown 与 true 组合
    // 仍 unknown → boolean false，与尺寸域 cond_has_unknown 同语义）。
    assert_eq!(
        k163_applied("(unknown) or (--foo: bar) or (--foo: bar)"),
        "false",
        "S10 unknown viral"
    );
    // S11：嵌套 not+组合——false or not(false and true) = true。
    assert_eq!(
        k163_applied("(--baz: qux) or (not ((--baz: qux) and (--foo: bar)))"),
        "true",
        "S11 nested not combo"
    );
    // S12：general-enclosed 函数形 unknown。
    assert_eq!(k163_applied("unknown((--foo: bar))"), "false", "S12 unknown function");
    // S13：Range 数学比较形求值（k164 已接管——k163 时锚恒 false 现状，
    // 域交接后换锚求值真值）。
    assert_eq!(k163_applied("5 >= 3"), "true", "S13 range form eval true");
}
