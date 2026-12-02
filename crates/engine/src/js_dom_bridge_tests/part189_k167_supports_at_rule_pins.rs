// wptfyi-css k167 刀 常驻钉测（2026-11-29）：@supports at-rule() 特征
//（css-conditional-5 §supports-at-rule）。此前 at-rule() 落 general-enclosed
//（恒 false）＋replaceSync `@supports X {}` 空体被丢弃恒 0 规则——
// at-supports-at-rule-serialization 页 cssRules[0] undefined 26F。钉面：
// constructable stylesheet replaceSync → CSSSupportsRule.conditionText
// canonical（at-rule() 空白规范化＋at-keyword escape 重编码＋and/or/not 组合）
// ＋CSS.supports at-rule() 求值（已知名 true／未实现名 false）。
// https://drafts.csswg.org/css-conditional-5/#supports-at-rule

#[test]
fn test_k167_replace_sync_supports_condition_text_canon() {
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
        "<html><body></body></html>".to_string(),
    ));
    let page_url: Arc<Mutex<String>> = Arc::new(Mutex::new("about:blank".to_string()));
    let canvas_registry: std::sync::Arc<std::sync::Mutex<crate::js_dom_bridge::CanvasRegistry>> =
        std::sync::Arc::new(std::sync::Mutex::new(crate::js_dom_bridge::CanvasRegistry::new()));
    register_dom_callbacks(&mut sandbox, &mutations, &dom_html, &page_url, &canvas_registry, None);
    // 页同构：replaceSync 空体 @supports 规则保留（此前空体丢弃 cssRules 空）。
    sandbox
        .execute(
            "globalThis.__rs = function (c) {\
               var s = new CSSStyleSheet(); s.replaceSync('@supports ' + c + ' {}');\
               return s.cssRules.length ? s.cssRules[0].conditionText : '<absent>'; }",
        )
        .unwrap();
    // 基本形：identity＋空白规范化。
    for (cond, expect) in [
        ("at-rule(@supports)", "at-rule(@supports)"),
        ("at-rule( @supports)", "at-rule(@supports)"),
        ("at-rule(@media)", "at-rule(@media)"),
        ("at-rule(@counter-style)", "at-rule(@counter-style)"),
        ("at-rule(@doesnotexist)", "at-rule(@doesnotexist)"),
        // 转义形：decode → canonical 重编码（`--123` 无需转义直写）。
        ("at-rule(@a\\ b)", "at-rule(@a\\ b)"),
        ("at-rule(@\\31 23)", "at-rule(@\\31 23)"),
        ("at-rule(@--\\31 23)", "at-rule(@--123)"),
        // and/or/not 组合。
        ("at-rule(@supports) and (color: red)", "at-rule(@supports) and (color: red)"),
        ("(color: red) and at-rule(@supports)", "(color: red) and at-rule(@supports)"),
        ("at-rule(@supports) or (doesnotexist: red)", "at-rule(@supports) or (doesnotexist: red)"),
        ("not at-rule(@supports)", "not at-rule(@supports)"),
        ("(doesnotexist: red) or at-rule(@doesnotexist)", "(doesnotexist: red) or at-rule(@doesnotexist)"),
    ] {
        // JS 单引号字面嵌入：反斜杠须 JS 级双写（JS lexer 否则吃 `\ `→` `，
        // host 收到无转义形——页通道 replaceSync 无此层，此处仅测试嵌入面）。
        let js_cond = cond.replace('\\', "\\\\");
        sandbox
            .execute(&format!("globalThis.__got = __rs('{}')", js_cond))
            .unwrap();
        assert_eq!(
            sandbox.execute("globalThis.__got").unwrap().value,
            expect,
            "conditionText canonical: {cond}"
        );
    }
}

#[test]
fn test_k167_css_supports_at_rule_eval() {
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
        "<html><body></body></html>".to_string(),
    ));
    let page_url: Arc<Mutex<String>> = Arc::new(Mutex::new("about:blank".to_string()));
    let canvas_registry: std::sync::Arc<std::sync::Mutex<crate::js_dom_bridge::CanvasRegistry>> =
        std::sync::Arc::new(std::sync::Mutex::new(crate::js_dom_bridge::CanvasRegistry::new()));
    register_dom_callbacks(&mut sandbox, &mutations, &dom_html, &page_url, &canvas_registry, None);
    // 求值域（css-conditional-5 §supports-at-rule）：已知 at-rule 名 true；
    // 未实现名（@starting-style 引擎未建模）与任意名 false；not 组合翻转。
    for (cond, expect) in [
        ("at-rule(@media)", "true"),
        ("at-rule(@supports)", "true"),
        ("at-rule(@keyframes)", "true"),
        // @charset 非合法 at-rule（css-conditional-5 §2.1.2 注）→ false——
        // 此前误在已知集合返 true 曾致 js/supports-at-rule.html P2F。
        ("at-rule(@charset)", "false"),
        ("at-rule(@doesnotexist)", "false"),
        ("at-rule(@starting-style)", "false"),
        ("not at-rule(@doesnotexist)", "true"),
        ("at-rule(@supports) and at-rule(@media)", "true"),
        ("at-rule(@supports) and at-rule(@doesnotexist)", "false"),
    ] {
        sandbox
            .execute(&format!(
                "globalThis.__ev = CSS.supports('{}') ? 'true' : 'false'",
                cond
            ))
            .unwrap();
        assert_eq!(
            sandbox.execute("globalThis.__ev").unwrap().value,
            expect,
            "CSS.supports('{cond}')"
        );
    }
}
