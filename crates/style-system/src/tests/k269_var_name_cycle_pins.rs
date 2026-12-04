//! k269（css-variables-2 §replace-a-var-function ＋ css-variables-1 §3.4 Cycles）：
//! var() 名字实参任意替换 ＋ 自定义属性依赖环 guaranteed-invalid 处置钉。
//!
//! 语料锚：variable-reference-name-substitution.html 22F／variable-cycles.html 8F
//! ——刀前非字面名（`var(var(--x))`）整引用返 None（fallback 不消费）＝声明
//! IACVT；三环及以上 fallback 文本逃逸（回显 fallback 而非 guaranteed-invalid）。
//! <https://drafts.csswg.org/css-variables-2/#replace-a-var-function>
//! <https://drafts.csswg.org/css-variables-1/#cycles>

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

/// 带 `@property` 注册表的版本（sheet 只放 @property 规则）。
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

// ── A 站：名字实参任意替换 ────────────────────────────────────────────

#[test]
fn k269_name_from_var_chain() {
    let t = table_with("--myvar: --other; --other: 10px;");
    assert_eq!(
        rv("var(var(--myvar))", &t).as_deref(),
        Some("10px"),
        "inner var resolves to the name looked up by the outer var"
    );
}

#[test]
fn k269_name_from_chain_of_vars() {
    let t = table_with("--myvar: --other; --indirect: --myvar; --other: 10px;");
    assert_eq!(
        rv("var(var(var(--indirect)))", &t).as_deref(),
        Some("10px"),
        "chained name substitution"
    );
}

#[test]
fn k269_invalid_substituted_name_falls_back() {
    let t = table_with("--myvar: not-a-custom-prop;");
    assert_eq!(rv("var(var(--myvar), 20px)", &t).as_deref(), Some("20px"));
}

#[test]
fn k269_unset_name_provider_falls_back() {
    let t = table_with("");
    assert_eq!(rv("var(var(--unset), 30px)", &t).as_deref(), Some("30px"));
}

#[test]
fn k269_whitespace_around_substituted_name() {
    let t = table_with("--myvar: --other; --other: 10px;");
    assert_eq!(
        rv("var( var(--myvar) )", &t).as_deref(),
        Some("10px"),
        "whitespace around name argument is trimmed"
    );
}

#[test]
fn k269_invalid_name_without_fallback_is_iacvt() {
    let t = table_with("--myvar: other;");
    assert_eq!(
        rv("var(var(--myvar))", &t),
        None,
        "substituted non-name without fallback = guaranteed-invalid"
    );
}

#[test]
fn k269_empty_name_falls_back() {
    // `--empty: ;` 值为空白——替换产物空 → 名不成立 → fallback。
    let t = table_with("--empty: ;");
    assert_eq!(rv("var(var(--empty), 40px)", &t).as_deref(), Some("40px"));
}

#[test]
fn k269_multi_token_name_falls_back() {
    let t = table_with("--two: --other --other;");
    assert_eq!(rv("var(var(--two), 50px)", &t).as_deref(), Some("50px"));
}

#[test]
fn k269_dimension_token_name_falls_back() {
    let t = table_with("--dimension: 10px;");
    assert_eq!(rv("var(var(--dimension), 60px)", &t).as_deref(), Some("60px"));
}

#[test]
fn k269_string_token_name_falls_back() {
    let t = table_with("--string: \"--other\";");
    assert_eq!(rv("var(var(--string), 70px)", &t).as_deref(), Some("70px"));
}

#[test]
fn k269_bare_dashes_name_falls_back() {
    // `--` 自身是保留名（css-variables-1 §2 custom property 名不含 `--`）。
    let t = table_with("--dashes: --;");
    assert_eq!(rv("var(var(--dashes), 80px)", &t).as_deref(), Some("80px"));
}

#[test]
fn k269_block_wrapped_literal_name() {
    let t = table_with("--other: 10px;");
    assert_eq!(rv("var({--other})", &t).as_deref(), Some("10px"));
}

#[test]
fn k269_block_wrapped_substituted_name() {
    let t = table_with("--myvar: --other; --other: 10px;");
    assert_eq!(rv("var({var(--myvar)})", &t).as_deref(), Some("10px"));
}

#[test]
fn k269_block_wrapped_whitespace_name() {
    let t = table_with("--other: 10px;");
    assert_eq!(rv("var( { --other } )", &t).as_deref(), Some("10px"));
}

#[test]
fn k269_block_wrapped_with_fallback() {
    let t = table_with("");
    assert_eq!(rv("var({--unset}, 90px)", &t).as_deref(), Some("90px"));
}

#[test]
fn k269_block_comma_stays_in_name_material() {
    // `var({--x, --y})`：块内逗号不分裂实参（无 fallback）——名字材料
    // `--x, --y` 非单名 → IACVT（非 fallback 消费）。
    let t = table_with("--x: 1px; --y: 2px;");
    assert_eq!(rv("var({--x, --y})", &t), None);
    assert_eq!(
        rv("var({--x, --y}, 5px)", &t).as_deref(),
        Some("5px"),
        "block-inner comma must not split off a fallback"
    );
}

#[test]
fn k269_substituted_name_resolves_registered() {
    let sheet = r#"@property --registered-length { syntax: "<length>"; inherits: false; initial-value: 7px; }"#;
    let t = table_with_sheet("--name: --registered-length;", sheet);
    assert_eq!(
        rv("var(var(--name))", &t).as_deref(),
        Some("7px"),
        "substituted name resolves registered property like a literal name"
    );
}

