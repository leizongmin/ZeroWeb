// slice37（NPO 收口）：Window named properties object 语义钉。named property 从
// globalThis own 数据属性迁入 WindowProperties 原型层（WebIDL §3.7.4）——链形、
// 描述符、遮蔽可见性、delete 双臂、gPN 排除、可枚举守恒、子 realm 链逐面钉死。
// Chrome 154 对照探针归档：diag/evidence/slice37/repro/（chrome-control.json）。
// https://webidl.spec.whatwg.org/#named-properties-object
// https://html.spec.whatwg.org/multipage/window-object.html#named-access-on-the-window-object

/// slice37 钉共用沙箱装配（同 s36_sandbox!）。
macro_rules! s37_sandbox {
    ($html:expr) => {{
        use std::sync::{Arc, Mutex};
        use zero_script_sandbox::{Sandbox, V8Sandbox};

        let mut sandbox = V8Sandbox::with_config(zero_script_sandbox::SandboxConfig {
            persistent_context: true,
            ..Default::default()
        })
        .unwrap();
        sandbox.execute(generate_js_dom_shim()).unwrap();
        let mutations = Arc::new(Mutex::new(Vec::<DomMutation>::new()));
        let dom_html = Arc::new(Mutex::new($html.to_string()));
        let page_url = Arc::new(Mutex::new("https://zero.test/s37".to_string()));
        let canvas_registry = Arc::new(Mutex::new(crate::js_dom_bridge::CanvasRegistry::new()));
        register_dom_callbacks(&mut sandbox, &mutations, &dom_html, &page_url, &canvas_registry, None);
        sandbox
    }};
}

// ①链形 + Window 构造器面：window → Window.prototype → WindowProperties(NPO) →
// EventTarget.prototype → Object.prototype；class string 双面（toString(window) =
// [object Window]、toString(NPO) = [object WindowProperties]——WebIDL §3.7.3 接口
// 对象 + §3.7.4 NPO [[PrototypeOf]] 站位）。WPT window-named-properties "Static id"
// / prototype.html "Window is not defined" 的结构根面。
#[test]
fn npo_chain_shape_s37() {
    let mut sandbox = s37_sandbox!("<html><body></body></html>");
    sandbox
        .execute(
            "var w37 = Object.getPrototypeOf(window);
             globalThis.__r_is_winproto = w37 === Window.prototype;
             var n37 = Object.getPrototypeOf(w37);
             globalThis.__r_npo_not_win = n37 !== window && n37 !== Object.prototype;
             globalThis.__r_npo_proto_et = Object.getPrototypeOf(n37) === EventTarget.prototype;
             globalThis.__r_et_proto_obj = Object.getPrototypeOf(EventTarget.prototype) === Object.prototype;
             globalThis.__r_win_ctor = window.constructor === Window;
             globalThis.__r_typeof_window_fn = typeof Window === 'function';
             globalThis.__r_tostr_win = Object.prototype.toString.call(window);
             globalThis.__r_tostr_npo = Object.prototype.toString.call(n37);
             var wd37 = Object.getOwnPropertyDescriptor(globalThis, 'Window');
             globalThis.__r_win_desc = wd37.writable + ',' + wd37.enumerable + ',' + wd37.configurable;",
        )
        .unwrap();
    assert_eq!(
        sandbox.execute("globalThis.__r_is_winproto").unwrap().value,
        "true",
        "window 的 [[Prototype]] 站 Window.prototype（WebIDL §3.7.3）"
    );
    assert_eq!(
        sandbox.execute("globalThis.__r_npo_not_win").unwrap().value,
        "true",
        "Window.prototype 之下是独立 NPO（非 window/非 Object.prototype）"
    );
    assert_eq!(
        sandbox.execute("globalThis.__r_npo_proto_et").unwrap().value,
        "true",
        "NPO [[Prototype]] = EventTarget.prototype（WebIDL §3.7.4 inherited proto）"
    );
    assert_eq!(
        sandbox.execute("globalThis.__r_et_proto_obj").unwrap().value,
        "true",
        "EventTarget.prototype 之下 Object.prototype（链闭合）"
    );
    assert_eq!(
        sandbox.execute("globalThis.__r_win_ctor").unwrap().value,
        "true",
        "window.constructor === Window（接口对象面）"
    );
    assert_eq!(
        sandbox.execute("globalThis.__r_typeof_window_fn").unwrap().value,
        "true",
        "typeof Window === 'function'（prototype.html 'Window is not defined' 根修）"
    );
    assert_eq!(
        sandbox.execute("globalThis.__r_tostr_win").unwrap().value,
        "[object Window]",
        "class string [object Window]"
    );
    assert_eq!(
        sandbox.execute("globalThis.__r_tostr_npo").unwrap().value,
        "[object WindowProperties]",
        "NPO class string [object WindowProperties]（WebIDL §3.7.4）"
    );
    assert_eq!(
        sandbox.execute("globalThis.__r_win_desc").unwrap().value,
        "true,false,true",
        "globalThis.Window 描述符 w/e/c = true/false/false+true（Chrome 同款）"
    );
}

// ②NPO 描述符 + gPN 排除：named prop 在 NPO 层 gsp = {w:true,e:false,c:true}、
// hasOwnProperty 真 而 getOwnPropertyNames 不含（值经 trap 合成，不落 target own）。
// WPT window-named-properties "Static id"/"duplicate property names" 取值面 + Chrome
// 探针 npoGpnHasBar=false 面。
#[test]
fn npo_descriptor_gpn_s37() {
    let mut sandbox = s37_sandbox!("<html><body><img name='np37' id='npi37'></body></html>");
    sandbox
        .execute(
            "var gsp37 = Object.getPrototypeOf(Object.getPrototypeOf(window));
             globalThis.__r_hasown = gsp37.hasOwnProperty('np37');
             var d37 = Object.getOwnPropertyDescriptor(gsp37, 'np37');
             globalThis.__r_desc = d37 === undefined ? 'none'
               : (d37.writable + ',' + d37.enumerable + ',' + d37.configurable);
             globalThis.__r_desc_val_img = d37 !== undefined && d37.value === document.getElementsByName('np37')[0];
             globalThis.__r_gpn_absent = Object.getOwnPropertyNames(gsp37).indexOf('np37') === -1;
             globalThis.__r_in_window = 'np37' in window;
             globalThis.__r_win_get = window.np37 === document.getElementsByName('np37')[0];
             var tt37 = Object.getOwnPropertyDescriptor(gsp37, Symbol.toStringTag);
             globalThis.__r_ttag = tt37 !== undefined && tt37.value === 'WindowProperties';",
        )
        .unwrap();
    assert_eq!(
        sandbox.execute("globalThis.__r_hasown").unwrap().value,
        "true",
        "NPO.hasOwnProperty(named) 真（own 观察面，Chrome 同款）"
    );
    assert_eq!(
        sandbox.execute("globalThis.__r_desc").unwrap().value,
        "true,false,true",
        "NPO gsp 描述符 = writable:true / enumerable:false / configurable:true"
    );
    assert_eq!(
        sandbox.execute("globalThis.__r_desc_val_img").unwrap().value,
        "true",
        "NPO gsp value = 命中元素本体"
    );
    assert_eq!(
        sandbox.execute("globalThis.__r_gpn_absent").unwrap().value,
        "true",
        "getOwnPropertyNames(NPO) 不含 named prop（Chrome 同款排除面）"
    );
    assert_eq!(
        sandbox.execute("globalThis.__r_in_window").unwrap().value,
        "true",
        "'np37' in window 经链可见"
    );
    assert_eq!(
        sandbox.execute("globalThis.__r_win_get").unwrap().value,
        "true",
        "window.np37 取值 = 元素本体"
    );
    assert_eq!(
        sandbox.execute("globalThis.__r_ttag").unwrap().value,
        "true",
        "NPO Symbol.toStringTag gsp = 'WindowProperties'"
    );
}

