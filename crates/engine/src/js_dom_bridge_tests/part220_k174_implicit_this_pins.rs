// 刀174 常驻钉测（2026-12-04，wptfyi-dom）：window [Global] 成员品牌门——WPT
// webidl/ecmascript-binding/global-object-implicit-this-value.any 7F 面 4F 翻面
//（cross-realm 5F 另刀 k175、document.all 3F 需引擎 DDA）：
// ① origin [Replaceable] accessor 化（part17 k174 尾块）——get+set 恒 accessor、
//   set null/undefined this sloppy 装箱落全局槽、不兼容 this getter/setter 均
//   TypeError（attribute-getter step 1.1.2.1 / attribute-setter step 4.5.1）、
//   enumerable+configurable 保持（[Replaceable] 同形）；
// ② window onX accessor 品牌门（part06 _defineWinOnHandler）——get/set 不兼容
//   this（裸对象/Object.create(globalThis) 派生/Proxy(globalThis) receiver 往返/
//   Reflect.set 显式 receiver）→ TypeError，null/undefined → 隐式全局保持注册；
// ③ 操作品牌门（part01 setInterval/clearTimeout＋part01b btoa）——不兼容 this
//   TypeError、null 装箱放行（create-operation-function step 2.1.2.1）；
// ④ EventTarget 方法品牌门（part16 k90 _k90BrandT 既有门＋part05 刀74 品牌门
//   补面）——裸对象（k90 恒 throw）/Proxy(globalThis) receiver 往返（'location'
//   in 转发判别）/globalThis 派生链（isPrototypeOf 判别）→ TypeError；真 ET
//   实例（构造期槽）与 window（identity 臂）行为恒等；window 方法与
//   EventTarget.prototype 方法函数同一（刀67 identity 面不回退）；侧表 ET 实现
//   （TextTrackList/Cue 经 _zwEnsureEventTarget，englib m3xxi/m3xii 钉面）零回退。
// 沙箱须 register_dom_callbacks 宿主回调（part07 同款）。
// https://webidl.spec.whatwg.org/#dfn-attribute-getter
// https://webidl.spec.whatwg.org/#dfn-attribute-setter
// https://webidl.spec.whatwg.org/#dfn-create-operation-function
// https://webidl.spec.whatwg.org/#Replaceable

