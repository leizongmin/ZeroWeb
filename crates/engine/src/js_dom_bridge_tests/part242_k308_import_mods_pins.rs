// wptfyi-css 刀 k308 常驻钉测（2026-12-06）：url-request-modifiers @import/@font-face
// CSSOM 通道——
// ① 带请求修饰符 @import 提取＋CSSOM 条目：`url("…" cross-origin(…))` 引号形在
//    `_zwStylesheetImports` 引号分支零命中（闭引号后非 `)`）→ 条目不产出 →
//    import-parsing 7F『should have one rule expected 1 but got 0』；specs 词法核
//    （known 三键同名重键拒＋参量文法核＋unknown (名,形态) 二元重键拒）照
//    css-parser `parse_url_request_modifiers_at` 语义移植；
// ② CSSOM 条目解耦取回：CSSImportRule 存在不依赖子表取回完成（cssom-1 @import
//    规则生命周期语义）——runner 无 /test.css 路由取回恒败，此前绑定落表文本
//    非空＝无条目；钉测 harness 取回链同样不可达，正好钉住解耦语义；
// ③ canonical 序列化：known 按槽位（cross-origin < integrity < referrer-policy，
//    与 `canonical_url_modifier_list` 字母序一致）＋unknown 丢弃；
// ④ @font-face src CSSOM 读面：`rule.style.getPropertyValue("src")`（此前 face
//    无 getPropertyValue → font-face-parsing 8F『is not a function』）；invalid
//    decl（重键）引擎弃行 → wire 无 src → 空串。
// <https://drafts.csswg.org/css-values-5/#request-url-modifiers>
//（harness 形同 part08 R2965 / part241 k307：V8Sandbox + register_dom_callbacks；
//  CSSOM 读面先例 part108 s408 `style.sheet.cssRules`。扫描臂显式触发
//  `_zwStyleScanVisit`——harness 无页面加载生命周期，specs 表落表靠扫描臂。）

/// 桥测读回辅具（文件级自由函数——闭包持 `&mut sandbox` 跨 execute 触发 E0499）。
fn k308_read(sandbox: &mut zero_script_sandbox::V8Sandbox, id: &str) -> String {
    sandbox
        .execute(&format!("globalThis.__k308{}", id))
        .unwrap()
        .value
}

