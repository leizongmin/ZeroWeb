// wptfyi-css 刀 k309 常驻钉测（2026-12-06）：条件分组规则 CSSOM 面——
// ① wire 读面：`Rule::Supports` wire 条目（css_wire.rs 刀k309 臂）＋shim
//    `_makeSupportsRule` 物化——此前 @supports 随 generic At defer 恒不入
//    cssRules（conditional-CSSGroupingRule 页 17F `rules[1]` undefined 全簇
//    崩＋supports-conditionText 15F rules.length 0）；
// ② 接口链：CSSMediaRule/CSSSupportsRule extends CSSConditionRule extends
//    CSSGroupingRule extends CSSRule——页断言 `instanceof CSSGroupingRule`
//    此前全局缺位 ReferenceError；
// ③ deleteRule（cssom-1 §cssgroupingrule-deleterule）：@media（k152 未建模）
//    ＋@supports 双面；index 校验先行 IndexSizeError；
// ④ 写面公共工厂 `_zwGroupingWriteFace`（k152 insertRule 判据页 7 键已钉形
//    逐字恒等——index 先于 parse 校验、@import/@namespace 组内
//    HierarchyRequestError、无块形 SyntaxError、嵌套 at-word 递归物化）。
// <https://drafts.csswg.org/cssom-1/#the-cssgroupingrule-interface>
//（harness 形同 part242 k308：V8Sandbox + register_dom_callbacks＋扫描臂
//  `_zwStyleScanVisit` 显式触发 wire 读面。）

/// 桥测读回辅具（文件级自由函数——闭包持 `&mut sandbox` 跨 execute 触发 E0499）。
fn k309_read(sandbox: &mut zero_script_sandbox::V8Sandbox, id: &str) -> String {
    sandbox
        .execute(&format!("globalThis.__k309{}", id))
        .unwrap()
        .value
}

