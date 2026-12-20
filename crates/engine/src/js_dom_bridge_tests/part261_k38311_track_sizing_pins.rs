// wptfyi-css 刀 k383⑪ 常驻钉测（2026-12-15）：grid 轨道定寸双缺陷——
// ① 裸 `min-content` 轨道 max 侧误配 MAX_CONTENT（css-grid-1 §7.2.1/§11.2：裸
//   关键字 min/max sizing function 同为 min-content，≡ minmax(min-content,
//   min-content)）；误配使 growth_limit 抬到 max-content 贡献，maximize tracks
//   阶段（§11.6）又把 base 推到该假限——单轨 min-content 表现为 max-content 宽。
// ② distribute_space_up_to_limits 分轮分配不扣已累积 item_incurred_increase
//   （§11.5.1 "Distribute space up to limits"：冻结条件 = affected size +
//   item-incurred increase 达限）→ 多轮分配下越限轨反复重收全额房间，累积
//   越过 growth limit（上游 taffy 0.12.2 同缺陷，本地修复）。
// 判别臂：② 用无文本纯 minmax px 形（零字体依赖）；①③ 同文本自守门（文本
// 测零宽即失败）。修复前预期：① min-content 轨 == max-content 轨；② 端点
// 550px；③ 100px 600px。
// 证据：.acceptance/wptfyi-css/k38311（探针 round4 + 双臂 193 页 recon）。
// https://www.w3.org/TR/css-grid-1/#track-sizes

#[test]
fn test_k38311_track_sizing_pins() {
    use std::sync::{Arc, Mutex};
    use zero_script_sandbox::{Sandbox, V8Sandbox};
    crate::js_dom_bridge::publish_mut_applied_cursor(0);
    let config = zero_script_sandbox::SandboxConfig { persistent_context: true, ..Default::default() };
    let mut sandbox = V8Sandbox::with_config(config).unwrap();
    sandbox.execute(generate_js_dom_shim()).unwrap();
    let mutations: Arc<Mutex<Vec<DomMutation>>> = Arc::new(Mutex::new(vec![]));
    let dom_html: Arc<Mutex<String>> = Arc::new(Mutex::new(
        "<html><body>\
         <div id=\"mb\" style=\"display:grid;width:800px;grid-template-columns:min-content\"><div>GRID ITEM</div></div>\
         <div id=\"mc\" style=\"display:grid;width:800px;grid-template-columns:max-content\"><div>GRID ITEM</div></div>\
         <div id=\"ep\" style=\"display:grid;width:800px;grid-template-columns:min-content minmax(300px,500px)\"><div>GRID ITEM</div></div>\
         <div id=\"ov\" style=\"display:grid;width:800px;grid-template-columns:minmax(0px,100px) minmax(0px,500px)\"><div></div><div></div></div>\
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

    // ① Fix A 单轨：min-content 轨严格小于同文本 max-content 轨（修复前两者同宽
    // ——max 侧假限把 base 推到 max-content 贡献）。文本测零宽即失败（自守门）。
    let minc: f32 = gcs(&mut sandbox, "mb", "grid-template-columns")
        .trim_end_matches("px")
        .parse()
        .expect("min-content 轨 used 值应为 px 串");
    let maxc: f32 = gcs(&mut sandbox, "mc", "grid-template-columns")
        .trim_end_matches("px")
        .parse()
        .expect("max-content 轨 used 值应为 px 串");
    assert!(minc > 0.0, "文本须测出非零宽（字体度量自守门）");
    assert!(
        minc < maxc,
        "min-content 轨（{minc}px）须严格小于 max-content 轨（{maxc}px）——裸 min-content max 侧=MIN_CONTENT"
    );

    // ② Fix A 端点：min-content + minmax(300px,500px) → 第二轨恰 500px。修复前
    // growth_limit 假限使 iter1 给 a 轨多分 (maxc−minc)，iter2 b 轨越限收满
    // 200px，端点 550px（= 500 + maxc−minc）。
    let ep = gcs(&mut sandbox, "ep", "grid-template-columns");
    assert_eq!(
        ep.split_whitespace().last(),
        Some("500px"),
        "minmax(300px,500px) 端点恰 500px（越限即 min-content max 侧误配），got '{ep}'"
    );

    // ③ Fix B 无文本判别：minmax(0px,100px) + minmax(0px,500px) 800px 容器。
    // iter1 双轨各 +100 后 a 轨冻结；iter2 剩余额度须扣 b 轨已累积 100px
    // （=400）——修复前不扣（=500）→ b 轨累计 600px 越限 100px。
    assert_eq!(
        gcs(&mut sandbox, "ov", "grid-template-columns"),
        "100px 500px",
        "分轮分配冻结累计：distribute 剩余额度扣已累积 item_incurred_increase"
    );
}
