// 刀176 探针（临时，诊断后删除）：复现 ab_compare polyfill 面——真实页 HTML
// + https URL，打印 document 注册表状态与 qSel 调用形。
#[test]
fn test_k176_abprobe_scratch() {
    use std::sync::{Arc, Mutex};
    let mut sandbox = zero_script_sandbox::V8Sandbox::with_config(
        zero_script_sandbox::SandboxConfig { persistent_context: true, ..Default::default() },
    )
    .unwrap();
    sandbox.execute(crate::js_dom_bridge::generate_js_dom_shim()).unwrap();
    let mutations: Arc<Mutex<Vec<DomMutation>>> = Arc::new(Mutex::new(vec![]));
    let dom_html: Arc<Mutex<String>> =
        Arc::new(Mutex::new("<html><body><a title=\"1\">x</a><b>y</b></body></html>".to_string()));
    let page_url: Arc<Mutex<String>> = Arc::new(Mutex::new("https://zero.test/ab-compare".to_string()));
    let canvas_registry: std::sync::Arc<std::sync::Mutex<crate::js_dom_bridge::CanvasRegistry>> =
        std::sync::Arc::new(std::sync::Mutex::new(crate::js_dom_bridge::CanvasRegistry::new()));
    register_dom_callbacks(&mut sandbox, &mutations, &dom_html, &page_url, &canvas_registry, None);
    let probe = r#"
      var _p = {};
      _p.reg = String(globalThis.__zwK176Has ? globalThis.__zwK176Has(document) : 'no-fn');
      _p.strict = String(globalThis.__zwK176StrictOk ? globalThis.__zwK176StrictOk(document) : 'no-fn');
      _p.armed = String(globalThis.__zwK176Armed);
      _p.docType = Object.prototype.toString.call(document);
      _p.docIsGlobal = String(document === globalThis.document);
      try { _p.qsel = String(document.querySelector('a').tagName); }
      catch (e) { _p.qsel = 'THROW:' + (e && e.message || e); }
      try { _p.bodyTag = String(document.body ? document.body.tagName : 'null'); }
      catch (e) { _p.bodyTag = 'THROW:' + (e && e.message || e); }
      JSON.stringify(_p);
    "#;
    let out = sandbox.execute(probe).unwrap().value;
    println!("PROBE-SCRATCH: {}", out);
}
