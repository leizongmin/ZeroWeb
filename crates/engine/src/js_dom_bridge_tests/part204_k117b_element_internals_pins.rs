// 刀117（wptfyi-dom A 簇期1）：attachInternals/ElementInternals 常驻钉。缺陷面＝
// shim 整域缺席（grep attachInternals|ElementInternals 零命中）。刀面四文件：
// part03 CE 机器块（_zwAttachInternals117 检查序列＋internals 对象装配）、part04
// trap attachInternals 臂、part05 _shadowHandleMeta.availInternals 旗（available-to-
// internals）、part16 ElementInternals/CustomStateSet 全局接口函数化。判据页：
// HTMLElement-attachInternals（4F）／element-internals-shadowroot（7F）／
// state/ElementInternals-states（4F）。期2（setFormValue/setValidity/labels/form
// 生命周期）与 :state() CSS 选择器联动面（Rust selector 域）另行挂刀。
// https://html.spec.whatwg.org/multipage/custom-elements.html#dom-attachinternals
// https://html.spec.whatwg.org/multipage/custom-elements.html#custom-state-pseudo-class
//
// 刀117d（wptfyi-dom A 簇期3，2026-12-01）：form-associated 关联核心钉⑦-⑪。
// 判据页：form-associated-callback／ElementInternals-form／ElementInternals-labels／
// ElementInternals-NotSupportedError／focusability／form-reset-callback。刀面：
// part03 共享 owner 机器（_zwCeFormOwner117/通知/登记表重扫/plain 工厂/plain 集合
// 与复位构建器/LABEL for+FACE 前递/focus 门/setAttribute·removeAttribute·_ceApplyConn
// 钩）、part03 _zwMEl 安装块（FORM elements·length·reset／FIELDSET elements／LABEL
// control·form／OUTPUT value）、part04（trap reset 闭包 formResetCallback 同步尾/
// 按钮复位微任务/focus 门）、part05（_formControls·_zwFieldsetListed CE 臂＋attr
// 补集＋文档序稳定化）。
// https://html.spec.whatwg.org/multipage/custom-elements.html#form-associated-custom-elements

/// 刀117 钉共用沙箱装配（同 k115_sandbox 形制）。
macro_rules! k117b_sandbox {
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
        let page_url = Arc::new(Mutex::new("https://zero.test/k117b".to_string()));
        let canvas_registry = Arc::new(Mutex::new(crate::js_dom_bridge::CanvasRegistry::new()));
        register_dom_callbacks(&mut sandbox, &mutations, &dom_html, &page_url, &canvas_registry, None);
        sandbox
    }};
}

/// ①attachInternals 检查序列：new/createElement 首调 instanceof＋二调
/// NotSupportedError；无定义元素（div）throws；disabledFeatures 'internals'
/// 禁（ASCII case-sensitive——['INTERNALS'] 不禁）。
#[test]
fn attach_internals_semantics_k117b() {
    let mut sandbox = k117b_sandbox!();
    sandbox
        .execute(
            "globalThis.__k117b = [];
             function tryAttach(el) {
               try { return el.attachInternals() instanceof ElementInternals ? 'ok' : 'not-internals'; }
               catch (e) { return 'throw:' + (e && e.name); }
             }
             class K117A extends HTMLElement {}
             customElements.define('k117b-a', K117A);
             var e1 = new K117A();
             globalThis.__k117b.push('new:' + tryAttach(e1));
             globalThis.__k117b.push('new2:' + tryAttach(e1));
             var el2 = document.createElement('k117b-a');
             globalThis.__k117b.push('create:' + tryAttach(el2));
             globalThis.__k117b.push('create2:' + tryAttach(el2));
             globalThis.__k117b.push('div:' + tryAttach(document.createElement('div')));
             class K117B extends HTMLElement {
               static get disabledFeatures() { return ['internals']; }
             }
             customElements.define('k117b-b', K117B);
             globalThis.__k117b.push('disabled:' + tryAttach(new K117B()));
             class K117C extends HTMLElement {
               static get disabledFeatures() { return ['INTERNALS']; }
             }
             customElements.define('k117b-c', K117C);
             globalThis.__k117b.push('caseok:' + tryAttach(new K117C()));",
        )
        .unwrap();
    let out = sandbox.execute("globalThis.__k117b.join('|')").unwrap().value;
    let parts: Vec<&str> = out.split('|').collect();
    assert_eq!(parts[0], "new:ok", "new 首调 instanceof ElementInternals: {}", parts[0]);
    assert_eq!(parts[1], "new2:throw:NotSupportedError", "二调 NotSupportedError: {}", parts[1]);
    assert_eq!(parts[2], "create:ok", "createElement 首调 instanceof: {}", parts[2]);
    assert_eq!(parts[3], "create2:throw:NotSupportedError", "createElement 二调 throw: {}", parts[3]);
    assert_eq!(parts[4], "div:throw:NotSupportedError", "无定义 div throws: {}", parts[4]);
    assert_eq!(parts[5], "disabled:throw:NotSupportedError", "disabledFeatures internals 禁: {}", parts[5]);
    assert_eq!(parts[6], "caseok:ok", "INTERNALS 大写不禁（case-sensitive）: {}", parts[6]);
}

