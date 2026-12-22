//! ns 感知属性查找单点（k38393，CSS Namespaces §css-attr-selectors）。
//!
//! [`ElementData::get_attribute_ns`] 三态：`AnyNs` 按 local name 任意 ns、
//! `NoNs` 仅 null namespace、`Url(u)` 命名空间 URL 相等。消费面＝style-system
//! matcher（`AttrNamespace` 显式前缀形映射）；dom 保持 css 类型无关。
//! ElementData 级单测（Document.nodes 私有，ns 形属性仅经 setAttributeNS 线进入，
//! 单测直接构造存储形）。

use crate::node::{AttrNsScope, ElementData};
use markup5ever::{LocalName, Namespace, Prefix, QualName};
use tendril::StrTendril;

const HTML_NS: &str = "http://www.w3.org/1999/xhtml";

/// 构造 HTML div 元素（null-ns `foo` 属性）＋注入一条带命名空间的同名属性。
fn div_with_foo_attrs(ns_url: &str, ns_value: &str) -> ElementData {
    let mut e = ElementData::new(
        QualName::new(None, Namespace::from(HTML_NS), LocalName::from("div")),
        vec![],
    );
    e.set_attribute("foo", "x");
    e.attributes.push(markup5ever::Attribute {
        name: QualName::new(Some(Prefix::from("p")), Namespace::from(ns_url), LocalName::from("foo")),
        value: StrTendril::from(ns_value),
    });
    e
}

#[test]
fn test_k38393_get_attribute_ns_any_ns_local_match() {
    let e = div_with_foo_attrs("http://x", "bar");
    // AnyNs 按 local 命中，取**首个** local 命中条目值（null-ns foo 先入）。
    assert_eq!(e.get_attribute_ns("foo", AttrNsScope::AnyNs), Some("x"));
    // 仅 ns 形时命中 ns 形条目。
    let mut only_ns = ElementData::new(
        QualName::new(None, Namespace::from(HTML_NS), LocalName::from("div")),
        vec![],
    );
    only_ns.attributes.push(markup5ever::Attribute {
        name: QualName::new(
            Some(Prefix::from("p")),
            Namespace::from("http://x"),
            LocalName::from("foo"),
        ),
        value: StrTendril::from("bar"),
    });
    assert_eq!(only_ns.get_attribute_ns("foo", AttrNsScope::AnyNs), Some("bar"));
    assert_eq!(only_ns.get_attribute_ns("foo", AttrNsScope::NoNs), None);
}

#[test]
fn test_k38393_get_attribute_ns_no_ns_excludes_namespaced() {
    let e = div_with_foo_attrs("http://x", "bar");
    // NoNs 仅 null namespace——null-ns foo 命中，{p}foo 跳过。
    assert_eq!(e.get_attribute_ns("foo", AttrNsScope::NoNs), Some("x"));
    // 仅 ns 形属性时 NoNs 不命中。
    let mut only_ns = ElementData::new(
        QualName::new(None, Namespace::from(HTML_NS), LocalName::from("div")),
        vec![],
    );
    only_ns.attributes.push(markup5ever::Attribute {
        name: QualName::new(
            Some(Prefix::from("p")),
            Namespace::from("http://x"),
            LocalName::from("foo"),
        ),
        value: StrTendril::from("bar"),
    });
    assert_eq!(only_ns.get_attribute_ns("foo", AttrNsScope::NoNs), None);
}

#[test]
fn test_k38393_get_attribute_ns_url_requires_namespace_equality() {
    let e = div_with_foo_attrs("http://x", "bar");
    // URL 相等才命中；null-ns 同名条目与异 URL 均不命中。
    assert_eq!(e.get_attribute_ns("foo", AttrNsScope::Url("http://x")), Some("bar"));
    assert_eq!(e.get_attribute_ns("foo", AttrNsScope::Url("http://y")), None);
    // null ns 的 URL 形（`setAttributeNS("", …)` 同存储形）。
    assert_eq!(e.get_attribute_ns("foo", AttrNsScope::Url("")), Some("x"));
}

#[test]
fn test_k38393_get_attribute_ns_query_name_html_folding() {
    // HTML 元素查询名 ASCII 小写（attr_name_effective 沿用）；SVG 元素大小写敏感
    // 保留（非 HTML ns 不折叠）。
    let mut e = ElementData::new(
        QualName::new(None, Namespace::from(HTML_NS), LocalName::from("div")),
        vec![],
    );
    e.set_attribute("FOO", "x");
    assert_eq!(e.get_attribute_ns("foo", AttrNsScope::AnyNs), Some("x"));
    assert_eq!(e.get_attribute_ns("FOO", AttrNsScope::NoNs), Some("x"));

    let mut svg = ElementData::new(
        QualName::new(
            None,
            Namespace::from("http://www.w3.org/2000/svg"),
            LocalName::from("rect"),
        ),
        vec![],
    );
    svg.set_attribute("FOO", "x");
    // SVG 元素查询名不折叠——小写查询名不命中大写存储名。
    assert_eq!(svg.get_attribute_ns("foo", AttrNsScope::AnyNs), None);
}
