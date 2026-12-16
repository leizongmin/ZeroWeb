// wptfyi-css 刀 k383⑯ 常驻钉测（2026-12-16）：grid-template-* repeat 体
// CSSOM 写面文法（css-grid-1 §7.1.2 repeat 体 = `[ <line-names>? <track-size>+
// <line-names>? ]+`）。体空组透明丢弃＋canonical 串化（`repeat(1, [] 10px [])`
// → `repeat(1, 10px)`，WPT grid-template-*-valid 双页锚形），体内连续线名组
// 恒拒（⑩ 体表判读体内同构，FIXME(k38310) 兑现），纯空体零轨恒拒与合法
// 非空组原样回显不回潮。修复在 style-system parse_grid_repeat_track_inner
// 单切面（template 通道规整化受理；lanes 通道白名单保态）。
// 证据：.acceptance/wptfyi-css/k38316（双臂 195 页 recon）。
// https://drafts.csswg.org/css-grid-1/#funcdef-grid-repeat

#[test]
fn test_k38316_repeatbody_transparency_and_adjacency() {
    use std::sync::{Arc, Mutex};
    use zero_script_sandbox::{Sandbox, V8Sandbox};
    crate::js_dom_bridge::publish_mut_applied_cursor(0);
    let config = zero_script_sandbox::SandboxConfig { persistent_context: true, ..Default::default() };
    let mut sandbox = V8Sandbox::with_config(config).unwrap();
    sandbox.execute(generate_js_dom_shim()).unwrap();
    let mutations: Arc<Mutex<Vec<DomMutation>>> = Arc::new(Mutex::new(vec![]));
    // 非 grid 容器：computed 回落臂 raw echo（⑩ 口径）——受理值回显存储
    // canonical 串、拒收值无声明读 "none"，全程零布局依赖。
    let dom_html: Arc<Mutex<String>> = Arc::new(Mutex::new(
        "<html><body>\
         <div id=\"b1\"></div>\
         <div id=\"b2\"></div>\
         <div id=\"b3\"></div>\
         <div id=\"b4\"></div>\
         </body></html>"
            .to_string(),
    ));
    let page_url: Arc<Mutex<String>> = Arc::new(Mutex::new("about:blank".to_string()));
    let canvas_registry: Arc<Mutex<crate::js_dom_bridge::CanvasRegistry>> =
        Arc::new(Mutex::new(crate::js_dom_bridge::CanvasRegistry::new()));
    crate::js_dom_bridge::set_pending_layout_viewport(800, 600);
    register_dom_callbacks(&mut sandbox, &mutations, &dom_html, &page_url, &canvas_registry, None);
    let gcs = |sandbox: &mut V8Sandbox, id: &str, prop: &str| -> String {
        sandbox
            .execute(&format!(
                "getComputedStyle(document.querySelector('#{id}')).getPropertyValue('{prop}')"
            ))
            .unwrap()
            .value
    };

    // WPT valid 页锚形：受理且串化不含空组（修复前整值拒收 → "none"）。
    sandbox
        .execute("document.querySelector('#b1').style.gridTemplateColumns = 'repeat(1, [] 10px [])'")
        .unwrap();
    assert_eq!(
        gcs(&mut sandbox, "b1", "grid-template-columns"),
        "repeat(1, 10px)",
        "体空组透明丢弃 canonical 串化"
    );

    // FIXME(k38310) 兑现：体内连续线名组恒拒（声明不入存储）。
    sandbox
        .execute("document.querySelector('#b2').style.gridTemplateColumns = 'repeat(2, [a] [b] 10px)'")
        .unwrap();
    assert_eq!(gcs(&mut sandbox, "b2", "grid-template-columns"), "none", "体内连续组拒收");

    // 体非空组原样回显（valid 页第二锚形回潮守）。
    sandbox
        .execute("document.querySelector('#b3').style.gridTemplateColumns = 'repeat(1, [one two] 20%)'")
        .unwrap();
    assert_eq!(
        gcs(&mut sandbox, "b3", "grid-template-columns"),
        "repeat(1, [one two] 20%)",
        "体非空组原样保留"
    );

    // 纯空体零轨恒拒口径不回潮（修复前即拒收）。
    sandbox
        .execute("document.querySelector('#b4').style.gridTemplateColumns = 'repeat(2, [])'")
        .unwrap();
    assert_eq!(gcs(&mut sandbox, "b4", "grid-template-columns"), "none", "纯空体零轨拒收不回潮");
}
