// 刀k564（wptfyi-mathml）：IAH 后 getElementsByClassName 去重＋pending MathML 命名空间／
// 逻辑属性 gCS 读面回归钉。
// <https://dom.spec.whatwg.org/#dom-element-insertadjacenthtml>

fn k564_mathml_sandbox() -> zero_script_sandbox::V8Sandbox {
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
        "<html><body><div id='c'></div>\
         <div id='d' style='padding-block-start: 5px; margin-inline-end: 3px'></div></body></html>"
            .to_string(),
    ));
    let page_url: Arc<Mutex<String>> = Arc::new(Mutex::new("http://wpt.test:8000/mathml/x.html".to_string()));
    let canvas_registry: Arc<Mutex<crate::js_dom_bridge::CanvasRegistry>> =
        Arc::new(Mutex::new(crate::js_dom_bridge::CanvasRegistry::new()));
    register_dom_callbacks(&mut sandbox, &mutations, &dom_html, &page_url, &canvas_registry, None);
    sandbox
}

#[test]
fn test_iah_mathml_dedup_and_logical_property_r564() {
    use zero_script_sandbox::Sandbox;
    let mut sandbox = k564_mathml_sandbox();
    sandbox
        .execute(
            "var c = document.getElementById('c');\
             c.insertAdjacentHTML('beforeend', '<math><mi class=\"el\">x</mi></math>');\
             var els = document.getElementsByClassName('el');\
             var mi = els[0];\
             var cs = getComputedStyle(document.getElementById('d'));\
             globalThis.__r = [els.length, mi.tagName, mi.localName, mi.namespaceURI,\
               cs.getPropertyValue('padding-block-start'), cs.getPropertyValue('margin-inline-end')].join('|');",
        )
        .unwrap();
    assert_eq!(
        sandbox.execute("globalThis.__r").unwrap().value,
        "1|mi|mi|http://www.w3.org/1998/Math/MathML|5px|3px",
        "IAH 集合去重/pending ns/逻辑属性 resolved value"
    );
}