#[test]
fn test_k308_import_mods_cssom_and_fontface_src() {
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
         <style id='i1'>@import url(\"http://127.0.0.1:9/t.css\" cross-origin(anonymous) referrer-policy(no-referrer));</style>\
         <style id='i2'>@import url(\"http://127.0.0.1:9/d.css\" cross-origin(anonymous) cross-origin(anonymous));</style>\
         <style id='i3'>@import url(http://127.0.0.1:9/u.css cross-origin(anonymous));</style>\
         <style id='i4'>@import url(\"http://127.0.0.1:9/a.css\" referrer-policy(no-referrer) integrity(\"sha384-f\") cross-origin(use-credentials));</style>\
         <style id='i5'>@import \"plain.css\";</style>\
         <style id='f1'>@font-face { font-family: \"T\"; src: url(\"f.ttf\" cross-origin(anonymous)); }</style>\
         <style id='f2'>@font-face { font-family: \"T2\"; src: url(\"g.ttf\" integrity(\"a\") integrity(\"b\")); }</style>\
         <style id='f3'>@font-face { font-family: \"T3\"; src: url(\"h.ttf\" foobar(baz)); }</style>\
         </head><body><div id='a'></div></body></html>"
            .to_string(),
    ));
    let page_url: Arc<Mutex<String>> =
        Arc::new(Mutex::new("https://wpt.test/k308/page.html".to_string()));
    let canvas_registry: Arc<Mutex<crate::js_dom_bridge::CanvasRegistry>> =
        Arc::new(Mutex::new(crate::js_dom_bridge::CanvasRegistry::new()));
    register_dom_callbacks(&mut sandbox, &mutations, &dom_html, &page_url, &canvas_registry, None);

    // 扫描臂显式触发（specs 表落表）＋逐 style 读 CSSOM 条目面。
    sandbox
        .execute(
            "globalThis.__k308scan = (function () {\n\
             var sels = String(__zw_query_all('style')).split('|').filter(Boolean);\n\
             for (var i = 0; i < sels.length; i++) {\n\
               try { globalThis._zwStyleScanVisit(sels[i]); } catch (e) { return 'ERR:' + e; }\n\
             }\n\
             return 'OK:' + sels.length;\n\
             })();",
        )
        .unwrap();
    let scan = k308_read(&mut sandbox, "scan");
    assert_eq!(
        scan, "OK:8",
        "扫描臂触发（8 个 style 元素）got {scan}"
    );

    sandbox
        .execute(
            "globalThis.__k308r = (function () {\n\
             function rd(sel) {\n\
               var el = document.querySelector(sel);\n\
               if (!el) return { err: 'no-el' };\n\
               var sh = el.sheet;\n\
               if (!sh) return { err: 'no-sheet' };\n\
               var n = sh.cssRules.length;\n\
               return { n: n, type: n ? sh.cssRules[0].type : null,\n\
                        text: n ? sh.cssRules[0].cssText : '' };\n\
             }\n\
             return { i1: rd('#i1'), i2: rd('#i2'), i3: rd('#i3'), i4: rd('#i4'), i5: rd('#i5') };\n\
             })();",
        )
        .unwrap();

    // ① i1：valid 双修饰符——条目产出＋canonical 序（referrer-policy 输入在前）。
    let i1 = k308_read(&mut sandbox, "r.i1.err");
    assert_eq!(i1, "undefined", "i1 sheet/规则读取面 got {i1}");
    let i1n = k308_read(&mut sandbox, "r.i1.n");
    assert_eq!(i1n, "1", "i1 应有一条 @import 规则（刀前 0）got {i1n}");
    let i1t = k308_read(&mut sandbox, "r.i1.type");
    assert_eq!(i1t, "3", "i1 type=IMPORT_RULE got {i1t}");
    let i1c = k308_read(&mut sandbox, "r.i1.text");
    assert!(
        i1c.contains("cross-origin(anonymous) referrer-policy(no-referrer)"),
        "i1 cssText canonical 序 got {i1c}"
    );

    // ② i2：duplicate cross-origin → 整条弃（cssRules 0）。
    let i2n = k308_read(&mut sandbox, "r.i2.n");
    assert_eq!(i2n, "0", "i2 duplicate 拒收 got {i2n}");

    // ③ i3：unquoted url 带修饰符 → 弃（修饰符只许引号载体）。
    let i3n = k308_read(&mut sandbox, "r.i3.n");
    assert_eq!(i3n, "0", "i3 unquoted+mods 拒收 got {i3n}");

    // ④ i4：all-three canonical 重排（输入 referrer-policy/integrity/cross-origin
    // → 槽位序 cross-origin < integrity < referrer-policy）。
    let i4c = k308_read(&mut sandbox, "r.i4.text");
    assert!(
        i4c.contains(
            "cross-origin(use-credentials) integrity(\"sha384-f\") referrer-policy(no-referrer)"
        ),
        "i4 all-three canonical 序 got {i4c}"
    );

    // ⑤ i5：无修饰符 string 形零漂——cssText 恒 `@import url("…");`（原形）。
    let i5c = k308_read(&mut sandbox, "r.i5.text");
    assert_eq!(
        i5c, "@import url(\"https://wpt.test/k308/plain.css\");",
        "i5 无修饰符形 cssText 零漂 got {i5c}"
    );

    // ⑥ @font-face src 读面：valid 形（unknown 修饰符 foobar(baz) 不拒——
    // font-face 页 expect true）非空；duplicate integrity 形 wire 无 src 空串。
    sandbox
        .execute(
            "globalThis.__k308f = (function () {\n\
             function src(sel) {\n\
               var el = document.querySelector(sel);\n\
               var sh = el && el.sheet;\n\
               if (!sh) return { err: 'no-sheet' };\n\
               if (!sh.cssRules.length) return { err: 'no-rule' };\n\
               var st = sh.cssRules[0].style;\n\
               if (!st || typeof st.getPropertyValue !== 'function') return { err: 'no-gpv' };\n\
               return { src: st.getPropertyValue('src'), w: st.getPropertyValue('font-weight') };\n\
             }\n\
             return { f1: src('#f1'), f2: src('#f2'), f3: src('#f3') };\n\
             })();",
        )
        .unwrap();
    let f1s = k308_read(&mut sandbox, "f.f1.src");
    assert!(
        f1s.contains("url(\"f.ttf\")") && !f1s.contains("cross-origin"),
        "f1 src 回填（wire canonical 剥修饰符）got {f1s}"
    );
    let f2s = k308_read(&mut sandbox, "f.f2.src");
    assert_eq!(f2s, "", "f2 duplicate integrity decl 弃行 → src 空 got {f2s}");
    let f3s = k308_read(&mut sandbox, "f.f3.src");
    assert!(
        f3s.contains("url(\"h.ttf\")"),
        "f3 unknown 修饰符保留（font-face 页 expect valid）got {f3s}"
    );
    // 零漂对照：无 weight 描述符 → getPropertyValue('font-weight') ''。
    let f1w = k308_read(&mut sandbox, "f.f1.w");
    assert_eq!(f1w, "", "f1 无 weight 描述符空串 got {f1w}");
}
