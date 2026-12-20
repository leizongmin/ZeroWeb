// 刀k362（wptfyi-dom，2026-12-13）：innerHTML=/setHTMLUnsafe 对 template 的 replace
// 对象路由钉测——spec innerHTML setter 步骤 2「target = template contents if this is
// a template element」（the-template-element：内容子驻 contents fragment，元素
// childNodes 恒空）。引擎 `replace_inner_html`/`replace_inner_html_unsafe` 与
// SetInnerHtml 臂 k233 移动语义记账三方同 target（contents），防旧内容滞留
// contents、新解析子落元素子、shim 内容视图重读引擎 contents 恒旧
//（innerhtml-on-templates file-load 语料红根因）。面注释见
// docs/goal/wptfyi-dom/evidence/ 蓝图。
// https://html.spec.whatwg.org/multipage/dynamic-markup-insertion.html#dom-innerhtml
// https://html.spec.whatwg.org/multipage/scripting.html#the-template-element

#[test]
fn test_k362_template_replace_targets_contents() {
    let html = "<html><body><template id=\"t\"><div id=\"old\">Hello, template</div></template>\
                <div id=\"plain\"><b>keep-shape</b></div></body></html>";
    let mut doc = zero_dom::parse_html(html);

    let tpl = crate::js_dom_bridge::find_by_selector(&doc, "#t").expect("parser template present");
    let plain = crate::js_dom_bridge::find_by_selector(&doc, "#plain").expect("plain div present");

    // 解析时形状：template 内容子驻 contents，元素 childNodes 空。
    let contents_kids = doc.template_contents_children(tpl);
    assert_eq!(contents_kids.len(), 1, "解析态 contents 应持有 div");
    assert_eq!(
        child_local_name(&doc, contents_kids[0]),
        Some("div".to_string()),
        "contents 首子应为 div"
    );
    let tpl_elem_kids = doc.child_nodes(tpl);
    assert!(tpl_elem_kids.is_empty(), "template 元素 childNodes 应恒空");

    // SetInnerHtml（sel 路径）：replace 对象为 contents——div 出、span 入、
    // 元素 childNodes 仍空。
    let batch = vec![DomMutation::SetInnerHtml {
        selector: "#t".to_string(),
        html: "<span id=\"new\">span internals</span>".to_string(),
    }];
    crate::js_dom_bridge::apply_dom_mutations(&mut doc, &batch).expect("SetInnerHtml apply");
    let contents_kids = doc.template_contents_children(tpl);
    assert_eq!(contents_kids.len(), 1, "写入后 contents 应恰持 span");
    assert_eq!(
        child_local_name(&doc, contents_kids[0]),
        Some("span".to_string()),
        "contents 应替换为 span"
    );
    assert!(
        doc.child_nodes(tpl).is_empty(),
        "写入后 template 元素 childNodes 仍应恒空（内容子不落元素本位）"
    );

    // 空串清空 contents（innerHTML='' 语料子测 2 形）。
    let batch = vec![DomMutation::SetInnerHtml {
        selector: "#t".to_string(),
        html: String::new(),
    }];
    crate::js_dom_bridge::apply_dom_mutations(&mut doc, &batch).expect("empty SetInnerHtml apply");
    assert!(
        doc.template_contents_children(tpl).is_empty(),
        "空串写入应清空 contents"
    );

    // 非模板元素行为零变化：SetInnerHtml 仍替换元素子（既有契约，路由豁免面）。
    let batch = vec![DomMutation::SetInnerHtml {
        selector: "#plain".to_string(),
        html: "<i>replaced</i>".to_string(),
    }];
    crate::js_dom_bridge::apply_dom_mutations(&mut doc, &batch).expect("plain apply");
    let plain_kids = doc.child_nodes(plain);
    assert_eq!(plain_kids.len(), 1, "plain 元素应恰持新子");
    assert_eq!(
        child_local_name(&doc, plain_kids[0]),
        Some("i".to_string()),
        "plain 元素子应替换为 i（非模板零变化）"
    );

    // setHTMLUnsafe 同路由（SetInnerHtmlUnsafe mutation 面）。
    let batch = vec![DomMutation::SetInnerHtmlUnsafe {
        selector: "#t".to_string(),
        html: "<p id=\"unsafe-p\">unsafe internals</p>".to_string(),
        rwc_targets: None,
    }];
    crate::js_dom_bridge::apply_dom_mutations(&mut doc, &batch).expect("unsafe apply");
    let contents_kids = doc.template_contents_children(tpl);
    assert_eq!(contents_kids.len(), 1, "unsafe 写入后 contents 应恰持 p");
    assert_eq!(
        child_local_name(&doc, contents_kids[0]),
        Some("p".to_string()),
        "unsafe 路由同 replace contents"
    );
}

fn child_local_name(doc: &zero_dom::Document, id: zero_dom::NodeId) -> Option<String> {
    match doc.get(id).map(|n| &n.kind) {
        Some(zero_dom::NodeKind::Element(e)) => Some(e.local_name().to_string()),
        _ => None,
    }
}
