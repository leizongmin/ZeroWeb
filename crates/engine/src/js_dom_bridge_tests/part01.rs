#[test]
fn test_apply_set_attr_src() {
    let html = "<html><body><img id=\"i\" src=\"old.png\"></body></html>";
    let mutations = vec![DomMutation::SetAttr {
        selector: "#i".into(),
        name: "src".into(),
        value: "new.png".into(),
    }];
    let out = apply_mutations_to_html(html, &mutations).unwrap();
    assert!(out.contains("src=\"new.png\""));
}

#[test]
fn test_apply_set_style() {
    let html = "<html><body><div id=\"d\"></div></body></html>";
    let mutations = vec![DomMutation::SetStyle {
        selector: "#d".into(),
        property: "color".into(),
        value: "red".into(),
    }];
    let out = apply_mutations_to_html(html, &mutations).unwrap();
    assert!(out.contains("color: red") || out.contains("color:red"));
}

#[test]
fn test_apply_class_name_via_set_attr() {
    let html = "<html><body><div id=\"d\"></div></body></html>";
    let mutations = vec![DomMutation::SetAttr {
        selector: "#d".into(),
        name: "class".into(),
        value: "active".into(),
    }];
    let out = apply_mutations_to_html(html, &mutations).unwrap();
    assert!(out.contains("class=\"active\""));
}

#[test]
fn test_apply_create_and_append() {
    let html = "<html><body id=\"b\"></body></html>";
    let mutations = vec![
        DomMutation::CreateElement {
            handle: "__n1".into(),
            tag: "p".into(),
        },
        DomMutation::SetAttrOnHandle {
            handle: "__n1".into(),
            name: "id".into(),
            value: "p1".into(),
        },
        DomMutation::CreateTextNode {
            handle: "__n2".into(),
            text: "hello".into(),
        },
        DomMutation::AppendChild {
            parent_selector: "#b".into(),
            child_handle: "__n1".into(),
        },
        DomMutation::AppendChild {
            parent_selector: "#p1".into(),
            child_handle: "__n2".into(),
        },
    ];
    let out = apply_mutations_to_html(html, &mutations).unwrap();
    assert!(out.contains("<p id=\"p1\">hello</p>"));
}

#[test]
fn test_apply_create_document_fragment_flatten() {
    // createDocumentFragment + 建 2 子 + AppendFragmentChildren → 子节点 flatten 到目标，
    // fragment 自身不入树。
    let html = "<html><body><ul id=\"list\"></ul></body></html>";
    let mutations = vec![
        DomMutation::CreateDocumentFragment { handle: "__f".into() },
        DomMutation::CreateElement {
            handle: "__n1".into(),
            tag: "li".into(),
        },
        DomMutation::SetAttrOnHandle {
            handle: "__n1".into(),
            name: "id".into(),
            value: "a".into(),
        },
        DomMutation::CreateElement {
            handle: "__n2".into(),
            tag: "li".into(),
        },
        DomMutation::SetAttrOnHandle {
            handle: "__n2".into(),
            name: "id".into(),
            value: "b".into(),
        },
        // 建 fragment 子树。
        DomMutation::AppendChildByHandle {
            parent_handle: "__f".into(),
            child_handle: "__n1".into(),
        },
        DomMutation::AppendChildByHandle {
            parent_handle: "__f".into(),
            child_handle: "__n2".into(),
        },
        // flatten：fragment 子移到 #list。
        DomMutation::AppendFragmentChildren {
            parent_selector: "#list".into(),
            fragment_handle: "__f".into(),
        },
    ];
    let out = apply_mutations_to_html(html, &mutations).unwrap();
    let ia = out.find("<li id=\"a\">").unwrap();
    let ib = out.find("<li id=\"b\">").unwrap();
    assert!(ia < ib, "flatten 后两 li 应按序在 #list 内\n{out}");
    // fragment 应不出现（detached，未入树）。
    assert!(!out.contains("document-fragment"), "fragment 自身不应入序列化树\n{out}");
}

#[test]
fn test_apply_insert_adjacent_html_beforeend() {
    // beforeend：片段作为目标元素末子追加（多节点保持顺序）。
    let html = "<html><body id=\"b\"><div id=\"t\">x</div></body></html>";
    let mutations = vec![DomMutation::InsertAdjacentHtml {
        selector: "#t".into(),
        position: "beforeend".into(),
        html: "<b>1</b><b>2</b>".into(),
    }];
    let out = apply_mutations_to_html(html, &mutations).unwrap();
    let i1 = out.find("<b>1</b>").unwrap();
    let i2 = out.find("<b>2</b>").unwrap();
    // 原文本 x 紧邻首个追加节点（x 不再是末子，故检查 x<b>1</b> 紧邻而非 x</div>）。
    assert!(out.contains("x<b>1</b>"), "beforeend: 原文本 x 应在追加节点之前\n{out}");
    assert!(i1 < i2, "beforeend: 片段节点保持顺序\n{out}");
}

#[test]
fn test_apply_insert_adjacent_html_afterbegin() {
    // afterbegin：片段作为目标元素首子插入，原有子节点后移、身份不变。
    let html = "<html><body id=\"b\"><div id=\"t\">x</div></body></html>";
    let mutations = vec![DomMutation::InsertAdjacentHtml {
        selector: "#t".into(),
        position: "afterbegin".into(),
        html: "<b>1</b><b>2</b>".into(),
    }];
    let out = apply_mutations_to_html(html, &mutations).unwrap();
    let i1 = out.find("<b>1</b>").unwrap();
    let i2 = out.find("<b>2</b>").unwrap();
    let ix = out.find("x</div>").unwrap();
    assert!(i1 < i2 && i2 < ix, "afterbegin: 片段在前、原文本 x 在后\n{out}");
}

#[test]
fn test_apply_insert_adjacent_html_beforebegin() {
    // beforebegin：片段作为目标元素的前兄弟插入到父节点。
    let html = "<html><body id=\"b\"><div id=\"t\">x</div></body></html>";
    let mutations = vec![DomMutation::InsertAdjacentHtml {
        selector: "#t".into(),
        position: "beforebegin".into(),
        html: "<b>1</b>".into(),
    }];
    let out = apply_mutations_to_html(html, &mutations).unwrap();
    let i_b = out.find("<b>1</b>").unwrap();
    let i_t = out.find("<div id=\"t\">").unwrap();
    assert!(i_b < i_t, "beforebegin: 片段应在目标元素之前\n{out}");
}

#[test]
fn test_apply_insert_adjacent_html_afterend_last_child() {
    // afterend 且目标为父节点末子：片段 append 到父节点（末位）。
    let html = "<html><body id=\"b\"><div id=\"t\">x</div></body></html>";
    let mutations = vec![DomMutation::InsertAdjacentHtml {
        selector: "#t".into(),
        position: "afterend".into(),
        html: "<b>1</b><b>2</b>".into(),
    }];
    let out = apply_mutations_to_html(html, &mutations).unwrap();
    let i_t = out.find("<div id=\"t\">").unwrap();
    let i1 = out.find("<b>1</b>").unwrap();
    let i2 = out.find("<b>2</b>").unwrap();
    assert!(i_t < i1 && i1 < i2, "afterend(末子): 目标在前、片段在后\n{out}");
}

#[test]
fn test_apply_insert_adjacent_html_afterend_with_next_sibling() {
    // afterend 且目标有后继兄弟：片段插到后继兄弟之前。
    let html = "<html><body id=\"b\"><div id=\"t\">x</div><i>after</i></body></html>";
    let mutations = vec![DomMutation::InsertAdjacentHtml {
        selector: "#t".into(),
        position: "afterend".into(),
        html: "<b>1</b>".into(),
    }];
    let out = apply_mutations_to_html(html, &mutations).unwrap();
    let i_t = out.find("id=\"t\"").unwrap();
    let i_b = out.find("<b>1</b>").unwrap();
    let i_after = out.find("<i>after</i>").unwrap();
    assert!(
        i_t < i_b && i_b < i_after,
        "afterend(有后继): 目标 < 片段 < 后继兄弟\n{out}"
    );
}

#[test]
fn test_apply_insert_adjacent_html_text_only_fragment() {
    // 纯文本片段（无 <）：作为单 Text 节点插入。
    let html = "<html><body id=\"b\"><div id=\"t\">x</div></body></html>";
    let mutations = vec![DomMutation::InsertAdjacentHtml {
        selector: "#t".into(),
        position: "beforeend".into(),
        html: "hi".into(),
    }];
    let out = apply_mutations_to_html(html, &mutations).unwrap();
    assert!(out.contains("xhi</div>"), "纯文本片段应追加为文本节点\n{out}");
}

#[test]
fn test_apply_insert_adjacent_html_invalid_position() {
    // 非法 position → apply 返错。
    let html = "<html><body id=\"b\"><div id=\"t\">x</div></body></html>";
    let mutations = vec![DomMutation::InsertAdjacentHtml {
        selector: "#t".into(),
        position: "nowhere".into(),
        html: "<b>1</b>".into(),
    }];
    let err = apply_mutations_to_html(html, &mutations).unwrap_err();
    assert!(err.contains("invalid position"), "非法 position 应返错，实际：{err}");
}

#[test]
fn test_apply_insert_adjacent_html_nested_subtree() {
    // 片段含嵌套子树：深拷贝保留完整结构。
    let html = "<html><body id=\"b\"><ul id=\"list\"></ul></body></html>";
    let mutations = vec![DomMutation::InsertAdjacentHtml {
        selector: "#list".into(),
        position: "beforeend".into(),
        html: "<li>a<span>x</span></li>".into(),
    }];
    let out = apply_mutations_to_html(html, &mutations).unwrap();
    assert!(out.contains("<li>a<span>x</span></li>"), "嵌套子树应完整深拷贝\n{out}");
}

#[test]
fn test_query_outer_html_serialization() {
    // outerHTML getter：含自身 tag/属性 + 子树序列化。
    let html = "<html><body><div id=\"t\" class=\"c\">hi<span>x</span></div></body></html>";
    let outer = query_outer_html_from_html(html, "#t");
    assert!(outer.contains("<div"), "outerHTML 含自身 tag\n{outer}");
    assert!(outer.contains("id=\"t\""), "outerHTML 含属性\n{outer}");
    assert!(outer.contains("hi<span>x</span>"), "outerHTML 含子树\n{outer}");
}

#[test]
fn test_child_nodes_json_mixed() {
    // child_nodes_json：含文本/元素/注释节点，JSON 序列化（文本内容含任意字符安全）。
    let html = "<html><body><div id=\"t\">text1<span id=\"s\">x</span><!--c-->text2</div></body></html>";
    let json = child_nodes_json(html, "#t");
    assert!(json.contains("\"k\":\"T\",\"v\":\"text1\""), "首个子为 text1\n{json}");
    assert!(json.contains("\"k\":\"E\",\"s\":\"#s\""), "元素子 span → #s\n{json}");
    assert!(json.contains("\"k\":\"C\",\"v\":\"c\""), "注释子 c\n{json}");
    assert!(json.contains("\"k\":\"T\",\"v\":\"text2\""), "末子 text2\n{json}");
    // 计数：4 个顶层条目（text/span/comment/text）。
    assert_eq!(json.matches("\"k\":").count(), 4, "应含 4 个子节点条目\n{json}");
}

#[test]
fn test_child_nodes_json_escape() {
    // 文本含特殊字符（引号/反斜杠）须 JSON 转义。文本 `a"b\c` → JSON 值 `a\"b\\c`。
    let html = "<html><body><div id=\"t\">a\"b\\c</div></body></html>";
    let json = child_nodes_json(html, "#t");
    assert!(
        json.contains("a\\\"b\\\\c"),
        "文本 a\"b\\c 应 JSON 转义为 a\\\"b\\\\c\n{json}"
    );
}

#[test]
fn test_sibling_nodes_json_across_text() {
    // sibling_nodes_json：span 的前兄弟=text1、后兄弟=注释 c（含非元素节点）。
    let html = "<html><body><div id=\"t\">text1<span id=\"s\">x</span><!--c-->text2</div></body></html>";
    let json = sibling_nodes_json(html, "#s");
    assert!(
        json.contains("\"p\":{\"k\":\"T\",\"v\":\"text1\"}"),
        "前兄弟=text1\n{json}"
    );
    assert!(
        json.contains("\"n\":{\"k\":\"C\",\"v\":\"c\"}"),
        "后兄弟=comment c\n{json}"
    );
}

#[test]
fn test_parent_selector_for_nested() {
    // parent_selector_for：嵌套元素返真实元素父（修正旧 stub 恒返 body）。
    let html = "<html><body><div id=\"outer\"><div id=\"inner\">x</div></div></body></html>";
    assert_eq!(parent_selector_for(html, "#inner"), "#outer", "inner 父 = #outer");
    assert_eq!(parent_selector_for(html, "#outer"), "body", "outer 父 = body");
    // html 根无元素父 → 空串。
    assert_eq!(parent_selector_for(html, "html"), "", "html 根无元素父");
    // 不解析的选择器 → 空串。
    assert_eq!(parent_selector_for(html, "#nope"), "", "未命中 → 空串");
}

#[test]
fn test_parent_selector_for_root_doc_elem_pinned_bare() {
    // R5385（reftest caret-eol ×4）：父是根元素时返 shim 钉死的裸名键 `html`——
    // 根带 id/class 时 unique_selector_for_node 落 `html.foo` 式第二键，该键错过
    // `_parentNodeFor` 的 document 跳特例且无元素父，parentNode 链在 html→document
    // 跳断链（document.contains false → Selection in-doc 门 no-op）。body 自身带
    // id/class 的寻址同被收敛（判定在「父是根」侧）。
    let html = "<html class=\"foo\"><body id=\"bd\"><div id=\"t\">x</div></body></html>";
    // body 的父是根 → 裸名 `html`（非 class 锚定的 `html.foo`）。
    assert_eq!(parent_selector_for(html, "#bd"), "html", "根的子父键钉裸名 html");
    // div（父 body 非 root）仍走 unique_selector_for_node（body 带 id → `#bd`）。
    assert_eq!(parent_selector_for(html, "#t"), "#bd", "非根父走原 canonical");
    // 根自身查询仍无元素父（原契约不变）。
    assert_eq!(parent_selector_for(html, "html.foo"), "", "根仍无元素父");
}

#[test]
fn text_query_includes_pending_appended_child() {
    let mutations = vec![
        DomMutation::CreateElement {
            handle: "__panel".into(),
            tag: "div".into(),
        },
        DomMutation::SetTextOnHandle {
            handle: "__panel".into(),
            text: "Your browser scores 265 out of 586 points".into(),
        },
        DomMutation::AppendChild {
            parent_selector: "#score".into(),
            child_handle: "__panel".into(),
        },
    ];

    assert_eq!(
        query_text_from_pending_mutations(
            "<html><body><div id=\"score\"></div></body></html>",
            &mutations,
            "#score",
        ),
        Some("Your browser scores 265 out of 586 points".into()),
    );
    assert_eq!(
        query_text_from_pending_mutations(
            "<html><body><div id=\"score\"></div></body></html>",
            &mutations,
            "body",
        ),
        None,
        "unaffected elements keep the snapshot fast path",
    );
}

#[test]
fn test_query_tag_from_mutations() {
    // query_tag_from_mutations：从 CreateElement 记录取真实 tag（detached 元素无 selector，
    // shim _tagFromSel 恒猜 DIV）。命中 → tag；非该句柄 → 空串。
    let mutations = vec![
        DomMutation::CreateElement {
            handle: "__n1".into(),
            tag: "span".into(),
        },
        DomMutation::CreateElement {
            handle: "__n2".into(),
            tag: "tr".into(),
        },
    ];
    assert_eq!(query_tag_from_mutations(&mutations, "__n1"), "span", "命中 __n1 → span");
    assert_eq!(query_tag_from_mutations(&mutations, "__n2"), "tr", "命中 __n2 → tr");
    assert_eq!(query_tag_from_mutations(&mutations, "__nope"), "", "未记录句柄 → 空串");
}

#[test]
fn test_apply_set_outer_html_replaces_element() {
    // outerHTML setter：目标元素整体替换为解析片段，兄弟位置保留。
    let html = "<html><body id=\"b\"><div id=\"t\">x</div><i>after</i></body></html>";
    let mutations = vec![DomMutation::SetOuterHtml {
        selector: "#t".into(),
        html: "<b>1</b><b>2</b>".into(),
    }];
    let out = apply_mutations_to_html(html, &mutations).unwrap();
    assert!(!out.contains("<div id=\"t\">"), "outerHTML setter 应移除原元素\n{out}");
    let i1 = out.find("<b>1</b>").unwrap();
    let i2 = out.find("<b>2</b>").unwrap();
    let i_after = out.find("<i>after</i>").unwrap();
    assert!(
        i1 < i2 && i2 < i_after,
        "替换片段应保持顺序且位于原位置（兄弟 after 之前）\n{out}"
    );
}

#[test]
fn test_apply_set_outer_html_empty_removes() {
    // outerHTML = ''：仅移除元素（spec），兄弟保留。
    let html = "<html><body id=\"b\"><div id=\"t\">x</div><i>keep</i></body></html>";
    let mutations = vec![DomMutation::SetOuterHtml {
        selector: "#t".into(),
        html: "".into(),
    }];
    let out = apply_mutations_to_html(html, &mutations).unwrap();
    assert!(!out.contains("<div id=\"t\">"), "空片段应移除元素\n{out}");
    assert!(out.contains("<i>keep</i>"), "兄弟应保留\n{out}");
}

