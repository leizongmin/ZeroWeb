// DOM crate 综合测试套件（第一部分）。
//
// 覆盖：节点类型、树操作、属性操作、HTML 解析、查询、序列化、MutationObserver。

use crate::*;
use std::sync::{Arc, Mutex};

// ═══════════════════════════════════════════════════════════════════════
// 1. 节点创建测试
// ═══════════════════════════════════════════════════════════════════════

#[test]
fn test_create_document() {
    let doc = Document::new();
    assert!(doc.root().is_valid());
    assert_eq!(doc.node_count(), 1);
    let root = doc.root();
    assert!(matches!(doc.get(root).map(|n| &n.kind), Some(NodeKind::Document(_))));
}

#[test]
fn test_create_element() {
    let mut doc = Document::new();
    let elem = doc.create_element("div");
    assert!(doc.contains(elem));
    assert!(matches!(doc.get(elem).map(|n| &n.kind), Some(NodeKind::Element(_))));
    if let Some(NodeKind::Element(e)) = doc.get(elem).map(|n| n.kind.clone()) {
        assert_eq!(e.local_name(), "div");
    }
}

#[test]
fn test_create_text_node() {
    let mut doc = Document::new();
    let text = doc.create_text_node("Hello World");
    assert!(doc.contains(text));
    if let Some(NodeKind::Text(data)) = doc.get(text).map(|n| n.kind.clone()) {
        assert_eq!(data.content, "Hello World");
    }
}

#[test]
fn test_create_comment() {
    let mut doc = Document::new();
    let comment = doc.create_comment("a comment");
    assert!(doc.contains(comment));
    if let Some(NodeKind::Comment(data)) = doc.get(comment).map(|n| n.kind.clone()) {
        assert_eq!(data.content, "a comment");
    }
}

#[test]
fn test_create_document_fragment() {
    let mut doc = Document::new();
    let frag = doc.create_document_fragment();
    assert!(doc.contains(frag));
    assert!(matches!(
        doc.get(frag).map(|n| &n.kind),
        Some(NodeKind::DocumentFragment)
    ));
}

#[test]
fn test_create_document_type() {
    let mut doc = Document::new();
    let doctype = doc.create_document_type("html", None, None);
    assert!(doc.contains(doctype));
    if let Some(NodeKind::DocumentType(dt)) = doc.get(doctype).map(|n| n.kind.clone()) {
        assert_eq!(dt.name, "html");
        assert!(dt.public_id.is_none());
        assert!(dt.system_id.is_none());
    }
}

#[test]
fn test_create_element_with_namespace() {
    let mut doc = Document::new();
    let elem = doc.create_element("svg");
    if let Some(NodeKind::Element(e)) = doc.get(elem).map(|n| n.kind.clone()) {
        assert_eq!(e.local_name(), "svg");
        // 默认使用 XHTML 命名空间
        assert_eq!(e.namespace(), "http://www.w3.org/1999/xhtml");
    }
}

#[test]
fn test_create_empty_text_node() {
    let mut doc = Document::new();
    let text = doc.create_text_node("");
    if let Some(NodeKind::Text(data)) = doc.get(text).map(|n| n.kind.clone()) {
        assert!(data.content.is_empty());
    }
}

// ═══════════════════════════════════════════════════════════════════════
// 2. 树操作测试
// ═══════════════════════════════════════════════════════════════════════

#[test]
fn test_append_child() {
    let mut doc = Document::new();
    let root = doc.root();
    let child = doc.create_element("div");

    doc.append_child(root, child).unwrap();

    assert_eq!(doc.parent_node(child), Some(root));
    assert_eq!(doc.child_nodes(root), vec![child]);
    assert!(doc.has_child_nodes(root));
}

#[test]
fn test_append_multiple_children() {
    let mut doc = Document::new();
    let root = doc.root();
    let c1 = doc.create_element("div");
    let c2 = doc.create_element("span");
    let c3 = doc.create_element("p");

    doc.append_child(root, c1).unwrap();
    doc.append_child(root, c2).unwrap();
    doc.append_child(root, c3).unwrap();

    assert_eq!(doc.child_nodes(root), vec![c1, c2, c3]);
    assert_eq!(doc.first_child(root), Some(c1));
    assert_eq!(doc.last_child(root), Some(c3));
}

#[test]
fn test_remove_child() {
    let mut doc = Document::new();
    let root = doc.root();
    let child = doc.create_element("div");
    doc.append_child(root, child).unwrap();

    let removed = doc.remove_child(root, child).unwrap();
    assert_eq!(removed, child);
    assert_eq!(doc.parent_node(child), None);
    assert!(!doc.has_child_nodes(root));
}

#[test]
fn test_remove_middle_child() {
    let mut doc = Document::new();
    let root = doc.root();
    let c1 = doc.create_element("div");
    let c2 = doc.create_element("span");
    let c3 = doc.create_element("p");

    doc.append_child(root, c1).unwrap();
    doc.append_child(root, c2).unwrap();
    doc.append_child(root, c3).unwrap();

    doc.remove_child(root, c2).unwrap();

    assert_eq!(doc.child_nodes(root), vec![c1, c3]);
}

#[test]
fn test_insert_before() {
    let mut doc = Document::new();
    let root = doc.root();
    let c1 = doc.create_element("div");
    let c2 = doc.create_element("span");
    let c3 = doc.create_element("p");

    doc.append_child(root, c1).unwrap();
    doc.append_child(root, c3).unwrap();
    doc.insert_before(root, c2, c3).unwrap();

    assert_eq!(doc.child_nodes(root), vec![c1, c2, c3]);
}

#[test]
fn test_replace_child() {
    let mut doc = Document::new();
    let root = doc.root();
    let old = doc.create_element("div");
    let new = doc.create_element("span");

    doc.append_child(root, old).unwrap();
    let replaced = doc.replace_child(root, new, old).unwrap();

    assert_eq!(replaced, old);
    assert_eq!(doc.child_nodes(root), vec![new]);
    assert_eq!(doc.parent_node(old), None);
    assert_eq!(doc.parent_node(new), Some(root));
}

#[test]
fn test_clone_node_shallow() {
    let mut doc = Document::new();
    let elem = doc.create_element("div");
    doc.set_attribute(elem, "class", "test");
    let child = doc.create_text_node("Hello");
    doc.append_child(elem, child).unwrap();

    let cloned = doc.clone_node(elem, false);
    assert_ne!(cloned, elem);
    assert!(!doc.has_child_nodes(cloned));
    assert_eq!(doc.get_attribute(cloned, "class"), Some("test".to_string()));
}

#[test]
fn test_clone_node_deep() {
    let mut doc = Document::new();
    let elem = doc.create_element("div");
    let text = doc.create_text_node("Hello");
    doc.append_child(elem, text).unwrap();

    let cloned = doc.clone_node(elem, true);
    assert!(doc.has_child_nodes(cloned));
    assert_ne!(doc.first_child(cloned), Some(text)); // 新的子节点
    assert_eq!(doc.text_content(cloned), Some("Hello".to_string()));
}

#[test]
fn test_append_child_reparents() {
    let mut doc = Document::new();
    let root = doc.root();
    let parent1 = doc.create_element("div");
    let parent2 = doc.create_element("span");
    let child = doc.create_element("p");

    doc.append_child(root, parent1).unwrap();
    doc.append_child(root, parent2).unwrap();
    doc.append_child(parent1, child).unwrap();

    assert_eq!(doc.parent_node(child), Some(parent1));

    // 移动 child 到 parent2
    doc.append_child(parent2, child).unwrap();

    assert_eq!(doc.parent_node(child), Some(parent2));
    assert!(!doc.has_child_nodes(parent1));
    assert_eq!(doc.child_nodes(parent2), vec![child]);
}

#[test]
fn test_cycle_detection() {
    let mut doc = Document::new();
    let parent = doc.create_element("div");
    let child = doc.create_element("span");
    let root = doc.root();

    doc.append_child(root, parent).unwrap();
    doc.append_child(parent, child).unwrap();

    // 试图将父节点作为子节点的子节点 — 应该失败
    let result = doc.append_child(child, parent);
    assert!(matches!(result, Err(DomError::WouldCreateCycle)));
}

#[test]
fn test_append_document_root_fails() {
    let mut doc = Document::new();
    let root = doc.root();
    let elem = doc.create_element("div");
    doc.append_child(root, elem).unwrap();

    // 试图将文档根节点作为子节点 — 应该失败
    let result = doc.append_child(elem, root);
    assert!(matches!(result, Err(DomError::CannotInsertDocumentRoot)));
}

#[test]
fn test_remove_non_child_fails() {
    let mut doc = Document::new();
    let root = doc.root();
    let elem = doc.create_element("div");
    // elem 不是 root 的子节点（未 append）

    let result = doc.remove_child(root, elem);
    assert!(matches!(result, Err(DomError::NotAChild { .. })));
}

// ═══════════════════════════════════════════════════════════════════════
// 3. 遍历测试
// ═══════════════════════════════════════════════════════════════════════

#[test]
fn test_sibling_traversal() {
    let mut doc = Document::new();
    let root = doc.root();
    let c1 = doc.create_element("div");
    let c2 = doc.create_element("span");
    let c3 = doc.create_element("p");

    doc.append_child(root, c1).unwrap();
    doc.append_child(root, c2).unwrap();
    doc.append_child(root, c3).unwrap();

    assert_eq!(doc.next_sibling(c1), Some(c2));
    assert_eq!(doc.next_sibling(c2), Some(c3));
    assert_eq!(doc.next_sibling(c3), None);

    assert_eq!(doc.previous_sibling(c1), None);
    assert_eq!(doc.previous_sibling(c2), Some(c1));
    assert_eq!(doc.previous_sibling(c3), Some(c2));
}

#[test]
fn test_parent_node() {
    let mut doc = Document::new();
    let root = doc.root();
    let child = doc.create_element("div");
    assert_eq!(doc.parent_node(child), None);

    doc.append_child(root, child).unwrap();
    assert_eq!(doc.parent_node(child), Some(root));
}

#[test]
fn test_has_child_nodes() {
    let mut doc = Document::new();
    let root = doc.root();
    assert!(!doc.has_child_nodes(root));

    let child = doc.create_element("div");
    doc.append_child(root, child).unwrap();
    assert!(doc.has_child_nodes(root));
}

// ═══════════════════════════════════════════════════════════════════════
// 4. 属性操作测试
// ═══════════════════════════════════════════════════════════════════════

#[test]
fn test_set_get_attribute() {
    let mut doc = Document::new();
    let elem = doc.create_element("div");

    doc.set_attribute(elem, "class", "container");
    assert_eq!(doc.get_attribute(elem, "class"), Some("container".to_string()));
    assert_eq!(doc.get_attribute(elem, "id"), None);
}

#[test]
fn test_update_attribute() {
    let mut doc = Document::new();
    let elem = doc.create_element("div");

    doc.set_attribute(elem, "class", "old");
    doc.set_attribute(elem, "class", "new");
    assert_eq!(doc.get_attribute(elem, "class"), Some("new".to_string()));
}

#[test]
fn test_remove_attribute() {
    let mut doc = Document::new();
    let elem = doc.create_element("div");

    doc.set_attribute(elem, "data-test", "value");
    assert!(doc.has_attribute(elem, "data-test"));

    doc.remove_attribute(elem, "data-test");
    assert!(!doc.has_attribute(elem, "data-test"));
    assert_eq!(doc.get_attribute(elem, "data-test"), None);
}

#[test]
fn test_attribute_names() {
    let mut doc = Document::new();
    let elem = doc.create_element("div");

    doc.set_attribute(elem, "id", "main");
    doc.set_attribute(elem, "class", "container");

    let names = doc.attribute_names(elem);
    assert!(names.contains(&"id".to_string()));
    assert!(names.contains(&"class".to_string()));
}

#[test]
fn test_id_attribute_indexing() {
    let mut doc = Document::new();
    let elem = doc.create_element("div");
    doc.set_attribute(elem, "id", "main");
    let root = doc.root();
    doc.append_child(root, elem).unwrap();

    assert_eq!(doc.get_element_by_id("main"), Some(elem));
}

#[test]
fn test_id_attribute_update_index() {
    let mut doc = Document::new();
    let elem = doc.create_element("div");
    doc.set_attribute(elem, "id", "old");
    let root = doc.root();
    doc.append_child(root, elem).unwrap();

    assert_eq!(doc.get_element_by_id("old"), Some(elem));

    doc.set_attribute(elem, "id", "new");
    assert_eq!(doc.get_element_by_id("old"), None);
    assert_eq!(doc.get_element_by_id("new"), Some(elem));
}

#[test]
fn test_attribute_on_non_element() {
    let mut doc = Document::new();
    let text = doc.create_text_node("hello");
    // 在文本节点上设置属性应该无效果
    doc.set_attribute(text, "class", "test");
    assert_eq!(doc.get_attribute(text, "class"), None);
}

// ═══════════════════════════════════════════════════════════════════════
// 5. textContent 测试
// ═══════════════════════════════════════════════════════════════════════

#[test]
fn test_text_content_text_node() {
    let mut doc = Document::new();
    let text = doc.create_text_node("Hello World");
    assert_eq!(doc.text_content(text), Some("Hello World".to_string()));
}

#[test]
fn test_text_content_element() {
    let mut doc = Document::new();
    let elem = doc.create_element("div");
    let t1 = doc.create_text_node("Hello ");
    let t2 = doc.create_text_node("World");
    doc.append_child(elem, t1).unwrap();
    doc.append_child(elem, t2).unwrap();

    assert_eq!(doc.text_content(elem), Some("Hello World".to_string()));
}

#[test]
fn test_text_content_nested() {
    let mut doc = Document::new();
    let outer = doc.create_element("div");
    let inner = doc.create_element("span");
    let text = doc.create_text_node("Hello");
    doc.append_child(outer, inner).unwrap();
    doc.append_child(inner, text).unwrap();

    assert_eq!(doc.text_content(outer), Some("Hello".to_string()));
}

#[test]
fn test_set_text_content_element() {
    let mut doc = Document::new();
    let elem = doc.create_element("div");
    let child = doc.create_text_node("old");
    doc.append_child(elem, child).unwrap();

    doc.set_text_content(elem, "new text");
    assert_eq!(doc.text_content(elem), Some("new text".to_string()));
    // 旧子节点应该被清除
    assert_eq!(doc.parent_node(child), None);
}

#[test]
fn test_set_text_content_empty() {
    let mut doc = Document::new();
    let elem = doc.create_element("div");
    let child = doc.create_text_node("old");
    doc.append_child(elem, child).unwrap();

    doc.set_text_content(elem, "");
    assert!(!doc.has_child_nodes(elem));
}

// ═══════════════════════════════════════════════════════════════════════
// 6. HTML 解析测试
// ═══════════════════════════════════════════════════════════════════════

#[test]
fn test_parse_simple_html() {
    let doc = parse_html("<html><body><h1>Hello</h1></body></html>");
    assert!(doc.root().is_valid());
    // 应该有 Document + html + body + h1 + "Hello" = 5 个节点
    assert!(doc.node_count() >= 5);
}

#[test]
fn test_parse_html_with_doctype() {
    let doc = parse_html("<!DOCTYPE html><html><body></body></html>");
    let root = doc.root();
    // 第一个子节点应该是 DocumentType
    let first_child = doc.first_child(root);
    assert!(first_child.is_some());
    if let Some(fc) = first_child {
        assert!(matches!(doc.get(fc).map(|n| &n.kind), Some(NodeKind::DocumentType(_))));
    }
}

#[test]
fn test_parse_html_with_attributes() {
    let doc = parse_html("<html><body><div id=\"main\" class=\"container\">text</div></body></html>");
    let divs = doc.get_elements_by_tag_name("div");
    assert_eq!(divs.len(), 1);

    let div = divs[0];
    assert_eq!(doc.get_attribute(div, "id"), Some("main".to_string()));
    assert_eq!(doc.get_attribute(div, "class"), Some("container".to_string()));
}

#[test]
fn test_parse_malformed_html() {
    // html5ever 的错误恢复应该能处理损坏的 HTML
    let doc = parse_html("<html><body><div><span>unclosed tags");
    assert!(doc.root().is_valid());
    // 应该不 panic
    let text = doc.text_content(doc.root());
    assert!(text.is_some());
    assert!(text.unwrap().contains("unclosed tags"));
}

#[test]
fn test_parse_empty_html() {
    let doc = parse_html("");
    assert!(doc.root().is_valid());
}

#[test]
fn test_parse_html_comments() {
    let doc = parse_html("<html><body><!-- a comment --><p>text</p></body></html>");
    let text = doc.text_content(doc.root());
    assert!(text.is_some());
}

#[test]
fn test_parse_html_nested_elements() {
    let doc = parse_html("<html><body><div><ul><li>a</li><li>b</li></ul></div></body></html>");
    let lis = doc.get_elements_by_tag_name("li");
    assert_eq!(lis.len(), 2);
}

#[test]
fn test_parse_html_text_extraction() {
    let doc = parse_html("<html><body><p>Hello <strong>World</strong>!</p></body></html>");
    let ps = doc.get_elements_by_tag_name("p");
    assert_eq!(ps.len(), 1);
    let text = doc.text_content(ps[0]);
    assert_eq!(text, Some("Hello World!".to_string()));
}

#[test]
fn test_quirks_mode() {
    let doc = parse_html("<!DOCTYPE html><html><body></body></html>");
    assert_eq!(doc.quirks_mode(), QuirksMode::NoQuirks);
}

// ═══════════════════════════════════════════════════════════════════════
// 7. 查询 API 测试
// ═══════════════════════════════════════════════════════════════════════

#[test]
fn test_get_element_by_id() {
    let doc = parse_html("<html><body><div id=\"main\">content</div></body></html>");
    let elem = doc.get_element_by_id("main");
    assert!(elem.is_some());
    assert_eq!(doc.get_attribute(elem.unwrap(), "id"), Some("main".to_string()));
}

#[test]
fn test_get_element_by_id_not_found() {
    let doc = parse_html("<html><body><div>content</div></body></html>");
    assert!(doc.get_element_by_id("nonexistent").is_none());
}

#[test]
fn test_get_elements_by_tag_name() {
    let doc = parse_html("<html><body><div>a</div><div>b</div><span>c</span></body></html>");
    let divs = doc.get_elements_by_tag_name("div");
    assert_eq!(divs.len(), 2);

    let spans = doc.get_elements_by_tag_name("span");
    assert_eq!(spans.len(), 1);
}

#[test]
fn test_get_elements_by_tag_name_case_insensitive() {
    let doc = parse_html("<html><body><DIV>a</DIV></body></html>");
    let divs = doc.get_elements_by_tag_name("div");
    assert_eq!(divs.len(), 1);
}

