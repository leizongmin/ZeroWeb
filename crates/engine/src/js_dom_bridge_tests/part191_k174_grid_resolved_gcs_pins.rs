// wptfyi-css 刀 A' 常驻钉测（2026-11-29）：getComputedStyle grid-template-columns/rows
// resolved used-value echo（CSSOM resolved value special case + CSS Grid §7.2.6）——
// 生成 grid 容器盒的元素 resolved = used 轨道 px 串（全轨道含隐式；固定 repeat 展开；
// 线名按显式模板边界插名）；非 grid 容器/display:none resolved = computed（specified
// echo 零漂移）。此前静态级联串化回显 specified 形（"1fr 1fr"/"[a] auto"），css-grid
// grid-definition/grid-items gCS 断言族系统性失配。
// https://drafts.csswg.org/css-grid-1/#resolved-track-list

#[test]
fn test_k174_grid_resolved_used_echo() {
    use std::sync::{Arc, Mutex};
    use zero_script_sandbox::{Sandbox, V8Sandbox};
    crate::js_dom_bridge::publish_mut_applied_cursor(0);
    let config = zero_script_sandbox::SandboxConfig { persistent_context: true, ..Default::default() };
    let mut sandbox = V8Sandbox::with_config(config).unwrap();
    sandbox.execute(generate_js_dom_shim()).unwrap();
    let mutations: Arc<Mutex<Vec<DomMutation>>> = Arc::new(Mutex::new(vec![]));
    let dom_html: Arc<Mutex<String>> = Arc::new(Mutex::new(
        "<html><body>\
         <div id=\"g1\" style=\"display:grid;width:500px;grid-template-columns:200px 1fr;grid-template-rows:auto auto\">\
         <div></div><div></div></div>\
         <div id=\"g2\" style=\"display:grid;grid-template-columns:repeat(2,100px)\">\
         <div style=\"width:90px;height:10px\"></div></div>\
         <div id=\"g3\" style=\"display:grid;width:400px;grid-template-columns:[a] 100px [b] 1fr [c]\">\
         <div style=\"width:90px;height:10px\"></div></div>\
         <div id=\"g4\" style=\"display:grid;width:300px\">\
         <div style=\"width:90px;height:10px\"></div></div>\
         <div id=\"g5\" style=\"display:grid\"></div>\
         <div id=\"g6\" style=\"display:none;grid-template-columns:100px 50px\"></div>\
         <div id=\"plain\" style=\"grid-template-columns:1fr 1fr\"></div>\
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

    // ① fr 展开：500px 容器 200px + 1fr → used "200px 300px"（此前回显 "200px 1fr"）。
    assert_eq!(gcs(&mut sandbox, "g1", "grid-template-columns"), "200px 300px", "1fr → used px 展开");
    // ② auto 行轨：空 item 行高 0（此前回显 "auto auto"）。
    assert_eq!(gcs(&mut sandbox, "g1", "grid-template-rows"), "0px 0px", "auto 行轨 used 0px");
    // ③ repeat() 展开：fixed repeat(2,100px) → used "100px 100px"（此前回显
    // "repeat(2,100px)"——§7.2.6 used 串不用 repeat 记法）。单 item 隐式行轨 10px。
    assert_eq!(gcs(&mut sandbox, "g2", "grid-template-columns"), "100px 100px", "repeat 展开");
    assert_eq!(gcs(&mut sandbox, "g2", "grid-template-rows"), "10px", "隐式行轨入串（§7.2.6）");
    // ④ 线名按显式模板边界插名：[a] 100px [b] 300px [c]（500? no 400 容器 1fr=300）。
    assert_eq!(
        gcs(&mut sandbox, "g3", "grid-template-columns"),
        "[a] 100px [b] 300px [c]",
        "线名插显式区边界"
    );
    // ⑤ 无模板 grid：auto 轨经 justify-content:normal（§12.8 stretch）撑满 300px
    // 容器（此前回显 "none"——§7.2.6 隐式轨也在 used 串）。
    assert_eq!(gcs(&mut sandbox, "g4", "grid-template-columns"), "300px", "无模板 auto 轨 stretch used");
    // ⑥ 零轨道容器："none"（空 explicit + 无 item）。
    assert_eq!(gcs(&mut sandbox, "g5", "grid-template-columns"), "none", "零轨道容器 none");
    // ⑦ display:none：不生成 grid 容器盒 → resolved = computed（specified echo）。
    assert_eq!(
        gcs(&mut sandbox, "g6", "grid-template-columns"),
        "100px 50px",
        "display:none 回落 computed（门臂零漂移）"
    );
    // ⑧ 非 grid 容器：resolved = computed（specified echo，R2740 既有 P 键零漂移锚）。
    assert_eq!(
        gcs(&mut sandbox, "plain", "grid-template-columns"),
        "1fr 1fr",
        "非 grid 容器回落 specified（门臂）"
    );
}