#[test]
fn test_apply_set_outer_html_text_fragment() {
    // outerHTML = 纯文本：替换为单 Text 节点。
    let html = "<html><body id=\"b\"><div id=\"t\">x</div></body></html>";
    let mutations = vec![DomMutation::SetOuterHtml {
        selector: "#t".into(),
        html: "just-text".into(),
    }];
    let out = apply_mutations_to_html(html, &mutations).unwrap();
    assert!(out.contains("just-text"), "纯文本片段应替换为 Text 节点\n{out}");
    assert!(!out.contains("<div id=\"t\">"), "原元素应被移除\n{out}");
}

#[test]
fn test_apply_set_outer_html_nested_fragment() {
    // outerHTML setter 片段含嵌套子树：完整深拷贝。
    let html = "<html><body id=\"b\"><div id=\"t\">x</div></body></html>";
    let mutations = vec![DomMutation::SetOuterHtml {
        selector: "#t".into(),
        html: "<section><p>a<span>y</span></p></section>".into(),
    }];
    let out = apply_mutations_to_html(html, &mutations).unwrap();
    assert!(
        out.contains("<section><p>a<span>y</span></p></section>"),
        "嵌套片段应完整深拷贝替换\n{out}"
    );
    assert!(!out.contains("<div id=\"t\">"), "原元素应被移除\n{out}");
}

#[test]
fn test_apply_insert_adjacent_text_literal() {
    // insertAdjacentText：文本作**字面 Text 节点**（不解析 HTML）——含 `<` 的文本应转义
    // 为 `&lt;...&gt;` 而非解析成元素。beforeend 追加到目标。
    let html = "<html><body id=\"b\"><div id=\"t\">x</div></body></html>";
    let mutations = vec![DomMutation::InsertAdjacentText {
        selector: "#t".into(),
        position: "beforeend".into(),
        text: "<b>not-an-element</b>".into(),
    }];
    let out = apply_mutations_to_html(html, &mutations).unwrap();
    assert!(
        out.contains("&lt;b&gt;not-an-element&lt;/b&gt;"),
        "insertAdjacentText 应转义 HTML 字符（字面文本，不解析）\n{out}"
    );
    assert!(
        !out.contains("<b>not-an-element</b>"),
        "insertAdjacentText 不应把文本解析成元素\n{out}"
    );
}

#[test]
fn test_apply_insert_adjacent_text_beforebegin_sibling() {
    // insertAdjacentText beforebegin：文本作前兄弟插入到父节点。
    let html = "<html><body id=\"b\"><div id=\"t\">x</div></body></html>";
    let mutations = vec![DomMutation::InsertAdjacentText {
        selector: "#t".into(),
        position: "beforebegin".into(),
        text: "PRE".into(),
    }];
    let out = apply_mutations_to_html(html, &mutations).unwrap();
    let i_pre = out.find("PRE").unwrap();
    let i_t = out.find("<div id=\"t\">").unwrap();
    assert!(i_pre < i_t, "beforebegin: 文本应在目标之前\n{out}");
}

#[test]
fn test_apply_insert_adjacent_element_beforeend_child() {
    // insertAdjacentElement beforeend：create 句柄元素作为目标末子插入。
    let html = "<html><body id=\"b\"><div id=\"t\"></div></body></html>";
    let mutations = vec![
        DomMutation::CreateElement {
            handle: "__n1".into(),
            tag: "span".into(),
        },
        DomMutation::SetAttrOnHandle {
            handle: "__n1".into(),
            name: "id".into(),
            value: "moved".into(),
        },
        DomMutation::InsertAdjacentElement {
            selector: "#t".into(),
            position: "beforeend".into(),
            child_handle: "__n1".into(),
        },
    ];
    let out = apply_mutations_to_html(html, &mutations).unwrap();
    assert!(
        out.contains("<div id=\"t\"><span id=\"moved\"></span></div>"),
        "beforeend: 元素应作末子\n{out}"
    );
}

#[test]
fn test_apply_insert_adjacent_element_reparents() {
    // insertAdjacentElement 移动语义：__n1 先挂到 #b，再 insertAdjacentElement 到 #t beforeend
    // → 应从 #b 移除、成为 #t 末子（append_child 自动 reparent）。
    let html = "<html><body id=\"b\"><div id=\"t\"></div></body></html>";
    let mutations = vec![
        DomMutation::CreateElement {
            handle: "__n1".into(),
            tag: "span".into(),
        },
        DomMutation::SetAttrOnHandle {
            handle: "__n1".into(),
            name: "id".into(),
            value: "moved".into(),
        },
        DomMutation::AppendChild {
            parent_selector: "#b".into(),
            child_handle: "__n1".into(),
        },
        // 移动 __n1 从 #b → #t beforeend。
        DomMutation::InsertAdjacentElement {
            selector: "#t".into(),
            position: "beforeend".into(),
            child_handle: "__n1".into(),
        },
    ];
    let out = apply_mutations_to_html(html, &mutations).unwrap();
    // span 现在是 #t 的子（移动），#b 的直接元素子应只剩 #t（span 不再是 #b 子）。
    assert!(
        out.contains("<div id=\"t\"><span id=\"moved\"></span></div>"),
        "reparent: span 应移到 #t 内\n{out}"
    );
    // span 不应出现在 #t 之外（即不应是 #b 的直接子）。
    let i_t_close = out.find("<div id=\"t\"><span id=\"moved\"></span></div>").unwrap();
    let i_span = out.find("<span id=\"moved\"></span>").unwrap();
    assert_eq!(
        i_span,
        i_t_close + "<div id=\"t\">".len(),
        "reparent: span 应唯一出现在 #t 内\n{out}"
    );
}

#[test]
fn test_apply_insert_adjacent_element_afterend_sibling() {
    // insertAdjacentElement afterend：create 元素作目标后兄弟插入到父节点。
    let html = "<html><body id=\"b\"><div id=\"t\">x</div></body></html>";
    let mutations = vec![
        DomMutation::CreateElement {
            handle: "__n1".into(),
            tag: "span".into(),
        },
        DomMutation::SetAttrOnHandle {
            handle: "__n1".into(),
            name: "id".into(),
            value: "after".into(),
        },
        DomMutation::InsertAdjacentElement {
            selector: "#t".into(),
            position: "afterend".into(),
            child_handle: "__n1".into(),
        },
    ];
    let out = apply_mutations_to_html(html, &mutations).unwrap();
    let i_t = out.find("<div id=\"t\">").unwrap();
    let i_span = out.find("<span id=\"after\"></span>").unwrap();
    assert!(i_t < i_span, "afterend: 元素应在目标之后\n{out}");
}

#[test]
fn test_insert_adjacent_text_and_element_e2e() {
    // 端到端：insertAdjacentText/Element JS 契约——调用入队对应 mutation。
    use std::sync::{Arc, Mutex};
    use zero_script_sandbox::{Sandbox, V8Sandbox};
    let config = zero_script_sandbox::SandboxConfig {
        persistent_context: true,
        ..Default::default()
    };
    let mut sandbox = V8Sandbox::with_config(config).unwrap();
    sandbox.execute(generate_js_dom_shim()).unwrap();
    let mutations: Arc<Mutex<Vec<DomMutation>>> = Arc::new(Mutex::new(vec![]));
    let dom_html: Arc<Mutex<String>> = Arc::new(Mutex::new("<html><body><div id='t'></div></body></html>".to_string()));
    let page_url: Arc<Mutex<String>> = Arc::new(Mutex::new("about:blank".to_string()));
    let canvas_registry: std::sync::Arc<std::sync::Mutex<crate::js_dom_bridge::CanvasRegistry>> =
        std::sync::Arc::new(std::sync::Mutex::new(crate::js_dom_bridge::CanvasRegistry::new()));
    register_dom_callbacks(&mut sandbox, &mutations, &dom_html, &page_url, &canvas_registry, None);

    // insertAdjacentText：入队 InsertAdjacentText（含字面 < 不解析，position/text 透传）。
    sandbox
        .execute("document.querySelector('#t').insertAdjacentText('beforeend', '<b>');")
        .unwrap();
    // insertAdjacentElement：create 元素 + 移动插入，返元素本身（非 null）。
    sandbox
        .execute(
            "globalThis.__r = document.querySelector('#t').insertAdjacentElement('afterbegin', document.createElement('span'));",
        )
        .unwrap();
    assert_eq!(sandbox.execute("globalThis.__r === null").unwrap().value, "false");
    // R133 spec 纠正：非节点参数 → TypeError（WebIDL Element 参数校验——WPT
    // Element-insertAdjacentElement "invalid location" 族 + R133 单测同源；旧断言「返
    // null 不抛」按 R2818 宽容行为写，与 spec 相反）。
    sandbox
        .execute(
            "globalThis.__r2 = '';\ntry { document.querySelector('#t').insertAdjacentElement('beforeend', 'not-a-node'); } catch (e) { globalThis.__r2 = e.name; }",
        )
        .unwrap();
    assert_eq!(sandbox.execute("globalThis.__r2").unwrap().value, "TypeError");

    let ms = mutations.lock().unwrap();
    let text_mutation = ms
        .iter()
        .any(|m| matches!(m, DomMutation::InsertAdjacentText { text, .. } if text == "<b>"));
    assert!(
        text_mutation,
        "insertAdjacentText 应入队 InsertAdjacentText（text=<b> 透传）"
    );
    let elem_mutation = ms
        .iter()
        .any(|m| matches!(m, DomMutation::InsertAdjacentElement { position, .. } if position == "afterbegin"));
    assert!(
        elem_mutation,
        "insertAdjacentElement 应入队 InsertAdjacentElement（position=afterbegin）"
    );
}

#[test]
fn test_apply_with_handles_maps_unique_selectors() {
    // 创建带 id 的元素（唯一）→ 入 map；创建无 id 的同 tag 元素 + 文档已有同 tag → 歧义 → 不入 map。
    let html = "<html><body id=\"b\"><div></div></body></html>";
    let mutations = vec![
        // __n1: <p id="unique"> —— id 唯一 → "#unique"
        DomMutation::CreateElement {
            handle: "__n1".into(),
            tag: "p".into(),
        },
        DomMutation::SetAttrOnHandle {
            handle: "__n1".into(),
            name: "id".into(),
            value: "unique".into(),
        },
        DomMutation::AppendChild {
            parent_selector: "#b".into(),
            child_handle: "__n1".into(),
        },
        // __n2: <div>（无 id）—— 文档已有 1 个 div，加这个共 2 个 → "div" 歧义 → 不入 map
        DomMutation::CreateElement {
            handle: "__n2".into(),
            tag: "div".into(),
        },
        DomMutation::AppendChild {
            parent_selector: "#b".into(),
            child_handle: "__n2".into(),
        },
        // __n3: <span>（无 id）—— 文档无其他 span → "span" 唯一 → 入 map
        DomMutation::CreateElement {
            handle: "__n3".into(),
            tag: "span".into(),
        },
        DomMutation::AppendChild {
            parent_selector: "#b".into(),
            child_handle: "__n3".into(),
        },
    ];
    let (out, handles) = apply_mutations_to_html_with_handles(html, &mutations).unwrap();
    // 序列化正确
    assert!(out.contains("<p id=\"unique\">"));
    assert!(out.contains("<span>"));
    // handle→selector 映射：唯一者用短选择器，歧义者回落 nth-child 结构路径。
    assert_eq!(handles.get("__n1"), Some(&"#unique".to_string()), "id 唯一 → #unique");
    assert_eq!(handles.get("__n3"), Some(&"span".to_string()), "唯一 span → tag");
    let n2_sel = handles.get("__n2").expect("歧义 div 仍入 map（结构路径）");
    assert!(
        n2_sel.contains("nth-child"),
        "无 id 的歧义 div → nth-child 结构路径，got: {n2_sel}"
    );
    // 不变量：每个 selector 在 fresh-parse(序列化 html) 上都能解析（path A 依赖此）。
    let fresh = parse_html(&out);
    for sel in handles.values() {
        assert!(
            find_by_selector(&fresh, sel).is_some(),
            "selector {sel} 须在 fresh-parse 后可解析"
        );
    }
}

#[test]
fn test_structural_path_resolves_to_correct_node() {
    // 多个无 id/class 同 tag 元素：nth-child 结构路径唯一锁定每一个，且 round-trip 正确
    // （在 mutated doc 与 fresh-parse 序列化 html 上都解析到同一节点）。
    let html = "<html><body><ul><li>1</li><li>2</li><li>3</li></ul></body></html>";
    let mutations = vec![
        DomMutation::CreateElement {
            handle: "__n9".into(),
            tag: "li".into(),
        },
        DomMutation::AppendChild {
            parent_selector: "ul".into(),
            child_handle: "__n9".into(),
        },
    ];
    let (out, handles) = apply_mutations_to_html_with_handles(html, &mutations).unwrap();
    let sel = handles.get("__n9").expect("__n9 入 map");
    assert!(sel.contains("nth-child"), "应回落结构路径: {sel}");
    // 在 fresh-parse(out) 上解析 → 应是第 4 个 li（"4" 无文本，但节点存在且唯一）。
    let fresh = parse_html(&out);
    let resolved = find_by_selector(&fresh, sel).expect("结构路径须可解析");
    // resolved 应是 ul 的最后一个 li（第 4 个）。
    let all_li = fresh.query_selector_all(fresh.root(), "li");
    assert_eq!(all_li.last().copied(), Some(resolved), "结构路径解析到 append 的末 li");
}

#[test]
fn test_apply_with_handles_uses_post_mutation_state() {
    // id 在 CreateElement 之后、AppendChild 之前设置（同 batch）→ 末尾算选择器时 id 已生效。
    let html = "<html><body id=\"b\"></body></html>";
    let mutations = vec![
        DomMutation::CreateElement {
            handle: "__n1".into(),
            tag: "div".into(),
        },
        DomMutation::SetAttrOnHandle {
            handle: "__n1".into(),
            name: "id".into(),
            value: "late".into(),
        },
        DomMutation::AppendChild {
            parent_selector: "#b".into(),
            child_handle: "__n1".into(),
        },
    ];
    let (_out, handles) = apply_mutations_to_html_with_handles(html, &mutations).unwrap();
    assert_eq!(handles.get("__n1"), Some(&"#late".to_string()));
}

#[test]
fn test_find_all_selectors() {
    let html = "<html><body><p class=\"x\"></p><p class=\"x\"></p></body></html>";
    let doc = parse_html(html);
    let sels = find_all_selectors(&doc, "p.x");
    assert_eq!(sels.len(), 2);
}

#[test]
fn test_query_all_selector_list_unique() {
    // querySelectorAll 对歧义集合（无 id/class 的 option）每元素返**唯一**选择器（nth-child
    // 结构路径），而非 stable_selector（"option" 重复→全指向首个）。各 selector 互异且可解析。
    let html = "<html><body><select id='s'>\
                    <option value='a'>A</option>\
                    <option value='b' selected>B</option>\
                    <option value='c'>C</option>\
                    </select></body></html>";
    let list = query_all_selector_list(html, "#s option");
    let sels: Vec<&str> = list.split('|').collect();
    assert_eq!(sels.len(), 3, "应返回 3 个 option 的选择器");
    // 互异（唯一化后无重复）。
    let uniq: std::collections::HashSet<&str> = sels.iter().copied().collect();
    assert_eq!(uniq.len(), 3, "3 个 selector 应互异（非全 'option'）");
    // 每个 selector 在 fresh-parse 上可解析且指向不同 option。
    let doc = parse_html(html);
    let mut resolved = Vec::new();
    for s in &sels {
        let id = find_by_selector(&doc, s).expect("每个 selector 须可解析");
        resolved.push(option_value(&doc, id));
    }
    resolved.sort();
    assert_eq!(resolved, vec!["a".to_string(), "b".to_string(), "c".to_string()]);
}

#[test]
fn test_query_all_tagged_list_ns_fields() {
    // t7：tagged payload 记录格式 `sel\x1ftag[\x1fns]`——HTML ns 元素两段（第三段
    // 缺席即 HTML ns，与 shim `_zwSelNs` 的 XHTML→'' 归一约定对接）；foreign content
    //（svg/math 解析产物）三段且 ns 为宿主权威值（与 `__zw_get_ns` 同源
    // `Element::namespace()`）。shim 侧 `_zwFilterByTagNameNS` 过滤循环凭第三段
    // 批量灌注的 sel→ns 表免逐元素 `__zw_get_ns` 宿主往返。
    // https://dom.spec.whatwg.org/#concept-getelementsbytagnamens
    let html = "<html><body><div id='d'>x</div>\
                <svg id='s'><circle id='c'></circle></svg>\
                <math id='m'></math></body></html>";
    let list = query_all_tagged_list_doc(&parse_html(html), "*");
    let recs: Vec<&str> = list.split('|').collect();
    let find = |frag: &str| -> Vec<&str> {
        recs.iter()
            .find(|r| r.starts_with(frag))
            .expect("记录应存在")
            .split('\x1f')
            .collect()
    };
    // HTML ns：恰好两段（无第三段）。
    let div = find("#d");
    assert_eq!(div.len(), 2, "HTML ns 元素不带 ns 段");
    assert_eq!(div[1], "div");
    // SVG：三段，ns = SVG 权威值；svg 子元素继承 SVG ns。
    let svg = find("#s");
    assert_eq!(svg.len(), 3, "SVG 元素应附 ns 第三段");
    assert_eq!(svg[1], "svg");
    assert_eq!(svg[2], "http://www.w3.org/2000/svg");
    let circle = find("#c");
    assert_eq!(circle.len(), 3);
    assert_eq!(circle[2], "http://www.w3.org/2000/svg");
    // MathML：三段。
    let math = find("#m");
    assert_eq!(math.len(), 3);
    assert_eq!(math[2], "http://www.w3.org/1998/Math/MathML");
}

