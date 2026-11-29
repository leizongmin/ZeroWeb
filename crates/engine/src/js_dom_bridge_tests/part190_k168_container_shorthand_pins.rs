// wptfyi-css k168 刀 常驻钉测（2026-11-29）：container 简写 CSSOM 写面
// 文法校验＋canonical 序列化（css-contain-3 §container-shorthand）。此前
// 写面整值原文回显：合法形缺 canonical（`none / normal` 未剥默认、`FOO/size`
// 未加 `/` 空白）、27 非法形未拒——container-parsing.html 32F。钉面：
// element.style 写读同通道（页同构）；非法形赋值忽略保留原值（T47 DF-3
// 同语义）；CSS-wide keyword echo 小写。
// https://drafts.csswg.org/css-contain-3/#container-shorthand

#[test]
fn test_k168_container_shorthand_canonical_set() {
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
        "<html><body><div id=\"t\"></div></body></html>".to_string(),
    ));
    let page_url: Arc<Mutex<String>> = Arc::new(Mutex::new("about:blank".to_string()));
    let canvas_registry: std::sync::Arc<std::sync::Mutex<crate::js_dom_bridge::CanvasRegistry>> =
        std::sync::Arc::new(std::sync::Mutex::new(crate::js_dom_bridge::CanvasRegistry::new()));
    register_dom_callbacks(&mut sandbox, &mutations, &dom_html, &page_url, &canvas_registry, None);
    // 页同构写读：el.style['container'] = c → 读回（未设恒 '' → '<unset>'）。
    sandbox
        .execute(
            "globalThis.__cs = function (c) {\
               var el = document.querySelector('#t');\
               el.style['container'] = c;\
               return el.style['container'] || '<unset>'; }",
        )
        .unwrap();
    // canonical 形：剥 ` / normal`＋`/` 空白规范化＋keyword 小写＋ident 保形。
    for (input, expect) in [
        ("none", "none"),
        ("none / normal", "none"),
        ("inline-size", "inline-size"),
        ("none / inline-size", "none / inline-size"),
        ("size", "size"),
        ("block-size / size", "block-size / size"),
        ("foo", "foo"),
        ("foo / normal", "foo"),
        ("foo bar / size", "foo bar / size"),
        ("foo bar / normal", "foo bar"),
        ("FOO / size", "FOO / size"),
        ("FOO/size", "FOO / size"),
        ("  FOO  /size", "FOO / size"),
        ("normal / size", "normal / size"),
        ("auto / size", "auto / size"),
        ("foo / SIZE", "foo / size"),
    ] {
        let js_input = input.replace('\\', "\\\\");
        sandbox
            .execute(&format!("globalThis.__got = __cs('{js_input}')"))
            .unwrap();
        assert_eq!(
            sandbox.execute("globalThis.__got").unwrap().value,
            expect,
            "canonical: {input}"
        );
    }
    // CSS-wide keyword echo 小写（与写面通用 token 臂现行行为一致）。
    for (input, expect) in [("initial", "initial"), ("INHERIT", "inherit")] {
        sandbox
            .execute(&format!("globalThis.__got = __cs('{input}')"))
            .unwrap();
        assert_eq!(
            sandbox.execute("globalThis.__got").unwrap().value,
            expect,
            "css-wide: {input}"
        );
    }
}

#[test]
fn test_k168_container_shorthand_invalid_reject() {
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
        "<html><body><div id=\"t\"></div></body></html>".to_string(),
    ));
    let page_url: Arc<Mutex<String>> = Arc::new(Mutex::new("about:blank".to_string()));
    let canvas_registry: std::sync::Arc<std::sync::Mutex<crate::js_dom_bridge::CanvasRegistry>> =
        std::sync::Arc::new(std::sync::Mutex::new(crate::js_dom_bridge::CanvasRegistry::new()));
    register_dom_callbacks(&mut sandbox, &mutations, &dom_html, &page_url, &canvas_registry, None);
    // 先设合法基线 `foo / size`，逐非法形赋值——T47 DF-3 同语义：赋值忽略
    // 保留原值（页判据 expected ''＝未设通道；此处双证：已设通道保留基线）。
    sandbox
        .execute(
            "globalThis.__t = document.querySelector('#t');\
             __t.style['container'] = 'foo / size';\
             globalThis.__try = function (c) { __t.style['container'] = c;\
               return __t.style['container']; }",
        )
        .unwrap();
    assert_eq!(
        sandbox.execute("__t.style['container']").unwrap().value,
        "foo / size",
        "基线设立"
    );
    for bad in [
        "none none",
        "none inline-size",
        "none / inline-size none",
        "none / inline-size normal",
        "none / inline-size inline-size",
        "none / inline-size block-size unknown",
        "none / inline-size block-size",
        "none / size block-size",
        "none, none",
        "none, normal",
        "none / none",
        "none / auto",
        "none / foo",
        "none / foo, bar",
        "#fff",
        "1px",
        "default",
        "10px / inline-size",
        "#fefefe / inline-size",
        "calc(3px) / inline-size",
        "size 1 / name",
        "none / block-size",
        "name / block-size",
        " NAME  / block-size",
        "NAME/block-size",
        "block-size / block-size",
        "none / size style",
    ] {
        let js_bad = bad.replace('\\', "\\\\");
        sandbox
            .execute(&format!("globalThis.__got = __try('{js_bad}')"))
            .unwrap();
        assert_eq!(
            sandbox.execute("globalThis.__got").unwrap().value,
            "foo / size",
            "invalid 拒保基线: {bad:?}"
        );
    }
    // 未设通道双证：新元素非法赋值恒未设（页判据 expected ''）。
    sandbox
        .execute(
            "globalThis.__u = document.createElement('div');\
             __u.style['container'] = 'none none';\
             globalThis.__ug = __u.style['container'] || '<unset>'",
        )
        .unwrap();
    assert_eq!(
        sandbox.execute("globalThis.__ug").unwrap().value,
        "<unset>",
        "未设通道非法赋值恒 ''（页判据）"
    );
    // 清除通道页同构复现钉（parsing-testcommon helper 序列）：设值→''清除→
    // 非法赋值→getPropertyValue 恒 ''。此前 host 对 '' 返拒砍掉 setProp 空串
    // remove 语义——清除步失效，上一测值泄漏进下一测（solo got=残留 'auto /
    // size' 直证）。
    sandbox
        .execute(
            "globalThis.__c = document.querySelector('#t');\
             __c.style['container'] = 'auto / size';\
             __c.style['container'] = '';\
             __c.style['container'] = 'none none';\
             globalThis.__cg = __c.style.getPropertyValue('container');",
        )
        .unwrap();
    assert_eq!(
        sandbox.execute("globalThis.__cg").unwrap().value,
        "",
        "''清除后非法赋值→getPropertyValue 恒 ''（无残留泄漏）"
    );
}
