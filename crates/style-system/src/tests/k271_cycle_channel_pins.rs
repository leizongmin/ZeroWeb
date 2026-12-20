//! k271（css-variables-1 §3.4 Cycles＋css-values-5 §if-notation S4＋§attr-security
//! ＋css-cascade-5 §default-keyword）：环边名字实参通道化＋if() 环语义委托＋
//! attr 材料名字实参收口钉。
//!
//! 语料锚：variable-cycles.html「Cycle in unused fallback」／
//! variable-substitution-variable-declaration.html target6/7/9 --varC／
//! if-cycle.html key9/key13／variable-reference-name-substitution-attr-taint.html
//! through-another-custom-property・earlier-value 两键。
//! <https://drafts.csswg.org/css-variables-1/#cycles>
//! <https://drafts.csswg.org/css-values-5/#if-notation>
//! <https://drafts.csswg.org/css-values-5/#attr-security>

use super::super::*;
use zero_css_parser::Parser as CssParser;

/// 单元素表：body 级声明集，返回 p 的 custom_properties 表（Arc 解引用克隆）。
fn table_with(decls: &str) -> HashMap<String, String> {
    let html = format!(r#"<html><head></head><body><p style="{decls}"></p></body></html>"#);
    let doc = zero_dom::parse_html(&html);
    let mut sys = StyleSystem::new();
    let styles = sys.compute_styles(&doc, &[]);
    let p = doc.query_selector(doc.root(), "p").expect("p");
    styles.get(&p).expect("p style").custom_properties.as_ref().clone()
}

/// 带属性元素视图：attrs 挂 data-*，decls 为内联声明，闭包读 computed。
fn with_elem(decls: &str, attrs: &str, f: impl FnOnce(&crate::property::ComputedStyle)) {
    let html = format!(r#"<html><head></head><body><p {attrs} style="{decls}"></p></body></html>"#);
    let doc = zero_dom::parse_html(&html);
    let mut sys = StyleSystem::new();
    let styles = sys.compute_styles(&doc, &[]);
    let p = doc.query_selector(doc.root(), "p").expect("p");
    f(styles.get(&p).expect("p style"));
}

/// 样式表形态：sheet 内 `p { … }`（大小写保真——内联 style 属性行名字
/// 规范化小写为预存行为，语料页均走表内规则）。
fn table_with_sheet(decls: &str, sheet: &str) -> HashMap<String, String> {
    let html = format!(r#"<html><head></head><body><p style="{decls}"></p></body></html>"#);
    let doc = zero_dom::parse_html(&html);
    let mut sys = StyleSystem::new();
    let styles = sys.compute_styles(&doc, &[CssParser::parse_stylesheet(sheet)]);
    let p = doc.query_selector(doc.root(), "p").expect("p");
    styles.get(&p).expect("p style").custom_properties.as_ref().clone()
}

fn rv(value: &str, table: &HashMap<String, String>) -> Option<String> {
    computed::resolve_var_checked(value, table)
}

// ── A 站：fallback 非依赖边通道（css-variables-1 §3.4，csswg-drafts#11500）──

#[test]
fn k271_unused_fallback_cycle_survives() {
    // fallback 内 var( 引用不建边：--outer 唯名字边 --unknown（表外），
    // --cycle-prop 边 --outer——无环全存活（刀前扁平扫描把 fallback 内
    // var(--cycle-prop) 收边 → 假环双除名）。
    let t = table_with("--outer: var(--unknown, var(--cycle-prop)); --cycle-prop: var(--outer);");
    assert!(t.contains_key("--outer"), "--outer survives unused-fallback");
    assert!(t.contains_key("--cycle-prop"), "--cycle-prop survives");
}

#[test]
fn k271_unused_fallback_chain_all_survive() {
    // variable-cycles.html 判例形：三键 fallback 链回指 --y（表内、无环）。
    let t = table_with(
        "--x: var(--a, valid); --a: var(--y, var(--b, cycle)); --b: var(--y, var(--c, cycle)); --c: var(--y, var(--a, cycle)); --y: valid;",
    );
    for k in ["--x", "--a", "--b", "--c", "--y"] {
        assert!(t.contains_key(k), "{k} survives unused-fallback chain");
    }
}

#[test]
fn k271_target9_fallback_reference_resolves() {
    // target9 形：--varB fallback 内引用 --varC 不建边，--varC 存活可解析。
    // 表内规则形态（大小写保真，语料页同形）。
    let t = table_with_sheet(
        "",
        "p { --varA: good; --varB: very var(--varA, var(--varC)); --varC: var(--varB); }",
    );
    assert!(t.contains_key("--varB") && t.contains_key("--varC"));
    assert_eq!(rv("var(--varB)", &t).as_deref(), Some("very good"));
    assert_eq!(rv("var(--varC)", &t).as_deref(), Some("very good"));
}

#[test]
fn k271_nested_name_args_edges_kept() {
    // 名字实参内嵌 var() 双展：`var(var(--a), var(--a))` 名字段 a 边照收，
    // fallback 段跳过——名字替换失败走 fallback 语义保持。
    let t = table_with("--a: x; --b: var(var(--a), var(--a));");
    assert!(t.contains_key("--b"), "--b survives (no edge from fallback)");
    assert_eq!(
        rv("var(--b)", &t).as_deref(),
        Some("x"),
        "name substitution fails → fallback var(--a) wins"
    );
}

#[test]
fn k271_self_edge_through_name_argument_kept() {
    // 回归锚：名字实参递归展开保 k269 自环边（`var(var(--self))`）。
    let t = table_with("--self: var(var(--self));");
    assert!(t.get("--self").is_none(), "self-cycle still removed");
}

#[test]
fn k271_name_arg_ring_with_fallback_removed() {
    // 回归锚：fallback 不救环（§3.4 判例三环）——边全在名字实参通道。
    let t = table_with("--a: var(--b, x); --b: var(--c, y); --c: var(--a, z);");
    for k in ["--a", "--b", "--c"] {
        assert!(t.get(k).is_none(), "{k} still removed (name-arg ring)");
    }
}

// ── B 站：if() 声明环语义委托 4.76 站（css-values-5 §if-notation S4）──────

#[test]
fn k271_if_condition_cycle_negated_r1_iacvt() {
    // if-cycle key9 形：条件 not (--x: var(--y))、--y: var(--prop)——求值期
    // 操作数读 --y 回指被求值声明 → R1 整声明 IACVT（''）。刀前 2.4 静态
    // 边双除名 → --y 缺席 → 条件误真 → 回显 true_value。
    let t =
        table_with("--x: 11; --y: var(--prop); --prop: if(style(not (--x: var(--y))): true_value; else: false_value);");
    assert_eq!(
        t.get("--prop").map(String::as_str),
        Some(""),
        "cycle reaching the evaluated declaration → IACVT ('')"
    );
}

#[test]
fn k271_if_condition_cycle_direct_r1_iacvt() {
    // if-cycle key13 形：条件 --x: var(--y) 直引回指 → R1（''）。
    let t = table_with("--x: 3; --y: var(--prop); --prop: if(style(--x: var(--y)): true_value; else: false_value);");
    assert_eq!(t.get("--prop").map(String::as_str), Some(""));
}

#[test]
fn k271_if_unused_branch_cycle_free() {
    // R4 first-match-wins：未取支路不求值——支路内 var(--prop) 不成环。
    let t = table_with("--x: 0; --prop: if(style(--x: 1): var(--prop); else: value);");
    assert_eq!(
        t.get("--prop").map(String::as_str),
        Some("value"),
        "untaken branch is not evaluated; else value wins"
    );
}

#[test]
fn k271_if_plain_condition_kept() {
    // 回归锚：无环 if() 条件求值不受本刀影响。
    let t = table_with("--x: 3; --prop: if(style(--x: 3): a; else: b);");
    assert_eq!(t.get("--prop").map(String::as_str), Some("a"));
}

// ── C 站：attr 材料名字实参通道收口（css-values-5 §attr-security）─────────

#[test]
fn k271_attr_material_name_arg_drops_url_decl() {
    // through-another-custom-property 形：--name 产物为名字（非 URL 形，
    // tainted 旗不燃）→ 词痕消失后唯名字实参通道可追 → 取 URL 声明整弃
    //（initial none＝background_image 空）。
    with_elem(
        "--name: attr(data-image-name type(*)); --image: url('https://does-not-exist.test/404.png'); background-image: var(var(--name));",
        "data-image-name=\"--image\"",
        |st| assert!(st.background_image.is_empty(), "tainted name-arg → IACVT none"),
    );
}

#[test]
fn k271_attr_material_earlier_term_drop() {
    // earlier-value 形：前项 --tainted-none 值通道（非 URL 产物不追）、后项
    // 名字实参通道命中 → 整弃（污染按 per-var 检测，整声明 invalid）。
    with_elem(
        "--image: url('https://does-not-exist.test/404.png'); --name: attr(data-image-name type(*)); --tainted-none: attr(data-none type(*)); background-image: var(--tainted-none), var(var(--name));",
        "data-image-name=\"--image\" data-none=\"none\"",
        |st| {
            assert!(
                st.background_image.is_empty(),
                "later name-arg taint → whole decl IACVT"
            )
        },
    );
}

#[test]
fn k271_untainted_name_arg_still_resolves() {
    // 守卫：无 attr 词的名字链不受收口——image-set 照常代入。
    with_elem(
        "--name: --image; --image: image-set('https://does-not-exist.test/404.png'); background-image: var(var(--name));",
        "",
        |st| assert!(!st.background_image.is_empty(), "untainted name-arg resolves"),
    );
}

#[test]
fn k271_attr_material_non_url_consumer_kept() {
    // 守卫：污染只对 <url> 生效——width 经名字实参链照常解析（taint only
    // matters for URLs）。
    with_elem(
        "--name: attr(data-length-name type(*)); --length: 10px; width: var(var(--name));",
        "data-length-name=\"--length\"",
        |st| assert_eq!(st.width, LengthValue::Px(10.0), "non-URL consumer unaffected"),
    );
}

// k271 engine 侧支持面钉（css_supports 简写关键字臂）见
// crates/engine/src/js_dom_bridge_tests/part222_k271_shorthand_supports_pins.rs。
