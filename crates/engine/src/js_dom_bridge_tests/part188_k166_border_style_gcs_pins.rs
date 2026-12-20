// wptfyi-css k166 刀 常驻钉测（2026-11-29）：getComputedStyle border-style
// 四边聚合读出（此前聚合臂缺位恒返 ''——nested-query-containers 页
// cs.borderStyle 空串 32F：display/border 规则链与 @container 求值全通，
// 唯聚合读数缺位）。钉面：CSSOM 简写最短形去重（1/2/3/4 值）＋未设边框
// 初始 none（非空串）＋camelCase gCS 通道（页同构读法）。
// https://drafts.csswg.org/cssom-1/#serialize-a-css-value

#[test]
fn test_k166_border_style_aggregate_gcs() {
    let html = "<html><body>\
        <div id=\"one\" style=\"border-style: dotted\"></div>\
        <div id=\"two\" style=\"border-style: dotted solid\"></div>\
        <div id=\"three\" style=\"border-style: dotted solid dashed\"></div>\
        <div id=\"four\" style=\"border-style: dotted dashed solid double\"></div>\
        <div id=\"none\"></div>\
        </body></html>";
    // 全边等值 → 1 值。
    assert_eq!(
        computed_style_property(html, "#one", "border-style"),
        "dotted",
        "四边全等 → 1 值最短形"
    );
    // top==bottom 且 right==left → 2 值形「top right」。
    assert_eq!(
        computed_style_property(html, "#two", "border-style"),
        "dotted solid",
        "2 值最短形"
    );
    // 左≠右 → 3 值形不可再缩（l≠r 触发 4 值通道前 3 值形按 top right bottom）。
    assert_eq!(
        computed_style_property(html, "#three", "border-style"),
        "dotted solid dashed",
        "3 值形"
    );
    // 四边互异 → 4 值形（top right bottom left 序）。
    assert_eq!(
        computed_style_property(html, "#four", "border-style"),
        "dotted dashed solid double",
        "4 值形"
    );
    // 未设边框 → 初始 none（此前恒 ''）。
    assert_eq!(
        computed_style_property(html, "#none", "border-style"),
        "none",
        "缺省初始值 none 非空串"
    );
}

#[test]
fn test_k166_border_style_gcs_camel_channel() {
    // 页同构读法：nested-query-containers 断言 `cs.borderStyle`（camelCase
    // gCS 属性访问）——shim camel→kebab 映射 + border shorthand 展开
    // （border: solid → 四边 style）→ 聚合读出全链钉。
    use std::sync::{Arc, Mutex};
    use zero_script_sandbox::{Sandbox, V8Sandbox};
    let config = zero_script_sandbox::SandboxConfig {
        persistent_context: true,
        ..Default::default()
    };
    let mut sandbox = V8Sandbox::with_config(config).unwrap();
    sandbox.execute(generate_js_dom_shim()).unwrap();
    let mutations: Arc<Mutex<Vec<DomMutation>>> = Arc::new(Mutex::new(vec![]));
    let dom_html: Arc<Mutex<String>> = Arc::new(Mutex::new(
        "<html><body>\
         <div id=\"d\" style=\"border: solid; border-width: 1px\"></div>\
         </body></html>"
            .to_string(),
    ));
    let page_url: Arc<Mutex<String>> = Arc::new(Mutex::new("about:blank".to_string()));
    let canvas_registry: std::sync::Arc<std::sync::Mutex<crate::js_dom_bridge::CanvasRegistry>> =
        std::sync::Arc::new(std::sync::Mutex::new(crate::js_dom_bridge::CanvasRegistry::new()));
    register_dom_callbacks(&mut sandbox, &mutations, &dom_html, &page_url, &canvas_registry, None);
    sandbox.execute("globalThis.__bs = getComputedStyle(document.querySelector('#d')).borderStyle;").unwrap();
    assert_eq!(
        sandbox.execute("globalThis.__bs").unwrap().value,
        "solid",
        "border 简写展开 → gCS borderStyle 聚合读出 solid（camelCase 通道）"
    );
}

#[test]
fn test_k166_border_width_aggregate_and_used_rounding() {
    // k166：gCS border-width 四边聚合（此前缺臂恒 ''——border-width-rounding 页
    // 11F）＋正宽 used 取整（floor 整数 px、(0,1) 钳 1px、0px 保持 0px——页全表
    // Chromium oracle：0.1px→"1px"/1.5px→"1px"/2.999px→"2px"）。outline-width
    // 同取整但不套 none→0px 门（R2754：medium 3px 保持）。
    let html = "<html><head><style>\
        #a { border: solid 0.1px blue }\
        #b { border: solid 1.5px blue }\
        #c { border: solid 2.999px blue }\
        #d { border: solid 0px blue }\
        #e { border: solid 3px blue; border-right-width: 1px; border-left-width: 1px }\
        #f { outline: solid 1.5px purple }\
        #g { outline: solid 2.999px purple }\
        </style></head><body>\
        <div id=\"a\"></div><div id=\"b\"></div><div id=\"c\"></div>\
        <div id=\"d\"></div><div id=\"e\"></div><div id=\"f\"></div><div id=\"g\"></div>\
        </body></html>";
    assert_eq!(computed_style_property(html, "#a", "border-width"), "1px", "0.1px→floor 钳 1px");
    assert_eq!(computed_style_property(html, "#b", "border-width"), "1px", "1.5px→floor 1px");
    assert_eq!(computed_style_property(html, "#c", "border-width"), "2px", "2.999px→floor 2px");
    assert_eq!(computed_style_property(html, "#d", "border-width"), "0px", "0px 保持 0px");
    // 四边不等 → 最短形「top right」（top==bottom=3px，right==left=1px）。
    assert_eq!(
        computed_style_property(html, "#e", "border-width"),
        "3px 1px",
        "2 值最短形（floor 后聚合去重）"
    );
    // outline-width：取整同 border 但无 style:none 门——R2754 medium 3px 保持。
    assert_eq!(computed_style_property(html, "#f", "outline-width"), "1px", "outline 1.5px→floor 1px");
    assert_eq!(computed_style_property(html, "#g", "outline-width"), "2px", "outline 2.999px→floor 2px");
    // 默认（medium=3px）floor 恒等不受扰。
    assert_eq!(computed_style_property(html, "#a", "outline-width"), "3px", "outline medium 3px 保持");
}