/// ②构造章门三态（spec construction-stack-empty 近似）：define 前 throws／
/// define 后 upgrade 前 throws／upgrade 后外部调成功／ctor 内调成功＋外部再调
/// throws（shadowroot 判据页第 3/4/5 块链）。
#[test]
fn attach_internals_upgrade_gate_k117b() {
    let mut sandbox = k117b_sandbox!();
    sandbox
        .execute(
            "globalThis.__k117bb = [];
             function tA(el) {
               try { return el.attachInternals() ? 'ok' : 'falsy'; }
               catch (e) { return 'throw:' + (e && e.name); }
             }
             var pre = document.createElement('k117b-d');
             globalThis.__k117bb.push('predef:' + tA(pre));
             var constructed = false;
             customElements.define('k117b-d', class extends HTMLElement {
               constructor() { super(); constructed = true; }
             });
             globalThis.__k117bb.push('preup:' + tA(pre) + ':ctor=' + constructed);
             customElements.upgrade(pre);
             globalThis.__k117bb.push('postup:' + tA(pre));
             globalThis.__k117bb.push('postup2:' + tA(pre));
             customElements.define('k117b-e', class extends HTMLElement {
               constructor() { super(); this.__i = this.attachInternals(); constructed2 = true; }
             });
             var constructed2 = false;
             var el5 = document.createElement('k117b-e');
             globalThis.__k117bb.push('inctor:' + (constructed2 ? 'ran' : 'no') + ':' + tA(el5));",
        )
        .unwrap();
    let out = sandbox.execute("globalThis.__k117bb.join('|')").unwrap().value;
    let parts: Vec<&str> = out.split('|').collect();
    assert_eq!(parts[0], "predef:throw:NotSupportedError", "define 前 throws: {}", parts[0]);
    assert_eq!(parts[1], "preup:throw:NotSupportedError:ctor=false", "upgrade 前（未构造）throws: {}", parts[1]);
    assert_eq!(parts[2], "postup:ok", "upgrade 后外部调成功: {}", parts[2]);
    assert_eq!(parts[3], "postup2:throw:NotSupportedError", "已 attach 再调 throws: {}", parts[3]);
    assert_eq!(parts[4], "inctor:ran:throw:NotSupportedError", "ctor 内调成功＋外部再调 throws: {}", parts[4]);
}

