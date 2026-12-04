// 刀175 常驻钉测（2026-12-04，wptfyi-dom）：frame win [Global] 成员品牌门＋
// per-frame implicit-this——WPT webidl/ecmascript-binding/
// global-object-implicit-this-value-cross-realm 5F 翻面（k174 主窗刀的 cross-realm
// 挂账）：① 帧成员 accessor 化＋品牌门（window/history/screen/status/parent/
// location/self——attribute-getter step 1.1.2.1 / attribute-setter step 4.5.1，
// 不兼容 this → TypeError；[Replaceable] self/parent setter 在归一 receiver 建
// 数据属性）；② per-frame implicit-this——帧 accessor 以 "use strict" 保住
// nullish this 原形闭包路由到帧 win（与主窗 k174 sloppy 装箱→globalThis 两
// realm 两口径）；③ 帧 ET 方法品牌门（addEventListener/removeEventListener/
// dispatchEvent——Proxy(frame win) receiver 往返 throw，call(null) sloppy 装箱
// 放行保持注册/派发）；④ 帧 onX accessor 家族（R2932 主窗同装置 per-frame 表，
// onmessage/onpopstate 数据槽保留）；⑤ R5520 焦点转移——帧 focus() 落主
// document activeElement 容器锚（_zwMElFocused）；⑥ location setter fragment-only
// 走同文档 hash 路径不重载（setter-null 面 self/name 持久性前提）。
// TypeError 转发本体（R187）→ assert_throws_js(other.TypeError) 全等成立。
// 沙箱须 register_dom_callbacks 宿主回调（part220 同款）。
// https://webidl.spec.whatwg.org/#dfn-attribute-getter
// https://webidl.spec.whatwg.org/#dfn-attribute-setter
// https://webidl.spec.whatwg.org/#dfn-create-operation-function

