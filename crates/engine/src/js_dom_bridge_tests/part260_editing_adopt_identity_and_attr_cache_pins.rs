// editing 回归常驻钉（2026-12-15）：
// 1) k233 收养身份反向归一：`adopt_frozen_sel_for_fresh` + `_makeProxy` 将 fresh
//    canonical 选择器映射回原冻结 proxy，保障 `child.parentElement === host`；
// 2) 离树节点收养修剪：`adopt_after_apply` 与 `adopt_reanchor_after_reparse` 对已
//    摘离（parent 链不可达 doc.root()）或 reparse 消失的收养绑定全表修剪，防止
//    新一轮 `innerHTML` 创建的同位元素继承陈旧 fresh 选择器（如 `div.preWrap`）；
// 3) `innerHTML` 替换子树清理后代 `_zwPendingByParent` 桶（含非前缀 class/id
//    选择器），防止上一轮编辑追加的子节点幽灵残留在下一轮测试；
// 4) `element_attribute_names_lw_doc` 与 `element_attribute_names_lw` 语义等价（支撑
//    `__zw_attr_names` 复用预解析文档缓存，消除 editing/run 每次调用全量 parse_html）。
// https://dom.spec.whatwg.org/#interface-node
// https://html.spec.whatwg.org/multipage/dynamic-markup-insertion.html#dom-innerhtml

#[test]
fn editing_adopt_reverse_identity_and_detached_pruning() {
    use std::collections::HashMap;
    use std::sync::Mutex;

    adopt_reset_for_new_page();
    let html = "<!doctype html><html><body><div contenteditable><div class=\"preWrap\">abc</div></div></body></html>";
    let mut doc = zero_dom::parse_html(html);

    let host_sel = "div";
    let child_sel = "html:nth-child(1) > body:nth-child(2) > div:nth-child(1) > div:nth-child(1)";
    let q = Mutex::new(Vec::<DomMutation>::new());
    let host_h = adopt_register_sel(&q, host_sel, None);
    let child_h = adopt_register_sel(&q, child_sel, None);
    assert!(!host_h.is_empty());
    assert!(!child_h.is_empty());

    let host_node = find_by_selector(&doc, "html:nth-child(1) > body:nth-child(2) > div:nth-child(1)")
        .expect("host node exists");
    let child_node = find_by_selector(&doc, "div.preWrap").expect("child node exists");

    let mut handles = HashMap::new();
    handles.insert(host_h.clone(), host_node);
    handles.insert(child_h.clone(), child_node);
    let mut hs = HashMap::new();
    hs.insert(
        host_h.clone(),
        "html:nth-child(1) > body:nth-child(2) > div:nth-child(1)".to_string(),
    );
    hs.insert(child_h.clone(), "div.preWrap".to_string());

    adopt_after_apply(&doc, &handles, &hs);
    assert_eq!(
        adopt_fresh_sel_for(host_sel),
        "html:nth-child(1) > body:nth-child(2) > div:nth-child(1)"
    );
    assert_eq!(
        adopt_frozen_sel_for_fresh("html:nth-child(1) > body:nth-child(2) > div:nth-child(1)"),
        host_sel
    );
    assert_eq!(adopt_fresh_sel_for(child_sel), "div.preWrap");
    assert_eq!(adopt_frozen_sel_for_fresh("div.preWrap"), child_sel);

    // 模拟 SetInnerHtml 摘离旧子节点（NodeId 仍在 arena 中但 parent 已断连）。
    doc.remove_child(host_node, child_node).unwrap();
    hs.remove(&child_h);
    adopt_after_apply(&doc, &handles, &hs);

    assert_eq!(
        adopt_fresh_sel_for(child_sel),
        "",
        "detached adopted node must be pruned so new elements at the same position do not inherit stale fresh selector"
    );
    assert_eq!(adopt_frozen_sel_for_fresh("div.preWrap"), "");
    // 仍在文档树上的 host 保持有效。
    assert_eq!(
        adopt_frozen_sel_for_fresh("html:nth-child(1) > body:nth-child(2) > div:nth-child(1)"),
        host_sel
    );

    // reparse 消失（id=None）同样全表修剪。
    adopt_reanchor_after_reparse(&[(host_h, String::new(), None)]);
    assert_eq!(adopt_fresh_sel_for(host_sel), "");
    assert_eq!(
        adopt_frozen_sel_for_fresh("html:nth-child(1) > body:nth-child(2) > div:nth-child(1)"),
        ""
    );
    adopt_reset_for_new_page();
}

