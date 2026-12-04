// 刀187 常驻钉测（2026-12-05，wptfyi-dom）：global 原型链不可变面收口——
// WPT webidl/ecmascript-binding/global-immutable-prototype.any.js 子测①根因＝
// globalThis（真全局无 [[SetPrototypeOf]] JS 钩子，模板臂与 NPO 接线互斥）与
// EventTarget.prototype（裸 prototype 槽）异值 setPrototypeOf 不抛。本刀以
// Object.setPrototypeOf 宿主函数包装收两环（异值抛/同值放行/原生透传），安装门
// 复用接线探测（wired 腿才装）。断言形状纪律同 part226-233：JSON dump 转义串形。
// https://webidl.spec.whatwg.org/#interface-prototype-object

#[test]
fn test_global_immutable_prototype_chain_k187_pins() {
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
      var _k187 = {};
      function _cap(name, fn) {
        try { fn(); _k187[name] = 'NO-THROW'; } catch (e) { _k187[name] = e.name; }
      }
      // wrapper 内建面：name/length/无 own prototype 槽（method 简写落形）
      _k187['faceName'] = Object.setPrototypeOf.name;
      _k187['faceLen'] = String(Object.setPrototypeOf.length);
      _k187['faceNoProtoOwn'] = String(
        !Object.getOwnPropertyNames(Object.setPrototypeOf).includes('prototype'));
      // 门面①：globalThis 异值抛（TypeError）/同值放行且链保形
      _cap('gateSelfDiff', function () {
        Object.setPrototypeOf(globalThis, {});
      });
      _cap('gateSelfSame', function () {
        var exp = Object.getPrototypeOf(globalThis);
        Object.setPrototypeOf(globalThis, exp);
        if (Object.getPrototypeOf(globalThis) !== exp) throw new TypeError('chain moved');
      });
      _cap('gateSelfNull', function () { Object.setPrototypeOf(globalThis, null); });
      _cap('gateSelfPrim', function () { Object.setPrototypeOf(globalThis, 42); });
      // 门面②：EventTarget.prototype 异值抛/同值放行且原型恒等
      _cap('gateEtDiff', function () {
        Object.setPrototypeOf(globalThis.EventTarget.prototype, {});
      });
      _cap('gateEtSame', function () {
        var et = globalThis.EventTarget.prototype;
        var exp = Object.getPrototypeOf(et);
        Object.setPrototypeOf(et, exp);
        if (Object.getPrototypeOf(et) !== exp) throw new TypeError('proto moved');
      });
      // 透传面：普通对象/函数原生语义零漂移
      _cap('passthroughObj', function () {
        var p = {};
        var t = {};
        Object.setPrototypeOf(t, p);
        if (Object.getPrototypeOf(t) !== p) throw new TypeError('passthrough');
      });
      _cap('passthroughFn', function () {
        var p = {};
        var f = function () {};
        Object.setPrototypeOf(f, p);
        if (Object.getPrototypeOf(f) !== p) throw new TypeError('passthrough fn');
      });
      // V8 内建 %Object.prototype% immutable 面保形（wrapper 不遮蔽——native 抛）
      _cap('objProtoNative', function () {
        Object.setPrototypeOf(Object.prototype, {});
      });
      // 链形保形（五环全形）：Window.prototype → NPO → EventTarget.prototype
      // → Object.prototype 双跳恒等 + interface 装配链保形
      _cap('npoIdentity', function () {
        if (Object.getPrototypeOf(Object.getPrototypeOf(globalThis.Window.prototype))
            !== globalThis.EventTarget.prototype) {
          throw new TypeError('npo hop split');
        }
        if (Object.getPrototypeOf(globalThis.EventTarget.prototype) !== Object.prototype) {
          throw new TypeError('et tail split');
        }
      });
      _cap('ifaceChain', function () {
        if (Object.getPrototypeOf(globalThis.Element.prototype)
            !== globalThis.Node.prototype) throw new TypeError('element chain');
      });
      // 判据复刻：setup 快照五环全 diff-throw（子测①）/全 same-ok（子测②）
      _cap('pageReplicaDiff', function () {
        var links = [];
        for (var o = globalThis.self; o; o = Object.getPrototypeOf(o)) links.push(o);
        if (links.length !== 5) throw new TypeError('chain len ' + links.length);
        for (var i = 0; i < links.length; i++) {
          var threw = false;
          try { Object.setPrototypeOf(links[i], {}); } catch (e) { threw = (e instanceof TypeError); }
          if (!threw) throw new TypeError('link ' + i + ' diff-set did not throw');
        }
      });
      _cap('pageReplicaSame', function () {
        var links = [];
        for (var o = globalThis.self; o; o = Object.getPrototypeOf(o)) links.push(o);
        for (var j = 0; j < links.length; j++) {
          var exp = Object.getPrototypeOf(links[j]);
          Object.setPrototypeOf(links[j], exp);
          if (Object.getPrototypeOf(links[j]) !== exp) {
            throw new TypeError('link ' + j + ' same-set failed');
          }
        }
      });
      globalThis.__zwK187Pin = JSON.stringify(_k187);
    "#,
        )
        .unwrap();
    let raw = sandbox.execute("globalThis.__zwK187Pin").unwrap().value;
    // wrapper 内建面（name/length/无 own prototype 槽）
    assert!(
        raw.contains("\"faceName\":\"setPrototypeOf\"")
            && raw.contains("\"faceLen\":\"2\"")
            && raw.contains("\"faceNoProtoOwn\":\"true\""),
        "wrapper 内建面：{}",
        raw
    );
    // 两环门面：globalThis 与 EventTarget.prototype 异值 TypeError/同值放行/null
    // 与原始值 spec 形
    assert!(
        raw.contains("\"gateSelfDiff\":\"TypeError\"")
            && raw.contains("\"gateSelfSame\":\"NO-THROW\"")
            && raw.contains("\"gateSelfNull\":\"TypeError\"")
            && raw.contains("\"gateSelfPrim\":\"TypeError\"")
            && raw.contains("\"gateEtDiff\":\"TypeError\"")
            && raw.contains("\"gateEtSame\":\"NO-THROW\""),
        "不可变集门面：{}",
        raw
    );
    // 透传与 V8 内建面保形＋NPO 双路恒等＋interface 装配链保形
    assert!(
        raw.contains("\"passthroughObj\":\"NO-THROW\"")
            && raw.contains("\"passthroughFn\":\"NO-THROW\"")
            && raw.contains("\"objProtoNative\":\"TypeError\"")
            && raw.contains("\"npoIdentity\":\"NO-THROW\"")
            && raw.contains("\"ifaceChain\":\"NO-THROW\""),
        "透传/内建/链保形：{}",
        raw
    );
    // 判据复刻：快照五环子测①全抛/子测②全过
    assert!(
        raw.contains("\"pageReplicaDiff\":\"NO-THROW\"")
            && raw.contains("\"pageReplicaSame\":\"NO-THROW\""),
        "判据复刻：{}",
        raw
    );
}
