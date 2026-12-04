// 刀183 常驻钉测（2026-12-04，wptfyi-dom）：BufferSource [AllowResizable] 边界——
// WPT webidl/ecmascript-binding/allow-resizable.html 2F 根因＝Response/Request body
// 提取（_zwResponseBodyBytes 共享路径）与 TextEncoder.encodeInto destination 均无
// resizable/growable 拒绝门（V8 150 底座 resizable ArrayBuffer / growable SAB 原生
// 可构造，两测 did not throw）。本刀装门：resizable AB / growable SAB 背书（本体或
// 视图）抛 TypeError；fixed AB / fixed SAB（AllowShared 面）不拦。断言形状纪律同
// part226-230：JSON dump 转义串形。
// https://webidl.spec.whatwg.org/#AllowResizable

#[test]
fn test_allow_resizable_k183_pins() {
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
      var _k183 = {};
      function _cap(name, fn) {
        try { fn(); _k183[name] = 'NO-THROW'; } catch (e) { _k183[name] = e.name; }
      }
      // V8 底座探针：resizable AB / growable SAB 可构造＋属性真值（刀门前提）
      var _rab = new ArrayBuffer(16, { maxByteLength: 1024 });
      _k183['rabResizable'] = String(_rab.resizable === true);
      _k183['rabMax'] = String(_rab.maxByteLength);
      var _gsab = new SharedArrayBuffer(16, { maxByteLength: 1024 });
      _k183['gsabGrowable'] = String(_gsab.growable === true);
      // 测试页 sab.js 通道：shared WebAssembly.Memory buffer 构造器身份
      var _wamem = 'MISSING';
      try { _wamem = new WebAssembly.Memory({ shared: true, initial: 0, maximum: 0 }).buffer.constructor.name; }
      catch (e) { _wamem = 'THROW:' + e.name; }
      _k183['wamemSab'] = _wamem;
      // Response/Request 共享门（_zwResponseBodyBytes 入口）：
      // resizable/growable 背书（本体/视图/DataView）→ TypeError
      _cap('respRabView', function () { new Response(new Uint8Array(_rab)); });
      _cap('respRabBody', function () { new Response(_rab); });
      _cap('respRabDataView', function () { new Response(new DataView(_rab)); });
      _cap('respGsabView', function () { new Response(new Uint8Array(_gsab)); });
      // fixed AB / fixed SAB 不拦（spec 无注解拒绝面仅 resizable/growable）
      _cap('respFixedView', function () { new Response(new Uint8Array(new ArrayBuffer(16))); });
      _cap('respFixedSabView', function () { new Response(new Uint8Array(new SharedArrayBuffer(16))); });
      // Request 面（共享路径第二调用方）
      _cap('reqRabView', function () { new Request('https://example.com/', { method: 'POST', body: new Uint8Array(_rab) }); });
      _cap('reqGsabView', function () { new Request('https://example.com/', { method: 'POST', body: new Uint8Array(_gsab) }); });
      _cap('reqFixedView', function () { new Request('https://example.com/', { method: 'POST', body: new Uint8Array(new ArrayBuffer(16)) }); });
      // encodeInto 门：growable SAB / resizable AB 背书 destination → TypeError
      var _enc = new TextEncoder();
      _cap('encGsab', function () { _enc.encodeInto('foobar', new Uint8Array(_gsab)); });
      _cap('encRab', function () { _enc.encodeInto('foobar', new Uint8Array(_rab)); });
      // fixed 背书不拦：read/written 照常返回，字节落位
      _cap('encFixed', function () {
        var d = new Uint8Array(16);
        var r = _enc.encodeInto('foobar', d);
        _k183['encFixedRw'] = r.read + '/' + r.written + '/' + String(d[0]);
      });
      _cap('encFixedSab', function () { _enc.encodeInto('foobar', new Uint8Array(new SharedArrayBuffer(16))); });
      globalThis.__zwK183Pin = JSON.stringify(_k183);
    "#,
        )
        .unwrap();
    let raw = sandbox.execute("globalThis.__zwK183Pin").unwrap().value;
    // V8 底座探针：resizable/growable 属性真值＋sab.js WAMemory 通道
    assert!(
        raw.contains("\"rabResizable\":\"true\"")
            && raw.contains("\"rabMax\":\"1024\"")
            && raw.contains("\"gsabGrowable\":\"true\"")
            && raw.contains("\"wamemSab\":\"SharedArrayBuffer\""),
        "V8 底座探针：{}",
        raw
    );
    // Response 门：resizable/growable 背书全 TypeError（本体/视图/DataView/SAB）
    assert!(
        raw.contains("\"respRabView\":\"TypeError\"")
            && raw.contains("\"respRabBody\":\"TypeError\"")
            && raw.contains("\"respRabDataView\":\"TypeError\"")
            && raw.contains("\"respGsabView\":\"TypeError\""),
        "Response 门：{}",
        raw
    );
    // fixed AB / fixed SAB 不拦
    assert!(
        raw.contains("\"respFixedView\":\"NO-THROW\"")
            && raw.contains("\"respFixedSabView\":\"NO-THROW\""),
        "Response fixed 放行：{}",
        raw
    );
    // Request 面（共享路径第二调用方）：拒绝门同形＋fixed 放行
    assert!(
        raw.contains("\"reqRabView\":\"TypeError\"")
            && raw.contains("\"reqGsabView\":\"TypeError\"")
            && raw.contains("\"reqFixedView\":\"NO-THROW\""),
        "Request 门：{}",
        raw
    );
    // encodeInto 门：growable SAB / resizable AB 背书 TypeError
    assert!(
        raw.contains("\"encGsab\":\"TypeError\"") && raw.contains("\"encRab\":\"TypeError\""),
        "encodeInto 门：{}",
        raw
    );
    // fixed 背书不拦：read/written 照常＋字节落位（'f'=102）
    assert!(
        raw.contains("\"encFixed\":\"NO-THROW\"")
            && raw.contains("\"encFixedRw\":\"6/6/102\"")
            && raw.contains("\"encFixedSab\":\"NO-THROW\""),
        "encodeInto fixed 放行：{}",
        raw
    );
}
