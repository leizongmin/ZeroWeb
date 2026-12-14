// 刀k383（wptfyi-dom，domparsing stylesheets 6F）：DOMParser 产物 thin doc
// styleSheets 装配全机常驻钉。缺陷面：_zwParsedDoc 产物无引擎级联管线
//（collect_stylesheets 只跑活动文档），`doc.styleSheets` undefined——WPT
// DOMParser-parseFromString-stylesheets 0P/6F 全页形。修复（part02+part06）：
// 原型 getter 委托 `_zwThinDocStyleSheets`——薄树 document 序 walk `<style>`，
// 复用 `_makeStyleSheet` plain owner 面（CSSStyleSheet 原型品牌链＋
// _zwSheetSameObj 身份缓存）＋`_ruleFromText` 本地解析 style 文本填 cssRules
//（replaceSync 同款 brace 深度切分），style-eligible 门同 R2808 主文档面。
// 钉断言面（语料同源＋门面补钉）：①length/instanceof/cssRules/selectorText
// ②多 style 元素序 ③无 style 空集 ④type 非空非 text/css 不入列（
// style-eligible，cssom style_type_html 同口径）⑤sheet 身份跨访问稳定
//（_zwSheetSameObj 缓存面）。WPT 上游 domparsing 腿为判读通道（本钉防跨刀回归）。
// https://drafts.csswg.org/cssom/#dom-document-stylesheets

/// 刀k383 钉共用沙箱装配（同 part201 k114_sandbox 形制）。
macro_rules! k383_sandbox {
    () => {{
        use std::sync::{Arc, Mutex};
        use zero_script_sandbox::{Sandbox, V8Sandbox};

        let mut sandbox = V8Sandbox::with_config(zero_script_sandbox::SandboxConfig {
            persistent_context: true,
            ..Default::default()
        })
        .unwrap();
        sandbox.execute(generate_js_dom_shim()).unwrap();
        let mutations = Arc::new(Mutex::new(Vec::<DomMutation>::new()));
        let dom_html = Arc::new(Mutex::new("<html><body></body></html>".to_string()));
        let page_url = Arc::new(Mutex::new("https://zero.test/k383".to_string()));
        let canvas_registry = Arc::new(Mutex::new(crate::js_dom_bridge::CanvasRegistry::new()));
        register_dom_callbacks(&mut sandbox, &mutations, &dom_html, &page_url, &canvas_registry, None);
        sandbox
    }};
}

/// ①语料六判据同源面：单 style length/instanceof/cssRules 计数；双 style 计数；
/// 完整 HTML 结构 selectorText；无 style 空集。
#[test]
fn thindoc_stylesheets_faces_k383() {
    let mut sandbox = k383_sandbox!();
    sandbox
        .execute(
            "var P = function (s) { return new DOMParser().parseFromString(s, 'text/html'); };
             var d1 = P('<style>div { color: green; }</style>');
             var d2 = P('<style>div { color: green; } p { color: red; }</style>');
             var d3 = P('<style>div { color: green; }</style><style>p { color: red; }</style>');
             var d4 = P(['<!DOCTYPE html><html><head><style>',
                          '.test { color: blue; }</style></head>',
                          '<body><div class=\"test\">Hello</div></body></html>'].join(''));
             var d5 = P('<div>No styles</div>');
             globalThis.__r383a = [
               d1.styleSheets.length === 1 ? '1' : '0:' + d1.styleSheets.length,
               d1.styleSheets[0] instanceof CSSStyleSheet ? '1' : '0:instanceof',
               d2.styleSheets[0].cssRules.length === 2 ? '1' : '0:' + d2.styleSheets[0].cssRules.length,
               d3.styleSheets.length === 2 ? '1' : '0:' + d3.styleSheets.length,
               d4.styleSheets.length === 1 ? '1' : '0:' + d4.styleSheets.length,
               d4.styleSheets[0].cssRules.length === 1 ? '1' : '0:' + (d4.styleSheets[0] ? d4.styleSheets[0].cssRules.length : 'no-sheet'),
               d4.styleSheets[0].cssRules[0].selectorText === '.test' ? '1' : '0:' + (d4.styleSheets[0].cssRules[0] ? d4.styleSheets[0].cssRules[0].selectorText : 'no-rule'),
               d5.styleSheets.length === 0 ? '1' : '0:' + d5.styleSheets.length,
             ].join('|');",
        )
        .unwrap();
    let out = sandbox.execute("globalThis.__r383a").unwrap().value;
    let parts: Vec<&str> = out.split('|').collect();
    assert_eq!(parts[0], "1", "单 style 产物 styleSheets.length===1: {}", parts[0]);
    assert_eq!(parts[1], "1", "styleSheets[0] instanceof CSSStyleSheet: {}", parts[1]);
    assert_eq!(parts[2], "1", "双规则 style cssRules.length===2: {}", parts[2]);
    assert_eq!(parts[3], "1", "双 style 元素 styleSheets.length===2: {}", parts[3]);
    assert_eq!(parts[4], "1", "完整 HTML 结构 styleSheets.length===1: {}", parts[4]);
    assert_eq!(parts[5], "1", "完整 HTML 结构 cssRules.length===1: {}", parts[5]);
    assert_eq!(parts[6], "1", "cssRules[0].selectorText==='.test': {}", parts[6]);
    assert_eq!(parts[7], "1", "无 style 产物 styleSheets 空集: {}", parts[7]);
}

/// ②style-eligible 门（R2808 主文档面同口径）：type 非空且非 ASCII `text/css`
/// → 不入列；type='text/css' 显式合法入列；sheet 身份跨访问稳定
///（_zwSheetSameObj 缓存，cssom style_type_html 同语义）。
#[test]
fn thindoc_stylesheets_eligibility_identity_k383() {
    let mut sandbox = k383_sandbox!();
    sandbox
        .execute(
            "var P = function (s) { return new DOMParser().parseFromString(s, 'text/html'); };
             var d1 = P('<style type=\"text/plain\">div { color: green; }</style>');
             var d2 = P('<style type=\"text/css\">div { color: green; }</style>');
             var d3 = P('<style>div { color: green; }</style>');
             globalThis.__r383b = [
               d1.styleSheets.length === 0 ? '1' : '0:' + d1.styleSheets.length,
               d2.styleSheets.length === 1 ? '1' : '0:' + d2.styleSheets.length,
               d3.styleSheets[0] === d3.styleSheets[0] ? '1' : '0:identity',
               d3.styleSheets[0].cssRules.length === 1 ? '1' : '0:' + d3.styleSheets[0].cssRules.length,
             ].join('|');",
        )
        .unwrap();
    let out = sandbox.execute("globalThis.__r383b").unwrap().value;
    let parts: Vec<&str> = out.split('|').collect();
    assert_eq!(parts[0], "1", "type='text/plain' 不入列: {}", parts[0]);
    assert_eq!(parts[1], "1", "type='text/css' 显式合法入列: {}", parts[1]);
    assert_eq!(parts[2], "1", "sheet 身份跨访问稳定: {}", parts[2]);
    assert_eq!(parts[3], "1", "显式 text/css 规则可读: {}", parts[3]);
}