/// ③internals.shadowRoot 直读：ctor 内先 internals 后 attachShadow——open/closed
/// 均可见（closed 普通读仍 null）；pre-attached closed 对 internals 不可见（第 7 块）。
#[test]
fn internals_shadow_root_k117b() {
    let mut sandbox = k117b_sandbox!();
    sandbox
        .execute(
            "globalThis.__k117bc = [];
             customElements.define('k117b-f', class extends HTMLElement {
               constructor() {
                 super();
                 var i = this.attachInternals();
                 this.__r0 = (i.shadowRoot === null);
                 var sh = this.attachShadow({mode: 'open'});
                 this.__r1 = (i.shadowRoot === sh);
                 var i2 = this.attachInternals; // method ref unused
               }
             });
             var e1 = document.createElement('k117b-f');
             globalThis.__k117bc.push('open:' + e1.__r0 + ':' + e1.__r1);
             customElements.define('k117b-g', class extends HTMLElement {
               constructor() {
                 super();
                 var i = this.attachInternals();
                 var sh = this.attachShadow({mode: 'closed'});
                 this.__r = (i.shadowRoot === sh) && (this.shadowRoot === null);
               }
             });
             var e2 = document.createElement('k117b-g');
             globalThis.__k117bc.push('closed:' + e2.__r);
             var e3 = document.createElement('k117b-h');
             var pre = e3.attachShadow({mode: 'closed'});
             globalThis.__k117bc.push('pre:' + (pre instanceof ShadowRoot ? 'sr' : 'notsr'));
             customElements.define('k117b-h', class extends HTMLElement {
               constructor() {
                 super();
                 var threw = false;
                 try { this.attachShadow({mode: 'open'}); } catch (e) { threw = e && e.name === 'NotSupportedError'; }
                 var i = this.attachInternals();
                 this.__r = threw && (i.shadowRoot === null);
               }
             });
             customElements.upgrade(e3);
             globalThis.__k117bc.push('preadev:' + e3.__r + ':' + (e3.shadowRoot === null));",
        )
        .unwrap();
    let out = sandbox.execute("globalThis.__k117bc.join('|')").unwrap().value;
    let parts: Vec<&str> = out.split('|').collect();
    assert_eq!(parts[0], "open:true:true", "open root 直读（先 null 后 === shadow）: {}", parts[0]);
    assert_eq!(parts[1], "closed:true", "closed root 直读＋this.shadowRoot null: {}", parts[1]);
    assert_eq!(parts[2], "pre:sr", "pre-attachShadow 返 ShadowRoot: {}", parts[2]);
    assert_eq!(parts[3], "preadev:true:true", "pre-attached closed 对 internals 不可见: {}", parts[3]);
}

/// ④states CustomStateSet 面：instanceof＋toString 类名＋size/has＋add 任意值不
/// throw＋supports 缺席 TypeError＋Set 迭代序＋同元素单例。
#[test]
fn internals_states_k117b() {
    let mut sandbox = k117b_sandbox!();
    sandbox
        .execute(
            "globalThis.__k117bd = [];
             customElements.define('k117b-i', class extends HTMLElement {
               constructor() { super(); this.__i = this.attachInternals(); }
             });
             var el = document.createElement('k117b-i');
             var i = el.__i;
             var ok1 = (i.states instanceof CustomStateSet)
               && i.states.size === 0
               && !i.states.has('--foo')
               && i.states.toString() === '[object CustomStateSet]';
             globalThis.__k117bd.push('base:' + ok1);
             var threwSupports = false;
             try { i.states.supports('foo'); } catch (e) { threwSupports = e instanceof TypeError; }
             var addOk = true;
             try { i.states.add(''); i.states.add('--a\\tb'); } catch (e) { addOk = false; }
             globalThis.__k117bd.push('exc:' + threwSupports + ':' + addOk);
             // 判据 Modifications 块用新实例——本钉连续复用同一 set，先清掉
             // exc 块注入的 ''/'--a\tb'（判据只断言 add 不 throw 不断言不入集）
             // 再做 Modifications 面。
             i.states.clear();
             i.states.add('--foo');
             i.states.add('--bar');
             i.states.add('--foo');
             var arr = [];
             for (var v of i.states) arr.push(v);
             var szOk = (i.states.size === 2);
             var seqOk = arr.join(',') === '--foo,--bar';
             var singletonOk = (i.states === el.__i.states);
             globalThis.__k117bd.push('mod:' + (szOk && seqOk && singletonOk)
               + ':sz=' + i.states.size + ':seq=' + arr.join(',')
               + ':singleton=' + singletonOk);
             i.states.delete('--foo');
             var arr2 = [];
             for (var v of i.states) arr2.push(v);
             var it = i.states.values();
             i.states.clear();
             var cleared = it.next().done === true;
             globalThis.__k117bd.push('iter:' + (arr2.join(',') === '--bar') + ':' + cleared);",
        )
        .unwrap();
    let out = sandbox.execute("globalThis.__k117bd.join('|')").unwrap().value;
    let parts: Vec<&str> = out.split('|').collect();
    assert_eq!(parts[0], "base:true", "CustomStateSet instanceof＋toString＋size/has: {}", parts[0]);
    assert_eq!(parts[1], "exc:true:true", "supports TypeError＋add 任意值不 throw: {}", parts[1]);
    assert!(parts[2].starts_with("mod:true"), "Set 语义＋插入序＋同元素单例: {}", parts[2]);
    assert_eq!(parts[3], "iter:true:true", "delete/clear＋iterator 失效: {}", parts[3]);
}