#[test]
fn editing_element_attribute_names_lw_doc_matches_html_version() {
    let html = r#"<!doctype html><html><body><div id="tc" data-a="1" class="x"></div></body></html>"#;
    let doc = zero_dom::parse_html(html);
    let muts = vec![
        DomMutation::SetAttr {
            selector: "#tc".to_string(),
            name: "style".to_string(),
            value: "color:red".to_string(),
        },
        DomMutation::RemoveAttr {
            selector: "#tc".to_string(),
            name: "data-a".to_string(),
        },
    ];
    let from_html = element_attribute_names_lw(html, &muts, "#tc");
    let from_doc = element_attribute_names_lw_doc(&doc, &muts, "#tc");
    assert_eq!(from_doc, from_html);
    assert_eq!(from_doc, "id|class|style");
}

#[cfg(feature = "script-runtime")]
#[test]
fn editing_make_proxy_reverse_adopt_identity_preserves_parent_equality() {
    use std::collections::HashMap;
    use std::sync::{Arc, Mutex};
    use zero_script_sandbox::{Sandbox, V8Sandbox};

    adopt_reset_for_new_page();
    let html_str = "<!doctype html><html><body><div contenteditable><div id=\"inner\">abc</div></div></body></html>";
    let dom_html = Arc::new(Mutex::new(html_str.to_string()));
    let mutations = Arc::new(Mutex::new(Vec::<DomMutation>::new()));
    let page_url = Arc::new(Mutex::new("https://example.test/".to_string()));
    let canvas_reg = Arc::new(Mutex::new(CanvasRegistry::default()));

    let mut sandbox = V8Sandbox::with_config(zero_script_sandbox::SandboxConfig {
        persistent_context: true,
        ..Default::default()
    })
    .unwrap();
    register_dom_callbacks(&mut sandbox, &mutations, &dom_html, &page_url, &canvas_reg, None);
    sandbox.execute(generate_js_dom_shim()).unwrap();

    // 模拟 host 在初始唯一 <div> 时以冻结章 "div" 收养，随后插入内层 <div> 使 fresh
    // 漂移为 "html:nth-child(1) > body:nth-child(2) > div:nth-child(1)"。
    let doc = zero_dom::parse_html(html_str);
    let host_node = find_by_selector(&doc, "html:nth-child(1) > body:nth-child(2) > div:nth-child(1)")
        .expect("host node");
    let q = Mutex::new(Vec::<DomMutation>::new());
    let host_h = adopt_register_sel(&q, "div", None);
    let mut handles = HashMap::new();
    handles.insert(host_h.clone(), host_node);
    let mut hs = HashMap::new();
    hs.insert(
        host_h,
        "html:nth-child(1) > body:nth-child(2) > div:nth-child(1)".to_string(),
    );
    adopt_after_apply(&doc, &handles, &hs);

    let out = sandbox
        .execute(
            r#"
            (function() {
              globalThis.__zwAdoptKeys = { "div": 1 };
              var host = document.querySelector("div");
              var inner = document.getElementById("inner");
              return String(inner.parentElement === host) + "|" + String(host.__zwSelector);
            })()
            "#,
        )
        .unwrap();
    assert_eq!(out.value, "true|div");
    adopt_reset_for_new_page();
}