// ③遮蔽可见性（Chrome 实测裁定）：仅 NPO 之上（EventTarget.prototype →
// Object.prototype）own 属性隐名；window own expando 不隐、Window.prototype own
// 不隐（本面复测 expando 臂 + ET 臂 + 'constructor' 名臂——WPT prototype.html
// test 1/3/4 与 window-named-properties 'constructor' 面的钉化）。
#[test]
fn npo_shadow_visibility_s37() {
    let mut sandbox = s37_sandbox!(
        "<html><body><img name='sh37'><img name='hider37'><iframe name='constructor'></iframe></body></html>"
    );
    sandbox
        .execute(
            "var img37 = document.getElementsByName('sh37')[0];
             window.sh37 = 'expando';
             globalThis.__r_expando_wins = window.sh37 === 'expando';
             var gsp37 = Object.getPrototypeOf(Object.getPrototypeOf(window));
             globalThis.__r_npo_alive = Object.getOwnPropertyDescriptor(gsp37, 'sh37').value === img37;
             delete window.sh37;
             globalThis.__r_npo_back = window.sh37 === img37;
             Object.defineProperty(EventTarget.prototype, 'hider37',
               { value: 'et', writable: true, enumerable: false, configurable: true });
             globalThis.__r_et_hides = window.hider37 === 'et';
             globalThis.__r_et_gsp_none = Object.getOwnPropertyDescriptor(gsp37, 'hider37') === undefined;
             delete EventTarget.prototype.hider37;
             globalThis.__r_et_unhide = window.hider37 === document.getElementsByName('hider37')[0];
             globalThis.__r_ctor_not_img = window.constructor !== document.getElementsByName('constructor')[0]
               && window.constructor === Window;
             globalThis.__r_ctor_gsp_none = Object.getOwnPropertyDescriptor(gsp37, 'constructor') === undefined;",
        )
        .unwrap();
    assert_eq!(
        sandbox.execute("globalThis.__r_expando_wins").unwrap().value,
        "true",
        "window own expando 赋值胜出（ordinary own-first，Chrome 同款）"
    );
    assert_eq!(
        sandbox.execute("globalThis.__r_npo_alive").unwrap().value,
        "true",
        "own expando 不隐 NPO 属性（prototype.html test 1 面）"
    );
    assert_eq!(
        sandbox.execute("globalThis.__r_npo_back").unwrap().value,
        "true",
        "own expando 删除后回落 NPO 值"
    );
    assert_eq!(
        sandbox.execute("globalThis.__r_et_hides").unwrap().value,
        "true",
        "EventTarget.prototype own 隐同名 named prop（prototype.html test 3 面）"
    );
    assert_eq!(
        sandbox.execute("globalThis.__r_et_gsp_none").unwrap().value,
        "true",
        "隐名时 NPO gsp = undefined（可见性算法 2 步）"
    );
    assert_eq!(
        sandbox.execute("globalThis.__r_et_unhide").unwrap().value,
        "true",
        "ET own 移除后 named prop 复现（prototype.html test 4 面）"
    );
    assert_eq!(
        sandbox.execute("globalThis.__r_ctor_not_img").unwrap().value,
        "true",
        "'constructor' 名被 ET.prototype.constructor own 隐（window.constructor = Window）"
    );
    assert_eq!(
        sandbox.execute("globalThis.__r_ctor_gsp_none").unwrap().value,
        "true",
        "隐名 'constructor' 在 NPO 层 gsp = undefined（Chrome arb ctor.npoOwn=false）"
    );
}

// ④delete 双臂（WebIDL §3.7.4.3 [[Delete]]→false 的 JS 观察面）+ window 级复活
//（slice36 FIXME ⑥ 收口）：NPO 级 sloppy ret=false / strict TypeError（Chrome 探针
// s4 同款）；window 级 delete 不命中 own（named prop 已不在 globalThis own）→ 再读
// 经 NPO 复活（Chrome arb delWin 复活面；ret 值偏差=经链传播 false，manifest 申报）。
#[test]
fn npo_delete_faces_s37() {
    let mut sandbox = s37_sandbox!("<html><body><img name='del37'></body></html>");
    sandbox
        .execute(
            "var img37 = document.getElementsByName('del37')[0];
             var gsp37 = Object.getPrototypeOf(Object.getPrototypeOf(window));
             globalThis.__r_npo_sloppy = delete gsp37.del37;
             globalThis.__r_strict_threw = false;
             try { (function () { 'use strict'; delete gsp37.del37; })(); }
             catch (_e37) { globalThis.__r_strict_threw = true; }
             delete window.del37;
             globalThis.__r_win_resurrect = window.del37 === img37;
             globalThis.__r_own_absent = !Object.prototype.hasOwnProperty.call(globalThis, 'del37');",
        )
        .unwrap();
    assert_eq!(
        sandbox.execute("globalThis.__r_npo_sloppy").unwrap().value,
        "false",
        "NPO 级 sloppy delete ret=false（WebIDL [[Delete]]→false）"
    );
    assert_eq!(
        sandbox.execute("globalThis.__r_strict_threw").unwrap().value,
        "true",
        "NPO 级 strict delete TypeError（Chrome 探针 s4 同款）"
    );
    assert_eq!(
        sandbox.execute("globalThis.__r_win_resurrect").unwrap().value,
        "true",
        "window 级 delete 后再读复活（FIXME ⑥ 收口，Chrome 同款）"
    );
    assert_eq!(
        sandbox.execute("globalThis.__r_own_absent").unwrap().value,
        "true",
        "named prop 不在 globalThis own（NPO 化本量——反『own 安装面』回归）"
    );
}