#[test]
fn test_get_elements_by_class_name() {
    let doc = parse_html("<html><body><div class=\"item\">a</div><div class=\"item\">b</div></body></html>");
    let items = doc.get_elements_by_class_name("item");
    assert_eq!(items.len(), 2);
}

#[test]
fn test_query_selector_tag() {
    let doc = parse_html("<html><body><div>first</div><div>second</div></body></html>");
    let root = doc.root();
    let result = doc.query_selector(root, "div");
    assert!(result.is_some());
    let text = doc.text_content(result.unwrap());
    assert_eq!(text, Some("first".to_string()));
}

#[test]
fn test_query_selector_id() {
    let doc = parse_html("<html><body><div id=\"target\">found</div></body></html>");
    let root = doc.root();
    let result = doc.query_selector(root, "#target");
    assert!(result.is_some());
}

#[test]
fn test_query_selector_class() {
    let doc = parse_html("<html><body><div class=\"item\">found</div></body></html>");
    let root = doc.root();
    let result = doc.query_selector(root, ".item");
    assert!(result.is_some());
}

#[test]
fn test_query_selector_attribute() {
    let doc = parse_html("<html><body><input type=\"text\" /><input type=\"password\" /></body></html>");
    let root = doc.root();
    let result = doc.query_selector(root, "[type=text]");
    assert!(result.is_some());
}

#[test]
fn test_query_selector_all() {
    let doc = parse_html("<html><body><div>a</div><div>b</div><div>c</div></body></html>");
    let root = doc.root();
    let results = doc.query_selector_all(root, "div");
    assert_eq!(results.len(), 3);
}

#[test]
fn test_query_selector_nth_child() {
    let doc = parse_html("<html><body><div>a</div><div>b</div><div>c</div></body></html>");
    let root = doc.root();
    // :nth-child(2) → 第 2 个 div（"b"）。
    let r = doc.query_selector(root, "div:nth-child(2)").expect("nth-child(2)");
    assert_eq!(doc.text_content(r), Some("b".to_string()));
    // :nth-child(odd) → 第 1、3 个。
    let odds = doc.query_selector_all(root, "div:nth-child(odd)");
    assert_eq!(odds.len(), 2);
    // :first-child / :last-child。
    assert_eq!(
        doc.text_content(doc.query_selector(root, "div:first-child").unwrap()),
        Some("a".to_string())
    );
    assert_eq!(
        doc.text_content(doc.query_selector(root, "div:last-child").unwrap()),
        Some("c".to_string())
    );
}

#[test]
fn test_query_selector_nth_of_type() {
    // 混合 tag：p/div 交替；nth-of-type 只在同 tag 中计数。
    let doc = parse_html("<html><body><p>1</p><div>D1</div><p>2</p><div>D2</div><p>3</p></body></html>");
    let root = doc.root();
    // p:nth-of-type(2) → 第 2 个 p（"2"），尽管它是父的第 3 个元素子。
    let r = doc.query_selector(root, "p:nth-of-type(2)").expect("p:nth-of-type(2)");
    assert_eq!(doc.text_content(r), Some("2".to_string()));
    // div:last-of-type → "D2"。
    assert_eq!(
        doc.text_content(doc.query_selector(root, "div:last-of-type").unwrap()),
        Some("D2".to_string())
    );
    // p:first-of-type → "1"。
    assert_eq!(
        doc.text_content(doc.query_selector(root, "p:first-of-type").unwrap()),
        Some("1".to_string())
    );
}

#[test]
fn test_query_selector_structural_path_uniqueness() {
    // 多个无 id/class 的同 tag 元素——nth-child 路径唯一锁定。
    let doc = parse_html("<html><body><ul><li>1</li><li>2</li><li>3</li></ul></body></html>");
    let root = doc.root();
    let r = doc.query_selector(root, "li:nth-child(3)").expect("li:nth-child(3)");
    assert_eq!(doc.text_content(r), Some("3".to_string()));
    // 组合 combinator + nth-child：ul > li:nth-child(2)。
    let r2 = doc
        .query_selector(root, "ul > li:nth-child(2)")
        .expect("ul>li:nth-child(2)");
    assert_eq!(doc.text_content(r2), Some("2".to_string()));
}

#[test]
fn test_query_selector_not_pseudo() {
    let doc = parse_html(
        "<html><body><ul>\
         <li class='skip'>1</li><li>2</li><li class='skip'>3</li><li>4</li>\
         </ul></body></html>",
    );
    let root = doc.root();
    // li:not(.skip) → 第 2、4 个 li（"2"、"4"）。
    let matched = doc.query_selector_all(root, "li:not(.skip)");
    assert_eq!(matched.len(), 2, ":not(.skip) 应匹配 2 个");
    let texts: Vec<_> = matched.iter().filter_map(|id| doc.text_content(*id)).collect();
    assert_eq!(texts, vec!["2".to_string(), "4".to_string()]);
    // :not(:first-child) → 非首子的 li（"2"、"3"、"4"）。
    let not_first = doc.query_selector_all(root, "li:not(:first-child)");
    assert_eq!(not_first.len(), 3);
}

