// 刀k564（wptfyi-network）：document base URL 动态 <base href> 缓存失效回归钉。
// 无 href 的 <base> 存在时不得缓存 fallback（后续 IDL/attr 写 href 不改
// ApplyGeneration，缓存会让 detached anchor href 全程按页面 URL 解析）。
// <https://html.spec.whatwg.org/multipage/urls-and-fetching.html#document-base-url>

fn k564_base_sandbox() -> zero_script_sandbox::V8Sandbox {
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
        "<html><head><base id='base'></head><body><div id='d'>x</div></body></html>".to_string(),
    ));
    let page_url: Arc<Mutex<String>> = Arc::new(Mutex::new("http://wpt.test:8000/url/page.html".to_string()));
    let canvas_registry: Arc<Mutex<crate::js_dom_bridge::CanvasRegistry>> =
        Arc::new(Mutex::new(crate::js_dom_bridge::CanvasRegistry::new()));
    register_dom_callbacks(&mut sandbox, &mutations, &dom_html, &page_url, &canvas_registry, None);
    sandbox
}

#[test]
fn test_document_base_href_cache_dynamic_r564() {
    use zero_script_sandbox::Sandbox;
    let mut sandbox = k564_base_sandbox();
    sandbox
        .execute(
            "globalThis.__preBase = document.baseURI;\
             var b = document.getElementById('base');\
             b.href = 'http://example.org/foo/bar';\
             var a = document.createElement('a');\
             a.setAttribute('href', 'http:foo.com');\
             globalThis.__r1 = a.href;\
             globalThis.__r2 = document.baseURI;\
             globalThis.__r3 = b.href;\
             b.setAttribute('href', 'http://www.example.com/a/b');\
             a.setAttribute('href', 'x');\
             globalThis.__r4 = a.href;\
             b.removeAttribute('href');\
             a.setAttribute('href', 'x');\
             globalThis.__r5 = a.href;",
        )
        .unwrap();
    assert_eq!(
        sandbox.execute("globalThis.__preBase").unwrap().value,
        "http://wpt.test:8000/url/page.html",
        "无 href base 时文档基 URL 回落页面 URL"
    );
    assert_eq!(
        sandbox.execute("globalThis.__r1").unwrap().value,
        "http://example.org/foo/foo.com",
        "base.href IDL 动态设值后 detached anchor 立即按新基解析"
    );
    assert_eq!(
        sandbox.execute("globalThis.__r2").unwrap().value,
        "http://example.org/foo/bar",
        "document.baseURI 同源更新"
    );
    assert_eq!(
        sandbox.execute("globalThis.__r3").unwrap().value,
        "http://example.org/foo/bar",
        "base.href getter 绝对 URL"
    );
    assert_eq!(
        sandbox.execute("globalThis.__r4").unwrap().value,
        "http://www.example.com/a/x",
        "setAttribute('href') 动态基变更同 turn 生效"
    );
    assert_eq!(
        sandbox.execute("globalThis.__r5").unwrap().value,
        "http://wpt.test:8000/url/x",
        "removeAttribute('href') 后 base URL 回落页面 URL"
    );
}