#[test]
fn test_k309_grouping_rule_cssom_faces() {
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
        "<html><head>\
         <style id='m1'>@media screen { div { color: red; } }</style>\
         <style id='s1'>@supports (color: red) { p { color: blue; } }</style>\
         <style id='s2'>@supports (display: grid) { }</style>\
         </head><body><div id='a'></div></body></html>"
            .to_string(),
    ));
    let page_url: Arc<Mutex<String>> =
        Arc::new(Mutex::new("https://wpt.test/k309/page.html".to_string()));
    let canvas_registry: Arc<Mutex<crate::js_dom_bridge::CanvasRegistry>> =
        Arc::new(Mutex::new(crate::js_dom_bridge::CanvasRegistry::new()));
    register_dom_callbacks(&mut sandbox, &mutations, &dom_html, &page_url, &canvas_registry, None);

    // 扫描臂显式触发（wire 读面落表）。
    sandbox
        .execute(
            "globalThis.__k309scan = (function () {\n\
             var sels = String(__zw_query_all('style')).split('|').filter(Boolean);\n\
             for (var i = 0; i < sels.length; i++) {\n\
               try { globalThis._zwStyleScanVisit(sels[i]); } catch (e) { return 'ERR:' + e; }\n\
             }\n\
             return 'OK:' + sels.length;\n\
             })();",
        )
        .unwrap();
    let scan = k309_read(&mut sandbox, "scan");
    assert_eq!(scan, "OK:3", "扫描臂触发（3 个 style 元素）got {scan}");

    // ① wire 读面物化面：@media（type 4）＋@supports（type 12）全组接口链。
    sandbox
        .execute(
            "globalThis.__k309r = (function () {\n\
             function rd(sel) {\n\
               var el = document.querySelector(sel);\n\
               if (!el) return { err: 'no-el' };\n\
               var sh = el.sheet;\n\
               if (!sh) return { err: 'no-sheet' };\n\
               var n = sh.cssRules.length;\n\
               if (!n) return { n: 0 };\n\
               var g = sh.cssRules[0];\n\
               return { n: n, type: g.type, grp: (typeof CSSGroupingRule === 'function') && (g instanceof CSSGroupingRule),\n\
                        cond: g.conditionText || '', cn: g.cssRules ? g.cssRules.length : -1,\n\
                        ct: (g.cssRules && g.cssRules.length) ? g.cssRules[0].type : null };\n\
             }\n\
             return { m1: rd('#m1'), s1: rd('#s1'), s2: rd('#s2') };\n\
             })();",
        )
        .unwrap();

    // @media：type 4＋instanceof CSSGroupingRule＋子规则物化（type 1）。
    assert_eq!(k309_read(&mut sandbox, "r.m1.type"), "4", "m1 type=MEDIA_RULE");
    assert_eq!(
        k309_read(&mut sandbox, "r.m1.grp"),
        "true",
        "m1 instanceof CSSGroupingRule（k309 接口链）"
    );
    assert_eq!(k309_read(&mut sandbox, "r.m1.cn"), "1", "m1 子规则数");
    assert_eq!(k309_read(&mut sandbox, "r.m1.ct"), "1", "m1 子规则 type=STYLE_RULE");

    // @supports：type 12＋instanceof CSSGroupingRule＋conditionText canonical。
    let s1t = k309_read(&mut sandbox, "r.s1.type");
    assert_eq!(s1t, "12", "s1 type=SUPPORTS_RULE（刀前不物化 undefined）got {s1t}");
    assert_eq!(
        k309_read(&mut sandbox, "r.s1.grp"),
        "true",
        "s1 instanceof CSSGroupingRule"
    );
    assert_eq!(
        k309_read(&mut sandbox, "r.s1.cond"),
        "(color: red)",
        "s1 conditionText canonical"
    );
    assert_eq!(k309_read(&mut sandbox, "r.s1.cn"), "1", "s1 子规则物化");
    // 空体 @supports：cssRules 空组（k167 空体保留门语义延续）。
    assert_eq!(k309_read(&mut sandbox, "r.s2.n"), "1", "s2 空体规则在册");
    assert_eq!(k309_read(&mut sandbox, "r.s2.cn"), "0", "s2 空组");

    // ② 写面：@supports insertRule/deleteRule 全语义＋错误面。
    sandbox
        .execute(
            "globalThis.__k309w = (function () {\n\
             var el = document.querySelector('#s1');\n\
             var g = el.sheet.cssRules[0];\n\
             var out = {};\n\
             out.i1 = g.insertRule('i { color: green }', 0);\n\
             out.n1 = g.cssRules.length;\n\
             out.t1 = g.cssRules[0].type;\n\
             g.deleteRule(0);\n\
             out.n2 = g.cssRules.length;\n\
             out.i2 = g.insertRule('@media print { }', 0);\n\
             out.t2 = g.cssRules[0].type;\n\
             out.cn2 = g.cssRules[0].cssRules.length;\n\
             g.deleteRule(0);\n\
             out.err1 = (function () { try { g.insertRule('@import \"x.css\"', 0); return 'no-throw'; } catch (e) { return e.name || '?'; } })();\n\
             out.err2 = (function () { try { g.insertRule('p { color: red }', 5); return 'no-throw'; } catch (e) { return e.name || '?'; } })();\n\
             out.err3 = (function () { try { g.deleteRule(9); return 'no-throw'; } catch (e) { return e.name || '?'; } })();\n\
             out.err4 = (function () { try { g.insertRule('???', 0); return 'no-throw'; } catch (e) { return e.name || '?'; } })();\n\
             return out;\n\
             })();",
        )
        .unwrap();
    assert_eq!(k309_read(&mut sandbox, "w.i1"), "0", "insertRule 头插返 0");
    assert_eq!(k309_read(&mut sandbox, "w.n1"), "2", "insertRule 后 length 2");
    assert_eq!(k309_read(&mut sandbox, "w.t1"), "1", "插入 style rule type 1");
    assert_eq!(k309_read(&mut sandbox, "w.n2"), "1", "deleteRule 后 length 1");
    assert_eq!(k309_read(&mut sandbox, "w.i2"), "0", "嵌套 @media 头插返 0");
    assert_eq!(k309_read(&mut sandbox, "w.t2"), "4", "嵌套 @media type 4");
    assert_eq!(k309_read(&mut sandbox, "w.cn2"), "0", "嵌套 @media 空组");
    assert_eq!(
        k309_read(&mut sandbox, "w.err1"),
        "HierarchyRequestError",
        "@import 组内恒 HierarchyRequestError"
    );
    assert_eq!(
        k309_read(&mut sandbox, "w.err2"),
        "IndexSizeError",
        "bad index 恒 IndexSizeError"
    );
    assert_eq!(
        k309_read(&mut sandbox, "w.err3"),
        "IndexSizeError",
        "deleteRule 越界恒 IndexSizeError"
    );
    assert_eq!(
        k309_read(&mut sandbox, "w.err4"),
        "SyntaxError",
        "无块形恒 SyntaxError（k152 判据形）"
    );

    // ③ @media deleteRule（k152 未建模面）＋判据零漂（conditionText echo）。
    sandbox
        .execute(
            "globalThis.__k309m = (function () {\n\
             var el = document.querySelector('#m1');\n\
             var g = el.sheet.cssRules[0];\n\
             var out = {};\n\
             out.cond = g.conditionText;\n\
             out.media = g.media.mediaText;\n\
             out.dn = (typeof g.deleteRule === 'function') ? 1 : 0;\n\
             g.deleteRule(0);\n\
             out.n0 = g.cssRules.length;\n\
             out.err1 = (function () { try { g.deleteRule(0); return 'no-throw'; } catch (e) { return e.name || '?'; } })();\n\
             out.i1 = g.insertRule('q { color: red }', 0);\n\
             out.txt = g.cssText;\n\
             return out;\n\
             })();",
        )
        .unwrap();
    assert_eq!(k309_read(&mut sandbox, "m.cond"), "screen", "m1 conditionText echo");
    assert_eq!(k309_read(&mut sandbox, "m.media"), "screen", "m1 mediaText echo");
    assert_eq!(k309_read(&mut sandbox, "m.dn"), "1", "m1 deleteRule 在（刀前缺）");
    assert_eq!(k309_read(&mut sandbox, "m.n0"), "0", "deleteRule 后空组");
    assert_eq!(
        k309_read(&mut sandbox, "m.err1"),
        "IndexSizeError",
        "空组 deleteRule 恒 IndexSizeError"
    );
    assert_eq!(k309_read(&mut sandbox, "m.i1"), "0", "m1 insertRule 返 0");
    assert_eq!(
        k309_read(&mut sandbox, "m.txt"),
        "@media screen { q { color: red; } }",
        "m1 cssText 重建形"
    );
}
