// 刀179 常驻钉测（2026-12-04，wptfyi-dom）：es-exceptions 簇三站点——
// ①DE 实例 stack 规范形（proposal-error-stack-accessor：实例非 own、读面经
//   Error.prototype.stack accessor {get,set,e:false,c:true}、getter own-first→
//   PRIV_STACK 槽 fallback、setter 装 own data {w:true,e:true,c:true}、
//   Error.prototype 本身 no-op）；WPT webidl/ecmascript-binding/es-exceptions/
//   DOMException-stack-accessor.any.js 8 test 面。
// ②Error.isError 覆写（whatwg/webidl#1421：DOMException 判 error；native Error/
//   TypeError 判 true；普通对象/原始值 false）。
// ③docEl pre-insert 守卫（Document 子 → HierarchyRequestError DOMException；
//   WPT exceptions.html "In iframe:" 消费面；part03 detached docEl＋part05 R177
//   synthetic docEl 双刀位——本钉走 createHTMLDocument 路径）。
// 断言形状纪律：JSON dump 内嵌对象是转义串形（part226 同款——raw 文本
// `"...":"{\"g\":...}"`），断言必须按转义形写；JS 字符串拼接字段（typeof 结果
// 直拼）不带引号（`\"g\":function` 非 `\"g\":\"function\"`）。
// https://tc39.es/proposal-error-stack-accessor/
// https://github.com/whatwg/webidl/pull/1421

