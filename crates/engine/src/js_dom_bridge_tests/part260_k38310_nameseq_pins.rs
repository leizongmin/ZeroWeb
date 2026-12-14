// wptfyi-css 刀 k383⑩ 常驻钉测（2026-12-15）：grid-template-* 连续线名组
// CSSOM 写面拒收（css-grid-1 §7.1.3 <track-list> 文法——组间必有 ≥1 轨尺寸
// 词元）。病形 `[a] [b] auto [c d] [e]` 此前宽容受理，经 used 轨道串化泄漏
// `[a b] 0px [c d e]`，且写面正确拒收的 11 病形在真页（不重置）粘滞传导同
// 一串（WPT grid-support-named-grid-lines-001 双页 24F）。修复在
// style-system parse_grid_track_list 单切面（长手写面/简写展开/声明解析同
// 源路由），本钉测端到端验证 CSSOM 写面拒收行为：拒收声明不入存储（gCS
// "none"），合法组-尺寸交替与非 grid raw-echo 通道不回潮。
// 证据：.acceptance/wptfyi-css/k38310（双臂 193 页 recon）。
// https://drafts.csswg.org/css-grid-1/#typedef-track-list

#[test]
fn test_k38310_nameseq_write_face_rejection() {
    use std::sync::{Arc, Mutex};
    use zero_script_sandbox::{Sandbox, V8Sandbox};
    crate::js_dom_bridge::publish_mut_applied_cursor(0);
    let config = zero_script_sandbox::SandboxConfig { persistent_context: true, ..Default::default() };
    let mut sandbox = V8Sandbox::with_config(config).unwrap();
    sandbox.execute(generate_js_dom_shim()).unwrap();
    let mutations: Arc<Mutex<Vec<DomMutation>>> = Arc::new(Mutex::new(vec![]));
    // 非 grid 容器：computed 回落臂 raw echo（⑨ c2 口径）——合法值回显原文、
    // 拒收值无声明读 "none"，全程零布局依赖。
    let dom_html: Arc<Mutex<String>> = Arc::new(Mutex::new(
        "<html><body>\
         <div id=\"a1\"></div>\
         <div id=\"a2\"></div>\
         <div id=\"a3\"></div>\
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

    // 连续线名组病形：写面拒收（声明不入存储）→ gCS "none"。
    sandbox
        .execute("document.querySelector('#a1').style.gridTemplateColumns = '[a] [b] auto [c d] [e]'")
        .unwrap();
    assert_eq!(gcs(&mut sandbox, "a1", "grid-template-columns"), "none", "连续组病形拒收");

    // 括号病形控制臂（修复前即拒收，口径不回潮）。
    sandbox
        .execute("document.querySelector('#a2').style.gridTemplateColumns = '[a [b]] auto [c]'")
        .unwrap();
    assert_eq!(gcs(&mut sandbox, "a2", "grid-template-columns"), "none", "嵌套括号拒收不回潮");

    // 合法组-尺寸交替：声明受理 → 非 grid raw echo 原文（通道不回潮）。
    sandbox
        .execute("document.querySelector('#a3').style.gridTemplateColumns = '[a] auto [b] auto [c]'")
        .unwrap();
    assert_eq!(
        gcs(&mut sandbox, "a3", "grid-template-columns"),
        "[a] auto [b] auto [c]",
        "合法交替形 raw echo"
    );
}