/// ⑤`new` 路径 ctor 体单执行（刀117b 修复 WC-M1 嵌套全体双跑——探针实证
/// RLOG sameObj=true＋attrs 跨 run 持久＋HLOG 每 new 双 hook）：ctor 体副作用
/// 每实例恰 1、多实例各自 attachInternals 成功（states 判据页形态）；createElement
/// 升级路径体仍每元素恰 1（upgrade 原语语义不变）。
/// spec custom-elements.html#concept-custom-element-construction。
#[test]
fn attach_internals_new_path_single_body_k117b() {
    let mut sandbox = k117b_sandbox!();
    sandbox
        .execute(
            "globalThis.__k117be = [];
             var bodyRuns = 0;
             class K117J extends HTMLElement {
               constructor() { super(); bodyRuns++; this.__i = this.attachInternals(); }
             }
             customElements.define('k117b-j', K117J);
             var ja = new K117J();
             var jb = new K117J();
             globalThis.__k117be.push('newruns:' + bodyRuns);
             globalThis.__k117be.push('newok:' + (ja.__i instanceof ElementInternals
               && jb.__i instanceof ElementInternals
               && ja.__i !== jb.__i && ja !== jb));
             var jc = document.createElement('k117b-j');
             var jd = document.createElement('k117b-j');
             globalThis.__k117be.push('allruns:' + bodyRuns);
             globalThis.__k117be.push('createok:' + (jc.__i instanceof ElementInternals
               && jd.__i instanceof ElementInternals && jc.__i !== jd.__i));",
        )
        .unwrap();
    let out = sandbox.execute("globalThis.__k117be.join('|')").unwrap().value;
    let parts: Vec<&str> = out.split('|').collect();
    assert_eq!(parts[0], "newruns:2", "new 双实例 ctor 体各恰 1 次: {}", parts[0]);
    assert_eq!(parts[1], "newok:true", "双实例 internals 各自成功且互异: {}", parts[1]);
    assert_eq!(parts[2], "allruns:4", "createElement 升级体仍每元素恰 1 次: {}", parts[2]);
    assert_eq!(parts[3], "createok:true", "createElement 双实例 internals 各自成功: {}", parts[3]);
}

