// wptfyi-css 刀 k310 常驻钉测（2026-12-06）：@supports conditionText 原文形——
// ① css-parser：general-enclosed 函数产生式独立变体 GeneralFunction（序列化
//    直连原文）＋嵌套括号层级保留 Parens（剥层 canon 丢层级）；
// ② shim：`_makeSupportsRule` body 开口顶层花括号扫描（prelude 含 `{}`/
//    `{x}` general-enclosed 时 naive indexOf('{') 在 `({` 误切→不物化）。
// driving: WPT css/css-conditional/js/supports-conditionText.html（表驱动
// `conditionText === 原文逐字`，改前 7F 中 6 案由 k310 收；残案
// `(color : red) or …` decl 空格原文形由 k311 RawProperty 收——f8 钉）。
// <https://drafts.csswg.org/css-conditional-3/#the-cssconditionrule-interface>
//（harness 形同 part243 k309：V8Sandbox + register_dom_callbacks＋扫描臂
//  `_zwStyleScanVisit` 显式触发 wire 读面。）

/// 桥测读回辅具（文件级自由函数——闭包持 `&mut sandbox` 跨 execute 触发 E0499）。
fn k310_read(sandbox: &mut zero_script_sandbox::V8Sandbox, id: &str) -> String {
    sandbox
        .execute(&format!("globalThis.__k310{}", id))
        .unwrap()
        .value
}

#[test]
fn test_k310_sct_form_condition_pins() {
    use std::sync::{Arc, Mutex};
    use zero_script_sandbox::{Sandbox, V8Sandbox};
    let config = zero_script_sandbox::SandboxConfig {
        persistent_context: true,
        ..Default::default()
    };
    let mut sandbox = V8Sandbox::with_config(config).unwrap();
    sandbox.execute(generate_js_dom_shim()).unwrap();
    let mutations: Arc<Mutex<Vec<DomMutation>>> = Arc::new(Mutex::new(vec![]));
    // 六靶形＋一绿形伴生＋k311 decl 空格原文形（sct 页表驱动原文逐字；样式
    // 文本=页形 `@supports <text> {}`）。
    let dom_html: Arc<Mutex<String>> = Arc::new(Mutex::new(
        "<html><head>\
         <style id='f1'>@supports func() { }</style>\
         <style id='f2'>@supports func(x) { }</style>\
         <style id='f3'>@supports ({}) { }</style>\
         <style id='f4'>@supports ({x}) { }</style>\
         <style id='f5'>@supports (()) { }</style>\
         <style id='f6'>@supports ((x)) { }</style>\
         <style id='f7'>@supports (func()) { }</style>\
         <style id='f8'>@supports (color : red) or ( color:blue ) { }</style>\
         </head><body><div id='a'></div></body></html>"
            .to_string(),
    ));
    let page_url: Arc<Mutex<String>> =
        Arc::new(Mutex::new("https://wpt.test/k310/page.html".to_string()));
    let canvas_registry: Arc<Mutex<crate::js_dom_bridge::CanvasRegistry>> =
        Arc::new(Mutex::new(crate::js_dom_bridge::CanvasRegistry::new()));
    register_dom_callbacks(&mut sandbox, &mutations, &dom_html, &page_url, &canvas_registry, None);

    // 扫描臂显式触发（wire 读面落表）。
    sandbox
        .execute(
            "globalThis.__k310scan = (function () {\n\
             var sels = String(__zw_query_all('style')).split('|').filter(Boolean);\n\
             for (var i = 0; i < sels.length; i++) {\n\
               try { globalThis._zwStyleScanVisit(sels[i]); } catch (e) { return 'ERR:' + e; }\n\
             }\n\
             return 'OK:' + sels.length;\n\
             })();",
        )
        .unwrap();
    let scan = k310_read(&mut sandbox, "scan");
    assert_eq!(scan, "OK:8", "扫描臂触发（8 个 style 元素）got {scan}");

    // ① 物化面：六靶形全物化 type 12＋conditionText 原文逐字（页判据形）。
    sandbox
        .execute(
            "globalThis.__k310r = (function () {\n\
             var out = {};\n\
             var ids = ['f1', 'f2', 'f3', 'f4', 'f5', 'f6', 'f7', 'f8'];\n\
             for (var i = 0; i < ids.length; i++) {\n\
               var sh = document.querySelector('#' + ids[i]).sheet;\n\
               var g = sh.cssRules[0];\n\
               out[ids[i]] = { t: g ? g.type : 0, c: g ? (g.conditionText || '') : '<none>' };\n\
             }\n\
             return out;\n\
             })();",
        )
        .unwrap();
    let expected = [
        ("f1", "func()"),
        ("f2", "func(x)"),
        ("f3", "({})"),
        ("f4", "({x})"),
        ("f5", "(())"),
        ("f6", "((x))"),
        // 伴生绿形：括号包裹的函数形 general-enclosed（外括号保留）。
        ("f7", "(func())"),
        // k311：decl 空格原文形逐字（sct 页残案——RawProperty 序列化直连）。
        ("f8", "(color : red) or ( color:blue )"),
    ];
    for (id, text) in expected {
        assert_eq!(
            k310_read(&mut sandbox, &format!("r.{id}.t")),
            "12",
            "{id} type=SUPPORTS_RULE（k310 前花括号 prelude 形不物化）"
        );
        assert_eq!(
            k310_read(&mut sandbox, &format!("r.{id}.c")),
            text,
            "{id} conditionText 原文逐字（sct 页判据形）"
        );
    }

    // ② 求值语义面：Parens 透传（嵌套 Property 真）＋GeneralFunction 恒 false
    //（与括号形 GeneralEnclosed 同语义——css-conditional §7）。
    sandbox
        .execute(
            "globalThis.__k310e = {\n\
             nested: CSS.supports('((color: green))'),\n\
             bareFn: CSS.supports('func()'),\n\
             parenFn: CSS.supports('(func())'),\n\
             bareIdent: CSS.supports('(x)'),\n\
             flat: CSS.supports('(color: green)'),\n\
             rawSpace: CSS.supports('(color : red)'),\n\
             orForm: CSS.supports('(color : red) or ( color:blue )')\n\
             };",
        )
        .unwrap();
    assert_eq!(
        k310_read(&mut sandbox, "e.nested"),
        "true",
        "嵌套括号 `((color: green))` 求值透传真（css-supports-003 语义零漂）"
    );
    assert_eq!(
        k310_read(&mut sandbox, "e.bareFn"),
        "false",
        "裸函数形 general-enclosed 恒 false"
    );
    assert_eq!(
        k310_read(&mut sandbox, "e.parenFn"),
        "false",
        "括号形 general-enclosed 恒 false"
    );
    assert_eq!(k310_read(&mut sandbox, "e.bareIdent"), "false", "(x) 恒 false");
    assert_eq!(
        k310_read(&mut sandbox, "e.flat"),
        "true",
        "规范 decl 真值伴生（恒等基线）"
    );
    assert_eq!(
        k310_read(&mut sandbox, "e.rawSpace"),
        "true",
        "k311 RawProperty 求值冒号切分 trim 后同 Property 语义"
    );
    assert_eq!(
        k310_read(&mut sandbox, "e.orForm"),
        "true",
        "k311 空格原文形 or 组合求值真（sct 页残案语义面）"
    );
}
