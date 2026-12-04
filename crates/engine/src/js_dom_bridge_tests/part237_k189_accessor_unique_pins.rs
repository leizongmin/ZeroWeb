// 刀189 常驻钉测（2026-12-05，wptfyi-dom）：attributes accessors 唯一函数对象——
// WPT webidl/ecmascript-binding/attributes-accessors-unique-function-objects.html
// 「For attributes, each copy of the accessor property has distinct built-in
// function objects for its getters and setters」＝全窗口审计：遍历 window 全部
// 接口原型的 accessor descriptor，get/set 函数对象两两身份不得重复（WebIDL
// https://webidl.spec.whatwg.org/#idl-attributes 每份 accessor 属性拷贝独立内建
// 函数对象）。本钉即普查器：WeakMap 身份表收集重复，dupCount=0 为绿；红时 panic
// 消息携带全量重复位置清单供归因。
// https://webidl.spec.whatwg.org/#idl-attributes

#[test]
fn test_accessor_unique_function_objects_k189_census() {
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
      var _k189 = { protos: 0, accessors: 0, dupCount: 0, dups: [] };
      var _seenProtos = new WeakSet([Function.prototype]);
      var _fnIdx = new Map();
      var _locs = [];
      function _note(fn, locStr) {
        _k189.accessors++;
        var _i = _fnIdx.get(fn);
        if (_i === undefined) { _i = _locs.length; _fnIdx.set(fn, _i); _locs.push([]); }
        _locs[_i].push(locStr);
      }
      for (const windowKey of Object.getOwnPropertyNames(window)) {
        const windowValue = window[windowKey];
        if (typeof windowValue !== 'function') continue;
        const proto = windowValue.prototype;
        if (!proto || _seenProtos.has(proto)) continue;
        _seenProtos.add(proto);
        _k189.protos++;
        for (const key of Object.getOwnPropertyNames(proto)) {
          const desc = Object.getOwnPropertyDescriptor(proto, key);
          if (!desc) continue;
          if (desc.get) _note(desc.get, windowKey + '.' + key + ':[[Get]]');
          if (desc.set) _note(desc.set, windowKey + '.' + key + ':[[Set]]');
        }
      }
      for (var _j = 0; _j < _locs.length; _j++) {
        if (_locs[_j].length > 1) { _k189.dupCount++; _k189.dups.push(_locs[_j]); }
      }
      globalThis.__zwK189Census = JSON.stringify(_k189);
    "#,
        )
        .unwrap();
    let raw = sandbox.execute("globalThis.__zwK189Census").unwrap().value;
    eprintln!("K189-CENSUS {}", raw);
    // 普查有效性面：窗口接口原型与 accessor 拷贝必须成规模，防枚举空转假绿。
    let protos: u32 = raw
        .split("\"protos\":")
        .nth(1)
        .and_then(|s| s.split(',').next())
        .and_then(|s| s.parse().ok())
        .unwrap_or(0);
    let accessors: u32 = raw
        .split("\"accessors\":")
        .nth(1)
        .and_then(|s| s.split(',').next())
        .and_then(|s| s.parse().ok())
        .unwrap_or(0);
    assert!(
        protos >= 50 && accessors >= 100,
        "普查规模不足（protos={} accessors={}）——枚举面失效假绿风险：{}",
        protos,
        accessors,
        raw
    );
    // 刀面：全窗口 accessor get/set 函数对象零重复。
    assert!(
        raw.contains("\"dupCount\":0"),
        "accessor 函数对象重复面：{}",
        raw
    );
}
