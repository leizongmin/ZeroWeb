// 刀115（wptfyi-dom，web-components reactions AriaMixin 簇）：aria* IDL setter
// CEReactions attributeChanged reaction 常驻钉。缺陷面两面：①枚举 aria setter
//（_ZW_ARIA_ENUMS 臂）`return true` 早退跳过 set trap 尾汇流点 → attributeChanged
// 零派发（WPT reactions AriaMixin-string-attributes 枚举族 adding/replacing 40F）；
// ②ARIA Element 反射 IDL 名（ariaActiveDescendantElement/*Elements）经 ^aria[A-Z]
// 通用臂产出 'aria-activedescendantelement' 假名，observedAttributes 不命中 →
// 零派发（AriaMixin-element-attributes 16F），且 set 同值（''→''）须仍派发（显式
// 引用态变更即 reaction——force 门）。钉面：①枚举 adding/replacing reaction 三元组
// ②null 移除单派（_zwRemoveAttr 内部派发，无 sink 双派）③plain ariaLabel 存量
// 零回归 ④Element 反射 adding（newValue ''）⑤Element 反射 replace 同值仍派发
// ⑥错型 TypeError 不留 reaction ⑦非 observed 枚举零派发但内容属性照写。
// WPT 上游 reactions 电池为判读通道（本钉防跨刀回归）。
// https://html.spec.whatwg.org/multipage/custom-elements.html#attribute-change-steps
// https://w3c.github.io/aria/#idl-attribute-reflection

/// 刀115 钉共用沙箱装配（同 k114_sandbox 形制）。
macro_rules! k115_sandbox {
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
        let page_url = Arc::new(Mutex::new("https://zero.test/k115".to_string()));
        let canvas_registry = Arc::new(Mutex::new(crate::js_dom_bridge::CanvasRegistry::new()));
        register_dom_callbacks(&mut sandbox, &mutations, &dom_html, &page_url, &canvas_registry, None);
        sandbox
    }};
}

/// ①枚举 aria adding/replacing reaction 三元组＋②null 移除单派（无 sink 双派）。
#[test]
fn aria_enum_reaction_k115() {
    let mut sandbox = k115_sandbox!();
    sandbox
        .execute(
            "globalThis.__k115 = [];
             class K115A extends HTMLElement {
               constructor() { super(); }
               attributeChangedCallback(n, o, v, ns) { globalThis.__k115.push(n + ':' + o + ':' + v + ':' + ns); }
             }
             K115A.observedAttributes = ['aria-atomic', 'aria-busy'];
             customElements.define('k115-a', K115A);
             var el = document.createElement('k115-a');
             el.ariaAtomic = 'foo';
             el.ariaAtomic = 'bar';
             el.ariaBusy = 'true';
             globalThis.__k115a = [
               globalThis.__k115.join('|') === 'aria-atomic:null:foo:null|aria-atomic:foo:bar:null|aria-busy:null:true:null' ? '1' : '0:log=' + globalThis.__k115.join('|'),
             ];
             globalThis.__k115 = [];
             el.ariaAtomic = null;
             globalThis.__k115a.push(
               globalThis.__k115.length === 1 && globalThis.__k115[0] === 'aria-atomic:bar:null:null'
                 ? '1' : '0:rm=' + globalThis.__k115.join('|'));",
        )
        .unwrap();
    let out = sandbox.execute("globalThis.__k115a.join('|')").unwrap().value;
    let parts: Vec<&str> = out.split('|').collect();
    assert_eq!(parts[0], "1", "枚举 aria adding/replacing reaction 三元组: {}", parts[0]);
    assert_eq!(parts[1], "1", "null 移除恰一次派发（oldValue bar → null）: {}", parts[1]);
}

