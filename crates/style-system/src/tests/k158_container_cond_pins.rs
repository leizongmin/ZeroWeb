//! k158 常驻钉测（2026-11-29）：@function 体 @container 条件域——and 逻辑
//! 组合解析＋括号包裹 style 形＋容器链 style query 全祖先资格＋伪元素
//! originating element 快照（wptfyi-css 判据页端到端）：
//! D1 and 复合条件 AST 落形（And(Size>=, Size<=)，非 garbage Size）；
//! D2 括号包裹 `(style(--x: v))` 落 Style 变体；
//! D3 页 1 模型端到端（50px→A／100px→B／125px→C／150px→D）；
//! D4 页 2 #target 端到端＝D（无 type/name 祖先 #parent 为最近 style 容器）；
//! D5 页 2 ::before 端到端＝C（originating element 快照通道）。
//! https://drafts.csswg.org/css-contain-3/#container-queries
//! https://drafts.csswg.org/css-mixins-1/#conditional-rules
use zero_css_parser::ast::{ContainerCondition, FunctionBodyItem, Rule};

/// 抽首个 @function 体的条件 kind 列表（钉测辅助）。
fn k158_cond_kinds(css: &str) -> Vec<ContainerCondition> {
    let sheet = zero_css_parser::Parser::parse_stylesheet(css);
    let mut out = Vec::new();
    for rule in &sheet.rules {
        if let Rule::Function(f) = rule {
            for item in &f.body {
                if let FunctionBodyItem::Conditional(g) = item {
                    match &g.kind {
                        zero_css_parser::ast::FunctionCondKind::Container(c) => {
                            out.push(c.clone());
                        }
                        _ => panic!("k158 pin: unexpected cond kind"),
                    }
                }
            }
        }
    }
    out
}

#[test]
fn test_k158_and_and_style_parse_pins() {
    // D1：and 复合落形（探针 B 的 garbage Size 形修复直证）。
    let kinds = k158_cond_kinds(
        "@function --f() { result: A; \
         @container ((width >= 110px) and (width <= 140px)) { result: C; } }",
    );
    assert_eq!(kinds.len(), 1, "D1 one conditional");
    let ContainerCondition::And(l, r) = &kinds[0] else {
        panic!("D1 expect And, got {:?}", kinds[0]);
    };
    let ContainerCondition::Size(sl) = &**l else {
        panic!("D1 left expect Size");
    };
    assert_eq!(sl.feature, "width", "D1 left feature bare");
    assert_eq!(sl.operator.as_deref(), Some(">="), "D1 left op");
    assert_eq!(sl.value, "110px", "D1 left value");
    let ContainerCondition::Size(sr) = &**r else {
        panic!("D1 right expect Size");
    };
    assert_eq!(sr.operator.as_deref(), Some("<="), "D1 right op");
    assert_eq!(sr.value, "140px", "D1 right value");

    // D2：括号包裹 style 形落 Style 变体（探针 A 的 garbage Size 形修复直证）。
    let kinds = k158_cond_kinds("@function --f() { result: A; @container (style(--x: size)) { result: E; } }");
    assert_eq!(kinds.len(), 1, "D2 one conditional");
    let ContainerCondition::Style {
        property,
        value,
        negated,
    } = &kinds[0]
    else {
        panic!("D2 expect Style, got {:?}", kinds[0]);
    };
    assert_eq!(property, "--x", "D2 property");
    assert_eq!(value.as_deref(), Some("size"), "D2 value");
    assert!(!negated, "D2 not negated");
}

/// 页 1 模型 sheets（容器宽度参数化）。
fn k158_page1_sheets(container_width: &str) -> Vec<zero_css_parser::Stylesheet> {
    vec![zero_css_parser::Parser::parse_stylesheet(&format!(
        "#container {{ container-type: size; width: {container_width}; height: 50px; }} \
         @function --f() {{ result: A; \
           @container (width = 100px) {{ result: B; }} \
           @container ((width >= 110px) and (width <= 140px)) {{ result: C; }} \
           @container (width = 150px) {{ result: D; }} }} \
         #target {{ --actual: --f(); }}"
    ))]
}

fn k158_page1_actual(container_width: &str) -> String {
    let doc = zero_dom::parse_html("<html><body><div id=container><div id=target></div></div></body></html>");
    let target = doc.query_selector(doc.root(), "#target").expect("target");
    let sheets = k158_page1_sheets(container_width);
    let mut sys = crate::StyleSystem::new();
    sys.set_viewport(1280.0, 720.0);
    let styles = sys.compute_styles(&doc, &sheets);
    styles
        .get(&target)
        .expect("target style")
        .custom_properties
        .get("--actual")
        .cloned()
        .expect("--actual resolved")
}

#[test]
fn test_k158_container_dynamic_pins() {
    // D3：页 1 判据形（solo got 形修复直证——110-140 区间 C 臂曾恒死）。
    assert_eq!(k158_page1_actual("50px"), "A", "D3 base fallback");
    assert_eq!(k158_page1_actual("100px"), "B", "D3 eq 100");
    assert_eq!(k158_page1_actual("105px"), "A", "D3 between eq arms");
    assert_eq!(k158_page1_actual("125px"), "C", "D3 and range mid");
    assert_eq!(k158_page1_actual("150px"), "D", "D3 eq 150");
    assert_eq!(k158_page1_actual("155px"), "A", "D3 above range");
}

#[test]
fn test_k158_container_style_query_pins() {
    // D4：页 2 #target——#parent（无 container-type/name）是最近 style 容器
    //（css-contain-3 style query 全祖先资格）→ style(--x: parent) 命中 D。
    let doc = zero_dom::parse_html(
        "<html><body><div id=size-container><div id=parent><div id=target></div></div></div></body></html>",
    );
    let target = doc.query_selector(doc.root(), "#target").expect("t");
    let sheets = vec![zero_css_parser::Parser::parse_stylesheet(
        "#size-container { container-type: size; width: 100px; height: 100px; --x: size; } \
         #parent { --x: parent; } \
         @function --f() { result: A; \
           @container (style(--x: before)) { result: B; } \
           @container (style(--x: target)) { result: C; } \
           @container (style(--x: parent)) { result: D; } \
           @container (style(--x: size)) { result: E; } } \
         #target { --x: target; --actual: --f(); } \
         #target::before { content: \"x\"; --x: before; --actual: --f(); }",
    )];
    let mut sys = crate::StyleSystem::new();
    sys.set_viewport(1280.0, 720.0);
    let styles = sys.compute_styles(&doc, &sheets);
    let t_style = styles.get(&target).expect("target style");
    assert_eq!(
        t_style.custom_properties.get("--actual").map(String::as_str),
        Some("D"),
        "D4 target queries parent"
    );

    // D5：::before 查 originating element（#target --x: target）→ C。
    let before = t_style.before_pseudo.as_ref().expect("D5 ::before computed");
    assert_eq!(
        before.custom_properties.get("--actual").map(String::as_str),
        Some("C"),
        "D5 ::before queries originating element"
    );
}