// ⑤可枚举守恒（守恒钉，非 NPO 判别钉——实现为空亦绿，M1 red 实证；守护 slice36
// 747 基线不因 NPO 化引入可枚举泄漏）：named prop 与 NPO 化新增全局（__zwNPO/
// __zwNAGet/__zwNADelete/__zwNAOwnKeys）均不入 for-in(window)/Object.keys(window)；
// ET.prototype 三方法非可枚举（NPO 接线前重定义，for-in(window) 747 基线守恒的结构面）。
#[test]
fn npo_enumerable_faces_s37() {
    let mut sandbox = s37_sandbox!("<html><body><img name='en37'></body></html>");
    sandbox
        .execute(
            "var bad37 = [];
             for (var k37 in window) {
               if (k37 === 'en37' || k37 === '__zwNPO' || k37 === '__zwNAGet'
                 || k37 === '__zwNADelete' || k37 === '__zwNAOwnKeys') bad37.push(k37);
             }
             globalThis.__r_forin_bad = bad37.join(',');
             globalThis.__r_keys_absent = Object.keys(window).indexOf('en37') === -1;
             var et37 = ['addEventListener', 'removeEventListener', 'dispatchEvent'];
             var etBad37 = [];
             for (var i37 = 0; i37 < et37.length; i37++) {
               var ed37 = Object.getOwnPropertyDescriptor(EventTarget.prototype, et37[i37]);
               if (!ed37 || ed37.enumerable) etBad37.push(et37[i37]);
             }
             globalThis.__r_et_nonenum = etBad37.join(',');",
        )
        .unwrap();
    assert_eq!(
        sandbox.execute("globalThis.__r_forin_bad").unwrap().value,
        "",
        "for-in(window) 不暴露 named prop 与 NPO 内部全局（可枚举守恒）"
    );
    assert_eq!(
        sandbox.execute("globalThis.__r_keys_absent").unwrap().value,
        "true",
        "Object.keys(window) 不含 named prop（e:false）"
    );
    assert_eq!(
        sandbox.execute("globalThis.__r_et_nonenum").unwrap().value,
        "addEventListener,removeEventListener,dispatchEvent",
        "EventTarget.prototype 三方法 enumerable（WebIDL 原型操作 [[Enumerable]]:true，刀90 规范形开放——旧 enumerable:false 决策被 s10k100 审计推翻，钉过时订正循 r3046 先例；本钉 NPO named-prop 两断言面不变）"
    );
}

// ⑥子 realm 链（cross-global 面）：iframe contentWindow → childWinProto（own
// constructor=Window）→ childNPO（class string WindowProperties）→ 子帧 EventTarget.prototype
// → 子帧 Object.prototype——cross-global-npo.html 五层走查的结构钉。
#[test]
fn npo_child_realm_chain_s37() {
    let mut sandbox = s37_sandbox!("<html><body><iframe name='cw37'></iframe></body></html>");
    sandbox
        .execute(
            "var cw37 = document.getElementsByTagName('iframe')[0].contentWindow;
             globalThis.__r_main_sees = window.cw37 === cw37;
             var p1 = Object.getPrototypeOf(cw37);
             globalThis.__r_child_ctor = p1.constructor.name === 'Window';
             var p2 = Object.getPrototypeOf(p1);
             globalThis.__r_child_npo_str = Object.prototype.toString.call(p2);
             globalThis.__r_child_npo_et = Object.getPrototypeOf(p2) === cw37.EventTarget.prototype
               && Object.getPrototypeOf(p2) !== EventTarget.prototype;
             globalThis.__r_child_npo_not_main = p2 !== Object.getPrototypeOf(Object.getPrototypeOf(window));",
        )
        .unwrap();
    assert_eq!(
        sandbox.execute("globalThis.__r_main_sees").unwrap().value,
        "true",
        "主 window 经 NPO live 扫描见 iframe 名（值=contentWindow）"
    );
    assert_eq!(
        sandbox.execute("globalThis.__r_child_ctor").unwrap().value,
        "true",
        "child WindowProxy 的原型构造器名为 Window"
    );
    assert_eq!(
        sandbox.execute("globalThis.__r_child_npo_str").unwrap().value,
        "[object WindowProperties]",
        "child NPO class string（每子 realm 独立 NPO）"
    );
    assert_eq!(
        sandbox.execute("globalThis.__r_child_npo_et").unwrap().value,
        "true",
        "child NPO [[Prototype]] 使用自己的 EventTarget.prototype"
    );
    assert_eq!(
        sandbox.execute("globalThis.__r_child_npo_not_main").unwrap().value,
        "true",
        "child NPO ≠ 主 NPO（per-realm 实例）"
    );
}

// ── slice40（RP-3 残余池收口）：named access 残余面钉 ─────────────────────────────
// ①子树后代注销（缺陷修复钉）、⑤native 改值 kill-switch ON 臂（缺陷修复钉）、
// L36u 双账本删除条件对齐（缺陷修复钉）、②换文档重置 / shadow 排除 / iframe 名
// （规范行为锁面钉）。证据：diag/evidence/slice40/。
// https://html.spec.whatwg.org/multipage/window-object.html#named-access-on-the-window-object

// ①子树后代注销：parsed 子树内经 attr 面动态注册的后代随整树移除一并失格。spec
// named objects 限**当下 document tree**——元素断开连接即不再作为 named property
// 暴露。修前 remFlat 展开对 sel 父仅回落 pending 桶 added（R51c），parsed 后代不入
// flats → 名保持可解析至换代回收（slice36 缺陷轮 I-4）。对照形态（script 建的子树
// + 后代）经 _zwHCCollectSubtree 展开面天然覆盖，保持不回退。
#[test]
fn named_access_subtree_descendant_unregister_s40() {
    let mut sandbox = s37_sandbox!("<html><body><div id='w40'><img name='k40'></div></body></html>");
    sandbox
        .execute(
            "var w = document.getElementById('w40');
             var k = document.querySelector('img[name=\"k40\"]');
             k.setAttribute('name', 'k40d');
             globalThis.__r_dyn = String(window.k40d === k);
             document.body.removeChild(w);
             globalThis.__r_gone = String(!document.getElementById('w40'));
             globalThis.__r_after = String(typeof window.k40d === 'undefined');
             var outer = document.createElement('div');
             var inner = document.createElement('div');
             inner.setAttribute('id', 'i40');
             outer.appendChild(inner);
             document.body.appendChild(outer);
             globalThis.__r_ctl_before = String(window.i40 === inner);
             document.body.removeChild(outer);
             globalThis.__r_ctl_after = String(typeof window.i40 === 'undefined');",
        )
        .unwrap();
    assert_eq!(
        sandbox.execute("globalThis.__r_dyn").unwrap().value,
        "true",
        "后代经 attr 面动态注册（子树移除前可解析）"
    );
    assert_eq!(
        sandbox.execute("globalThis.__r_gone").unwrap().value,
        "true",
        "子树整体已离文档树"
    );
    assert_eq!(
        sandbox.execute("globalThis.__r_after").unwrap().value,
        "true",
        "子树移除后后代动态名失格（spec 断开连接即不再暴露；修前 stale 可解析至换代回收）"
    );
    assert_eq!(
        sandbox.execute("globalThis.__r_ctl_before").unwrap().value,
        "true",
        "对照形态：script 后代注册（remFlat 展开面天然覆盖）"
    );
    assert_eq!(
        sandbox.execute("globalThis.__r_ctl_after").unwrap().value,
        "true",
        "对照形态：script 子树移除注销不回退（_zwHCCollectSubtree 展开路径）"
    );
}

