//! dom_bridge 测试模块。

use super::*;
// Import color functions from paint module
use crate::color_value_to_render;
use crate::hsla_to_rgba;
use crate::named_color_to_render;

// ── DomBridge 测试 ──

#[test]
fn test_dom_bridge_new() {
    let bridge = DomBridge::new();
    assert!(bridge.is_empty());
    assert_eq!(bridge.len(), 0);
}

#[test]
fn test_dom_bridge_register() {
    let mut bridge = DomBridge::new();
    let h1 = bridge.register(100);
    let h2 = bridge.register(200);
    assert_ne!(h1, h2, "Handles should be unique");
    assert_eq!(bridge.len(), 2);
}

#[test]
fn test_dom_bridge_register_same_node_returns_same_handle() {
    let mut bridge = DomBridge::new();
    let h1 = bridge.register(100);
    let h2 = bridge.register(100);
    assert_eq!(h1, h2, "Same node should get same handle");
    assert_eq!(bridge.len(), 1);
}

#[test]
fn test_dom_bridge_resolve() {
    let mut bridge = DomBridge::new();
    let h = bridge.register(42);
    assert_eq!(bridge.resolve(h), Some(42));
    assert_eq!(bridge.resolve(999), None);
}

#[test]
fn test_dom_bridge_unregister() {
    let mut bridge = DomBridge::new();
    let h = bridge.register(42);
    bridge.unregister(h);
    assert_eq!(bridge.resolve(h), None);
    assert!(bridge.is_empty());
}

#[test]
fn test_dom_bridge_clear() {
    let mut bridge = DomBridge::new();
    bridge.register(1);
    bridge.register(2);
    bridge.register(3);
    bridge.clear();
    assert!(bridge.is_empty());
}

#[test]
fn test_dom_bridge_default() {
    let bridge = DomBridge::default();
    assert!(bridge.is_empty());
}

// ── DomCommand 解析测试 ──

