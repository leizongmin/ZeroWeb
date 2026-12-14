// wptfyi-css 刀 k383⑨ 常驻钉测（2026-12-14）：grid 容器轨道混型 calc % 叶解析
// （css-grid-1 §7.2.5 轨道 % 基＝轨道轴 content box + css-values-4 §10.5 混型
// 型别）。converter parse 期按容器轨道轴 definite 尺寸注入 % 基：列轴＝content
// box 宽、行轴＝content box 高（行轴页 oracle `calc(30% + 40px)`→`220px`
// ＝30%×600 直证分轴）；和 < 0 钳 0（track-breadth 禁负，⑧ 同口径）。基缺席
// （非 definite 容器）维持 auto 回退；grid-auto-* 轨道链不注入（挂账
// FIXME(calc-track-mixed) 续）；非 grid 容器 computed 回落臂维持 raw echo
//（⑧ a8 口径）。gCS 对 grid 容器走 §7.2.6 used 轨道串通道——本钉测即端到端
// 验证 converter 接线（parse→taffy used→LayoutResult 轨道串）。
// 证据：.acceptance/wptfyi-css/k3839（双臂 193 页 recon）。
// https://drafts.csswg.org/css-grid-1/#resolved-track-list

#[test]
fn test_k3839_calctrack_mixed_basis() {
    use std::sync::{Arc, Mutex};
    use zero_script_sandbox::{Sandbox, V8Sandbox};
    crate::js_dom_bridge::publish_mut_applied_cursor(0);
    let config = zero_script_sandbox::SandboxConfig { persistent_context: true, ..Default::default() };
    let mut sandbox = V8Sandbox::with_config(config).unwrap();
    sandbox.execute(generate_js_dom_shim()).unwrap();
    let mutations: Arc<Mutex<Vec<DomMutation>>> = Arc::new(Mutex::new(vec![]));
    let dom_html: Arc<Mutex<String>> = Arc::new(Mutex::new(
        "<html><body>\
         <div id=\"a1\" style=\"display:grid;width:300px;height:600px;font-size:40px;grid-template-columns:calc(30% + 40px)\"></div>\
         <div id=\"a2\" style=\"display:grid;width:300px;height:600px;font-size:40px;grid-template-rows:calc(30% + 40px)\"></div>\
         <div id=\"a4\" style=\"display:grid;width:300px;height:600px;font-size:40px;grid-template-columns:calc(30% - 100px)\"></div>\
         <div id=\"c1\" style=\"display:grid;height:600px;font-size:40px;grid-template-rows:calc(30% + 40px)\"></div>\
         <div id=\"c3a\" style=\"display:grid;width:300px;height:600px;font-size:40px;grid-template-columns:20%\"></div>\
         <div id=\"c3b\" style=\"display:grid;width:300px;height:600px;font-size:40px;grid-template-rows:20%\"></div>\
         <div id=\"c2\" style=\"font-size:40px;grid-template-columns:calc(30% + 40px)\"></div>\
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

    // 列轴混型 calc：% 叶按 content box 宽（300）解析，30%×300+40=130px。
    assert_eq!(gcs(&mut sandbox, "a1", "grid-template-columns"), "130px", "列轴混型 % 基");
    // 行轴同式：% 叶按 content box 高（600）解析，30%×600+40=220px（分轴直证）。
    assert_eq!(gcs(&mut sandbox, "a2", "grid-template-rows"), "220px", "行轴 % 基分轴");
    // 负混型和钳 0px（track-breadth 禁负，⑧ 同口径）。
    assert_eq!(gcs(&mut sandbox, "a4", "grid-template-columns"), "0px", "负混型钳 0px");
    // 仅 definite 高（宽 auto）：行轴基仍在（高 600→220px），轴独立。
    assert_eq!(gcs(&mut sandbox, "c1", "grid-template-rows"), "220px", "行轴基仅依赖高声明");
    // 纯 % 轨恒稳控制臂（PurePercentage 既有通道零扰动）。
    assert_eq!(gcs(&mut sandbox, "c3a", "grid-template-columns"), "60px", "纯 % 列恒稳");
    assert_eq!(gcs(&mut sandbox, "c3b", "grid-template-rows"), "120px", "纯 % 行恒稳");
    // 非 grid 容器 computed 回落臂维持 raw echo（基注入不越 display:grid 门）。
    assert_eq!(
        gcs(&mut sandbox, "c2", "grid-template-columns"),
        "calc(30% + 40px)",
        "非 grid raw echo（控制臂）"
    );
}
