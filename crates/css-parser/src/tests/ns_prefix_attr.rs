//! 属性选择器命名空间前缀三态（k38393，CSS Namespaces §css-attr-selectors）。
//!
//! 背景：修复前 `consume_attribute_selector` 要求属性名以 Ident 开头——`*|foo`/`|foo`
//! 首字符即 Delim，`x|foo` 首段 Ident 后遇 Delim 落「未知匹配器」兜底——三类 ns 前缀
//! 形要么整条规则被丢（`*|`/`|`），要么名字错取前缀段。本刀镜像类型选择器 R3757
//! 机制：前缀经样式表 `@namespace` 声明表解析期绑定，未注册前缀使整条选择器非法。
//! <https://www.w3.org/TR/css-namespaces/#css-attr-selectors>

use super::*;

/// 取属性选择器（首个复杂选择器的首个 subclass）。
fn first_attr(rule: &Rule) -> Option<&AttributeSelector> {
    let Rule::Style(style) = rule else {
        return None;
    };
    style.selectors.first().and_then(|s| {
        s.complex.parts.first().and_then(|(compound, _)| {
            compound.subclass_selectors.iter().find_map(|sub| {
                if let SubclassSelector::Attribute(a) = sub {
                    Some(a)
                } else {
                    None
                }
            })
        })
    })
}

#[test]
fn test_k38393_any_ns_attr_parses() {
    // WPT attribute-case semantics `[*|foo='bar' s]`——any-ns + 值匹配 + s 旗标全形。
    let sheet = Parser::parse_stylesheet(r#"[*|foo='bar' s] { visibility: hidden; }"#);
    assert_eq!(sheet.rules.len(), 1, "`*|attr` 不应使规则被丢弃");
    let attr = first_attr(&sheet.rules[0]).expect("应有属性选择器");
    assert_eq!(attr.name, "foo");
    assert_eq!(attr.namespace, AttrNamespace::AnyNs);
    assert_eq!(attr.case, AttrCaseModifier::Sensitive);
    match &attr.matcher {
        AttributeMatcher::Exact(v) => assert_eq!(v, "bar"),
        other => panic!("应为 Exact 匹配，实际: {:?}", other),
    }
}

#[test]
fn test_k38393_no_ns_attr_parses() {
    // `|attr` null-ns 存在形。
    let sheet = Parser::parse_stylesheet("[|foo] { color: red; }");
    assert_eq!(sheet.rules.len(), 1, "`|attr` 不应使规则被丢弃");
    let attr = first_attr(&sheet.rules[0]).expect("应有属性选择器");
    assert_eq!(attr.name, "foo");
    assert_eq!(attr.namespace, AttrNamespace::NoNs);
    assert!(matches!(attr.matcher, AttributeMatcher::Exists));
}

#[test]
fn test_k38393_named_prefix_resolves_via_namespace_decl() {
    // `prefix|attr` 经 @namespace 声明表解析期绑定（R3757 类型选择器同构）——
    // WPT attribute-case semantics `@namespace x '…'; [x|lang='A']`。解析层 @namespace
    // 只注册前缀不入 rules（R3758 对照口径：rules.len()==1）。
    let css = "@namespace x url(http://www.w3.org/XML/1998/namespace); [x|lang='A'] { color: red; }";
    let sheet = Parser::parse_stylesheet(css);
    assert_eq!(sheet.rules.len(), 1, "rules: {:?}", sheet.rules.len());
    let attr = first_attr(&sheet.rules[0]).expect("应有属性选择器");
    assert_eq!(attr.name, "lang");
    assert_eq!(
        attr.namespace,
        AttrNamespace::Url("http://www.w3.org/XML/1998/namespace".to_string())
    );
}

#[test]
fn test_k38393_unregistered_prefix_drops_rule() {
    // 未注册前缀整条选择器非法（R3757 类型选择器同语义）——规则丢弃。
    let sheet = Parser::parse_stylesheet("[y|foo='bar'] { color: red; }");
    assert!(sheet.rules.is_empty(), "未注册前缀应使规则被丢弃: {:?}", sheet.rules);
}

#[test]
fn test_k38393_dash_match_not_swallowed_as_prefix() {
    // `[lang|=en]` 回归钉：`|=` 词法层是 DashMatch 独立 token，Delim('|') 不出现，
    // 前缀分支不得吞并破折号匹配。
    let sheet = Parser::parse_stylesheet("[lang|=en] { color: blue; }");
    assert_eq!(sheet.rules.len(), 1);
    let attr = first_attr(&sheet.rules[0]).expect("应有属性选择器");
    assert_eq!(attr.name, "lang");
    assert_eq!(attr.namespace, AttrNamespace::Bare);
    match &attr.matcher {
        AttributeMatcher::DashMatch(v) => assert_eq!(v, "en"),
        other => panic!("应为 DashMatch 匹配，实际: {:?}", other),
    }
}

#[test]
fn test_k38393_bare_attr_stays_bare() {
    // 裸 `[attr]` 回归钉：无前缀形态 namespace 恒 Bare，限定名查找语义不变。
    let sheet = Parser::parse_stylesheet("[foo='bar'] { color: red; }");
    assert_eq!(sheet.rules.len(), 1);
    let attr = first_attr(&sheet.rules[0]).expect("应有属性选择器");
    assert_eq!(attr.namespace, AttrNamespace::Bare);
}
