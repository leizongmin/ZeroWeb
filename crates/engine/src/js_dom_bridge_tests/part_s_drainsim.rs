// S-C.1 drain 模拟收敛钉测（native-dom-routing-rfc §6.2 S-C.1）。
//
// native 树写（appendChild）与 attr 写（setAttribute）记录的 DomMutation 经
// apply_dom_mutations 应用到 dom_html-parse 文档后，状态与原生文档收敛——
// post-drain find_by_selector 收敛断言的模拟验证面（S-C.0 边界的 drain 模拟
// 挂账清偿）。

#[test]
fn test_native_route_drain_sim_convergence_sc1() {
    use crate::js_dom_bridge::{find_by_selector, generate_js_dom_shim, register_dom_callbacks};
    use zero_script_sandbox::{Sandbox, V8Sandbox};
    let config = zero_script_sandbox::SandboxConfig {
        persistent_context: true,
        ..Default::default()
    };
    let mut sandbox = V8Sandbox::with_config(config).unwrap();
    let html = "<html><body id='bb'><p>hi</p><span id='ss'>x</span></body></html>".to_string();
    let installed = sandbox.install_native_bindings(Box::new(move |scope, ctx| {
        crate::dom_bindings::install_dom_bindings_from_html(scope, ctx, &html);
    }));
    assert!(installed, "install");
    let mutations: std::sync::Arc<std::sync::Mutex<Vec<crate::js_dom_bridge::DomMutation>>> =
        std::sync::Arc::new(std::sync::Mutex::new(vec![]));
    let dom_html: std::sync::Arc<std::sync::Mutex<String>> = std::sync::Arc::new(std::sync::Mutex::new(
        "<html><body id='bb'><p>hi</p><span id='ss'>x</span></body></html>".to_string(),
    ));
    let page_url: std::sync::Arc<std::sync::Mutex<String>> =
        std::sync::Arc::new(std::sync::Mutex::new("about:blank".to_string()));
    let canvas_registry: std::sync::Arc<std::sync::Mutex<crate::js_dom_bridge::CanvasRegistry>> =
        std::sync::Arc::new(std::sync::Mutex::new(crate::js_dom_bridge::CanvasRegistry::new()));
    register_dom_callbacks(
        &mut sandbox,
        &mutations,
        &dom_html,
        &page_url,
        &canvas_registry,
        None,
    );
    crate::dom_bindings::set_pending_attr_read_source(dom_html.clone(), mutations.clone());
    crate::dom_bindings::set_mutation_record_sink(mutations.clone());
    // flag **shim 装载前置位**（part01c 尾引导臂装载时读，镜像生产顺序修正）。
    sandbox.execute("globalThis.__ZW_NATIVE_ROUTE = 1;").unwrap();
    sandbox.execute(generate_js_dom_shim()).unwrap();

    // native 面三写：span#ss 移入 body 末尾（append）+ body/span attr 写。
    sandbox
        .execute(
            &("var b = __zwNativeDoc.body;"
                .to_string()
                + " var ss = __zwNativeElFor('#ss');"
                + " b.appendChild(ss);"
                + " b.setAttribute('data-drain', 'dv');"
                + " ss.setAttribute('data-s', 'sv');"),
        )
        .unwrap();

    // drain 模拟：queue → apply_dom_mutations 应用到 dom_html-parse 文档。
    let queue: Vec<crate::js_dom_bridge::DomMutation> =
        mutations.lock().unwrap_or_else(|e| e.into_inner()).clone();
    assert!(queue.len() >= 3, "记录数 ≥3（append + 2 attr）：{}", queue.len());
    let mut doc = zero_dom::parse_html(
        "<html><body id='bb'><p>hi</p><span id='ss'>x</span></body></html>",
    );
    let report = crate::js_dom_bridge::apply_dom_mutations(&mut doc, &queue);
    assert!(report.is_ok(), "apply_dom_mutations 应成功: {:?}", report.err());

    // 收敛断言：applied 文档状态 = 原生文档状态。
    let ss = find_by_selector(&doc, "#ss").expect("span#ss 应仍在文档");
    let parent = doc.parent_node(ss).and_then(|p| doc.get(p)).map(|n| match &n.kind {
        zero_dom::NodeKind::Element(e) => e.tag_name(),
        _ => String::new(),
    });
    assert_eq!(
        parent.as_deref(),
        Some("BODY"),
        "span#ss 应已移入 body（append 记录应用）"
    );
    let body_attr = find_by_selector(&doc, "#bb")
        .and_then(|b| doc.get_attribute(b, "data-drain"));
    assert_eq!(body_attr.as_deref(), Some("dv"), "body attr 写记录应用");
    let span_attr = doc.get_attribute(ss, "data-s");
    assert_eq!(span_attr.as_deref(), Some("sv"), "span attr 写记录应用");
    // 双臂：attr-fresh consult 读与 applied 文档一致（S-B.0 复用面）。
    assert_eq!(
        sandbox
            .execute("__zwNativeDoc.body.getAttribute('data-drain')")
            .unwrap()
            .value,
        "dv"
    );
}