// ⑤native 改值 kill-switch ON 臂：`__zw_mo_notify_native` attributes 臂对 id/name
// 触发动态名重核（host 原生侧改名同代内生效；此前 attr 钩子仅 part04 JS 写路径，
// native 通知不触达动态名面）。kill-switch `ZW_MO_HOST_TRIGGER` 2026-09-12 起
// default ON（opt-out `=0`），native 通知是生产路径。钉经真实通知入口驱动：清全局
// 后仅靠 native attributes 通知恢复解析（JS attr 钩子不参与，唯一触发源 = ON 臂）。
#[test]
fn named_access_native_attr_sync_s40() {
    let mut sandbox = s37_sandbox!("<html><body><div id='n40'></div></body></html>");
    sandbox
        .execute(
            "var el = document.getElementById('n40');
             globalThis.__r_base = String(window.n40 === el);
             __zwNADelete('n40');
             globalThis.__r_cleared = String(typeof window.n40 === 'undefined');
             __zw_mo_notify_native('#n40', 'attributes', 'id', null, null, null, null, null);
             globalThis.__r_resync = String(window.n40 === el);",
        )
        .unwrap();
    assert_eq!(
        sandbox.execute("globalThis.__r_base").unwrap().value,
        "true",
        "基线：parsed id 名安装（静态安装面）"
    );
    assert_eq!(
        sandbox.execute("globalThis.__r_cleared").unwrap().value,
        "true",
        "全局清除后缺席（__zwNADelete 面，part35 s33 同款）"
    );
    assert_eq!(
        sandbox.execute("globalThis.__r_resync").unwrap().value,
        "true",
        "native attributes(id) 通知触发重核 → 名恢复解析（kill-switch ON 臂；修前通知不触达动态名面恒缺席）"
    );
}

// ⑥L36u 双账本删除条件对齐：`__zwNamedAccessInstalled` 登记语义 =「该名当前全局值
// 是本面安装」——元素失格注销即失效，与全局值是否被改写无关。修前删除被
// `gU36 === el` 守卫折叠：全局被改写时（quickjs 腿 b37u=globalThis 脚本可覆写；
// wired 腿以 backing 直写同构）L36u 残留 true 至换代回收，使回收臂多扫且脚本自有
// 元素 expando 有误删角。b37u（脚本自有值面）删除仍仅在 gU36 === el 时执行，
// 不碰脚本自有值。
#[test]
fn named_access_l36_ledger_delete_aligned_s40() {
    let mut sandbox = s37_sandbox!("<html><body></body></html>");
    sandbox
        .execute(
            "globalThis.__zwNamedAccessInstalled = {}; // 白盒构造 renderer 登记账本（引擎腿 worker 面缺席）
             var d = document.createElement('div');
             d.setAttribute('id', 'l40');
             document.body.appendChild(d);
             globalThis.__r_reg = String(globalThis.__zwNamedAccessInstalled.l40 === true);
             globalThis.__zwNPO.back.l40 = 'own40'; // 模拟「全局值已被改写」形态
             document.body.removeChild(d);
             globalThis.__r_dyn_cleared = String(Object.keys(globalThis.__zwNADynElsStore).indexOf('l40') < 0);
             globalThis.__r_l36_cleared = String(globalThis.__zwNamedAccessInstalled.l40 !== true);",
        )
        .unwrap();
    assert_eq!(
        sandbox.execute("globalThis.__r_reg").unwrap().value,
        "true",
        "动态注册入 L36u 登记账本"
    );
    assert_eq!(
        sandbox.execute("globalThis.__r_dyn_cleared").unwrap().value,
        "true",
        "元素离树后动态元素账本清除（既有口径不变）"
    );
    assert_eq!(
        sandbox.execute("globalThis.__r_l36_cleared").unwrap().value,
        "true",
        "改写形态下 L36u 同步删除（与 dyn 账本对齐；修前残留 true 至换代回收）"
    );
}

// ②shadow 排除（现状边界钉）：shadow 树内元素不入 named property 注册表——spec
// named objects 限 document tree，shadow 树不在其内。三面锁定：script 建元素挂入
// shadowRoot（childList 面）、shadow 内改 id（attr 面）、parsed 元素移入 shadow
//（离 light tree 即失格）。slice36 FIXME ③ 申报的理论暴露面（_zwDocContains36 JS 链
// 跨 shadow host）实测不成立——现状三面均不入册，spec 正确，钉常驻防回退。
#[test]
fn named_access_shadow_tree_excluded_s40() {
    let mut sandbox = s37_sandbox!("<html><body></body></html>");
    sandbox
        .execute(
            "var host = document.createElement('div');
             document.body.appendChild(host);
             var sr = host.attachShadow({ mode: 'open' });
             var s1 = document.createElement('div');
             s1.setAttribute('id', 'shx40');
             sr.appendChild(s1);
             globalThis.__r_append = String(typeof window.shx40 === 'undefined');
             s1.setAttribute('id', 'shy40');
             globalThis.__r_attr = String(typeof window.shy40 === 'undefined');
             var p = document.createElement('div');
             p.setAttribute('id', 'shz40');
             document.body.appendChild(p);
             globalThis.__r_move_before = String(window.shz40 === p);
             sr.appendChild(p);
             globalThis.__r_move_after = String(typeof window.shz40 === 'undefined');
             globalThis.__r_gebi = String(document.getElementById('shx40') === null);",
        )
        .unwrap();
    assert_eq!(
        sandbox.execute("globalThis.__r_append").unwrap().value,
        "true",
        "shadow 内 id 元素挂入 shadowRoot 不入册（childList 面）"
    );
    assert_eq!(
        sandbox.execute("globalThis.__r_attr").unwrap().value,
        "true",
        "shadow 内改 id 不入册（attr 面）"
    );
    assert_eq!(
        sandbox.execute("globalThis.__r_move_before").unwrap().value,
        "true",
        "基线：parsed 元素 light tree 内解析"
    );
    assert_eq!(
        sandbox.execute("globalThis.__r_move_after").unwrap().value,
        "true",
        "移入 shadow 即失格（离 light tree = 断开连接语义）"
    );
    assert_eq!(
        sandbox.execute("globalThis.__r_gebi").unwrap().value,
        "true",
        "getElementById 不达 shadow 内部（采集源结构性排除）"
    );
}

// ②iframe 名（现状边界钉，R139 委托通道 slice33 口径）：脚本动态创建 iframe 赋名
// 后，window.<名> 解析到 contentWindow（R139 委托 + NPO live 扫描），不入动态元素
// 面账本（slice33 缺陷轮 B-1：误收 iframe 会以元素先占名压制 R139「已占用名跳过」
// 守卫）。
#[test]
fn named_access_iframe_name_delegation_s40() {
    let mut sandbox = s37_sandbox!("<html><body></body></html>");
    sandbox
        .execute(
            "var f = document.createElement('iframe');
             f.setAttribute('name', 'ifd40');
             document.body.appendChild(f);
             globalThis.__r_not_elem = String(window.ifd40 !== f);
             globalThis.__r_is_cw = String(!!f.contentWindow && window.ifd40 === f.contentWindow);
             globalThis.__r_no_dyn = String(Object.keys(globalThis.__zwNADynElsStore).indexOf('ifd40') < 0);",
        )
        .unwrap();
    assert_eq!(
        sandbox.execute("globalThis.__r_not_elem").unwrap().value,
        "true",
        "iframe 名不解析到 iframe 元素（name 面不含 iframe）"
    );
    assert_eq!(
        sandbox.execute("globalThis.__r_is_cw").unwrap().value,
        "true",
        "iframe 名解析到 contentWindow（R139 委托通道，动态创建同享）"
    );
    assert_eq!(
        sandbox.execute("globalThis.__r_no_dyn").unwrap().value,
        "true",
        "iframe 名不入动态元素账本（slice33 B-1 口径）"
    );
}

