// 刀117e（wptfyi-dom C 簇 reaction 面）：反射写/子变异 CE 反应常驻钉。缺陷面三处：
// ① set trap 头 R98 accessor 走查劫持 CE 元素反射写——刀80/89-B 路由转发 setter
//   （Element.prototype id/className/slot＋Node.prototype textContent，`__zwK80Route`
//   标记形）被当作用户 accessor 派发→委托回环落 own 槽：属性不落、MO record 缺、
//   attributeChanged 零派发（判据页 reactions/Element id/className/slot 6F；探针
//   t9 getAttribute 全 null 实证）。刀面＝R98 见标让位＋part16 两工厂打标。
// ② translate/draggable/spellcheck 臂 handle 路径缺 moAttr——sink 外门（part05
//   `if (moAttr)`）整跳（判据页 reactions/HTMLElement translate/spellcheck 4F；
//   探针 t9 值已写 vs 反应零实证）。
// ③ before/after/replaceWith handle 父臂（R83/RW createElement 容器形）缺
//   _ceApplyConn——CE 实参插入已连容器恒零 connected（判据页 reactions/ChildNode
//   connected 6F）。
// ④ classList write（add/remove/toggle/replace）缺 CEReactions——[CEReactions]
//   update 步写属性后须派发（判据页 reactions/DOMTokenList 同步断言族）。
// 判据页：reactions/Element.html／reactions/HTMLElement.html／reactions/ChildNode.html／
// reactions/DOMTokenList.html。电池回归面＝wc 腿 reactions 22 页 F 集 comm。
// https://html.spec.whatwg.org/multipage/custom-elements.html#attr-associated
// https://dom.spec.whatwg.org/#concept-node-insert
// https://dom.spec.whatwg.org/#dom-childnode-replacewith

/// 刀117e 钉共用沙箱装配（同 k117b 形制）。
macro_rules! k117e_sandbox {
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
        let page_url = Arc::new(Mutex::new("https://zero.test/k117e".to_string()));
        let canvas_registry = Arc::new(Mutex::new(crate::js_dom_bridge::CanvasRegistry::new()));
        register_dom_callbacks(&mut sandbox, &mutations, &dom_html, &page_url, &canvas_registry, None);
        sandbox
    }};
}

/// ①R98 路由 setter 让位：CE 反射写（className/id/slot）同步派发 attributeChanged
/// ＋内容属性真落；title 对照组；用户自装 accessor（lit createProperty 形）R98
/// 派发保留——接口路由 setter 让位不吞用户 accessor。
#[test]
fn r98_routed_setter_yields_to_reflection_arms_k117e() {
    let mut sandbox = k117e_sandbox!();
    sandbox
        .execute(
            "globalThis.__k117e = [];
             class K117eA extends HTMLElement {
               constructor() { super(); }
               attributeChangedCallback(n, o, v) { __k117e.push('ac:' + n + '|' + o + '->' + v); }
             }
             K117eA.observedAttributes = ['class', 'id', 'slot', 'title'];
             customElements.define('k117e-a', K117eA);
             var el = document.createElement('k117e-a');
             el.className = 'foo';
             el.id = 'i1';
             el.slot = 's1';
             el.title = 'T';
             __k117e.push('attrs:' + el.getAttribute('class') + ',' + el.getAttribute('id') + ',' + el.getAttribute('slot'));
             var litCalls = 0;
             class K117eL extends HTMLElement {}
             Object.defineProperty(K117eL.prototype, 'myProp', {
               get: function () { return 1; },
               set: function () { litCalls++; },
               configurable: true,
             });
             customElements.define('k117e-l', K117eL);
             var lel = document.createElement('k117e-l');
             lel.myProp = 5;
             __k117e.push('lit:' + litCalls);",
        )
        .unwrap();
    let result = sandbox.execute("globalThis.__k117e.join('|')").unwrap();
    let got = result.value.as_str().to_string();
    assert_eq!(
        got,
        "ac:class|null->foo|ac:id|null->i1|ac:slot|null->s1|ac:title|null->T|attrs:foo,i1,s1|lit:1",
        "R98 routed-setter yield faces"
    );
}