// T56（P28 RC-1）：`:not(<selector-list>)` 规范语义全案钉（Selectors 4 <negation>，
// https://www.w3.org/TR/selectors-4/#negation）——实参为 selector list，任一内层
// 命中即否决，全不命中才通过。修前实参按单复合宽松解析（类名段分隔集不含逗号，
// `.x,.missing` 吞成单类名 `x,missing`）→ 内层恒不匹配 → 否定失效全通过。
// 23 键：列表语义 6Δ + complex 实参 4Δ（k38360 翻案：conservative 拒收→NotComplex
// 延后复评，4 键值随定谳更新）+ 单实参不变性/护栏负案 10 绿 +
// DF-T56-1 返修 s326 混合列表伪类直评 3 键（2Δ 红先行 + 1 回归绿键）。
#[test]
fn test_query_not_selector_list_t56() {
    let doc = parse_html(
        "<html><body>\
         <div id='a' class='x'></div><div id='b'></div>\
         <div id='c' class='missing'></div><div id='d' title='a b'></div>\
         <span id='s1' class='a'></span><span id='s2'></span><span id='s3' class='b'></span>\
         <p id='p1' class='x'></p>\
         <ul id='u'><li id='l1' class='skip'>1</li><li id='l2'>2</li>\
         <li id='l3' class='skip'>3</li><li id='l4'>4</li></ul>\
         <select id='sel'><option id='o1'></option><option id='o2'></option>\
         <option id='o3' class='miss'></option></select>\
         </body></html>",
    );
    let root = doc.root();
    let ids_join = |doc: &Document, nodes: &[NodeId]| -> String {
        nodes
            .iter()
            .map(|id| match doc.get(*id).map(|n| &n.kind) {
                Some(NodeKind::Element(e)) => e.id.as_deref().unwrap_or("").to_string(),
                _ => String::new(),
            })
            .collect::<Vec<_>>()
            .join(",")
    };
    let first_id = |doc: &Document, sel: &str| -> String {
        doc.query_selector(root, sel)
            .map(|id| match doc.get(id).map(|n| &n.kind) {
                Some(NodeKind::Element(e)) => e.id.as_deref().unwrap_or("").to_string(),
                _ => String::new(),
            })
            .unwrap_or_default()
    };
    // 列表实参——任一内层命中即否决。
    let list_div = ids_join(&doc, &doc.query_selector_all(root, "div:not(.x,.missing)"));
    let list_span = ids_join(&doc, &doc.query_selector_all(root, "span:not(.a,.b)"));
    let list_li = ids_join(&doc, &doc.query_selector_all(root, "li:not(.skip,.missing)"));
    let list_order_first = first_id(&doc, "div:not(.missing,.x)");
    let list_veto_first = first_id(&doc, "div:not(.x,.missing)");
    let list_space = ids_join(&doc, &doc.query_selector_all(root, "div:not(.x, .missing)"));
    // 单实参不变性（CSS3 单复合语义保持）。
    let single_arg = ids_join(&doc, &doc.query_selector_all(root, "div:not(.x)"));
    let single_pseudo = ids_join(&doc, &doc.query_selector_all(root, "li:not(:first-child)"));
    let chained = ids_join(&doc, &doc.query_selector_all(root, "ul > li:not(.skip):not(.missing)"));
    let id_hit = first_id(&doc, "p:not(#nope)");
    let id_veto = first_id(&doc, "p:not(#p1)");
    // complex 实参（顶层组合器/空白）——k38360 翻案（Selectors L4 §4.3 实参允许
    // complex selector）：修前 conservative 拒收（valid=false、query 空），修后
    // NotComplex 延后复评——4 div 均无 .b 类，complex 实参不命中任何 div，否定
    // 全通过（first_id 首命中 "a"）。
    let gt_valid = selector_is_valid("div:not(.a > .b)");
    let gt_query = first_id(&doc, "div:not(.a > .b)");
    let desc_valid = selector_is_valid("div:not(.a .b)");
    let desc_query = first_id(&doc, "div:not(.a .b)");
    // 护栏：引号内空白属属性值、非组合器——不得过拒。
    let attr_valid = selector_is_valid(r#"div:not([title="a b"])"#);
    let attr_query = ids_join(&doc, &doc.query_selector_all(root, r#"div:not([title="a b"])"#));
    // 函数式伪类嵌套（k211 起深度感知配对，实参不再被内层闭括号截断）——
    // `:not(:is(.a,.b))` 合法且可求值；4 个 div 均无 .a/.b 类，否定全通过，
    // 首命中文档序第一个 div#a。
    let nested_valid = selector_is_valid("div:not(:is(.a,.b))");
    let nested_query = first_id(&doc, "div:not(:is(.a,.b))");
    // 空实参非法（非 forgiving 列表）。
    let empty_valid = selector_is_valid("div:not()");
    // 单实参前后空白——外部 fab4dce47 采纳（Cursor Agent 首报，控制器核验采纳，
    // Blink 真值 evidence/t56-oracle-space-result.txt g01–g04）：单实参 fallback
    // 原样未 trim → tokenize 把尾/前 ASCII 空白记为后代组合器过拒；修前红探
    // Δ=下方 4 查询键。列表项 splitter 本就 trim（padded 列表恒一键）。
    // 负控制（Blink 亦非法，修前后恒一）：`. x` 内部空白仍过拒、`:not(   )`
    // 空 padded 仍非法。
    let not_lead_space = ids_join(&doc, &doc.query_selector_all(root, "div:not( .x)"));
    let not_trail_space = ids_join(&doc, &doc.query_selector_all(root, "div:not(.x )"));
    let not_both_space = ids_join(&doc, &doc.query_selector_all(root, "div:not( .x )"));
    let not_trail_tab = ids_join(&doc, &doc.query_selector_all(root, "div:not(.x\t)"));
    let not_list_padded = ids_join(&doc, &doc.query_selector_all(root, "div:not( .x , .missing )"));
    let not_inner_space_valid = selector_is_valid("div:not(. x)");
    let not_inner_space_query = first_id(&doc, "div:not(. x)");
    let not_empty_padded_valid = selector_is_valid("div:not(   )");
    let not_empty_padded_query = first_id(&doc, "div:not(   )");
    // DF-T56-1 返修：s326 延后复评臂（:not 列表含 `:filtered` 内层时经 Document
    // 复评）混合列表非 Filtered 内层须按 pos 完整直评（伪类语义不可静默丢弃）——
    // `option:not(:filtered, :first-child)` 应只否决真 first-child 项与被过滤项。
    let opt_not_filtered_first = ids_join(
        &doc,
        &doc.query_selector_all(root, "option:not(:filtered, :first-child)"),
    );
    let mut doc_injected = parse_html(
        "<html><body><select id='sel'><option id='o1'></option><option id='o2'></option>\
         <option id='o3'></option></select></body></html>",
    );
    let inj_root = doc_injected.root();
    let inj_o2 = doc_injected.query_selector(inj_root, "#o2").unwrap();
    doc_injected.set_filtered_options(vec![inj_o2]);
    let opt_not_filtered_first_inj = ids_join(
        &doc_injected,
        &doc_injected.query_selector_all(inj_root, "option:not(:filtered, :first-child)"),
    );
    // s326 主消费面回归键：注入后 :not(:filtered) 否决被过滤项（行为不变）。
    let opt_not_filtered_inj = ids_join(
        &doc_injected,
        &doc_injected.query_selector_all(inj_root, "option:not(:filtered)"),
    );
    let actual = format!(
        "{{\"listDiv\":\"{list_div}\",\"listSpan\":\"{list_span}\",\"listLi\":\"{list_li}\",\
         \"listOrderFirst\":\"{list_order_first}\",\"listVetoFirst\":\"{list_veto_first}\",\
         \"listSpaceAfterComma\":\"{list_space}\",\"singleArg\":\"{single_arg}\",\
         \"singlePseudoArg\":\"{single_pseudo}\",\"chainedNot\":\"{chained}\",\
         \"idNotHit\":\"{id_hit}\",\"idNotVeto\":\"{id_veto}\",\"complexGtValid\":\"{gt_valid}\",\
         \"complexGtQuery\":\"{gt_query}\",\"complexDescValid\":\"{desc_valid}\",\
         \"complexDescQuery\":\"{desc_query}\",\"attrSpaceValid\":\"{attr_valid}\",\
         \"attrSpaceQuery\":\"{attr_query}\",\"nestedIsValid\":\"{nested_valid}\",\
         \"nestedIsQuery\":\"{nested_query}\",\"emptyValid\":\"{empty_valid}\",\
         \"notFilteredFirstNoInject\":\"{opt_not_filtered_first}\",\
         \"notFilteredFirstInjected\":\"{opt_not_filtered_first_inj}\",\
         \"notFilteredOnlyInjected\":\"{opt_not_filtered_inj}\",\
         \"notLeadSpace\":\"{not_lead_space}\",\"notTrailSpace\":\"{not_trail_space}\",\
         \"notBothSpace\":\"{not_both_space}\",\"notTrailTab\":\"{not_trail_tab}\",\
         \"notListPaddedBoth\":\"{not_list_padded}\",\
         \"notInnerSpaceValid\":\"{not_inner_space_valid}\",\
         \"notInnerSpaceQuery\":\"{not_inner_space_query}\",\
         \"notEmptyPaddedValid\":\"{not_empty_padded_valid}\",\
         \"notEmptyPaddedQuery\":\"{not_empty_padded_query}\"}}"
    );
    let expected = concat!(
        r#"{"listDiv":"b,d","listSpan":"s2","listLi":"l2,l4","listOrderFirst":"b","#,
        r#""listVetoFirst":"b","listSpaceAfterComma":"b,d","singleArg":"b,c,d","#,
        r#""singlePseudoArg":"l2,l3,l4","chainedNot":"l2,l4","idNotHit":"p1","idNotVeto":"","#,
        r#""complexGtValid":"true","complexGtQuery":"a","complexDescValid":"true","#,
        r#""complexDescQuery":"a","attrSpaceValid":"true","attrSpaceQuery":"a,b,c","#,
        r#""nestedIsValid":"true","nestedIsQuery":"a","emptyValid":"false","#,
        r#""notFilteredFirstNoInject":"o2,o3","notFilteredFirstInjected":"o3","#,
        r#""notFilteredOnlyInjected":"o1,o3","notLeadSpace":"b,c,d","#,
        r#""notTrailSpace":"b,c,d","notBothSpace":"b,c,d","notTrailTab":"b,c,d","#,
        r#""notListPaddedBoth":"b,d","notInnerSpaceValid":"false","#,
        r#""notInnerSpaceQuery":"","notEmptyPaddedValid":"false","#,
        r#""notEmptyPaddedQuery":""}"#
    );
    assert_eq!(
        actual, expected,
        "T56 :not 列表实参 selector-list 语义全案（32 键，含 fab4dce47 采纳空白形 9 键）"
    );
}

// k38360：`:not()`/`:is()`/`:where()` complex 实参（Selectors L4 §4.3 <negation>/
// §4.1，https://www.w3.org/TR/selectors-4/#negation）——修前任一实参含顶层组合器
// 即 conservative 拒收（整选择器 unsupported），`:has(… :not(.a .b))` 组合链失效
// ＝ selectors 池 627F 根因（matches API 通道与级联通道双通道分裂）。修后
// NotComplex/IsComplex 原串延后形：parse 端保 strict（:not 非法实参仍整拒）/
// forgiving（:is 非法实参丢弃）语义，Document 复评臂经 cached_selector_chain +
// node_matches_selector_chain 右到左求值（与 query_selector_all 同管线）。
#[test]
fn test_query_complex_pseudo_args_k38360() {
    let doc = parse_html(
        "<html><body>\
         <div id='outer' class='a'><div id='d' class='b'></div></div>\
         <div id='plain'></div>\
         <span id='mid' class='a'><b id='hit' class='b'>x</b></span>\
         <b id='miss' class='b'></b>\
         <i id='x1' class='prev'></i><i id='x2' class='m'></i><i id='x3' class='m'></i>\
         <div id='h1' class='a'><p id='q1' class='p'><em id='q2' class='b'></em></p></div>\
         <div id='h2'><em id='q3' class='b'></em></div>\
         </body></html>",
    );
    let root = doc.root();
    let ids_join = |doc: &Document, nodes: &[NodeId]| -> String {
        nodes
            .iter()
            .map(|id| match doc.get(*id).map(|n| &n.kind) {
                Some(NodeKind::Element(e)) => e.id.as_deref().unwrap_or("").to_string(),
                _ => String::new(),
            })
            .collect::<Vec<_>>()
            .join(",")
    };
    // :is/:where complex 实参——后代组合器右到左（#d/#hit/#q2 有 .a 祖先命中，
    // #miss 无）。
    assert_eq!(ids_join(&doc, &doc.query_selector_all(root, ":is(.a .b)")), "d,hit,q2");
    assert_eq!(
        ids_join(&doc, &doc.query_selector_all(root, ":where(.a .b)")),
        "d,hit,q2"
    );
    // :not complex 实参——否定右到左（#hit 被否决，#miss 通过）。
    assert_eq!(ids_join(&doc, &doc.query_selector_all(root, "b:not(.a .b)")), "miss");
    // :not 兄弟组合器（NextSibling 右到左：x2 前邻 .prev 被否决）。
    assert_eq!(
        ids_join(&doc, &doc.query_selector_all(root, "i:not(.prev + .m)")),
        "x1,x3"
    );
    // :has 内嵌 complex 否定——627F 主形态（not-pseudo-containing-complex-in-has）：
    // h1 内 em 命中 `.a .b` 被否定、h2 内 em 不命中 → 仅 h2。
    assert_eq!(
        ids_join(&doc, &doc.query_selector_all(root, "div:has(em:not(.a .b))")),
        "h2"
    );
    // 混合列表（complex+simple 实参并存）同语义。
    assert_eq!(
        ids_join(&doc, &doc.query_selector_all(root, "div:has(em:not(.a .b, .zzz))")),
        "h2"
    );
    // :has 内嵌 complex 并集（is-pseudo-containing-complex-in-has 形态）：
    // h1 内 em 命中 `.a .b`（任一实参）、h2 内 em 两实参皆不命中 → 仅 h1。
    assert_eq!(
        ids_join(&doc, &doc.query_selector_all(root, "div:has(em:is(.x .b, .a .b))")),
        "h1"
    );
    // strict 语义：:not 非法 complex 实参（悬空组合器）整选择器仍拒收。
    assert!(!selector_is_valid("div:not(.a >)"));
    assert!(!selector_is_valid("div:not(.a >, .ok)"));
    // forgiving 语义：:is 非法实参丢弃、合法部分存活；全非法（空表）＝合法零
    // 匹配（csswg-drafts #413，WPT forgiving-selector-list assert_false＋null 面）。
    assert!(selector_is_valid(":is(.a >, #hit)"));
    assert_eq!(ids_join(&doc, &doc.query_selector_all(root, "b:is(.a >, #hit)")), "hit");
    assert!(selector_is_valid(":is(.a >)"));
    assert!(doc.query_selector_all(root, ":is(.a >)").is_empty());
    // 未知伪类 complex 实参同语义（WPT forgiving 页形）。
    assert!(selector_is_valid(":is(:unknown-pseudo(.b, .c) .b)"));
    assert!(
        doc.query_selector_all(root, ":is(:unknown-pseudo(.b, .c) .b)")
            .is_empty()
    );
    // :host() 实参 compound-only（css-shadow-1 §host，WPT parse-not invalid 臂）——
    // complex 延后形实参整选择器非法。
    assert!(!selector_is_valid(":host(:not(.a .b))"));
    assert!(!selector_is_valid(":host(:is(.a .b))"));
}

#[test]
fn test_query_selector_nth_last() {
    let doc = parse_html("<html><body><ul><li>1</li><li>2</li><li>3</li><li>4</li></ul></body></html>");
    let root = doc.root();
    // :nth-last-child(1) = :last-child → "4"。
    assert_eq!(
        doc.text_content(doc.query_selector(root, "li:nth-last-child(1)").unwrap()),
        Some("4".to_string())
    );
    // :nth-last-child(2) → "3"。
    assert_eq!(
        doc.text_content(doc.query_selector(root, "li:nth-last-child(2)").unwrap()),
        Some("3".to_string())
    );
    // :nth-last-of-type(odd) → 倒数第 1、3 → "4"、"2"。
    let odds = doc.query_selector_all(root, "li:nth-last-of-type(odd)");
    let texts: Vec<_> = odds.iter().filter_map(|id| doc.text_content(*id)).collect();
    assert_eq!(texts, vec!["2".to_string(), "4".to_string()]);
}

#[test]
fn test_query_selector_is_where() {
    let doc = parse_html(
        "<html><body>\
         <p class='a'>P-A</p><span class='b'>S-B</span><div class='a'>D-A</div><p class='c'>P-C</p>\
         </body></html>",
    );
    let root = doc.root();
    // :is(.a, .b) → class a 或 b（P-A, S-B, D-A）。
    let matched = doc.query_selector_all(root, ":is(.a, .b)");
    assert_eq!(matched.len(), 3, ":is(.a,.b) 应匹配 3 个");
    // :where(.c) → class c（P-C）。
    let c = doc.query_selector(root, ":where(.c)").expect(":where(.c)");
    assert_eq!(doc.text_content(c), Some("P-C".to_string()));
    // 组合：p:is(.a) → p 且 class a（P-A；排除 div.a）。
    let pa = doc.query_selector_all(root, "p:is(.a)");
    assert_eq!(pa.len(), 1);
    assert_eq!(doc.text_content(pa[0]), Some("P-A".to_string()));
}

#[test]
fn test_query_selector_has() {
    // 注意：p3 用 <section> 包裹（section 为块级、不触发 p 自动闭合、非 div），
    // 使 .child 真正成为 p3 的孙节点。若用 <p> 包裹，HTML5 解析器会在 <div> 前自动闭合 <p>，
    // 致 .child 升格为 p3 的直接子（与「孙」语义相悖）。
    let doc = parse_html(
        "<html><body>\
         <div class='parent' id='p1'><span class='child'>c</span></div>\
         <div class='parent' id='p2'>no child</div>\
         <div class='parent' id='p3'><section><div class='child'>x</div></section></div>\
         </body></html>",
    );
    let root = doc.root();
    let ids_of =
        |sels: &[NodeId]| -> Vec<String> { sels.iter().filter_map(|id| doc.get_attribute(*id, "id")).collect() };
    // div:has(.child) → p1（直接子 .child）、p3（后代 .child）。p2 无 .child → 不匹配。
    let has_child = doc.query_selector_all(root, "div:has(.child)");
    let ids = ids_of(&has_child);
    assert!(ids.contains(&"p1".to_string()), "p1 直接子 .child 应匹配 :has(.child)");
    assert!(ids.contains(&"p3".to_string()), "p3 后代 .child 应匹配 :has(.child)");
    assert!(!ids.contains(&"p2".to_string()), "p2 无 .child 不应匹配 :has(.child)");
    // :has(> .child) → 仅直接子为 .child 的（p1）。p3 的直接子是 section（非 .child）→ 不匹配。
    let has_direct = doc.query_selector_all(root, "div:has(> .child)");
    let direct_ids = ids_of(&has_direct);
    assert!(
        direct_ids.contains(&"p1".to_string()),
        "p1 直接子 .child 应匹配 :has(> .child)"
    );
    assert!(
        !direct_ids.contains(&"p3".to_string()),
        "p3 的 .child 是孙（在 section 内），不应匹配 :has(> .child)"
    );
    // 后代作用域内嵌组合器：:has(section .child) → 仅 p3（section 内有 .child）。
    let has_combinator = doc.query_selector_all(root, "div:has(section .child)");
    let comb_ids = ids_of(&has_combinator);
    assert!(comb_ids.contains(&"p3".to_string()), "p3 应匹配 :has(section .child)");
    assert!(
        !comb_ids.contains(&"p1".to_string()),
        "p1 无 section 不应匹配 :has(section .child)"
    );
    // 负向：无任何后代匹配 → 空集。
    assert!(doc.query_selector_all(root, "div:has(.nonexistent)").is_empty());
    assert!(doc.query_selector_all(root, "div:has(> .nonexistent)").is_empty());
}

#[test]
fn test_query_selector_form_state_pseudo() {
    let doc = parse_html(
        "<html><body>\
         <input type='checkbox' id='cb-on' checked>\
         <input type='checkbox' id='cb-off'>\
         <input type='radio' id='rd-on' checked>\
         <input type='text' id='txt' checked>\
         <input type='text' id='txt-dis' disabled>\
         <button id='btn-dis' disabled>b</button>\
         <button id='btn'>b2</button>\
         <select id='sel' disabled>\
           <option id='opt-a' selected>a</option>\
           <option id='opt-b'>b</option>\
         </select>\
         </body></html>",
    );
    let root = doc.root();
    let ids_of =
        |sels: &[NodeId]| -> Vec<String> { sels.iter().filter_map(|id| doc.get_attribute(*id, "id")).collect() };
    // :checked → cb-on（checked checkbox）、rd-on（checked radio）、opt-a（selected option）。
    // text#txt 虽带 checked 属性但 type=text 非 checkbox/radio → 不匹配。
    let checked = ids_of(&doc.query_selector_all(root, ":checked"));
    assert!(
        checked.contains(&"cb-on".to_string()),
        "checked checkbox 应匹配 :checked"
    );
    assert!(checked.contains(&"rd-on".to_string()), "checked radio 应匹配 :checked");
    assert!(
        checked.contains(&"opt-a".to_string()),
        "selected option 应匹配 :checked"
    );
    assert!(
        !checked.contains(&"cb-off".to_string()),
        "未选 checkbox 不应匹配 :checked"
    );
    assert!(
        !checked.contains(&"txt".to_string()),
        "type=text 带 checked 属性不应匹配 :checked"
    );
    // :disabled → txt-dis、btn-dis、sel（带 disabled 的表单控件）。opt-a/opt-b 位于禁用 <select>
    // 内 → HTML spec §4.10.10 传播禁用（R3277 select→option 禁用传播）。
    let disabled = ids_of(&doc.query_selector_all(root, ":disabled"));
    assert!(disabled.contains(&"txt-dis".to_string()));
    assert!(disabled.contains(&"btn-dis".to_string()));
    assert!(disabled.contains(&"sel".to_string()));
    assert!(
        disabled.contains(&"opt-a".to_string()),
        "禁用 <select> 内的 <option> 经传播应匹配 :disabled"
    );
    assert!(
        disabled.contains(&"opt-b".to_string()),
        "禁用 <select> 内的 <option> 经传播应匹配 :disabled"
    );
    assert!(!disabled.contains(&"btn".to_string()), "启用 button 不应匹配 :disabled");
    // :enabled → 表单控件且非禁用：cb-on/cb-off/rd-on/txt/btn。
    let enabled = ids_of(&doc.query_selector_all(root, ":enabled"));
    for id in ["cb-on", "cb-off", "rd-on", "txt", "btn"] {
        assert!(enabled.contains(&id.to_string()), "{id} 应匹配 :enabled");
    }
    assert!(
        !enabled.contains(&"txt-dis".to_string()),
        "禁用 input 不应匹配 :enabled"
    );
    assert!(
        !enabled.contains(&"btn-dis".to_string()),
        "禁用 button 不应匹配 :enabled"
    );
    // 组合：input:checked + input:disabled 互补，input:text:enabled 命中。
    let enabled_text = doc.query_selector_all(root, "input:enabled");
    assert!(
        enabled_text
            .iter()
            .any(|id| doc.get_attribute(*id, "id") == Some("txt".to_string()))
    );
    assert!(
        !enabled_text
            .iter()
            .any(|id| doc.get_attribute(*id, "id") == Some("txt-dis".to_string())),
        "禁用 text 不应在 input:enabled 中"
    );
}

#[test]
fn test_query_selector_fieldset_disabled_propagation_r3277() {
    // R3277：HTML spec §4.10.18 禁用传播。
    // <fieldset disabled> 内的后代表单控件经传播匹配 :disabled，**首个 <legend> 内除外**；
    // <select disabled> 内的 <option> 同样传播（§4.10.10）；<optgroup disabled> 内 option 传播。
    let doc = parse_html(
        "<html><body>\
         <fieldset id='fs' disabled>\
           <legend><input id='legend-in' type='text'></legend>\
           <input id='body-in' type='text'>\
           <select id='inner-sel'>\
             <option id='inner-opt'>x</option>\
           </select>\
           <button id='body-btn'>b</button>\
         </fieldset>\
         <fieldset id='fs2'>\
           <input id='outside' type='text'>\
         </fieldset>\
         <select id='sel-dis' disabled>\
           <optgroup id='og-dis' disabled><option id='og-opt'>y</option></optgroup>\
           <option id='sel-opt'>z</option>\
         </select>\
         <button id='free-btn'>f</button>\
         </body></html>",
    );
    let root = doc.root();
    let ids_of =
        |sels: &[NodeId]| -> Vec<String> { sels.iter().filter_map(|id| doc.get_attribute(*id, "id")).collect() };
    let disabled = ids_of(&doc.query_selector_all(root, ":disabled"));
    let enabled = ids_of(&doc.query_selector_all(root, ":enabled"));

    // fieldset 自身 disabled（样式按属性直判；:disabled 选择器对 fieldset 不匹配——
    // fieldset 不在 is_disableable_tag，本测用控件断言传播）。
    // legend 内控件豁免：legend-in 启用。
    assert!(
        !disabled.contains(&"legend-in".to_string()),
        "首个 legend 内控件应豁免 fieldset disabled 传播"
    );
    assert!(
        enabled.contains(&"legend-in".to_string()),
        "首个 legend 内控件应匹配 :enabled"
    );
    // fieldset body 内控件传播禁用。
    assert!(
        disabled.contains(&"body-in".to_string()),
        "禁用 fieldset body 内 input 应传播匹配 :disabled"
    );
    assert!(
        disabled.contains(&"body-btn".to_string()),
        "禁用 fieldset body 内 button 应传播匹配 :disabled"
    );
    // fieldset 内 select（未自身 disabled）的 option 亦经 fieldset 传播禁用。
    assert!(
        disabled.contains(&"inner-opt".to_string()),
        "禁用 fieldset 内 select 的 option 应传播匹配 :disabled"
    );
    // 未禁用 fieldset 内控件正常启用。
    assert!(
        enabled.contains(&"outside".to_string()),
        "未禁用 fieldset 内控件应匹配 :enabled"
    );
    // select disabled → 其 option 传播禁用（§4.10.10）。
    assert!(
        disabled.contains(&"sel-opt".to_string()),
        "禁用 select 内 option 应传播匹配 :disabled"
    );
    // optgroup disabled → 其 option 传播禁用（即便 select 亦禁用，option 仍禁用）。
    assert!(
        disabled.contains(&"og-opt".to_string()),
        "禁用 optgroup 内 option 应传播匹配 :disabled"
    );
    // 自由控件启用。
    assert!(enabled.contains(&"free-btn".to_string()), "无关 button 应匹配 :enabled");
    assert!(
        !disabled.contains(&"free-btn".to_string()),
        "无关 button 不应匹配 :disabled"
    );
}

#[test]
fn test_form_state_disabled_boundary_set_model_r5381() {
    // R5381：host 侧 is_effectively_disabled 边界集模型统一（s214，与 s212 语料验证
    // 过的 shim _zwFeDisabled、style-system :disabled 三面一致，concept-option-disabled）。
    // 钉面：嵌套 optgroup 不级联、select 截断 optgroup 传播、包裹层穿行、optgroup 自身
    // 经 select 传播、fieldset 逐层豁免（内层 legend 不屏蔽外层 disabled fieldset）。
    let doc = parse_html(
        "<html><body>\
         <select id='sel'>\
           <optgroup id='og-a' disabled>\
             <optgroup id='og-b'><option id='og-nested'>n</option></optgroup>\
           </optgroup>\
         </select>\
         <optgroup id='og-plain' disabled>\
           <select id='sel-in-og'><option id='opt-in-sel'>s</option></select>\
           <div id='wrap'><option id='opt-wrapped'>w</option></div>\
           <select id='sel-dis-in-og' disabled><option id='opt-sel-dis'>d</option></select>\
           <option id='opt-direct'>o</option>\
         </optgroup>\
         <select id='sel-dis' disabled><optgroup id='og-in-sel'>g</optgroup></select>\
         <fieldset id='fs-outer' disabled>\
           <legend id='lg-outer'>t</legend>\
           <fieldset id='fs-inner'>\
             <legend id='lg-inner'><input id='in-inner-lg'></legend>\
             <input id='in-inner-body'>\
           </fieldset>\
         </fieldset>\
         <div id='dq' disabled></div>\
         </body></html>",
    );
    let root = doc.root();
    let ids_of =
        |sels: &[NodeId]| -> Vec<String> { sels.iter().filter_map(|id| doc.get_attribute(*id, "id")).collect() };
    let disabled = ids_of(&doc.query_selector_all(root, ":disabled"));
    let enabled = ids_of(&doc.query_selector_all(root, ":enabled"));

    // 嵌套 optgroup 不级联：og-nested 位于禁用 og-a 的内层未禁用 og-b 中 → 启用。
    assert!(
        enabled.contains(&"og-nested".to_string()),
        "嵌套 optgroup 不级联：内层 optgroup 的 option 不应继承外层禁用"
    );
    // OPTGROUP 自身不从 OPTGROUP 级联：og-b 启用。
    assert!(
        enabled.contains(&"og-b".to_string()),
        "嵌套 optgroup 自身不应继承外层 optgroup 禁用"
    );
    // select 截断 optgroup 传播：opt-in-sel 位于禁用 og-plain 内未禁用 select 中 → 启用。
    assert!(
        enabled.contains(&"opt-in-sel".to_string()),
        "select 边界应截断外层 optgroup 禁用传播"
    );
    // 包裹层穿行：opt-wrapped 经 div 落在禁用 og-plain 内 → 禁用。
    assert!(
        disabled.contains(&"opt-wrapped".to_string()),
        "包裹层应穿行：div 内 option 仍继承 optgroup 禁用"
    );
    // select 边界直判：opt-sel-dis 位于禁用 select 内（外层 optgroup 亦禁用）→ 禁用。
    assert!(
        disabled.contains(&"opt-sel-dis".to_string()),
        "禁用 select 内 option 应传播禁用"
    );
    // optgroup 直接子 option 传播：opt-direct → 禁用。
    assert!(
        disabled.contains(&"opt-direct".to_string()),
        "禁用 optgroup 直接子 option 应传播禁用"
    );
    // optgroup 自身经 select 传播：og-in-sel 位于禁用 sel-dis 内 → 禁用。
    assert!(
        disabled.contains(&"og-in-sel".to_string()),
        "禁用 select 内 optgroup 应传播禁用"
    );
    // fieldset 逐层豁免：in-inner-lg 位于内层 fs-inner 首个 legend 内（豁免内层），
    // 但外层 fs-outer 的走查位是 fs-inner 而非其首个 legend lg-outer → 外层仍禁用。
    // （旧合并走查把内层 legend 旗标带出、错误豁免外层 disabled fieldset——本断言钉修复。）
    assert!(
        disabled.contains(&"in-inner-lg".to_string()),
        "内层 legend 豁免不应屏蔽外层 disabled fieldset 传播"
    );
    assert!(
        disabled.contains(&"in-inner-body".to_string()),
        "内层 fieldset body 内控件应传播禁用"
    );
    // sanity：外层 select 未禁用 → 启用。
    assert!(enabled.contains(&"sel".to_string()), "未禁用 select 应匹配 :enabled");

    // 非可禁用元素带 disabled 属性：Document 权威门不认可（不匹配 :disabled）。
    assert!(!disabled.contains(&"dq".to_string()), "非可禁用元素不应匹配 :disabled");

    // 自由函数（focus 面）委托等价：可禁用族与 Document 权威一致。
    let find = |sel: &str| -> NodeId { *doc.query_selector_all(root, sel).first().expect("test node 应存在") };
    assert!(
        is_effectively_disabled(&doc, find("#opt-wrapped")),
        "自由函数应与权威一致：包裹穿行禁用"
    );
    assert!(
        !is_effectively_disabled(&doc, find("#opt-in-sel")),
        "自由函数应与权威一致：select 截断（旧平面走查误判禁用）"
    );
    assert!(
        is_effectively_disabled(&doc, find("#in-inner-lg")),
        "自由函数应与权威一致：外层 fieldset 传播"
    );
    // legacy quirk：非可禁用元素带 disabled 属性在自由函数面判 true（R3056 形态保留）。
    assert!(
        is_effectively_disabled(&doc, find("#dq")),
        "自由函数 quirk：div[disabled] 判 true（与 :disabled 权威门有意分歧）"
    );
}

#[test]
fn test_query_selector_form_state_required_readonly_r3278() {
    // R3278：DOM `:required`/`:optional`/`:read-only`/`:read-write` 选择器（此前仅 style-system CSS 支持，
    // querySelector/querySelectorAll 不识别）。语义与 style-system 同源（HTML spec）：
    //   :required/:optional——可约束表单控件（input/select/textarea）带/不带 `required`；
    //   :read-write——文本可编辑 type 的 input 或 textarea，无 readonly/disabled；
    //   :read-only——非 :read-write（含所有非表单元素）。
    let doc = parse_html(
        "<html><body>\
         <input id='req-in' type='text' required>\
         <input id='opt-in' type='text'>\
         <input id='ro-in' type='text' readonly>\
         <input id='cb' type='checkbox' required>\
         <select id='sel' required><option>x</option></select>\
         <textarea id='ta'></textarea>\
         <input id='btn-in' type='button'>\
         <p id='p'>text</p>\
         <fieldset disabled><input id='fs-in' type='text'></fieldset>\
         </body></html>",
    );
    let root = doc.root();
    let ids_of =
        |sels: &[NodeId]| -> Vec<String> { sels.iter().filter_map(|id| doc.get_attribute(*id, "id")).collect() };

    // :required → 可约束控件带 required：req-in（text+required）、cb（checkbox+required）、sel（select+required）。
    let required = ids_of(&doc.query_selector_all(root, ":required"));
    assert!(
        required.contains(&"req-in".to_string()),
        "required text input 应匹配 :required"
    );
    assert!(
        required.contains(&"cb".to_string()),
        "required checkbox 应匹配 :required"
    );
    assert!(
        required.contains(&"sel".to_string()),
        "required select 应匹配 :required"
    );
    assert!(
        !required.contains(&"opt-in".to_string()),
        "无 required 的 input 不应匹配 :required"
    );
    assert!(
        !required.contains(&"btn-in".to_string()),
        "type=button 不可约束，即使有 required 也不应匹配 :required"
    );

    // :optional → 可约束控件无 required：opt-in、ta（textarea 可约束无 required）。
    let optional = ids_of(&doc.query_selector_all(root, ":optional"));
    assert!(
        optional.contains(&"opt-in".to_string()),
        "无 required input 应匹配 :optional"
    );
    assert!(
        optional.contains(&"ta".to_string()),
        "无 required textarea 应匹配 :optional"
    );
    assert!(
        !optional.contains(&"req-in".to_string()),
        "required input 不应匹配 :optional"
    );

    // :read-write → 文本可编辑 input/textarea 无 readonly/disabled：opt-in、ta、req-in（required 仍可编辑）。
    let read_write = ids_of(&doc.query_selector_all(root, ":read-write"));
    assert!(
        read_write.contains(&"opt-in".to_string()),
        "普通 text input 应匹配 :read-write"
    );
    assert!(read_write.contains(&"ta".to_string()), "textarea 应匹配 :read-write");
    assert!(
        read_write.contains(&"req-in".to_string()),
        "required text input 仍可编辑，应匹配 :read-write"
    );
    assert!(
        !read_write.contains(&"ro-in".to_string()),
        "readonly input 不应匹配 :read-write"
    );
    assert!(
        !read_write.contains(&"btn-in".to_string()),
        "type=button 非文本可编辑，不应匹配 :read-write"
    );
    // fieldset 传播禁用：fs-in 自身无 disabled，但位于禁用 fieldset 内 → 经传播禁用 → 只读。
    assert!(
        !read_write.contains(&"fs-in".to_string()),
        "禁用 fieldset 内 input 经传播禁用应为只读，不应匹配 :read-write"
    );

    // :read-only → 非 :read-write：ro-in（readonly）、btn-in（非文本）、cb（checkbox）、p（非表单）。
    let read_only = ids_of(&doc.query_selector_all(root, ":read-only"));
    assert!(
        read_only.contains(&"ro-in".to_string()),
        "readonly input 应匹配 :read-only"
    );
    assert!(read_only.contains(&"p".to_string()), "非表单 <p> 应匹配 :read-only");
    assert!(read_only.contains(&"cb".to_string()), "checkbox 应匹配 :read-only");
    assert!(
        read_only.contains(&"fs-in".to_string()),
        "禁用 fieldset 内 input 经传播禁用应匹配 :read-only"
    );
    assert!(
        !read_only.contains(&"opt-in".to_string()),
        "可编辑 text input 不应匹配 :read-only"
    );

    // 组合：input:required 与 input:optional 互补（验证多伪类 AND）。
    let req_text = ids_of(&doc.query_selector_all(root, "input:required"));
    assert!(req_text.contains(&"req-in".to_string()));
    assert!(req_text.contains(&"cb".to_string()));
    assert!(
        !req_text.contains(&"opt-in".to_string()),
        "input:required 不应含 optional input"
    );
}

#[test]
fn test_query_selector_placeholder_default_indeterminate_r3279() {
    // R3279：DOM `:placeholder-shown`/`:default`/`:indeterminate` 选择器（此前仅 CSS 侧实现）。
    // 语义与 style-system 同源（HTML spec），共享 Document 权威方法：
    //   :placeholder-shown——input/textarea 有 placeholder 且当前无值；
    //   :default——option selected / checkbox|radio checked / form 内首个 submit 按钮；
    //   :indeterminate——progress 无 value / radio 组（同 name+同 form）内无 checked 成员。
    let doc = parse_html(
        "<html><body>\
         <form id='form1'>\
           <input id='ph-empty' type='text' placeholder='hint'>\
           <input id='ph-filled' type='text' placeholder='hint' value='x'>\
           <textarea id='ph-ta-empty' placeholder='hint'></textarea>\
           <textarea id='ph-ta-filled' placeholder='hint'>text</textarea>\
           <input id='def-cb' type='checkbox' checked>\
           <input id='def-radio-a' type='radio' name='g' checked>\
           <input id='def-radio-b' type='radio' name='g'>\
           <option id='def-opt' selected>x</option>\
           <button id='def-submit' type='submit'>go</button>\
           <button id='def-btn-type' type='button'>no</button>\
         </form>\
         <input id='ind-radio1' type='radio' name='r'>\
         <input id='ind-radio2' type='radio' name='r'>\
         <input id='ind-radio-checked-grp' type='radio' name='c' checked>\
         <input id='ind-radio-other' type='radio' name='c'>\
         <progress id='ind-prog'></progress>\
         <progress id='det-prog' value='50'></progress>\
         </body></html>",
    );
    let root = doc.root();
    let ids_of =
        |sels: &[NodeId]| -> Vec<String> { sels.iter().filter_map(|id| doc.get_attribute(*id, "id")).collect() };

    // :placeholder-shown → 有 placeholder 且无值：ph-empty（input value 空）、ph-ta-empty（textarea 空）。
    let ph_shown = ids_of(&doc.query_selector_all(root, ":placeholder-shown"));
    assert!(
        ph_shown.contains(&"ph-empty".to_string()),
        "有 placeholder 且无值的 input 应匹配 :placeholder-shown"
    );
    assert!(
        ph_shown.contains(&"ph-ta-empty".to_string()),
        "有 placeholder 且无内容的 textarea 应匹配 :placeholder-shown"
    );
    assert!(
        !ph_shown.contains(&"ph-filled".to_string()),
        "有 value 的 input 不应匹配 :placeholder-shown"
    );
    assert!(
        !ph_shown.contains(&"ph-ta-filled".to_string()),
        "有内容的 textarea 不应匹配 :placeholder-shown"
    );

    // :default → def-cb（checkbox checked）、def-radio-a（radio checked）、def-opt（option selected）、
    // def-submit（form 内首个 submit 按钮）；def-btn-type（type=button）非 submit 候选不匹配；
    // def-radio-b（未 checked）不匹配。
    let default = ids_of(&doc.query_selector_all(root, ":default"));
    assert!(
        default.contains(&"def-cb".to_string()),
        "checked checkbox 应匹配 :default"
    );
    assert!(
        default.contains(&"def-radio-a".to_string()),
        "checked radio 应匹配 :default"
    );
    assert!(
        default.contains(&"def-opt".to_string()),
        "selected option 应匹配 :default"
    );
    assert!(
        default.contains(&"def-submit".to_string()),
        "form 内首个 submit 按钮应匹配 :default"
    );
    assert!(
        !default.contains(&"def-btn-type".to_string()),
        "type=button 非 submit 候选，不应匹配 :default"
    );
    assert!(
        !default.contains(&"def-radio-b".to_string()),
        "未 checked radio 不应匹配 :default"
    );

    // :indeterminate → ind-prog（progress 无 value）、ind-radio1/ind-radio2（组 r 无 checked）；
    // ind-radio-other（组 c 有 checked 成员 ind-radio-checked-grp）不匹配；det-prog（有 value）不匹配。
    let indeterminate = ids_of(&doc.query_selector_all(root, ":indeterminate"));
    assert!(
        indeterminate.contains(&"ind-prog".to_string()),
        "无 value 的 progress 应匹配 :indeterminate"
    );
    assert!(
        indeterminate.contains(&"ind-radio1".to_string()),
        "组内无 checked 的 radio 应匹配 :indeterminate"
    );
    assert!(
        indeterminate.contains(&"ind-radio2".to_string()),
        "组内无 checked 的 radio 应匹配 :indeterminate"
    );
    assert!(
        !indeterminate.contains(&"ind-radio-other".to_string()),
        "组内有 checked 成员时 radio 不应匹配 :indeterminate"
    );
    assert!(
        !indeterminate.contains(&"det-prog".to_string()),
        "有 value 的 progress 不应匹配 :indeterminate"
    );
}

#[test]
fn test_query_selector_anylink_scope_lang_dir_r3281() {
    // R3281：DOM `:any-link`/`:link`/`:visited`/`:scope`/`:lang()`/`:dir()` 选择器（此前仅 CSS 侧
    // 实现）→ querySelector 走 DOM 路径不识别。语义与 style-system 同源（CSS Selectors L4），
    // 共享 Document 权威方法（lang/dir/scope 提升至 document/lang_dir.rs）。
    let doc = parse_html(
        "<html lang='en' dir='ltr'><body>\
         <a id='link-a' href='https://example.com'>A</a>\
         <a id='link-nohref'>no href</a>\
         <area id='link-area' href='/x'>\
         <link id='link-elem' href='styles.css'>\
         <p id='en-p'>english</p>\
         <p id='en-us-p' lang='en-US'>american</p>\
         <p id='fr-p' lang='fr'>français</p>\
         <p id='rtl-p' dir='rtl'>مرحبا</p>\
         <p id='rtl-inherit' dir='rtl'><span id='rtl-child'>kid</span></p>\
         <div id='rtl-auto' dir='auto'>مرحبا ABC</div>\
         </body></html>",
    );
    let root = doc.root();
    let ids_of =
        |sels: &[NodeId]| -> Vec<String> { sels.iter().filter_map(|id| doc.get_attribute(*id, "id")).collect() };

    // :any-link → a/area/link 带 href 并集：link-a、link-area、link-elem；link-nohref 无 href 不匹配。
    let any_links = ids_of(&doc.query_selector_all(root, ":any-link"));
    assert!(
        any_links.contains(&"link-a".to_string()),
        ":any-link 应匹配带 href 的 <a>"
    );
    assert!(
        any_links.contains(&"link-area".to_string()),
        ":any-link 应匹配带 href 的 <area>"
    );
    assert!(
        any_links.contains(&"link-elem".to_string()),
        ":any-link 应匹配带 href 的 <link>"
    );
    assert!(
        !any_links.contains(&"link-nohref".to_string()),
        ":any-link 不应匹配无 href 的 <a>"
    );

    // :link（CSS Selectors L4 §18）＝超链接源锚 a/area[href]；HTML <link> 是外部资源
    // 链接非超链接，仅归 :any-link（4bcb46c34 收窄；WPT dom/nodes selectors 套件
    // "not matching link elements with href attributes" 钉面）。
    let links = ids_of(&doc.query_selector_all(root, ":link"));
    assert!(links.contains(&"link-a".to_string()), ":link 应匹配带 href 的 <a>");
    assert!(
        links.contains(&"link-area".to_string()),
        ":link 应匹配带 href 的 <area>"
    );
    assert!(
        !links.contains(&"link-elem".to_string()),
        ":link 不应匹配外部资源链接 <link>"
    );
    assert!(
        !links.contains(&"link-nohref".to_string()),
        ":link 不应匹配无 href 的 <a>"
    );

    // :visited → 静态永不匹配（隐私安全，防历史探测）。
    let visited = ids_of(&doc.query_selector_all(root, ":visited"));
    assert!(
        visited.is_empty(),
        ":visited 静态应永不匹配（隐私安全），实际 {visited:?}"
    );

    // :scope → 文档根元素（<html>，等价 :root）。body 内元素不匹配。
    let scope = doc.query_selector_all(root, ":scope");
    assert_eq!(scope.len(), 1, ":scope 应仅匹配文档根元素 <html>，实际匹配 {scope:?}");

    // :lang(en) → 自身或祖先 lang 属性匹配：en-p（lang=en 继承）、en-us-p（lang=en-US，en 前缀匹配）；
    // fr-p（lang=fr）不匹配。:lang(en-US) → 仅 en-us-p（en 不匹配 en-US 范围，前缀语义）。
    let lang_en = ids_of(&doc.query_selector_all(root, ":lang(en)"));
    assert!(lang_en.contains(&"en-p".to_string()), ":lang(en) 应匹配 lang=en 的元素");
    assert!(
        lang_en.contains(&"en-us-p".to_string()),
        ":lang(en) 应匹配 lang=en-US（前缀语义）"
    );
    assert!(!lang_en.contains(&"fr-p".to_string()), ":lang(en) 不应匹配 lang=fr");
    let lang_en_us = ids_of(&doc.query_selector_all(root, ":lang(en-US)"));
    assert!(
        lang_en_us.contains(&"en-us-p".to_string()),
        ":lang(en-US) 应匹配 lang=en-US"
    );
    assert!(
        !lang_en_us.contains(&"en-p".to_string()),
        ":lang(en-US) 不应匹配 lang=en（范围子标签数 > 语言子标签数）"
    );

    // :dir(rtl) → dir 属性沿祖先继承：rtl-p（dir=rtl）、rtl-child（祖先 dir=rtl）匹配；
    // rtl-auto（dir=auto，子树首个强字符为阿拉伯文 RTL）匹配。
    let dir_rtl = ids_of(&doc.query_selector_all(root, ":dir(rtl)"));
    assert!(dir_rtl.contains(&"rtl-p".to_string()), ":dir(rtl) 应匹配 dir=rtl 元素");
    assert!(
        dir_rtl.contains(&"rtl-child".to_string()),
        ":dir(rtl) 应沿祖先继承匹配 dir=rtl 的后代"
    );
    assert!(
        dir_rtl.contains(&"rtl-auto".to_string()),
        ":dir(rtl) 应匹配 dir=auto 且子树首字符为 RTL 的元素"
    );
    assert!(
        !dir_rtl.contains(&"en-p".to_string()),
        ":dir(rtl) 不应匹配 LTR 元素（html dir=ltr 继承）"
    );

    // :dir(ltr) → en-p（html dir=ltr 继承）匹配；rtl-p 不匹配。
    let dir_ltr = ids_of(&doc.query_selector_all(root, ":dir(ltr)"));
    assert!(dir_ltr.contains(&"en-p".to_string()), ":dir(ltr) 应匹配 LTR 元素");
    assert!(
        !dir_ltr.contains(&"rtl-p".to_string()),
        ":dir(ltr) 不应匹配 dir=rtl 元素"
    );
}

#[test]
fn test_query_selector_nth_child_of_s_r3282() {
    // R3282：DOM `:nth-child(an+b of S)` / `:nth-last-child(an+b of S)`——Selectors L4 §16。
    // 此前 DOM `parse_nth` 忽略 `of` 子句 → `querySelectorAll(":nth-child(even of .item)")` 返空。
    // 语义：仅计匹配 S 的元素兄弟中的位置满足 an+b（与 style-system matcher 同源语义）。
    // 父 ul 含 5 个 li，仅 .item 标记的参与计数：c1(.item)=序1, c3(.item)=序2, c5(.item)=序3。
    // 非 .item 的 c2/c4 在 of-S 计数中不存在。
    let doc = parse_html(
        "<html><body>\
         <ul id='ul1'>\
           <li id='c1' class='item'>1</li>\
           <li id='c2'>2</li>\
           <li id='c3' class='item'>3</li>\
           <li id='c4'>4</li>\
           <li id='c5' class='item'>5</li>\
         </ul>\
         </body></html>",
    );
    let root = doc.root();
    let ids_of =
        |sels: &[NodeId]| -> Vec<String> { sels.iter().filter_map(|id| doc.get_attribute(*id, "id")).collect() };

    // :nth-child(odd of .item) → .item 序 1(c1)/3(c5) 奇 → c1/c5；c3 序 2 偶不匹配。
    let odd_of = ids_of(&doc.query_selector_all(root, "li:nth-child(odd of .item)"));
    assert!(
        odd_of.contains(&"c1".to_string()),
        ":nth-child(odd of .item) 应匹配 c1（.item 序 1）"
    );
    assert!(
        odd_of.contains(&"c5".to_string()),
        ":nth-child(odd of .item) 应匹配 c5（.item 序 3）"
    );
    assert!(
        !odd_of.contains(&"c3".to_string()),
        ":nth-child(odd of .item) 不应匹配 c3（.item 序 2 偶）"
    );
    assert!(!odd_of.contains(&"c2".to_string()), "非 .item 不应匹配 of .item");
    assert!(!odd_of.contains(&"c4".to_string()), "非 .item 不应匹配 of .item");

    // :nth-child(even of .item) → .item 序 2(c3) 偶 → 仅 c3。
    let even_of = ids_of(&doc.query_selector_all(root, "li:nth-child(even of .item)"));
    assert_eq!(
        even_of,
        vec!["c3".to_string()],
        ":nth-child(even of .item) 应仅匹配 c3（.item 序 2）"
    );

    // :nth-child(1 of .item) → .item 序首个 = c1。
    let first_of = doc.query_selector(root, "li:nth-child(1 of .item)");
    assert_eq!(
        first_of.and_then(|id| doc.get_attribute(id, "id")),
        Some("c1".to_string()),
        ":nth-child(1 of .item) 应为 c1"
    );

    // :nth-last-child(1 of .item) → .item 序末个 = c5。
    let last_of = doc.query_selector(root, "li:nth-last-child(1 of .item)");
    assert_eq!(
        last_of.and_then(|id| doc.get_attribute(id, "id")),
        Some("c5".to_string()),
        ":nth-last-child(1 of .item) 应为 c5"
    );

    // :nth-last-child(odd of .item) → 倒序 .item 序：c5=1,c3=2,c1=3 → 奇序 c5/c1。
    let last_odd_of = ids_of(&doc.query_selector_all(root, "li:nth-last-child(odd of .item)"));
    assert!(
        last_odd_of.contains(&"c1".to_string()),
        ":nth-last-child(odd of .item) 应匹配 c1（倒序序 3）"
    );
    assert!(
        last_odd_of.contains(&"c5".to_string()),
        ":nth-last-child(odd of .item) 应匹配 c5（倒序序 1）"
    );
    assert!(
        !last_odd_of.contains(&"c3".to_string()),
        ":nth-last-child(odd of .item) 不应匹配 c3（倒序序 2 偶）"
    );

    // 无 `of` 的纯 :nth-child(2) 仍正常（c2，回归保护）。
    let nth2 = doc.query_selector(root, "li:nth-child(2)");
    assert_eq!(
        nth2.and_then(|id| doc.get_attribute(id, "id")),
        Some("c2".to_string()),
        ":nth-child(2) 回归应匹配 c2"
    );

    // `of` 选择器列表（逗号分隔）：:nth-child(1 of .item, #c4) → 计 .item ∪ #c4 的首个 = c1。
    let first_of_list = doc.query_selector(root, "li:nth-child(1 of .item, #c4)");
    assert_eq!(
        first_of_list.and_then(|id| doc.get_attribute(id, "id")),
        Some("c1".to_string()),
        ":nth-child(1 of .item, #c4) 应为 c1（c1 是 .item∪#c4 序首）"
    );

    // `of` 后无选择器（非法）→ 不匹配（返空），不 panic。
    let malformed = doc.query_selector_all(root, "li:nth-child(2 of )");
    assert!(malformed.is_empty(), "非法 `of` 空列表应返空");
}

#[test]
fn test_query_selector_attribute_operators() {
    let doc = parse_html(
        "<html><body>\
         <a href='https://a.example.com/' id='a-https'>A</a>\
         <a href='http://b.example.com/x.pdf' id='b-pdf'>B</a>\
         <a href='/local/page' id='c-local'>C</a>\
         <div class='nav-item active' id='d-active'>D</div>\
         <div class='nav-item' id='d-nav'>D2</div>\
         <p lang='en-US' id='e-en-us'>E</p>\
         <p lang='en' id='e-en'>E2</p>\
         <p lang='fr' id='e-fr'>E3</p>\
         </body></html>",
    );
    let root = doc.root();
    let ids_of = |s: &[NodeId]| -> Vec<String> { s.iter().filter_map(|id| doc.get_attribute(*id, "id")).collect() };
    // ^= 前缀：href^="https" → 仅 https 链接（带引号值去引号后匹配）。
    let prefix = ids_of(&doc.query_selector_all(root, "[href^=\"https\"]"));
    assert!(prefix.contains(&"a-https".to_string()), "https 前缀应匹配");
    assert!(
        !prefix.iter().any(|i| i.starts_with('b') || i.starts_with('c')),
        "非 https 前缀不应匹配"
    );
    // $= 后缀：href$=pdf → .pdf 结尾。
    let suffix = ids_of(&doc.query_selector_all(root, "[href$=pdf]"));
    assert!(suffix.contains(&"b-pdf".to_string()));
    assert!(!suffix.contains(&"a-https".to_string()));
    // *= 子串：class*=active → 含 active 的 class。
    let sub = ids_of(&doc.query_selector_all(root, "[class*=active]"));
    assert!(sub.contains(&"d-active".to_string()));
    assert!(!sub.contains(&"d-nav".to_string()));
    // |= 连字符匹配：lang|=en → lang == en 或以 en- 开头（en-US 命中，fr 不命中）。
    let dash = ids_of(&doc.query_selector_all(root, "[lang|=en]"));
    assert!(dash.contains(&"e-en-us".to_string()), "en-US 应匹配 lang|=en");
    assert!(dash.contains(&"e-en".to_string()), "en 应匹配 lang|=en");
    assert!(!dash.contains(&"e-fr".to_string()), "fr 不应匹配 lang|=en");
    // 组合：div.nav-item[class*=active] → 仅 d-active。
    let combo = ids_of(&doc.query_selector_all(root, "div.nav-item[class*=active]"));
    assert_eq!(combo, vec!["d-active".to_string()]);
    // 仅存在性回归：[href] 匹配所有带 href 的 a。
    assert_eq!(doc.query_selector_all(root, "a[href]").len(), 3);
}

#[test]
fn test_query_selector_not_found() {
    let doc = parse_html("<html><body></body></html>");
    let root = doc.root();
    assert!(doc.query_selector(root, "#nonexistent").is_none());
    assert!(doc.query_selector_all(root, ".nonexistent").is_empty());
}

// ═══════════════════════════════════════════════════════════════════════
// 8. 序列化测试
// ═══════════════════════════════════════════════════════════════════════

#[test]
fn test_inner_html() {
    let mut doc = Document::new();
    let elem = doc.create_element("div");
    let text = doc.create_text_node("Hello");
    doc.append_child(elem, text).unwrap();

    let html = doc.inner_html(elem);
    assert_eq!(html, "Hello");
}

#[test]
fn test_outer_html_element() {
    let mut doc = Document::new();
    let elem = doc.create_element("div");
    let text = doc.create_text_node("Hello");
    doc.append_child(elem, text).unwrap();

    let html = doc.outer_html(elem);
    assert_eq!(html, "<div>Hello</div>");
}

#[test]
fn test_serialize_with_attributes() {
    let mut doc = Document::new();
    let elem = doc.create_element("div");
    doc.set_attribute(elem, "class", "test");
    doc.set_attribute(elem, "id", "main");

    let html = doc.outer_html(elem);
    // 属性顺序可能不同
    assert!(html.contains("class=\"test\""));
    assert!(html.contains("id=\"main\""));
    assert!(html.starts_with("<div"));
    assert!(html.ends_with("</div>"));
}

#[test]
fn test_serialize_comment() {
    let mut doc = Document::new();
    let comment = doc.create_comment("a comment");

    let html = doc.outer_html(comment);
    assert_eq!(html, "<!--a comment-->");
}

#[test]
fn test_serialize_void_elements() {
    let mut doc = Document::new();
    let br = doc.create_element("br");
    let hr = doc.create_element("hr");
    let img = doc.create_element("img");

    assert!(doc.outer_html(br).contains("<br>"));
    assert!(!doc.outer_html(br).contains("</br>"));
    assert!(doc.outer_html(hr).contains("<hr>"));
    assert!(doc.outer_html(img).contains("<img>"));
}

#[test]
fn test_serialize_html_escaping() {
    let mut doc = Document::new();
    let elem = doc.create_element("div");
    doc.set_attribute(elem, "title", "a & b < c > d");
    let text = doc.create_text_node("x < y & z");
    doc.append_child(elem, text).unwrap();

    let html = doc.outer_html(elem);
    assert!(html.contains("&amp;"));
    assert!(html.contains("&lt;"));
}

#[test]
fn test_serialize_document_type() {
    let mut doc = Document::new();
    let doctype = doc.create_document_type("html", None, None);
    let html = doc.outer_html(doctype);
    assert!(html.contains("<!DOCTYPE html>"));
}

// ═══════════════════════════════════════════════════════════════════════
// 9. MutationObserver 测试
// ═══════════════════════════════════════════════════════════════════════

#[test]
fn test_mutation_record_on_append() {
    let mut doc = Document::new();
    let root = doc.root();
    let child = doc.create_element("div");

    doc.append_child(root, child).unwrap();

    let records = doc.take_mutation_records();
    assert_eq!(records.len(), 1);
    assert_eq!(records[0].mutation_type, MutationType::ChildList);
    assert_eq!(records[0].target, root);
    assert_eq!(records[0].added_nodes, vec![child]);
}

#[test]
fn test_mutation_record_on_remove() {
    let mut doc = Document::new();
    let root = doc.root();
    let child = doc.create_element("div");
    doc.append_child(root, child).unwrap();
    doc.take_mutation_records(); // 清空

    doc.remove_child(root, child).unwrap();

    let records = doc.take_mutation_records();
    assert_eq!(records.len(), 1);
    assert_eq!(records[0].removed_nodes, vec![child]);
}

#[test]
fn test_mutation_record_on_attribute_change() {
    let mut doc = Document::new();
    let elem = doc.create_element("div");

    doc.set_attribute(elem, "class", "old");
    let records = doc.take_mutation_records();
    assert_eq!(records.len(), 1);
    assert_eq!(records[0].mutation_type, MutationType::Attributes);
    assert_eq!(records[0].attribute_name, Some("class".to_string()));
    assert_eq!(records[0].old_value, None);

    doc.set_attribute(elem, "class", "new");
    let records = doc.take_mutation_records();
    assert_eq!(records[0].old_value, Some("old".to_string()));
}

#[test]
fn test_mutation_observer_callback() {
    use std::cell::RefCell;
    use std::rc::Rc;

    let received = Rc::new(RefCell::new(Vec::new()));
    let received_clone = received.clone();

    let observer = MutationObserver::new(Box::new(move |records: &[MutationRecord]| {
        for r in records {
            received_clone.borrow_mut().push(r.mutation_type.clone());
        }
    }));

    let mut doc = Document::new();
    doc.add_observer(observer);

    let root = doc.root();
    let child = doc.create_element("div");
    doc.append_child(root, child).unwrap();

    doc.process_mutations();

    assert_eq!(*received.borrow(), vec![MutationType::ChildList]);
}

#[test]
fn test_take_mutation_records_clears() {
    let mut doc = Document::new();
    let root = doc.root();
    let child = doc.create_element("div");
    doc.append_child(root, child).unwrap();

    let records = doc.take_mutation_records();
    assert!(!records.is_empty());

    let records2 = doc.take_mutation_records();
    assert!(records2.is_empty());
}

// ═══════════════════════════════════════════════════════════════════════
// 10. 边界条件测试
// ═══════════════════════════════════════════════════════════════════════

#[test]
fn test_deep_nesting() {
    let mut doc = Document::new();
    let root = doc.root();
    let mut current = root;

    // 创建 100 层嵌套
    for i in 0..100 {
        let child = doc.create_element("div");
        doc.set_attribute(child, "data-depth", &i.to_string());
        doc.append_child(current, child).unwrap();
        current = child;
    }

    // 验证最深层的文本内容
    assert_eq!(doc.get_attribute(current, "data-depth"), Some("99".to_string()));
    assert_eq!(doc.node_count(), 101); // 1 document + 100 divs
}

#[test]
fn test_large_number_of_siblings() {
    let mut doc = Document::new();
    let root = doc.root();
    let parent = doc.create_element("div");
    doc.append_child(root, parent).unwrap();

    for i in 0..1000 {
        let child = doc.create_text_node(&i.to_string());
        doc.append_child(parent, child).unwrap();
    }

    assert_eq!(doc.child_nodes(parent).len(), 1000);
}

#[test]
fn test_remove_all_children() {
    let mut doc = Document::new();
    let root = doc.root();
    let parent = doc.create_element("div");
    doc.append_child(root, parent).unwrap();

    let c1 = doc.create_element("span");
    let c2 = doc.create_element("p");
    let c3 = doc.create_element("a");
    doc.append_child(parent, c1).unwrap();
    doc.append_child(parent, c2).unwrap();
    doc.append_child(parent, c3).unwrap();

    doc.remove_child(parent, c1).unwrap();
    doc.remove_child(parent, c2).unwrap();
    doc.remove_child(parent, c3).unwrap();

    assert!(!doc.has_child_nodes(parent));
}

#[test]
fn test_nonexistent_node_operations() {
    let mut doc = Document::new();
    let _root = doc.root();

    // 创建然后移除一个节点模拟不存在的 ID
    let ghost = doc.create_element("div");
    // 不 append 到任何地方

    // parent_node 对未附加节点返回 None
    assert_eq!(doc.parent_node(ghost), None);
    assert_eq!(doc.first_child(ghost), None);
    // text_content on an unattached element returns Some("") (empty concat of children)
    assert_eq!(doc.text_content(ghost), Some("".to_string()));
}

#[test]
fn test_node_not_found_error() {
    let mut doc = Document::new();
    let root = doc.root();
    let elem = doc.create_element("div");

    // 试图将文档根节点作为子节点 — 应该失败
    let result = doc.append_child(elem, root);
    assert!(matches!(result, Err(DomError::CannotInsertDocumentRoot)));
}

#[test]
fn test_multiple_id_attribute() {
    let doc = parse_html("<html><body><div id=\"first\">a</div><div id=\"second\">b</div></body></html>");
    assert!(doc.get_element_by_id("first").is_some());
    assert!(doc.get_element_by_id("second").is_some());
    assert!(doc.get_element_by_id("third").is_none());
}

// ═══════════════════════════════════════════════════════════════════════
// 11. 选择器解析测试（query.rs 中的测试已包含基础测试，这里补充集成测试）
// ═══════════════════════════════════════════════════════════════════════

#[test]
fn test_query_selector_combined() {
    let doc = parse_html("<html><body><div id=\"main\" class=\"container active\"><p>text</p></div></body></html>");
    let root = doc.root();

    // 组合选择器
    let result = doc.query_selector(root, "div#main.container");
    assert!(result.is_some());

    let result = doc.query_selector(root, "div.container");
    assert!(result.is_some());
}

#[test]
fn test_query_selector_attribute_includes() {
    let mut doc = Document::new();
    let root = doc.root();
    let elem = doc.create_element("div");
    doc.set_attribute(elem, "class", "foo bar baz");
    doc.append_child(root, elem).unwrap();

    let result = doc.query_selector(root, "[class~=bar]");
    assert!(result.is_some());
    assert_eq!(result.unwrap(), elem);
}

// ═══════════════════════════════════════════════════════════════════════
// 12. 序列化补充测试（扩展已有序列化测试覆盖面）
// ═══════════════════════════════════════════════════════════════════════

/// 测试 inner_html vs outer_html 区别。
#[test]
fn test_inner_vs_outer_html_distinct() {
    let mut doc = Document::new();
    let root = doc.root();
    let div = doc.create_element("div");
    doc.append_child(root, div).unwrap();
    let text = doc.create_text_node("hello");
    doc.append_child(div, text).unwrap();

    let outer = doc.outer_html(div);
    let inner = doc.inner_html(div);
    assert!(outer.starts_with("<div>"), "outer should include the element tag");
    assert!(outer.ends_with("</div>"));
    assert_eq!(inner, "hello", "inner should only have children");
}

/// 测试嵌套树序列化。
#[test]
fn test_serialize_nested_tree() {
    let mut doc = Document::new();
    let root = doc.root();
    let outer = doc.create_element("section");
    doc.append_child(root, outer).unwrap();
    let inner = doc.create_element("p");
    doc.append_child(outer, inner).unwrap();
    let text = doc.create_text_node("content");
    doc.append_child(inner, text).unwrap();

    let html = doc.outer_html(outer);
    assert!(html.contains("<section>"));
    assert!(html.contains("<p>content</p>"));
    assert!(html.contains("</section>"));
}

/// 测试属性值中的特殊字符转义。
#[test]
fn test_serialize_attribute_escaping() {
    let mut doc = Document::new();
    let root = doc.root();
    let div = doc.create_element("div");
    doc.set_attribute(div, "title", "say \"hello\" & goodbye");
    doc.append_child(root, div).unwrap();

    let html = doc.outer_html(div);
    assert!(html.contains("&quot;"), "should escape quotes in attributes");
    assert!(html.contains("&amp;"), "should escape & in attributes");
}

/// 测试序列化未被添加到树的孤立节点。
#[test]
fn test_serialize_orphan_node() {
    let mut doc = Document::new();
    let orphan = doc.create_element("div");
    let html = doc.outer_html(orphan);
    assert!(html.contains("<div"), "orphan node should still serialize, got: {html}");
}

// ═══════════════════════════════════════════════════════════════════════
// 13. 属性操作测试
// ═══════════════════════════════════════════════════════════════════════

/// 测试 set_attribute 覆盖已有属性。
#[test]
fn test_set_attribute_overwrite() {
    let mut doc = Document::new();
    let elem = doc.create_element("div");
    doc.set_attribute(elem, "class", "old");
    assert_eq!(doc.get_attribute(elem, "class"), Some("old".to_string()));
    doc.set_attribute(elem, "class", "new");
    assert_eq!(doc.get_attribute(elem, "class"), Some("new".to_string()));
}

/// 测试 remove_attribute 删除后属性为 None。
#[test]
fn test_remove_attribute_clears() {
    let mut doc = Document::new();
    let elem = doc.create_element("div");
    doc.set_attribute(elem, "id", "test");
    assert!(doc.has_attribute(elem, "id"));
    doc.remove_attribute(elem, "id");
    assert_eq!(doc.get_attribute(elem, "id"), None);
    assert!(!doc.has_attribute(elem, "id"));
}

/// 测试 remove_attribute 不存在的属性不 panic。
#[test]
fn test_remove_nonexistent_attribute() {
    let mut doc = Document::new();
    let elem = doc.create_element("div");
    // 删除不存在的属性应正常完成
    doc.remove_attribute(elem, "noexist");
}

/// 测试 has_attribute。
#[test]
fn test_has_attribute() {
    let mut doc = Document::new();
    let elem = doc.create_element("div");
    assert!(!doc.has_attribute(elem, "class"));
    doc.set_attribute(elem, "class", "active");
    assert!(doc.has_attribute(elem, "class"));
}

// ═══════════════════════════════════════════════════════════════════════
// 14. MutationObserver 测试
// ═══════════════════════════════════════════════════════════════════════

/// 测试 MutationObserver 手动 notify 回调被调用。
#[test]
fn test_mutation_observer_manual_notify() {
    let mut doc = Document::new();
    let elem = doc.create_element("div");
    let called = Arc::new(Mutex::new(false));
    let called_clone = called.clone();
    let observer = MutationObserver::new(Box::new(move |_records| {
        *called_clone.lock().unwrap() = true;
    }));

    let record = MutationRecord {
        mutation_type: MutationType::Attributes,
        target: elem,
        added_nodes: vec![],
        removed_nodes: vec![],
        previous_sibling: None,
        attribute_name: Some("class".to_string()),
        old_value: None,
    };
    observer.notify(&[record]);
    assert!(*called.lock().unwrap(), "callback should have been called");
}

/// 测试 MutationObserver 多次手动调用。
#[test]
fn test_mutation_observer_repeated_notify() {
    let mut doc = Document::new();
    let elem = doc.create_element("div");
    let child = doc.create_element("span");
    let count = Arc::new(Mutex::new(0usize));
    let count_clone = count.clone();
    let observer = MutationObserver::new(Box::new(move |records| {
        *count_clone.lock().unwrap() += records.len();
    }));

    let record = MutationRecord {
        mutation_type: MutationType::ChildList,
        target: elem,
        added_nodes: vec![child],
        removed_nodes: vec![],
        previous_sibling: None,
        attribute_name: None,
        old_value: None,
    };

    observer.notify(std::slice::from_ref(&record));
    observer.notify(&[record.clone(), record.clone()]);
    assert_eq!(*count.lock().unwrap(), 3, "should have received 3 total records");
}

/// 测试 CharacterData mutation type 记录。
#[test]
fn test_mutation_character_data_record() {
    let mut doc = Document::new();
    let elem = doc.create_element("div");
    let received_type = Arc::new(Mutex::new(None));
    let received_clone = received_type.clone();
    let observer = MutationObserver::new(Box::new(move |records| {
        *received_clone.lock().unwrap() = Some(records[0].mutation_type.clone());
    }));

    let record = MutationRecord {
        mutation_type: MutationType::CharacterData,
        target: elem,
        added_nodes: vec![],
        removed_nodes: vec![],
        previous_sibling: None,
        attribute_name: None,
        old_value: Some("old text".to_string()),
    };
    observer.notify(&[record]);
    assert_eq!(*received_type.lock().unwrap(), Some(MutationType::CharacterData));
}

// ═══════════════════════════════════════════════════════════════════════
// 15. DocumentFragment、克隆、树操作补充测试
// ═══════════════════════════════════════════════════════════════════════

#[test]
fn test_document_fragment_append_children() {
    let mut doc = Document::new();
    let frag = doc.create_document_fragment();
    let c1 = doc.create_element("div");
    let c2 = doc.create_element("span");
    let c3 = doc.create_element("p");

    doc.append_child(frag, c1).unwrap();
    doc.append_child(frag, c2).unwrap();
    doc.append_child(frag, c3).unwrap();

    assert_eq!(doc.child_nodes(frag), vec![c1, c2, c3]);
    assert_eq!(doc.parent_node(c1), Some(frag));
    assert_eq!(doc.parent_node(c2), Some(frag));
    assert_eq!(doc.parent_node(c3), Some(frag));
}

#[test]
fn test_document_fragment_insert_into_document() {
    let mut doc = Document::new();
    let root = doc.root();
    let container = doc.create_element("div");
    doc.append_child(root, container).unwrap();

    let frag = doc.create_document_fragment();
    let c1 = doc.create_text_node("a");
    let c2 = doc.create_text_node("b");
    doc.append_child(frag, c1).unwrap();
    doc.append_child(frag, c2).unwrap();

    // 当前实现直接将 fragment 节点作为子节点追加
    doc.append_child(container, frag).unwrap();

    assert_eq!(doc.child_nodes(container), vec![frag]);
    // fragment 仍然是 c1、c2 的父节点
    assert_eq!(doc.parent_node(c1), Some(frag));
    assert_eq!(doc.parent_node(c2), Some(frag));
    // 通过 fragment 可以访问到其子节点
    assert_eq!(doc.child_nodes(frag), vec![c1, c2]);
}

#[test]
fn test_clone_text_node() {
    let mut doc = Document::new();
    let text = doc.create_text_node("Hello");
    let cloned = doc.clone_node(text, true);

    assert_ne!(cloned, text);
    assert_eq!(doc.text_content(cloned), Some("Hello".to_string()));
}

#[test]
fn test_clone_comment_node() {
    let mut doc = Document::new();
    let comment = doc.create_comment("a comment");
    let cloned = doc.clone_node(comment, true);

    assert_ne!(cloned, comment);
    if let Some(NodeKind::Comment(data)) = doc.get(cloned).map(|n| n.kind.clone()) {
        assert_eq!(data.content, "a comment");
    }
}

#[test]
fn test_clone_deep_nested() {
    let mut doc = Document::new();
    let root = doc.root();

    // 创建 3 层嵌套：div > span > p
    let div = doc.create_element("div");
    let span = doc.create_element("span");
    let p = doc.create_element("p");
    let text = doc.create_text_node("deep");
    doc.append_child(root, div).unwrap();
    doc.append_child(div, span).unwrap();
    doc.append_child(span, p).unwrap();
    doc.append_child(p, text).unwrap();

    let cloned_div = doc.clone_node(div, true);

    assert_ne!(cloned_div, div);
    assert!(doc.has_child_nodes(cloned_div));
    let cloned_span = doc.first_child(cloned_div).unwrap();
    assert_ne!(cloned_span, span);
    let cloned_p = doc.first_child(cloned_span).unwrap();
    assert_ne!(cloned_p, p);
    assert_eq!(doc.text_content(cloned_div), Some("deep".to_string()));
}

#[test]
fn test_replace_child_middle() {
    let mut doc = Document::new();
    let root = doc.root();
    let c1 = doc.create_element("div");
    let c2 = doc.create_element("span");
    let c3 = doc.create_element("p");
    let new_node = doc.create_element("a");

    doc.append_child(root, c1).unwrap();
    doc.append_child(root, c2).unwrap();
    doc.append_child(root, c3).unwrap();

    let replaced = doc.replace_child(root, new_node, c2).unwrap();
    assert_eq!(replaced, c2);
    assert_eq!(doc.child_nodes(root), vec![c1, new_node, c3]);
    assert_eq!(doc.parent_node(c2), None);
    assert_eq!(doc.parent_node(new_node), Some(root));
}

#[test]
fn test_replace_child_reparenting() {
    let mut doc = Document::new();
    let root = doc.root();
    let parent1 = doc.create_element("div");
    let parent2 = doc.create_element("span");
    let c1 = doc.create_element("p");
    let c2 = doc.create_element("a");
    let child = doc.create_element("em");

    doc.append_child(root, parent1).unwrap();
    doc.append_child(root, parent2).unwrap();
    doc.append_child(parent1, c1).unwrap();
    doc.append_child(parent1, child).unwrap();
    doc.append_child(parent2, c2).unwrap();

    // 将 parent2 的 c2 替换为 parent1 的 child（跨父节点移动）
    let replaced = doc.replace_child(parent2, child, c2).unwrap();
    assert_eq!(replaced, c2);

    // child 现在属于 parent2
    assert_eq!(doc.parent_node(child), Some(parent2));
    assert_eq!(doc.child_nodes(parent2), vec![child]);
    // parent1 不再包含 child
    assert_eq!(doc.child_nodes(parent1), vec![c1]);
    assert_eq!(doc.parent_node(c2), None);
}

#[test]
fn test_remove_child_nonexistent() {
    let mut doc = Document::new();
    let elem = doc.create_element("div");
    let orphan = doc.create_element("span");
    // orphan 从未被 append 到 elem

    let result = doc.remove_child(elem, orphan);
    assert!(matches!(result, Err(DomError::NotAChild { .. })));
}

#[test]
fn test_insert_before_middle() {
    let mut doc = Document::new();
    let root = doc.root();
    let c1 = doc.create_element("div");
    let c2 = doc.create_element("span");
    let c3 = doc.create_element("p");
    let new_node = doc.create_element("a");

    doc.append_child(root, c1).unwrap();
    doc.append_child(root, c2).unwrap();
    doc.append_child(root, c3).unwrap();

    // 在 c2（第2个子节点）之前插入 new_node
    doc.insert_before(root, new_node, c2).unwrap();

    assert_eq!(doc.child_nodes(root), vec![c1, new_node, c2, c3]);
}

#[test]
fn test_element_has_attribute() {
    let mut doc = Document::new();
    let elem = doc.create_element("div");

    assert!(!doc.has_attribute(elem, "class"));

    doc.set_attribute(elem, "class", "active");
    assert!(doc.has_attribute(elem, "class"));

    // 不存在的属性
    assert!(!doc.has_attribute(elem, "data-missing"));
}

#[test]
fn test_query_selector_nested() {
    // 创建嵌套结构 div > span > p
    let mut doc = Document::new();
    let root = doc.root();
    let div = doc.create_element("div");
    let span = doc.create_element("span");
    let p = doc.create_element("p");
    doc.append_child(root, div).unwrap();
    doc.append_child(div, span).unwrap();
    doc.append_child(span, p).unwrap();

    // query_selector 用简单选择器从根搜索应能找到嵌套的 p
    let found = doc.query_selector(root, "p");
    assert_eq!(found, Some(p));

    // 从 div 搜索也能找到 span 和 p
    assert_eq!(doc.query_selector(div, "span"), Some(span));
    assert_eq!(doc.query_selector(div, "p"), Some(p));

    // 从 span 搜索不应该找到 div
    assert!(doc.query_selector(span, "div").is_none());
}

#[test]
fn test_query_selector_all_multiple() {
    let doc = parse_html("<html><body><div>a</div><div>b</div><div>c</div></body></html>");
    let root = doc.root();
    let results = doc.query_selector_all(root, "div");
    assert_eq!(results.len(), 3);
}

#[test]
fn test_query_selector_target_r3283() {
    // R3283：DOM `:target` 选择器（CSS Selectors L3 §6.6.2：当前文档 URL fragment 指向的唯一元素）。
    // 此前 CSS 解析器识别 `:target` 但 DOM `query.rs` 与 style-system matcher 双双走 `_ => false`
    // → querySelectorAll(":target") 恒空，而同选择器 CSS 侧不匹配——DOM/CSS 不一致。补全为 DOM/CSS
    // 同源（Document::is_target_element 读 url fragment，百分号解码，getElementById 查唯一元素）。
    let mut doc = parse_html(
        "<html><body>\
         <h1 id='top'>Title</h1>\
         <p id='note-1'>first</p>\
         <p id='sec2'>section 2</p>\
         <p>No id here</p>\
         </body></html>",
    );
    let root = doc.root();
    // 自由函数而非闭包——闭包会捕获 `&doc` 延长不可变借用到 set_url（&mut）调用点，致借用冲突。
    let ids_of = |doc: &Document, sels: &[NodeId]| -> Vec<String> {
        sels.iter().filter_map(|id| doc.get_attribute(*id, "id")).collect()
    };

    // 无 URL → 无 fragment → 无 :target。
    let none = doc.query_selector_all(root, ":target");
    assert!(none.is_empty(), "无 URL 时 :target 应无匹配，实际 {none:?}");

    // URL 无 fragment → 无 :target。
    doc.set_url(Some("https://example.com/page".to_string()));
    let none = doc.query_selector_all(root, ":target");
    assert!(none.is_empty(), "URL 无 fragment 时 :target 应无匹配，实际 {none:?}");

    // URL fragment=#top → 仅匹配 id=top 的元素。
    doc.set_url(Some("https://example.com/page#top".to_string()));
    let target = ids_of(&doc, &doc.query_selector_all(root, ":target"));
    assert_eq!(target, vec!["top".to_string()], "#top fragment 应仅命中 id=top");

    // URL fragment=#sec2 → 切换到 id=sec2。
    doc.set_url(Some("https://example.com/page#sec2".to_string()));
    let target = ids_of(&doc, &doc.query_selector_all(root, ":target"));
    assert_eq!(target, vec!["sec2".to_string()], "#sec2 fragment 应仅命中 id=sec2");

    // fragment 指向不存在的 id → 无 :target。
    doc.set_url(Some("https://example.com/page#missing".to_string()));
    let target = ids_of(&doc, &doc.query_selector_all(root, ":target"));
    assert!(target.is_empty(), "不存在的 fragment 应无 :target 匹配");

    // 百分号编码 fragment：#note-1 编码为 #note-%31（%31 = '1'），解码后 = "note-1" 命中。
    doc.set_url(Some("https://example.com/page#note-%31".to_string()));
    let target = ids_of(&doc, &doc.query_selector_all(root, ":target"));
    assert_eq!(
        target,
        vec!["note-1".to_string()],
        "百分号编码 fragment #note-%31 应解码为 note-1 命中"
    );

    // 空 fragment（page#）→ 无 :target。
    doc.set_url(Some("https://example.com/page#".to_string()));
    let target = ids_of(&doc, &doc.query_selector_all(root, ":target"));
    assert!(target.is_empty(), "空 fragment 应无 :target 匹配");

    // 直接调权威方法（DOM/CSS 共享，style-system matcher 同此源）。
    doc.set_url(Some("https://example.com/page#top".to_string()));
    let top = doc.get_element_by_id("top").unwrap();
    assert!(
        doc.is_target_element(top),
        "is_target_element 对 #top 指向的元素应返 true"
    );
    let note1 = doc.get_element_by_id("note-1").unwrap();
    assert!(
        !doc.is_target_element(note1),
        "is_target_element 对非目标元素应返 false"
    );
}

#[test]
fn test_query_selector_validation_pseudo_classes_r3284() {
    // R3284：DOM `:valid`/`:invalid`/`:in-range`/`:out-of-range` 选择器（HTML §4.10.20 约束校验 +
    // CSS Selectors L4）。CSS 解析器识别但 DOM query.rs 与 style-system matcher 双双走 `_ => false`
    // → querySelectorAll(":invalid") 等恒空，DOM/CSS 不一致。补全为静态可判定子集（按内容属性求值）。
    let doc = parse_html(
        "<html><body>\
         <input id='req-empty' required>\
         <input id='req-filled' required value='x'>\
         <input id='opt-empty'>\
         <input id='num-in' type='number' min='1' max='10' value='5'>\
         <input id='num-lo' type='number' min='1' max='10' value='0'>\
         <input id='num-hi' type='number' min='1' max='10' value='11'>\
         <input id='num-norange' type='number' value='5'>\
         <input id='num-empty' type='number' min='1' max='10'>\
         <input id='date-in' type='date' min='2026-01-01' max='2026-12-31' value='2026-06-15'>\
         <input id='date-lo' type='date' min='2026-01-01' max='2026-12-31' value='2025-01-01'>\
         <input id='disabled-req' required disabled>\
         <input id='readonly-req' required readonly>\
         <textarea id='req-textarea-empty' required></textarea>\
         <select id='req-select-missing' required><option value='a'>A</option></select>\
         <select id='req-select-picked' required><option selected>A</option></select>\
         <p id='para'>not a form control</p>\
         </body></html>",
    );
    let root = doc.root();
    let ids_of = |doc: &Document, sels: &[NodeId]| -> Vec<String> {
        sels.iter().filter_map(|id| doc.get_attribute(*id, "id")).collect()
    };

    // :invalid → 候选校验元素 + 约束失败：req-empty（required 空值）、num-lo（越下界）、num-hi（越上界）、
    // date-lo（越下界）、req-textarea-empty（required 空）、req-select-missing（required 无 selected）。
    let invalid = ids_of(&doc, &doc.query_selector_all(root, ":invalid"));
    assert!(
        invalid.contains(&"req-empty".to_string()),
        ":invalid 应含 required 空 input"
    );
    assert!(invalid.contains(&"num-lo".to_string()), ":invalid 应含越下界 number");
    assert!(invalid.contains(&"num-hi".to_string()), ":invalid 应含越上界 number");
    assert!(invalid.contains(&"date-lo".to_string()), ":invalid 应含越下界 date");
    assert!(
        invalid.contains(&"req-textarea-empty".to_string()),
        ":invalid 应含 required 空 textarea"
    );
    assert!(
        invalid.contains(&"req-select-missing".to_string()),
        ":invalid 应含 required 无 selected 的 select"
    );
    assert!(
        !invalid.contains(&"req-filled".to_string()),
        ":invalid 不应含 required 已填值 input"
    );
    assert!(
        !invalid.contains(&"disabled-req".to_string()),
        ":invalid 不应含 disabled 元素（barred from validation）"
    );
    assert!(
        !invalid.contains(&"readonly-req".to_string()),
        ":invalid 不应含 readonly input（barred）"
    );
    assert!(
        !invalid.contains(&"para".to_string()),
        ":invalid 不应含非表单控件 p（既不 valid 也不 invalid）"
    );

    // :valid → 候选校验元素无约束失败：opt-empty（无约束）、num-in（在范围内）、date-in、
    // req-filled、num-norange、req-select-picked。
    let valid = ids_of(&doc, &doc.query_selector_all(root, ":valid"));
    assert!(valid.contains(&"opt-empty".to_string()), ":valid 应含无约束 input");
    assert!(valid.contains(&"num-in".to_string()), ":valid 应含在范围内 number");
    assert!(valid.contains(&"date-in".to_string()), ":valid 应含在范围内 date");
    assert!(valid.contains(&"req-filled".to_string()), ":valid 应含 required 已填值");
    assert!(valid.contains(&"num-norange".to_string()), ":valid 应含无边界 number");
    assert!(
        valid.contains(&"req-select-picked".to_string()),
        ":valid 应含有 selected 的 required select"
    );
    // valid 与 invalid 互斥。
    assert!(!valid.contains(&"req-empty".to_string()), ":valid 不应含 invalid 元素");
    assert!(
        !valid.iter().any(|v| invalid.contains(v)),
        ":valid 与 :invalid 不应重叠：valid={valid:?} invalid={invalid:?}"
    );

    // :in-range → range-applicable input 有 value 落 [min,max]：num-in、date-in。
    let in_range = ids_of(&doc, &doc.query_selector_all(root, ":in-range"));
    assert!(in_range.contains(&"num-in".to_string()), ":in-range 应含区间内 number");
    assert!(in_range.contains(&"date-in".to_string()), ":in-range 应含区间内 date");
    assert!(
        !in_range.contains(&"num-empty".to_string()),
        ":in-range 不应含空 value number"
    );
    assert!(
        !in_range.contains(&"num-norange".to_string()),
        ":in-range 不应含无边界 number"
    );

    // :out-of-range → 越界：num-lo、num-hi、date-lo。
    let out_of_range = ids_of(&doc, &doc.query_selector_all(root, ":out-of-range"));
    assert!(
        out_of_range.contains(&"num-lo".to_string()),
        ":out-of-range 应含越下界 number"
    );
    assert!(
        out_of_range.contains(&"num-hi".to_string()),
        ":out-of-range 应含越上界 number"
    );
    assert!(
        out_of_range.contains(&"date-lo".to_string()),
        ":out-of-range 应含越下界 date"
    );
    assert!(
        !out_of_range.contains(&"num-empty".to_string()),
        ":out-of-range 不应含空 value number"
    );

    // 直接调权威方法（DOM/CSS 共享，style-system matcher 同此源）。
    let num_lo = doc.get_element_by_id("num-lo").unwrap();
    assert!(
        doc.is_invalid_element(num_lo),
        "is_invalid_element 对越下界 number 应 true"
    );
    assert!(
        doc.is_out_of_range_element(num_lo),
        "is_out_of_range_element 对越下界应 true"
    );
    assert!(!doc.is_in_range_element(num_lo), "is_in_range_element 对越界应 false");
    let num_in = doc.get_element_by_id("num-in").unwrap();
    assert!(doc.is_valid_element(num_in), "is_valid_element 对区间内 number 应 true");
    assert!(doc.is_in_range_element(num_in), "is_in_range_element 对区间内应 true");
    let para = doc.get_element_by_id("para").unwrap();
    assert!(
        !doc.is_valid_element(para),
        "is_valid_element 对非表单控件应 false（barred）"
    );
    assert!(
        !doc.is_invalid_element(para),
        "is_invalid_element 对非表单控件应 false（barred）"
    );
}

// k184（wptfyi-html）：`:read-write` 编辑宿主臂（contenteditable/designMode）＋
// `:in-range`/`:out-of-range` 修正面——type=range 隐式 [0,100] ＋ clamp 恒在域、反转范围
//（min>max）落缝判定、候选校验门（disabled/readonly 排除）。语义锚 HTML spec
// selector-read-write / selector-in-range / has-a-reversed-range / range-state。
#[test]
fn test_read_write_editing_host_and_range_reversed_k184() {
    let doc = parse_html(
        "<html><body>\
         <p id='plain'>plain</p>\
         <div id='host' contenteditable='true'><p id='inner'>x</p>\
           <input id='host-ro' readonly value='1'>\
           <input id='host-dis' disabled value='2'>\
           <input id='host-ok' value='3'>\
           <input id='host-btn' type='button' value='b'>\
         </div>\
         <div id='barrier' contenteditable='false'><div id='inside' contenteditable='true'>y</div></div>\
         <custom-el id='ce-host' contenteditable=''>z</custom-el>\
         <input id='rng0' type='range' value='50'>\
         <input id='rng-lo' type='range' min='2' max='7' value='1'>\
         <input id='rng-hi' type='range' min='2' max='7' value='9'>\
         <input id='rng-empty' type='range' min='2' max='7'>\
         <input id='rev-in' type='time' min='21:00' max='03:00' value='22:00'>\
         <input id='rev-max' type='time' min='21:00' max='03:00' value='02:00'>\
         <input id='rev-gap' type='time' min='21:00' max='03:00' value='12:00'>\
         <input id='cand-dis' type='number' min='2' max='7' value='5' disabled>\
         <input id='cand-ro' type='number' min='2' max='7' value='5' readonly>\
         </body></html>",
    );
    let root = doc.root();
    let ids_of = |doc: &Document, sels: &[NodeId]| -> Vec<String> {
        sels.iter().filter_map(|id| doc.get_attribute(*id, "id")).collect()
    };

    // :read-write 编辑宿主臂（静态，designMode off）：
    // host（contenteditable=true）与后代 inner/host-ok 命中；表单臂独占：host-ro（readonly）、
    // host-dis（disabled）仍只读，host-btn（type=button 非 readonly-适用）不因宿主臂翻转。
    let rw = ids_of(&doc, &doc.query_selector_all(root, ":read-write"));
    assert!(rw.contains(&"host".to_string()), "editing host 应匹配 :read-write");
    assert!(
        rw.contains(&"inner".to_string()),
        "编辑宿主后代应匹配 :read-write（editable）"
    );
    assert!(
        rw.contains(&"host-ok".to_string()),
        "宿主内普通文本 input 应匹配（表单臂）"
    );
    assert!(
        !rw.contains(&"host-ro".to_string()),
        "宿主内 readonly input 仍只读（③ 排除 input）"
    );
    assert!(!rw.contains(&"host-dis".to_string()), "宿主内 disabled input 仍只读");
    assert!(
        !rw.contains(&"host-btn".to_string()),
        "宿主内 type=button 不因宿主臂翻转"
    );
    // false 截断继承：barrier（contenteditable=false）不编辑，但其内显式 true 的 inside 自身
    // 为新 editing host 命中；plain 无宿主祖先不命中。
    assert!(!rw.contains(&"barrier".to_string()), "contenteditable=false 应只读");
    assert!(
        rw.contains(&"inside".to_string()),
        "false 屏障内显式 true 自身仍为 editing host"
    );
    assert!(!rw.contains(&"plain".to_string()), "无宿主祖先的普通元素应 :read-only");
    // 空值 = True 状态（empty value default）→ 自定义元素为 editing host。
    assert!(
        rw.contains(&"ce-host".to_string()),
        "contenteditable='' 应为 editing host"
    );

    // :in-range type=range：隐式 [0,100] ＋ clamp——rng0（value=50）在域；rng-lo/rng-hi
    //（value 被 clamp 进 [2,7]）恒在域；rng-empty 无 value 不匹配。
    let ir = ids_of(&doc, &doc.query_selector_all(root, ":in-range"));
    assert!(
        ir.contains(&"rng0".to_string()),
        "type=range 无 min/max 应命中隐式 [0,100]"
    );
    assert!(
        ir.contains(&"rng-lo".to_string()),
        "type=range value 低于 min 应被 clamp 在域"
    );
    assert!(
        ir.contains(&"rng-hi".to_string()),
        "type=range value 高于 max 应被 clamp 在域"
    );
    assert!(!ir.contains(&"rng-empty".to_string()), "type=range 无 value 不匹配");
    // 反转范围（min>max）：合法域 = ≥min 或 ≤max → rev-in（22:00≥21:00）、rev-max（02:00≤03:00）
    // 在域；rev-gap（12:00 落缝）越界。
    assert!(ir.contains(&"rev-in".to_string()), "反转范围 ≥min 侧应在域");
    assert!(ir.contains(&"rev-max".to_string()), "反转范围 ≤max 侧应在域");
    assert!(
        !ir.contains(&"rev-gap".to_string()),
        "反转范围落缝（>max 且 <min）应越界"
    );
    // 候选校验门：disabled/readonly bar → 不匹配（即使 value 在区间内）。
    assert!(
        !ir.contains(&"cand-dis".to_string()),
        "disabled 非 校验候选不应匹配 :in-range"
    );
    assert!(
        !ir.contains(&"cand-ro".to_string()),
        "readonly 非校验候选不应匹配 :in-range"
    );

    // :out-of-range 反转范围落缝；clamp 侧与 disabled/readonly 候选皆不匹配。
    let oor = ids_of(&doc, &doc.query_selector_all(root, ":out-of-range"));
    assert!(oor.contains(&"rev-gap".to_string()), "反转范围落缝应匹配 :out-of-range");
    assert!(!oor.contains(&"rev-in".to_string()), "反转范围 ≥min 侧不应越界");
    assert!(!oor.contains(&"rev-max".to_string()), "反转范围 ≤max 侧不应越界");
    assert!(!oor.contains(&"rng-lo".to_string()), "clamp 后不应越界");
    assert!(
        !oor.contains(&"cand-dis".to_string()),
        "disabled 不应匹配 :out-of-range"
    );
    assert!(!oor.contains(&"cand-ro".to_string()), "readonly 不应匹配 :out-of-range");

    // designMode（mut doc）：置 on → 全树 user-alterable（html 为 editing host）；置 off 复原。
    let mut doc = parse_html("<html><body><p id='p1'>a</p><input id='ro-in' readonly value='x'></body></html>");
    let in_rw = |doc: &Document, id: &str| {
        doc.get_element_by_id(id)
            .is_some_and(|n| doc.is_effectively_read_write(n))
    };
    assert!(!in_rw(&doc, "p1"), "designMode off 时普通元素只读");
    doc.set_design_mode(true);
    assert!(in_rw(&doc, "p1"), "designMode on 整树 user-alterable");
    // ③ 臂排除 input：readonly input 即使 designMode on 仍表单臂独占判定（只读）。
    assert!(
        !in_rw(&doc, "ro-in"),
        "designMode on 不翻转 readonly input（③ 排除 input）"
    );
    doc.set_design_mode(false);
    assert!(!in_rw(&doc, "p1"), "designMode off 复原");
    assert!(!in_rw(&doc, "ro-in"), "designMode off 后 readonly input 复为只读");
}

// 刀185（wptfyi-html）：`:dir()` 静态权威面 spec 化（HTML §3.2.6.4 the-directionality
// 算法）。钉 WPT dir.html 全期望集的宿主侧核心断言：Undefined 态 bdi → contents、
// input type=tel → 恒 LTR（不继承父）、invalid 值 → Undefined 态（父继承）、Auto 态
// 表单关联元素 value 面（input=value 属性 / textarea=子文本）、generic contents 扫描
// 跳过规则（bdi/script/style/textarea/dir 态非 Undefined 子树剪枝）。
#[test]
fn test_dir_directionality_algorithm_k185() {
    let doc = parse_html(
        "<html><body>\
         <bdo dir='rtl' id='bdo1'>WERBEH</bdo>\
         <bdo dir='ltr' id='bdo2'>HEBREW</bdo>\
         <bdi id='bdi1'>HEBREW</bdi>\
         <bdi dir='rtl' id='bdi2'>WERBEH</bdi>\
         <bdi id='bdi4'>\u{0625}\u{064A}\u{0627}\u{0646}</bdi>\
         <span dir='rtl' id='span7'>\
           <input type='tel' id='input-tel1'>\
           <input type='tel' id='input-tel2' dir='invalid'>\
           <input type='tel' id='input-tel3' dir='rtl'>\
         </span>\
         <bdo dir='auto' id='bdo3'>HEBREW</bdo>\
         <bdo dir='auto' id='bdo4'>\u{0625}\u{064A}\u{0627}\u{0646}</bdo>\
         <bdo dir='ltr' id='bdo5'>\u{05E2}\u{05D1}\u{05E8}\u{05D9}\u{05EA}</bdo>\
         <textarea dir='auto' id='ta1'>\u{0625}\u{064A}\u{0627}\u{0646}</textarea>\
         <textarea dir='auto' id='ta2'>HEBREW\u{0625}\u{064A}\u{0627}\u{0646}</textarea>\
         <pre dir='auto' id='pre1'>\u{0625}\u{064A}\u{0627}\u{0646}</pre>\
         <input id='in-auto-rtl' dir='auto' value='\u{05D0}'>\
         <input id='in-auto-ltr' dir='auto' value='HEBREW'>\
         <input type='checkbox' id='in-chk' dir='auto' value='\u{05D0}'>\
         <div id='rtl-wrap' dir='rtl'><div id='plain-in-rtl'></div></div>\
         <div dir='auto' id='skip-rtl-child'><span dir='rtl' id='skip-span'>\u{05D0}</span>latin</div>\
         <div dir='auto' id='skip-bdi-child'><bdi id='skip-bdi'>\u{05D0}</bdi>latin</div>\
         <div dir='auto' id='skip-ta-child'><textarea id='skip-ta'>\u{05D0}</textarea>latin</div>\
         <div dir='auto' id='noskip-deep'>123<span id='mid'>\u{05D0}</span></div>\
         <div dir='auto' id='empty-auto'></div>\
         </body></html>",
    );
    let is_rtl = |doc: &Document, id: &str| doc.get_element_by_id(id).is_some_and(|n| doc.matches_dir(n, "rtl"));
    let is_ltr = |doc: &Document, id: &str| doc.get_element_by_id(id).is_some_and(|n| doc.matches_dir(n, "ltr"));

    // RTL 期望集（dir.html rtlElements 静态核心——span7 容器自身 dir=rtl）。
    for id in ["bdo1", "bdi2", "bdi4", "span7", "bdo4", "ta1", "pre1", "in-auto-rtl"] {
        assert!(is_rtl(&doc, id), "{id} 应匹配 :dir(rtl)");
        assert!(!is_ltr(&doc, id), "{id} 不应匹配 :dir(ltr)");
    }
    // LTR 期望集核心（dir.html ltrElements 静态核心——逐案显式断言）。
    assert!(is_ltr(&doc, "bdo2") && !is_rtl(&doc, "bdo2"), "dir=ltr 直取");
    assert!(is_ltr(&doc, "bdi1"), "bdi 缺省 → contents（拉丁 → ltr）");
    assert!(is_ltr(&doc, "bdo3"), "auto generic contents（拉丁 → ltr）");
    assert!(
        is_ltr(&doc, "bdo5"),
        "dir=ltr 显式态压过希伯来内容（RTL 态仅 Undefined 分路外）"
    );
    assert!(is_ltr(&doc, "ta2"), "textarea auto value 面混排首强 L → ltr");

    // input type=tel Undefined 态恒 LTR：input-tel1（缺省 dir）与 input-tel2（invalid 值
    // → Undefined 态）皆不继承 dir=rtl 父；input-tel3 显式 dir=rtl → RTL 态直取。
    assert!(is_ltr(&doc, "input-tel1"), "type=tel 缺省 dir 恒 ltr（不继承父）");
    assert!(is_ltr(&doc, "input-tel2"), "type=tel invalid dir → Undefined 态 → ltr");
    assert!(is_rtl(&doc, "input-tel3"), "type=tel 显式 dir=rtl → rtl");

    // Auto 态 value 面：input 文本族 value 属性首强字符；checkbox（非 form-associated）
    // 落 contents 扫描（无子文本 → ltr）；textarea 子文本 raw value 层。
    assert!(is_rtl(&doc, "in-auto-rtl"), "input auto value 希伯来 → rtl");
    assert!(is_ltr(&doc, "in-auto-ltr"), "input auto value 拉丁 → ltr");
    assert!(
        is_ltr(&doc, "in-chk"),
        "type=checkbox 非 auto-directionality form-associated → contents（空 → ltr）"
    );

    // Undefined 态 generic 父方向性继承（dir=rtl 祖先链两级）。
    assert!(is_rtl(&doc, "plain-in-rtl"), "缺省 div 继承 rtl 父方向性");

    // contents 扫描跳过规则：dir 态非 Undefined（含 rtl）后代子树、bdi 子树、textarea
    // 子树整支剪枝——后续 latin 文本定 ltr；未跳过的嵌套元素子树参与（mid 内希伯来）。
    assert!(is_ltr(&doc, "skip-rtl-child"), "dir=rtl 后代子树应被 contents 扫描跳过");
    assert!(is_ltr(&doc, "skip-bdi-child"), "bdi 后代子树应被 contents 扫描跳过");
    assert!(is_ltr(&doc, "skip-ta-child"), "textarea 后代子树应被 contents 扫描跳过");
    assert!(
        is_rtl(&doc, "noskip-deep"),
        "普通后代元素子树文本参与扫描（希伯来 → rtl）"
    );
    assert!(is_ltr(&doc, "empty-auto"), "auto 空内容 → null → ltr");
}

// R3285：DOM querySelector 兄弟组合器（`+` 相邻兄弟 / `~` 通用兄弟，CSS Selectors L3 §14.3/§14.4）。
// CSS 解析器 + style-system matcher 支持全部四种组合器（Descendant/Child/NextSibling/SubsequentSibling），
// 但 DOM query.rs SelectorChain 旧仅支持 Descendant/Child——`querySelectorAll("h1 + p")` / `"h1 ~ p"`
// 在 DOM 路径静默失败，而同选择器在 CSS 生效，DOM/CSS 不一致（延续 R3277-R3284 一致化系列）。
#[test]
fn test_query_sibling_combinators_r3285() {
    let doc = parse_html(
        "<html><body>\
         <div id='wrap'>\
         <h1 id='title'>Title</h1>\
         <p id='first-para'>First</p>\
         <p id='second-para'>Second</p>\
         <span id='span1'>S1</span>\
         <p id='third-para'>Third</p>\
         </div>\
         </body></html>",
    );
    let root = doc.root();
    let ids_of = |doc: &Document, sels: &[NodeId]| -> Vec<String> {
        sels.iter().filter_map(|id| doc.get_attribute(*id, "id")).collect()
    };

    // `h1 + p`——紧邻 h1 的**下一个元素**兄弟 p → 仅 first-para。
    let next = ids_of(&doc, &doc.query_selector_all(root, "h1 + p"));
    assert!(
        next == vec!["first-para".to_string()],
        "h1 + p 应仅匹配紧邻的 first-para，实际：{next:?}"
    );

    // `h1 + p`——若紧邻兄弟非 p 则不匹配（second-para 紧邻 first-para，不紧邻 h1）。
    assert!(
        !next.contains(&"second-para".to_string()),
        "h1 + p 不应匹配非紧邻的 second-para"
    );

    // `p + p`——两两相邻的 p 对：first-para（紧邻 h1，非 p→ 不计入「作为 p+p 的右操作数」？
    // 实际：first-para 的前一个元素兄弟是 h1（非 p），不匹配；second-para 前是 first-para（p）→ 匹配。
    let pp = ids_of(&doc, &doc.query_selector_all(root, "p + p"));
    assert!(
        pp.contains(&"second-para".to_string()),
        "p + p 应匹配 second-para（前一个元素兄弟 first-para 是 p）"
    );
    assert!(
        !pp.contains(&"first-para".to_string()),
        "p + p 不应匹配 first-para（前一个元素兄弟是 h1，非 p）"
    );
    assert!(
        !pp.contains(&"third-para".to_string()),
        "p + p 不应匹配 third-para（前一个元素兄弟 span1，非 p）"
    );

    // `h1 ~ p`——h1 之后**任一**元素兄弟 p → first/second/third-para 全部（均在 h1 之后且同为 wrap 子）。
    let subs = ids_of(&doc, &doc.query_selector_all(root, "h1 ~ p"));
    assert!(subs.contains(&"first-para".to_string()), "h1 ~ p 应含 first-para");
    assert!(subs.contains(&"second-para".to_string()), "h1 ~ p 应含 second-para");
    assert!(subs.contains(&"third-para".to_string()), "h1 ~ p 应含 third-para");
    assert!(!subs.contains(&"title".to_string()), "h1 ~ p 不应含 h1 自身（title）");
    assert!(!subs.contains(&"span1".to_string()), "h1 ~ p 不应含 span1（非 p）");

    // `span1 ~ p`——span1 之后的 p 仅 third-para。
    let span_p = ids_of(&doc, &doc.query_selector_all(root, "span#span1 ~ p"));
    assert!(
        span_p == vec!["third-para".to_string()],
        "span#span1 ~ p 应仅匹配 third-para，实际：{span_p:?}"
    );

    // `p ~ span`——任一 p 之后的 span → 仅 span1（second-para 之后）。
    let p_span = ids_of(&doc, &doc.query_selector_all(root, "p ~ span"));
    assert!(
        p_span == vec!["span1".to_string()],
        "p ~ span 应仅匹配 span1，实际：{p_span:?}"
    );

    // 混合组合器：`div > h1 + p`——div 的子 h1 的相邻 p → first-para。
    let mixed = ids_of(&doc, &doc.query_selector_all(root, "div > h1 + p"));
    assert!(
        mixed == vec!["first-para".to_string()],
        "div > h1 + p 应仅匹配 first-para，实际：{mixed:?}"
    );
}

#[test]
fn test_query_sibling_combinator_skips_text_nodes_r3285() {
    // CSS 兄弟组合器只计元素兄弟——中间的 Text 节点（含可忽略空白/换行）不影响 `+`/`~`。
    // html5ever 解析时 inline 标记间会生成 Text 节点，须确认组合器跳过它们。
    let doc = parse_html("<html><body><h1 id='t'>T</h1>\n  <p id='a'>A</p>\n  <p id='b'>B</p></body></html>");
    let root = doc.root();
    let ids_of = |doc: &Document, sels: &[NodeId]| -> Vec<String> {
        sels.iter().filter_map(|id| doc.get_attribute(*id, "id")).collect()
    };
    let next = ids_of(&doc, &doc.query_selector_all(root, "h1 + p"));
    assert!(
        next == vec!["a".to_string()],
        "h1 + p 应跳过 Text 节点匹配紧邻元素 a，实际：{next:?}"
    );
    let both = ids_of(&doc, &doc.query_selector_all(root, "h1 ~ p"));
    assert_eq!(
        both,
        vec!["a".to_string(), "b".to_string()],
        "h1 ~ p 应含两个 p（跳过 Text 节点）"
    );
}

// R3299：DOM `:defined` 选择器（HTML §3.1.3 + CSS Selectors §10）。
// 此前 CSS 解析器识别 `:defined` 但 DOM `query.rs::parse_pseudo` 落 `_ => None`
// → `querySelectorAll(":defined")` / `"div:defined"` 等有效选择器被当无效（静默返空），
// DOM/CSS 不一致。补全为 DOM/CSS 同源静态近似（合法 custom element 名 → parse 时未升级 → 不匹配）。
#[test]
fn test_query_selector_defined_r3299() {
    let html = "<html><body>\
         <my-widget>custom</my-widget>\
         <div id='d1'>built-in div</div>\
         <p id='p1'>built-in p</p>\
         <x-foo-bar>nested-hyphen custom</x-foo-bar>\
         <a.b>dot tag</a.b>\
         <mywidget>nolower-hyphen</mywidget>\
         </body></html>";
    let mut doc = parse_html(html);
    let root = doc.root();

    // 收集匹配元素的 tag 名（按文档序）。
    let tags_of = |doc: &Document, sels: &[NodeId]| -> Vec<String> {
        sels.iter()
            .filter_map(|id| {
                doc.get(*id).and_then(|n| match &n.kind {
                    NodeKind::Element(e) => Some(e.local_name().to_string()),
                    _ => None,
                })
            })
            .collect()
    };

    // `:defined` 匹配所有**非合法 custom element 名**元素：html/head/body（内置根/结构）+
    // div / p / a.b（含句点非 PCEN_Char）/ mywidget（无连字符）。
    // 不匹配合法 CE 名（未升级）：my-widget / x-foo-bar。
    let defined = tags_of(&doc, &doc.query_selector_all(root, ":defined"));
    assert_eq!(
        defined,
        vec![
            "html".to_string(),
            "head".to_string(),
            "body".to_string(),
            "div".to_string(),
            "p".to_string(),
            "a.b".to_string(),
            "mywidget".to_string(),
        ],
        ":defined 应匹配内置/非合法-CE-名元素，排除未升级 custom element（my-widget/x-foo-bar），实际 {defined:?}"
    );

    // `:not(:defined)` 应精确补集——仅合法 CE 名（未升级 custom element）。
    let undefined = tags_of(&doc, &doc.query_selector_all(root, ":not(:defined)"));
    assert_eq!(
        undefined,
        vec!["my-widget".to_string(), "x-foo-bar".to_string()],
        ":not(:defined) 应仅匹配合法 CE 名（未升级），实际 {undefined:?}"
    );

    // 复合选择器 `my-widget:defined` 此前因 :defined 落 None 整选择器无效返空；现应识别但无匹配（未升级）。
    let none = doc.query_selector_all(root, "my-widget:defined");
    assert!(none.is_empty(), "my-widget:defined 应无匹配（未升级），实际 {none:?}");

    // 复合 `div:defined` 应匹配内置 div。
    let div_defined = tags_of(&doc, &doc.query_selector_all(root, "div:defined"));
    assert_eq!(div_defined, vec!["div".to_string()], "div:defined 应匹配内置 div");

    // 直接调 query_selector（权威查询路径）验证未升级 custom element 不匹配 :defined。
    assert!(
        doc.query_selector(root, "my-widget:defined").is_none(),
        "query_selector('my-widget:defined') 对未升级 CE 应返 None"
    );
    assert!(
        doc.query_selector(root, "div:defined").is_some(),
        "query_selector('div:defined') 对内置 div 应命中"
    );
}

// R3300：DOM `:blank` 选择器（CSS UI L4 / Selectors L4 §12：值空或纯空白的文本输入控件）。
// 此前 CSS 解析器识别 `:blank` 但 DOM `query.rs::parse_pseudo` 落 `_ => None` → 有效选择器
// `input:blank` / `textarea:blank` 被当无效（静默返空），DOM/CSS 不一致。补全为 DOM/CSS 同源
// （Document::is_blank_element：input value 空/缺省 或 textarea 文本空/纯空白，不要求 placeholder）。
#[test]
fn test_query_selector_blank_r3300() {
    let html = "<html><body>\
         <input id='empty-in' placeholder='ph'>\
         <input id='filled-in' value='text'>\
         <textarea id='empty-ta'></textarea>\
         <textarea id='ws-ta'>   \n\t  </textarea>\
         <textarea id='filled-ta'>content</textarea>\
         <div id='not-form'>div</div>\
         </body></html>";
    let mut doc = parse_html(html);
    let root = doc.root();

    let ids_of = |doc: &Document, sels: &[NodeId]| -> Vec<String> {
        sels.iter().filter_map(|id| doc.get_attribute(*id, "id")).collect()
    };

    // `:blank` 匹配空 input（无 value）+ 空 textarea + 纯空白 textarea。
    // 不匹配有值 input、有内容 textarea、非表单元素（div）。
    let blank = ids_of(&doc, &doc.query_selector_all(root, ":blank"));
    assert_eq!(
        blank,
        vec!["empty-in".to_string(), "empty-ta".to_string(), "ws-ta".to_string()],
        ":blank 应匹配空 input + 空/纯空白 textarea，实际 {blank:?}"
    );

    // 复合 `input:blank` 仅命中空 input（排除 textarea）。
    let blank_input = ids_of(&doc, &doc.query_selector_all(root, "input:blank"));
    assert_eq!(
        blank_input,
        vec!["empty-in".to_string()],
        "input:blank 应仅命中空 input"
    );

    // 复合 `textarea:blank` 仅命中空/纯空白 textarea。
    let blank_ta = ids_of(&doc, &doc.query_selector_all(root, "textarea:blank"));
    assert_eq!(
        blank_ta,
        vec!["empty-ta".to_string(), "ws-ta".to_string()],
        "textarea:blank 应命中空 + 纯空白 textarea，实际 {blank_ta:?}"
    );

    // 直接调权威方法（DOM/CSS 共享）。
    let empty_in = doc.get_element_by_id("empty-in").unwrap();
    assert!(doc.is_blank_element(empty_in), "空 input 应 is_blank_element=true");
    let filled_in = doc.get_element_by_id("filled-in").unwrap();
    assert!(!doc.is_blank_element(filled_in), "有值 input 应 is_blank_element=false");
    let ws_ta = doc.get_element_by_id("ws-ta").unwrap();
    assert!(doc.is_blank_element(ws_ta), "纯空白 textarea 应 is_blank_element=true");
    let filled_ta = doc.get_element_by_id("filled-ta").unwrap();
    assert!(
        !doc.is_blank_element(filled_ta),
        "有内容 textarea 应 is_blank_element=false"
    );
    let div = doc.get_element_by_id("not-form").unwrap();
    assert!(!doc.is_blank_element(div), "非表单元素应 is_blank_element=false");
}

// R3301：DOM `:fullscreen` / `:modal` 伪类识别（Fullscreen API + HTML §3.4.2 modal dialog）。
// 此前 CSS 解析器识别两者但 DOM `query.rs::parse_pseudo` 落 `_ => None` → `dialog:not(:modal)` /
// `div:not(:fullscreen)` 等**复合选择器被当无效**（静默返空）。:fullscreen/:modal 表运行时 top-layer
// 状态（JS requestFullscreen / showModal 激活），静态解析的 DOM 不可知 → 静态永不匹配（镜像 :visited）。
// 补全为识别伪类但 matches_full=false（复合选择器不再被当无效），与 CSS matcher（`_ => false`）一致。
#[test]
fn test_query_selector_fullscreen_modal_r3301() {
    let html = "<html><body>\
         <div id='d'>content</div>\
         <dialog id='dl-open' open>non-modal open dialog</dialog>\
         <dialog id='dl-closed'>closed dialog</dialog>\
         </body></html>";
    let doc = parse_html(html);
    let root = doc.root();

    let ids_of = |doc: &Document, sels: &[NodeId]| -> Vec<String> {
        sels.iter().filter_map(|id| doc.get_attribute(*id, "id")).collect()
    };

    // :fullscreen / :modal 静态永不匹配（运行时 top-layer 状态，静态 DOM 不可知）。
    assert!(
        doc.query_selector_all(root, ":fullscreen").is_empty(),
        ":fullscreen 静态应无匹配（全屏须 JS requestFullscreen）"
    );
    assert!(
        doc.query_selector_all(root, ":modal").is_empty(),
        ":modal 静态应无匹配（模态须 JS showModal，非 <dialog open>）"
    );

    // 关键：复合选择器不再被当无效——:not(:modal) 应匹配所有 dialog（静态下无 dialog 是 :modal）。
    let not_modal = ids_of(&doc, &doc.query_selector_all(root, "dialog:not(:modal)"));
    assert_eq!(
        not_modal,
        vec!["dl-open".to_string(), "dl-closed".to_string()],
        "dialog:not(:modal) 应匹配所有 dialog（静态无 :modal 成员），此前 :modal 落 None 致整选择器无效，实际 {not_modal:?}"
    );

    // :not(:fullscreen) 应匹配所有 div。
    let not_fs = ids_of(&doc, &doc.query_selector_all(root, "div:not(:fullscreen)"));
    assert_eq!(
        not_fs,
        vec!["d".to_string()],
        "div:not(:fullscreen) 应匹配所有 div，实际 {not_fs:?}"
    );

    // 直接 :fullscreen / :modal 复合（正向）应识别但无匹配。
    assert!(
        doc.query_selector_all(root, "dialog:modal").is_empty(),
        "dialog:modal 静态应无匹配"
    );
    assert!(
        doc.query_selector_all(root, "div:fullscreen").is_empty(),
        "div:fullscreen 静态应无匹配"
    );
}

// R3302：DOM `:focus`/`:focus-visible`/`:focus-within` 伪类识别（CSS Selectors L3 §6.6.2 + L4 §14）。
// 此前 CSS 解析器识别三者但 DOM `query.rs::parse_pseudo` 落 `_ => None` → `input:not(:focus)` 等
// 复合选择器被当无效。补全为识别伪类；`:focus-visible` 表键盘 vs 鼠标启发式（运行时交互信号）→
// 恒不匹配（镜像 :visited/:fullscreen），`:focus`/`:focus-within` 由 Document 焦点状态驱动
//（engine JS 桥 `.focus()`/`.blur()` 注入，focus 子模块权威判定）——无焦点注入时同样无匹配。
#[test]
fn test_query_selector_focus_family_r3302() {
    let html = "<html><body>\
         <input id='in1'>\
         <input id='in2' autofocus>\
         <button id='btn'>b</button>\
         <div id='wrap'><input id='inner'></div>\
         </body></html>";
    let doc = parse_html(html);
    let root = doc.root();

    let ids_of = |doc: &Document, sels: &[NodeId]| -> Vec<String> {
        sels.iter().filter_map(|id| doc.get_attribute(*id, "id")).collect()
    };

    // :focus / :focus-visible / :focus-within 静态永不匹配（运行时焦点状态，DOM re-parse 不可知）。
    for pseudo in [":focus", ":focus-visible", ":focus-within"] {
        assert!(
            doc.query_selector_all(root, pseudo).is_empty(),
            "{pseudo} 静态应无匹配（焦点须 JS .focus()）"
        );
    }

    // 关键：复合选择器不再被当无效——:not(:focus) 应匹配所有 input（静态下无 input 是 :focus）。
    let not_focus = ids_of(&doc, &doc.query_selector_all(root, "input:not(:focus)"));
    assert_eq!(
        not_focus,
        vec!["in1".to_string(), "in2".to_string(), "inner".to_string()],
        "input:not(:focus) 应匹配所有 input（静态无 :focus 成员），此前 :focus 落 None 致整选择器无效，实际 {not_focus:?}"
    );

    // :not(:focus-visible) 匹配所有 button。
    let not_fv = ids_of(&doc, &doc.query_selector_all(root, "button:not(:focus-visible)"));
    assert_eq!(
        not_fv,
        vec!["btn".to_string()],
        "button:not(:focus-visible) 应匹配所有 button"
    );

    // :not(:focus-within) 匹配所有 div（含 #wrap，静态无 focus 后代）。
    let not_fw = ids_of(&doc, &doc.query_selector_all(root, "div:not(:focus-within)"));
    assert_eq!(
        not_fw,
        vec!["wrap".to_string()],
        "div:not(:focus-within) 应匹配所有 div"
    );

    // 正向复合（:focus 族）应识别但无匹配。
    assert!(
        doc.query_selector_all(root, "input:focus").is_empty(),
        "input:focus 静态应无匹配"
    );
    assert!(
        doc.query_selector_all(root, "div:focus-within").is_empty(),
        "div:focus-within 静态应无匹配"
    );
}

// `:focus`/`:focus-within` Document 焦点状态权威判定（CSS Selectors L4 §13/§14）。焦点由
// engine JS 桥（.focus()/.blur()）注入 Document（set_focus_element），focus 子模块上溯判定
// `:focus-within`（自身或后代获得焦点 → 元素及其祖先链命中）。CSS 渲染路径（style-system
// matcher 持 Document）消费此判定；DOM `querySelector` 仍静态恒不匹配（R3302——延后复评会在
// `:not(:focus)` 否定嵌套里把「延后 true」泄漏成真匹配，同 :target/:valid 两阶段局限）。
#[test]
fn test_query_selector_focus_state_driven() {
    let mut doc = parse_html(
        "<html id='html'><body id='bd'>\
         <div id='outer'><input id='inner'></div>\
         <input id='other'>\
         </body></html>",
    );

    // 权威方法：:focus 仅焦点元素本身；:focus-within 含其全部元素祖先。
    let inner = doc.get_element_by_id("inner").unwrap();
    doc.set_focus_element(Some(inner));
    assert!(doc.is_focus_element(inner), "is_focus_element 对焦点元素应返 true");
    assert!(doc.has_focus_within(inner), "has_focus_within 对焦点元素自身应返 true");
    let outer = doc.get_element_by_id("outer").unwrap();
    assert!(doc.has_focus_within(outer), "has_focus_within 对焦点元素祖先应返 true");
    assert!(!doc.is_focus_element(outer), "is_focus_element 对祖先应返 false");
    let bd = doc.get_element_by_id("bd").unwrap();
    assert!(doc.has_focus_within(bd), "has_focus_within 对远祖 body 应返 true");
    let other = doc.get_element_by_id("other").unwrap();
    assert!(!doc.has_focus_within(other), "has_focus_within 对无关元素应返 false");

    // 焦点切换：旧焦点链全部退出。
    doc.set_focus_element(Some(other));
    assert!(doc.is_focus_element(other), "焦点切换后 is_focus_element 应随动");
    assert!(!doc.is_focus_element(inner), "旧焦点元素应退出");
    assert!(!doc.has_focus_within(outer), "旧焦点祖先链应退出");

    // blur（清焦点）。
    doc.set_focus_element(None);
    assert!(!doc.is_focus_element(other), "清焦点后 is_focus_element 应返 false");
    assert!(!doc.has_focus_within(bd), "清焦点后 has_focus_within 应返 false");
}

// 45 号 M1：焦点在 shadow 树内 → 焦点链上各层 shadow host 也匹配 `:focus` 权威判定
//（composed 焦点链；WPT shadow-dom/focus/focus-pseudo-on-shadow-host-{1,2,3} 判据面）。
// host 的普通祖先与兄弟不得延伸（:focus ≠ :focus-within），非 shadow 页行为不变。
#[test]
fn test_is_focus_element_shadow_host_chain() {
    let mut doc = Document::new();
    let root = doc.root();
    let body = doc.create_element("body");
    doc.append_child(root, body).unwrap();
    let host = doc.create_element("div");
    doc.append_child(body, host).unwrap();
    let sibling = doc.create_element("div");
    doc.append_child(body, sibling).unwrap();
    let shadow = doc.attach_shadow(host, ShadowRootMode::Open).unwrap();
    let inner = doc.create_element("div");
    doc.append_child(shadow, inner).unwrap();

    doc.set_focus_element(Some(inner));
    assert!(doc.is_focus_element(inner), "焦点元素自身应匹配 :focus");
    assert!(doc.is_focus_element(host), "包含焦点元素的 shadow host 应匹配 :focus");
    assert!(!doc.is_focus_element(body), "host 之上的普通祖先不得延伸 :focus");
    assert!(!doc.is_focus_element(sibling), "无关兄弟不得匹配 :focus");

    // 嵌套 shadow 树：焦点在最深树内，两层 host 都在焦点链上。
    let shadow2 = doc.attach_shadow(inner, ShadowRootMode::Open).unwrap();
    let deepest = doc.create_element("input");
    doc.append_child(shadow2, deepest).unwrap();
    doc.set_focus_element(Some(deepest));
    assert!(doc.is_focus_element(deepest), "最深焦点元素应匹配 :focus");
    assert!(doc.is_focus_element(inner), "内层 shadow host 应匹配 :focus");
    assert!(doc.is_focus_element(host), "外层 shadow host 应匹配 :focus");
    assert!(!doc.is_focus_element(body), "两层 host 之上的 body 仍不延伸");

    // 焦点回到 light DOM：焦点链无 shadow 边界，只有焦点元素自身匹配。
    doc.set_focus_element(Some(sibling));
    assert!(doc.is_focus_element(sibling), "light DOM 焦点元素自身应匹配");
    assert!(!doc.is_focus_element(host), "焦点不在 shadow 树内时 host 不匹配");
    assert!(!doc.is_focus_element(inner), "shadow 树内元素在焦点丢失后不匹配");
}