#[test]
fn test_element_matches_test_selector() {
    let html = "<html><body>\
                    <div id='outer' class='row'><div id='inner' class='cell active'>x</div></div>\
                    <span id='sib'>y</span>\
                    </body></html>";
    // 自身选择器 → find_by_selector 解析元素；test_sel 含组合器/伪类/属性运算符均支持。
    assert!(element_matches_test_selector(html, "#inner", ".cell.active"));
    assert!(element_matches_test_selector(html, "#inner", "div"));
    // 组合器：#inner 是 #outer > .cell。
    assert!(element_matches_test_selector(html, "#inner", "#outer > .cell"));
    // :has（R2669）+ 属性运算符（R2671）经 query_selector_all 全匹配集正确判定。
    assert!(element_matches_test_selector(html, "#outer", "div:has(.active)"));
    assert!(element_matches_test_selector(html, "#inner", "[class^=cell]"));
    // 不匹配。
    assert!(!element_matches_test_selector(html, "#inner", "span"));
    assert!(!element_matches_test_selector(html, "#sib", ".cell"));
    assert!(!element_matches_test_selector(html, "#inner", "#outer > span"));
    // elem_sel 不存在 → false。
    assert!(!element_matches_test_selector(html, "#nope", "div"));
}

#[test]
fn test_closest_matching_selector() {
    let html = "<html><body>\
                    <div id='outer' class='row'><section id='mid'><div id='inner' class='cell'>x</div></section></div>\
                    </body></html>";
    // 自身匹配 → 返自身唯一选择器。
    assert_eq!(closest_matching_selector(html, "#inner", ".cell"), "#inner");
    // 向上找最近祖先：#inner 的最近 .row 祖先 = #outer（跨 section）。
    assert_eq!(closest_matching_selector(html, "#inner", ".row"), "#outer");
    // 含组合器：找匹配 `section .cell` 的最近祖先（#inner 自身匹配）。
    assert_eq!(closest_matching_selector(html, "#inner", "section .cell"), "#inner");
    // 标签祖先：#inner 最近 section 祖先 = #mid。
    assert_eq!(closest_matching_selector(html, "#inner", "section"), "#mid");
    // body 也可作为 closest 目标。
    assert_eq!(closest_matching_selector(html, "#inner", "body"), "body");
    // 无匹配 → 空串。
    assert_eq!(closest_matching_selector(html, "#inner", ".nonexistent"), "");
    assert_eq!(closest_matching_selector(html, "#inner", "span"), "");
    // elem_sel 不存在 → 空串。
    assert_eq!(closest_matching_selector(html, "#nope", "div"), "");
}

// R153（js-dom M4）：`:scope` 的 closest 作用域语义（spec selectors-4 §6.4 + dom
// `dom-element-closest`——:scope = 调用元素自身）。实现经 `:scope` token 文本替换为
// start 唯一选择器（WPT Element-closest 四形态）。
#[test]
fn test_closest_scope_pseudo_class_r153() {
    let html = "<html><body>\
                    <div id='div1' class='lvl1'><select id='sel'><option id='opt'>x</option></select></div>\
                    </body></html>";
    // `:scope` → 自身。
    assert_eq!(closest_matching_selector(html, "#opt", ":scope"), "#opt");
    // `select > :scope` → 自身（父 select 匹配组合器左段）。
    assert_eq!(closest_matching_selector(html, "#opt", "select > :scope"), "#opt");
    // `div > :scope` → 空（父是 select 非 div）。
    assert_eq!(closest_matching_selector(html, "#opt", "div > :scope"), "");
    // `:has(> :scope)` → 拥有 scope 为直接子的祖先（select）。
    assert_eq!(closest_matching_selector(html, "#opt", ":has(> :scope)"), "#sel");
}

#[test]
fn test_query_in_subtree_scoping() {
    // 两个容器各含 .item；container 之外也有 .item。元素子树作用域须仅返该容器后代。
    let html = "<html><body>\
                <div id='a'><span class='item'>a1</span><span class='item'>a2</span></div>\
                <div id='b'><span class='item'>b1</span></div>\
                <span class='item'>outside</span>\
                </body></html>";
    // query_match_in_subtree：#a 子树首个 .item = a1（不返 outside 或 b1）。
    let a_first = query_match_in_subtree(html, "#a", ".item");
    let doc = parse_html(html);
    let n = find_by_selector(&doc, &a_first).expect("须可解析");
    assert_eq!(doc.text_content(n), Some("a1".to_string()));
    // #b 子树首个 .item = b1。
    let b_first = query_match_in_subtree(html, "#b", ".item");
    let nb = find_by_selector(&doc, &b_first).expect("须可解析");
    assert_eq!(doc.text_content(nb), Some("b1".to_string()));
    // query_all_in_subtree：#a 子树全部 .item = a1,a2（2 个，不含 outside/b1）。
    let a_all = query_all_in_subtree(html, "#a", ".item");
    let sels: Vec<&str> = a_all.split('|').collect();
    assert_eq!(sels.len(), 2, "#a 子树应有 2 个 .item（不含外部）");
    let texts: Vec<String> = sels
        .iter()
        .map(|s| doc.text_content(find_by_selector(&doc, s).unwrap()).unwrap())
        .collect();
    assert_eq!(texts, vec!["a1".to_string(), "a2".to_string()]);
    // 子树无匹配 → 空串（#a 内无 .nonexistent）。
    assert_eq!(query_match_in_subtree(html, "#a", ".nonexistent"), "");
    assert_eq!(query_all_in_subtree(html, "#a", ".nonexistent"), "");
    // 含组合器：#a 子树内 `span.item` 仍命中（后代组合器在子树内求值）。
    assert!(!query_all_in_subtree(html, "#a", "span.item").is_empty());
    // elem_sel 不存在 → 空串。
    assert_eq!(query_match_in_subtree(html, "#nope", ".item"), "");
    assert_eq!(query_all_in_subtree(html, "#nope", ".item"), "");
}

#[test]
fn test_query_in_subtree_root_self_match_fallback() {
    // k353：调用元素自身匹配选择器时子树首查不得清空——dom crate query_selector
    // 含 root 候选，root 自命中即引擎首命中，旧 descendants-only 过滤把它滤空后
    // 无后续回落 → `[id]` 对 id 容器 / `:not([class])` 对无 class 容器恒 null
    //（WPT ParentNode-querySelector-attribute-change initial 断言族）。修复 =
    // root 自命中窗降级 query_selector_all 取首个非 root 命中。
    // https://dom.spec.whatwg.org/#dom-parentnode-queryselector
    let html = "<html><body>\
                <div id='c' class='item'><span class='item'>s1</span><span>s2</span></div>\
                <div id='nc'><span>plain</span><span class='x'>y</span></div>\
                </body></html>";
    // root #c 自命中 .item → 首个后代 .item = s1（旧版恒空串）。
    let hit = query_match_in_subtree(html, "#c", ".item");
    let doc = parse_html(html);
    let n = find_by_selector(&doc, &hit).expect("须可解析");
    assert_eq!(doc.text_content(n), Some("s1".to_string()));
    // root #nc 自命中 :not([class])（无 class 属性）→ 首个无 class 后代 = plain span。
    let hit_nc = query_match_in_subtree(html, "#nc", ":not([class])");
    let n_nc = find_by_selector(&doc, &hit_nc).expect("须可解析");
    assert_eq!(doc.text_content(n_nc), Some("plain".to_string()));
    // 后代无命中时 root 自命中仍返空（s1 换成无 .item 后代版本）。
    let html_no_desc = "<html><body><div id='c2' class='item'><span>s2</span></div></body></html>";
    assert_eq!(query_match_in_subtree(html_no_desc, "#c2", ".item"), "");
}

#[test]
fn test_element_children_selectors() {
    // 元素子（跳过文本/注释），文档顺序；#b/#i 唯一 id → 唯一选择器即 "#b"/"#i"。
    let html = "<html><body>\
                <div id='p'>text<b id='b'>B</b> <i id='i'>I</i></div>\
                </body></html>";
    // 仅元素子 b/i（跳过文本与空白），文档顺序。
    assert_eq!(element_children_selectors(html, "#p"), "#b|#i");
    // 无元素子 → 空串。
    assert_eq!(element_children_selectors(html, "#b"), "");
    // elem_sel 不存在 → 空串。
    assert_eq!(element_children_selectors(html, "#nope"), "");
}

#[test]
fn test_element_sibling_selectors() {
    let html = "<html><body>\
                <div id='a'>A</div>text<div id='b'>B</div><div id='c'>C</div>\
                </body></html>";
    // #b 的前元素兄弟 = #a，后元素兄弟 = #c（跳过中间文本节点）。
    assert_eq!(element_sibling_selectors(html, "#b"), "#a|#c");
    // #a 首个 → 无前兄弟。
    assert_eq!(element_sibling_selectors(html, "#a"), "|#b");
    // #c 末个 → 无后兄弟。
    assert_eq!(element_sibling_selectors(html, "#c"), "#b|");
    // elem_sel 不存在 → 两空。
    assert_eq!(element_sibling_selectors(html, "#nope"), "|");
}

#[test]
fn test_element_contains() {
    let html = "<html><body>\
                <div id='outer'><section id='mid'><span id='inner'>x</span></section></div>\
                <div id='other'>y</div>\
                </body></html>";
    // 后代：outer 含 inner（深层）。
    assert!(element_contains(html, "#outer", "#inner"));
    // 自身：outer 含 outer。
    assert!(element_contains(html, "#outer", "#outer"));
    // 非后代：other 不在 outer 内。
    assert!(!element_contains(html, "#outer", "#other"));
    // 反向：inner 不含 outer。
    assert!(!element_contains(html, "#inner", "#outer"));
    // 容器/other 不存在 → false。
    assert!(!element_contains(html, "#nope", "#inner"));
    assert!(!element_contains(html, "#outer", "#nope"));
}

#[test]
fn test_element_attribute_names() {
    let html = "<html><body>\
                <div id='d' class='row' data-user-id='42' data-role='admin' aria-label='x'><p>t</p></div>\
                </body></html>";
    let names = element_attribute_names(html, "#d");
    let set: std::collections::HashSet<&str> = names.split('|').filter(|s| !s.is_empty()).collect();
    // 5 属性全列（id/class/data-user-id/data-role/aria-label）。
    assert_eq!(set.len(), 5, "应列全部 5 个属性");
    for expect in ["id", "class", "data-user-id", "data-role", "aria-label"] {
        assert!(set.contains(expect), "缺属性 {expect}");
    }
    // 无属性元素（<p>，经组合器定位）→ 空串。
    assert_eq!(element_attribute_names(html, "#d > p"), "");
    // 元素不存在 → 空串。
    assert_eq!(element_attribute_names(html, "#nope"), "");
}

#[test]
fn test_dataset_e2e() {
    // 端到端：注入生产 shim + register_dom_callbacks，验证 dataset JS 契约（camelCase↔kebab、
    // get/枚举/set-mutation）。set 记 mutation（apply 末尾），故验 mutation 而非同脚本回读（stale）。
    use std::sync::{Arc, Mutex};
    use zero_script_sandbox::{Sandbox, V8Sandbox};
    let config = zero_script_sandbox::SandboxConfig {
        persistent_context: true,
        ..Default::default()
    };
    let mut sandbox = V8Sandbox::with_config(config).unwrap();
    sandbox.execute(generate_js_dom_shim()).unwrap();
    let mutations: Arc<Mutex<Vec<DomMutation>>> = Arc::new(Mutex::new(vec![]));
    let dom_html: Arc<Mutex<String>> = Arc::new(Mutex::new(
        "<html><body><div id='d' data-user-id='42' data-role='admin'>x</div></body></html>".to_string(),
    ));
    let page_url: Arc<Mutex<String>> = Arc::new(Mutex::new("about:blank".to_string()));
    let canvas_registry: std::sync::Arc<std::sync::Mutex<crate::js_dom_bridge::CanvasRegistry>> =
        std::sync::Arc::new(std::sync::Mutex::new(crate::js_dom_bridge::CanvasRegistry::new()));
    register_dom_callbacks(&mut sandbox, &mutations, &dom_html, &page_url, &canvas_registry, None);

    // get：data-user-id → dataset.userId（camelCase 键）。
    sandbox
        .execute("globalThis.__r = document.querySelector('#d').dataset.userId;")
        .unwrap();
    assert_eq!(sandbox.execute("globalThis.__r").unwrap().value, "42");
    // 不存在的键 → undefined。
    assert_eq!(
        sandbox
            .execute("document.querySelector('#d').dataset.nope")
            .unwrap()
            .value,
        "undefined"
    );
    // 枚举：Object.keys → data-* 的 camelCase 键（userId,role）。
    sandbox
        .execute("globalThis.__k = Object.keys(document.querySelector('#d').dataset).join(',');")
        .unwrap();
    assert_eq!(sandbox.execute("globalThis.__k").unwrap().value, "userId,role");
    // has：'userId' in dataset。
    assert_eq!(
        sandbox
            .execute("'userId' in document.querySelector('#d').dataset")
            .unwrap()
            .value,
        "true"
    );
    // set：dataset.newKey = 'x' → 记 SetAttr(data-new-key=x) mutation（camelCase→kebab）。
    sandbox
        .execute("document.querySelector('#d').dataset.newKey = 'x';")
        .unwrap();
    let set_val = mutations.lock().unwrap().iter().find_map(|m| match m {
        DomMutation::SetAttr { name, value, .. } if name == "data-new-key" => Some(value.clone()),
        _ => None,
    });
    assert_eq!(
        set_val.as_deref(),
        Some("x"),
        "dataset.newKey=x 应记 SetAttr data-new-key=x"
    );
}

#[test]
fn test_boolean_reflected_property_e2e() {
    // 端到端：boolean reflected property（hidden/checked/disabled/selected）——getter 属性存在性，
    // setter truthy→设存在 / falsy→真移除（修正旧 fallthrough 写空串致 falsy 仍 present 的 bug）。
    use std::sync::{Arc, Mutex};
    use zero_script_sandbox::{Sandbox, V8Sandbox};
    let config = zero_script_sandbox::SandboxConfig {
        persistent_context: true,
        ..Default::default()
    };
    let mut sandbox = V8Sandbox::with_config(config).unwrap();
    sandbox.execute(generate_js_dom_shim()).unwrap();
    let mutations: Arc<Mutex<Vec<DomMutation>>> = Arc::new(Mutex::new(vec![]));
    let dom_html: Arc<Mutex<String>> = Arc::new(Mutex::new(
        "<html><body><input id='cb' type='checkbox' checked><input id='cb2' type='checkbox'></body></html>".to_string(),
    ));
    let page_url: Arc<Mutex<String>> = Arc::new(Mutex::new("about:blank".to_string()));
    let canvas_registry: std::sync::Arc<std::sync::Mutex<crate::js_dom_bridge::CanvasRegistry>> =
        std::sync::Arc::new(std::sync::Mutex::new(crate::js_dom_bridge::CanvasRegistry::new()));
    register_dom_callbacks(&mut sandbox, &mutations, &dom_html, &page_url, &canvas_registry, None);

    // getter：预置 checked → true；无 checked → false；无 hidden → false（presence，非 stale）。
    assert_eq!(
        sandbox.execute("document.querySelector('#cb').checked").unwrap().value,
        "true"
    );
    assert_eq!(
        sandbox.execute("document.querySelector('#cb2').checked").unwrap().value,
        "false"
    );
    assert_eq!(
        sandbox.execute("document.querySelector('#cb').hidden").unwrap().value,
        "false"
    );

    // setter truthy：cb2.checked = true → 记 SetAttr(checked='')（presence）。
    sandbox
        .execute("document.querySelector('#cb2').checked = true;")
        .unwrap();
    // setter falsy：cb.checked = false → 记 RemoveAttr(checked)（真移除，修正 bug）。
    sandbox
        .execute("document.querySelector('#cb').checked = false;")
        .unwrap();
    // hidden setter truthy → SetAttr(hidden='')。
    sandbox.execute("document.querySelector('#cb').hidden = true;").unwrap();

    let ms = mutations.lock().unwrap();
    let has_set = |sel: &str, name: &str| {
        ms.iter().any(|m| match m {
            DomMutation::SetAttr { selector, name: n, .. } => selector == sel && n == name,
            _ => false,
        })
    };
    let has_rem = |sel: &str, name: &str| {
        ms.iter().any(|m| match m {
            DomMutation::RemoveAttr { selector, name: n } => selector == sel && n == name,
            _ => false,
        })
    };
    assert!(has_set("#cb2", "checked"), "cb2.checked=true 应记 SetAttr(checked)");
    assert!(
        has_rem("#cb", "checked"),
        "cb.checked=false 应记 RemoveAttr(checked)（修正 bug）"
    );
    assert!(has_set("#cb", "hidden"), "cb.hidden=true 应记 SetAttr(hidden)");
}

