// 刀k421（wptfyi-html，2026-12-17）：writingSuggestions 反射常驻钉（红态＝属性
// 不存在，`in`/读值/继承全断）。语义三分歧（spellcheck 同族对照——WPT
// html/editing/editing-0/writing-suggestions/writingsuggestions.html 80 断言
// chrome 80/80 对账定谳，钉测取代表性子集）：
// ① getter 返**字符串** "true"/"false"（assert_equals 与 'true' 严格相等——
//    spellcheck 返 boolean）；缺省（全链无属性）→ "true"；
// ② invalid 即停：属性在即按状态映射（ASCII-CI "false"→"false"，""/"true"/
//    非法→"true"），不上溯（spellcheck garbage→inherit 续走）；
// ③ setter 原样反射：String(value) 直写 content 属性（'FaLsE' 存 'FaLsE'、
//    '' 存 ''——非 ToBoolean 归一），getter 再按状态映射。
// 继承走 DOMParser 只读文档（WPT 主断言形；part02 只读面恰好覆盖——纯读无 mutation）。
// https://html.spec.whatwg.org/multipage/interaction.html#dom-writingsuggestions

#[cfg(feature = "script-runtime")]
#[test]
fn k421_writingsuggestions_reflection_state_inherit_pins() {
    use std::sync::{Arc, Mutex};
    use zero_script_sandbox::{Sandbox, SandboxConfig, V8Sandbox};

    adopt_reset_for_new_page();
    let dom_html = Arc::new(Mutex::new(
        "<!doctype html><html><body></body></html>".to_string(),
    ));
    let mutations = Arc::new(Mutex::new(Vec::<DomMutation>::new()));
    let page_url = Arc::new(Mutex::new("https://example.test/k421".to_string()));
    let canvas_reg = Arc::new(Mutex::new(CanvasRegistry::default()));

    let mut sandbox = V8Sandbox::with_config(SandboxConfig {
        persistent_context: true,
        ..Default::default()
    })
    .unwrap();
    register_dom_callbacks(&mut sandbox, &mutations, &dom_html, &page_url, &canvas_reg, None);
    sandbox.execute(generate_js_dom_shim()).unwrap();

    let out = sandbox
        .execute(
            r#"
            (function() {
              var out = [];
              customElements.define('k421-el', class extends HTMLElement {});
              // ① `in` 可见性（div/input/custom element——WPT 首七断言形）
              out.push('in-div:' + ('writingSuggestions' in document.createElement('div')));
              out.push('in-input:' + ('writingSuggestions' in document.createElement('input')));
              out.push('in-ce:' + ('writingSuggestions' in document.createElement('k421-el')));
              // ② 缺省 → "true"（字符串非 boolean）
              out.push('def:' + document.createElement('div').writingSuggestions);
              // ③ IDL set 原样反射 + 状态映射（'FaLsE' 存原串 get "false"；'' 存空串
              //    get "true"；'foo' 存原串 get "true"；false 存 "false"）
              var a = document.createElement('div');
              a.writingSuggestions = 'FaLsE';
              out.push('idl-set:' + a.writingSuggestions + ':' + a.getAttribute('writingsuggestions'));
              var b = document.createElement('div');
              b.writingSuggestions = '';
              out.push('idl-empty:' + b.writingSuggestions + ':' + JSON.stringify(b.getAttribute('writingsuggestions')));
              var c = document.createElement('div');
              c.writingSuggestions = 'foo';
              out.push('idl-inv:' + c.writingSuggestions + ':' + c.getAttribute('writingsuggestions'));
              var d = document.createElement('div');
              d.writingSuggestions = false;
              out.push('idl-bool:' + d.writingSuggestions + ':' + d.getAttribute('writingsuggestions'));
              // ④ setAttribute 直写：ASCII-CI 关键字（'TrUe' → "true"，attr 保原串）
              var e = document.createElement('div');
              e.setAttribute('writingsuggestions', 'TrUe');
              out.push('attr-ci:' + e.writingSuggestions + ':' + e.getAttribute('writingsuggestions'));
              // ⑤ 继承（DOMParser 只读文档——WPT 主断言形）：父 "false" → 子缺席
              //    "false"；子显式 "true" 压父；invalid 即停（"foo" → "true" 不再
              //    上溯——body 缺席应走 html "false" 而非被 span 的 "foo" 拦截）
              var doc1 = new DOMParser().parseFromString('<html><body writingsuggestions="false"><input /><input writingsuggestions="true" /></body></html>', 'text/html');
              var ins = doc1.querySelectorAll('input');
              out.push('inh:' + ins[0].writingSuggestions + ':' + ins[1].writingSuggestions + ':' + doc1.body.writingSuggestions);
              var doc2 = new DOMParser().parseFromString('<html writingsuggestions="false"><body><span writingsuggestions="foo"></span></body></html>', 'text/html');
              out.push('inh-stop:' + doc2.querySelector('span').writingSuggestions + ':' + doc2.body.writingSuggestions);
              // ⑦ WPT 元素列表主形 .body.firstElementChild（mut face——parentElement
              //    活链走查；querySelectorAll 快照面走根串重解析回退臂，⑥ 上行）。
              //    双文档各单子（快照面 lastElementChild 缺席＝k363 只补 first 的
              //    既有缺口，非本刀引入，不扩修）
              var doc3 = new DOMParser().parseFromString('<html><body writingsuggestions="true"><div></div></body></html>', 'text/html');
              var doc4 = new DOMParser().parseFromString('<html><body writingsuggestions="true"><div writingsuggestions="false"></div></body></html>', 'text/html');
              out.push('mut:' + doc3.body.firstElementChild.writingSuggestions + ':' + doc4.body.firstElementChild.writingSuggestions);
              // ⑧ WebIDL this 检查（idlharness「getter.call(prototype) 必抛 TypeError」
              //    面——刀k421 首版免检致 idlharness P2F，返修后常驻钉）
              var wsDesc = Object.getOwnPropertyDescriptor(HTMLElement.prototype, 'writingSuggestions');
              var wsThrewG = false, wsThrewS = false;
              try { wsDesc.get.call(HTMLElement.prototype); } catch (e) { wsThrewG = e instanceof TypeError; }
              try { wsDesc.set.call(HTMLElement.prototype, 'true'); } catch (e) { wsThrewS = e instanceof TypeError; }
              out.push('proto-thrw:' + wsThrewG + ':' + wsThrewS);
              // ⑥ 移除属性 → 回继承/缺省
              var f = document.createElement('div');
              f.setAttribute('writingsuggestions', 'false');
              f.removeAttribute('writingsuggestions');
              out.push('rm:' + f.writingSuggestions);
              return out.join('|');
            })()
            "#,
        )
        .unwrap();
    assert_eq!(
        out.value,
        "in-div:true|in-input:true|in-ce:true|def:true|idl-set:false:FaLsE|idl-empty:true:\"\"\
         |idl-inv:true:foo|idl-bool:false:false|attr-ci:true:TrUe|inh:false:true:false\
         |inh-stop:true:false|mut:true:false|proto-thrw:true:true|rm:true"
    );
    adopt_reset_for_new_page();
}