#[test]
fn test_implicit_this_k174_pins() {
    use std::sync::{Arc, Mutex};
    use zero_script_sandbox::{Sandbox, V8Sandbox};
    let config = zero_script_sandbox::SandboxConfig {
        persistent_context: true,
        ..Default::default()
    };
    let mut sandbox = V8Sandbox::with_config(config).unwrap();
    sandbox.execute(crate::js_dom_bridge::generate_js_dom_shim()).unwrap();
    let mutations: Arc<Mutex<Vec<DomMutation>>> = Arc::new(Mutex::new(vec![]));
    let dom_html: Arc<Mutex<String>> = Arc::new(Mutex::new("<html><body></body></html>".to_string()));
    let page_url: Arc<Mutex<String>> = Arc::new(Mutex::new("about:blank".to_string()));
    let canvas_registry: std::sync::Arc<std::sync::Mutex<crate::js_dom_bridge::CanvasRegistry>> =
        std::sync::Arc::new(std::sync::Mutex::new(crate::js_dom_bridge::CanvasRegistry::new()));
    register_dom_callbacks(&mut sandbox, &mutations, &dom_html, &page_url, &canvas_registry, None);

    sandbox
        .execute(
            r#"
      var _k174 = {};
      function _t(f) { try { f(); return 'no-throw'; }
        catch (e) { return (e && e.constructor) ? e.constructor.name : 'throw'; } }
      // ① origin accessor 面＋行为
      var _oDesc = Object.getOwnPropertyDescriptor(globalThis, 'origin');
      _k174['originDesc'] = (_oDesc && typeof _oDesc.get === 'function' && typeof _oDesc.set === 'function') ? 'get+set' : 'absent';
      _k174['originCfg'] = (_oDesc && _oDesc.configurable && _oDesc.enumerable) ? 'ce' : 'other';
      _k174['originGetNames'] = (_oDesc ? _oDesc.get.name : '?') + '|' + (_oDesc ? _oDesc.set.name : '?');
      _k174['originSetLen'] = _oDesc ? _oDesc.set.length : -1;
      _k174['originGetDynamic'] = typeof globalThis.origin;
      _k174['originGetNull'] = typeof _oDesc.get.call(null);
      _k174['originGetDerived'] = _t(function () { void Object.create(globalThis).origin; });
      _k174['originReflectGet'] = _t(function () { Reflect.get(globalThis, 'origin', {}); });
      _k174['originSetDerived'] = _t(function () { Object.create(globalThis).origin = 'x'; });
      _oDesc.set.call(null, 'https://pin.example/');
      _k174['originSetNull'] = String(globalThis.origin);
      // ② onX accessor 品牌门（onerror 代表族——同一 _defineWinOnHandler 装置）
      var _eDesc = Object.getOwnPropertyDescriptor(globalThis, 'onerror');
      _k174['onErrDesc'] = (_eDesc && typeof _eDesc.get === 'function' && typeof _eDesc.set === 'function') ? 'get+set' : 'absent';
      _k174['onErrGetNull'] = typeof _eDesc.get.call(null);
      _k174['onErrGetWrong'] = _t(function () { void _eDesc.get.call({}); });
      _k174['onErrSetWrong'] = _t(function () { _eDesc.set.call({}, function () {}); });
      _eDesc.set.call(null, function () {});
      _k174['onErrSetNull'] = typeof globalThis.onerror;
      globalThis.onerror = function () {};
      _k174['onErrSetSelf'] = typeof globalThis.onerror;
      _k174['onErrProxy'] = _t(function () { void new Proxy(globalThis, {}).onerror; });
      _k174['onErrDerived'] = _t(function () { Object.create(globalThis).onoffline = function () {}; });
      _k174['onOffReflectSet'] = _t(function () { Reflect.set(globalThis, 'onoffline', function () {}, {}); });
      // ③ 操作品牌门
      _k174['siDerived'] = _t(function () { Object.create(globalThis).setInterval(function () {}); });
      _k174['ctWrong'] = _t(function () { globalThis.clearTimeout.call({}, 1); });
      _k174['ctNull'] = (function () { globalThis.clearTimeout.call(null, 12345); return 'ok'; })();
      _k174['btoaWrong'] = _t(function () { Reflect.apply(globalThis.btoa, {}, ['']); });
      _k174['btoaDerived'] = _t(function () { Object.create(globalThis).btoa('x'); });
      _k174['btoaOk'] = globalThis.btoa('');
      // ④ ET 方法 generic 臂前置门＋identity 面
      var _etp = globalThis.EventTarget.prototype;
      _k174['etIdentity'] = String(globalThis.addEventListener === _etp.addEventListener);
      _k174['etProxyRem'] = _t(function () { new Proxy(globalThis, {}).removeEventListener('x', function () {}); });
      _k174['etDerivedAdd'] = _t(function () { Object.create(globalThis).addEventListener('x', function () {}); });
      _k174['etPlainObj'] = _t(function () { _etp.removeEventListener.call({}, 'x', function () {}); });
      _k174['etSelfRem'] = (function () { globalThis.removeEventListener('zz-k174', function () {}); return 'ok'; })();
      _k174['etWinProtoRem'] = (function () { _etp.removeEventListener.call(globalThis, 'zz-k174', function () {}); return 'ok'; })();
      var _et = new globalThis.EventTarget(); var _hit = 0;
      _et.addEventListener('k174', function () { _hit++; });
      _et.dispatchEvent(new globalThis.Event('k174'));
      _k174['etReal'] = String(_hit);
      globalThis.__k174 = JSON.stringify(_k174);
"#,
        )
        .unwrap();
    let raw = sandbox.execute("globalThis.__k174").unwrap().value;
    assert!(
        raw.contains("\"originDesc\":\"get+set\"") && raw.contains("\"originCfg\":\"ce\""),
        "origin 必须 get+set accessor 且 enumerable+configurable（[Replaceable] 同形；旧 data 属性＝setter-throws/setter-null 两面根因）：{}",
        raw
    );
    assert!(
        raw.contains("\"originGetNames\":\"get origin|set origin\"") && raw.contains("\"originSetLen\":1"),
        "origin accessor 函数名 get origin/set origin、set.length 1（idlharness 记账面）：{}",
        raw
    );
    assert!(
        raw.contains("\"originGetDynamic\":\"string\"") && raw.contains("\"originGetNull\":\"string\""),
        "origin get 自身与 null this（sloppy 装箱）面恒等：{}", raw
    );
    assert!(
        raw.contains("\"originGetDerived\":\"TypeError\"") && raw.contains("\"originReflectGet\":\"TypeError\"")
            && raw.contains("\"originSetDerived\":\"TypeError\""),
        "origin getter/setter 不兼容 this → TypeError（getter step 1.1.2.1 / setter step 4.5.1）：{}",
        raw
    );
    assert!(
        raw.contains("\"originSetNull\":\"https://pin.example/\""),
        "origin set null this sloppy 装箱落全局（setter-null-undef 面恒等；旧 set 缺失→'Cannot read call'＝F 根因）：{}",
        raw
    );
    assert!(
        raw.contains("\"onErrDesc\":\"get+set\"") && raw.contains("\"onErrGetNull\":\"object\"")
            && raw.contains("\"onErrSetNull\":\"function\"") && raw.contains("\"onErrSetSelf\":\"function\""),
        "onerror get+set accessor 且 null/自身 this 面（getter-null/setter-null-undef 恒等）：{}",
        raw
    );
    assert!(
        raw.contains("\"onErrGetWrong\":\"TypeError\"") && raw.contains("\"onErrSetWrong\":\"TypeError\"")
            && raw.contains("\"onErrProxy\":\"TypeError\"") && raw.contains("\"onErrDerived\":\"TypeError\"")
            && raw.contains("\"onOffReflectSet\":\"TypeError\""),
        "onX getter/setter 不兼容 this（裸对象/派生/Proxy 往返/Reflect.set receiver）→ TypeError（getter-throws/setter-throws 翻面）：{}",
        raw
    );
    assert!(
        raw.contains("\"siDerived\":\"TypeError\"") && raw.contains("\"ctWrong\":\"TypeError\"")
            && raw.contains("\"ctNull\":\"ok\"") && raw.contains("\"btoaWrong\":\"TypeError\"")
            && raw.contains("\"btoaDerived\":\"TypeError\"") && raw.contains("\"btoaOk\":\"\""),
        "操作门 setInterval/clearTimeout/btoa 不兼容 this → TypeError、null 装箱放行、btoa 正常面恒等（operation-throws 翻面）：{}",
        raw
    );
    assert!(
        raw.contains("\"etIdentity\":\"true\""),
        "window.addEventListener 与 EventTarget.prototype.addEventListener 函数同一（刀67 identity 面不回退）：{}",
        raw
    );
    assert!(
        raw.contains("\"etProxyRem\":\"TypeError\"") && raw.contains("\"etDerivedAdd\":\"TypeError\"")
            && raw.contains("\"etPlainObj\":\"TypeError\""),
        "ET 方法对 window 派生/往返/裸对象接收者 → TypeError（裸对象面＝part16 k90 _k90BrandT 既有门；派生/往返面＝part05 刀74 品牌门；侧表 ET 实现 TextTrackList/Cue 零回退）：{}",
        raw
    );
    assert!(
        raw.contains("\"etSelfRem\":\"ok\"") && raw.contains("\"etWinProtoRem\":\"ok\"")
            && raw.contains("\"etReal\":\"1\""),
        "window 自身/显式 globalThis 接收者与真 ET 实例行为恒等（add+dispatch 命中）：{}",
        raw
    );
}
