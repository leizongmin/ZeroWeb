// 刀185 常驻钉测（2026-12-05，wptfyi-dom）：Blob.prototype own `size` accessor——
// WPT webidl/ecmascript-binding/builtin-function-properties.any.js 子测③根因＝
// prototype 字面量只有方法，WebIDL readonly attribute 原型 accessor 形缺位
//（assert_own_property 炸 missing；实例构造 own 数据属性遮蔽的正常路径不受影响）。
// 本刀补 accessor（getter 宽容体按 _parts 槽累加，enumerable/configurable: true）。
// 断言形状纪律同 part226-232：JSON dump 转义串形。
// https://webidl.spec.whatwg.org/#es-attributes

#[test]
fn test_blob_proto_size_accessor_k185_pins() {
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
      var _k185 = {};
      function _cap(name, fn) {
        try { fn(); _k185[name] = 'NO-THROW'; } catch (e) { _k185[name] = e.name; }
      }
      // 子测③根因面：原型 own size accessor 形（get 为 function，accessor 无 writable）
      var _d = Object.getOwnPropertyDescriptor(Blob.prototype, 'size');
      _k185['hasDesc'] = String(!!_d);
      _k185['getIsFn'] = String(!!_d && typeof _d.get === 'function');
      _k185['noSetter'] = String(!!_d && _d.set === undefined);
      _k185['enum'] = String(!!_d && !!_d.enumerable);
      _k185['conf'] = String(!!_d && !!_d.configurable);
      // 子测③枚举序：getter ownKeys 前 2 = ["length","name"]
      _cap('gEnum', function () {
        var ks = Reflect.ownKeys(_d.get).slice(0, 2);
        if (ks[0] !== 'length' || ks[1] !== 'name') throw new TypeError('order:' + ks.join(','));
      });
      // 子测①构造器面回归：ownKeys 前 3 = ["length","name","prototype"]
      _cap('ctorEnum', function () {
        var ks = Reflect.ownKeys(Blob).slice(0, 3);
        if (ks.join(',') !== 'length,name,prototype') throw new TypeError('order:' + ks.join(','));
      });
      // 子测②方法面回归：slice ownKeys 前 2 = ["length","name"]
      _cap('sliceEnum', function () {
        var ks = Reflect.ownKeys(Blob.prototype.slice).slice(0, 2);
        if (ks.join(',') !== 'length,name') throw new TypeError('order:' + ks.join(','));
      });
      // 实例拓扑（Chrome 对齐形）：构造赋值被 getter-only accessor 吞（sloppy 静默）
      // → 实例无 own `size`，读经原型 getter 按底层 `_parts` 槽累加；与真实浏览器
      // getOwnPropertyDescriptor(instance,'size') === undefined 同形
      _cap('instOwn', function () {
        var b = new Blob(['abcd']);
        var od = Object.getOwnPropertyDescriptor(b, 'size');
        if (od !== undefined) throw new TypeError('own leaked');
        if (b.size !== 4) throw new TypeError('value');
      });
      // 空 Blob / File 链 / slice 面
      _cap('emptyBlob', function () { if (new Blob().size !== 0) throw new TypeError('size'); });
      _cap('fileChain', function () {
        var f = new File(['xy'], 'n.txt');
        if (f.size !== 2) throw new TypeError('file size');
        if (Object.getPrototypeOf(File.prototype) !== Blob.prototype) throw new TypeError('chain');
      });
      _cap('sliceFace', function () {
        var s = new Blob(['abcdef']).slice(1, 3);
        if (s.size !== 2) throw new TypeError('slice size');
      });
      // 裸链面：无 own 时 getter 宽容体（_parts 槽累加，裸对象返 0）
      _cap('bareChain', function () {
        var o = Object.create(Blob.prototype);
        if (o.size !== 0) throw new TypeError('bare size');
      });
      // toStringTag 保形（同区 defineProperty 顺序约束）
      _k185['tag'] = String(Object.getOwnPropertyDescriptor(Blob.prototype, Symbol.toStringTag).value);
      globalThis.__zwK185Pin = JSON.stringify(_k185);
    "#,
        )
        .unwrap();
    let raw = sandbox.execute("globalThis.__zwK185Pin").unwrap().value;
    // 原型 accessor 形：get 为 function、accessor 无 setter、enumerable/configurable: true
    assert!(
        raw.contains("\"hasDesc\":\"true\"")
            && raw.contains("\"getIsFn\":\"true\"")
            && raw.contains("\"noSetter\":\"true\"")
            && raw.contains("\"enum\":\"true\"")
            && raw.contains("\"conf\":\"true\""),
        "原型 size accessor 形：{}",
        raw
    );
    // 三枚举序面（子测③ getter 序＋子测①构造器序＋子测②方法序）
    assert!(
        raw.contains("\"gEnum\":\"NO-THROW\"")
            && raw.contains("\"ctorEnum\":\"NO-THROW\"")
            && raw.contains("\"sliceEnum\":\"NO-THROW\""),
        "枚举序三面：{}",
        raw
    );
    // 实例 own 遮蔽／空 Blob／File 链／slice／裸链宽容器五回归
    assert!(
        raw.contains("\"instOwn\":\"NO-THROW\"")
            && raw.contains("\"emptyBlob\":\"NO-THROW\"")
            && raw.contains("\"fileChain\":\"NO-THROW\"")
            && raw.contains("\"sliceFace\":\"NO-THROW\"")
            && raw.contains("\"bareChain\":\"NO-THROW\"")
            && raw.contains("\"tag\":\"Blob\""),
        "实例/链/slice/裸链回归：{}",
        raw
    );
}
