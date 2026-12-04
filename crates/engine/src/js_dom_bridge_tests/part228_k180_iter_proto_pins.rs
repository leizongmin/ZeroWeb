// 刀180 常驻钉测（2026-12-04，wptfyi-dom）：WebIDL iterator prototype object 规范形——
// per-interface 单例原型（URLSearchParams/Headers 各一）+ own @@toStringTag
// "<Interface> Iterator" {w:false,e:false,c:true}。WPT webidl/ecmascript-binding/
// class-string-iterator-prototype-object.any.js 5 test 面：tag desc／toString／
// 改 tag 跟随／null-prototype 实例回落 Object／null 化外层原型后 own tag 仍显。
// 回归面：M2-S2 链对齐（外层 proto === %IteratorPrototype%）、next desc {w,e,c 全 true}、
// 实例 [Symbol.iterator] 返自身、live 语义（delete-during-iteration 光标重算）。
// 断言形状纪律（part226/227 同款）：JSON dump 内嵌对象按转义串形写；JS 字符串拼接
// 字段（typeof 直拼）不带引号；desc 值为字符串时显式加引号。
// https://webidl.spec.whatwg.org/#iterator-prototype-object

#[test]
fn test_iter_proto_k180_pins() {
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
      var _k180 = {};
      function _desc(d) {
        if (!d) return 'undefined';
        return '{"v":' + (typeof d.value === 'string' ? '"' + d.value + '"' : String(typeof d.value)) + ',"w":' + d.writable + ',"e":' + d.enumerable + ',"c":' + d.configurable + '}';
      }
      var _uspProto = Object.getPrototypeOf(new URLSearchParams('a=1&b=2').entries());
      // per-interface 单例（entries/keys 同原型；跨实例同原型）
      _k180['singleton'] = String(_uspProto === Object.getPrototypeOf(new URLSearchParams('x=1').keys()));
      // ① own @@toStringTag desc {v,w:false,e:false,c:true}
      _k180['tag'] = _desc(Object.getOwnPropertyDescriptor(_uspProto, Symbol.toStringTag));
      // ② toString.call(proto) → tag
      _k180['tsProto'] = Object.prototype.toString.call(_uspProto);
      // ③ 改 tag 跟随（writable:false 但 configurable:true → defineProperty 重定义合法）后还原
      Object.defineProperty(_uspProto, Symbol.toStringTag, { value: 'Not URLSearchParams Iterator' });
      _k180['tsMod'] = Object.prototype.toString.call(_uspProto);
      Object.defineProperty(_uspProto, Symbol.toStringTag, { value: 'URLSearchParams Iterator' });
      // ④ 实例臂：keys() 实例 toString 经链读 own tag；null-prototype 实例回落 Object
      var _it = new URLSearchParams('a=1').keys();
      _k180['tsInst'] = Object.prototype.toString.call(_it);
      _k180['selfIter'] = String(_it[Symbol.iterator]() === _it);
      var _ip = Object.getPrototypeOf(_it);
      Object.setPrototypeOf(_it, null);
      _k180['tsNullInst'] = Object.prototype.toString.call(_it);
      Object.setPrototypeOf(_it, _ip);
      // ⑤ 原型臂：null 化外层原型后 own tag 仍显（还原）
      var _pp = Object.getPrototypeOf(_uspProto);
      Object.setPrototypeOf(_uspProto, null);
      _k180['tsNullProto'] = Object.prototype.toString.call(_uspProto);
      Object.setPrototypeOf(_uspProto, _pp);
      // M2-S2 链对齐（外层 proto === %IteratorPrototype%）+ next desc {w,e,c 全 true}
      _k180['chainIterProto'] = String(Object.getPrototypeOf(_uspProto) === Object.getPrototypeOf(Object.getPrototypeOf([][Symbol.iterator]())));
      var _next = Object.getOwnPropertyDescriptor(_uspProto, 'next');
      _k180['nextDesc'] = _next ? '{"w":' + _next.writable + ',"e":' + _next.enumerable + ',"c":' + _next.configurable + '}' : 'undefined';
      // Headers 侧同型（与 USP 原型互异）
      var _h = new Headers();
      _h.set('a', 'b');
      var _hProto = Object.getPrototypeOf(_h.entries());
      _k180['hTag'] = _desc(Object.getOwnPropertyDescriptor(_hProto, Symbol.toStringTag));
      _k180['hTs'] = Object.prototype.toString.call(_hProto);
      _k180['hDistinct'] = String(_hProto !== _uspProto);
      // live 语义回归：consume a → delete b → 后续 next 基于 [a,c] 取 c
      var _usp = new URLSearchParams('a=1&b=2&c=3');
      var _live = _usp.entries();
      _live.next();
      _usp.delete('b');
      var _seen = [];
      var _r;
      while (!(_r = _live.next()).done) _seen.push(_r.value[0]);
      _k180['liveSkip'] = _seen.join(',');
      globalThis.__zwK180Pin = JSON.stringify(_k180);
    "#,
        )
        .unwrap();
    let raw = sandbox.execute("globalThis.__zwK180Pin").unwrap().value;
    // ①③ tag desc 规范形 + toString 三态（proto / 改 tag 后 / null 原型）+ ④⑤ 实例两态
    // + 单例 + self-iter + M2-S2 链与 next desc + Headers 同型互异 + live 光标。
    assert!(
        raw.contains("\"singleton\":\"true\"")
            && raw.contains(
                "\"tag\":\"{\\\"v\\\":\\\"URLSearchParams Iterator\\\",\\\"w\\\":false,\\\"e\\\":false,\\\"c\\\":true}\""
            )
            && raw.contains("\"tsProto\":\"[object URLSearchParams Iterator]\"")
            && raw.contains("\"tsMod\":\"[object Not URLSearchParams Iterator]\"")
            && raw.contains("\"tsInst\":\"[object URLSearchParams Iterator]\"")
            && raw.contains("\"tsNullInst\":\"[object Object]\"")
            && raw.contains("\"tsNullProto\":\"[object URLSearchParams Iterator]\"")
            && raw.contains("\"selfIter\":\"true\"")
            && raw.contains("\"chainIterProto\":\"true\"")
            && raw.contains("\"nextDesc\":\"{\\\"w\\\":true,\\\"e\\\":true,\\\"c\\\":true}\"")
            && raw.contains(
                "\"hTag\":\"{\\\"v\\\":\\\"Headers Iterator\\\",\\\"w\\\":false,\\\"e\\\":false,\\\"c\\\":true}\""
            )
            && raw.contains("\"hTs\":\"[object Headers Iterator]\"")
            && raw.contains("\"hDistinct\":\"true\"")
            && raw.contains("\"liveSkip\":\"c\""),
        "iterator prototype object 规范形断言面：{}",
        raw
    );
}