/// ⑥ARIAMixin on ElementInternals（刀117c 期2）：assert_inherits 语义（非 own＋
/// 原型链可达）＋串型 roundtrip（ariaLabel→aria-label 内容属性＋null 移除）＋role
/// ＋CEReactions（observedAttributes 经宿主 k115 sink 派发）＋ariaErrorMessageElement
/// 单数缺席（spec 不存在）＋tentative 三名在链＋EL 反射名在链＋多实例共享原型访问器。
/// spec custom-elements.html#elementinternals（ARIAMixin）。
#[test]
fn internals_aria_mixin_k117c() {
    let mut sandbox = k117b_sandbox!();
    sandbox
        .execute(
            "globalThis.__k117bf = [];
             customElements.define('k117c-a', class extends HTMLElement {
               constructor() { super(); this.__i = this.attachInternals(); }
             });
             var ea = document.createElement('k117c-a');
             var i = ea.__i;
             globalThis.__k117bf.push('own:' + !Object.prototype.hasOwnProperty.call(i, 'ariaLabel')
               + ':' + ('ariaLabel' in i));
             i.ariaLabel = 'hi';
             globalThis.__k117bf.push('str:' + (i.ariaLabel === 'hi') + ':' + ea.getAttribute('aria-label'));
             i.ariaLabel = null;
             globalThis.__k117bf.push('null:' + i.ariaLabel + ':' + ea.hasAttribute('aria-label'));
             i.role = 'button';
             globalThis.__k117bf.push('role:' + (i.role === 'button') + ':' + ea.getAttribute('role'));
             var fired = 0;
             customElements.define('k117c-b', class extends HTMLElement {
               static get observedAttributes() { return ['aria-label']; }
               constructor() { super(); this.__i = this.attachInternals(); }
               attributeChangedCallback(n, o, v) { fired++; }
             });
             var eb = document.createElement('k117c-b');
             eb.__i.ariaLabel = 'x';
             globalThis.__k117bf.push('react:' + fired);
             globalThis.__k117bf.push('neg:' + ('ariaErrorMessageElement' in i)
               + ':' + ('ariaColIndexText' in i) + ':' + ('ariaDescription' in i)
               + ':' + ('ariaRowIndexText' in i));
             globalThis.__k117bf.push('el:' + ('ariaActiveDescendantElement' in i));
             var ec = document.createElement('k117c-a');
             globalThis.__k117bf.push('proto:' + (Object.getOwnPropertyDescriptor(
               Object.getPrototypeOf(i), 'ariaLabel').get === Object.getOwnPropertyDescriptor(
               Object.getPrototypeOf(ec.__i), 'ariaLabel').get));",
        )
        .unwrap();
    let out = sandbox.execute("globalThis.__k117bf.join('|')").unwrap().value;
    let parts: Vec<&str> = out.split('|').collect();
    assert_eq!(parts[0], "own:true:true", "assert_inherits 语义（非 own＋原型链可达）: {}", parts[0]);
    assert_eq!(parts[1], "str:true:hi", "ariaLabel set/get roundtrip＋内容属性落点: {}", parts[1]);
    assert_eq!(parts[2], "null:null:false", "null 移除（attr 移除＋get null）: {}", parts[2]);
    assert_eq!(parts[3], "role:true:button", "role roundtrip: {}", parts[3]);
    assert_eq!(parts[4], "react:1", "CEReactions 经宿主 sink 派发: {}", parts[4]);
    assert_eq!(parts[5], "neg:false:true:true:true", "ariaErrorMessageElement 缺席＋tentative 三名在链: {}", parts[5]);
    assert_eq!(parts[6], "el:true", "EL 反射名在链: {}", parts[6]);
    assert_eq!(parts[7], "proto:true", "多实例共享同一原型访问器: {}", parts[7]);
}

/// ⑦form owner 生命周期（刀117d，plain 世界＝innerHTML 解析产物）：升级时 owner
/// 就位派发／ownerless 不派不记账／form 属性逐变派发（invalid id → null）／remove
/// → +null／container 清空后 attr 关联经全局重扫 +null／FORM id 变化重扫派发。
/// spec custom-elements.html#form-associated-custom-elements（reset the form owner）。
#[test]
fn form_assoc_owner_lifecycle_k117d() {
    let mut sandbox = k117b_sandbox!();
    sandbox
        .execute(
            "globalThis.__k117dg = [];
             class K117DX extends HTMLElement {
               static get formAssociated() { return true; }
               constructor() { super(); this.h = []; this.internals_ = this.attachInternals(); }
               formAssociatedCallback(f) { this.h.push(f ? (f.id || 'FORM') : null); }
             }
             customElements.define('k117d-x', K117DX);
             document.body.innerHTML = '<div id=\"box117\"><form id=\"f1\"><input><k117d-x id=\"x1\"></k117d-x></form><k117d-x id=\"x2\" form=\"f1\"></k117d-x><k117d-x id=\"x3\"></k117d-x></div>';
             var x1 = document.getElementById('x1');
             var x2 = document.getElementById('x2');
             var x3 = document.getElementById('x3');
             __k117dg.push('x1:' + JSON.stringify(x1.h));
             __k117dg.push('x2:' + JSON.stringify(x2.h));
             __k117dg.push('x3:' + JSON.stringify(x3.h));
             __k117dg.push('x3form:' + (x3.internals_.form === null ? 'null' : 'obj'));
             x3.setAttribute('form', 'f1');
             __k117dg.push('x3a:' + JSON.stringify(x3.h));
             x3.setAttribute('form', 'zzz');
             __k117dg.push('x3b:' + JSON.stringify(x3.h));
             x1.remove();
             __k117dg.push('x1r:' + JSON.stringify(x1.h));
             __k117dg.push('f1len:' + document.getElementById('f1').elements.length);
             document.getElementById('box117').innerHTML = '';
             __k117dg.push('x2s:' + JSON.stringify(x2.h));
             document.body.innerHTML = '<div id=\"box117b\"><form id=\"fa\"></form><k117d-x id=\"y1\" form=\"fb\"></k117d-x></div>';
             var y1 = document.getElementById('y1');
             __k117dg.push('y1:' + JSON.stringify(y1.h));
             document.getElementById('fa').setAttribute('id', 'fb');
             __k117dg.push('y1b:' + JSON.stringify(y1.h));
             document.getElementById('fb').removeAttribute('id');
             __k117dg.push('y1c:' + JSON.stringify(y1.h));",
        )
        .unwrap();
    let out = sandbox.execute("globalThis.__k117dg.join('|')").unwrap().value;
    let parts: Vec<&str> = out.split('|').collect();
    assert_eq!(parts[0], "x1:[\"f1\"]", "解析树内升级 owner 派发 [f1]: {}", parts[0]);
    assert_eq!(parts[1], "x2:[\"f1\"]", "attr 关联升级派发 [f1]: {}", parts[1]);
    assert_eq!(parts[2], "x3:[]", "ownerless 升级不派不记账: {}", parts[2]);
    assert_eq!(parts[3], "x3form:null", "ownerless internals.form null: {}", parts[3]);
    assert_eq!(parts[4], "x3a:[\"f1\"]", "setAttribute form 命中派发: {}", parts[4]);
    assert_eq!(parts[5], "x3b:[\"f1\",null]", "invalid id → null 不回落祖先: {}", parts[5]);
    assert_eq!(parts[6], "x1r:[\"f1\",null]", "remove → +null 同步: {}", parts[6]);
    assert_eq!(parts[7], "f1len:2", "移除后集合收缩至 input＋attr 关联 x2: {}", parts[7]);
    assert_eq!(parts[8], "x2s:[\"f1\",null]", "container 清空 attr 关联重扫 +null: {}", parts[8]);
    assert_eq!(parts[9], "y1:[]", "id 未命中不派: {}", parts[9]);
    assert_eq!(parts[10], "y1b:[\"fb\"]", "FORM id 变化重扫派发: {}", parts[10]);
    assert_eq!(parts[11], "y1c:[\"fb\",null]", "FORM id 移除重扫 +null: {}", parts[11]);
}