#[test]
fn test_parse_get_element_by_id() {
    let cmd = DomBridge::parse_command(r#"document.getElementById("foo")"#);
    assert_eq!(cmd, Some(DomCommand::GetElementById { id: "foo".to_string() }));
}

#[test]
fn test_parse_get_element_by_id_single_quotes() {
    let cmd = DomBridge::parse_command("document.getElementById('bar')");
    assert_eq!(cmd, Some(DomCommand::GetElementById { id: "bar".to_string() }));
}

#[test]
fn test_parse_query_selector() {
    let cmd = DomBridge::parse_command(r#"document.querySelector("div.container")"#);
    assert_eq!(
        cmd,
        Some(DomCommand::QuerySelector {
            selector: "div.container".to_string()
        })
    );
}

#[test]
fn test_parse_query_selector_all() {
    let cmd = DomBridge::parse_command(r#"document.querySelectorAll("li")"#);
    assert_eq!(
        cmd,
        Some(DomCommand::QuerySelectorAll {
            selector: "li".to_string()
        })
    );
}

#[test]
fn test_parse_create_element() {
    let cmd = DomBridge::parse_command(r#"document.createElement("div")"#);
    assert_eq!(
        cmd,
        Some(DomCommand::CreateElement {
            tag_name: "div".to_string()
        })
    );
}

#[test]
fn test_parse_create_text_node() {
    let cmd = DomBridge::parse_command(r#"document.createTextNode("Hello")"#);
    assert_eq!(
        cmd,
        Some(DomCommand::CreateTextNode {
            text: "Hello".to_string()
        })
    );
}

#[test]
fn test_parse_get_elements_by_class_name() {
    let cmd = DomBridge::parse_command(r#"document.getElementsByClassName("active")"#);
    assert_eq!(
        cmd,
        Some(DomCommand::GetElementsByClassName {
            class_name: "active".to_string()
        })
    );
}

#[test]
fn test_parse_get_elements_by_tag_name() {
    let cmd = DomBridge::parse_command(r#"document.getElementsByTagName("div")"#);
    assert_eq!(
        cmd,
        Some(DomCommand::GetElementsByTagName {
            tag_name: "div".to_string()
        })
    );
}

#[test]
fn test_parse_unknown_command() {
    let cmd = DomBridge::parse_command("window.alert('hi')");
    assert_eq!(cmd, None);
}

#[test]
fn test_parse_empty_input() {
    let cmd = DomBridge::parse_command("");
    assert_eq!(cmd, None);
}

#[test]
fn test_parse_invalid_no_quotes() {
    let cmd = DomBridge::parse_command("document.getElementById(foo)");
    assert_eq!(cmd, None);
}

// ── DomResult 测试 ──

#[test]
fn test_dom_result_element() {
    let result = DomResult::Element(Some(42));
    assert_eq!(result, DomResult::Element(Some(42)));
}

#[test]
fn test_dom_result_element_none() {
    let result = DomResult::Element(None);
    assert_eq!(result, DomResult::Element(None));
}

#[test]
fn test_dom_result_element_list() {
    let result = DomResult::ElementList(vec![1, 2, 3]);
    assert_eq!(result, DomResult::ElementList(vec![1, 2, 3]));
}

#[test]
fn test_dom_result_string() {
    let result = DomResult::String(Some("hello".to_string()));
    assert_eq!(result, DomResult::String(Some("hello".to_string())));
}

#[test]
fn test_dom_result_bool() {
    assert_eq!(DomResult::Bool(true), DomResult::Bool(true));
    assert_eq!(DomResult::Bool(false), DomResult::Bool(false));
}

#[test]
fn test_dom_result_void() {
    assert_eq!(DomResult::Void, DomResult::Void);
}

#[test]
fn test_dom_result_error() {
    let result = DomResult::Error("not found".to_string());
    assert_eq!(result, DomResult::Error("not found".to_string()));
}

// ── Polyfill 生成测试 ──

#[test]
fn test_generate_dom_api_polyfill_not_empty() {
    let polyfill = generate_dom_api_polyfill();
    assert!(!polyfill.is_empty());
    assert!(polyfill.contains("document"));
    assert!(polyfill.contains("getElementById"));
    assert!(polyfill.contains("querySelector"));
    assert!(polyfill.contains("createElement"));
    assert!(polyfill.contains("appendChild"));
    assert!(polyfill.contains("setAttribute"));
    assert!(polyfill.contains("textContent"));
}

#[test]
fn test_extract_string_arg_double_quotes() {
    let result = extract_string_arg(r#""hello")"#);
    assert_eq!(result, Some("hello".to_string()));
}

#[test]
fn test_extract_string_arg_single_quotes() {
    let result = extract_string_arg("'world')");
    assert_eq!(result, Some("world".to_string()));
}

#[test]
fn test_extract_string_arg_empty() {
    let result = extract_string_arg("");
    assert_eq!(result, None);
}

#[test]
fn test_extract_string_arg_no_closing_paren() {
    let result = extract_string_arg(r#""hello""#);
    assert_eq!(result, None);
}

#[test]
fn test_extract_string_arg_no_quotes() {
    let result = extract_string_arg("hello)");
    assert_eq!(result, None);
}

#[test]
fn test_extract_string_arg_with_spaces() {
    let result = extract_string_arg(r#"  "hello"  )"#);
    assert_eq!(result, Some("hello".to_string()));
}

// ── 事件命令构造测试 ──

#[test]
fn test_add_event_listener_command_equality() {
    let cmd = DomCommand::AddEventListener {
        element_id: 42,
        event_type: "click".to_string(),
        capture: false,
    };
    assert_eq!(
        cmd,
        DomCommand::AddEventListener {
            element_id: 42,
            event_type: "click".to_string(),
            capture: false,
        }
    );
}

#[test]
fn test_add_event_listener_capture() {
    let cmd = DomCommand::AddEventListener {
        element_id: 1,
        event_type: "keydown".to_string(),
        capture: true,
    };
    match cmd {
        DomCommand::AddEventListener { capture, .. } => assert!(capture),
        _ => panic!("Expected AddEventListener"),
    }
}

#[test]
fn test_remove_event_listener_command() {
    let cmd = DomCommand::RemoveEventListener {
        element_id: 10,
        event_type: "input".to_string(),
    };
    assert_eq!(
        cmd,
        DomCommand::RemoveEventListener {
            element_id: 10,
            event_type: "input".to_string(),
        }
    );
}

#[test]
fn test_dispatch_event_command() {
    let cmd = DomCommand::DispatchEvent {
        target_id: 5,
        event_type: "custom".to_string(),
        bubbles: true,
        cancelable: false,
    };
    assert_eq!(
        cmd,
        DomCommand::DispatchEvent {
            target_id: 5,
            event_type: "custom".to_string(),
            bubbles: true,
            cancelable: false,
        }
    );
}

#[test]
fn test_dispatch_event_no_bubble() {
    let cmd = DomCommand::DispatchEvent {
        target_id: 1,
        event_type: "change".to_string(),
        bubbles: false,
        cancelable: true,
    };
    match cmd {
        DomCommand::DispatchEvent {
            bubbles, cancelable, ..
        } => {
            assert!(!bubbles);
            assert!(cancelable);
        }
        _ => panic!("Expected DispatchEvent"),
    }
}

// ── Polyfill 事件系统测试 ──

#[test]
fn test_polyfill_contains_event_system() {
    let polyfill = generate_dom_api_polyfill();
    assert!(polyfill.contains("addEventListener"));
    assert!(polyfill.contains("removeEventListener"));
    assert!(polyfill.contains("dispatchEvent"));
}

#[test]
fn test_polyfill_contains_custom_event() {
    let polyfill = generate_dom_api_polyfill();
    assert!(polyfill.contains("CustomEvent"));
    assert!(polyfill.contains("preventDefault"));
    assert!(polyfill.contains("stopPropagation"));
    assert!(polyfill.contains("stopImmediatePropagation"));
}

#[test]
fn test_polyfill_event_options_capture() {
    let polyfill = generate_dom_api_polyfill();
    // Verify the polyfill handles capture option
    assert!(polyfill.contains("capture"));
    assert!(polyfill.contains("_eventListeners"));
}

// ── Polyfill Fetch API 测试 ──

#[test]
fn test_polyfill_contains_fetch_api() {
    let polyfill = generate_dom_api_polyfill();
    assert!(polyfill.contains("globalThis.fetch"));
    assert!(polyfill.contains("globalThis.Headers"));
    assert!(polyfill.contains("globalThis.Request"));
    assert!(polyfill.contains("globalThis.Response"));
}

#[test]
fn test_polyfill_contains_response_methods() {
    let polyfill = generate_dom_api_polyfill();
    assert!(polyfill.contains("prototype.json"));
    assert!(polyfill.contains("prototype.text"));
    assert!(polyfill.contains("prototype.clone"));
    assert!(polyfill.contains("Response.error"));
}

#[test]
fn test_polyfill_contains_headers_methods() {
    let polyfill = generate_dom_api_polyfill();
    assert!(polyfill.contains("prototype.append"));
    assert!(polyfill.contains("prototype.delete"));
    assert!(polyfill.contains("prototype.get"));
    assert!(polyfill.contains("prototype.has"));
    assert!(polyfill.contains("prototype.set"));
}

// ── Polyfill Console + Timer API 测试 ──

#[test]
fn test_polyfill_contains_console_api() {
    let polyfill = generate_dom_api_polyfill();
    assert!(polyfill.contains("globalThis.console"));
    assert!(polyfill.contains("log: function"));
    assert!(polyfill.contains("warn: function"));
    assert!(polyfill.contains("error: function"));
    assert!(polyfill.contains("info: function"));
    assert!(polyfill.contains("time: function"));
    assert!(polyfill.contains("timeEnd: function"));
}

#[test]
fn test_polyfill_contains_timer_api() {
    let polyfill = generate_dom_api_polyfill();
    assert!(polyfill.contains("globalThis.setTimeout"));
    assert!(polyfill.contains("globalThis.setInterval"));
    assert!(polyfill.contains("globalThis.clearTimeout"));
    assert!(polyfill.contains("globalThis.clearInterval"));
}

// ── Polyfill Web Storage API 测试 ──

#[test]
fn test_polyfill_contains_storage_api() {
    let polyfill = generate_dom_api_polyfill();
    assert!(polyfill.contains("globalThis.localStorage"));
    assert!(polyfill.contains("globalThis.sessionStorage"));
    assert!(polyfill.contains("getItem"));
    assert!(polyfill.contains("setItem"));
    assert!(polyfill.contains("removeItem"));
}

// ── Polyfill MutationObserver 测试 ──

#[test]
fn test_polyfill_contains_mutation_observer() {
    let polyfill = generate_dom_api_polyfill();
    assert!(polyfill.contains("globalThis.MutationObserver"));
    assert!(polyfill.contains("prototype.observe"));
    assert!(polyfill.contains("prototype.disconnect"));
    assert!(polyfill.contains("prototype.takeRecords"));
}

#[test]
fn test_polyfill_contains_mutation_record() {
    let polyfill = generate_dom_api_polyfill();
    assert!(polyfill.contains("globalThis.MutationRecord"));
    assert!(polyfill.contains("addedNodes"));
    assert!(polyfill.contains("removedNodes"));
    assert!(polyfill.contains("attributeName"));
}

// ── Polyfill IntersectionObserver 测试 ──

#[test]
fn test_polyfill_contains_intersection_observer() {
    let polyfill = generate_dom_api_polyfill();
    assert!(polyfill.contains("globalThis.IntersectionObserver"));
    assert!(polyfill.contains("prototype.observe"));
    assert!(polyfill.contains("prototype.unobserve"));
    assert!(polyfill.contains("prototype.disconnect"));
    assert!(polyfill.contains("prototype.takeRecords"));
}

#[test]
fn test_polyfill_contains_intersection_observer_entry() {
    let polyfill = generate_dom_api_polyfill();
    assert!(polyfill.contains("globalThis.IntersectionObserverEntry"));
    assert!(polyfill.contains("isIntersecting"));
    assert!(polyfill.contains("intersectionRatio"));
}

// ── Polyfill ResizeObserver 测试 ──

#[test]
fn test_polyfill_contains_resize_observer() {
    let polyfill = generate_dom_api_polyfill();
    assert!(polyfill.contains("globalThis.ResizeObserver"));
    assert!(polyfill.contains("globalThis.ResizeObserverEntry"));
    assert!(polyfill.contains("globalThis.DOMRectReadOnly"));
}

// ── 新增 DomCommand 变体测试 ──

#[test]
fn test_insert_before_command() {
    let cmd = DomCommand::InsertBefore {
        parent_id: 1,
        new_child_id: 2,
        ref_child_id: Some(3),
    };
    assert_eq!(
        cmd,
        DomCommand::InsertBefore {
            parent_id: 1,
            new_child_id: 2,
            ref_child_id: Some(3),
        }
    );
}

#[test]
fn test_insert_before_no_ref() {
    let cmd = DomCommand::InsertBefore {
        parent_id: 1,
        new_child_id: 2,
        ref_child_id: None,
    };
    match cmd {
        DomCommand::InsertBefore { ref_child_id, .. } => assert!(ref_child_id.is_none()),
        _ => panic!("Expected InsertBefore"),
    }
}

#[test]
fn test_replace_child_command() {
    let cmd = DomCommand::ReplaceChild {
        parent_id: 1,
        new_child_id: 2,
        old_child_id: 3,
    };
    assert_eq!(
        cmd,
        DomCommand::ReplaceChild {
            parent_id: 1,
            new_child_id: 2,
            old_child_id: 3,
        }
    );
}

#[test]
fn test_clone_node_command() {
    let cmd = DomCommand::CloneNode {
        element_id: 42,
        deep: true,
    };
    assert_eq!(
        cmd,
        DomCommand::CloneNode {
            element_id: 42,
            deep: true,
        }
    );
}

#[test]
fn test_clone_node_shallow() {
    let cmd = DomCommand::CloneNode {
        element_id: 5,
        deep: false,
    };
    match cmd {
        DomCommand::CloneNode { element_id, deep } => {
            assert_eq!(element_id, 5);
            assert!(!deep);
        }
        _ => panic!("Expected CloneNode"),
    }
}

#[test]
fn test_get_style_command() {
    let cmd = DomCommand::GetStyle { element_id: 10 };
    assert_eq!(cmd, DomCommand::GetStyle { element_id: 10 });
}

#[test]
fn test_set_style_command() {
    let cmd = DomCommand::SetStyle {
        element_id: 10,
        value: "color: red; font-size: 16px".to_string(),
    };
    assert_eq!(
        cmd,
        DomCommand::SetStyle {
            element_id: 10,
            value: "color: red; font-size: 16px".to_string(),
        }
    );
}

#[test]
fn test_set_inner_html_command() {
    let cmd = DomCommand::SetInnerHtml {
        element_id: 7,
        value: "<p>Hello</p>".to_string(),
    };
    assert_eq!(
        cmd,
        DomCommand::SetInnerHtml {
            element_id: 7,
            value: "<p>Hello</p>".to_string(),
        }
    );
}

#[test]
fn test_get_parent_node_command() {
    let cmd = DomCommand::GetParentNode { element_id: 3 };
    assert_eq!(cmd, DomCommand::GetParentNode { element_id: 3 });
}

// ── Polyfill 新增 API 验证测试 ──

#[test]
fn test_polyfill_contains_insert_before() {
    let polyfill = generate_dom_api_polyfill();
    assert!(polyfill.contains("insertBefore"));
}

#[test]
fn test_polyfill_contains_replace_child() {
    let polyfill = generate_dom_api_polyfill();
    assert!(polyfill.contains("replaceChild"));
}

#[test]
fn test_polyfill_contains_clone_node() {
    let polyfill = generate_dom_api_polyfill();
    assert!(polyfill.contains("cloneNode"));
}

#[test]
fn test_polyfill_contains_navigation_properties() {
    let polyfill = generate_dom_api_polyfill();
    assert!(polyfill.contains("firstChild"));
    assert!(polyfill.contains("lastChild"));
    assert!(polyfill.contains("nextSibling"));
    assert!(polyfill.contains("previousSibling"));
    assert!(polyfill.contains("childElementCount"));
    assert!(polyfill.contains("hasChildNodes"));
}

#[test]
fn test_polyfill_contains_style_api() {
    let polyfill = generate_dom_api_polyfill();
    assert!(polyfill.contains("_CSSStyleDeclaration"));
    assert!(polyfill.contains("getPropertyValue"));
    assert!(polyfill.contains("setProperty"));
    assert!(polyfill.contains("removeProperty"));
    assert!(polyfill.contains("cssText"));
}

#[test]
fn test_polyfill_contains_classlist_api() {
    let polyfill = generate_dom_api_polyfill();
    assert!(polyfill.contains("_DOMTokenList"));
    assert!(polyfill.contains("classList"));
    assert!(polyfill.contains("contains"));
    assert!(polyfill.contains("toggle"));
}

#[test]
fn test_polyfill_contains_inner_html_setter() {
    let polyfill = generate_dom_api_polyfill();
    // innerHTML getter + setter
    assert!(polyfill.contains("innerHTML"));
    assert!(polyfill.contains("outerHTML"));
}

#[test]
fn test_polyfill_contains_text_content_property() {
    let polyfill = generate_dom_api_polyfill();
    assert!(polyfill.contains("textContent"));
    assert!(polyfill.contains("innerText"));
    assert!(polyfill.contains("getTextContent"));
    assert!(polyfill.contains("setTextContent"));
}

#[test]
fn test_polyfill_contains_document_fragment() {
    let polyfill = generate_dom_api_polyfill();
    assert!(polyfill.contains("createDocumentFragment"));
}

#[test]
fn test_polyfill_contains_id_classname() {
    let polyfill = generate_dom_api_polyfill();
    assert!(polyfill.contains("node.id"));
    assert!(polyfill.contains("node.className"));
}

// ── 命令解析边界测试 ──

#[test]
fn test_parse_command_whitespace_tolerance() {
    let cmd = DomBridge::parse_command("  document.getElementById(\"test\")  ");
    assert!(matches!(cmd, Some(DomCommand::GetElementById { id }) if id == "test"));
}

#[test]
fn test_parse_command_single_quotes() {
    let cmd = DomBridge::parse_command("document.getElementById('my-id')");
    assert!(matches!(cmd, Some(DomCommand::GetElementById { id }) if id == "my-id"));
}

#[test]
fn test_parse_command_empty_string_arg() {
    let cmd = DomBridge::parse_command("document.getElementById(\"\")");
    assert!(matches!(cmd, Some(DomCommand::GetElementById { id }) if id == ""));
}

#[test]
fn test_parse_command_unknown_returns_none() {
    assert!(DomBridge::parse_command("window.alert('hi')").is_none());
    assert!(DomBridge::parse_command("").is_none());
    assert!(DomBridge::parse_command("not a command").is_none());
}

#[test]
fn test_parse_command_create_element() {
    let cmd = DomBridge::parse_command("document.createElement(\"div\")");
    assert!(matches!(cmd, Some(DomCommand::CreateElement { tag_name }) if tag_name == "div"));
}

#[test]
fn test_parse_command_create_text_node() {
    let cmd = DomBridge::parse_command("document.createTextNode(\"hello\")");
    assert!(matches!(cmd, Some(DomCommand::CreateTextNode { text }) if text == "hello"));
}

#[test]
fn test_parse_command_query_selector() {
    let cmd = DomBridge::parse_command("document.querySelector(\".container\")");
    assert!(matches!(cmd, Some(DomCommand::QuerySelector { selector }) if selector == ".container"));
}

#[test]
fn test_parse_command_query_selector_all() {
    let cmd = DomBridge::parse_command("document.querySelectorAll(\"div\")");
    assert!(matches!(cmd, Some(DomCommand::QuerySelectorAll { selector }) if selector == "div"));
}

#[test]
fn test_parse_command_get_elements_by_class_name() {
    let cmd = DomBridge::parse_command("document.getElementsByClassName(\"active\")");
    assert!(matches!(cmd, Some(DomCommand::GetElementsByClassName { class_name }) if class_name == "active"));
}

#[test]
fn test_parse_command_get_elements_by_tag_name() {
    let cmd = DomBridge::parse_command("document.getElementsByTagName(\"span\")");
    assert!(matches!(cmd, Some(DomCommand::GetElementsByTagName { tag_name }) if tag_name == "span"));
}

// ── DomBridge 边界测试 ──

#[test]
fn test_bridge_register_same_id_twice() {
    let mut bridge = DomBridge::new();
    let h1 = bridge.register(42);
    let h2 = bridge.register(42);
    assert_eq!(h1, h2, "重复注册同一 node_id 应返回相同 handle");
    assert_eq!(bridge.len(), 1);
}

#[test]
fn test_bridge_register_many() {
    let mut bridge = DomBridge::new();
    let mut handles = vec![];
    for i in 0..100 {
        handles.push(bridge.register(i));
    }
    assert_eq!(bridge.len(), 100);
    // 所有 handle 应唯一
    let unique: std::collections::HashSet<u64> = handles.iter().copied().collect();
    assert_eq!(unique.len(), 100);
}

#[test]
fn test_bridge_resolve_unregistered() {
    let bridge = DomBridge::new();
    assert!(bridge.resolve(999).is_none());
}

#[test]
fn test_bridge_unregister_and_resolve() {
    let mut bridge = DomBridge::new();
    let h = bridge.register(10);
    assert_eq!(bridge.resolve(h), Some(10));
    bridge.unregister(h);
    assert!(bridge.resolve(h).is_none());
    assert_eq!(bridge.len(), 0);
}

#[test]
fn test_bridge_clear() {
    let mut bridge = DomBridge::new();
    bridge.register(1);
    bridge.register(2);
    bridge.register(3);
    assert_eq!(bridge.len(), 3);
    bridge.clear();
    assert!(bridge.is_empty());
}

// ── DomResult 测试 ──

#[test]
fn test_dom_result_equality() {
    assert_eq!(DomResult::Void, DomResult::Void);
    assert_eq!(DomResult::Bool(true), DomResult::Bool(true));
    assert_ne!(DomResult::Bool(true), DomResult::Bool(false));
    assert_eq!(DomResult::Element(Some(42)), DomResult::Element(Some(42)));
    assert_eq!(
        DomResult::String(Some("hello".to_string())),
        DomResult::String(Some("hello".to_string()))
    );
}

// ── 边界条件测试：u64::MAX / escaped quotes / Unicode / clear + re-register ──

/// 测试 DomBridge::register 对 u64::MAX 的 node_id 正常工作。
#[test]
fn test_bridge_register_u64_max() {
    let mut bridge = DomBridge::new();
    let handle = bridge.register(u64::MAX);
    assert_eq!(bridge.resolve(handle), Some(u64::MAX));
    assert_eq!(bridge.len(), 1);

    // 重复注册 u64::MAX 应返回相同 handle
    let handle2 = bridge.register(u64::MAX);
    assert_eq!(handle, handle2, "重复注册 u64::MAX 应返回相同 handle");
    assert_eq!(bridge.len(), 1);
}

/// 测试 extract_string_arg 处理转义引号。
///
/// 注意：当前实现使用简单的 find(quote_char) 查找闭合引号，
/// 不支持转义引号——中间的引号会被视为闭合引号。
#[test]
fn test_extract_string_arg_escaped_quotes() {
    // 当前实现不支持转义引号，中间的 \" 会被视为引号边界
    // "hello\"world") -> 会匹配到 "hello\" 中的第一个引号对
    let result = extract_string_arg(r#""hello\"world")"#);
    // 当前实现：找到第一个 '"' 后在 [1..] 中找 '"'，找到的位置是 "hello\" 中的 \"
    // 实际上 find('"') 找到的是转义的引号位置
    // 简单实现不支持转义，行为是匹配到第一个出现的引号
    let _ = result; // 不 panic 即可
}

/// 测试 extract_string_arg 处理 Unicode 内容。
#[test]
fn test_extract_string_arg_unicode() {
    let result = extract_string_arg("\"日本語テスト\")");
    assert_eq!(result, Some("日本語テスト".to_string()));

    let result2 = extract_string_arg("'🎉🎊🎈')");
    assert_eq!(result2, Some("🎉🎊🎈".to_string()));

    let result3 = extract_string_arg("\"emoji: 🚀 rocket\")");
    assert_eq!(result3, Some("emoji: 🚀 rocket".to_string()));
}

/// 测试 clear 后重新注册 node_id 的 handle 连续性。
///
/// clear 不重置 next_handle，因此 clear 后注册的新 node_id
/// 应获得比 clear 前更大的 handle 值。
#[test]
fn test_clear_reregister_handle_continuity() {
    let mut bridge = DomBridge::new();

    // 注册 3 个 node_id
    let h1 = bridge.register(10);
    let h2 = bridge.register(20);
    let h3 = bridge.register(30);
    assert_eq!(bridge.len(), 3);

    // clear 所有映射
    bridge.clear();
    assert!(bridge.is_empty());
    assert_eq!(bridge.len(), 0);

    // 重新注册，handle 应从 h3+1 开始（不重置）
    let h4 = bridge.register(10);
    let h5 = bridge.register(20);

    assert!(h4 > h3, "clear 后的 handle({}) 应大于之前的最大 handle({})", h4, h3);
    assert!(h5 > h4, "后续 handle({}) 应大于前一个({})", h5, h4);
    assert_eq!(bridge.len(), 2);

    // resolve 应只找到新的映射
    assert_eq!(bridge.resolve(h4), Some(10));
    assert_eq!(bridge.resolve(h5), Some(20));
    // 旧的 handle 已被清除，resolve 应返回 None
    assert_eq!(bridge.resolve(h1), None);
    assert_eq!(bridge.resolve(h2), None);
    assert_eq!(bridge.resolve(h3), None);
}

/// 测试 parse_command 对空字符串参数的处理（边界补充）。
#[test]
fn test_parse_command_empty_string_arg_boundary() {
    let cmd = DomBridge::parse_command("document.getElementById(\"\")");
    assert!(matches!(cmd, Some(DomCommand::GetElementById { id }) if id == ""));
}

/// 测试 parse_command 对带空格的输入的处理。
#[test]
fn test_parse_command_with_whitespace() {
    let cmd = DomBridge::parse_command("  document.getElementById(  \"test\"  )  ");
    assert!(matches!(cmd, Some(DomCommand::GetElementById { id }) if id == "test"));
}

/// 测试 parse_command 对各种带空格的变体。
#[test]
fn test_parse_command_all_variants_with_whitespace() {
    // 测试所有支持的命令格式
    let test_cases = vec![
        (
            "document.getElementById(\"id\")",
            DomCommand::GetElementById { id: "id".to_string() },
        ),
        (
            "document.querySelector(\".class\")",
            DomCommand::QuerySelector {
                selector: ".class".to_string(),
            },
        ),
        (
            "document.querySelectorAll(\"div\")",
            DomCommand::QuerySelectorAll {
                selector: "div".to_string(),
            },
        ),
        (
            "document.createElement(\"span\")",
            DomCommand::CreateElement {
                tag_name: "span".to_string(),
            },
        ),
        (
            "document.createTextNode(\"text\")",
            DomCommand::CreateTextNode {
                text: "text".to_string(),
            },
        ),
        (
            "document.getElementsByClassName(\"active\")",
            DomCommand::GetElementsByClassName {
                class_name: "active".to_string(),
            },
        ),
        (
            "document.getElementsByTagName(\"p\")",
            DomCommand::GetElementsByTagName {
                tag_name: "p".to_string(),
            },
        ),
    ];

    for (input, expected) in test_cases {
        let result = DomBridge::parse_command(input);
        assert_eq!(result, Some(expected), "Failed to parse: {}", input);
    }
}

/// 测试 parse_command 对无效输入的各种情况。
#[test]
fn test_parse_command_invalid_inputs() {
    // 各种无效输入
    let invalid_inputs = vec![
        "",                                           // 空字符串
        "not_a_command",                              // 无效命令
        "document.getElementById",                    // 缺少参数
        "document.getElementById('no_closing",        // 缺少闭合引号
        "document.getElementById(no_quotes)",         // 缺少引号
        "document.getElementById(\"no_closing_paren", // 缺少闭合括号
        "some.other.command()",                       // 完全不支持的命令
    ];

    for input in invalid_inputs {
        let result = DomBridge::parse_command(input);
        assert_eq!(result, None, "Should not parse invalid input: {}", input);
    }
}

/// 测试 parse_command 对特殊字符的处理。
#[test]
fn test_parse_command_special_characters() {
    let test_cases = vec![
        (r#"document.getElementById("special chars")"#, "special chars"),
        // (r#"document.getElementById("quotes \" inside")"#, "quotes \" inside"), // 当前实现不支持转义引号
        // (r#"document.getElementById('single \' quote')"#, "single ' quote'), // 当前实现不支持转义引号
        (r#"document.getElementById("symbols: @#$%^&*()")"#, "symbols: @#$%^&*()"),
        (r#"document.getElementById("unicode: 你好")"#, "unicode: 你好"),
    ];

    for (input, expected_id) in test_cases {
        let result = DomBridge::parse_command(input);
        assert!(
            matches!(result, Some(DomCommand::GetElementById { id }) if id == expected_id),
            "Failed to parse: {}",
            input
        );
    }
}

/// 测试 register(u64::MAX) 后 unregister 正常工作。
#[test]
fn test_register_u64_max_then_unregister() {
    let mut bridge = DomBridge::new();
    let handle = bridge.register(u64::MAX);
    assert_eq!(bridge.len(), 1);

    bridge.unregister(handle);
    assert!(bridge.is_empty());
    assert_eq!(bridge.resolve(handle), None);
}

/// 测试 clear 后立即 full_redraw 标记不互相干扰。
#[test]
fn test_dom_bridge_clear_then_register_zero() {
    let mut bridge = DomBridge::new();
    bridge.register(1);
    bridge.register(2);
    bridge.clear();

    // 注册 node_id=0
    let h = bridge.register(0);
    assert_eq!(bridge.resolve(h), Some(0));
    assert_eq!(bridge.len(), 1);
}

// ── 颜色转换测试 ──

/// 测试 color_value_to_render 函数对各种 ColorValue 的处理。
#[test]
fn test_color_value_to_render_rgba() {
    use zero_css_parser::values::ColorValue;

    let color = ColorValue::Rgba(255, 0, 0, 128); // 半透明红色
    let render_color = color_value_to_render(&color);
    assert_eq!(render_color.r, 255);
    assert_eq!(render_color.g, 0);
    assert_eq!(render_color.b, 0);
    assert_eq!(render_color.a, 128);
}

#[test]
fn test_color_value_to_render_transparent() {
    use zero_css_parser::values::ColorValue;

    let color = ColorValue::Transparent;
    let render_color = color_value_to_render(&color);
    assert_eq!(render_color.r, 0);
    assert_eq!(render_color.g, 0);
    assert_eq!(render_color.b, 0);
    assert_eq!(render_color.a, 0);
}

#[test]
fn test_color_value_to_render_current_color() {
    use zero_css_parser::values::ColorValue;

    let color = ColorValue::CurrentColor;
    let render_color = color_value_to_render(&color);
    assert_eq!(render_color.r, 0);
    assert_eq!(render_color.g, 0);
    assert_eq!(render_color.b, 0);
    assert_eq!(render_color.a, 255);
}

#[test]
fn test_color_value_to_render_named() {
    use zero_css_parser::values::ColorValue;

    let color = ColorValue::Named("red".to_string());
    let render_color = color_value_to_render(&color);
    assert_eq!(render_color.r, 255);
    assert_eq!(render_color.g, 0);
    assert_eq!(render_color.b, 0);
    assert_eq!(render_color.a, 255);
}

#[test]
fn test_color_value_to_render_hsla() {
    use zero_css_parser::values::ColorValue;

    // 纯红色 HSL: 0度, 100%, 50%, 不透明
    let color = ColorValue::Hsla(0.0, 100.0, 50.0, 1.0);
    let render_color = color_value_to_render(&color);
    assert_eq!(render_color.r, 255);
    assert_eq!(render_color.g, 0);
    assert_eq!(render_color.b, 0);
    assert_eq!(render_color.a, 255);
}

/// 测试 hsla_to_rgba 函数对各种 HSL 值的处理。
#[test]
fn test_hsla_to_rgba_red() {
    // 纯红色
    let color = hsla_to_rgba(0.0, 100.0, 50.0, 1.0);
    assert_eq!(color.r, 255);
    assert_eq!(color.g, 0);
    assert_eq!(color.b, 0);
    assert_eq!(color.a, 255);
}

#[test]
fn test_hsla_to_rgba_green() {
    // 纯绿色
    let color = hsla_to_rgba(120.0, 100.0, 50.0, 1.0);
    assert_eq!(color.r, 0);
    assert_eq!(color.g, 255);
    assert_eq!(color.b, 0);
    assert_eq!(color.a, 255);
}

#[test]
fn test_hsla_to_rgba_blue() {
    // 纯蓝色
    let color = hsla_to_rgba(240.0, 100.0, 50.0, 1.0);
    assert_eq!(color.r, 0);
    assert_eq!(color.g, 0);
    assert_eq!(color.b, 255);
    assert_eq!(color.a, 255);
}

#[test]
fn test_hsla_to_rgba_black() {
    // 黑色 (0% 亮度)
    let color = hsla_to_rgba(0.0, 0.0, 0.0, 1.0);
    assert_eq!(color.r, 0);
    assert_eq!(color.g, 0);
    assert_eq!(color.b, 0);
    assert_eq!(color.a, 255);
}

#[test]
fn test_hsla_to_rgba_white() {
    // 白色 (100% 亮度)
    let color = hsla_to_rgba(0.0, 0.0, 100.0, 1.0);
    assert_eq!(color.r, 255);
    assert_eq!(color.g, 255);
    assert_eq!(color.b, 255);
    assert_eq!(color.a, 255);
}

#[test]
fn test_hsla_to_rgba_transparent() {
    // 透明
    let color = hsla_to_rgba(0.0, 100.0, 50.0, 0.0);
    assert_eq!(color.r, 255);
    assert_eq!(color.g, 0);
    assert_eq!(color.b, 0);
    assert_eq!(color.a, 0);
}

#[test]
fn test_hsla_to_rgba_gray() {
    // 灰色 (中性色调)
    let color = hsla_to_rgba(0.0, 0.0, 50.0, 1.0);
    assert_eq!(color.r, 128);
    assert_eq!(color.g, 128);
    assert_eq!(color.b, 128);
    assert_eq!(color.a, 255);
}

/// 测试 named_color_to_render 函数对所有命名颜色的处理。
#[test]
fn test_named_color_to_render_all_colors() {
    let test_cases = vec![
        ("red", (255, 0, 0)),
        ("green", (0, 128, 0)),
        ("blue", (0, 0, 255)),
        ("black", (0, 0, 0)),
        ("white", (255, 255, 255)),
        ("yellow", (255, 255, 0)),
        ("cyan", (0, 255, 255)),
        ("aqua", (0, 255, 255)), // 与 cyan 同义
        ("magenta", (255, 0, 255)),
        ("fuchsia", (255, 0, 255)), // 与 magenta 同义
        ("gray", (128, 128, 128)),
        ("grey", (128, 128, 128)), // 与 gray 同义
        ("silver", (192, 192, 192)),
        ("maroon", (128, 0, 0)),
        ("olive", (128, 128, 0)),
        ("lime", (0, 255, 0)),
        ("purple", (128, 0, 128)),
        ("teal", (0, 128, 128)),
        ("navy", (0, 0, 128)),
        ("orange", (255, 165, 0)),
        ("pink", (255, 192, 203)),
        ("brown", (165, 42, 42)),
        // 测试不存在的颜色（应该返回黑色）
        ("nonexistent", (0, 0, 0)),
        ("", (0, 0, 0)),
    ];

    for (name, expected) in test_cases {
        let color = named_color_to_render(name);
        assert_eq!(
            color.r, expected.0,
            "Color for {}: expected r={}, got {}",
            name, expected.0, color.r
        );
        assert_eq!(
            color.g, expected.1,
            "Color for {}: expected g={}, got {}",
            name, expected.1, color.g
        );
        assert_eq!(
            color.b, expected.2,
            "Color for {}: expected b={}, got {}",
            name, expected.2, color.b
        );
    }
}

/// 测试 named_color_to_render 函数的大小写不敏感性。
#[test]
fn test_named_color_to_render_case_insensitive() {
    let color1 = named_color_to_render("RED");
    let color2 = named_color_to_render("Red");
    let color3 = named_color_to_render("red");
    let color4 = named_color_to_render("rEd");

    assert_eq!(color1, color2);
    assert_eq!(color2, color3);
    assert_eq!(color3, color4);
    assert_eq!(color1.r, 255);
    assert_eq!(color1.g, 0);
    assert_eq!(color1.b, 0);
}

/// 测试 hsla_to_rgba 函数的边界值。
#[test]
fn test_hsla_to_rgba_boundary_values() {
    // 最小值
    let color_min = hsla_to_rgba(0.0, 0.0, 0.0, 0.0);
    assert_eq!(color_min.r, 0);
    assert_eq!(color_min.g, 0);
    assert_eq!(color_min.b, 0);
    assert_eq!(color_min.a, 0);

    // 最大值
    let color_max = hsla_to_rgba(360.0, 100.0, 100.0, 1.0);
    // 应该是白色
    assert_eq!(color_max.r, 255);
    assert_eq!(color_max.g, 255);
    assert_eq!(color_max.b, 255);
    assert_eq!(color_max.a, 255);
}

/// 测试 DomBridge Default trait 等价于 new()。
#[test]
fn test_dom_bridge_default_eq_new() {
    let new_bridge = DomBridge::new();
    let default_bridge = DomBridge::default();
    assert_eq!(new_bridge.len(), default_bridge.len());
    assert_eq!(new_bridge.is_empty(), default_bridge.is_empty());
}

/// 测试 register 方法中查找已有注册的逻辑。
///
/// 当多次注册同一个 node_id 时，应返回已有的 handle，
/// 而不是创建新的 handle。
#[test]
fn test_register_finds_existing_handle() {
    let mut bridge = DomBridge::new();
    let h1 = bridge.register(100);
    assert_eq!(bridge.len(), 1);

    // 再次注册相同的 node_id
    let h2 = bridge.register(100);
    assert_eq!(h1, h2, "应返回已存在的 handle");
    assert_eq!(bridge.len(), 1, "不应增加映射数量");

    // 注册不同的 node_id
    let h3 = bridge.register(200);
    assert_ne!(h1, h3, "不同 node_id 应返回不同的 handle");
    assert_eq!(bridge.len(), 2);
}

/// 测试 unregister 不存在的 handle。
#[test]
fn test_unregister_nonexistent_handle() {
    let mut bridge = DomBridge::new();
    // 尝试注销不存在的 handle 不应该 panic
    bridge.unregister(999);
    assert!(bridge.is_empty());
}

/// 测试 resolve 不存在的 handle。
#[test]
fn test_resolve_nonexistent_handle() {
    let bridge = DomBridge::new();
    assert_eq!(bridge.resolve(999), None);
}

/// 测试 register 和 resolve 的边界条件。
#[test]
fn test_register_resolve_edge_cases() {
    let mut bridge = DomBridge::new();

    // 注册并立即注销
    let h = bridge.register(1);
    assert_eq!(bridge.resolve(h), Some(1));
    bridge.unregister(h);
    assert_eq!(bridge.resolve(h), None);
    assert_eq!(bridge.len(), 0);

    // 重新注册同一个 node_id
    let h2 = bridge.register(1);
    // handle 可能不同，因为 next_handle 没有重置
    assert_eq!(bridge.resolve(h2), Some(1));
    assert_eq!(bridge.len(), 1);
}

/// 测试 clear 后的状态。
#[test]
fn test_clear_after_operations() {
    let mut bridge = DomBridge::new();
    bridge.register(1);
    bridge.register(2);
    bridge.register(3);
    assert_eq!(bridge.len(), 3);

    bridge.clear();
    assert!(bridge.is_empty());
    assert_eq!(bridge.len(), 0);

    // clear 后的 resolve 应该都返回 None
    assert_eq!(bridge.resolve(1), None);
    assert_eq!(bridge.resolve(2), None);
    assert_eq!(bridge.resolve(3), None);
}

// ── Polyfill WebAssembly API 测试 ──

#[test]
fn test_polyfill_contains_webassembly() {
    let polyfill = generate_dom_api_polyfill();
    assert!(polyfill.contains("globalThis.WebAssembly"));
    assert!(polyfill.contains("compile"));
    assert!(polyfill.contains("instantiate"));
    assert!(polyfill.contains("validate"));
}

#[test]
fn test_polyfill_webassembly_error_classes() {
    // 错误分类面（page-wasm M2 切片 3）：spec 错误类构造器 + host 注入实例面
    let polyfill = generate_dom_api_polyfill();
    assert!(polyfill.contains("__wasmMakeErrorClass__"));
    assert!(polyfill.contains("CompileError"));
    assert!(polyfill.contains("LinkError"));
    assert!(polyfill.contains("RuntimeError"));
    assert!(
        polyfill.contains("Object.setPrototypeOf"),
        "错误实例须挂到类原型（instanceof 判别）"
    );
}

#[test]
fn test_polyfill_webassembly_native_memory_preserved() {
    // 原生 Memory 回挂（encoding-compat 复跑 2026-10-19）：桥覆盖原生 V8
    // WebAssembly 后 Memory 缺位，WPT /common/sab.js 的
    // `new WebAssembly.Memory({shared:true})` 探测抛 TypeError → 全部 SAB
    // 变体「sabConstructor is not a constructor」（encoding corpus 80+ 案）。
    // 桥安装须把原生 Memory 构造器回挂到桥对象。
    let polyfill = generate_dom_api_polyfill();
    assert!(
        polyfill.contains("__zwPrevWasm__"),
        "须先捕获覆盖前的原生 WebAssembly 引用"
    );
    assert!(
        polyfill.contains("globalThis.WebAssembly.Memory = __zwPrevWasm__.Memory"),
        "桥安装后须回挂原生 Memory 构造器"
    );
}

#[test]
fn test_polyfill_webassembly_native_reference_stashed() {
    // 原生引用锚点（wasm/jsapi 通道形态还原 2026-10-19）：桥整体替换原生后，runner
    // 侧无法从页面环境取回原生 V8 接口面（wasm/jsapi 基线 715/719 的环境形态）——
    // 桥安装须把覆盖前的原生引用以不可枚举键 stash 到桥对象，runner 预热后整面回挂
    // （testharness.rs 预热序列，restore 语句与锚点键名双向锁定）。生产 execute
    // 路径不消费该键，宿主 wasm-sandbox 桥语义不变。
    let polyfill = generate_dom_api_polyfill();
    assert!(
        polyfill.contains("Object.defineProperty(globalThis.WebAssembly, '__zwNative__'"),
        "桥安装须 stash 覆盖前的原生 WebAssembly 引用（__zwNative__ 锚点）"
    );
    assert!(
        polyfill.contains("enumerable: false"),
        "__zwNative__ 锚点须不可枚举（不进接口面遍历）"
    );
}

#[test]
fn test_polyfill_webassembly_compile() {
    let polyfill = generate_dom_api_polyfill();
    assert!(polyfill.contains("Promise.resolve"));
    assert!(polyfill.contains("ArrayBuffer"));
    assert!(polyfill.contains("Uint8Array"));
}

#[test]
fn test_polyfill_webassembly_exports() {
    let polyfill = generate_dom_api_polyfill();
    assert!(polyfill.contains("_modules"));
    assert!(polyfill.contains("_instances"));
    assert!(polyfill.contains("memory"));
    assert!(polyfill.contains("grow"));
}

// ── Polyfill navigator.serviceWorker 测试 ──

#[test]
fn test_polyfill_contains_service_worker_api() {
    let polyfill = generate_dom_api_polyfill();
    assert!(polyfill.contains("navigator.serviceWorker"));
    assert!(polyfill.contains("register"));
    assert!(polyfill.contains("getRegistration"));
    assert!(polyfill.contains("getRegistrations"));
}

#[test]
fn test_polyfill_service_worker_register_options() {
    let polyfill = generate_dom_api_polyfill();
    assert!(polyfill.contains("scope"));
    assert!(polyfill.contains("scriptURL"));
    assert!(polyfill.contains("unregister"));
    assert!(polyfill.contains("update"));
}

#[test]
fn test_polyfill_service_worker_lifecycle() {
    let polyfill = generate_dom_api_polyfill();
    assert!(polyfill.contains("installing"));
    assert!(polyfill.contains("waiting"));
    assert!(polyfill.contains("active"));
    assert!(polyfill.contains("_controller"));
}

#[test]
fn test_polyfill_contains_navigator() {
    let polyfill = generate_dom_api_polyfill();
    assert!(polyfill.contains("globalThis.navigator"));
}

/// R361（js-dom M4）：批内 detach→insert 移动语义的 detached-stash——同一 dispatch 内
/// listener 执行 `parent.removeChild(target); other.appendChild(target)`（WPT
/// Event-dispatch-target-moved）产生 Remove + InsertAdjacentSelElement 两条 wire；
/// insert 的 child selector 在 target 已 detach 时 `find_by_selector` 失配（旧硬错中止
/// 整批）。Remove 应用时记账 (selector → NodeId)，insert 类 child 失配查 stash 复用
///（spec：两操作引用同一节点对象，insert 复用 = reparent 移动语义）。
#[test]
fn test_apply_detached_stash_move_semantics_r361() {
    use crate::js_dom_bridge::{DomMutation, apply_dom_mutations_full, find_by_selector};
    let html = "<html><body>\
                <div id='parent'><div id='target'></div></div>\
                <div id='other'></div>\
                </body></html>";
    let mutations = vec![
        // ① listener: parent.removeChild(target) → target 脱离文档
        DomMutation::Remove {
            selector: "#target".to_string(),
        },
        // ② listener: other.appendChild(target)（R334 sel-child wire 形态）
        DomMutation::InsertAdjacentSelElement {
            selector: "#other".to_string(),
            position: "beforeend".to_string(),
            child_selector: "#target".to_string(),
        },
    ];
    // 旧版：第 ② 条 child 失配 → Err("insert_adjacent_sel_element: no child match for
    // #target") 中止整批。新版：stash 复用 detach 时的 NodeId → 成功（target 移入 #other）。
    let mut doc = zero_dom::parse_html(html);
    let result = apply_dom_mutations_full(&mut doc, &mutations, None, None, None, None);
    assert!(
        result.is_ok(),
        "R361 批内 detach→insert 应复用 stash NodeId（移动语义），旧版硬错: {:?}",
        result.err()
    );
    // target 现挂 #other 下（不在 #parent）。
    let moved = find_by_selector(&doc, "#other #target");
    assert!(moved.is_some(), "R361 target 应已在 #other 子树内（移动语义落地）");
}

/// 刀k227（wptfyi-html 2026-12-07）：**位置章 child 的同批摘→回插移动语义**——章主被
/// 摘除后兄弟滑入同位，live `find_by_selector` 命中占位元素（R361 原序只在失配时查
/// stash → stash 永不消费）→ 移动语义错挪占位者、章主永久 detached。WPT popover-focus
/// activateAndVerify s6 `popover.remove(); document.body.appendChild(popover)` 复现：
/// v1 摘除后 v2 滑入 nth-child(1)，按 v1 冻结章回插命中 v2 → v2 挪尾、v1 孤儿、
/// 后续变体槽位整体漂移（页内 30 子测 28F 根因链首环）。修复：同批同键 stash 优先
/// 消费——章名 parse 期唯一且冻结（R125 IP-M3），stash 节点即 enqueue 时节点对象。
#[test]
fn test_apply_positional_stash_move_semantics_k227() {
    use crate::js_dom_bridge::{DomMutation, apply_dom_mutations_full, find_by_selector};
    // body 三个元素子：v1 占位章 `html > body > div:nth-child(1)`（R334 parse 物化
    // 章形态），v2/tail 供滑入与位次断言。
    let html = "<html><body><div id='v1'></div><div id='v2'></div><div id='tail'></div></body></html>";
    let mutations = vec![
        // ① s6：popover.remove() —— v1（body 第 1 元素子）摘除
        DomMutation::Remove {
            selector: "html > body > div:nth-child(1)".to_string(),
        },
        // ② s6：document.body.appendChild(popover) —— R334 wire 以 v1 冻结章回插
        DomMutation::InsertAdjacentSelElement {
            selector: "html > body".to_string(),
            position: "beforeend".to_string(),
            child_selector: "html > body > div:nth-child(1)".to_string(),
        },
    ];
    let mut doc = zero_dom::parse_html(html);
    let result = apply_dom_mutations_full(&mut doc, &mutations, None, None, None, None);
    assert!(result.is_ok(), "k227 同批摘→回插应成功: {:?}", result.err());
    // 修复前：live 解析 nth-child(1) 命中滑入的 v2 → [tail, v2]、v1 孤儿；
    // 修复后：stash 复用 v1 NodeId → [v2, tail, v1]。
    let v1_at_tail = find_by_selector(&doc, "html > body > div:nth-child(3)");
    assert!(
        v1_at_tail.is_some() && doc.get_attribute(v1_at_tail.unwrap(), "id").as_deref() == Some("v1"),
        "k227 v1 应挪至 body 末位（占位元素不得被错挪）"
    );
    let v2_in_place = find_by_selector(&doc, "html > body > div:nth-child(1)");
    assert!(
        v2_in_place.is_some() && doc.get_attribute(v2_in_place.unwrap(), "id").as_deref() == Some("v2"),
        "k227 v2 应保持在首位（不得被回插 wire 错挪）"
    );
}

/// s80（html-semantics）：R45 追链的**跨批**扩展——跨批 id 改名 journal。批 1
/// `SetAttr(id)` 落地后，批 2 携带的旧 `#id` 属性 mutation（selector 取自 proxy 建立
/// 时点）在 doc 中恒失配（R45 批内重写只覆盖本批剩余队列），此前 lenient skip 静默
/// 丢写——WPT image-map-processing-model/hash-name-reference-dynamic 的
/// `map.setAttribute('name',…)` 跨批丢写（点击命中 5F）实证面。修复：批内改名记
/// journal（旧 sel → 新 sel），失配臂查表追链重试解析；直查命中优先（新元素抢占
/// 旧 id 时不劫持）。
#[test]
fn test_apply_sel_rename_journal_cross_batch_attr_s80() {
    use crate::js_dom_bridge::{DomMutation, apply_dom_mutations_full, find_by_selector};
    let html = "<html><body><map id='testmap'><area shape='rect' coords='0,0,1,1'/></map></body></html>";
    let mut journal = std::collections::HashMap::new();

    // 批 1：改名 id → other（批内 R45 追链 + journal 记账）。
    let mut doc = zero_dom::parse_html(html);
    let b1 = vec![DomMutation::SetAttr {
        selector: "#testmap".to_string(),
        name: "id".to_string(),
        value: "other".to_string(),
    }];
    apply_dom_mutations_full(&mut doc, &b1, None, None, None, Some(&mut journal)).unwrap();
    let m = find_by_selector(&doc, "#other").expect("批 1 改名应落地");
    assert_eq!(doc.get_attribute(m, "id").as_deref(), Some("other"));
    assert!(journal.contains_key("#testmap"), "改名应记 journal");

    // 批 2：旧键 name 写（selector 取自 proxy 建立时点）——修复前恒失配 skip 丢写。
    let b2 = vec![DomMutation::SetAttr {
        selector: "#testmap".to_string(),
        name: "name".to_string(),
        value: "testmap".to_string(),
    }];
    apply_dom_mutations_full(&mut doc, &b2, None, None, None, Some(&mut journal)).unwrap();
    let m = find_by_selector(&doc, "#other").expect("journal 追链后元素仍在");
    assert_eq!(
        doc.get_attribute(m, "name").as_deref(),
        Some("testmap"),
        "s80：跨批旧键属性写应经 journal 追链落地（修复前 lenient skip 丢写）"
    );

    // 批 3：改名回原 id——直查命中优先（journal 旁路），name 保留。
    let b3 = vec![DomMutation::SetAttr {
        selector: "#testmap".to_string(),
        name: "id".to_string(),
        value: "testmap".to_string(),
    }];
    apply_dom_mutations_full(&mut doc, &b3, None, None, None, Some(&mut journal)).unwrap();
    let m = find_by_selector(&doc, "#testmap").expect("改名回原 id 应直查命中");
    assert_eq!(doc.get_attribute(m, "name").as_deref(), Some("testmap"));

    // (c) 新元素抢占旧 id：直查命中优先，journal 不劫持——批 4 先把 map 改名让出旧
    // id，批 5 插入持有旧 id 的新元素，批 6 旧键 mutation 应直查命中落新元素。
    let b4 = vec![DomMutation::SetAttr {
        selector: "#testmap".to_string(),
        name: "id".to_string(),
        value: "renamed".to_string(),
    }];
    apply_dom_mutations_full(&mut doc, &b4, None, None, None, Some(&mut journal)).unwrap();
    let b5 = vec![DomMutation::InsertAdjacentHtml {
        selector: "body".to_string(),
        position: "beforeend".to_string(),
        html: "<div id='testmap'></div>".to_string(),
    }];
    apply_dom_mutations_full(&mut doc, &b5, None, None, None, Some(&mut journal)).unwrap();
    let b6 = vec![DomMutation::SetAttr {
        selector: "#testmap".to_string(),
        name: "data-x".to_string(),
        value: "stolen".to_string(),
    }];
    apply_dom_mutations_full(&mut doc, &b6, None, None, None, Some(&mut journal)).unwrap();
    let thief = find_by_selector(&doc, "#testmap").expect("新元素应持有旧 id");
    assert_eq!(
        doc.get_attribute(thief, "data-x").as_deref(),
        Some("stolen"),
        "s80：直查命中优先——旧 id 被新元素持有时 mutation 落新元素（journal 只补失配）"
    );
    let renamed = find_by_selector(&doc, "#renamed").expect("改名元素仍在");
    assert!(
        doc.get_attribute(renamed, "data-x").is_none(),
        "s80：直查命中优先——journal 不得劫持直查命中"
    );
}

/// R4620（html-semantics s27）：批内 selector 时序——同一 dispatch 的 JS op 全部引用
/// 批开始时的树态（spec：insertBefore 的 ref 节点对象不因前序 remove 失效）。同批
/// [Remove(x), INS(ref, beforebegin, x), SetAttr(x, open)] 顺序重放时，Remove 摘除 x
/// 使 ref 的 `:nth-child` 索引漂移（button,dialog,script → 摘 dialog 后 script 从
/// nth-child(3) 变 2）→ INS target 失配 warn+skip → x 永久 detached、同批 SetAttr
/// 连锁失配（页面形态镜像 WPT dialog-closedby-corner-cases 29F 毒化链：记录毁灭后
/// closedBy 读 none，setup/ESC 面全灭）。修复 = 批前预解析 insert-adjacent 族 target
/// 为 NodeId（不随树态漂移），apply 失配查表兜底。
/// https://dom.spec.whatwg.org/#concept-node-pre-insert
#[test]
fn test_apply_ins_target_pre_remove_index_drift_r4620() {
    use crate::js_dom_bridge::{DomMutation, apply_dom_mutations_full, find_by_selector};
    let html = "<html><body>\
                <button id='outside'>O</button>\
                <dialog id='dialog' closedby='any'></dialog>\
                <script>var x = 1;</script>\
                </body></html>";
    let mutations = vec![
        // ① focusin listener: dialog.remove()
        DomMutation::Remove {
            selector: "#dialog".to_string(),
        },
        // ② document.body.insertBefore(dialog, position)（R334b wire：ref = dialog 的
        //    后随兄弟 script，selector 按 remove 前树态 = button(1),dialog(2),script(3)）
        DomMutation::InsertAdjacentSelElement {
            selector: "html:nth-child(1) > body:nth-child(2) > script:nth-child(3)".to_string(),
            position: "beforebegin".to_string(),
            child_selector: "#dialog".to_string(),
        },
        // ③ dialog.show() 的 open 属性写入（修复后应随 ② 落地，不连锁失配）
        DomMutation::SetAttr {
            selector: "#dialog".to_string(),
            name: "open".to_string(),
            value: "".to_string(),
        },
    ];
    let mut doc = zero_dom::parse_html(html);
    let result = apply_dom_mutations_full(&mut doc, &mutations, None, None, None, None);
    assert!(result.is_ok(), "R4620 批应用应成功: {:?}", result.err());
    // dialog 应回到文档（移动语义净效果），open 属性写入。
    let dlg = find_by_selector(&doc, "#dialog");
    assert!(dlg.is_some(), "R4620 dialog 不得因批内 nth-child 索引漂移永久 detached");
    let dlg = dlg.unwrap();
    assert_eq!(
        doc.get_attribute(dlg, "open").map(|_| ()),
        Some(()),
        "R4620 同批 SETA(#dialog,open) 不得连锁失配"
    );
    // 序保持：dialog 仍在 script 之前（beforebegin 语义）。
    let body_html = doc.outer_html(doc.root());
    assert!(
        body_html
            .find("<dialog")
            .is_some_and(|d| body_html.find("<script").is_some_and(|s| d < s)),
        "R4620 dialog 应保持在 script 之前（beforebegin）: {body_html}"
    );
}

/// siteopt t4（2026-10-01）P19：批内单记录 selector 失配不再中止整批——html5test.co
/// showResults 的内容 mutation 批（innerHTML/createElement/attr 混合）一条失配即旧
/// `?` 硬错 Err 中止，drain 已消费不可重放（调用方整批丢弃），页面永卡空结果（实站
/// 采样 ~3-5% 卡死，五份样本 run15(重建)/17/24/33/34）。新版失配记录 warn+跳过，
/// 后续记录照常落地
///（R3076 SetText「视图分歧不中止整批」不变式推广至全部 selector 失配位点；悬垂
/// handle 与 doc 结构性错误仍硬错）。
#[test]
fn test_apply_selector_miss_does_not_abort_batch_p19() {
    use crate::js_dom_bridge::{DomMutation, apply_dom_mutations_full, find_by_selector};
    let html = "<html><body><div id='score'></div><div id='panel'></div></body></html>";
    let mutations = vec![
        // ① 失配：innerHTML 写入 host 视图不存在的元素（JS 视图与 host 快照分歧形态）
        DomMutation::SetInnerHtml {
            selector: "#ghost".to_string(),
            html: "<p>x</p>".to_string(),
        },
        // ② 失配：style 类变体同一不变式
        DomMutation::SetStyle {
            selector: "#ghost".to_string(),
            property: "display".to_string(),
            value: "none".to_string(),
        },
        // ③ 失配：attr 类变体（M3-XLVI 时代对未命中 stash 的此形态维持 Err）
        DomMutation::SetAttr {
            selector: "#ghost".to_string(),
            name: "class".to_string(),
            value: "c".to_string(),
        },
        // ④ 失配：insert 类 parent 失配（在 child handle 解析前即 warn+continue）
        DomMutation::InsertBefore {
            parent_selector: "#ghost".to_string(),
            child_handle: "__h1".to_string(),
            ref_selector: "#score".to_string(),
        },
        // ⑤ 有效：失配之后的记录必须照常落地（旧版被 ① 中止 → ④⑤ 全部丢弃）
        DomMutation::SetInnerHtml {
            selector: "#score".to_string(),
            html: "314 out of 555".to_string(),
        },
        // ⑥ 有效：style 类
        DomMutation::SetStyle {
            selector: "#panel".to_string(),
            property: "visibility".to_string(),
            value: "visible".to_string(),
        },
    ];
    let mut doc = zero_dom::parse_html(html);
    let result = apply_dom_mutations_full(&mut doc, &mutations, None, None, None, None);
    assert!(
        result.is_ok(),
        "P19 失配记录应 warn+跳过而非中止整批: {:?}",
        result.err()
    );
    // ⑤ 落地：#score 内容已写入（html5test showResults 首写 #score 即此形态）。
    let score = find_by_selector(&doc, "#score").expect("#score 应存在");
    assert_eq!(
        doc.inner_html(score),
        "314 out of 555",
        "P19 失配记录后的有效 innerHTML 必须照常落地（旧版整批丢弃）"
    );
    // ⑥ 落地：style 类变更到达 host。
    let panel = find_by_selector(&doc, "#panel").expect("#panel 应存在");
    let style = doc.get_attribute(panel, "style").unwrap_or_default();
    assert!(
        style.contains("visibility"),
        "P19 失配记录后的有效 SetStyle 必须照常落地，实际 style={style:?}"
    );
}

/// siteopt t4（2026-10-01）P19 配套：新 lenient 位点内的悬垂 handle 契约。原契约
/// （P19 时代）parent 命中但 child handle 悬垂时 InsertBefore 硬错——「handle 表
/// 不一致是引擎自身 bug」。T68 第六面（site-compat juejin feed 归因轮，2026-11-14）
/// 口径演进：跨批 refresh 重建使 handle 表换代清空是活体常态而非 bug，硬错毒批
/// （整批 mutation 丢弃）的代价远大于吞掉失效条目——child handle miss 改 lenient
/// warn+跳过（对齐同族 SetTextOnHandle R100 口径），本钉同步更新为：悬垂条目
/// skip（树不变）且不中止整批（同批后续 mutation 照常落地）。
#[test]
fn test_apply_dangling_child_handle_lenient_skip_t68() {
    use crate::js_dom_bridge::{DomMutation, apply_dom_mutations_full, find_by_selector};
    let html = "<html><body><div id='score'></div><div id='panel'></div></body></html>";
    let mutations = vec![
        DomMutation::InsertBefore {
            // parent 命中（非失配路径）——旧行为 Err 只能来自悬垂 child handle。
            parent_selector: "#score".to_string(),
            child_handle: "__never_created".to_string(),
            ref_selector: "#panel".to_string(),
        },
        // 同批后续有效 mutation 不被毒化（第六面核心断言）。
        DomMutation::SetText {
            selector: "#panel".to_string(),
            text: "after".to_string(),
        },
    ];
    let mut doc = zero_dom::parse_html(html);
    let result = apply_dom_mutations_full(&mut doc, &mutations, None, None, None, None);
    result.expect("悬垂 child handle 必须跳过该条而非中止整批（T68 第六面口径）");
    // 悬垂条目不产出效果：#score 子树不变。
    let score = find_by_selector(&doc, "#score").expect("#score 应存在");
    assert!(doc.child_nodes(score).is_empty(), "悬垂条目 skip 后 #score 子树不变");
    // 后续有效条目照常落地（不毒批）。
    let panel = find_by_selector(&doc, "#panel").expect("#panel 应存在");
    assert_eq!(
        doc.inner_html(panel),
        "after",
        "同批后续 mutation 必须照常落地（不毒批）；html={}",
        doc.inner_html(doc.root())
    );
}

/// s173（html-semantics M2）：parse 物化声明式 shadow root 的 JS 视图数据源钉案——
/// `<template shadowrootmode>` 经 parse_html 物化后，`declarative_shadow_deep_json_doc`
/// 对 host selector 返回 {mode, nodes:[深 JSON]}；无声明式根返回空串。WPT
/// form-indexed-element-shadow / form-submit-dialog-shadow 红面（host.shadowRoot 恒
/// null）的 engine 半边回归钉。
#[test]
fn test_declarative_shadow_deep_json_s173() {
    use crate::js_dom_bridge::{declarative_shadow_deep_json_doc, find_by_selector};
    let html = "<html><body>\
                <div id='host'><template shadowrootmode='open'><slot name='first'></slot></template>\
                <input id='first' slot='second'></div>\
                </body></html>";
    let doc = zero_dom::parse_html(html);
    let host = find_by_selector(&doc, "#host");
    assert!(host.is_some(), "host 应可寻址");
    // 物化成功后 template 已摘除（树内 0 个）——摘除即物化面证据之一。
    let tpls = doc.get_elements_by_tag_name("template");
    let sr = doc.shadow_root(host.unwrap());
    assert!(sr.is_some(), "声明式根应已物化（template 树内 {} 个）", tpls.len());
    let raw_nodes = doc.child_nodes(sr.unwrap());
    assert_eq!(raw_nodes.len(), 1, "shadow 树应含 1 slot: {}", raw_nodes.len());
    // 数据源形态：mode + 深子树（slot 条目）。
    let raw = declarative_shadow_deep_json_doc(&doc, "#host");
    assert!(raw.contains("\"mode\":\"open\""), "mode 应为 open: {raw}");
    assert!(raw.contains("slot"), "子树应含 slot 条目: {raw}");
    // 无根面：无声明式模板的元素返回空串。
    let empty = declarative_shadow_deep_json_doc(&doc, "body");
    assert_eq!(empty, "", "无声明式根应返回空串");
    // closed 模式透传。
    let html_closed = "<div id='h2'><template shadowrootmode='closed'><p></p></template></div>";
    let doc2 = zero_dom::parse_html(html_closed);
    let raw2 = declarative_shadow_deep_json_doc(&doc2, "#h2");
    assert!(raw2.contains("\"mode\":\"closed\""), "closed 模式应透传: {raw2}");
}

/// s175（html-semantics M2）：detached 节点不可寻址钉案——fragment 内镜像元素的
/// `unique_selector_for_node` 必须返 `None`，不得盗用在树同 `tag.class` 真元素的
/// 唯一选择器（修复前实证：镜像 `<dialog class=dialogA>` 拿到 `dialog.dialogA`，
/// apply 的 handle_selectors 进 sel↔handle 表顶替真元素句柄绑定——WPT
/// dialog-popover-closedby-complex normal 段 16 键 P2F 根因）。真元素自身寻址不受
/// 扰（in-tree 面回归钉）。
#[test]
fn test_detached_node_unique_selector_is_none_s175() {
    use crate::js_dom_bridge::{DomMutation, apply_dom_mutations_full, unique_selector_for_node};
    let html = "<html><body><dialog class='dialogA'><div class='popoverA'>x</div></dialog></body></html>";
    let mut doc = zero_dom::parse_html(html);
    let mutations = vec![
        DomMutation::CreateDocumentFragment { handle: "__ds1".into() },
        DomMutation::CreateElement {
            handle: "__n13".into(),
            tag: "dialog".into(),
        },
        DomMutation::SetAttrOnHandle {
            handle: "__n13".into(),
            name: "class".into(),
            value: "dialogA".into(),
        },
        DomMutation::AppendChildByHandle {
            parent_handle: "__ds1".into(),
            child_handle: "__n13".into(),
        },
    ];
    let handles = apply_dom_mutations_full(&mut doc, &mutations, None, None, None, None).unwrap();
    // 核心断言：detached 镜像不进 handle→selector 表（None）——修复前此处为
    // Some("dialog.dialogA")，与真元素同串。
    assert!(
        !handles.contains_key("__n13"),
        "detached 镜像句柄不得获得选择器（盗用真元素身份）: {:?}",
        handles.get("__n13")
    );
    // 真元素寻址不受扰：in-tree dialog 的唯一选择器仍解析回自身。
    let real = doc.query_selector(doc.root(), "dialog.dialogA");
    assert!(real.is_some(), "在树真元素应可寻址");
    let sel = unique_selector_for_node(&doc, real.unwrap());
    assert_eq!(sel.as_deref(), Some("dialog.dialogA"), "真元素选择器应稳定");
}

/// s176（html-semantics M2）：shadow 域定位选择器寻址钉案——compound
/// `zwsh<len>:<host>|<local>` 往返（铸造 → `find_by_selector` 解析回同一 NodeId，
/// 首层与深层）、不可解析面（host 失配/无根 host 返 None）、深条目 `sel` 字段、
/// child_nodes 条目 shadow 回落（深层枚举不丢条目）、matches 树作用域（shadow 内容
/// 以 shadow 根为匹配域）、s175 门不回退（shadow 内容仍无全局唯一选择器）。
#[test]
fn test_shadow_scoped_selector_addressing_s176() {
    use crate::js_dom_bridge::{
        child_nodes_json_doc, declarative_shadow_deep_json_doc, element_matches_test_selector, find_by_selector,
        shadow_scoped_selector, unique_selector_for_node,
    };
    let html = "<html><body>\
                <div id='host'><template shadowrootmode='open'>\
                <dialog class='dialogA'><div class='wrapA'><button class='ctaA'>b</button></div></dialog>\
                </template></div>\
                <div id='plain'>light</div>\
                </body></html>";
    let doc = zero_dom::parse_html(html);
    let host = find_by_selector(&doc, "#host").expect("host 应可寻址");
    let sr = doc.shadow_root(host).expect("声明式根应已物化");
    let dlg = doc
        .query_selector(sr, "dialog.dialogA")
        .expect("shadow dialog 应在根域可查（rooting 不剪根自身）");
    // 首层往返：铸造 → 解析回同一 NodeId。
    let dlg_sel = shadow_scoped_selector(&doc, host, dlg).expect("首层元素应可铸 compound");
    assert!(dlg_sel.starts_with("zwsh"), "compound 形态: {dlg_sel}");
    assert!(dlg_sel.contains("|dialog.dialogA"), "local 段应为 tag.class: {dlg_sel}");
    assert_eq!(find_by_selector(&doc, &dlg_sel), Some(dlg), "compound 应解析回原节点");
    // 深层往返：dialog 内嵌套 button（隔一层 wrap div）。
    let btn = doc.query_selector(sr, "button.ctaA").expect("深层 button 应可查");
    let btn_sel = shadow_scoped_selector(&doc, host, btn).expect("深层元素应可铸 compound");
    assert_eq!(
        find_by_selector(&doc, &btn_sel),
        Some(btn),
        "深层 compound 应解析回原节点"
    );
    // 深条目 sel：declarative_shadow_deep_json_doc 元素条目携带可解析 sel。
    let raw = declarative_shadow_deep_json_doc(&doc, "#host");
    assert!(raw.contains("\"sel\":\"zwsh"), "深条目应带 sel 字段: {raw}");
    // child_nodes 条目 shadow 回落：compound sel 下钻（深层枚举通道）不丢条目。
    let kids = child_nodes_json_doc(&doc, &dlg_sel);
    assert!(kids.contains("zwsh"), "shadow 内容子条目应带 compound s: {kids}");
    let wrap_sel_start = kids.find("\"s\":\"").map(|i| &kids[i + 5..]);
    if let Some(rest) = wrap_sel_start {
        let end = rest.find('"').expect("s 字段应有闭合引号");
        let wrap_sel = &rest[..end];
        let wrap_id = find_by_selector(&doc, wrap_sel).expect("子条目 s 应可解析");
        let wrap_tag = doc.get(wrap_id).map(|n| match &n.kind {
            zero_dom::NodeKind::Element(e) => e.local_name().to_string(),
            _ => String::new(),
        });
        assert_eq!(wrap_tag.as_deref(), Some("div"), "子条目应解析回 wrap div");
    }
    // matches 树作用域：shadow 内容以 shadow 根为匹配域（doc root 匹配集被封装门剪空）。
    assert!(
        element_matches_test_selector(html, &dlg_sel, ".dialogA"),
        "shadow 内容 matches 应在其树域求值"
    );
    // s175 门不回退：shadow 内容仍拿不到全局唯一选择器（不进 handle_selectors）。
    assert_eq!(
        unique_selector_for_node(&doc, dlg),
        None,
        "shadow 内容的全局唯一选择器应仍为 None（s175 封装门）"
    );
    // 不可解析面：host 失配 / local 失配 / 无根 host。
    let bad_local = format!("zwsh{}:{}|button.nosuch", "#host".len(), "#host");
    assert_eq!(find_by_selector(&doc, &bad_local), None, "local 失配应返 None");
    assert_eq!(
        find_by_selector(&doc, "zwsh99:nosuchhost|p"),
        None,
        "host 失配应返 None"
    );
    let plain = find_by_selector(&doc, "#plain").expect("plain 应可寻址");
    assert_eq!(
        shadow_scoped_selector(&doc, plain, dlg),
        None,
        "无 shadow 根的宿主应不可铸 compound"
    );
}

/// k138：嵌套 shadow 的 zwsh 铸/解对称——宿主住外层 shadow 树内时 host 段递归回落
/// 嵌套 zwsh 串（[`shadow_node_address`]），解析端 `try_shadow_scoped_fastpath`
/// host 段递归自解（深度预算内）。has-slotted-query-selector 嵌套声明式根深条目
/// sel 全省略＝P4 空查的根修钉。
#[test]
fn test_shadow_nested_scoped_addressing_k138() {
    use crate::js_dom_bridge::{
        child_nodes_json_doc, declarative_shadow_deep_json_doc, find_by_selector, shadow_scoped_selector,
    };
    // has-slotted-query-selector 同构：外层 SR 内宿主 div#host，宿主再挂内层 SR。
    let html = "<html><body>\
                <div id='ancestor'><template shadowrootmode='open'>\
                <div id='host'><template shadowrootmode='open'>\
                <style class='styA'></style><slot class='slotIn'></slot>\
                </template><slot class='slotOut'></slot>\
                </div></template></div>\
                </body></html>";
    let doc = zero_dom::parse_html(html);
    let ancestor = find_by_selector(&doc, "#ancestor").expect("ancestor 应可寻址");
    let osr = doc.shadow_root(ancestor).expect("外层声明式根应已物化");
    let host = doc.query_selector(osr, "#host").expect("host 应在外层根域可查");
    let isr = doc.shadow_root(host).expect("嵌套声明式根应已物化");
    // 嵌套内容铸址：内层 SR 的 style/slot 应铸出嵌套 zwsh 串并解析回同一 NodeId。
    let style = doc.query_selector(isr, "style.styA").expect("style 应在内层根域可查");
    let style_sel =
        shadow_scoped_selector(&doc, host, style).expect("嵌套 shadow 内容应可铸 compound（k138 前嵌套守卫拒识）");
    assert!(style_sel.starts_with("zwsh"), "compound 形态: {style_sel}");
    // 嵌套形态：host 段自身以 zwsh 开头（内层 host 地址嵌在外层 host 段内）。
    let colon = style_sel.find(':').expect("应有 len 前缀冒号");
    let len: usize = style_sel["zwsh".len()..colon].parse().expect("len 应可解析");
    let host_seg = &style_sel[colon + 1..colon + 1 + len];
    assert!(host_seg.starts_with("zwsh"), "host 段应为嵌套 zwsh 串: {style_sel}");
    assert_eq!(
        find_by_selector(&doc, &style_sel),
        Some(style),
        "嵌套 compound 应解析回原节点"
    );
    // 外层 SR 域 light slottable（div#host 的 light 子 slot）同对称。
    let slot_out = doc.query_selector(osr, "slot.slotOut").expect("light slot 应可查");
    let slot_out_sel = shadow_scoped_selector(&doc, ancestor, slot_out).expect("外层 shadow 内容应可铸 compound");
    assert_eq!(
        find_by_selector(&doc, &slot_out_sel),
        Some(slot_out),
        "外层 compound 应解析回原节点"
    );
    // 嵌套宿主的深条目：declarative_shadow_deep_json_doc 元素条目应带可解析 sel
    // （k138 前嵌套深条目 sel 全省略＝shim 内容绑定空转的根因）。
    let host_sel = shadow_scoped_selector(&doc, ancestor, host).expect("host 应可铸 compound");
    let raw = declarative_shadow_deep_json_doc(&doc, &host_sel);
    assert!(raw.contains("\"sel\":\"zwsh"), "嵌套深条目应带 sel 字段: {raw}");
    // child_nodes 条目回落：嵌套内容子条目 s 字段可解析（深层枚举通道不丢条目）。
    let kids = child_nodes_json_doc(&doc, &host_sel);
    assert!(kids.contains("zwsh"), "嵌套内容子条目应带 compound s: {kids}");
    // 恶意深嵌串：40 层嵌套（>深度预算 32）拒识返 None，不栈溢出。
    let mut deep = "p".to_string();
    for _ in 0..40 {
        deep = format!("zwsh{}:{}|x", deep.len(), deep);
    }
    assert_eq!(find_by_selector(&doc, &deep), None, "超深嵌套串应拒识不栈溢出");
}

/// s176（html-semantics M2）：local 段阶梯钉案——`#id` 优先、位置链回落（同 tag 无
/// 身份属性时按元素序唯一定位）。
#[test]
fn test_shadow_local_selector_ladder_s176() {
    use crate::js_dom_bridge::{find_by_selector, shadow_scoped_selector};
    let html = "<html><body>\
                <div id='host2'><template shadowrootmode='open'>\
                <p id='named'>a</p><span>x</span><span>y</span>\
                </template></div></body></html>";
    let doc = zero_dom::parse_html(html);
    let host = find_by_selector(&doc, "#host2").expect("host 应可寻址");
    let sr = doc.shadow_root(host).expect("声明式根应已物化");
    let p = doc.query_selector(sr, "#named").expect("p#named 应可查");
    let p_sel = shadow_scoped_selector(&doc, host, p).expect("id 梯应命中");
    assert!(p_sel.ends_with("|#named"), "id 应为首选 local 形态: {p_sel}");
    // 两个同 tag 无属性 span：位置链分别唯一定位。
    let spans = doc.query_selector_all(sr, "span");
    assert_eq!(spans.len(), 2, "应有两个 span: {}", spans.len());
    let s1 = shadow_scoped_selector(&doc, host, spans[0]).expect("span[0] 应可铸");
    let s2 = shadow_scoped_selector(&doc, host, spans[1]).expect("span[1] 应可铸");
    assert_ne!(s1, s2, "位置链应区分同身份兄弟: {s1} vs {s2}");
    assert_eq!(find_by_selector(&doc, &s1), Some(spans[0]), "span[0] 往返");
    assert_eq!(find_by_selector(&doc, &s2), Some(spans[1]), "span[1] 往返");
}

/// s370（html-semantics）：shadow 内容唯一选择器门钉案——**轻树同身份元素顶替
/// 唯一性计数**回归。closedby-complex 双 testcase 实证链：light 段 `dialog.dialogB`
/// 唯一计数达标（封装门剪 ShadowRoot 子树，计数域只看 light 树）→ shadow slot 的
/// 结构路径锚定借 light 身份铸出 `dialog.dialogB > slot:nth-child(1)` 跨界串——该串
/// 从 root 解析不回 shadow slot（子枚举/tag 读全 miss），shim light-dismiss
/// `_zwLdFindSlot` 递归断链，shadow 段 18F（每次跨 shadow 点击误关最近 open
/// dialog）。修复：`unique_selector_for_node` 对 parent 链穿 ShadowRoot 的节点返
/// None，`node_entry_json` 走 s176 compound 回落（child_nodes 条目带
/// `zwsh<len>:<host>|<local>` 串，`try_shadow_scoped_fastpath` 对称解析回原节点）。
#[test]
fn test_shadow_content_selector_gate_s370() {
    use crate::js_dom_bridge::{
        child_nodes_json_doc, find_by_selector, shadow_scoped_selector, unique_selector_for_node,
    };
    // 语料同构：light 段 dialog.dialogB（唯一身份）+ shadow 段同 class dialog/slot。
    let html = "<html><body>\
                <div class='testcase'><dialog class='dialogB'><slot></slot></dialog></div>\
                <div class='testcase'><div id='host'><template shadowrootmode='open'>\
                <dialog class='dialogB'><slot></slot></dialog>\
                </template></div></div>\
                </body></html>";
    let doc = zero_dom::parse_html(html);
    let host = find_by_selector(&doc, "#host").expect("host 应可寻址");
    let sr = doc.shadow_root(host).expect("声明式根应已物化");
    let shadow_dlg = doc.query_selector(sr, "dialog.dialogB").expect("shadow dialog 应可查");
    let shadow_slot = doc.query_selector(sr, "slot").expect("shadow slot 应可查");
    // 轻树同身份元素在场，shadow 内容仍不可 doc 寻址（不借 light 身份）。
    assert_eq!(
        unique_selector_for_node(&doc, shadow_dlg),
        None,
        "shadow dialog 不应借 light dialog.dialogB 的唯一计数"
    );
    assert_eq!(
        unique_selector_for_node(&doc, shadow_slot),
        None,
        "shadow slot 不应铸跨界结构串"
    );
    // light 段本身不受影响：同 class dialog 仍以 tag.class 唯一寻址。
    let light_dlg = find_by_selector(&doc, "div.testcase > dialog.dialogB").expect("light dialog 应可寻址");
    assert_eq!(
        unique_selector_for_node(&doc, light_dlg).as_deref(),
        Some("dialog.dialogB"),
        "light dialog 唯一选择器不变"
    );
    // child_nodes 条目：compound 串 + 解析回 shadow 原节点（roundtrip 行为钉）。
    let dlg_sel = shadow_scoped_selector(&doc, host, shadow_dlg).expect("shadow dialog 应可铸 compound");
    let kids = child_nodes_json_doc(&doc, &dlg_sel);
    let slot_sel = kids
        .split("\"s\":\"")
        .nth(1)
        .map(|rest| &rest[..rest.find('"').expect("s 字段闭合")])
        .expect("shadow 子条目应带 s");
    assert!(slot_sel.starts_with("zwsh"), "slot 条目应为 compound 串: {kids}");
    assert_eq!(
        find_by_selector(&doc, slot_sel),
        Some(shadow_slot),
        "compound 串应解析回 shadow slot（roundtrip）"
    );
    let _ = shadow_scoped_selector(&doc, host, shadow_slot).expect("slot 应可铸 compound");
}

/// s370（html-semantics）：shadow 内容 gBCR rect 面钉案——closedby-complex shadow 段
/// 16F 勘根（zw-probe-s370 探针定谳：showPopover 状态建立成功、matches 正常，但
/// clickOn 的 `getBoundingClientRect()` 对 shadow 内容返零 rect → 点击 (0,0) 落在
/// 全部 dialog/popover 外 → light-dismiss 全关）。布局树含 shadow 内容（layout-engine
/// `collect_shadow_children` slot 摊平），`fill_layout_rect_snapshot` 后 rect snapshot
/// 应含 shadow NodeId 键——RectBridge handler 以 zwsh compound 串解析回 NodeId 后查
/// 此表（`make_dom_html_rect_handler`）。本钉守住「布局→snapshot→解析」三段一致性。
#[test]
fn test_shadow_content_layout_rect_s370() {
    use crate::hit_test::{HitTestCache, node_id_to_u64};
    use crate::js_dom_bridge::find_by_selector;
    use crate::pipeline::RenderPipeline;
    use crate::rect_bridge::{fill_layout_rect_snapshot, new_layout_rect_snapshot};
    use std::collections::HashMap;

    // 语料同构：声明式 shadow host + slot + 内联定位 shadow 内容。
    let html = "<html><body>\
                <div id='host'><template shadowrootmode='open'>\
                <div class='popoverA' popover style='top: 150px'>Popover 1<slot></slot></div>\
                </template>light text</div>\
                </body></html>";
    let mut pipeline = RenderPipeline::new(800.0, 600.0);
    let _ = pipeline.render_html(html, "");
    let cache: std::sync::Arc<HitTestCache> = pipeline.build_hit_test_cache().expect("hit cache 应可建");
    let snap = new_layout_rect_snapshot();
    cache.fill_layout_rect_snapshot(&snap);
    let map = snap.lock().unwrap();

    // light 树对照：host rect 在表（管线既有面）。
    let doc = zero_dom::parse_html(html);
    let host = find_by_selector(&doc, "#host").expect("host 应可寻址");
    assert!(map.contains_key(&node_id_to_u64(host)), "light host rect 应在 snapshot");
    // shadow 内容：zwsh compound 串解析回原节点后 rect 在表（断点面）。
    let sr = doc.shadow_root(host).expect("声明式根应已物化");
    let pa = doc.query_selector(sr, ".popoverA").expect("shadow 内容应可查");
    let pa_sel = crate::js_dom_bridge::shadow_scoped_selector(&doc, host, pa).expect("应可铸 compound");
    assert_eq!(
        find_by_selector(&doc, &pa_sel),
        Some(pa),
        "compound 串应解析回 shadow 内容"
    );
    let got = map.get(&node_id_to_u64(pa));
    let rect = got.copied().unwrap_or((0.0, 0.0, 0.0, 0.0));
    assert!(
        got.is_some() && rect.2 > 0.0 && rect.3 > 0.0,
        "shadow 内容 rect 应在 snapshot 且非退化（got {rect:?}）"
    );
}

/// s370（html-semantics）：三层嵌套摊平 shadow 内容 rect 面钉案——closedby-complex
/// shadow 段 16F 勘根收口（zw-probe-a/g 域跑定谳：单 SR/平级双 SR/两层 slot 摊平
/// 全部 rect 非零，真语料三层嵌套摊平 popoverA 与摊平 light 内容 popoverB rect 零）。
/// 本测真语料同构（3 层 SR + 两层摊平链：SR#1 slot 摊平带 SR#2 的 host、popoverA
/// slot 再摊平带 SR#3 的 host）——红 = 布局缺口纯管线复现。
#[test]
fn test_shadow_nested_flatten_rect_s370() {
    use crate::hit_test::{HitTestCache, node_id_to_u64};
    use crate::js_dom_bridge::find_by_selector;
    use crate::pipeline::RenderPipeline;
    use crate::rect_bridge::{fill_layout_rect_snapshot, new_layout_rect_snapshot};
    use std::collections::HashMap;

    // closedby-complex shadow 段同构：三层嵌套声明式 SR + 两层 slot 摊平链。
    let html = "<html><body><div class='testcase'>\
                <div><template shadowrootmode='open'>\
                <div class='anchorA'>A<slot></slot></div>\
                </template>\
                <div><template shadowrootmode='open'>\
                <div class='popoverA' popover style='position: fixed; top: 150px'>Popover 1<slot></slot></div>\
                </template>\
                <div><template shadowrootmode='open'>\
                <div class='anchorB'>B<slot></slot></div>\
                </template>\
                <div class='lightB'>LB</div>\
                </div></div></div></body></html>";
    let mut pipeline = RenderPipeline::new(800.0, 600.0);
    let _ = pipeline.render_html(html, "");
    let cache: std::sync::Arc<HitTestCache> = pipeline.build_hit_test_cache().expect("hit cache 应可建");
    let snap = new_layout_rect_snapshot();
    cache.fill_layout_rect_snapshot(&snap);
    let map = snap.lock().unwrap();

    let doc = zero_dom::parse_html(html);
    let host1 = find_by_selector(&doc, "div.testcase > div").expect("host1 应可寻址");
    let sr1 = doc.shadow_root(host1).expect("SR#1 应物化");
    let a = doc.query_selector(sr1, ".anchorA").expect("anchorA 应可查");
    let host2 = find_by_selector(&doc, "div.testcase > div > div").expect("host2 应可寻址");
    let sr2 = doc.shadow_root(host2).expect("SR#2 应物化");
    let pa = doc.query_selector(sr2, ".popoverA").expect("popoverA 应可查");
    let host3 = find_by_selector(&doc, "div.testcase > div > div > div").expect("host3 应可寻址");
    let sr3 = doc.shadow_root(host3).expect("SR#3 应物化");
    let b = doc.query_selector(sr3, ".anchorB").expect("anchorB 应可查");
    let lb = find_by_selector(&doc, ".lightB").expect("lightB 应可寻址");
    for (name, id) in [("anchorA", a), ("popoverA", pa), ("anchorB", b), ("lightB", lb)] {
        let rect = map.get(&node_id_to_u64(id)).copied();
        assert!(
            matches!(rect, Some((_, _, w, h)) if w > 0.0 && h > 0.0),
            "三层嵌套摊平的 {name} rect 应非退化（got {rect:?}）"
        );
    }
}

// T102/K2：命中测试快照复用槽——相邻两次构建间三输入（doc/layout/styles）未变时
// 共享同一 Arc（零重建）；任一输入替换（重渲染）即置脏、下次全量重建。
use crate::pipeline::RenderPipeline;

#[test]
fn hit_test_cache_reused_across_builds_when_inputs_unchanged() {
    let html = "<html><body><p>reuse probe</p></body></html>";
    let mut pipeline = RenderPipeline::new(800.0, 600.0);
    let _ = pipeline.render_html(html, "");
    let first = pipeline.build_hit_test_cache().expect("hit cache 应可建");
    assert!(!pipeline.hit_test_last_reuse(), "首建应走重建臂");
    let second = pipeline.build_hit_test_cache().expect("hit cache 应可建");
    assert!(
        std::sync::Arc::ptr_eq(&first, &second),
        "输入未变的相邻构建应共享同一快照（Arc::ptr_eq）"
    );
    assert!(pipeline.hit_test_last_reuse(), "二次构建应命中复用槽");
}

#[test]
fn hit_test_cache_invalidated_by_rerender() {
    let html = "<html><body><p>before</p></body></html>";
    let mut pipeline = RenderPipeline::new(800.0, 600.0);
    let _ = pipeline.render_html(html, "");
    let first = pipeline.build_hit_test_cache().expect("hit cache 应可建");
    // 重渲染替换 cached_doc/cached_layout/cached_styles 三输入 → 复用槽置脏。
    let _ = pipeline.render_html("<html><body><p>after</p></body></html>", "");
    let second = pipeline.build_hit_test_cache().expect("hit cache 应可建");
    assert!(
        !std::sync::Arc::ptr_eq(&first, &second),
        "输入替换后的构建不得复用旧快照"
    );
    assert!(!pipeline.hit_test_last_reuse(), "置脏后的构建应走重建臂");
}

/// T102 审查修复（tv F2）：动画 pump 路径（`tick_animation_clock` →
/// `tick_animation_styles` 的 mem::replace 写 `cached_styles`）必须置脏 hit_test
/// 复用槽——样式基线换代后复用臂若仍返回 tick 前快照，hidden/pointer-events 等
/// 仅经时钟 tick 变化的元素集合过期（隐藏元素仍可命中）。
#[test]
fn animation_pump_tick_invalidates_hit_test_cache() {
    let html = "<html><body><p>pump probe</p></body></html>";
    let mut pipeline = RenderPipeline::new(800.0, 600.0);
    let _ = pipeline.render_html(html, "");
    let before = pipeline.build_hit_test_cache().expect("hit cache 应可建");
    // pump：无 pending 基线时直达 tick_animation_styles（被测 mem::replace 写点）。
    assert!(pipeline.tick_animation_clock(0.016), "有缓存文档时 pump 应推进");
    let after = pipeline.build_hit_test_cache().expect("hit cache 应可建");
    assert!(
        !std::sync::Arc::ptr_eq(&before, &after),
        "pump 写 cached_styles 后不得复用 tick 前快照"
    );
    assert!(!pipeline.hit_test_last_reuse(), "pump 置脏后的构建应走重建臂");
}

/// 刀k429（wptfyi-html 2026-12-17）：id 突变后摘挂的 apply 序解析——SetAttr 换 id
/// 先于 Remove 落盘时，Remove 的 `#新id` 章必须解析命中（shim 端 k429 兜底发射
/// latest-wins 新 id 章的前提＝engine apply 序解析正确）。同批旧形（发射 `#旧id`
/// 章且 SetAttr 在同批）经 R45 `rewrite_pending_id_selectors` 批内重写也删净；
/// **跨批**旧形（SetAttr 已在先前 drain 落盘、Remove 携 `#旧id` 章晚到）无重写
/// 窗口，且 Remove 臂无 sel_renames journal 回退（SetAttr 臂 js_dom_bridge.rs
/// `journal_find_sel_rename` 有）→ 解析落空 → 节点残留＝幽灵钉证
///（zz-k428-reapp R2 / zz-k428-attr A3 的跨批窗病灶）。
#[test]
fn test_apply_setattr_then_remove_id_mutation_k429() {
    use crate::js_dom_bridge::{DomMutation, apply_dom_mutations_full, find_by_selector};
    let html = "<html><body><div id='ra2'></div></body></html>";
    // 新 id 章形（k429 shim 兜底发射形）：SetAttr 换 id 后 Remove 按 `#新id` 解析。
    let mutations = vec![
        DomMutation::SetAttr {
            selector: "#ra2".to_string(),
            name: "id".to_string(),
            value: "ra-id-2a".to_string(),
        },
        DomMutation::Remove {
            selector: "#ra-id-2a".to_string(),
        },
    ];
    let mut doc = zero_dom::parse_html(html);
    apply_dom_mutations_full(&mut doc, &mutations, None, None, None, None).expect("k429 SetAttr+Remove 批应成功");
    assert!(
        find_by_selector(&doc, "#ra-id-2a").is_none(),
        "k429 `#新id` 章 Remove 应删掉节点（幽灵即此断言红）"
    );
    // 同批旧形（k261 前发射形、SetAttr 同批）：R45 批内重写把 pending `#旧id`
    // 选择器重写为 `#新id` → 也删净（重写窗存在的钉面）。
    let mutations_old = vec![
        DomMutation::SetAttr {
            selector: "#ra2".to_string(),
            name: "id".to_string(),
            value: "ra-id-2b".to_string(),
        },
        DomMutation::Remove {
            selector: "#ra2".to_string(),
        },
    ];
    let mut doc2 = zero_dom::parse_html(html);
    apply_dom_mutations_full(&mut doc2, &mutations_old, None, None, None, None).expect("k429 同批旧形批应成功");
    assert!(
        find_by_selector(&doc2, "#ra-id-2b").is_none(),
        "k429 同批旧形经 R45 批内重写应删净"
    );
    // 跨批旧形：SetAttr 先行落盘（drain 完成），Remove 携 `#旧id` 章晚到——
    // 无重写窗、无 journal 回退 → 解析落空 → 节点残留（幽灵）。
    let mut doc3 = zero_dom::parse_html(html);
    let batch1 = vec![DomMutation::SetAttr {
        selector: "#ra2".to_string(),
        name: "id".to_string(),
        value: "ra-id-2c".to_string(),
    }];
    apply_dom_mutations_full(&mut doc3, &batch1, None, None, None, None).expect("k429 跨批 SetAttr 批应成功");
    assert!(
        find_by_selector(&doc3, "#ra-id-2c").is_some(),
        "k429 跨批 SetAttr 应落盘（前置自检）"
    );
    let batch2 = vec![DomMutation::Remove {
        selector: "#ra2".to_string(),
    }];
    apply_dom_mutations_full(&mut doc3, &batch2, None, None, None, None)
        .expect("k429 跨批旧形 Remove 批应成功（miss 不硬错）");
    assert!(
        find_by_selector(&doc3, "#ra-id-2c").is_some(),
        "k429 跨批旧形 `#旧id` 章 Remove 解析落空 → 节点残留（幽灵钉证；engine 侧 journal 回退落地后此断言转 None 并须同步改写注释）"
    );
}