#[test]
fn test_es_exceptions_k179_pins() {
    use std::sync::{Arc, Mutex};
    use zero_script_sandbox::{Sandbox, V8Sandbox};
    let config = zero_script_sandbox::SandboxConfig {
        persistent_context: true,
        ..Default::default()
    };
    let mut sandbox = V8Sandbox::with_config(config).unwrap();
    // runner 顺序（js_worker.rs install→注 shim）：native 绑定先装——①② 断言面
    // （Error.prototype.stack accessor／Error.isError／native DE Private 槽）全在
    // dom_bindings 侧；后装会被 build_and_register `has_dom_exception` 早退门挡
    // （shim part01b polyfill 先占 globalThis.DOMException → 门判已装 → native 面缺席）。
    // shim 侧 polyfill 只在 absent 时发布（part01b `if (!globalThis.DOMException)`），
    // 先装后注 shim 全局面即 native 构造器（与生产路径同形）。
    assert!(
        sandbox.install_native_bindings(Box::new(|scope, ctx| {
            let dom = std::rc::Rc::new(std::cell::RefCell::new(zero_dom::parse_html(
                "<html><body></body></html>",
            )));
            crate::dom_bindings::install_dom_bindings(scope, ctx, dom);
        })),
        "install native bindings"
    );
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
      var _k179 = {};
      // ① DE 实例 stack 规范形（native DOMException 构造器，PRIV_STACK 空串）
      var _de = new DOMException('m', 'SyntaxError');
      _k179['deOwn'] = String(_de.hasOwnProperty('stack'));
      _k179['deStackType'] = typeof _de.stack;
      var _acc = Object.getOwnPropertyDescriptor(Error.prototype, 'stack');
      _k179['accDesc'] = _acc
        ? '{"g":' + (typeof _acc.get) + ',"s":' + (typeof _acc.set) + ',"e":' + _acc.enumerable + ',"c":' + _acc.configurable + '}'
        : 'undefined';
      var _gv = _acc.get.call(_de);
      _k179['getWorks'] = String(typeof _gv === 'string' && _gv === _de.stack);
      // setter 装 own data {w:true,e:true,c:true}（判据体断言形）
      _acc.set.call(_de, 'custom');
      var _sd = Object.getOwnPropertyDescriptor(_de, 'stack');
      _k179['setDesc'] = _sd
        ? '{"w":' + _sd.writable + ',"e":' + _sd.enumerable + ',"c":' + _sd.configurable + ',"v":' + (_sd.value === 'custom') + '}'
        : 'undefined';
      _k179['setRead'] = String(_de.stack);
      // setter 对 Error.prototype 本身 no-op（仍 accessor 形）
      _acc.set.call(Error.prototype, 'zz');
      var _after = Object.getOwnPropertyDescriptor(Error.prototype, 'stack');
      _k179['protoStillAccessor'] = String(_after && typeof _after.get === 'function');
      // ② is-error（native branding＋DE 品牌槽双轨）
      _k179['isDE'] = String(Error.isError(new DOMException('a', 'Error')));
      _k179['isNative'] = String(Error.isError(new Error('x')));
      _k179['isTypeErr'] = String(Error.isError(new TypeError('x')));
      _k179['isPlain'] = String(Error.isError({}));
      _k179['isPrim'] = String(Error.isError('x'));
      _k179['isNullish'] = String(Error.isError(null));
      // ③ docEl pre-insert 守卫（detached docEl——Document 子 HierarchyRequestError）
      var _d2 = document.implementation.createHTMLDocument('k179');
      var _ex = null;
      try { _d2.documentElement.appendChild(_d2); } catch (e) { _ex = e; }
      _k179['docGuard'] = _ex ? _ex.name : 'NO-THROW';
      _k179['docGuardDE'] = String(_ex instanceof DOMException);
      _k179['docGuardCode'] = String(_ex && _ex.code);
      // 守卫后树未污染（doc 未入 docEl.childNodes）
      _k179['docTreeClean'] = String(_d2.documentElement.childNodes.indexOf(_d2) === -1);
      globalThis.__zwK179Pin = JSON.stringify(_k179);
    "#,
        )
        .unwrap();
    let raw = sandbox.execute("globalThis.__zwK179Pin").unwrap().value;
    // ① DE stack 规范形：实例非 own、读面 string（槽空串）、Error.prototype accessor
    // desc {get fn,set fn,e:false,c:true}、getter 自洽（=== e.stack）、setter 装 own
    // data {w:true,e:true,c:true} 值读回、Error.prototype 本身仍 accessor。
    assert!(
        raw.contains("\"deOwn\":\"false\"")
            && raw.contains("\"deStackType\":\"string\"")
            && raw.contains("\"accDesc\":\"{\\\"g\\\":function,\\\"s\\\":function,\\\"e\\\":false,\\\"c\\\":true}\"")
            && raw.contains("\"getWorks\":\"true\"")
            && raw.contains("\"setDesc\":\"{\\\"w\\\":true,\\\"e\\\":true,\\\"c\\\":true,\\\"v\\\":true}\"")
            && raw.contains("\"setRead\":\"custom\"")
            && raw.contains("\"protoStillAccessor\":\"true\""),
        "DE stack 规范形＋accessor 断言面：{}",
        raw
    );
    // ② is-error：DE 判 true（webidl#1421）、native Error/TypeError 判 true、
    // 普通对象/原始值/nullish 判 false。
    assert!(
        raw.contains("\"isDE\":\"true\"")
            && raw.contains("\"isNative\":\"true\"")
            && raw.contains("\"isTypeErr\":\"true\"")
            && raw.contains("\"isPlain\":\"false\"")
            && raw.contains("\"isPrim\":\"false\"")
            && raw.contains("\"isNullish\":\"false\""),
        "Error.isError 覆写面：{}",
        raw
    );
    // ③ docEl pre-insert 守卫：HierarchyRequestError DOMException、code 3、
    // 树未污染（doc 未入 childNodes）。
    assert!(
        raw.contains("\"docGuard\":\"HierarchyRequestError\"")
            && raw.contains("\"docGuardDE\":\"true\"")
            && raw.contains("\"docGuardCode\":\"3\"")
            && raw.contains("\"docTreeClean\":\"true\""),
        "docEl pre-insert 守卫面：{}",
        raw
    );
}
