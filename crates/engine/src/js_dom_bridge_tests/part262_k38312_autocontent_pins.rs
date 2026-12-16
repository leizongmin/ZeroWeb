// wptfyi-css 刀 k383⑫ 常驻钉测（2026-12-15）：grid-auto-* 裸内容关键字臂——
// `min-content`/`max-content` 经 parse_single_auto_track_with_context 落 AUTO
// 回退（无内容关键字臂），隐式轨按 §12.8 stretch 吸收剩余空间（css-grid-1
// §7.2.1/§11.2：裸关键字 min/max sizing function 同为该关键字，≡
// minmax(min-content, min-content)；grid-template-* 通道 ⑪ 已修，auto 通道
// 曾缺臂）。判别臂：同文本双容器自守门（文本测零宽即失败），隐式列宽
// min-content < max-content 且均小于 stretch 满宽（修复前双臂都＝790px＝
// 800px 容器 − 10px 显式列）。
// 证据：.acceptance/wptfyi-css/k38312（双臂 195 页 recon）。
// https://www.w3.org/TR/css-grid-1/#track-sizes

#[test]
fn test_k38312_auto_content_pins() {
    use std::sync::{Arc, Mutex};
    use zero_script_sandbox::{Sandbox, V8Sandbox};
    crate::js_dom_bridge::publish_mut_applied_cursor(0);
    let config = zero_script_sandbox::SandboxConfig { persistent_context: true, ..Default::default() };
    let mut sandbox = V8Sandbox::with_config(config).unwrap();
    sandbox.execute(generate_js_dom_shim()).unwrap();
    let mutations: Arc<Mutex<Vec<DomMutation>>> = Arc::new(Mutex::new(vec![]));
    let dom_html: Arc<Mutex<String>> = Arc::new(Mutex::new(
        "<html><body>\
         <div id=\"ac\" style=\"display:grid;width:800px;grid-template-columns:10px;grid-auto-columns:min-content\"><div style=\"grid-column:2\">GRID ITEM</div></div>\
         <div id=\"ax\" style=\"display:grid;width:800px;grid-template-columns:10px;grid-auto-columns:max-content\"><div style=\"grid-column:2\">GRID ITEM</div></div>\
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
    let second_track = |sandbox: &mut V8Sandbox, id: &str| -> f32 {
        let v = gcs(sandbox, id, "grid-template-columns");
        v.split_whitespace()
            .nth(1)
            .and_then(|t| t.trim_end_matches("px").parse().ok())
            .unwrap_or_else(|| panic!("#{id} 隐式列 used 值应为 '10px NNNpx' 串，got '{v}'"))
    };

    // 自守门：同文本 min-content 隐式列 < max-content 隐式列（修复前双臂都＝
    // 790px stretch 满宽即双败）。文本测零宽即失败。
    let minc = second_track(&mut sandbox, "ac");
    let maxc = second_track(&mut sandbox, "ax");
    assert!(minc > 0.0, "文本须测出非零宽（字体度量自守门）");
    assert!(
        minc < maxc,
        "min-content 隐式列（{minc}px）须严格小于 max-content 隐式列（{maxc}px）——grid-auto-* 裸关键字同关键字映射"
    );
    assert!(
        maxc < 790.0,
        "max-content 隐式列（{maxc}px）不得吸收剩余空间（AUTO 回退即 stretch 到 790px）"
    );
}