#[test]
fn test_frame_realm_k175_pins() {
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
      var _k175 = {};
      function _t(f) { try { f(); return 'no-throw'; }
        catch (e) { return (e && e.constructor) ? e.constructor.name : 'throw'; } }
      var f175 = document.createElement('iframe');
      document.body.appendChild(f175);
      var other = f175.contentWindow;
      if (!other) {
        _k175['setup'] = 'nowin';
      } else {
        var notWindow = Object.create(Object.getPrototypeOf(other));
        // ① 成员形＋identity 面（accessor 化不破坏既有读取路径）
        _k175['te'] = typeof other.TypeError;
        var _dWin = Object.getOwnPropertyDescriptor(other, 'window');
        _k175['winAcc'] = (_dWin && typeof _dWin.get === 'function') ? 'acc' : 'other';
        var _dHist = Object.getOwnPropertyDescriptor(other, 'history');
        _k175['histAcc'] = (_dHist && typeof _dHist.get === 'function') ? 'acc' : 'other';
        _k175['histIdent'] = String(other.history === other.history);
        _k175['selfInit'] = String(other.self === other);
        _k175['parentInit'] = String(other.parent === globalThis);
        _k175['screenInit'] = String(other.screen === globalThis.screen);
        _k175['statusInit'] = String(other.status === '');
        _k175['locIdent'] = String(other.location === other.location);
        _k175['etOwn'] = String(typeof other.addEventListener === 'function'
          && typeof other.dispatchEvent === 'function');
        // ② getter-throws（不兼容 this → TypeError）
        _k175['gWinDerived'] = _t(function () { void Object.create(other).window; });
        _k175['gHistNotWin'] = _t(function () { void Object.getOwnPropertyDescriptor(other, 'history').get.call(notWindow); });
        _k175['gScreenReflect'] = _t(function () { void Reflect.get(other, 'screen', notWindow); });
        _k175['gOnclickProxy'] = _t(function () { void new Proxy(other, {}).onclick; });
        // ③ setter-throws
        _k175['sNameDerived'] = _t(function () { Object.create(other).name = 'zz-pin'; });
        _k175['nameUnpolluted'] = String(other.name || '');
        _k175['sStatusNotWin'] = _t(function () { Object.getOwnPropertyDescriptor(other, 'status').set.call(notWindow, 'x'); });
        _k175['sParentReflect'] = _t(function () { Reflect.set(other, 'parent', globalThis, notWindow); });
        _k175['sLocProxy'] = _t(function () { new Proxy(other, {}).location = globalThis.location; });
        // ④ operation-throws
        _k175['oFocusDerived'] = _t(function () { Object.create(other).focus(); });
        _k175['oCiNotWin'] = _t(function () { other.clearInterval.call(notWindow, 0); });
        _k175['oBlurApply'] = _t(function () { Reflect.apply(other.blur, notWindow, []); });
        _k175['oEtProxy'] = _t(function () { new Proxy(other, {}).removeEventListener('foo', function () {}); });
        // ⑤ getter-null / setter-null（per-frame implicit-this：nullish → 帧 win）
        _k175['gnSelfNull'] = String(Reflect.get(other, 'self', null) === other);
        _k175['gnDocumentUndef'] = String(Reflect.get(other, 'document', undefined) === other.document);
        var _newSelf = {};
        _k175['snSelf'] = String(Reflect.set(other, 'self', _newSelf, null));
        _k175['snSelfNow'] = String(other.self === _newSelf);
        _k175['snName'] = String(Reflect.set(other, 'name', 'pin175', undefined));
        _k175['snNameNow'] = String(other.name === 'pin175');
        var _href = other.location.href;
        var _locSet = Object.getOwnPropertyDescriptor(other, 'location').set;
        _k175['snLocSet'] = typeof _locSet;
        if (typeof _locSet === 'function') {
          _locSet.call(null, _href + '#foo');
          _k175['snHash'] = other.location.hash;
          _locSet(_href + '#bar');
          _k175['snHash2'] = other.location.hash;
          _k175['snPersist'] = String(other.self === _newSelf) + '/' + String(other.name === 'pin175');
        }
        // ⑥ focus 转移＋operation-null ET 面
        _k175['aeInit'] = String(document.activeElement === document.body);
        other.focus();
        _k175['aeCw'] = String(!!(document.activeElement && document.activeElement.contentWindow === other));
        var _caught = null;
        other.addEventListener.call(null, 'k175', function (e) { _caught = e; });
        var _ev = new other.Event('k175');
        _k175['onDispatch'] = String(other.dispatchEvent(_ev));
        _k175['onCaught'] = String(_caught === _ev);
      }
      globalThis.__k175 = JSON.stringify(_k175);
"#,
        )
        .unwrap();
    let raw = sandbox.execute("globalThis.__k175").unwrap().value;
    assert!(
        raw.contains("\"setup\":\"nowin\"") == false || raw.contains("\"te\":\"function\""),
        "帧 win 须物化且 TypeError 转发本体在场（R187 全等面）：{}", raw
    );
    assert!(
        raw.contains("\"winAcc\":\"acc\"") && raw.contains("\"histAcc\":\"acc\"")
            && raw.contains("\"histIdent\":\"true\"") && raw.contains("\"locIdent\":\"true\"")
            && raw.contains("\"selfInit\":\"true\"") && raw.contains("\"parentInit\":\"true\"")
            && raw.contains("\"screenInit\":\"true\"") && raw.contains("\"statusInit\":\"true\"")
            && raw.contains("\"etOwn\":\"true\""),
        "帧成员 accessor 形＋identity 面（window/history accessor、self/parent/screen/status/location 恒等、ET 方法在场）：{}",
        raw
    );
    assert!(
        raw.contains("\"gWinDerived\":\"TypeError\"") && raw.contains("\"gHistNotWin\":\"TypeError\"")
            && raw.contains("\"gScreenReflect\":\"TypeError\"") && raw.contains("\"gOnclickProxy\":\"TypeError\""),
        "帧 getter 不兼容 this → TypeError（getter-throws 面：派生/notWindow receiver/Reflect receiver/Proxy 往返）：{}",
        raw
    );
    assert!(
        raw.contains("\"sNameDerived\":\"TypeError\"") && raw.contains("\"nameUnpolluted\":\"\"")
            && raw.contains("\"sStatusNotWin\":\"TypeError\"") && raw.contains("\"sParentReflect\":\"TypeError\"")
            && raw.contains("\"sLocProxy\":\"TypeError\""),
        "帧 setter 不兼容 this → TypeError 且派生写不污染闭包名（setter-throws 面）：{}",
        raw
    );
    assert!(
        raw.contains("\"oFocusDerived\":\"TypeError\"") && raw.contains("\"oCiNotWin\":\"TypeError\"")
            && raw.contains("\"oBlurApply\":\"TypeError\"") && raw.contains("\"oEtProxy\":\"TypeError\""),
        "帧操作不兼容 this → TypeError（operation-throws 面：focus/clearInterval 体门＋blur＋ET Proxy 往返）：{}",
        raw
    );
    assert!(
        raw.contains("\"gnSelfNull\":\"true\"") && raw.contains("\"gnDocumentUndef\":\"true\"")
            && raw.contains("\"snSelf\":\"true\"") && raw.contains("\"snSelfNow\":\"true\"")
            && raw.contains("\"snName\":\"true\"") && raw.contains("\"snNameNow\":\"true\""),
        "nullish this → 帧 win（getter-null 面；[Replaceable] self setter 落帧 win 数据属性、name setter 落闭包）：{}",
        raw
    );
    assert!(
        raw.contains("\"snLocSet\":\"function\"") && raw.contains("\"snHash\":\"#foo\"")
            && raw.contains("\"snHash2\":\"#bar\"") && raw.contains("\"snPersist\":\"true/true\""),
        "location setter nullish → 帧导航，fragment-only 走同文档 hash 路径且 self/name 持久（setter-null 面）：{}",
        raw
    );
    assert!(
        raw.contains("\"aeInit\":\"true\"") && raw.contains("\"aeCw\":\"true\""),
        "帧 focus() 转移主 document activeElement 至 iframe 容器（operation-null 面前置；旧 no-op 桩＝F 根因）：{}",
        raw
    );
    assert!(
        raw.contains("\"onDispatch\":\"true\"") && raw.contains("\"onCaught\":\"true\""),
        "帧 ET call(null) 注册＋裸调用派发命中（operation-null 面；sloppy 装箱放行语义保持）：{}",
        raw
    );
}