#[test]
fn test_layout_geometry_e2e() {
    // 端到端：offsetWidth/offsetHeight/clientWidth/offsetTop/offsetLeft 从 rect 派生。
    // rect bridge 不在 register_dom_callbacks，测试注册 mock __zw_getBoundingClientRect。
    use std::sync::{Arc, Mutex};
    use zero_script_sandbox::{Sandbox, V8Sandbox};
    let config = zero_script_sandbox::SandboxConfig {
        persistent_context: true,
        ..Default::default()
    };
    let mut sandbox = V8Sandbox::with_config(config).unwrap();
    sandbox.execute(generate_js_dom_shim()).unwrap();
    let mutations: Arc<Mutex<Vec<DomMutation>>> = Arc::new(Mutex::new(vec![]));
    let dom_html: Arc<Mutex<String>> =
        Arc::new(Mutex::new("<html><body><div id='d'>x</div></body></html>".to_string()));
    let page_url: Arc<Mutex<String>> = Arc::new(Mutex::new("about:blank".to_string()));
    let canvas_registry: std::sync::Arc<std::sync::Mutex<crate::js_dom_bridge::CanvasRegistry>> =
        std::sync::Arc::new(std::sync::Mutex::new(crate::js_dom_bridge::CanvasRegistry::new()));
    register_dom_callbacks(&mut sandbox, &mutations, &dom_html, &page_url, &canvas_registry, None);
    // mock rect bridge：selector → 固定 rect "10,20,100,50"；handle（createElement，以 '__' 开头，
    // detached）→ 空串（无 rect，匹配真实 detached 元素无布局几何语义）。
    sandbox.register_callback(
        "__zw_getBoundingClientRect",
        Box::new(|args| match args.first() {
            Some(s) if s.starts_with("__") => String::new(),
            _ => "10,20,100,50".to_string(),
        }),
    );

    // offsetWidth/Height = rect border-box w/h（精确）。
    assert_eq!(
        sandbox
            .execute("document.querySelector('#d').offsetWidth")
            .unwrap()
            .value,
        "100"
    );
    assert_eq!(
        sandbox
            .execute("document.querySelector('#d').offsetHeight")
            .unwrap()
            .value,
        "50"
    );
    // clientWidth/Height ≈ offset（content-box 近似）。
    assert_eq!(
        sandbox
            .execute("document.querySelector('#d').clientWidth")
            .unwrap()
            .value,
        "100"
    );
    assert_eq!(
        sandbox
            .execute("document.querySelector('#d').clientHeight")
            .unwrap()
            .value,
        "50"
    );
    // offsetTop/Left = 相对 offsetParent padding edge；offsetParent=非定位 body
    // fallback 锚时相对初始 containing block（R6920：含 body 自身 margin 偏移，
    // Chrome 行为——mock 下 #d 与 body 同 rect "10,20,100,50"、body 无 border →
    // ICB 锚 20,10；旧减法语义 0,0 已废）。
    assert_eq!(
        sandbox.execute("document.querySelector('#d').offsetTop").unwrap().value,
        "20"
    );
    assert_eq!(
        sandbox
            .execute("document.querySelector('#d').offsetLeft")
            .unwrap()
            .value,
        "10"
    );
    // visibility 检查（修旧 undefined>0=false bug）。
    assert_eq!(
        sandbox
            .execute("document.querySelector('#d').offsetWidth > 0")
            .unwrap()
            .value,
        "true"
    );
    // scrollWidth/scrollHeight ≈ client 尺寸（无 overflow 数据，近似）。
    assert_eq!(
        sandbox
            .execute("document.querySelector('#d').scrollWidth")
            .unwrap()
            .value,
        "100"
    );
    assert_eq!(
        sandbox
            .execute("document.querySelector('#d').scrollHeight")
            .unwrap()
            .value,
        "50"
    );
    // scrollTop/scrollLeft：无滚动状态 → 恒 0。
    assert_eq!(
        sandbox.execute("document.querySelector('#d').scrollTop").unwrap().value,
        "0"
    );
    assert_eq!(
        sandbox
            .execute("document.querySelector('#d').scrollLeft")
            .unwrap()
            .value,
        "0"
    );
    // offsetParent：有 rect（已渲染）→ 非 null（body proxy 近似），匹配 `=== null` 可见性判定。
    assert_eq!(
        sandbox
            .execute("document.querySelector('#d').offsetParent !== null")
            .unwrap()
            .value,
        "true"
    );
    // createElement 元素（无 rect）→ offsetParent = null（detached 语义）。
    assert_eq!(
        sandbox
            .execute("document.createElement('div').offsetParent === null")
            .unwrap()
            .value,
        "true"
    );
}

#[test]
fn test_scroll_position_tracking_r3047() {
    // R3047：scroll 位置追踪。headless 无真视口滚动，旧 scrollTop/scrollLeft 恒 0、scrollTo/scrollBy/scroll no-op、
    // window.scrollX/Y 恒 0。本切片改 JS-side 状态追踪：程序化滚动 round-trip 自洽（scroll-tracking 库可用）。
    use std::sync::{Arc, Mutex};
    use zero_script_sandbox::{Sandbox, V8Sandbox};
    let config = zero_script_sandbox::SandboxConfig { persistent_context: true, ..Default::default() };
    let mut sandbox = V8Sandbox::with_config(config).unwrap();
    sandbox.execute(generate_js_dom_shim()).unwrap();
    let mutations: Arc<Mutex<Vec<DomMutation>>> = Arc::new(Mutex::new(vec![]));
    let dom_html: Arc<Mutex<String>> = Arc::new(Mutex::new(
        "<html><body><div id='d'>x</div></body></html>".to_string(),
    ));
    let page_url: Arc<Mutex<String>> = Arc::new(Mutex::new("about:blank".to_string()));
    let canvas_registry: std::sync::Arc<std::sync::Mutex<crate::js_dom_bridge::CanvasRegistry>> =
        std::sync::Arc::new(std::sync::Mutex::new(crate::js_dom_bridge::CanvasRegistry::new()));
    register_dom_callbacks(&mut sandbox, &mutations, &dom_html, &page_url, &canvas_registry, None);

    // ① element scrollTop/scrollLeft set→get round-trip（旧 set 写垃圾 attr scrolltop=、get 恒 0）。
    sandbox
        .execute(
            "var d = document.getElementById('d');\
             d.scrollTop = 100;\
             d.scrollLeft = 50;\
             globalThis.__st = String(d.scrollTop);\
             globalThis.__sl = String(d.scrollLeft);",
        )
        .unwrap();
    assert_eq!(sandbox.execute("globalThis.__st").unwrap().value, "100", "el.scrollTop=100 后读 100（round-trip）");
    assert_eq!(sandbox.execute("globalThis.__sl").unwrap().value, "50", "el.scrollLeft=50 后读 50（round-trip）");

    // ② element scrollTo(x,y) / scrollTo({top,left}) / scrollBy 设 scrollTop/scrollLeft。
    sandbox
        .execute(
            "d.scrollTo(0, 200);\
             globalThis.__st2 = String(d.scrollTop);\
             d.scrollTo({ left: 30, top: 80 });\
             globalThis.__st3 = String(d.scrollTop);\
             globalThis.__sl3 = String(d.scrollLeft);\
             d.scrollBy(0, 20);\
             globalThis.__st4 = String(d.scrollTop);",
        )
        .unwrap();
    assert_eq!(sandbox.execute("globalThis.__st2").unwrap().value, "200", "scrollTo(0,200) → scrollTop=200");
    assert_eq!(sandbox.execute("globalThis.__st3").unwrap().value, "80", "scrollTo({{top:80}}) → scrollTop=80（options 形式）");
    assert_eq!(sandbox.execute("globalThis.__sl3").unwrap().value, "30", "scrollTo({{left:30}}) → scrollLeft=30");
    assert_eq!(sandbox.execute("globalThis.__st4").unwrap().value, "100", "scrollBy(0,20) → scrollTop=80+20=100（增量）");

    // ③ window scroll：scrollTo/scrollBy 更新 scrollX/scrollY/pageXOffset/pageYOffset（旧恒 0）。
    sandbox
        .execute(
            "window.scrollTo(0, 500);\
             globalThis.__sy = String(window.scrollY);\
             globalThis.__py = String(window.pageYOffset);\
             globalThis.__sx0 = String(window.scrollX);\
             window.scrollTo(300, 0);\
             globalThis.__sx = String(window.scrollX);\
             globalThis.__px = String(window.pageXOffset);\
             window.scrollBy(0, 25);\
             globalThis.__sy2 = String(window.scrollY);",
        )
        .unwrap();
    assert_eq!(sandbox.execute("globalThis.__sy").unwrap().value, "500", "window.scrollTo(0,500) → scrollY=500");
    assert_eq!(sandbox.execute("globalThis.__py").unwrap().value, "500", "pageYOffset=scrollY=500（别名）");
    assert_eq!(sandbox.execute("globalThis.__sx0").unwrap().value, "0", "scrollX=0（scrollTo(0,500) 未设 x）");
    assert_eq!(sandbox.execute("globalThis.__sx").unwrap().value, "300", "window.scrollTo(300,0) → scrollX=300");
    assert_eq!(sandbox.execute("globalThis.__px").unwrap().value, "300", "pageXOffset=scrollX=300（别名）");
    assert_eq!(sandbox.execute("globalThis.__sy2").unwrap().value, "25", "scrollBy(0,25) → scrollY=0+25=25（增量，scrollTo(300,0) 重置 y）");

    // ④ window.scroll（scrollTo 别名）负值 clamp 0（视口滚动不可负）；R5365：element
    // scrollTop 负值原样保留（cssom-view-1 §11.2 反向滚动容器 rtl ^ row-reverse 内联
    // 轴 / column-reverse 块轴值域 [-scrollAmount, 0]——shim 无布局信息，范围钳制在
    // paint 侧归一，painter normalized_scroll_offset）。
    sandbox
        .execute(
            "window.scroll(0, 0);\
             window.scroll(0, -100);\
             globalThis.__neg = String(window.scrollY);\
             d.scrollTop = -50;\
             globalThis.__negEl = String(d.scrollTop);",
        )
        .unwrap();
    assert_eq!(sandbox.execute("globalThis.__neg").unwrap().value, "0", "scroll(0,-100) 负值 clamp → scrollY=0");
    assert_eq!(sandbox.execute("globalThis.__negEl").unwrap().value, "-50", "scrollTop=-50 负值保留（反向容器值域，paint 侧归一）");

    // ⑤ 回归守卫：scrollIntoView 为 no-op（不抛）；多元素 scroll 状态隔离。
    sandbox
        .execute(
            "globalThis.__siv = 'ok';\
             try { d.scrollIntoView(); d.scrollIntoView({ block: 'start' }); } catch(e){ globalThis.__siv = 'err'; }\
             var b = document.createElement('div');\
             b.scrollTop = 7;\
             globalThis.__iso = String(b.scrollTop);",
        )
        .unwrap();
    assert_eq!(sandbox.execute("globalThis.__siv").unwrap().value, "ok", "scrollIntoView() no-op 不抛");
    assert_eq!(sandbox.execute("globalThis.__iso").unwrap().value, "7", "createElement 元素 scrollTop round-trip");
    assert_eq!(sandbox.execute("globalThis.__negEl").unwrap().value, "-50", "d.scrollTop 独立（④ 设 -50 保留），不串 b");
}

#[test]
fn test_scroll_event_dispatch_r3051() {
    // R3051：scroll 事件派发（R3047 follow-up）。scrollTo/scrollBy/scrollTop= 后派发 'scroll' Event——
    // element 经 _dispatchWithBubble（element 'scroll' listener），window 经 globalThis.dispatchEvent（window listener）。
    // headless 同步派发（real browser 异步 + coalesce，documented 近似）。scroll-listener 代码可触发。
    use std::sync::{Arc, Mutex};
    use zero_script_sandbox::{Sandbox, V8Sandbox};
    let config = zero_script_sandbox::SandboxConfig { persistent_context: true, ..Default::default() };
    let mut sandbox = V8Sandbox::with_config(config).unwrap();
    sandbox.execute(generate_js_dom_shim()).unwrap();
    let mutations: Arc<Mutex<Vec<DomMutation>>> = Arc::new(Mutex::new(vec![]));
    let dom_html: Arc<Mutex<String>> = Arc::new(Mutex::new(
        "<html><body><div id='d'>x</div></body></html>".to_string(),
    ));
    let page_url: Arc<Mutex<String>> = Arc::new(Mutex::new("about:blank".to_string()));
    let canvas_registry: std::sync::Arc<std::sync::Mutex<crate::js_dom_bridge::CanvasRegistry>> =
        std::sync::Arc::new(std::sync::Mutex::new(crate::js_dom_bridge::CanvasRegistry::new()));
    register_dom_callbacks(&mut sandbox, &mutations, &dom_html, &page_url, &canvas_registry, None);

    // ① element scrollTo → 派发 'scroll' 到元素 listener（event.type + target）。
    sandbox
        .execute(
            "var d = document.getElementById('d');\
             globalThis.__elType = 'none'; globalThis.__elTarget = 'none';\
             d.addEventListener('scroll', function(e){ globalThis.__elType = e.type; globalThis.__elTarget = (e.target === d) ? 'd' : 'other'; });\
             d.scrollTo(0, 100);",
        )
        .unwrap();
    assert_eq!(sandbox.execute("globalThis.__elType").unwrap().value, "scroll", "element scrollTo → 'scroll' 事件（type）");
    assert_eq!(sandbox.execute("globalThis.__elTarget").unwrap().value, "d", "scroll 事件 target=元素自身");

    // ② element scrollTop= / scrollBy → 亦派发 'scroll'（计数）。
    sandbox
        .execute(
            "globalThis.__elCount = 0;\
             d.addEventListener('scroll', function(){ globalThis.__elCount++; });\
             d.scrollTop = 50;\
             d.scrollBy(0, 10);",
        )
        .unwrap();
    assert_eq!(sandbox.execute("globalThis.__elCount").unwrap().value, "2", "scrollTop= + scrollBy 各派发一次（count=2）");

    // ③ window scrollTo/scrollBy → 派发 'scroll' 到 window listener。刀k295 F9：
    // 视口 scroll 改 spec 异步（update-the-rendering 步序——CSSOM View document
    // scroll steps；microtask_after_script/raf 两页 scroll listener 同步抢跑
    // promise 链红面），程序化滚动手合批 drain 一次（real browser 异步 coalesce
    // 同款；element 臂同步不变）。englib 无 host setTimeout，task 兜底回落
    // queueMicrotask，execute 末尾 checkpoint drain。
    sandbox
        .execute(
            "globalThis.__winCount = 0;\
             window.addEventListener('scroll', function(){ globalThis.__winCount++; });\
             window.scrollTo(0, 200);\
             window.scrollBy(0, 25);",
        )
        .unwrap();
    assert_eq!(sandbox.execute("globalThis.__winCount").unwrap().value, "1", "window scrollTo + scrollBy 合批 drain 派发一次（coalesce count=1）");

    // ④ scroll 事件不冒泡（spec bubbles=false）——子元素 scroll 不触父 listener。
    sandbox
        .execute(
            "globalThis.__parentCount = 0;\
             document.body.addEventListener('scroll', function(){ globalThis.__parentCount++; });\
             d.scrollTo(0, 5);",
        )
        .unwrap();
    assert_eq!(sandbox.execute("globalThis.__parentCount").unwrap().value, "0", "scroll 不冒泡（父 body listener 不触，spec bubbles=false）");
}

#[test]
fn test_user_scroll_hook_r3253() {
    // R3253：宿主「用户滚动」钩子 `__zw_user_scroll(dx,dy)`——renderer 收到 browser IPC ScrollEventParams 时
    // 注入。验证：① 派 'scroll' 到 window listener；② 累积更新 window.scrollY（跟踪用户滚动）；③ **绕过页面
    // 覆写的 `globalThis.scrollBy`**（real browser 的 scroll 事件由实际滚动派发，不受页面 JS 影响——区别于
    // 直接调 scrollBy，页面覆写 scrollBy 不应阻断用户滚动通知）。复用 R3051 _zwFireScroll 派发路径。
    use std::sync::{Arc, Mutex};
    use zero_script_sandbox::{Sandbox, V8Sandbox};
    let config = zero_script_sandbox::SandboxConfig { persistent_context: true, ..Default::default() };
    let mut sandbox = V8Sandbox::with_config(config).unwrap();
    sandbox.execute(generate_js_dom_shim()).unwrap();
    let mutations: Arc<Mutex<Vec<DomMutation>>> = Arc::new(Mutex::new(vec![]));
    let dom_html: Arc<Mutex<String>> = Arc::new(Mutex::new(
        "<html><body><div id='d'>x</div></body></html>".to_string(),
    ));
    let page_url: Arc<Mutex<String>> = Arc::new(Mutex::new("about:blank".to_string()));
    let canvas_registry: std::sync::Arc<std::sync::Mutex<crate::js_dom_bridge::CanvasRegistry>> =
        std::sync::Arc::new(std::sync::Mutex::new(crate::js_dom_bridge::CanvasRegistry::new()));
    register_dom_callbacks(&mut sandbox, &mutations, &dom_html, &page_url, &canvas_registry, None);

    // ① __zw_user_scroll(0, 50) → window 'scroll' listener 触发 + window.scrollY 累积为 50。
    sandbox
        .execute(
            "globalThis.__winCount = 0;\
             window.addEventListener('scroll', function(){ globalThis.__winCount++; });\
             __zw_user_scroll(0, 50);",
        )
        .unwrap();
    assert_eq!(sandbox.execute("globalThis.__winCount").unwrap().value, "1", "__zw_user_scroll 派发 'scroll'（window listener）");
    assert_eq!(sandbox.execute("window.scrollY").unwrap().value, "50", "__zw_user_scroll 更新 window.scrollY（跟踪用户滚动）");

    // ② 再次 __zw_user_scroll(0, 30) → 累积 scrollY=80，listener count=2（每次用户滚动一事件）。
    sandbox.execute("__zw_user_scroll(0, 30);").unwrap();
    assert_eq!(sandbox.execute("window.scrollY").unwrap().value, "80", "scrollY 累积（50+30=80）");
    assert_eq!(sandbox.execute("globalThis.__winCount").unwrap().value, "2", "第二次用户滚动再派一事件");

    // ③ **绕过页面覆写的 scrollBy**——页面覆写 globalThis.scrollBy 为 no-op 后，__zw_user_scroll 仍派 scroll。
    sandbox
        .execute(
            "globalThis.scrollBy = function(){ /* 页面覆写：吞掉 */ };\
             __zw_user_scroll(0, 20);",
        )
        .unwrap();
    assert_eq!(sandbox.execute("globalThis.__winCount").unwrap().value, "3", "页面覆写 scrollBy 后，__zw_user_scroll 仍派 'scroll'（绕过覆写，real browser 语义）");
    assert_eq!(sandbox.execute("window.scrollY").unwrap().value, "100", "覆写 scrollBy 后 scrollY 仍更新（80+20=100）");
}

