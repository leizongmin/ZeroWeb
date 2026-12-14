// wptfyi-css 刀 k383⑦ 常驻钉测（2026-12-14）：getComputedStyle grid-template-columns/rows
// computed 轨道串 font 相对长度解析（CSS Grid §7.2.5 computed value of a track listing）。
// resolved 特例通道（⑥ grid_resolved_for_selector used/塌缩臂）之外的 computed 回落臂按
// 元素字号把 em 解析为 px（% / fr / 线名 / rem 原样；calc() 体内跳过——FIXME computed
// calc 折叠通道未建，挂账）。存储仍持 raw specified：layout converter（已有 em 解析）、
// subgrid 侧槽、CSSOM specified 串化、动画 stored-string 读者全部零漂移。
// 证据：.acceptance/wptfyi-css/k3837（双臂 191 页 recon 硬门全绿，nogrid 控制双页
// 3F+3F→0F，+6P/−6F 恰为 6 个 em 键，REGRESSED=0）。
// https://drafts.csswg.org/css-grid-1/#computed-tracks

#[test]
fn test_k3837_tracklist_em_resolve_computed() {
    use std::sync::{Arc, Mutex};
    use zero_script_sandbox::{Sandbox, V8Sandbox};
    crate::js_dom_bridge::publish_mut_applied_cursor(0);
    let config = zero_script_sandbox::SandboxConfig { persistent_context: true, ..Default::default() };
    let mut sandbox = V8Sandbox::with_config(config).unwrap();
    sandbox.execute(generate_js_dom_shim()).unwrap();
    let mutations: Arc<Mutex<Vec<DomMutation>>> = Arc::new(Mutex::new(vec![]));
    let dom_html: Arc<Mutex<String>> = Arc::new(Mutex::new(
        "<html><body>\
         <div id=\"e1\" style=\"font-size:10px;grid-template-columns:[a] 1em repeat(1, 2em [b] 3em) 4em [d]\"></div>\
         <div id=\"e2\" style=\"font-size:10px;grid-template-columns:[a] 1em repeat(auto-fill, 2em [b] 3em) 4em [d]\"></div>\
         <div id=\"e3\" style=\"font-size:10px;grid-template-rows:[a] 1em repeat(auto-fit, 2em [b] 3em) 4em [d]\"></div>\
         <div id=\"e4\" style=\"grid-template-columns:1em\"></div>\
         <div id=\"g1\" style=\"font-size:10px;grid-template-columns:10em 50% 1fr [item]\"></div>\
         <div id=\"g2\" style=\"font-size:10px;grid-template-columns:calc(1em + 2px) 2em\"></div>\
         <div id=\"g4\" style=\"font-size:10px;grid-template-columns:2rem 3em\"></div>\
         <div id=\"c1\" style=\"grid-template-columns:[a] 1px repeat(1, 2px [b] 3px) 4px [d]\"></div>\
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

    // em 按元素字号解析（nogrid 控制页 3 形代表形，battery F2P 键逐字）。
    assert_eq!(
        gcs(&mut sandbox, "e1", "grid-template-columns"),
        "[a] 10px repeat(1, 20px [b] 30px) 40px [d]",
        "固定次数 repeat 内外 em 解析"
    );
    assert_eq!(
        gcs(&mut sandbox, "e2", "grid-template-columns"),
        "[a] 10px repeat(auto-fill, 20px [b] 30px) 40px [d]",
        "auto-fill 定值 repeat 内 em 解析"
    );
    assert_eq!(
        gcs(&mut sandbox, "e3", "grid-template-rows"),
        "[a] 10px repeat(auto-fit, 20px [b] 30px) 40px [d]",
        "行轴同通道（auto-fit 定值 repeat）"
    );
    // 无字号声明 → 根默认字号基（16px）。
    assert_eq!(gcs(&mut sandbox, "e4", "grid-template-columns"), "16px", "根默认字号 em 基");
    // 线名 "item" 含 'e' 但非数字运行段：词法守卫阴性臂（不被误改写）。
    assert_eq!(
        gcs(&mut sandbox, "g1", "grid-template-columns"),
        "100px 50% 1fr [item]",
        "线名/fr/% 原样，em 解析"
    );
    // calc() 体内跳过改写（FIXME computed calc 折叠通道未建挂账；体内 em 保持 raw）。
    assert_eq!(
        gcs(&mut sandbox, "g2", "grid-template-columns"),
        "calc(1em + 2px) 20px",
        "calc 体跳过，体外 em 解析"
    );
    // rem 不解析（R4643 记档口径：根依赖面维持记档候选）。
    assert_eq!(gcs(&mut sandbox, "g4", "grid-template-columns"), "2rem 30px", "rem 原样 em 解析");
    // px 现值恒等控制：扫描器走慢路径（含 'e'）但零改写（⑦ serve 站阴性臂零漂移）。
    assert_eq!(
        gcs(&mut sandbox, "c1", "grid-template-columns"),
        "[a] 1px repeat(1, 2px [b] 3px) 4px [d]",
        "px 现值恒等（控制臂）"
    );
}