/// ⑧集合 CE 臂（刀117d，trap 世界＝createElement 产物）：升级后 FACE 入
/// form.elements（含 attr 跨树关联补集，文档序）／fieldset.elements 后代 FACE／
/// 未注册 dash-tag 不受扰／internals.form owner 双路解析。
#[test]
fn form_assoc_collections_k117d() {
    let mut sandbox = k117b_sandbox!();
    sandbox
        .execute(
            "globalThis.__k117dh = [];
             class K117DE extends HTMLElement {
               static get formAssociated() { return true; }
               constructor() { super(); this.internals_ = this.attachInternals(); }
             }
             customElements.define('k117d-e', K117DE);
             var f8 = document.createElement('form');
             f8.id = 'ceF';
             var inp8 = document.createElement('input');
             var ce8 = document.createElement('k117d-e');
             f8.appendChild(inp8); f8.appendChild(ce8);
             document.body.appendChild(f8);
             __k117dh.push('len:' + f8.elements.length);
             __k117dh.push('id1:' + (f8.elements[1] === ce8));
             var ce8b = document.createElement('k117d-e');
             ce8b.setAttribute('form', 'ceF');
             document.body.appendChild(ce8b);
             __k117dh.push('extlen:' + f8.elements.length);
             __k117dh.push('extid:' + (f8.elements[2] === ce8b));
             __k117dh.push('iform:' + (ce8.internals_.form === f8));
             __k117dh.push('extform:' + (ce8b.internals_.form === f8));
             var fs8 = document.createElement('fieldset');
             fs8.appendChild(ce8b);
             __k117dh.push('fslen:' + fs8.elements.length);
             __k117dh.push('fsid:' + (fs8.elements[0] === ce8b));
             var nb8 = document.createElement('k117d-none-x');
             f8.appendChild(nb8);
             __k117dh.push('nb:' + f8.elements.length);",
        )
        .unwrap();
    let out = sandbox.execute("globalThis.__k117dh.join('|')").unwrap().value;
    let parts: Vec<&str> = out.split('|').collect();
    assert_eq!(parts[0], "len:2", "子树 FACE 入集合: {}", parts[0]);
    assert_eq!(parts[1], "id1:true", "集合元素身份 ===: {}", parts[1]);
    assert_eq!(parts[2], "extlen:3", "attr 跨树关联补集: {}", parts[2]);
    assert_eq!(parts[3], "extid:true", "补集元素身份 + 文档序 [2]: {}", parts[3]);
    assert_eq!(parts[4], "iform:true", "祖先路 owner 解析: {}", parts[4]);
    assert_eq!(parts[5], "extform:true", "attr 路 owner 解析: {}", parts[5]);
    assert_eq!(parts[6], "fslen:1", "fieldset.elements 后代 FACE: {}", parts[6]);
    assert_eq!(parts[7], "fsid:true", "fieldset 集合身份: {}", parts[7]);
    assert_eq!(parts[8], "nb:2", "未注册 dash-tag 不入集合: {}", parts[8]);
}