#[test]
fn test_user_resize_hook_r3254() {
    // R3254：宿主「视口尺寸变化」钩子 `__zw_user_resize(w,h)`——renderer 收到 browser IPC SetViewportParams
    // 时注入。验证：① 派 'resize' 到 window listener；② 更新 innerWidth/innerHeight（+ outer）到新值；
    // ③ 多次变化累积派发（每次一事件）。响应式 JS（resize listener / innerWidth watcher / matchMedia）依赖。
    use std::sync::{Arc, Mutex};
    use zero_script_sandbox::{Sandbox, V8Sandbox};
    let config = zero_script_sandbox::SandboxConfig { persistent_context: true, ..Default::default() };
    let mut sandbox = V8Sandbox::with_config(config).unwrap();
    sandbox.execute(generate_js_dom_shim()).unwrap();
    let mutations: Arc<Mutex<Vec<DomMutation>>> = Arc::new(Mutex::new(vec![]));
    let dom_html: Arc<Mutex<String>> = Arc::new(Mutex::new(
        "<html><body><div id='d'>x</div></body></html>".to_string(),
    ));
    let page_url: Arc<Mutex<String>> = Arc::new(Mutex::new("about:blank".to_string()));
    let canvas_registry: std::sync::Arc<std::sync::Mutex<crate::js_dom_bridge::CanvasRegistry>> =
        std::sync::Arc::new(std::sync::Mutex::new(crate::js_dom_bridge::CanvasRegistry::new()));
    register_dom_callbacks(&mut sandbox, &mutations, &dom_html, &page_url, &canvas_registry, None);

    // 初始 innerWidth/innerHeight = 1280/800（part01.js:1527 默认）。
    assert_eq!(sandbox.execute("globalThis.innerWidth").unwrap().value, "1280", "初始 innerWidth=1280（默认）");

    // ① __zw_user_resize(1024, 768) → window 'resize' listener 触发 + innerWidth/innerHeight 更新。
    sandbox
        .execute(
            "globalThis.__rsCount = 0; globalThis.__rsType = 'none';\
             window.addEventListener('resize', function(e){ globalThis.__rsCount++; globalThis.__rsType = e.type; });\
             __zw_user_resize(1024, 768);",
        )
        .unwrap();
    assert_eq!(sandbox.execute("globalThis.__rsCount").unwrap().value, "1", "__zw_user_resize 派发 'resize'（window listener）");
    assert_eq!(sandbox.execute("globalThis.__rsType").unwrap().value, "resize", "resize 事件 type=resize");
    assert_eq!(sandbox.execute("globalThis.innerWidth").unwrap().value, "1024", "innerWidth 更新为新值");
    assert_eq!(sandbox.execute("globalThis.innerHeight").unwrap().value, "768", "innerHeight 更新为新值");
    assert_eq!(sandbox.execute("globalThis.outerWidth").unwrap().value, "1024", "outerWidth 跟随（headless outer≈inner）");

    // ② 再次变化 → 累积 innerWidth=640，listener count=2。
    sandbox.execute("__zw_user_resize(640, 480);").unwrap();
    assert_eq!(sandbox.execute("globalThis.innerWidth").unwrap().value, "640", "innerWidth 再次更新（1024→640）");
    assert_eq!(sandbox.execute("globalThis.__rsCount").unwrap().value, "2", "第二次 resize 再派一事件");
}

#[test]
fn test_form_reset_submit_methods_r3048() {
    // R3048：HTMLFormElement 方法 reset/requestSubmit/submit。旧缺（get trap 未拦 → form.reset() 抛 not-a-function）。
    // reset：dispatch cancelable 'reset' 事件 + 未取消则把控件恢复 defaultValue/defaultChecked/defaultSelected。
    // requestSubmit：dispatch submit SubmitEvent；submit：no-op（headless 无导航）。
    use std::sync::{Arc, Mutex};
    use zero_script_sandbox::{Sandbox, V8Sandbox};
    let config = zero_script_sandbox::SandboxConfig { persistent_context: true, ..Default::default() };
    let mut sandbox = V8Sandbox::with_config(config).unwrap();
    sandbox.execute(generate_js_dom_shim()).unwrap();
    let mutations: Arc<Mutex<Vec<DomMutation>>> = Arc::new(Mutex::new(vec![]));
    let dom_html: Arc<Mutex<String>> = Arc::new(Mutex::new(
        "<html><body>\
         <form id='f'>\
           <input id='t' type='text' value='default-text'>\
           <input id='c' type='checkbox' checked>\
           <select id='s'><option>a</option><option id='o2' selected>b</option></select>\
           <textarea id='ta'>default-area</textarea>\
           <button id='sb' type='submit'>s</button>\
         </form>\
         </body></html>"
            .to_string(),
    ));
    let page_url: Arc<Mutex<String>> = Arc::new(Mutex::new("about:blank".to_string()));
    let canvas_registry: std::sync::Arc<std::sync::Mutex<crate::js_dom_bridge::CanvasRegistry>> =
        std::sync::Arc::new(std::sync::Mutex::new(crate::js_dom_bridge::CanvasRegistry::new()));
    register_dom_callbacks(&mut sandbox, &mutations, &dom_html, &page_url, &canvas_registry, None);

    // ① 初始状态 + 用户改值后，reset() 把控件恢复 default。
    sandbox
        .execute(
            "var f = document.getElementById('f');\
             var t = document.getElementById('t'), c = document.getElementById('c');\
             var s = document.getElementById('s'), ta = document.getElementById('ta');\
             t.value = 'changed-text';\
             c.checked = false;\
             ta.value = 'changed-area';\
             s.value = 'a';\
             globalThis.__beforeT = t.value;\
             globalThis.__beforeC = String(c.checked);\
             f.reset();\
             globalThis.__afterT = t.value;\
             globalThis.__afterC = String(c.checked);\
             globalThis.__afterTa = ta.value;",
        )
        .unwrap();
    assert_eq!(sandbox.execute("globalThis.__beforeT").unwrap().value, "changed-text", "reset 前 t.value=changed-text");
    assert_eq!(sandbox.execute("globalThis.__beforeC").unwrap().value, "false", "reset 前 c.checked=false（用户取消）");
    assert_eq!(sandbox.execute("globalThis.__afterT").unwrap().value, "default-text", "reset 后 t.value 恢复 defaultValue");
    assert_eq!(sandbox.execute("globalThis.__afterC").unwrap().value, "true", "reset 后 c.checked 恢复 defaultChecked=true");
    // 注：textarea defaultValue 未单独追踪（value=live text）→ reset 不还原 textarea（documented 限制）；ta 留在表单不影响其他控件 reset。

    // ② 'reset' 事件派发（bubbles，cancelable）——listener 收到。
    sandbox
        .execute(
            "globalThis.__resetFired = 'no';\
             var f2 = document.getElementById('f');\
             f2.addEventListener('reset', function(){ globalThis.__resetFired = 'yes'; });\
             f2.reset();",
        )
        .unwrap();
    assert_eq!(sandbox.execute("globalThis.__resetFired").unwrap().value, "yes", "reset 事件派发到 form listener");

    // ③ preventDefault('reset') → 控件不重置。
    sandbox
        .execute(
            "var f3 = document.getElementById('f');\
             var t3 = document.getElementById('t');\
             t3.value = 'keep-this';\
             f3.addEventListener('reset', function(e){ e.preventDefault(); });\
             f3.reset();\
             globalThis.__pdT = t3.value;",
        )
        .unwrap();
    assert_eq!(sandbox.execute("globalThis.__pdT").unwrap().value, "keep-this", "preventDefault('reset') → 控件不重置");

    // ④ requestSubmit() 派发 submit 事件（cancelable，含 submitter）——headless 无导航（不抛即可）。
    // FV M3：submitter 须有 form owner（spec §4.10.5.5——detached submitter 抛 NotFoundError，
    // WPT form-requestsubmit 用例）——用 form 内 sel-based submit 按钮作 submitter。
    sandbox
        .execute(
            "globalThis.__submitFired = 'no';\
             globalThis.__submitter = 'none';\
             var f4 = document.getElementById('f');\
             f4.addEventListener('submit', function(e){ globalThis.__submitFired = 'yes'; globalThis.__submitter = (e.submitter && e.submitter.id) || 'null'; });\
             f4.requestSubmit(document.getElementById('sb'));\
             globalThis.__rsType = 'ok';",
        )
        .unwrap();
    assert_eq!(sandbox.execute("globalThis.__submitFired").unwrap().value, "yes", "requestSubmit() 派发 submit 事件");
    assert_eq!(sandbox.execute("globalThis.__submitter").unwrap().value, "sb", "submit 事件 submitter=btn（id=sb）");

    // ⑤ form.submit() 不抛（no-op，headless 无导航）；非 form 元素 reset/submit → undefined。
    sandbox
        .execute(
            "globalThis.__submitNoop = 'ok';\
             try { document.getElementById('f').submit(); } catch(e){ globalThis.__submitNoop = 'err'; }\
             globalThis.__nonFormReset = String(document.getElementById('t').reset);",
        )
        .unwrap();
    assert_eq!(sandbox.execute("globalThis.__submitNoop").unwrap().value, "ok", "form.submit() no-op 不抛");
    assert_eq!(sandbox.execute("globalThis.__nonFormReset").unwrap().value, "undefined", "非 form 元素 .reset → undefined（不误暴露）");
}

#[test]
fn test_form_named_access_shadowing_t2pb1() {
    // t2-pb1 T2（2026-10-02 原钉 fix#19 豁免名单「内建方法不被 named 遮蔽」；
    // s433 翻转钉 [OverrideBuiltins] named-first，2026-11-14）。spec
    // https://html.spec.whatwg.org/multipage/forms.html#the-form-element
    // HTMLFormElement 带 [OverrideBuiltins]，具名 listed 控件遮蔽接口原型成员
    //（WPT form-nameditem「Named elements should override builtins」同面；
    // Chrome 同行为）——原「reset 等不被遮蔽」判读漏读 OverrideBuiltins，
    // fix#19c 点名单退役（part03 gate / part05 五 trap 同步）。三条新不变式：
    // ① 具名控件遮蔽接口成员——checkValidity/reset/requestSubmit/submit 全
    //    返控件非函数（named-first）；
    // ② 内部 Symbol 通道不具名化、不可遮蔽：Symbol.for('zw-form-reset') 仍达
    //    R3048 闭包、Symbol.for('zw-form-elements') 仍达控件集合——宿主
    //    reset 脚本（script_gen R3050）与 s134 激活臂的「表单重置静默
    //    no-op」回归面由通道消解，页面可见语义不受影响；
    // ③ 普通命名控件仍经 named access 直取（f5.fooBar → 控件）。
    use std::sync::{Arc, Mutex};
    use zero_script_sandbox::{Sandbox, V8Sandbox};
    let config = zero_script_sandbox::SandboxConfig { persistent_context: true, ..Default::default() };
    let mut sandbox = V8Sandbox::with_config(config).unwrap();
    let mutations: Arc<Mutex<Vec<DomMutation>>> = Arc::new(Mutex::new(vec![]));
    let dom_html: Arc<Mutex<String>> = Arc::new(Mutex::new(
        "<html><body>\
         <form id='f1'><input name='checkValidity'></form>\
         <form id='f2'><button id='reset' type='reset'>r</button></form>\
         <form id='f3'><input name='requestSubmit'></form>\
         <form id='f4'><button id='submit' type='submit'>s</button></form>\
         <form id='f5'><input name='fooBar'></form>\
         </body></html>"
            .to_string(),
    ));
    let page_url: Arc<Mutex<String>> = Arc::new(Mutex::new("about:blank".to_string()));
    let canvas_registry: std::sync::Arc<std::sync::Mutex<crate::js_dom_bridge::CanvasRegistry>> =
        std::sync::Arc::new(std::sync::Mutex::new(crate::js_dom_bridge::CanvasRegistry::new()));
    register_dom_callbacks(&mut sandbox, &mutations, &dom_html, &page_url, &canvas_registry, None);
    let _document = TestNativeDocument::install(&mut sandbox, &dom_html.lock().unwrap());
    crate::dom_bindings::set_pending_attr_read_source(dom_html.clone(), mutations.clone());
    crate::dom_bindings::set_mutation_record_sink(mutations.clone());
    sandbox.execute("globalThis.__ZW_NATIVE_ROUTE = 1").unwrap();
    sandbox.execute(generate_js_dom_shim()).unwrap();



    sandbox
        .execute(
            "var f1 = document.getElementById('f1'), f2 = document.getElementById('f2');\
             var f3 = document.getElementById('f3'), f4 = document.getElementById('f4');\
             var f5 = document.getElementById('f5');\
             globalThis.__cv = typeof f1.checkValidity;\
             globalThis.__rs = typeof f2.reset;\
             globalThis.__rqs = typeof f3.requestSubmit;\
             globalThis.__sb = typeof f4.submit;\
             globalThis.__na = (f5.fooBar && f5.fooBar.tagName) || 'missing';\
             globalThis.__symReset = typeof f2[Symbol.for('zw-form-reset')];\
             globalThis.__symEls = (function(){var e=f2[Symbol.for('zw-form-elements')];\
               return e && e.length === 1 ? 'collection' : 'missing';})();",
        )
        .unwrap();
    assert_eq!(sandbox.execute("globalThis.__cv").unwrap().value, "object", "`<input name=checkValidity>` 遮蔽 form.checkValidity（named-first [OverrideBuiltins]，返 INPUT 控件）");
    assert_eq!(sandbox.execute("globalThis.__rs").unwrap().value, "object", "`<button id=reset>` 遮蔽 form.reset（named-first；s433 退役 fix#19c 点名单豁免）");
    assert_eq!(sandbox.execute("globalThis.__rqs").unwrap().value, "object", "`<input name=requestSubmit>` 遮蔽 form.requestSubmit（named-first）");
    assert_eq!(sandbox.execute("globalThis.__sb").unwrap().value, "object", "`<button id=submit>` 遮蔽 form.submit（named-first）");
    assert_eq!(sandbox.execute("globalThis.__na").unwrap().value, "INPUT", "普通命名控件仍经 named access 直取（f5.fooBar → 控件）");
    assert_eq!(sandbox.execute("globalThis.__symReset").unwrap().value, "function", "Symbol.for('zw-form-reset') 内部通道不被具名遮蔽（f2.reset 被控件遮蔽后宿主/s134 复位流程仍可达 R3048 闭包）");
    assert_eq!(sandbox.execute("globalThis.__symEls").unwrap().value, "collection", "Symbol.for('zw-form-elements') 内部通道不被具名遮蔽（UA 禁 JS 重置脚本控件集合通道保真）");
}

