// 刀188 常驻钉测（2026-12-05，wptfyi-dom）：webidl 残池双散单——
// ① legacy-factor-function-subclass：Image/Audio/Option [LegacyFactoryFunction]
//   ctor 显式 return el 绕过 OrdinaryCreateFromConstructor——子类 new 实例 proto
//   恒接口原型、instanceof 派生类 false。刀形＝ctor 尾 NewTarget 原型装配
//   （Get(NewTarget, "prototype")，本类 new 恒等门跳过，WebIDL §3.6.4）。
// ② no-regexp-special-casing "Conversion to a sequence"：MessageEventInit.ports
//   旧 Array.prototype.slice 只认索引仿形——可迭代对象被静默转空数组。刀形＝
//   @@iterator GetMethod 唯一路径（可迭代枚举/非可迭代 TypeError，§3.2.1）。
// 断言形状纪律同 part226-235：JSON dump 转义串形。
// https://webidl.spec.whatwg.org/#legacy-factory-functions
// https://webidl.spec.whatwg.org/#es-sequence

#[test]
fn test_legacy_factory_newtarget_and_seq_k188_pins() {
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
      var _k188 = {};
      function _cap(name, fn) {
        try { fn(); _k188[name] = 'NO-THROW'; } catch (e) { _k188[name] = e.name; }
      }
      // ①a Image 子类三证：proto === 派生类 prototype / instanceof 双向
      _cap('imgSubProto', function () {
        class CustomImageK188 extends Image {}
        var inst = new CustomImageK188();
        if (Object.getPrototypeOf(inst) !== CustomImageK188.prototype) throw new TypeError('proto');
        if (!(inst instanceof CustomImageK188)) throw new TypeError('isA');
        if (!(inst instanceof HTMLImageElement)) throw new TypeError('isB');
      });
      // ①b 本类 new 回归：proto 恒接口原型（恒等门零漂移）
      _cap('imgBaseProto', function () {
        var img = new Image();
        if (Object.getPrototypeOf(img) !== globalThis.HTMLImageElement.prototype) throw new TypeError('proto');
        if (!(img instanceof HTMLImageElement)) throw new TypeError('is');
      });
      // ①c Image 参数面回归：width/height 落 content attribute
      _cap('imgArgs', function () {
        var img = new Image('64', '32');
        if (img.getAttribute('width') !== '64') throw new TypeError('w');
        if (img.getAttribute('height') !== '32') throw new TypeError('h');
      });
      // ①d Audio/Option 同族装配：子类 new proto 面（Audio→HTMLMediaElement 链）
      _cap('audioSubProto', function () {
        class CustomAudioK188 extends Audio {}
        var a = new CustomAudioK188();
        if (Object.getPrototypeOf(a) !== CustomAudioK188.prototype) throw new TypeError('proto');
        if (!(a instanceof globalThis.HTMLMediaElement)) throw new TypeError('is');
      });
      _cap('optionSubProto', function () {
        class CustomOptionK188 extends Option {}
        var o = new CustomOptionK188('t', 'v');
        if (Object.getPrototypeOf(o) !== CustomOptionK188.prototype) throw new TypeError('proto');
        if (o.textContent !== 't') throw new TypeError('text');
        if (o.getAttribute('value') !== 'v') throw new TypeError('value');
      });
      // ②a ports 数组路径回归（slice→iterator 同形）
      _cap('portsArray', function () {
        var mc = new globalThis.MessageChannel();
        var ev = new globalThis.MessageEvent('t', { ports: [mc.port1] });
        if (ev.ports.length !== 1 || ev.ports[0] !== mc.port1) throw new TypeError('arr');
        var pushOk = false;
        try { ev.ports.push(mc.port2); } catch (e) { pushOk = (e instanceof TypeError); }
        if (!pushOk) throw new TypeError('frozen');
      });
      // ②b RegExp+@@iterator 靶面：枚举产出单元素
      _cap('portsIterable', function () {
        var mc2 = new globalThis.MessageChannel();
        var re = new RegExp();
        re[globalThis.Symbol.iterator] = function* () { yield mc2.port1; };
        var ev = new globalThis.MessageEvent('t', { ports: re });
        if (ev.ports.length !== 1 || ev.ports[0] !== mc2.port1) throw new TypeError('seq');
      });
      // ②c 非可迭代 TypeError（bbb2bde 去特判面）
      _cap('portsNonIterable', function () {
        try {
          new globalThis.MessageEvent('t', { ports: {} });
          throw new Error('no-throw');
        } catch (e) {
          if (!(e instanceof TypeError)) throw e;
        }
      });
      // ②d ports 缺席回归：冻结空数组（frozen-array 钉形保持）
      _cap('portsAbsent', function () {
        var ev = new globalThis.MessageEvent('t', {});
        if (ev.ports.length !== 0) throw new TypeError('len');
        var pushOk = false;
        try { ev.ports.push(1); } catch (e) { pushOk = (e instanceof TypeError); }
        if (!pushOk) throw new TypeError('frozen');
      });
      globalThis.__zwK188Pin = JSON.stringify(_k188);
    "#,
        )
        .unwrap();

    let raw = sandbox.execute("globalThis.__zwK188Pin").unwrap().value;
    // ① legacy 工厂 NewTarget 装配
    assert!(
        raw.contains("\"imgSubProto\":\"NO-THROW\""),
        "Image 子类 proto/instanceof 双向装配：{raw}"
    );
    assert!(
        raw.contains("\"imgBaseProto\":\"NO-THROW\""),
        "Image 本类 new 接口原型回归：{raw}"
    );
    assert!(
        raw.contains("\"imgArgs\":\"NO-THROW\""),
        "Image width/height content attribute 参数面：{raw}"
    );
    assert!(
        raw.contains("\"audioSubProto\":\"NO-THROW\""),
        "Audio 子类 NewTarget 装配（HTMLMediaElement 链）：{raw}"
    );
    assert!(
        raw.contains("\"optionSubProto\":\"NO-THROW\""),
        "Option 子类 NewTarget 装配＋参数面：{raw}"
    );
    // ② ports sequence @@iterator 路径
    assert!(
        raw.contains("\"portsArray\":\"NO-THROW\""),
        "ports 数组路径＋冻结面回归：{raw}"
    );
    assert!(
        raw.contains("\"portsIterable\":\"NO-THROW\""),
        "ports RegExp@@iterator 序列枚举：{raw}"
    );
    assert!(
        raw.contains("\"portsNonIterable\":\"NO-THROW\""),
        "ports 非可迭代 TypeError：{raw}"
    );
    assert!(
        raw.contains("\"portsAbsent\":\"NO-THROW\""),
        "ports 缺席冻结空数组回归：{raw}"
    );
}
