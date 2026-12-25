//! 靶点②缓存等价性钉测：同 URL+base 重复解析结果一致（缓存命中面）+
//! 不同 base 分键（缓存不串扰）+ 超限策略不破坏正确性。

#[test]
fn test_parse_url_cache_equivalence() {
    // 直连回调逻辑：经 sandbox 执行 URL face 重复解析（缓存路径），
    // 断言结果与首调一致（缓存等价性）。
    use zero_script_sandbox::{Sandbox, SandboxConfig, V8Sandbox};
    let config = SandboxConfig {
        persistent_context: true,
        ..Default::default()
    };
    let mut sandbox = V8Sandbox::with_config(config).unwrap();
    let html = "<html><body></body></html>".to_string();
    let html_for_cb = html.clone();
    let _ = sandbox.install_native_bindings(Box::new(move |scope, ctx| {
        crate::dom_bindings::install_dom_bindings_from_html(scope, ctx, &html_for_cb);
    }));
    let mutations: std::sync::Arc<std::sync::Mutex<Vec<crate::js_dom_bridge::DomMutation>>> =
        std::sync::Arc::new(std::sync::Mutex::new(vec![]));
    let dom_html: std::sync::Arc<std::sync::Mutex<String>> = std::sync::Arc::new(std::sync::Mutex::new(html.clone()));
    let page_url: std::sync::Arc<std::sync::Mutex<String>> =
        std::sync::Arc::new(std::sync::Mutex::new("about:blank".to_string()));
    let canvas_registry: std::sync::Arc<std::sync::Mutex<crate::js_dom_bridge::CanvasRegistry>> =
        std::sync::Arc::new(std::sync::Mutex::new(crate::js_dom_bridge::CanvasRegistry::new()));
    crate::js_dom_bridge::register_dom_callbacks(
        &mut sandbox,
        &mutations,
        &dom_html,
        &page_url,
        &canvas_registry,
        None,
    );

    // 同 URL+base 重复 3 次（第 2/3 次走缓存）——结果逐位一致
    sandbox
        .execute(
            r#"
            var u1 = JSON.parse(__zw_parse_url('/a/b?x=1', 'https://example.com/page?q=2'));
            var u2 = JSON.parse(__zw_parse_url('/a/b?x=1', 'https://example.com/page?q=2'));
            var u3 = JSON.parse(__zw_parse_url('/a/b?x=1', 'https://example.com/page?q=2'));
            globalThis.__same = JSON.stringify(u1) === JSON.stringify(u2) && JSON.stringify(u2) === JSON.stringify(u3);
            globalThis.__href = u1.href;
            // 不同 base 分键（不串扰）
            var u4 = JSON.parse(__zw_parse_url('/a/b?x=1', 'https://other.example.org/'));
            globalThis.__diffBase = u4.href;
            // 相对/绝对混合
            var u5 = JSON.parse(__zw_parse_url('https://abs.example.com/z', ''));
            globalThis.__abs = u5.href;
        "#,
        )
        .unwrap();
    assert_eq!(
        sandbox.execute("globalThis.__same").unwrap().value,
        "true",
        "缓存三次解析逐位一致"
    );
    assert_eq!(
        sandbox.execute("globalThis.__href").unwrap().value,
        "https://example.com/a/b?x=1"
    );
    assert_eq!(
        sandbox.execute("globalThis.__diffBase").unwrap().value,
        "https://other.example.org/a/b?x=1",
        "不同 base 分键不串扰"
    );
    assert_eq!(
        sandbox.execute("globalThis.__abs").unwrap().value,
        "https://abs.example.com/z"
    );
}

#[test]
fn test_parse_url_cache_equivalence_more() {
    // 补充形态：query/hash/端口/深路径
    use zero_script_sandbox::{Sandbox, SandboxConfig, V8Sandbox};
    let config = SandboxConfig {
        persistent_context: true,
        ..Default::default()
    };
    let mut sandbox = V8Sandbox::with_config(config).unwrap();
    let html = "<html><body></body></html>".to_string();
    let html_for_cb = html.clone();
    let _ = sandbox.install_native_bindings(Box::new(move |scope, ctx| {
        crate::dom_bindings::install_dom_bindings_from_html(scope, ctx, &html_for_cb);
    }));
    let mutations: std::sync::Arc<std::sync::Mutex<Vec<crate::js_dom_bridge::DomMutation>>> =
        std::sync::Arc::new(std::sync::Mutex::new(vec![]));
    let dom_html: std::sync::Arc<std::sync::Mutex<String>> = std::sync::Arc::new(std::sync::Mutex::new(html.clone()));
    let page_url: std::sync::Arc<std::sync::Mutex<String>> =
        std::sync::Arc::new(std::sync::Mutex::new("about:blank".to_string()));
    let canvas_registry: std::sync::Arc<std::sync::Mutex<crate::js_dom_bridge::CanvasRegistry>> =
        std::sync::Arc::new(std::sync::Mutex::new(crate::js_dom_bridge::CanvasRegistry::new()));
    crate::js_dom_bridge::register_dom_callbacks(
        &mut sandbox,
        &mutations,
        &dom_html,
        &page_url,
        &canvas_registry,
        None,
    );
    sandbox
        .execute(
            r#"
            var a = JSON.parse(__zw_parse_url('/p?q=1&z=2#frag', 'https://h.example.com:8443/base/'));
            var b = JSON.parse(__zw_parse_url('/p?q=1&z=2#frag', 'https://h.example.com:8443/base/'));
            globalThis.__r = JSON.stringify(a) === JSON.stringify(b);
            globalThis.__port = a.host;
            globalThis.__frag = a.hash;
            globalThis.__search = a.search;
        "#,
        )
        .unwrap();
    assert_eq!(
        sandbox.execute("globalThis.__r").unwrap().value,
        "true",
        "带端口/query/hash 形态缓存一致"
    );
    assert_eq!(
        sandbox.execute("globalThis.__port").unwrap().value,
        "h.example.com:8443"
    );
    assert_eq!(sandbox.execute("globalThis.__frag").unwrap().value, "#frag");
    assert_eq!(sandbox.execute("globalThis.__search").unwrap().value, "?q=1&z=2");
}