/// ⑨plain 复位时序（刀117d）：form.reset() 同步到 formResetCallback 且内建
/// OUTPUT 复位先于回调（回调内观察到默认值）／reset 按钮激活微任务时序（同步
/// false、微任务检查点后 true）。
#[test]
fn form_reset_plain_k117d() {
    let mut sandbox = k117b_sandbox!();
    sandbox
        .execute(
            "globalThis.__k117di = [];
             class K117DR extends HTMLElement {
               static get formAssociated() { return true; }
               constructor() { super(); this.resetCalled_ = false; this.internals_ = this.attachInternals(); }
               formResetCallback() { this.resetCalled_ = true; if (this.obs_) this.obsVal_ = this.obs_.value; }
             }
             customElements.define('k117d-r', K117DR);
             document.body.innerHTML = '<div id=\"box117r\"><form id=\"rf\"><k117d-r id=\"r1\"></k117d-r><output id=\"o1\">default</output><input type=reset id=\"rb\"></form></div>';
             var r9 = document.getElementById('r1');
             var f9 = document.getElementById('rf');
             var o9 = document.getElementById('o1');
             o9.value = 'updated';
             r9.obs_ = o9;
             __k117di.push('pre:' + r9.resetCalled_);
             f9.reset();
             __k117di.push('sync:' + r9.resetCalled_);
             __k117di.push('out:' + o9.value);
             __k117di.push('obs:' + r9.obsVal_);
             r9.resetCalled_ = false;
             document.getElementById('rb').click();
             __k117di.push('btnsync:' + r9.resetCalled_);",
        )
        .unwrap();
    let micro = sandbox
        .execute("globalThis.__k117di.join('|') + '|btnmicro:' + document.getElementById('r1').resetCalled_")
        .unwrap()
        .value;
    let parts: Vec<&str> = micro.split('|').collect();
    assert_eq!(parts[0], "pre:false", "复位前回调未跑: {}", parts[0]);
    assert_eq!(parts[1], "sync:true", "form.reset() 同步到回调: {}", parts[1]);
    assert_eq!(parts[2], "out:default", "OUTPUT 复位回默认值: {}", parts[2]);
    assert_eq!(parts[3], "obs:default", "回调内观察到复位后值: {}", parts[3]);
    assert_eq!(parts[4], "btnsync:false", "按钮复位不在同步段: {}", parts[4]);
    assert_eq!(parts[5], "btnmicro:true", "按钮复位微任务检查点后到达: {}", parts[5]);
}