#[test]
fn test_textarea_default_value_r3049() {
    // R3049 引入 textarea.defaultValue 追踪（闭合 R3048 限制①：defaultValue 返 undefined、
    // form.reset 不还原 textarea）。s127 起 getter 改 live child text content（直接 Text 子
    // 拼接，.value= 不触碰子文本），捕获机制移除——本测试行为断言不变，继续作回归面。
    use std::sync::{Arc, Mutex};
    use zero_script_sandbox::{Sandbox, V8Sandbox};
    let config = zero_script_sandbox::SandboxConfig { persistent_context: true, ..Default::default() };
    let mut sandbox = V8Sandbox::with_config(config).unwrap();
    sandbox.execute(generate_js_dom_shim()).unwrap();
    let mutations: Arc<Mutex<Vec<DomMutation>>> = Arc::new(Mutex::new(vec![]));
    let dom_html: Arc<Mutex<String>> = Arc::new(Mutex::new(
        "<html><body>\
         <form id='f'><textarea id='ta'>initial-text</textarea></form>\
         <textarea id='ta2'>keep-me</textarea>\
         </body></html>"
            .to_string(),
    ));
    let page_url: Arc<Mutex<String>> = Arc::new(Mutex::new("about:blank".to_string()));
    let canvas_registry: std::sync::Arc<std::sync::Mutex<crate::js_dom_bridge::CanvasRegistry>> =
        std::sync::Arc::new(std::sync::Mutex::new(crate::js_dom_bridge::CanvasRegistry::new()));
    register_dom_callbacks(&mut sandbox, &mutations, &dom_html, &page_url, &canvas_registry, None);

    // ① textarea.defaultValue = 初值 textContent（旧返 undefined）。
    sandbox
        .execute("globalThis.__dv = document.getElementById('ta').defaultValue;")
        .unwrap();
    assert_eq!(sandbox.execute("globalThis.__dv").unwrap().value, "initial-text", "textarea.defaultValue=初值 textContent");

    // ② value= 改后 defaultValue 仍保初值（捕获在首写前）。
    sandbox
        .execute(
            "var ta = document.getElementById('ta');\
             ta.value = 'changed';\
             globalThis.__v = ta.value;\
             globalThis.__dv2 = ta.defaultValue;",
        )
        .unwrap();
    assert_eq!(sandbox.execute("globalThis.__v").unwrap().value, "changed", "ta.value='changed'（live text）");
    assert_eq!(sandbox.execute("globalThis.__dv2").unwrap().value, "initial-text", "value= 后 defaultValue 仍保初值 'initial-text'");

    // ③ 先读 defaultValue 再 value= ——defaultValue 捕获不被 value= 覆盖（顺序无关）。
    sandbox
        .execute(
            "var ta2 = document.getElementById('ta2');\
             globalThis.__dvBefore = ta2.defaultValue;\
             ta2.value = 'overwritten';\
             globalThis.__dvAfter = ta2.defaultValue;",
        )
        .unwrap();
    assert_eq!(sandbox.execute("globalThis.__dvBefore").unwrap().value, "keep-me", "value= 前 defaultValue='keep-me'");
    assert_eq!(sandbox.execute("globalThis.__dvAfter").unwrap().value, "keep-me", "value= 后 defaultValue 仍 'keep-me'（不被覆盖）");

    // ④ form.reset() 还原 textarea value 到 defaultValue（闭合 R3048 限制①）。
    sandbox
        .execute(
            "var f = document.getElementById('f');\
             var taF = document.getElementById('ta');\
             taF.value = 'temp';\
             f.reset();\
             globalThis.__afterReset = taF.value;",
        )
        .unwrap();
    assert_eq!(
        sandbox.execute("globalThis.__afterReset").unwrap().value,
        "initial-text",
        "form.reset() 还原 textarea.value 到 defaultValue（闭合 R3048 限制①）"
    );
}

#[test]
fn test_request_idle_callback_e2e() {
    // requestIdleCallback 无 host __zw_setTimeout → 走 _defer fallback（微任务，execute 末尾 drain）。
    // 回调传 IdleDeadline（timeRemaining 近似 50）。cancelIdleCallback 不抛。
    use zero_script_sandbox::{Sandbox, V8Sandbox};
    let config = zero_script_sandbox::SandboxConfig {
        persistent_context: true,
        ..Default::default()
    };
    let mut sandbox = V8Sandbox::with_config(config).unwrap();
    sandbox.execute(generate_js_dom_shim()).unwrap();
    sandbox
        .execute(
            "globalThis.__ric_ran = false;\
             requestIdleCallback(function(d){ globalThis.__ric_ran = true; globalThis.__ric_tr = d.timeRemaining(); });",
        )
        .unwrap();
    // _defer 在上一 execute 末尾 microtask checkpoint drain → 回调已运行。
    assert_eq!(sandbox.execute("globalThis.__ric_ran").unwrap().value, "true");
    assert_eq!(sandbox.execute("globalThis.__ric_tr").unwrap().value, "50");
    // 返 handle 为 number；cancelIdleCallback 不抛。
    assert_eq!(
        sandbox
            .execute("typeof requestIdleCallback(function(){})")
            .unwrap()
            .value,
        "number"
    );
    assert_eq!(sandbox.execute("cancelIdleCallback(1), 'ok'").unwrap().value, "ok");
}

#[test]
fn test_performance_now_e2e() {
    // R2768：performance.now()——DOMHighResTimeStamp（ms，单调，自 time origin 起，子毫秒）。
    // register_dom_callbacks 注册 __zw_performance_now（Instant elapsed ms）。验：typeof number、
    // 非负、两次调用单调非减（Monotonic）。host 未注册时 shim 走 Date.now() 兜底（test_request_idle
    // 路径覆盖，此处测注册后真值）。
    use std::sync::{Arc, Mutex};
    use zero_script_sandbox::{Sandbox, V8Sandbox};
    let config = zero_script_sandbox::SandboxConfig {
        persistent_context: true,
        ..Default::default()
    };
    let mut sandbox = V8Sandbox::with_config(config).unwrap();
    sandbox.execute(generate_js_dom_shim()).unwrap();
    let mutations: Arc<Mutex<Vec<DomMutation>>> = Arc::new(Mutex::new(vec![]));
    let dom_html: Arc<Mutex<String>> = Arc::new(Mutex::new("<html><body></body></html>".to_string()));
    let page_url: Arc<Mutex<String>> = Arc::new(Mutex::new("about:blank".to_string()));
    let canvas_registry: std::sync::Arc<std::sync::Mutex<crate::js_dom_bridge::CanvasRegistry>> =
        std::sync::Arc::new(std::sync::Mutex::new(crate::js_dom_bridge::CanvasRegistry::new()));
    register_dom_callbacks(&mut sandbox, &mutations, &dom_html, &page_url, &canvas_registry, None);

    // performance.now() 返 number。
    assert_eq!(sandbox.execute("typeof performance.now()").unwrap().value, "number");
    // 非负。
    assert_eq!(sandbox.execute("performance.now() >= 0").unwrap().value, "true");
    // 单调非减：连续两次调用 t2 >= t1（host Instant 单调）。
    assert_eq!(
        sandbox
            .execute("var t1 = performance.now(); performance.now() >= t1")
            .unwrap()
            .value,
        "true"
    );
}

#[test]
fn test_navigation_and_resource_timing_host_bridge() {
    use zero_script_sandbox::{Sandbox, V8Sandbox};
    let config = zero_script_sandbox::SandboxConfig {
        persistent_context: true,
        ..Default::default()
    };
    let mut sandbox = V8Sandbox::with_config(config).unwrap();
    sandbox.execute(generate_js_dom_shim()).unwrap();
    sandbox
        .execute(
            "__zwPerfResetForNavigation(1000);\
             __zwPerfRecordResource('https://x.test/a.js','script',1100,1250,\
               {nextHopProtocol:'h2',encodedBodySize:12,decodedBodySize:12,transferSize:12,responseStatus:200});\
             __zwPerfSetNavigationTiming({fetchStart:1000,responseStart:1020,responseEnd:1030,\
               domInteractive:1100,domContentLoadedEventStart:1100,domContentLoadedEventEnd:1100,\
               domComplete:1900,loadEventStart:1900,loadEventEnd:1900,protocol:'h2',\
               transferSize:100,encodedBodySize:100,decodedBodySize:100,responseStatus:200});",
        )
        .unwrap();
    let ok = sandbox
        .execute(
            "(function(){\
               var rs = performance.getEntriesByType('resource');\
               var nav = performance.getEntriesByType('navigation');\
               return rs.length === 1 && rs[0].name === 'https://x.test/a.js' &&\
                 rs[0].startTime === 100 && rs[0].duration === 150 && rs[0].nextHopProtocol === 'h2' &&\
                 nav.length === 1 && nav[0].domContentLoadedEventEnd === 100 &&\
                 nav[0].loadEventEnd === 900 && nav[0].nextHopProtocol === 'h2' &&\
                 performance.timing.fetchStart === 0 && performance.timing.loadEventEnd === 900 &&\
                 performance.timeOrigin === 1000;\
             })()",
        )
        .unwrap();
    assert_eq!(ok.value, "true");
}

#[test]
fn test_atob_btoa_crypto_randomuuid_r2770() {
    // R2770：atob/btoa（Base64）+ crypto.randomUUID（UUID v4）。纯 JS（shim），无 host 回调。
    // probe 确认 V8 不提供这些 Web API（全 undefined）。btoa 对 >255（非 Latin-1）抛；atob 容错；
    // randomUUID 返 v4 格式 + 唯一。
    use zero_script_sandbox::{Sandbox, V8Sandbox};
    let config = zero_script_sandbox::SandboxConfig {
        persistent_context: true,
        ..Default::default()
    };
    let mut sandbox = V8Sandbox::with_config(config).unwrap();
    sandbox.execute(generate_js_dom_shim()).unwrap();

    // btoa / atob round-trip（Chromium 锚定：btoa('hello')='aGVsbG8='）。
    assert_eq!(sandbox.execute("btoa('hello')").unwrap().value, "aGVsbG8=");
    assert_eq!(sandbox.execute("atob('aGVsbG8=')").unwrap().value, "hello");
    assert_eq!(sandbox.execute("atob(btoa('ZeroWeb!'))").unwrap().value, "ZeroWeb!");
    // btoa 对 >255 抛 InvalidCharacterError（spec）。
    assert_eq!(
        sandbox
            .execute("try { btoa('\\u0100'); 'no-throw' } catch (e) { 'threw' }")
            .unwrap()
            .value,
        "threw"
    );
    // crypto.randomUUID：UUID v4 格式（8-4-4-4-12，version=4，variant∈89ab）。
    assert_eq!(
        sandbox
            .execute(
                "var u = crypto.randomUUID(); \
                 /^[0-9a-f]{8}-[0-9a-f]{4}-4[0-9a-f]{3}-[89ab][0-9a-f]{3}-[0-9a-f]{12}$/.test(u)"
            )
            .unwrap()
            .value,
        "true"
    );
    // 唯一性（两次调用不同）。
    assert_eq!(
        sandbox
            .execute("crypto.randomUUID() !== crypto.randomUUID()")
            .unwrap()
            .value,
        "true"
    );
}

#[test]
fn test_crypto_get_random_values_r2775() {
    // R2775：crypto.getRandomValues（TypedArray 字节填充，Math.random-based 同 randomUUID 一致）。
    // 填底层字节 buffer → 任意 typed 视图随机值；spec 限 TypedArray + ≤65536 字节。
    use zero_script_sandbox::{Sandbox, V8Sandbox};
    let config = zero_script_sandbox::SandboxConfig {
        persistent_context: true,
        ..Default::default()
    };
    let mut sandbox = V8Sandbox::with_config(config).unwrap();
    sandbox.execute(generate_js_dom_shim()).unwrap();

    // 返回同一数组 + 长度不变 + 每字节在 [0,256)（已填充）。
    assert_eq!(
        sandbox
            .execute(
                "var a = new Uint8Array(4); var r = crypto.getRandomValues(a);\
                 r === a && a.length === 4 && a[0] >= 0 && a[0] < 256 && a[3] >= 0 && a[3] < 256"
            )
            .unwrap()
            .value,
        "true"
    );
    // Uint32Array 经字节 buffer 填充 → 随机 Uint32（值在 [0, 2^32)）。
    assert_eq!(
        sandbox
            .execute(
                "var u = crypto.getRandomValues(new Uint32Array(1));\
                 u[0] >= 0 && u[0] < 4294967296"
            )
            .unwrap()
            .value,
        "true"
    );
    // >65536 字节抛 QuotaExceededError（spec；WPT getRandomValues.any.js「Large length」组，
    // assert_throws_quotaexceedederror 校验 requested/quota 属性与全局构造器身份）。
    assert_eq!(
        sandbox
            .execute("try { crypto.getRandomValues(new Uint8Array(65537)); 'no-throw' } catch (e) { 'threw' }")
            .unwrap()
            .value,
        "threw"
    );
    assert_eq!(
        sandbox
            .execute("try { crypto.getRandomValues(new Uint8Array(65537)); '' } catch (e) { e.name + '|' + e.code + '|' + (e.requested === null) }")
            .unwrap()
            .value,
        "QuotaExceededError|22|true"
    );
    // webcrypto M2：Float* 与 DataView 抛 TypeMismatchError（spec 仅整数 TypedArray；
    // WPT getRandomValues.any.js「Float arrays」/「DataView」组）。
    assert_eq!(
        sandbox
            .execute("try { crypto.getRandomValues(new Float32Array(6)); 'no-throw' } catch (e) { e.name }")
            .unwrap()
            .value,
        "TypeMismatchError"
    );
    assert_eq!(
        sandbox
            .execute("try { crypto.getRandomValues(new DataView(new ArrayBuffer(6))); 'no-throw' } catch (e) { e.name }")
            .unwrap()
            .value,
        "TypeMismatchError"
    );
}

#[test]
fn test_dom_exception_r2776() {
    // R2776：DOMException（Web IDL 异常类型，本地 Chromium 150 oracle 锚定）。众多 Web API 抛出它；
    // name/message/legacy code + 25 legacy 常量；instance 同时为 Error；toString="name: message"。
    // 同时验收 R2776 升级的已 land API 错误类型（btoa→InvalidCharacterError / getRandomValues→
    // QuotaExceededError / structuredClone→DataCloneError）。
    use zero_script_sandbox::{Sandbox, V8Sandbox};
    let config = zero_script_sandbox::SandboxConfig {
        persistent_context: true,
        ..Default::default()
    };
    let mut sandbox = V8Sandbox::with_config(config).unwrap();
    sandbox.execute(generate_js_dom_shim()).unwrap();

    // typeof DOMException = function。
    assert_eq!(sandbox.execute("typeof DOMException").unwrap().value, "function");
    // new DOMException(msg, name)：name/message/code + toString="name: message"（oracle 锚定）。
    assert_eq!(
        sandbox
            .execute(
                "var e = new DOMException('bad char', 'InvalidCharacterError');\
                 e.name + '|' + e.message + '|' + e.code + '|' + (e + '')"
            )
            .unwrap()
            .value,
        "InvalidCharacterError|bad char|5|InvalidCharacterError: bad char"
    );
    // 无 name 参数：name='Error'/code=0；无参 message=''。
    assert_eq!(
        sandbox
            .execute(
                "var a = new DOMException('hi'); var b = new DOMException();\
                 a.name + '|' + a.code + '|' + b.name + '|' + b.message + '|' + b.code"
            )
            .unwrap()
            .value,
        "Error|0|Error||0"
    );
    // DOMException is also exposed as an Error instance.
    assert_eq!(
        sandbox
            .execute(
                "var e = new DOMException('m', 'DataCloneError');\
                 (e instanceof DOMException) + '|' + (e instanceof Error)"
            )
            .unwrap()
            .value,
        "true|true"
    );
    // legacy 常量（oracle 锚定子集）。
    assert_eq!(
        sandbox
            .execute(
                "DOMException.DATA_CLONE_ERR + '|' + DOMException.QUOTA_EXCEEDED_ERR + '|' +\
                 DOMException.INVALID_CHARACTER_ERR + '|' + DOMException.NOT_SUPPORTED_ERR + '|' +\
                 DOMException.SECURITY_ERR"
            )
            .unwrap()
            .value,
        "25|22|5|9|18"
    );
    // name→code 映射：DataCloneError=25 / QuotaExceededError=22 / NotSupportedError=9（legacy name）。
    assert_eq!(
        sandbox
            .execute(
                "new DOMException('a','DataCloneError').code + '|' +\
                 new DOMException('b','QuotaExceededError').code + '|' +\
                 new DOMException('c','NotSupportedError').code"
            )
            .unwrap()
            .value,
        "25|22|9"
    );
    // 无 new 调用抛 TypeError（WebIDL 构造器规范形，刀159 收口——idlharness
    // constructor-behavior「Cannot construct without new」面）。
    // https://webidl.spec.whatwg.org/#interface-object
    assert_eq!(
        sandbox
            .execute(
                "try { DOMException('x', 'SyntaxError'); 'no-throw' } \
                 catch (e) { (e instanceof TypeError) + '|' + e.message }"
            )
            .unwrap()
            .value,
        "true|Constructor DOMException requires 'new'"
    );
    // ★ 升级验收：btoa 抛 InvalidCharacterError DOMException（R2776 升级自裸 Error）。
    assert_eq!(
        sandbox
            .execute("try { btoa('\\u0100'); '' } catch (e) { e.name + '|' + (e instanceof DOMException) }")
            .unwrap()
            .value,
        "InvalidCharacterError|true"
    );
    // ★ 升级验收：getRandomValues >65536 抛 QuotaExceededError DOMException（升级自 RangeError）。
    assert_eq!(
        sandbox
            .execute("try { crypto.getRandomValues(new Uint8Array(65537)); '' } catch (e) { e.name + '|' + e.code }")
            .unwrap()
            .value,
        "QuotaExceededError|22"
    );
    // ★ 升级验收：structuredClone(function) 抛 DataCloneError DOMException（升级自 TypeError）。
    assert_eq!(
        sandbox
            .execute("try { structuredClone(function(){}); '' } catch (e) { e.name + '|' + e.code }")
            .unwrap()
            .value,
        "DataCloneError|25"
    );
}