/// ③plain ariaLabel 存量零回归（fall-through 存量通路）。
#[test]
fn aria_plain_label_reaction_k115() {
    let mut sandbox = k115_sandbox!();
    sandbox
        .execute(
            "globalThis.__k115b = [];
             class K115B extends HTMLElement {
               constructor() { super(); }
               attributeChangedCallback(n, o, v, ns) { globalThis.__k115b.push(n + ':' + o + ':' + v + ':' + ns); }
             }
             K115B.observedAttributes = ['aria-label'];
             customElements.define('k115-b', K115B);
             var el = document.createElement('k115-b');
             el.ariaLabel = 'x';
             globalThis.__k115r = el.getAttribute('aria-label') === 'x'
               && el.ariaLabel === 'x'
               && globalThis.__k115b.length === 1
               && globalThis.__k115b[0] === 'aria-label:null:x:null' ? '1' : '0:' + globalThis.__k115b.join('|');",
        )
        .unwrap();
    let out = sandbox.execute("globalThis.__k115r").unwrap().value;
    assert_eq!(out, "1", "plain ariaLabel 存量 reaction 通路零回归: {}", out);
}

/// ④Element 反射 adding（newValue ''）＋⑤replace 同值（''→''）仍派发（force 门）
/// ＋⑥错型 TypeError 不留 reaction。
#[test]
fn aria_element_reflection_reaction_k115() {
    let mut sandbox = k115_sandbox!();
    sandbox
        .execute(
            "globalThis.__k115c = [];
             class K115C extends HTMLElement {
               constructor() { super(); }
               attributeChangedCallback(n, o, v, ns) { globalThis.__k115c.push(n + ':' + o + ':' + v + ':' + ns); }
             }
             K115C.observedAttributes = ['aria-activedescendant', 'aria-controls'];
             customElements.define('k115-c', K115C);
             var el = document.createElement('k115-c');
             var tgt1 = document.createElement('div'); tgt1.id = 'k115t1';
             var tgt2 = document.createElement('div'); tgt2.id = 'k115t2';
             el.ariaActiveDescendantElement = tgt1;
             el.ariaControlsElements = [tgt1];
             var okAdd = globalThis.__k115c.length === 2
               && globalThis.__k115c[0] === 'aria-activedescendant:null::null'
               && globalThis.__k115c[1] === 'aria-controls:null::null';
             el.ariaActiveDescendantElement = tgt2;
             var okRep = globalThis.__k115c.length === 3
               && globalThis.__k115c[2] === 'aria-activedescendant:::null';
             var threw = false;
             try { el.ariaActiveDescendantElement = 'not-el'; } catch (e) { threw = e instanceof TypeError; }
             var okThrow = threw && globalThis.__k115c.length === 3;
             globalThis.__k115r = [okAdd ? '1' : '0:add=' + globalThis.__k115c.join('|'),
                                   okRep ? '1' : '0:rep=' + globalThis.__k115c.join('|'),
                                   okThrow ? '1' : '0:throw'].join('|');",
        )
        .unwrap();
    let out = sandbox.execute("globalThis.__k115r").unwrap().value;
    let parts: Vec<&str> = out.split('|').collect();
    assert_eq!(parts[0], "1", "Element 反射 adding reaction（newValue 空串）: {}", parts[0]);
    assert_eq!(parts[1], "1", "Element 反射 replace 同值仍派发（force 门）: {}", parts[1]);
    assert_eq!(parts[2], "1", "错型 TypeError 且零 reaction: {}", parts[2]);
}

/// ⑦非 observed 枚举零派发但内容属性照写（observedAttributes 过滤守卫）。
#[test]
fn aria_enum_unobserved_no_reaction_k115() {
    let mut sandbox = k115_sandbox!();
    sandbox
        .execute(
            "globalThis.__k115d = [];
             class K115D extends HTMLElement {
               constructor() { super(); }
               attributeChangedCallback(n, o, v, ns) { globalThis.__k115d.push(n + '=' + v); }
             }
             K115D.observedAttributes = ['aria-hidden'];
             customElements.define('k115-d', K115D);
             var el = document.createElement('k115-d');
             el.ariaBusy = 'true';
             el.ariaHidden = 'false';
             globalThis.__k115r = globalThis.__k115d.length === 1
               && globalThis.__k115d[0] === 'aria-hidden=false'
               && el.getAttribute('aria-busy') === 'true'
               && el.ariaHidden === 'false' ? '1' : '0:' + globalThis.__k115d.join('|');",
        )
        .unwrap();
    let out = sandbox.execute("globalThis.__k115r").unwrap().value;
    assert_eq!(out, "1", "非 observed 枚举零派发、内容属性照写: {}", out);
}
