// js_dom_bridge 测试切片 249。本文件经 `js_dom_bridge_tests.rs` 的 `include!` 并入同一模块，
// 与前序切片共享模块作用域（generate_js_dom_shim / register_dom_callbacks / DomMutation 等）。

/// R6920 钉测：offsetLeft/offsetTop 的 offsetParent=body fallback 锚语义。
/// 非定位 body 是 CSSOM View offsetParent 算法的 fallback 锚（walk 命中 BODY 或
/// 耗尽），不是普通 positioned 祖先——偏移相对初始 containing block（含 body
/// 自身 margin；offsetLeft/Top 链累计到页面坐标惯用法）。Chrome 行为 oracle：
/// body 默认 margin 8 下 float 容器静态子 offsetLeft = 文档绝对 x（css-flexbox
/// align-content-horiz-001 族 data-offset-x 8/30/52；修复前减 body rect 得
/// 0/22/44 整族 72 断言全灭）。body 自身 positioned 时是 positioned 祖先命中，
/// 保持相对 body border box。
/// https://drafts.csswg.org/cssom-view-1/#dom-htmlelement-offsetleft
/// https://drafts.csswg.org/cssom-view-1/#dom-htmlelement-offsettop
#[test]
fn test_r6920_offset_body_fallback_icb_anchor_pin() {
    use std::sync::{Arc, Mutex};
    use zero_script_sandbox::{Sandbox, V8Sandbox};
    crate::js_dom_bridge::publish_mut_applied_cursor(0);
    // mock rect：per-selector 视口 rect（与 part60 组F 钉同形）。body margin 8
    // 对应 border-box 原点 8,8；float 容器 #w 文档 x=8；子 #a 文档 (30,52)。
    let rects: std::collections::HashMap<String, String> = std::collections::HashMap::from([
        ("body".to_string(), "8,8,784,584".to_string()),
        ("#w".to_string(), "8,8,20,200".to_string()),
        ("#a".to_string(), "30,52,20,10".to_string()),
    ]);
    let dom_for = |body_style: &str| {
        let style_attr = if body_style.is_empty() {
            String::new()
        } else {
            format!(" style=\"{}\"", body_style)
        };
        format!(
            "<html><body{}>\
             <div id=\"w\" style=\"float:left;width:20px;height:200px\">\
             <div id=\"a\" style=\"width:20px;height:10px\"></div>\
             </div>\
             </body></html>",
            style_attr
        )
    };
    // 臂 1：非定位 body → ICB 锚（30,52，含 body margin；offsetParent=body，
    // body 自身 offsetParent null 不变）。
    let config = zero_script_sandbox::SandboxConfig {
        persistent_context: true,
        ..Default::default()
    };
    let mut sandbox = V8Sandbox::with_config(config).unwrap();
    sandbox.execute(generate_js_dom_shim()).unwrap();
    let mutations: Arc<Mutex<Vec<DomMutation>>> = Arc::new(Mutex::new(Vec::new()));
    let dom_html: Arc<Mutex<String>> = Arc::new(Mutex::new(dom_for("")));
    let page_url: Arc<Mutex<String>> = Arc::new(Mutex::new("about:blank".to_string()));
    let canvas_registry: Arc<Mutex<crate::js_dom_bridge::CanvasRegistry>> =
        Arc::new(Mutex::new(crate::js_dom_bridge::CanvasRegistry::new()));
    crate::js_dom_bridge::register_dom_callbacks(
        &mut sandbox,
        &mutations,
        &dom_html,
        &page_url,
        &canvas_registry,
        None,
    );
    let rects1 = rects.clone();
    sandbox.register_callback(
        "__zw_getBoundingClientRect",
        Box::new(move |args| {
            let key = args.first().map(|v| v.as_str().to_string());
            rects1.get(key.as_deref().unwrap_or("")).cloned().unwrap_or_default()
        }),
    );
    sandbox
        .execute(
            "globalThis.__r = [\
             String(document.querySelector('#a').offsetParent === document.body),\
             document.querySelector('#a').offsetLeft,\
             document.querySelector('#a').offsetTop,\
             String(document.body.offsetParent === null)].join('|');",
        )
        .unwrap();
    assert_eq!(
        sandbox.execute("globalThis.__r").unwrap().value,
        "true|30|52|true",
        "非定位 body：fallback 锚偏移相对 ICB（含 margin），offsetParent=body，body 自身 null"
    );
    // 臂 2：body position:relative → positioned 祖先命中，相对 body border box。
    let config2 = zero_script_sandbox::SandboxConfig {
        persistent_context: true,
        ..Default::default()
    };
    let mut sandbox2 = V8Sandbox::with_config(config2).unwrap();
    sandbox2.execute(generate_js_dom_shim()).unwrap();
    let mutations2: Arc<Mutex<Vec<DomMutation>>> = Arc::new(Mutex::new(Vec::new()));
    let dom_html2: Arc<Mutex<String>> = Arc::new(Mutex::new(dom_for("position:relative")));
    let page_url2: Arc<Mutex<String>> = Arc::new(Mutex::new("about:blank".to_string()));
    let canvas_registry2: Arc<Mutex<crate::js_dom_bridge::CanvasRegistry>> =
        Arc::new(Mutex::new(crate::js_dom_bridge::CanvasRegistry::new()));
    crate::js_dom_bridge::register_dom_callbacks(
        &mut sandbox2,
        &mutations2,
        &dom_html2,
        &page_url2,
        &canvas_registry2,
        None,
    );
    let rects2 = rects.clone();
    sandbox2.register_callback(
        "__zw_getBoundingClientRect",
        Box::new(move |args| {
            let key = args.first().map(|v| v.as_str().to_string());
            rects2.get(key.as_deref().unwrap_or("")).cloned().unwrap_or_default()
        }),
    );
    sandbox2
        .execute(
            "globalThis.__r = [\
             document.querySelector('#a').offsetLeft,\
             document.querySelector('#a').offsetTop].join('|');",
        )
        .unwrap();
    assert_eq!(
        sandbox2.execute("globalThis.__r").unwrap().value,
        "22|44",
        "定位 body：相对 body border box（30−8、52−8）"
    );
}