#[test]
fn test_abort_controller_signal_r2777() {
    // R2777：AbortController/AbortSignal（fetch 中止 / 异步流程控制，cancel token 模式，现代 JS 库 /
    // fetch 高频）。本地 Chromium 150 oracle 锚定。signal.aborted/reason（getter）+ abort(reason) +
    // addEventListener('abort') 触发 + AbortSignal.abort() 静态 + throwIfAborted()。
    use zero_script_sandbox::{Sandbox, V8Sandbox};
    let config = zero_script_sandbox::SandboxConfig {
        persistent_context: true,
        ..Default::default()
    };
    let mut sandbox = V8Sandbox::with_config(config).unwrap();
    sandbox.execute(generate_js_dom_shim()).unwrap();

    // typeof + fresh signal 状态（oracle 锚定：aborted=false / reason=undefined）。
    assert_eq!(
        sandbox
            .execute(
                "typeof AbortController + '|' + typeof AbortSignal + '|' +\
                 new AbortController().signal.aborted + '|' +\
                 String(new AbortController().signal.reason)"
            )
            .unwrap()
            .value,
        "function|function|false|undefined"
    );
    // controller.signal 访问器 + controller.abort 方法（typeof function）。
    assert_eq!(
        sandbox
            .execute("var c = new AbortController(); typeof c.signal + '|' + typeof c.abort")
            .unwrap()
            .value,
        "object|function"
    );
    // abort() 无参：aborted=true，默认 reason 为 AbortError DOMException。
    assert_eq!(
        sandbox
            .execute(
                "var c = new AbortController(); c.abort();\
                 c.signal.aborted + '|' + (c.signal.reason instanceof DOMException) + '|' + c.signal.reason.name"
            )
            .unwrap()
            .value,
        "true|true|AbortError"
    );
    // abort(msg)：reason 即 msg（不包装）；abort(DOMException)：reason 即该 DOMException。
    assert_eq!(
        sandbox
            .execute(
                "var a = new AbortController(); a.abort('cancelled');\
                 var b = new AbortController(); b.abort(new DOMException('x','AbortError'));\
                 a.signal.reason + '|' + (b.signal.reason instanceof DOMException) + '|' + b.signal.reason.name"
            )
            .unwrap()
            .value,
        "cancelled|true|AbortError"
    );
    // addEventListener('abort') 在 abort() 时触发回调。
    assert_eq!(
        sandbox
            .execute(
                "var c = new AbortController(); var hit = 'no';\
                 c.signal.addEventListener('abort', function () { hit = 'yes'; });\
                 c.abort(); hit"
            )
            .unwrap()
            .value,
        "yes"
    );
    // 重复 abort() 静默 no-op（不抛，spec）。
    assert_eq!(
        sandbox
            .execute(
                "var c = new AbortController(); c.abort('first'); c.abort('second');\
                 try { c.abort(); 'no-throw'; } catch (e) { 'threw'; }"
            )
            .unwrap()
            .value,
        "no-throw"
    );
    // throwIfAborted：未 aborted 不抛；aborted 抛 AbortError DOMException。
    assert_eq!(
        sandbox
            .execute(
                "new AbortController().signal.throwIfAborted();\
                 var c = new AbortController(); c.abort();\
                 try { c.signal.throwIfAborted(); 'no-throw'; } catch (e) { (e instanceof DOMException) + '|' + e.name; }"
            )
            .unwrap()
            .value,
        "true|AbortError"
    );
    // AbortSignal.abort(reason) 静态工厂：aborted=true / reason 透传。
    assert_eq!(
        sandbox
            .execute("var s = AbortSignal.abort('r'); s.aborted + '|' + s.reason + '|' + (s instanceof AbortSignal)")
            .unwrap()
            .value,
        "true|r|true"
    );
    // AbortSignal.timeout 存在（typeof function）且初始 aborted=false（真延迟触发依赖事件循环，不在此断言）。
    assert_eq!(
        sandbox
            .execute("typeof AbortSignal.timeout + '|' + AbortSignal.timeout(100).aborted")
            .unwrap()
            .value,
        "function|false"
    );
    // removeEventListener 注册的回调不再触发。
    assert_eq!(
        sandbox
            .execute(
                "var c = new AbortController(); var hit = 0;\
                 var cb = function () { hit++; };\
                 c.signal.addEventListener('abort', cb);\
                 c.signal.removeEventListener('abort', cb);\
                 c.abort(); hit"
            )
            .unwrap()
            .value,
        "0"
    );
}

#[test]
fn test_url_constructor_r2778() {
    // R2778：URL 构造器（WHATWG URL 解析，委托 host __zw_parse_url → url crate）。本测试注册
    // __zw_parse_url 回调（生产在 register_dom_callbacks 注册），复用 parse_url_to_json 纯函数。
    use zero_script_sandbox::{Sandbox, V8Sandbox};
    let config = zero_script_sandbox::SandboxConfig {
        persistent_context: true,
        ..Default::default()
    };
    let mut sandbox = V8Sandbox::with_config(config).unwrap();
    // 注册 __zw_parse_url 回调（复用 production 纯函数 parse_url_to_json）。
    sandbox.register_callback(
        "__zw_parse_url",
        Box::new(|args: &[String]| -> String {
            let input = args.first().map(String::as_str).unwrap_or("");
            let base = args.get(1).map(String::as_str);
            parse_url_to_json(input, base)
        }),
    );
    sandbox.execute(generate_js_dom_shim()).unwrap();

    // 绝对 URL：各属性（protocol 带 ':'、host/hostname、port、pathname、search 带 '?'、hash 带 '#'、origin）。
    assert_eq!(
        sandbox
            .execute(
                "var u = new URL('https://example.com/a/b?x=1&y=2#top');\
                 u.protocol + '|' + u.hostname + '|' + u.host + '|' + u.port + '|' +\
                 u.pathname + '|' + u.search + '|' + u.hash + '|' + u.origin"
            )
            .unwrap()
            .value,
        "https:|example.com|example.com||/a/b|?x=1&y=2|#top|https://example.com"
    );
    // href 规范化 + toString + toJSON（三者一致）。
    assert_eq!(
        sandbox
            .execute(
                "var u = new URL('https://example.com/a/b?x=1#top');\
                 u.href + '|' + u.toString() + '|' + u.toJSON()"
            )
            .unwrap()
            .value,
        "https://example.com/a/b?x=1#top|https://example.com/a/b?x=1#top|https://example.com/a/b?x=1#top"
    );
    // searchParams（复用 URLSearchParams）：get / has。
    assert_eq!(
        sandbox
            .execute(
                "var u = new URL('https://example.com/?a=1&b=two');\
                 u.searchParams.get('a') + '|' + u.searchParams.get('b') + '|' + u.searchParams.has('c')"
            )
            .unwrap()
            .value,
        "1|two|false"
    );
    // base 解析：绝对路径相对（替换 base path）。
    assert_eq!(
        sandbox
            .execute("new URL('/path/page', 'https://example.com/base/index').href")
            .unwrap()
            .value,
        "https://example.com/path/page"
    );
    // base 解析：scheme-relative（继承 base scheme）。
    assert_eq!(
        sandbox
            .execute("new URL('//cdn.example.com/lib.js', 'https://example.com/').href")
            .unwrap()
            .value,
        "https://cdn.example.com/lib.js"
    );
    // 端口：非默认端口保留，默认端口（:80）归一省略。
    assert_eq!(
        sandbox
            .execute("new URL('http://example.com:8080/p').host + '|' + new URL('http://example.com:80/p').host")
            .unwrap()
            .value,
        "example.com:8080|example.com"
    );
    // 无效 URL 抛 TypeError（spec）。
    assert_eq!(
        sandbox
            .execute("try { new URL('not a valid url'); 'no-throw'; } catch (e) { e.name; }")
            .unwrap()
            .value,
        "TypeError"
    );
    // canParse：有效 true / 无效 false（不抛）。
    assert_eq!(
        sandbox
            .execute("URL.canParse('https://e.com') + '|' + URL.canParse('abc def')")
            .unwrap()
            .value,
        "true|false"
    );
    assert_eq!(
        sandbox
            .execute("try { URL('https://example.com/'); 'no-throw'; } catch (e) { e.name; }")
            .unwrap()
            .value,
        "TypeError"
    );
}

#[test]
fn test_event_target_and_event_spec_r2779() {
    // R2779：EventTarget 独立构造器 + Event/CustomEvent spec-completeness（chromium oracle 锚定）。
    // 低风险：_makeEvent additive spec 字段 + 构造器置 [[Prototype]]，dispatch 读 _-prefixed 私字段不变。
    use zero_script_sandbox::{Sandbox, V8Sandbox};
    let config = zero_script_sandbox::SandboxConfig {
        persistent_context: true,
        ..Default::default()
    };
    let mut sandbox = V8Sandbox::with_config(config).unwrap();
    sandbox.execute(generate_js_dom_shim()).unwrap();

    // Event spec 字段（composed/eventPhase/isTrusted/defaultPrevented/timeStamp>=0）。
    assert_eq!(
        sandbox
            .execute(
                "var e = new Event('click', { bubbles: true, cancelable: true });\
                 e.type + '|' + e.bubbles + '|' + e.cancelable + '|' + e.composed + '|' +\
                 e.eventPhase + '|' + e.isTrusted + '|' + e.defaultPrevented + '|' + (e.timeStamp >= 0)"
            )
            .unwrap()
            .value,
        "click|true|true|false|0|false|false|true"
    );
    // instanceof：new Event instanceof Event；new CustomEvent instanceof Event & CustomEvent。
    assert_eq!(
        sandbox
            .execute(
                "(new Event('x') instanceof Event) + '|' +\
                 (new CustomEvent('y') instanceof Event) + '|' +\
                 (new CustomEvent('y') instanceof CustomEvent)"
            )
            .unwrap()
            .value,
        "true|true|true"
    );
    // CustomEvent detail 透传。
    assert_eq!(
        sandbox
            .execute("JSON.stringify(new CustomEvent('hi', { detail: { a: 1 } }).detail)")
            .unwrap()
            .value,
        "{\"a\":1}"
    );
    // preventDefault：cancelable → defaultPrevented true；non-cancelable → false（no-op）。
    assert_eq!(
        sandbox
            .execute(
                "var a = new Event('a', { cancelable: true }); a.preventDefault();\
                 var b = new Event('b', { cancelable: false }); b.preventDefault();\
                 a.defaultPrevented + '|' + b.defaultPrevented"
            )
            .unwrap()
            .value,
        "true|false"
    );
    // EventTarget 独立：typeof add/removeEventListener/dispatchEvent = function。
    assert_eq!(
        sandbox
            .execute(
                "var t = new EventTarget();\
                 typeof t.addEventListener + '|' + typeof t.removeEventListener + '|' + typeof t.dispatchEvent"
            )
            .unwrap()
            .value,
        "function|function|function"
    );
    // EventTarget dispatch 触发 listener + 设 target/currentTarget === 该 target。
    assert_eq!(
        sandbox
            .execute(
                "var t = new EventTarget(); var seen = null;\
                 t.addEventListener('ping', function (e) { seen = e.type + '|' + (e.target === t) + '|' + (e.currentTarget === t); });\
                 t.dispatchEvent(new Event('ping')); seen"
            )
            .unwrap()
            .value,
        "ping|true|true"
    );
    // dispatchEvent 返 true（未 preventDefault）；cancelable+preventDefault 返 false。
    assert_eq!(
        sandbox
            .execute(
                "var t = new EventTarget();\
                 var r1 = t.dispatchEvent(new Event('x'));\
                 t.addEventListener('y', function (e) { e.preventDefault(); });\
                 var r2 = t.dispatchEvent(new Event('y', { cancelable: true }));\
                 r1 + '|' + r2"
            )
            .unwrap()
            .value,
        "true|false"
    );
    // removeEventListener：移除后不再触发。
    assert_eq!(
        sandbox
            .execute(
                "var t = new EventTarget(); var n = 0;\
                 var cb = function () { n++; };\
                 t.addEventListener('e', cb); t.dispatchEvent(new Event('e'));\
                 t.removeEventListener('e', cb); t.dispatchEvent(new Event('e')); n"
            )
            .unwrap()
            .value,
        "1"
    );
    // stopImmediatePropagation：阻后续 listener（同 target）。
    assert_eq!(
        sandbox
            .execute(
                "var t = new EventTarget(); var order = '';\
                 t.addEventListener('s', function (e) { order += 'a'; e.stopImmediatePropagation(); });\
                 t.addEventListener('s', function () { order += 'b'; });\
                 t.dispatchEvent(new Event('s')); order"
            )
            .unwrap()
            .value,
        "a"
    );
    // class extends EventTarget 模式（现代事件总线惯用法）。
    assert_eq!(
        sandbox
            .execute(
                "class Bus extends EventTarget { constructor() { super(); } }\
                 var b = new Bus(); var hit = 0;\
                 b.addEventListener('z', function () { hit++; });\
                 b.dispatchEvent(new Event('z')); hit"
            )
            .unwrap()
            .value,
        "1"
    );
}

#[test]
fn test_interval_rearm_stops_on_clear_from_within_callback_p20() {
    // P20（siteopt t5，2026-10-01）：setInterval host 路径回调内 clearInterval 必须终止 re-arm。
    // 旧 arm() 无条件重存+重注册——`__zwResolveCallback` 先 delete 再调用，回调内 clear 删到的
    // 只是空位，interval 成僵尸（html5test 采样 interval 20s 自清后 100s 仍 pending 实锤，
    // run.md E4/evidence/t4-batch3-partial-reconstructed/run15）。
    // https://html.spec.whatwg.org/multipage/timers-and-user-prompts.html#timer-initialisation-steps
    use zero_script_sandbox::{Sandbox, V8Sandbox};
    let config = zero_script_sandbox::SandboxConfig {
        persistent_context: true,
        ..Default::default()
    };
    let mut sandbox = V8Sandbox::with_config(config).unwrap();
    sandbox.execute(generate_js_dom_shim()).unwrap();
    // 记录式 host stub：__zw_setTimeout 只登记 id；__zw_fire 手动驱动到期（等价
    // TimerBridge 协调线程 resolve → __zwResolveCallback 的先 delete 后调用时序）。
    sandbox
        .execute(
            "globalThis.__zw_pending = {};\
             globalThis.__zw_armed = [];\
             globalThis.__zw_setTimeout = function(id, delay) {\
               globalThis.__zw_armed.push(id); };\
             globalThis.__zw_fire = function() {\
               var armed = globalThis.__zw_armed; globalThis.__zw_armed = [];\
               for (var i = 0; i < armed.length; i++) {\
                 globalThis.__zwResolveCallback(armed[i], ''); } };",
        )
        .unwrap();
    sandbox
        .execute(
            "globalThis.__t = [];\
             var h1 = setInterval(function () {\
               globalThis.__t.push('t1'); clearInterval(h1); }, 10);\
             var h2 = setInterval(function () { globalThis.__t.push('t2'); }, 10);\
             var h3 = setInterval(function () {\
               globalThis.__t.push('t3'); throw new Error('boom'); }, 10);\
             var h4 = setInterval(function () { globalThis.__t.push('t4'); }, 10);\
             clearInterval(h4);\
             var h5 = setInterval(function () { globalThis.__t.push('t5'); }, 10);\
             globalThis.__zw_pending['__zwint:' + h5] = function () { globalThis.__t.push('t5x'); };",
        )
        .unwrap();
    // 初始 arm：5 个 interval 各注册一条 host 定时器（armed 是注册记录——外部 clearInterval
    // 只删 pending 项，host 侧记录仍在，到期 resolve 查无 pending 即 no-op）。
    assert_eq!(
        sandbox.execute("globalThis.__zw_armed.length").unwrap().value,
        "5",
        "初始：t1-t5 各注册一条 host 定时器"
    );
    // 第 1 tick：t1 回调内自清 → 不得 re-arm；t2 正常续；t3 抛异常仍续；t4 不触发；
    // t5 的 pending 项被替换（站点接管）→ resolve 调替换函数 t5x（wrapper 不执行），
    // arm 链随之终止且恰触发一次（行为钉住——修复前后同形，testval 首轮 TV-N1）。
    sandbox.execute("globalThis.__zw_fire();").unwrap();
    assert_eq!(
        sandbox.execute("globalThis.__t.join(',')").unwrap().value,
        "t1,t2,t3,t5x",
        "第 1 tick：t1/t2/t3 各触发一次，t4（提前清）不触发，t5（被替换）走 t5x"
    );
    assert_eq!(
        sandbox.execute("globalThis.__zw_armed.length").unwrap().value,
        "2",
        "第 1 tick 后：仅 t2/t3 re-arm——t1 回调内自清必须终止（P20 主断言）"
    );
    // 第 2 tick：t1 僵尸不得复活；t5x 恰 1 次（替换后 arm 链死，不随 tick 重放）。
    sandbox.execute("globalThis.__zw_fire();").unwrap();
    assert_eq!(
        sandbox.execute("globalThis.__t.join(',')").unwrap().value,
        "t1,t2,t3,t5x,t2,t3",
        "第 2 tick：t2/t3 正常重复触发，t1 僵尸未复活，t5x 不再出现"
    );
    // 外部 clearInterval 收尾：清 t2/t3 后（pending 项删除）后续 fire 不再触发。
    assert_eq!(
        sandbox
            .execute(
                "clearInterval(h2); clearInterval(h3);\
                 globalThis.__zw_fire(); globalThis.__t.length"
            )
            .unwrap()
            .value,
        "6",
        "外部 clearInterval 后（pending 项删除）后续 fire 不再触发"
    );
}