// ②换文档重置（engine 面）：快照换代钩子清动态注册面 + 换代后注册面对新文档照常
// 工作（renderer 全链路钉 = renderer_js_worker_named_access_document_reset_s40）。
// 附申报（不修，超出本切片修复范围）：reset 以 `__zwNADynElsStore = {}` **替换对象**
// 清账本，而消费面闭包变量（part05 `_zwNADynEls`）持 eval 时点旧引用——替换对闭包
// 不生效，账本实际清空依赖本面注销路径（slice40 ①补偿扫补齐）与 renderer 回收臂；
// 语义面无观察差（动态名全局由 js_worker 按 L36 账本回收），留池后续收口。
#[test]
fn named_access_reset_registry_functional_s40() {
    let mut sandbox = s37_sandbox!("<html><body></body></html>");
    sandbox
        .execute(
            "var a = document.createElement('div');
             a.setAttribute('id', 'rz40');
             document.body.appendChild(a);
             globalThis.__r_pre = String(window.rz40 === a);
             __zw_reset_pending_state();
             __zw_reset_pending_state();
             globalThis.__r_store = String(Object.keys(globalThis.__zwNADynElsStore).length === 0);
             var b = document.createElement('div');
             b.setAttribute('id', 'rz40b');
             document.body.appendChild(b);
             globalThis.__r_post = String(window.rz40b === b);",
        )
        .unwrap();
    assert_eq!(
        sandbox.execute("globalThis.__r_pre").unwrap().value,
        "true",
        "换代前动态名解析（基线）"
    );
    assert_eq!(
        sandbox.execute("globalThis.__r_store").unwrap().value,
        "true",
        "快照换代钩子清动态注册面（__zwNADynElsStore 清空）"
    );
    assert_eq!(
        sandbox.execute("globalThis.__r_post").unwrap().value,
        "true",
        "换代后注册面对新文档照常工作（换文档不聋化）"
    );
}

// ⑦T79 零 named-iframe 快道三钉（OP-080 生产刀）：`__zwNPO.namedIfrCount` 三态
//（null=未播种快道不放行 / 0=全量枚举证零放行 / >0=慢路=现状语义）的可观测面。
// 落账三门（part06 install 探测标记 __zwNAInstallProbe、part05 枚举完整标志、文档
// 非空门）与增量挂点（_zwNPONoteIfr——attr/childList 双面）由 ⑦-1/2/3 逐面钉死；
// 修复史判别证据 run44-run46（install 相假证零固化致 s33 全盲、memo 槽原型假命中）。
// https://html.spec.whatwg.org/multipage/window-object.html#named-access-on-the-window-object

// ⑦-1 静态快照种子面：初始 HTML 含 named iframe → 首读慢路命中解析 + 播种 tally=1
//（>0 恒不放行）。install 相枚举因探测标记不落账（属性回调未注册时 getAttribute
// 恒空的假证零），页面相真枚举落账——run44 判别的回归钉。
#[test]
fn npo_fastpath_static_snapshot_seed_s41() {
    let mut sandbox = s37_sandbox!("<html><body><iframe name='sx41'></iframe></body></html>");
    sandbox
        .execute(
            "globalThis.__r_hit = typeof window.sx41 !== 'undefined';
             globalThis.__r_cnt = String(globalThis.__zwNPO && globalThis.__zwNPO.namedIfrCount);",
        )
        .unwrap();
    assert_eq!(
        sandbox.execute("globalThis.__r_hit").unwrap().value,
        "true",
        "静态快照 named iframe 首读解析（install 相假证零不固化，run44 回归）"
    );
    assert_eq!(
        sandbox.execute("globalThis.__r_cnt").unwrap().value,
        "1",
        "播种 tally=1（>0 快道永不放行，保守语义）"
    );
}

// ⑦-2 证零放行 + 动态插入即时解析：空文档枚举证零落账（0）→ 快道放行 miss 恒
// null（塌缩语义，run42 判别刀的前提态）；动态 appendChild named iframe 经
// _zwNPONoteIfr 增量（attr 面 + childList 面双挂点，只增不减）→ >0 后下次读走
// 慢路解析——快道不吞树插入的 named iframe。
#[test]
fn npo_fastpath_zero_seed_dynamic_iframe_visible_s41() {
    let mut sandbox = s37_sandbox!("<html><body></body></html>");
    sandbox
        .execute(
            "globalThis.__r_miss = typeof window.dx41 !== 'undefined';
             globalThis.__r_c0 = String(globalThis.__zwNPO && globalThis.__zwNPO.namedIfrCount);
             var f = document.createElement('iframe');
             f.setAttribute('name', 'dx41');
             document.body.appendChild(f);
             globalThis.__r_c1 = String(globalThis.__zwNPO && globalThis.__zwNPO.namedIfrCount > 0);
             globalThis.__r_hit = typeof window.dx41 !== 'undefined';",
        )
        .unwrap();
    assert_eq!(
        sandbox.execute("globalThis.__r_miss").unwrap().value,
        "false",
        "空文档 miss（证零读，快道放行前基线）"
    );
    assert_eq!(
        sandbox.execute("globalThis.__r_c0").unwrap().value,
        "0",
        "全量枚举证零落账（快道放行唯一来源）"
    );
    assert_eq!(
        sandbox.execute("globalThis.__r_c1").unwrap().value,
        "true",
        "动态插入 named iframe 增量计数（_zwNPONoteIfr 双挂点，只增不减）"
    );
    assert_eq!(
        sandbox.execute("globalThis.__r_hit").unwrap().value,
        "true",
        "证零后动态 named iframe 即时解析（增量破快道，不吞树插入）"
    );
}

