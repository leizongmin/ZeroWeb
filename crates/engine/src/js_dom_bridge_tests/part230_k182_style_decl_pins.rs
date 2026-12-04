// 刀182 常驻钉测（2026-12-04，wptfyi-dom）：CSSStyleDeclaration 全局构造器——
// WPT webidl/ecmascript-binding/put-forwards.html F2/F5 根因＝`gOPD(
// CSSStyleDeclaration.prototype, 'cssText')` ReferenceError（shim 无该全局）。
// 本刀装 cssom-1 接口对象形：不可构造＋prototype cssText accessor 经 WeakMap
//（_zwMStyleProxy 注册 target/proxy 双键）取回 backing node 直读写 style
// attribute；无注册 this 抛 Illegal invocation。F2/F5/F7 三形重放：own accessor
// 覆写经 set trap own 臂 Reflect.set(_t)（receiver=target）命中 wrapper→转发传
// 播→own data 静默 false。断言形状纪律同 part226-229：JSON dump 转义串形。
// https://www.w3.org/TR/cssom-1/#dom-cssstyledeclaration-csstext

#[test]
fn test_style_declaration_k182_pins() {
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
      var _k182 = {};
      function _shape(o, k) {
        var d = Object.getOwnPropertyDescriptor(o, k);
        if (!d) return 'missing';
        var s = '{g:' + (typeof d.get) + ',s:' + (typeof d.set) + ',e:' + d.enumerable + ',c:' + d.configurable;
        if ('value' in d) {
          var vs = (typeof d.value === 'function') ? 'function'
            : JSON.stringify(d.value === undefined ? 'undef' : String(d.value));
          s += ',v:' + vs;
        }
        return s + '}';
      }
      // 装载形：global 值形 {w:true,e:true,c:true}＋prototype cssText accessor
      _k182['load'] = _shape(globalThis, 'CSSStyleDeclaration');
      _k182['cssTextDesc'] = _shape(CSSStyleDeclaration.prototype, 'cssText');
      // 不可构造：new 与直调均 Illegal constructor TypeError
      var _ct1 = null, _ct2 = null;
      try { new CSSStyleDeclaration(); } catch (e) { _ct1 = e.name; }
      try { CSSStyleDeclaration(); } catch (e) { _ct2 = e.name; }
      _k182['newThrow'] = _ct1 || 'NO-THROW';
      _k182['callThrow'] = _ct2 || 'NO-THROW';
      // 无注册 this（非本厂实例）：get/set 均抛 Illegal invocation TypeError
      var _desc = Object.getOwnPropertyDescriptor(CSSStyleDeclaration.prototype, 'cssText');
      var _ut1 = null, _ut2 = null;
      try { _desc.get.call({}); } catch (e) { _ut1 = e.name; }
      try { _desc.set.call({}, 'x'); } catch (e) { _ut2 = e.name; }
      _k182['getUnreg'] = _ut1 || 'NO-THROW';
      _k182['setUnreg'] = _ut2 || 'NO-THROW';
      // 实例面（this=proxy 直调）：prototype setter 落 style attribute，getter 读回
      var _el = document.createElement('div');
      var _st = _el.style;
      _desc.set.call(_st, 'color: blue');
      _k182['protoSetAttr'] = String(_el.getAttribute('style'));
      _k182['protoSetColor'] = String(_st.color);
      _k182['protoGetText'] = String(_desc.get.call(_st));
      // trap 路回归（工厂 return 重构面）：cssText 写臂原形不回退
      var _el0 = document.createElement('div');
      var _st0 = _el0.style;
      _st0.cssText = 'color: red';
      _k182['trapSetAttr'] = String(_el0.getAttribute('style'));
      _k182['trapSetColor'] = String(_st0.color);
      // F2 形重放：own accessor 覆写（get=protoGet＋wrapper set）→ PutForwards
      // 转发命中 wrapper（setter_called）→ proto setter this=target WeakMap 落库
      var _setterCalled = false;
      Object.defineProperty(_st, 'cssText', {
        get: _desc.get,
        set: function (v) { _setterCalled = true; _desc.set.call(this, v); }
      });
      _el.style = 'color: green';
      _k182['f2Called'] = String(_setterCalled);
      _k182['f2Color'] = String(_st.color);
      // F5 形重放：own set 抛 SyntaxError → PutForwards 转发传播
      var _el5 = document.createElement('div');
      var _st5 = _el5.style;
      var _desc5 = Object.getOwnPropertyDescriptor(CSSStyleDeclaration.prototype, 'cssText');
      Object.defineProperty(_st5, 'cssText', {
        get: _desc5.get,
        set: function (v) { throw new SyntaxError('boom'); }
      });
      var _f5 = 'NO-THROW';
      try { _el5.style = 'color: green'; } catch (e) { _f5 = e.name; }
      _k182['f5Throw'] = _f5;
      // F7 回归：own data {value:null,w:false} → 转发静默失败（throw=false 面），
      // SameObject 缓存保持，cssText 读回 null
      var _el7 = document.createElement('div');
      var _st7 = _el7.style;
      Object.defineProperty(_st7, 'cssText', { value: null, writable: false });
      _el7.style = 'color: green';
      _k182['f7Same'] = String(_el7.style === _st7);
      _k182['f7Read'] = JSON.stringify(_st7.cssText);
      _k182['f7Desc'] = _shape(_st7, 'cssText');
      globalThis.__zwK182Pin = JSON.stringify(_k182);
    "#,
        )
        .unwrap();
    let raw = sandbox.execute("globalThis.__zwK182Pin").unwrap().value;
    // 装载形：global 值形＋prototype cssText accessor
    assert!(
        raw.contains("\"load\":\"{g:undefined,s:undefined,e:true,c:true,v:function}\"")
            && raw.contains("\"cssTextDesc\":\"{g:function,s:function,e:true,c:true}\""),
        "装载形：{}",
        raw
    );
    // 不可构造＋无注册 this 两门全 TypeError
    assert!(
        raw.contains("\"newThrow\":\"TypeError\"")
            && raw.contains("\"callThrow\":\"TypeError\"")
            && raw.contains("\"getUnreg\":\"TypeError\"")
            && raw.contains("\"setUnreg\":\"TypeError\""),
        "构造/this 两门：{}",
        raw
    );
    // 实例面（this=proxy 直调）＋trap 路回归——_styleProxy 闭包走 T49
    // parse-reserialize（尾分号形，既有语义）
    assert!(
        raw.contains("\"protoSetAttr\":\"color: blue;\"")
            && raw.contains("\"protoSetColor\":\"blue\"")
            && raw.contains("\"protoGetText\":\"color: blue;\"")
            && raw.contains("\"trapSetAttr\":\"color: red;\"")
            && raw.contains("\"trapSetColor\":\"red\""),
        "实例直调＋trap 回归：{}",
        raw
    );
    // F2 形重放：wrapper 命中＋转发落库读回
    assert!(
        raw.contains("\"f2Called\":\"true\"") && raw.contains("\"f2Color\":\"green\""),
        "F2 重放：{}",
        raw
    );
    // F5 形重放：SyntaxError 传播
    assert!(raw.contains("\"f5Throw\":\"SyntaxError\""), "F5 重放：{}", raw);
    // F7 回归：静默失败＋SameObject＋null 读回＋desc 保持（defineProperty 部分
    // 描述符缺省 e/c 双 false——JS 语义）
    assert!(
        raw.contains("\"f7Same\":\"true\"")
            && raw.contains("\"f7Read\":\"null\"")
            && raw.contains("\"f7Desc\":\"{g:undefined,s:undefined,e:false,c:false,v:\\\"null\\\"}\""),
        "F7 回归：{}",
        raw
    );
}
