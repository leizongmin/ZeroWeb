// wptfyi-css 刀 k383⑥ 常驻钉测（2026-12-14）：getComputedStyle grid-template-columns/rows
// resolved 非 grid 容器内在 auto-repeat 塌缩臂（CSS Grid §7.2.6 resolved track list，
// tentative 分支）。非 grid 容器 ∧ auto-fill/auto-fit × 内在轨函数（auto/min-content/
// max-content/fit-content(…)）→ 整列塌缩 "none"；定值 auto-repeat（repeat(auto-fill, 2px)）、
// 固定次数 repeat(2, auto)、无 repeat 值仍回显 computed（specified echo 零漂移，Oriol
// control 页语义）。触发面：computed_style_cache grid_resolved_for_selector 非 grid 早退臂。
// 证据：.acceptance/wptfyi-css/k3836（双臂 191 页 recon 硬门全绿，两 tentative 页 12F→12P）。
// https://drafts.csswg.org/css-grid-1/#resolved-track-list

#[test]
fn test_k3836_nongrid_intrinsic_auto_repeat_resolved() {
    use std::sync::{Arc, Mutex};
    use zero_script_sandbox::{Sandbox, V8Sandbox};
    crate::js_dom_bridge::publish_mut_applied_cursor(0);
    let config = zero_script_sandbox::SandboxConfig { persistent_context: true, ..Default::default() };
    let mut sandbox = V8Sandbox::with_config(config).unwrap();
    sandbox.execute(generate_js_dom_shim()).unwrap();
    let mutations: Arc<Mutex<Vec<DomMutation>>> = Arc::new(Mutex::new(vec![]));
    let dom_html: Arc<Mutex<String>> = Arc::new(Mutex::new(
        "<html><body>\
         <div id=\"ng1\" style=\"grid-template-columns:1px repeat(auto-fill, auto) 3px\"></div>\
         <div id=\"ng2\" style=\"grid-template-rows:1px repeat(auto-fit, min-content) 3px\"></div>\
         <div id=\"ng3\" style=\"grid-template-columns:1px [a] repeat(auto-fill, min-content max-content) 2px\"></div>\
         <div id=\"ng4\" style=\"grid-template-columns:[a] 1em repeat(auto-fit, max-content [b] auto) 1em\"></div>\
         <div id=\"ng5\" style=\"grid-template-columns:100% [a] repeat(auto-fill, [b] fit-content(200px)) [c]\"></div>\
         <div id=\"d1\" style=\"grid-template-columns:repeat(auto-fill, 2px)\"></div>\
         <div id=\"d2\" style=\"grid-template-columns:repeat(2, auto)\"></div>\
         <div id=\"d3\" style=\"grid-template-columns:auto min-content\"></div>\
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

    // 内在 auto-fill/auto-fit → 整列塌缩 "none"（tentative 页 12 形代表形）。
    assert_eq!(gcs(&mut sandbox, "ng1", "grid-template-columns"), "none", "auto-fill × auto 塌缩");
    assert_eq!(gcs(&mut sandbox, "ng2", "grid-template-rows"), "none", "auto-fit × min-content 行轴塌缩");
    // 线名在 repeat 外/内均不阻断塌缩判定（tokenizer 按词元切分，线名剥离）。
    assert_eq!(gcs(&mut sandbox, "ng3", "grid-template-columns"), "none", "线名外置 + 多内在函数塌缩");
    assert_eq!(gcs(&mut sandbox, "ng4", "grid-template-columns"), "none", "线名内置 + auto-fit 塌缩");
    assert_eq!(gcs(&mut sandbox, "ng5", "grid-template-columns"), "none", "fit-content() 计内在塌缩");
    // 定值 auto-repeat：不塌缩，回显 computed（Oriol control 页语义，definite 臂零漂移）。
    assert_eq!(
        gcs(&mut sandbox, "d1", "grid-template-columns"),
        "repeat(auto-fill, 2px)",
        "定值 auto-fill 回显（控制臂）"
    );
    // 固定次数 repeat(2, auto)：非 auto-repeat（次数确定），内在函数不触发塌缩。
    assert_eq!(gcs(&mut sandbox, "d2", "grid-template-columns"), "repeat(2, auto)", "固定次数回显（控制臂）");
    // 无 repeat 值：回显 computed 原样（filter 阴性臂零漂移，R2740 既有 P 键锚）。
    assert_eq!(gcs(&mut sandbox, "d3", "grid-template-columns"), "auto min-content", "无 repeat 回显（门臂）");
}