#[test]
fn k269_guaranteed_invalid_registered_falls_back() {
    // universal 注册无 initial-value → guaranteed-invalid → fallback。
    let sheet = r#"@property --registered-universal { syntax: "*"; inherits: false; }"#;
    let t = table_with_sheet("--name: --registered-universal;", sheet);
    assert_eq!(rv("var(var(--name), 130px)", &t).as_deref(), Some("130px"));
}

#[test]
fn k269_unparsed_name_fallback_not_syntax_checked() {
    let sheet = r#"@property --registered-length { syntax: "<length>"; inherits: false; initial-value: 7px; }"#;
    let t = table_with_sheet("--name: not-a-name;", sheet);
    assert_eq!(
        rv("var(var(--name), 140px)", &t).as_deref(),
        Some("140px"),
        "fallback of an unparsed name skips registration syntax check"
    );
}

// ── 环经名字实参（css-variables-2 §replace-a-var-function）────────────

#[test]
fn k269_direct_cycle_through_name_argument() {
    let t = table_with("--self: var(var(--self));");
    // 自身声明：C 站自环边除名（guaranteed-invalid）；消费端 fallback 照常。
    assert!(t.get("--self").is_none(), "self-cycle property is dropped");
    assert_eq!(rv("var(--self, 110px)", &t).as_deref(), Some("110px"));
}

#[test]
fn k269_indirect_cycle_through_name_argument() {
    let t = table_with("--name: --cyclic; --cyclic: var(var(--name));");
    // 静态边不可见（--name 值是字面名非 var）——运行时替换就地捕获环。
    assert_eq!(
        rv("var(--cyclic, 120px)", &t).as_deref(),
        Some("120px"),
        "name-chain cycle is caught at substitution time; fallback wins"
    );
    assert_eq!(rv("var(--cyclic)", &t), None, "--cyclic itself is guaranteed-invalid");
    // --name 自身不在环上（值为字面名文本）。
    assert_eq!(rv("var(--name)", &t).as_deref(), Some("--cyclic"));
}

// ── C 站：依赖环 guaranteed-invalid ──────────────────────────────────

#[test]
fn k269_self_and_pair_cycles_stay_invalid() {
    // 回归钉：自环/双环刀前已 invalid，C 站除名同观测（gCS ''＝表缺席）。
    let t = table_with("--a: var(--a);");
    assert!(t.get("--a").is_none(), "self-cycle dropped");
    let t = table_with("--a: var(--b); --b: var(--a);");
    assert!(t.get("--a").is_none() && t.get("--b").is_none(), "pair cycle dropped");
}

#[test]
fn k269_three_var_cycle_all_invalid_fallback_no_rescue() {
    let t = table_with("--a: var(--b, cycle); --b: var(--c, cycle); --c: var(--a, cycle);");
    for k in ["--a", "--b", "--c"] {
        assert!(t.get(k).is_none(), "{k} in cycle must be dropped, got {:?}", t.get(k));
    }
    // 消费端：环上属性引用走 fallback。
    assert_eq!(rv("var(--a, safe)", &t).as_deref(), Some("safe"));
}

#[test]
fn k269_chain_off_cycle_survives_with_fallback() {
    // 「环起于链中」判例：x/y 引环链存活（fallback 消费），a/b/c 环上除名。
    let t = table_with(
        "--x: var(--y, valid); --y: var(--a, valid); --a: var(--b, cycle); --b: var(--c, cycle); --c: var(--a, cycle);",
    );
    for k in ["--a", "--b", "--c"] {
        assert!(t.get(k).is_none(), "{k} on cycle dropped");
    }
    assert_eq!(
        rv(&t.get("--y").cloned().unwrap_or_default(), &t).as_deref(),
        Some("valid"),
        "off-cycle --y consumes fallback via dropped --a"
    );
    assert_eq!(
        rv(&t.get("--x").cloned().unwrap_or_default(), &t).as_deref(),
        Some("valid"),
        "off-cycle --x survives"
    );
}

#[test]
fn k269_secondary_cycle() {
    // a→b→c→d→b ＋ b→a：{a,b,c,d} 全环；x 链外存活。
    let t = table_with(
        "--x: var(--a, valid); --a: var(--b, cycle); --b: var(--c, cycle) var(--a, cycle); --c: var(--d, cycle); --d: var(--b, cycle);",
    );
    for k in ["--a", "--b", "--c", "--d"] {
        assert!(t.get(k).is_none(), "{k} on secondary cycle dropped");
    }
    assert_eq!(
        rv(&t.get("--x").cloned().unwrap_or_default(), &t).as_deref(),
        Some("valid")
    );
}

#[test]
fn k269_non_cycle_property_survives() {
    // sanity：非环链（无回边）不受环站扰动。
    let t = table_with("--a: var(--b); --b: var(--c); --c: 3px;");
    assert_eq!(
        rv(&t.get("--a").cloned().unwrap_or_default(), &t).as_deref(),
        Some("3px")
    );
}

#[test]
fn k269_literal_name_fast_path_unchanged() {
    // 快路径回归：字面名引用（含 fallback/链）刀前行为字节恒等。
    let t = table_with("--x: 100px; --y: var(--x);");
    assert_eq!(rv("var(--y)", &t).as_deref(), Some("100px"));
    assert_eq!(rv("var(--nope, fb)", &t).as_deref(), Some("fb"));
    assert_eq!(rv("var(--nope)", &t), None, "unresolved keeps None (zero drift)");
}
