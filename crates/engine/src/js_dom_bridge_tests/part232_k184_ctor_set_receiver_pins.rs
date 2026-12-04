// 刀184 常驻钉测（2026-12-05，wptfyi-dom）：interface prototype object `constructor`
// 的实例 own 遮蔽——WPT webidl/ecmascript-binding/interface-prototype-constructor-set-receiver.html
// 子测②「Prototype chain [[Set]] creates property on receiver」根因＝元素 proxy get trap
// R95 `constructor` 顶部短路直走原型链，R3042 set trap 已把非原始值落 `_expando[key]`
// 但 own 遮蔽在短路分支内不可达（读回恒接口对象）。本刀在短路顶部加 own expando
// 先答（OrdinaryGet own 优先序，ECMA-262 §10.4.5 / §10.1.8）；子测①原型直设保
// [[Enumerable]]: false 同钉（原型对象非 proxy，OrdinarySet 改值保形，既有绿面）。
// 断言形状纪律同 part226-231：JSON dump 转义串形。
// https://webidl.spec.whatwg.org/#interface-prototype-object

#[test]
fn test_interface_prototype_constructor_set_receiver_k184_pins() {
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
      var _k184 = {};
      function _cap(name, fn) {
        try { fn(); _k184[name] = 'NO-THROW'; } catch (e) { _k184[name] = e.name; }
      }
      var _tv = Object.freeze(function _k184tv() {});
      // 子测①原样（顺序同页）：三原型直设改值保 [[Enumerable]]: false
      //（原型对象非 proxy——Location/HTMLDocument/HTMLDivElement 走 OrdinarySet）
      _cap('locProtoSet', function () { Location.prototype.constructor = _tv; });
      _k184['locEnum'] = String(Location.prototype.propertyIsEnumerable('constructor'));
      _cap('docProtoSet', function () { HTMLDocument.prototype.constructor = _tv; });
      _k184['docEnum'] = String(HTMLDocument.prototype.propertyIsEnumerable('constructor'));
      _cap('divProtoSet', function () { HTMLDivElement.prototype.constructor = _tv; });
      _k184['divEnum'] = String(HTMLDivElement.prototype.propertyIsEnumerable('constructor'));
      // 子测②窗口形：window own set 读回 testValue，原型 constructor 不变
      _cap('winSet', function () { window.constructor = _tv; });
      _k184['winRb'] = String(window.constructor === _tv);
      _k184['winProtoCtor'] = String(Window.prototype.constructor === Window);
      // 子测②navigator 形
      _cap('navSet', function () { navigator.constructor = _tv; });
      _k184['navRb'] = String(navigator.constructor === _tv);
      _k184['navProtoCtor'] = String(Navigator.prototype.constructor === Navigator);
      // 子测②元素 proxy 形（本刀修复靶面）：R95 短路须先答 own expando
      var _sp = document.createElement('span');
      _k184['spBefore'] = String(_sp.constructor === HTMLSpanElement);
      _cap('spSet', function () { _sp.constructor = _tv; });
      _k184['spRb'] = String(_sp.constructor === _tv);
      _k184['spProtoCtor'] = String(HTMLSpanElement.prototype.constructor === HTMLSpanElement);
      var _spd = Object.getOwnPropertyDescriptor(_sp, 'constructor');
      _k184['spOwn'] = _spd ? 'w' + String(!!_spd.writable) + 'e' + String(!!_spd.enumerable) + 'c' + String(!!_spd.configurable) : 'none';
      // live 面：二次赋值读回即变（短路臂 no-memo 纪律）
      var _tv2 = Object.freeze(function _k184tv2() {});
      _cap('spSet2', function () { _sp.constructor = _tv2; });
      _k184['spRb2'] = String(_sp.constructor === _tv2);
      // delete 回落原型链（deleteProperty trap 落 expando 槽）
      _cap('spDel', function () { delete _sp.constructor; });
      _k184['spAfterDel'] = String(_sp.constructor === HTMLSpanElement);
      // 普适形：div 元素（非 span 特例；其原型 constructor 已被子测①改 _tv，
      // own expando 读回恒 _tv 与原型无关——遮蔽面双证）
      var _dv = document.createElement('div');
      _cap('dvSet', function () { _dv.constructor = _tv; });
      _k184['dvRb'] = String(_dv.constructor === _tv);
      // idlharness 身份回归：未设 expando 的实例 constructor 恒接口对象
      _k184['spFresh'] = String(document.createElement('span').constructor === HTMLSpanElement);
      globalThis.__zwK184Pin = JSON.stringify(_k184);
    "#,
        )
        .unwrap();
    let raw = sandbox.execute("globalThis.__zwK184Pin").unwrap().value;
    // 子测①：三原型直设改值保非枚举（与页同序同语料）
    assert!(
        raw.contains("\"locProtoSet\":\"NO-THROW\"")
            && raw.contains("\"locEnum\":\"false\"")
            && raw.contains("\"docProtoSet\":\"NO-THROW\"")
            && raw.contains("\"docEnum\":\"false\"")
            && raw.contains("\"divProtoSet\":\"NO-THROW\"")
            && raw.contains("\"divEnum\":\"false\""),
        "子测① 原型直设保形：{}",
        raw
    );
    // 子测② window/navigator 形：set 读回＋原型 constructor 不变
    assert!(
        raw.contains("\"winSet\":\"NO-THROW\"")
            && raw.contains("\"winRb\":\"true\"")
            && raw.contains("\"winProtoCtor\":\"true\"")
            && raw.contains("\"navSet\":\"NO-THROW\"")
            && raw.contains("\"navRb\":\"true\"")
            && raw.contains("\"navProtoCtor\":\"true\""),
        "子测② window/navigator：{}",
        raw
    );
    // 子测② 元素 proxy 形（修复靶面）：设前接口对象／读回 testValue／原型不变／
    // own 描述符 expando 形 {w,e,c}=true
    assert!(
        raw.contains("\"spBefore\":\"true\"")
            && raw.contains("\"spSet\":\"NO-THROW\"")
            && raw.contains("\"spRb\":\"true\"")
            && raw.contains("\"spProtoCtor\":\"true\"")
            && raw.contains("\"spOwn\":\"wtrueetruectrue\""),
        "子测② 元素 proxy 遮蔽：{}",
        raw
    );
    // live/delete/普适/未设实例四证
    assert!(
        raw.contains("\"spSet2\":\"NO-THROW\"")
            && raw.contains("\"spRb2\":\"true\"")
            && raw.contains("\"spDel\":\"NO-THROW\"")
            && raw.contains("\"spAfterDel\":\"true\"")
            && raw.contains("\"dvRb\":\"true\"")
            && raw.contains("\"spFresh\":\"true\""),
        "live/delete/普适/身份回归：{}",
        raw
    );
}
