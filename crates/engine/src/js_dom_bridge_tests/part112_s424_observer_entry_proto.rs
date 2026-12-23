use std::sync::Arc;
use zero_script_sandbox::{Sandbox, V8Sandbox};

/// s424（siteopt bilibili r1）：Observer Entry 原型成员存在性——页面 polyfill 能力门
/// （`"intersectionRatio" in IntersectionObserverEntry.prototype` /
/// `"contentRect" in ResizeObserverEntry.prototype`）依赖原型链；缺失会触发站点自带 IO
/// polyfill 覆盖本实现（bilibili 对所有目标反复 gBCR/gCS，单次 debounce tick 420ms-1.5s，
/// 累积 30s 看门狗终止）。回归同时钉：实例 own 属性仍遮蔽原型默认值；dom_bridge 回落
/// polyfill 同源补齐。
#[test]
fn test_s424_observer_entry_prototype_members() {
    let config = zero_script_sandbox::SandboxConfig {
        persistent_context: true,
        ..Default::default()
    };
    let mut sandbox = V8Sandbox::with_config(config).unwrap();
    sandbox.execute(generate_js_dom_shim()).unwrap();
    let mutations: Arc<Mutex<Vec<DomMutation>>> = Arc::new(Mutex::new(vec![]));
    let dom_html: Arc<Mutex<String>> = Arc::new(Mutex::new(
        "<html><body><div id='out'></div></body></html>".to_string(),
    ));
    let page_url: Arc<Mutex<String>> = Arc::new(Mutex::new("about:blank".to_string()));
    let canvas_registry: Arc<Mutex<crate::js_dom_bridge::CanvasRegistry>> =
        Arc::new(Mutex::new(crate::js_dom_bridge::CanvasRegistry::new()));
    register_dom_callbacks(&mut sandbox, &mutations, &dom_html, &page_url, &canvas_registry, None);

    assert_eq!(
        sandbox
            .execute(
                "String('intersectionRatio' in IntersectionObserverEntry.prototype)\
                 + '|' + String('contentRect' in ResizeObserverEntry.prototype)\
                 + '|' + String(IntersectionObserverEntry.prototype.intersectionRatio)\
                 + '|' + String(ResizeObserverEntry.prototype.contentRect)\
                 + '|' + String(new IntersectionObserverEntry({ intersectionRatio: 0.25 }).intersectionRatio)",
            )
            .unwrap()
            .value,
        "true|true|0|null|0.25",
        "IO/RO Entry 原型默认成员存在；实例 own 值保持覆盖"
    );
    assert!(
        crate::generate_dom_api_polyfill()
            .contains("IntersectionObserverEntry.prototype.intersectionRatio = 0;"),
        "dom_bridge 回落 polyfill 同步补齐 IO Entry 原型默认成员"
    );
    assert!(
        crate::generate_dom_api_polyfill().contains("ResizeObserverEntry.prototype.contentRect = null;"),
        "dom_bridge 回落 polyfill 同步补齐 RO Entry 原型默认成员"
    );
}
