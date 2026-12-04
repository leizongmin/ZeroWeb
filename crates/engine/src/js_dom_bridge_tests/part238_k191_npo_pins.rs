// 刀191 常驻钉测（2026-12-05，wptfyi-dom）：WindowProperties NPO 三面收口——
// ①[[OwnPropertyKeys]]＝« @@toStringTag »（WebIDL §3.7.4 named properties object，
//   旧返 [] 致 WPT window-named-properties-object 断言面失配）；
// ②子窗名查找回退（子 doc _zwParseEl 平包装缺 R3069 反射臂，IDL `el.name` 赋值
//   不落内容属性时经 gOPD own 槽兜底读回——window-named-properties-object
//   子窗 supported property 命中路径）；
// ③枚举源空洞守卫冒烟（gETB/document.scripts 常规路径零漂移，空洞写入者 FIXME
//   见 master.md 刀191——写入者未定谳，守卫保读侧不崩）。
// 断言形状纪律同 part226-237：JSON dump 转义串形。
// https://webidl.spec.whatwg.org/#named-properties-object

#[test]
fn test_npo_ownkeys_childname_holeguard_k191_pins() {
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
      var _k191 = {};
      function _cap(name, fn) {
        try { fn(); _k191[name] = 'NO-THROW'; } catch (e) { _k191[name] = e.name + ':' + String(e.message || '').slice(0, 80); }
      }
      // ——面① [[OwnPropertyKeys]]＝« @@toStringTag »——
      var _npo = Object.getPrototypeOf(globalThis.Window.prototype);
      _cap('ownKTag', function () {
        var ks = Reflect.ownKeys(_npo);
        if (ks.length !== 1) throw new TypeError('len ' + ks.length);
        if (ks[0] !== Symbol.toStringTag) throw new TypeError('not tag');
      });
      _cap('ownKTagDesc', function () {
        var d = Object.getOwnPropertyDescriptor(_npo, Symbol.toStringTag);
        if (!d || d.value !== 'WindowProperties' || d.configurable !== true) {
          throw new TypeError('desc shape');
        }
      });
      _cap('gPNEmpty', function () {
        if (Object.getOwnPropertyNames(_npo).length !== 0) throw new TypeError('gPN nonempty');
      });
      _cap('keysEmpty', function () {
        if (Object.keys(_npo).length !== 0) throw new TypeError('keys nonempty');
      });
      _cap('forinProtoKeys', function () {
        // 干净语境 for-in 走原型链枚举（读侧守卫不误伤常规枚举）
        var fi = [];
        for (var k in _npo) fi.push(k);
        var keys = Object.keys(globalThis.EventTarget.prototype);
        if (fi.length !== keys.length) throw new TypeError('len ' + fi.length + ' vs ' + keys.length);
      });
      // ——面② 子窗名查找回退——
      _cap('childNameLookup', function () {
        var f = document.createElement('iframe');
        document.body.appendChild(f);
        var w = f.contentWindow;
        if (!w) throw new TypeError('no contentWindow');
        var el = w.document.createElement('form');
        el.name = 'a';
        w.document.body.appendChild(el);
        var wp = Object.getPrototypeOf(w.Window.prototype);
        if (wp.a !== el) throw new TypeError('wp.a ident: ' + String(wp.a).slice(0, 40));
        var d = Object.getOwnPropertyDescriptor(wp, 'a');
        if (!d || d.value !== el || d.enumerable !== false) throw new TypeError('desc shape');
        if (!('a' in wp)) throw new TypeError('has a');
        if (wp.b !== undefined) throw new TypeError('b leaked');
      });
      // 子 doc iframe 索引名（wp[0]）不在本刀钉面：iframe 臂返回 contentWindow，
      // 嵌套 iframe 无接线（FACE-A，k183 挂账域）——修接线后再补钉。
      _cap('childNamedImg', function () {
        var f = document.createElement('iframe');
        document.body.appendChild(f);
        var w = f.contentWindow;
        if (!w) throw new TypeError('no contentWindow');
        var im = w.document.createElement('img');
        im.name = 'pic';
        w.document.body.appendChild(im);
        var wp = Object.getPrototypeOf(w.Window.prototype);
        if (wp.pic !== im) throw new TypeError('wp.pic ident: ' + String(wp.pic).slice(0, 40));
        if (wp.other !== undefined) throw new TypeError('other leaked');
      });
      // ——面③ 枚举源空洞守卫冒烟（常规路径零漂移）——
      _cap('getElemByTagSmoke', function () {
        var s1 = document.createElement('script');
        document.body.appendChild(s1);
        var s2 = document.createElement('script');
        document.body.appendChild(s2);
        var sc = document.getElementsByTagName('script');
        var n = 0;
        for (var i = 0; i < sc.length; i++) {
          if (!sc[i] || sc[i].nodeType !== 1) throw new TypeError('slot ' + i + ' hole/none');
          n++;
        }
        if (n !== sc.length) throw new TypeError('count split');
        var ds = document.scripts;
        if (ds.length !== sc.length) throw new TypeError('scripts split');
      });
      globalThis.__zwK191Pin = JSON.stringify(_k191);
    "#,
        )
        .unwrap();
    let raw = sandbox.execute("globalThis.__zwK191Pin").unwrap().value;
    // 面①：ownKeys＝« @@toStringTag »、gOPD 同键 configurable:true、gPN/keys 空面
    assert!(
        raw.contains("\"ownKTag\":\"NO-THROW\"")
            && raw.contains("\"ownKTagDesc\":\"NO-THROW\"")
            && raw.contains("\"gPNEmpty\":\"NO-THROW\"")
            && raw.contains("\"keysEmpty\":\"NO-THROW\"")
            && raw.contains("\"forinProtoKeys\":\"NO-THROW\""),
        "面① ownKeys：{}",
        raw
    );
    // 面②：子 doc IDL name 赋值经 own 槽兜底读回，wp.a/wp.pic 元素恒等
    assert!(
        raw.contains("\"childNameLookup\":\"NO-THROW\"")
            && raw.contains("\"childNamedImg\":\"NO-THROW\""),
        "面② 子窗名查找：{}",
        raw
    );
    // 面③：gETB/document.scripts 常规路径无空洞、计数闭合
    assert!(
        raw.contains("\"getElemByTagSmoke\":\"NO-THROW\""),
        "面③ 空洞守卫冒烟：{}",
        raw
    );
}
