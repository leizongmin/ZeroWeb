//! k165 常驻钉测（2026-11-29）：style() Range 条件 attr() 操作数域
//!（css-values-4 §10.3 math 形，判据页 query-evaluation-style attr 组端到端）
//! ——typed attr 按目标型别解析（kind 门）／untyped 有属性 = string invalid／
//! 无属性 token 回退按自身型别／引号字符串回退 invalid。
//! R1 页判据五键；R2-R6 型别门与单位换算锚。
//! <https://drafts.csswg.org/css-values-4/#math-function-attr>
use zero_css_parser::Parser;

/// 页面判据形端到端：@container style(<query>) 染 #inner 的 --applied
///（container_open 注入容器属性串，如 `xyzzy="5px"`）。
fn k165_applied(query: &str, container_open: &str, container_decls: &str) -> String {
    let doc = zero_dom::parse_html(&format!(
        "<html><body><div id=container {container_open}><div id=inner></div></div></body></html>"
    ));
    let inner = doc.query_selector(doc.root(), "#inner").expect("inner");
    let css = format!(
        "#container {{ --applied: false; {container_decls} }} \
         @container style({query}) {{ #inner {{ --applied: true; }} }}"
    );
    let sheets = vec![Parser::parse_stylesheet(&css)];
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
fn test_k165_attr_page_judgment_pins() {
    // R1：页判据五键（容器 xyzzy="5px"，plugh 缺席）。
    assert_eq!(
        k165_applied("1px < attr(xyzzy type(<length>)) < 10px", "xyzzy=\"5px\"", ""),
        "true",
        "R1a typed present"
    );
    assert_eq!(
        k165_applied("1px < attr(plugh, 5px) < 10px", "xyzzy=\"5px\"", ""),
        "true",
        "R1b untyped missing token fallback"
    );
    assert_eq!(
        k165_applied("1px < attr(plugh type(<length>), 5px) < 10px", "xyzzy=\"5px\"", ""),
        "true",
        "R1c typed missing fallback"
    );
    // untyped 有属性 = string（非 length）→ 查询 invalid false（页注释原文语义）。
    assert_eq!(
        k165_applied("1px < attr(xyzzy) < 10px", "xyzzy=\"5px\"", ""),
        "false",
        "R1d untyped present string"
    );
    // 引号字符串回退仍 string → invalid false。
    assert_eq!(
        k165_applied("1px < attr(plugh, \"5px\") < 10px", "xyzzy=\"5px\"", ""),
        "false",
        "R1e quoted string fallback"
    );
}

#[test]
fn test_k165_attr_type_gate_pins() {
    // R2：typed kind 门——attr 值型别不符 = invalid false（5px 非 number）。
    assert_eq!(
        k165_applied("attr(xyzzy type(<number>)) >= 0", "xyzzy=\"5px\"", ""),
        "false",
        "R2a typed kind mismatch"
    );
    assert_eq!(
        k165_applied("attr(xyzzy type(<length>)) = 5px", "xyzzy=\"5px\"", ""),
        "true",
        "R2b typed length equal"
    );
    // R3：typed 回退同样过 kind 门（回退 5px 解析 Length ≠ number → false）。
    assert_eq!(
        k165_applied("attr(plugh type(<number>), 5px) >= 0", "xyzzy=\"5px\"", ""),
        "false",
        "R3 fallback kind gate"
    );
    // R4：缺席无回退 = invalid。
    assert_eq!(
        k165_applied("attr(plugh) >= 0", "xyzzy=\"5px\"", ""),
        "false",
        "R4 missing no fallback"
    );
}

#[test]
fn test_k165_attr_name_and_unit_pins() {
    // R5：attr 名 ASCII 大小写不敏感（HTML 属性语义；快照小写键）。
    assert_eq!(
        k165_applied("attr(XYZZY type(<length>)) = 5px", "xyzzy=\"5px\"", ""),
        "true",
        "R5 attr name ci"
    );
    // R6：typed angle 回退单位换算锚（1turn → 360deg 同 kind 标量比较）。
    assert_eq!(
        k165_applied("attr(dega type(<angle>), 1turn) = 360deg", "xyzzy=\"5px\"", ""),
        "true",
        "R6 angle conversion"
    );
    // R7：链形内 attr（k164 链语义 × attr 操作数复合）。
    assert_eq!(
        k165_applied("1px < attr(xyzzy type(<length>)) < 3px", "xyzzy=\"5px\"", ""),
        "false",
        "R7 chain second false"
    );
}