#[test]
fn test_timer_clear_interchange_stops_both_families_dn1() {
    // D-N1（siteopt t6，2026-10-01）：clearTimeout/clearInterval 句柄互换必须双向生效。
    // 旧实现 clear 双函数各只删本族 key（`__zwtid:` vs `__zwint:`），clearTimeout 止不住
    // interval（P20 修复后该 interval 因 `__zwint:` 项未删而继续 re-arm）。HTML spec 中
    // 两族共享同一活动定时器列表、句柄可互换。
    // https://html.spec.whatwg.org/multipage/timers-and-user-prompts.html#timer-initialisation-steps
    use zero_script_sandbox::{Sandbox, V8Sandbox};
    let config = zero_script_sandbox::SandboxConfig {
        persistent_context: true,
        ..Default::default()
    };
    let mut sandbox = V8Sandbox::with_config(config).unwrap();
    sandbox.execute(generate_js_dom_shim()).unwrap();
    // 记录式 host stub（同 P20 测试泵——经真实 __zwResolveCallback 驱动 delete-before-call 时序）。
    sandbox
        .execute(
            "globalThis.__zw_pending = {};\
             globalThis.__zw_armed = [];\
             globalThis.__zw_setTimeout = function(id, delay) {\
               globalThis.__zw_armed.push(id); };\
             globalThis.__zw_fire = function() {\
               var armed = globalThis.__zw_armed; globalThis.__zw_armed = [];\
               for (var i = 0; i < armed.length; i++) {\
                 globalThis.__zwResolveCallback(armed[i], ''); } };",
        )
        .unwrap();
    sandbox
        .execute(
            "globalThis.__t = [];\
             var i1 = setInterval(function () { globalThis.__t.push('i1'); }, 10);\
             clearTimeout(i1);\
             var s1 = setTimeout(function () { globalThis.__t.push('s1'); }, 10);\
             clearInterval(s1);\
             var i2 = setInterval(function () { globalThis.__t.push('i2'); }, 10);\
             clearInterval(i2);\
             var s2 = setTimeout(function () { globalThis.__t.push('s2'); }, 10);\
             var i3;\
             i3 = setInterval(function () {\
               globalThis.__t.push('i3'); clearTimeout(i3); }, 10);",
        )
        .unwrap();
    // 初始 arm：i1/s1/i2/s2/i3 各注册一条 host 定时器（armed 是注册记录，clear 只删 pending 项）。
    assert_eq!(
        sandbox.execute("globalThis.__zw_armed.length").unwrap().value,
        "5",
        "初始：5 个定时器各注册一条 host 定时器"
    );
    // 第 1 tick：i1（clearTimeout 互换清）不触发；s1（clearInterval 互换清）不触发；
    // i2（同族清，不回归面）不触发；s2（未清对照）正常触发；i3 触发后回调内
    // clearTimeout(自身) 互换清 → 占位项被删 → 不得 re-arm。
    sandbox.execute("globalThis.__zw_fire();").unwrap();
    assert_eq!(
        sandbox.execute("globalThis.__t.join(',')").unwrap().value,
        "s2,i3",
        "第 1 tick：仅 s2/i3 触发——互换清两方向 + 同族清均生效"
    );
    assert_eq!(
        sandbox.execute("globalThis.__zw_armed.length").unwrap().value,
        "0",
        "第 1 tick 后：i3 回调内 clearTimeout(自身) 必须终止 re-arm（互换版 P20 断言）"
    );
    // 第 2 tick：i3 僵尸不得复活，s2 单发不重放。
    sandbox.execute("globalThis.__zw_fire();").unwrap();
    assert_eq!(
        sandbox.execute("globalThis.__t.join(',')").unwrap().value,
        "s2,i3",
        "第 2 tick：无任何复活/重放"
    );
}

#[test]
fn test_timer_nesting_clamp_zero_delay_chain_dc1() {
    // DC-1（background-resource-lifecycle goal，2026-10-22）：嵌套零延迟 timer 链必须按
    // spec 钳制最小延迟——M1 基线实测无钳制 ~20 万 iter/s 忙转（BG-01 主张）。
    // spec：nesting level 取当前运行 timer task 的 timer nesting level（否则 0）；
    // nesting level > 5 且 timeout < 4 → timeout = 4。第 7 代（nesting 6 > 5）首个被钳，
    // 顶层与前 5 代不受影响。
    // https://html.spec.whatwg.org/multipage/timers-and-user-prompts.html#timer-initialisation-steps
    use zero_script_sandbox::{Sandbox, V8Sandbox};
    let config = zero_script_sandbox::SandboxConfig {
        persistent_context: true,
        ..Default::default()
    };
    let mut sandbox = V8Sandbox::with_config(config).unwrap();
    sandbox.execute(generate_js_dom_shim()).unwrap();
    // 记录式 host stub：armed 以 id 记 delay；__zw_fire_one 经真实 __zwResolveCallback
    // （先 delete 后调用时序）驱动一代，回调内同步创建下一代。
    sandbox
        .execute(
            "globalThis.__zw_pending = {};\
             globalThis.__zw_armed = {};\
             globalThis.__zw_setTimeout = function(id, delay) {\
               globalThis.__zw_armed[id] = delay; };\
             globalThis.__zw_armed_delay = function() {\
               var ks = Object.keys(globalThis.__zw_armed);\
               return ks.length ? String(globalThis.__zw_armed[ks[0]]) : 'none'; };\
             globalThis.__zw_fire_one = function() {\
               var ks = Object.keys(globalThis.__zw_armed);\
               if (!ks.length) return;\
               delete globalThis.__zw_armed[ks[0]];\
               globalThis.__zwResolveCallback(ks[0], ''); };",
        )
        .unwrap();
    sandbox
        .execute(
            "globalThis.__gens = 0;\
             globalThis.__step = function() {\
               globalThis.__gens++;\
               if (globalThis.__gens < 8) { setTimeout(globalThis.__step, 0); } };\
             setTimeout(globalThis.__step, 0);",
        )
        .unwrap();
    // 逐代校验创建时传 host 的 delay：第 1 代顶层（nesting 0）与第 2–6 代（nesting 1–5）
    // 不钳；第 7/8 代（nesting 6/7 > 5）钳到 4。
    for level in 1..=8 {
        let expected = if level >= 7 { "4" } else { "0" };
        if level > 1 {
            sandbox.execute("globalThis.__zw_fire_one();").unwrap();
        }
        assert_eq!(
            sandbox
                .execute("globalThis.__zw_armed_delay()")
                .unwrap()
                .value,
            expected,
            "第 {level} 代嵌套 setTimeout(…, 0) 传 host 的 delay"
        );
    }
    sandbox.execute("globalThis.__zw_fire_one();").unwrap();
    assert_eq!(
        sandbox.execute("globalThis.__gens").unwrap().value,
        "8",
        "链执行 8 代后按 gens<8 终止"
    );
}

#[test]
fn test_timer_nesting_clamp_interval_rearm_dc1() {
    // DC-1：setInterval 重复分支——spec 重复 timer 在 task 内重跑 initialisation，re-arm
    // 钳制按本代 nesting level 判定：0ms interval 前 5 tick 续 0ms，第 6 tick 起 ≥4ms；
    // ≥4ms 周期不受影响（对照）。同 spec 锚。
    // https://html.spec.whatwg.org/multipage/timers-and-user-prompts.html#timer-initialisation-steps
    use zero_script_sandbox::{Sandbox, V8Sandbox};
    let config = zero_script_sandbox::SandboxConfig {
        persistent_context: true,
        ..Default::default()
    };
    let mut sandbox = V8Sandbox::with_config(config).unwrap();
    sandbox.execute(generate_js_dom_shim()).unwrap();
    // 记录式 host stub（同链式测试：armed 以 id 记 delay，__zw_fire 驱动指定 id）。
    sandbox
        .execute(
            "globalThis.__zw_pending = {};\
             globalThis.__zw_armed = {};\
             globalThis.__zw_setTimeout = function(id, delay) {\
               globalThis.__zw_armed[id] = delay; };\
             globalThis.__zw_armed_delay = function(key) {\
               return (key in globalThis.__zw_armed) ? String(globalThis.__zw_armed[key]) : 'none'; };\
             globalThis.__zw_fire = function(key) {\
               delete globalThis.__zw_armed[key];\
               globalThis.__zwResolveCallback(key, ''); };",
        )
        .unwrap();
    sandbox
        .execute(
            "globalThis.__t = [];\
             globalThis.__iv = setInterval(function () {\
               globalThis.__t.push('tick'); }, 0);\
             globalThis.__iv2 = setInterval(function () {\
               globalThis.__t.push('slow'); }, 10);\
             globalThis.__ivKey = '__zwint:' + globalThis.__iv;\
             globalThis.__iv2Key = '__zwint:' + globalThis.__iv2;",
        )
        .unwrap();
    // 创建：0ms interval 顶层 arm（nesting 0）不钳；10ms 对照原样。
    assert_eq!(
        sandbox
            .execute("globalThis.__zw_armed_delay(globalThis.__ivKey)")
            .unwrap()
            .value,
        "0",
        "0ms interval 创建时 nesting 0 → 不钳"
    );
    assert_eq!(
        sandbox
            .execute("globalThis.__zw_armed_delay(globalThis.__iv2Key)")
            .unwrap()
            .value,
        "10",
        "10ms interval 创建时不钳（≥4ms 不在钳制域）"
    );
    // 逐 tick 驱动：第 1–5 tick re-arm 于 nesting 1–5 → 仍 0ms；第 6/7 tick 于 nesting
    // 6/7 > 5 → 钳到 4。
    for tick in 1..=7 {
        sandbox
            .execute("globalThis.__zw_fire(globalThis.__ivKey);")
            .unwrap();
        let expected = if tick >= 6 { "4" } else { "0" };
        assert_eq!(
            sandbox
                .execute("globalThis.__zw_armed_delay(globalThis.__ivKey)")
                .unwrap()
                .value,
            expected,
            "0ms interval 第 {tick} tick 后 re-arm 的 delay"
        );
    }
    // 对照 interval 单独 tick：≥4ms 周期 re-arm 原样，钳制不影响合法间隔。
    sandbox
        .execute("globalThis.__zw_fire(globalThis.__iv2Key);")
        .unwrap();
    assert_eq!(
        sandbox
            .execute("globalThis.__zw_armed_delay(globalThis.__iv2Key)")
            .unwrap()
            .value,
        "10",
        "10ms interval re-arm 原样（钳制不影响 ≥4ms 周期）"
    );
    assert_eq!(
        sandbox.execute("globalThis.__t.join(',')").unwrap().value,
        "tick,tick,tick,tick,tick,tick,tick,slow",
        "两 interval 各按驱动次数触发"
    );
}

#[test]
fn test_background_timer_clamp_hidden_page_dc1() {
    // DC-1 后台策略面（background-resource-lifecycle goal，2026-10-23）：隐藏页 arm 的
    // timer 最短 1s——钳制只落**页面 timer API 入口**（_zwClampDelay 单口：setTimeout /
    // setInterval re-arm / requestIdleCallback），与 nesting 4ms 钳制叠加取 max；长 delay
    // 不动。恢复自动回原延迟（re-arm 每代重读 __ZW_HIDDEN，已入队 entry 不重排）。
    // shim 内部任务派发免钳（_zwInternalTask——IDB 事务推进等 event-loop task 不受
    // hidden timer 节流）由 browser 多进程集成测
    // cross_renderer_transactions_wait_for_conflicting_scope 端到端钉住（本测试脚本
    // 在 shim 闭包外，不可直呼内部函数）。语义锚：HTML spec 不强制后台节流数值；1s
    // 对齐 Chromium hidden-page timer clamp 同族策略。
    // https://html.spec.whatwg.org/multipage/timers-and-user-prompts.html#timer-initialisation-steps
    use zero_script_sandbox::{Sandbox, V8Sandbox};
    let config = zero_script_sandbox::SandboxConfig {
        persistent_context: true,
        ..Default::default()
    };
    let mut sandbox = V8Sandbox::with_config(config).unwrap();
    sandbox.execute(generate_js_dom_shim()).unwrap();
    // 记录式 host stub（同嵌套链测试：armed 以 id 记 delay；清空后读首键取最近一次 arm）。
    sandbox
        .execute(
            "globalThis.__zw_pending = {};\
             globalThis.__zw_armed = {};\
             globalThis.__zw_setTimeout = function(id, delay) {\
               globalThis.__zw_armed[id] = delay; };\
             globalThis.__zw_armed_delay = function() {\
               var ks = Object.keys(globalThis.__zw_armed);\
               return ks.length ? String(globalThis.__zw_armed[ks[0]]) : 'none'; };",
        )
        .unwrap();
    let arm = |sandbox: &mut V8Sandbox, script: &str| {
        sandbox.execute("globalThis.__zw_armed = {};").unwrap();
        sandbox.execute(script).unwrap();
        sandbox.execute("globalThis.__zw_armed_delay()").unwrap().value
    };

    // 可见基线：短延迟原样。
    assert_eq!(
        arm(&mut sandbox, "setTimeout(function(){}, 5);"),
        "5",
        "可见页 setTimeout(…, 5) 原样入队"
    );

    // 隐藏态：短延迟抬 1s、长 delay 不动；rIC 与 interval 同口。
    sandbox.execute("globalThis.__ZW_HIDDEN = true;").unwrap();
    assert_eq!(
        arm(&mut sandbox, "setTimeout(function(){}, 5);"),
        "1000",
        "隐藏页 setTimeout(…, 5) 抬到 1s"
    );
    assert_eq!(
        arm(&mut sandbox, "setTimeout(function(){}, 0);"),
        "1000",
        "隐藏页零延迟 setTimeout 抬到 1s"
    );
    assert_eq!(
        arm(&mut sandbox, "setTimeout(function(){}, 5000);"),
        "5000",
        "隐藏页长 delay 不动（钳制只抬下限）"
    );
    assert_eq!(
        arm(&mut sandbox, "requestIdleCallback(function(){});"),
        "1000",
        "隐藏页 requestIdleCallback 同口抬 1s"
    );
    assert_eq!(
        arm(&mut sandbox, "setInterval(function(){}, 0);"),
        "1000",
        "隐藏页 0ms interval 创建 arm 抬 1s"
    );

    // 恢复可见：re-arm 每代重读——新 arm 回原延迟（interval re-arm 亦回 0ms）。
    sandbox.execute("globalThis.__ZW_HIDDEN = false;").unwrap();
    assert_eq!(
        arm(&mut sandbox, "setTimeout(function(){}, 5);"),
        "5",
        "恢复可见后 setTimeout(…, 5) 回原延迟"
    );
    assert_eq!(
        arm(&mut sandbox, "setInterval(function(){}, 0);"),
        "0",
        "恢复可见后 interval re-arm 回原周期"
    );
}

// 诊断（B2 切片 2）：桥级 `query_all_selector_list` 对 `dl + dl > dt` 链（WPT
// input-events getTargetRanges 语料 `querySelector("dl + dl > dt")` 崩
// firstChild-null 的桥侧复现——含片段输入与大写类型段两形态）。
#[test]
fn diag_bridge_query_all_chain_sibling() {
    let html = "<html><body><dl><dt>a</dt></dl><dl><dt>b</dt></dl></body></html>";
    let list = query_all_selector_list(html, "dl + dl > dt");
    assert_eq!(list.split('|').filter(|s| !s.is_empty()).count(), 1, "整文档输入应命中 1");

    let frag = "<dl><dt>a</dt></dl><dl><dt>b</dt></dl>";
    let list_frag = query_all_selector_list(frag, "dl + dl > dt");
    println!("frag hits: {list_frag:?}");
    assert_eq!(list_frag.split('|').filter(|s| !s.is_empty()).count(), 1, "片段输入应命中 1");

    let html2 = "<html><body><p><b>x</b></p><p><b>y</b></p></body></html>";
    assert_eq!(query_all_selector_list(html2, "P + p > b").split('|').filter(|s| !s.is_empty()).count(), 1, "大写 P 链应命中 1");
    assert_eq!(query_all_selector_list(html2, "p + p > b").split('|').filter(|s| !s.is_empty()).count(), 1, "小写链应命中 1");
}

// 诊断（B2 切片 2）：元素级序列化查询路径 `parse_html_element_json_full`
//（shim `_zwMQueryAll` → `__zw_parse_html_query` 消费面）对链选择器行为。
#[test]
fn diag_parse_html_json_chain_sibling() {
    let frag = "<dl><dt>a</dt></dl><dl><dt>b</dt></dl>";
    let all = parse_html_element_json_full(frag, "dl + dl > dt", true, None, true, None);
    println!("json hits: {all:?}");
    assert!(!all.is_empty(), "filter_synthetic=1 全量应命中");

    let frag2 = "<p><b>x</b></p><p><b>y</b></p>";
    let all2 = parse_html_element_json_full(frag2, "p + p > b", true, None, true, None);
    println!("json2 hits: {all2:?}");
    assert!(!all2.is_empty(), "p + p > b 应命中");
    let all2u = parse_html_element_json_full(frag2, "P + p > b", true, None, true, None);
    println!("json2 upper hits: {all2u:?}");
    assert!(!all2u.is_empty(), "大写 P 链应命中");
}