// ⑦-3 reset 重播种面：证零后 `__zw_reset_pending_state`（js_worker SetDomSnapshot
// 生产链同款调用，apps/renderer/src/js_worker.rs:2223）置 null 回未播种态——快照
// 换代换入静态 named iframe 的重播种钩子；null 态 miss 读走真枚举回落账，动态
// 插入照常解析（换代不聋化）。
#[test]
fn npo_fastpath_reset_reseed_s41() {
    let mut sandbox = s37_sandbox!("<html><body></body></html>");
    sandbox
        .execute(
            "typeof window.rx41;
             globalThis.__r_c0 = String(globalThis.__zwNPO.namedIfrCount);
             __zw_reset_pending_state();
             globalThis.__r_c1 = String(globalThis.__zwNPO.namedIfrCount);
             typeof window.rx41;
             globalThis.__r_c2 = String(globalThis.__zwNPO.namedIfrCount === null || globalThis.__zwNPO.namedIfrCount === 0);
             var f = document.createElement('iframe');
             f.setAttribute('name', 'rx41');
             document.body.appendChild(f);
             globalThis.__r_hit = typeof window.rx41 !== 'undefined';")
        .unwrap();
    assert_eq!(
        sandbox.execute("globalThis.__r_c0").unwrap().value,
        "0",
        "证零基线（快道放行态）"
    );
    assert_eq!(
        sandbox.execute("globalThis.__r_c1").unwrap().value,
        "null",
        "reset 钩子置 null 回未播种态（换代重播种）"
    );
    assert_eq!(
        sandbox.execute("globalThis.__r_c2").unwrap().value,
        "true",
        "null 态 miss 读保持未播种或重新证零（不固化错值——虚 null 保守重试）"
    );
    assert_eq!(
        sandbox.execute("globalThis.__r_hit").unwrap().value,
        "true",
        "reset 后动态 named iframe 照常解析（换代不聋化）"
    );
}

// T79 F1 返修常驻钉（PR #310 双首轮 F1/DF-01）：get trap memo 对可变 function 面
// 的陈旧读回——on* handler 重指派、expando 函数覆盖/删除、CE 原型方法猴子补丁。
// memo 命中先于载体全部动态分支且 `__zwM` 槽无任何失效通道（全 shim 仅 part03 三
// 处读写），修复=动态面打禁缓存标（`_zwNoMemoMark` 栈式协议），接口合成函数 memo
// 收益保留。三钉均「变后回读」断言现值——「设后单读」不判别（R337 形态：派发走
// _listenerStore 直读，属性回读面零覆盖）。

/// on* handler 重指派回读：设 fn1→读→重设 fn2→再读须返 fn2（spec HTML webappapis
/// on-event handler IDL getter 返**当前** handler）。缺陷形态：首读 memo 化 fn1 后
/// 重指派读回 fn1。
#[test]
fn memo_on_handler_reassign_readback_s41() {
    let mut sandbox = s37_sandbox!("<html><body><div id=\"m1\"></div></body></html>");
    sandbox
        .execute(
            "var d = document.querySelector('#m1');\
             var f1 = function () { return 1; };\
             var f2 = function () { return 2; };\
             d.onclick = f1;\
             globalThis.__r_1 = d.onclick === f1;\
             d.onclick = f2;\
             globalThis.__r_2 = d.onclick === f2;\
             globalThis.__r_3 = d.onclick();",
        )
        .unwrap();
    assert_eq!(
        sandbox.execute("globalThis.__r_1").unwrap().value,
        "true",
        "首读返回当前 handler（set 存原始 fn，_onHandlers 读面基线）"
    );
    assert_eq!(
        sandbox.execute("globalThis.__r_2").unwrap().value,
        "true",
        "重设后再读返回新 handler（memo 不得钉死 fn1——DF-01 A 路）"
    );
    assert_eq!(
        sandbox.execute("globalThis.__r_3").unwrap().value,
        "2",
        "回读 handler 调用行为随重设更新（读回再调用面）"
    );
}

/// expando 函数覆盖+删除回读：d.cbfn=f1→读→覆盖 f2→读返 f2；delete→读返
/// undefined（R3042 expando 语义 + set generic fallthrough/deleteProperty ② 臂——
/// deleteProperty 当初修 WPT new-name 的语义经 memo 对 function 值复活）。
#[test]
fn memo_expando_fn_reassign_delete_readback_s41() {
    let mut sandbox = s37_sandbox!("<html><body><div id=\"m2\"></div></body></html>");
    sandbox
        .execute(
            "var d = document.querySelector('#m2');\
             var f1 = function () { return 1; };\
             var f2 = function () { return 2; };\
             d.cbfn = f1;\
             globalThis.__r_1 = d.cbfn === f1;\
             d.cbfn = f2;\
             globalThis.__r_2 = d.cbfn === f2;\
             delete d.cbfn;\
             globalThis.__r_3 = d.cbfn === undefined;\
             globalThis.__r_memo_kept = d.appendChild === d.appendChild;",
        )
        .unwrap();
    assert_eq!(
        sandbox.execute("globalThis.__r_1").unwrap().value,
        "true",
        "expando 函数首读返回存储值（R3042 基线）"
    );
    assert_eq!(
        sandbox.execute("globalThis.__r_2").unwrap().value,
        "true",
        "覆盖后再读返回新值（memo 不得钉死 f1——DF-01 B 路）"
    );
    assert_eq!(
        sandbox.execute("globalThis.__r_3").unwrap().value,
        "true",
        "删除后再读 undefined（memo 不得复活已删值——DF-01 C 路）"
    );
    assert_eq!(
        sandbox.execute("globalThis.__r_memo_kept").unwrap().value,
        "true",
        "接口合成函数 memo 收益保留（append 身份稳定面不受返修影响）"
    );
}

/// CE 原型方法猴子补丁回读：define→实例读方法（R93 原型走查命中）→补丁
/// prototype.method→再读须返新函数（live 原型链——R93 修 `el.bump is not a
/// function` 的本语义即沿链取当前值）。缺陷形态：首读 memo 化后补丁读回旧方法。
#[test]
fn memo_ce_proto_monkey_patch_readback_s41() {
    let mut sandbox = s37_sandbox!("<html><body></body></html>");
    sandbox
        .execute(
            "class MpCE extends HTMLElement { bump() { return 1; } }\
             customElements.define('mp-ce-s41', MpCE);\
             var d = document.createElement('mp-ce-s41');\
             document.body.appendChild(d);\
             var orig = d.bump;\
             globalThis.__r_1 = typeof orig === 'function' && orig === MpCE.prototype.bump;\
             var f2 = function () { return 2; };\
             MpCE.prototype.bump = f2;\
             globalThis.__r_2 = d.bump === f2;\
             globalThis.__r_3 = d.bump();",
        )
        .unwrap();
    assert_eq!(
        sandbox.execute("globalThis.__r_1").unwrap().value,
        "true",
        "实例方法沿原型链解析到用户类方法（R93 基线）"
    );
    assert_eq!(
        sandbox.execute("globalThis.__r_2").unwrap().value,
        "true",
        "原型补丁后实例读新方法（memo 不得钉死旧方法——DF-01 CE 变体）"
    );
    assert_eq!(
        sandbox.execute("globalThis.__r_3").unwrap().value,
        "2",
        "补丁后调用行为随补丁更新（live 原型链面）"
    );
}

/// CE 原型 accessor（响应式 prop）换值回读：defineProperty get/set 装用户类
/// prototype 首层（lit createProperty 形态）——设 callback fn1→读（R98 accessor
/// getter 派发 part03）→经 live setter 换 fn2→再读须返 fn2。缺陷形态（OP-086
/// RC-01）：R98 get 侧派发产物 memo 钉死旧值；方法简写钉走 R93 data 面，本钉
/// 专覆盖 accessor 面（R98 臂先于 R93 走查执行）。
#[test]
fn memo_ce_accessor_reactive_prop_readback_s41() {
    let mut sandbox = s37_sandbox!("<html><body></body></html>");
    sandbox
        .execute(
            "class AccCE extends HTMLElement {}\
             Object.defineProperty(AccCE.prototype, 'onstep', {\
               get: function () { return this.__accStore; },\
               set: function (v) { this.__accStore = v; }\
             });\
             customElements.define('acc-ce-s41', AccCE);\
             var d = document.createElement('acc-ce-s41');\
             document.body.appendChild(d);\
             var f1 = function () { return 1; };\
             var f2 = function () { return 2; };\
             d.onstep = f1;\
             globalThis.__r_1 = d.onstep === f1;\
             d.onstep = f2;\
             globalThis.__r_2 = d.onstep === f2;\
             globalThis.__r_3 = d.onstep();",
        )
        .unwrap();
    assert_eq!(
        sandbox.execute("globalThis.__r_1").unwrap().value,
        "true",
        "CE accessor 首读返回当前值（R98 accessor 派发基线）"
    );
    assert_eq!(
        sandbox.execute("globalThis.__r_2").unwrap().value,
        "true",
        "live setter 换值后再读返回新值（memo 不得钉死 fn1——RC-01）"
    );
    assert_eq!(
        sandbox.execute("globalThis.__r_3").unwrap().value,
        "2",
        "换值后调用行为随更新（accessor 读回再调用面）"
    );
}

/// FORM 元素 expando 函数覆盖+删除回读：FORM named-first 块（part03，先于已标
/// R3042 臂执行）② own expando 臂读同一 _expando 存值——f.cbfn=f1→读→覆盖
/// f2→读返 f2；delete→读返 undefined。缺陷形态（OP-086 RC-02）：FORM 上
/// expando function 被 memo 化后覆盖/删除读回陈旧值。prop 取非具名集合成员
///（③ 具名门只挡 named/index 臂，② 对全部 prop 开放）。
#[test]
fn memo_form_expando_fn_reassign_delete_readback_s41() {
    let mut sandbox = s37_sandbox!("<html><body></body></html>");
    sandbox
        .execute(
            "var f = document.createElement('form');\
             document.body.appendChild(f);\
             var f1 = function () { return 1; };\
             var f2 = function () { return 2; };\
             f.cbfn = f1;\
             globalThis.__r_1 = f.cbfn === f1;\
             f.cbfn = f2;\
             globalThis.__r_2 = f.cbfn === f2;\
             delete f.cbfn;\
             globalThis.__r_3 = f.cbfn === undefined;",
        )
        .unwrap();
    assert_eq!(
        sandbox.execute("globalThis.__r_1").unwrap().value,
        "true",
        "FORM expando 函数首读返回存储值（named-first ② 臂基线）"
    );
    assert_eq!(
        sandbox.execute("globalThis.__r_2").unwrap().value,
        "true",
        "覆盖后再读返回新值（memo 不得钉死 f1——RC-02②）"
    );
    assert_eq!(
        sandbox.execute("globalThis.__r_3").unwrap().value,
        "true",
        "删除后再读 undefined（memo 不得复活已删值——RC-02②）"
    );
}

/// 非反射 tag 的 target expando 函数换值回读：div.target=f1→读（reflected-
/// 'target' expando 臂 part04 读 _expando）→覆盖 f2→再读须返 fn2。缺陷形态
///（OP-086 RC-03）：target 臂产物 memo 钉死旧值（反射 tag a/area/form/link/base
/// 不经此臂，面=非反射元素单 prop）。删除腿按刀175 修正语义断言（钉翻转——
/// 旧 carrier 形「miss 回落 target 属性读空串」是 FLAT 未门控反射的产物，
/// real browser 非反射 tag `.target` 无 IDL 属性，expando 删除后应 undefined；
/// wptfyi-html disabled-elements event-propagate-disabled-keyboard 语料
/// `firstElementChild ?? element.target ?? element` 链 '' 非 nullish 不穿透
/// 24F 根修）。
#[test]
fn memo_target_expando_fn_reassign_readback_s41() {
    let mut sandbox = s37_sandbox!("<html><body></body></html>");
    sandbox
        .execute(
            "var d = document.createElement('div');\
             document.body.appendChild(d);\
             var f1 = function () { return 1; };\
             var f2 = function () { return 2; };\
             d.target = f1;\
             globalThis.__r_1 = d.target === f1;\
             d.target = f2;\
             globalThis.__r_2 = d.target === f2;\
             delete d.target;\
             globalThis.__r_3 = d.target === undefined;",
        )
        .unwrap();
    assert_eq!(
        sandbox.execute("globalThis.__r_1").unwrap().value,
        "true",
        "非反射 tag target expando 首读返回存储值（target 臂基线）"
    );
    assert_eq!(
        sandbox.execute("globalThis.__r_2").unwrap().value,
        "true",
        "覆盖后再读返回新值（memo 不得钉死 f1——RC-03）"
    );
    assert_eq!(
        sandbox.execute("globalThis.__r_3").unwrap().value,
        "true",
        "删除后返 undefined（memo 不得复活已删值——RC-03；刀175 钉翻转：非反射 tag 无 target IDL，expando miss 不回落属性读）"
    );
}

/// INPUT type 变异变体回读（正向翻转，OP-089 RC-04）：text→setSelectionRange 工作变体
/// 读+调、number→stepUp 可步进变体读+调、text+readonly→showPicker「not mutable」抛错
/// 门——三面首读后 type 翻转为 'button'，再读调用须随新类型（调用面 throw 反转 /
/// readonly 适用表不冻结）。缺陷形态：READ 时变体选择/闭包冻结产物 memo 钉死旧变体。
#[test]
fn memo_input_type_flip_variants_readback_s41() {
    let mut sandbox = s37_sandbox!("<html><body></body></html>");
    sandbox
        .execute(
            "var a = document.createElement('input');\
             a.setAttribute('type', 'text');\
             document.body.appendChild(a);\
             a.setSelectionRange(0, 1);\
             a.setAttribute('type', 'button');\
             var c1 = null;\
             try { a.setSelectionRange(0, 1); } catch (e) { c1 = e.name; }\
             globalThis.__r_1 = c1;\
             var b = document.createElement('input');\
             b.setAttribute('type', 'number');\
             b.setAttribute('value', '5');\
             document.body.appendChild(b);\
             globalThis.__r_2 = typeof b.stepUp;\
             b.stepUp();\
             var c3 = null;\
             try { b.stepUp(); } catch (e) { c3 = e.name; }\
             globalThis.__r_3 = c3 === null;\
             b.setAttribute('type', 'button');\
             var c4 = null;\
             try { b.stepUp(); } catch (e) { c4 = e.name; }\
             globalThis.__r_4 = c4;\
             var c = document.createElement('input');\
             c.setAttribute('type', 'text');\
             c.setAttribute('readonly', 'readonly');\
             document.body.appendChild(c);\
             var c5 = null;\
             try { c.showPicker(); } catch (e) { c5 = e.name; }\
             globalThis.__r_5 = c5;\
             c.setAttribute('type', 'button');\
             var c6 = null;\
             try { c.showPicker(); } catch (e) { c6 = e.name; }\
             globalThis.__r_6 = c6;",
        )
        .unwrap();
    assert_eq!(
        sandbox.execute("globalThis.__r_1").unwrap().value,
        "InvalidStateError",
        "type=button 后 setSelectionRange 调用抛 InvalidStateError（memo 不得钉死 text 工作变体——RC-04）"
    );
    assert_eq!(
        sandbox.execute("globalThis.__r_2").unwrap().value,
        "function",
        "number 型 stepUp 可步进变体基线"
    );
    assert_eq!(
        sandbox.execute("globalThis.__r_3").unwrap().value,
        "true",
        "number 型 stepUp 调用不抛基线"
    );
    assert_eq!(
        sandbox.execute("globalThis.__r_4").unwrap().value,
        "InvalidStateError",
        "type=button 后 stepUp 抛 InvalidStateError（闭包冻结 type 域不得陈旧——RC-04）"
    );
    assert_eq!(
        sandbox.execute("globalThis.__r_5").unwrap().value,
        "InvalidStateError",
        "text+readonly 型 showPicker「not mutable」抛错门基线"
    );
    assert_eq!(
        sandbox.execute("globalThis.__r_6").unwrap().value,
        "NotAllowedError",
        "type=button 后 readonly 不适用跌落 gesture 门（readonly 适用表不得冻结——RC-04）"
    );
}

/// INPUT type 反转变体回读（OP-089 RC-04，setRangeText 面）：type=button 首读恒抛
/// 变体→type='text' 后再读调用须不抛。缺陷形态：memo 钉死恒抛变体，翻回文本后
/// 正常编辑面失效。
#[test]
fn memo_input_type_flip_setrangetext_reverse_s41() {
    let mut sandbox = s37_sandbox!("<html><body></body></html>");
    sandbox
        .execute(
            "var d = document.createElement('input');\
             d.setAttribute('type', 'button');\
             document.body.appendChild(d);\
             var c1 = null;\
             try { d.setRangeText('x'); } catch (e) { c1 = e.name; }\
             globalThis.__r_1 = c1;\
             d.setAttribute('type', 'text');\
             var c2 = null;\
             try { d.setRangeText('y'); } catch (e) { c2 = e.name; }\
             globalThis.__r_2 = c2 === null;",
        )
        .unwrap();
    assert_eq!(
        sandbox.execute("globalThis.__r_1").unwrap().value,
        "InvalidStateError",
        "button 型 setRangeText 恒抛变体基线"
    );
    assert_eq!(
        sandbox.execute("globalThis.__r_2").unwrap().value,
        "true",
        "翻回 text 后调用不抛（memo 不得钉死恒抛变体——RC-04）"
    );
}

// 刀91（wptfyi-dom DC-2，2026-11-30）：Node readonly attr 11 个规范形结构钉——
// idlharness do_interface_attribute_asserts 断言链四层（enumerable:true／readonly
// 成员 desc.set === undefined／get.name === 'get X'／desc.get.call({}) throw
// TypeError）＋写点迁移后实例树行为（parentNode/ownerDocument/childNodes 经
// _zwK91Set 落 own 槽读回恒等）。WPT Node-interface 池的结构根面。
#[test]
fn node_readonly_attr_spec_form_k91() {
    let mut sandbox = s37_sandbox!("<html><body><div id='k91d'></div></body></html>");
    sandbox
        .execute(
            "var k91a = ['nodeType','nodeName','baseURI','ownerDocument','parentNode',
               'parentElement','childNodes','firstChild','lastChild','previousSibling','nextSibling'];
             globalThis.__k91_enum = k91a.every(function (n) {
               return Object.getOwnPropertyDescriptor(Node.prototype, n).enumerable === true; });
             globalThis.__k91_setundef = k91a.every(function (n) {
               return Object.getOwnPropertyDescriptor(Node.prototype, n).set === undefined; });
             globalThis.__k91_gname = Object.getOwnPropertyDescriptor(Node.prototype, 'nodeType').get.name === 'get nodeType';
             var k91threw = false;
             try { Object.getOwnPropertyDescriptor(Node.prototype, 'nodeType').get.call({}); }
             catch (e) { k91threw = e instanceof TypeError; }
             globalThis.__k91_throw = k91threw;
             var k91d = document.getElementById('k91d');
             globalThis.__k91_read = k91d.nodeType === 1 && k91d.nodeName === 'DIV';
             document.body.appendChild(k91d);
             globalThis.__k91_tree = k91d.parentNode === document.body
               && k91d.ownerDocument === document
               && document.body.childNodes.indexOf(k91d) >= 0;
             globalThis.__k91_ownenum = Object.keys(k91d).indexOf('nodeType') < 0;
             // 纯 JS 面实例（XML 文档节点走 _zwXmlNode 构造器→_zwK91Set 落槽）own 槽
             // enumerable:true 进 keys；普通 HTML 元素 nodeType 是引擎 native 注入面
             //（非 own 可枚举，基线行为如此），keys 不含＝保形非回归。
             var k91xd = new DOMParser().parseFromString('<x/>', 'application/xml').documentElement;
             globalThis.__k91_xmlown = k91xd.nodeType === 1
               && Object.keys(k91xd).indexOf('nodeType') >= 0
               && Object.getOwnPropertyDescriptor(k91xd, 'nodeType').writable === true;"
        )
        .unwrap();
    assert_eq!(
        sandbox.execute("globalThis.__k91_enum").unwrap().value,
        "true",
        "Node readonly attr 11 个 enumerable:true（WebIDL 属性规范形，刀91）"
    );
    assert_eq!(
        sandbox.execute("globalThis.__k91_setundef").unwrap().value,
        "true",
        "readonly 成员 desc.set === undefined（idlharness 硬比较，写点全谱迁移 _zwK91Set 配套）"
    );
    assert_eq!(
        sandbox.execute("globalThis.__k91_gname").unwrap().value,
        "true",
        "getter 具名 'get X'（idlharness get.name 断言层）"
    );
    assert_eq!(
        sandbox.execute("globalThis.__k91_throw").unwrap().value,
        "true",
        "desc.get.call(非节点对象) throw TypeError（nodeType 槽弱品牌守卫，90-C 同形）"
    );
    assert_eq!(
        sandbox.execute("globalThis.__k91_read").unwrap().value,
        "true",
        "实例读行为恒等（nodeType/nodeName 经包壳 getter 委托原实现）"
    );
    assert_eq!(
        sandbox.execute("globalThis.__k91_tree").unwrap().value,
        "true",
        "树操作写点迁移后行为恒等（appendChild 的 parentNode/ownerDocument/childNodes _zwK91Set 落槽）"
    );
    assert_eq!(
        sandbox.execute("globalThis.__k91_ownenum").unwrap().value,
        "true",
        "HTML 元素 own 面 native 遮蔽保形（keys 不含 nodeType＝引擎 native 注入面非 own 可枚举，基线行为）"
    );
    assert_eq!(
        sandbox.execute("globalThis.__k91_xmlown").unwrap().value,
        "true",
        "纯 JS 面实例（XML 节点 _zwXmlNode→_zwK91Set）own 槽 enumerable:true＋writable 保形（_k80Slot 同描述符）"
    );
}