/// ⑩internals form 域门与语义（刀117d）：非 FACE 九成员全 NotSupportedError／
/// FACE setFormValue 存储＋setValidity 存储→validity/validationMessage/checkValidity
/// ＋labels NodeList 收集＋label.control/form 双读。
#[test]
fn internals_form_domain_k117d() {
    let mut sandbox = k117b_sandbox!();
    sandbox
        .execute(
            "globalThis.__k117dj = [];
             class K117DN extends HTMLElement { constructor() { super(); this.internals_ = this.attachInternals(); } }
             customElements.define('k117d-n', K117DN);
             var nf = new K117DN();
             var i4 = nf.internals_;
             function t117(name, fn) { try { fn(); __k117dj.push(name + ':ok'); } catch (e) { __k117dj.push(name + ':' + (e && e.name)); } }
             t117('sfv', function () { i4.setFormValue(''); });
             t117('form', function () { void i4.form; });
             t117('sv', function () { i4.setValidity({}); });
             t117('wv', function () { void i4.willValidate; });
             t117('val', function () { void i4.validity; });
             t117('vm', function () { void i4.validationMessage; });
             t117('cv', function () { i4.checkValidity(); });
             t117('rv', function () { i4.reportValidity(); });
             t117('lbl', function () { void i4.labels; });
             class K117DF extends HTMLElement {
               static get formAssociated() { return true; }
               constructor() { super(); this.internals_ = this.attachInternals(); }
             }
             customElements.define('k117d-f', K117DF);
             document.body.innerHTML = '<div id=\"box117v\"><form id=\"vf\"><label id=\"lv\"><k117d-f id=\"vf1\"></k117d-f></label></form></div>';
             var vf1 = document.getElementById('vf1');
             var i4f = vf1.internals_;
             __k117dj.push('fv:' + (i4f.form && i4f.form.id));
             i4f.setFormValue('x');
             i4f.setValidity({ valueMissing: true }, 'need');
             __k117dj.push('val:' + [i4f.validity.valueMissing, i4f.validity.customError, i4f.validity.valid].join(','));
             __k117dj.push('vm:' + i4f.validationMessage);
             __k117dj.push('cv:' + i4f.checkValidity());
             __k117dj.push('lbl:' + (i4f.labels instanceof NodeList) + ':' + i4f.labels.length);
             __k117dj.push('lc:' + (document.getElementById('lv').control === vf1));
             __k117dj.push('lf:' + (document.getElementById('lv').form === i4f.form));",
        )
        .unwrap();
    let out = sandbox.execute("globalThis.__k117dj.join('|')").unwrap().value;
    let parts: Vec<&str> = out.split('|').collect();
    for (idx, name) in ["sfv", "form", "sv", "wv", "val", "vm", "cv", "rv", "lbl"].iter().enumerate() {
        assert_eq!(
            parts[idx],
            format!("{}:NotSupportedError", name),
            "非 FACE {} 抛 NotSupportedError: {}",
            name,
            parts[idx]
        );
    }
    assert_eq!(parts[9], "fv:vf", "FACE internals.form owner: {}", parts[9]);
    // Providing a message does not set the independent customError flag.
    assert_eq!(parts[10], "val:true,false,false");
    assert_eq!(parts[11], "vm:need", "validationMessage 透传: {}", parts[11]);
    assert_eq!(parts[12], "cv:false", "checkValidity 失败态: {}", parts[12]);
    assert_eq!(parts[13], "lbl:true:1", "labels instanceof NodeList＋收集: {}", parts[13]);
    assert_eq!(parts[14], "lc:true", "label.control 解析（嵌套 FACE）: {}", parts[14]);
    assert_eq!(parts[15], "lf:true", "label.form === control.i.form: {}", parts[15]);
}

/// ⑪FACE focus 门（刀117d）：无 tabindex FACE focus() 不改 activeElement／
/// 有 tabindex 可聚焦。spec #focusability-of-form-associated-custom-elements。
#[test]
fn face_focus_gate_k117d() {
    let mut sandbox = k117b_sandbox!();
    sandbox
        .execute(
            "globalThis.__k117dk = [];
             class K117DG extends HTMLElement {
               static get formAssociated() { return true; }
               constructor() { super(); this.internals_ = this.attachInternals(); }
             }
             customElements.define('k117d-g', K117DG);
             document.body.innerHTML = '<k117d-g id=\"g1\"></k117d-g><k117d-g id=\"g2\" tabindex=\"1\"></k117d-g>';
             var g1 = document.getElementById('g1');
             var g2 = document.getElementById('g2');
             g1.focus();
             __k117dk.push('g1:' + (document.activeElement === g1));
             g2.focus();
             __k117dk.push('g2:' + (document.activeElement === g2));",
        )
        .unwrap();
    let out = sandbox.execute("globalThis.__k117dk.join('|')").unwrap().value;
    let parts: Vec<&str> = out.split('|').collect();
    assert_eq!(parts[0], "g1:false", "无 tabindex FACE 不可聚焦: {}", parts[0]);
    assert_eq!(parts[1], "g2:true", "有 tabindex FACE 可聚焦: {}", parts[1]);
}
