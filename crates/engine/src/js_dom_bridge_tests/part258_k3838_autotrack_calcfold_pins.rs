// wptfyi-css 刀 k383⑧ 常驻钉测（2026-12-14）：getComputedStyle grid-auto-columns/rows
// computed 接线（css-grid-1 §6.4 as specified 同 §7.2.5 通道）＋无 % 平铺 calc 体折叠
// （css-values-3 calc computed：em 项按元素字号解析求和；track-breadth 文法禁负→
// 和 < 0 钳 0px，grid-auto 页 oracle `calc(10px - 0.5em)`→`0px` 形）。含 %/嵌套 calc
// 维持 raw（% used 值 taffy calc_resolver 混型域挂账切⑨）；minmax/fit-content 包裹
// 形逐字对 oracle；⑦ 位 grid-template 同折叠（§7.2.5 同 length-percentage 计算口径）。
// 证据：.acceptance/wptfyi-css/k3838（双臂 193 页 recon，grid-auto 双页 7F+7F→0F）。
// https://drafts.csswg.org/css-grid-1/#propdef-grid-auto-columns

#[test]
fn test_k3838_autotrack_calcfold_computed() {
    use std::sync::{Arc, Mutex};
    use zero_script_sandbox::{Sandbox, V8Sandbox};
    crate::js_dom_bridge::publish_mut_applied_cursor(0);
    let config = zero_script_sandbox::SandboxConfig { persistent_context: true, ..Default::default() };
    let mut sandbox = V8Sandbox::with_config(config).unwrap();
    sandbox.execute(generate_js_dom_shim()).unwrap();
    let mutations: Arc<Mutex<Vec<DomMutation>>> = Arc::new(Mutex::new(vec![]));
    let dom_html: Arc<Mutex<String>> = Arc::new(Mutex::new(
        "<html><body>\
         <div id=\"a1\" style=\"font-size:40px;grid-auto-columns:calc(10px + 0.5em)\"></div>\
         <div id=\"a2\" style=\"font-size:40px;grid-auto-columns:calc(10px - 0.5em)\"></div>\
         <div id=\"a3\" style=\"font-size:40px;grid-auto-columns:minmax(calc(10px + 0.5em), max-content)\"></div>\
         <div id=\"a4\" style=\"font-size:40px;grid-auto-columns:fit-content(calc(10px - 0.5em))\"></div>\
         <div id=\"a5\" style=\"font-size:40px;grid-auto-rows:calc(10px + 0.5em)\"></div>\
         <div id=\"a6\" style=\"font-size:40px;grid-auto-columns:calc(30% + 40px)\"></div>\
         <div id=\"a7\" style=\"font-size:40px;grid-template-columns:calc(10px + 0.5em)\"></div>\
         <div id=\"a8\" style=\"font-size:40px;grid-template-columns:calc(30% + 40px)\"></div>\
         <div id=\"c1\" style=\"font-size:40px;grid-auto-columns:minmax(1px, 5fr)\"></div>\
         <div id=\"g1\" style=\"font-size:40px;grid-auto-columns:min-content\"></div>\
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

    // 裸 calc：em 项解析求和；负和钳 0px（track-breadth 禁负 oracle 形）。
    assert_eq!(gcs(&mut sandbox, "a1", "grid-auto-columns"), "30px", "裸 calc em 折叠");
    assert_eq!(gcs(&mut sandbox, "a2", "grid-auto-columns"), "0px", "负和钳 0px");
    // minmax/fit-content 包裹形逐字对 oracle（首参折叠、包裹结构原样）。
    assert_eq!(
        gcs(&mut sandbox, "a3", "grid-auto-columns"),
        "minmax(30px, max-content)",
        "minmax 首参 calc 折叠"
    );
    assert_eq!(
        gcs(&mut sandbox, "a4", "grid-auto-columns"),
        "fit-content(0px)",
        "fit-content 负 calc 钳 0px"
    );
    assert_eq!(gcs(&mut sandbox, "a5", "grid-auto-rows"), "30px", "行轴同通道");
    // 含 % calc 维持 raw（% 折叠挂账域， FIXME 不半改写）。
    assert_eq!(
        gcs(&mut sandbox, "a6", "grid-auto-columns"),
        "calc(30% + 40px)",
        "% calc 原样（挂账域）"
    );
    // ⑦ 位 grid-template 同口径折叠（§7.2.5 length-percentage computed）。
    assert_eq!(gcs(&mut sandbox, "a7", "grid-template-columns"), "30px", "template 位同折叠");
    assert_eq!(
        gcs(&mut sandbox, "a8", "grid-template-columns"),
        "calc(30% + 40px)",
        "template 位 % calc 原样"
    );
    // 恒等控制：无 e/E 快路径 + 含 e 无数字段两形零漂移。
    assert_eq!(gcs(&mut sandbox, "c1", "grid-auto-columns"), "minmax(1px, 5fr)", "快路径恒等（控制臂）");
    assert_eq!(gcs(&mut sandbox, "g1", "grid-auto-columns"), "min-content", "关键词恒等（控制臂）");
}