/// ②translate/spellcheck/draggable handle 路径 moAttr：CE 写同步派发＋归一串
/// 落属性（translate yes/no、boolean true/false）。
#[test]
fn global_bool_enum_reflection_handle_path_dispatch_k117e() {
    let mut sandbox = k117e_sandbox!();
    sandbox
        .execute(
            "globalThis.__k117e2 = [];
             class K117eB extends HTMLElement {
               attributeChangedCallback(n, o, v) { __k117e2.push('ac:' + n + '|' + o + '->' + v); }
             }
             K117eB.observedAttributes = ['translate', 'spellcheck', 'draggable'];
             customElements.define('k117e-b', K117eB);
             var el = document.createElement('k117e-b');
             el.translate = 'yes';
             el.spellcheck = true;
             el.draggable = false;
             __k117e2.push('attrs:' + el.getAttribute('translate') + ',' + el.getAttribute('spellcheck') + ',' + el.getAttribute('draggable'));",
        )
        .unwrap();
    let result = sandbox.execute("globalThis.__k117e2.join('|')").unwrap();
    let got = result.value.as_str().to_string();
    assert_eq!(
        got,
        "ac:translate|null->yes|ac:spellcheck|null->true|ac:draggable|null->false|attrs:yes,true,false",
        "translate/spellcheck/draggable handle-path reaction faces"
    );
}

/// ③classList CEReactions：add/remove/toggle/replace 同步派发（observed 过滤、
/// 同值 remove 非存在 token 仍派发＝WPT reactions DOMTokenList「even when
/// removing a non-existent value」face）、stringifier readonly 赋值不写。
#[test]
fn class_list_cereactions_dispatch_k117e() {
    let mut sandbox = k117e_sandbox!();
    sandbox
        .execute(
            "globalThis.__k117e3 = [];
             class K117eC extends HTMLElement {
               attributeChangedCallback(n, o, v) { __k117e3.push('ac:' + n + '|' + o + '->' + v); }
             }
             K117eC.observedAttributes = ['class'];
             customElements.define('k117e-c', K117eC);
             var el = document.createElement('k117e-c');
             el.classList.add('a', 'b');
             el.classList.remove('a');
             el.classList.remove('nope');
             el.classList.toggle('b');
             el.classList.replace('x', 'y');
             __k117e3.push('final:' + el.getAttribute('class') + ' len:' + el.classList.length);",
        )
        .unwrap();
    let result = sandbox.execute("globalThis.__k117e3.join('|')").unwrap();
    let got = result.value.as_str().to_string();
    // add('a','b') 一次 update 一次派发（null->'a b'）；remove('a') 真移除派发；
    // remove('nope') 非存在 token 同值重写仍派发（force 形）；toggle('b') 移除派发；
    // replace('x','y') x 不存在 → 无变更零派发。
    assert_eq!(
        got,
        "ac:class|null->a b|ac:class|a b->b|ac:class|b->b|ac:class|b->|final: len:0",
        "classList CEReactions dispatch faces"
    );
}

/// ④ChildNode before/after/replaceWith handle 父臂 CE 反应：detached CE 实例
/// 插入已连 createElement 容器 → connected 同步派发；remove 对照（非 CE 子零派发）。
#[test]
fn childnode_connector_ce_reactions_k117e() {
    let mut sandbox = k117e_sandbox!();
    sandbox
        .execute(
            "globalThis.__k117e4 = [];
             class K117eD extends HTMLElement {
               connectedCallback() { __k117e4.push('conn'); }
               disconnectedCallback() { __k117e4.push('disc'); }
             }
             customElements.define('k117e-d', K117eD);
             function fixture() {
               var c = document.createElement('div');
               c.appendChild(document.createElement('div'));
               document.body.appendChild(c);
               return c;
             }
             var c1 = fixture(); c1.firstChild.before(document.createElement('k117e-d'));
             var c2 = fixture(); c2.firstChild.after(document.createElement('k117e-d'));
             var c3 = fixture(); c3.firstChild.replaceWith(document.createElement('k117e-d'));
             var c4 = fixture(); c4.firstChild.remove();
             __k117e4.push('done');",
        )
        .unwrap();
    let result = sandbox.execute("globalThis.__k117e4.join('|')").unwrap();
    let got = result.value.as_str().to_string();
    assert_eq!(
        got,
        // 三 fixture 各一 CE 实例入已连容器 → 各一 connected；c4 remove 纯 div 子零派发。
        "conn|conn|conn|done",
        "ChildNode connector CE reaction faces"
    );
}
