// 刀173 常驻钉测（2026-12-04，wptfyi-dom）：setter-argument 四面——WPT webidl
// setter-argument.html 11F 翻面：
// ① Animation.prototype id 真 accessor（旧 gOPD 恒 undefined——ctor 仅 own 槽），
//   Web Animations #animation-id DOMString：invalid this → TypeError、无参/undefined
//   → 'undefined' stringified、'foo' 直存；
// ② Document.prototype body 真算法（part17 k173 块）——spec 步骤 1：null/undefined
//   （IDL HTMLElement? 缺省）→ HierarchyRequestError（旧 k122 generic route 静默
//   own 槽）、非元素对象 → TypeError、invalid this → TypeError；
// ③ window 视口几何 [Replaceable] 写侧（part01 k173 块）——scrollX 族 set 臂
//   CreateDataProperty 覆盖 accessor、screenLeft/screenTop 挂载（getter 0）；
// ④ relList [PutForwards=rel] 写侧（part17 k173 块）——a 原型 accessor 补 set，
//   转发 setAttribute('rel', ...)（undefined→'undefined'）；四原型 accessor 函数
//   对象互异（attributes-accessors unique-function-objects 面）。
// 常驻语料承载＝webidl/ecmascript-binding/setter-argument.html（runner 全链）。
// 沙箱须 register_dom_callbacks 宿主回调（part07 同款）——裸 V8Sandbox 无
// __zw_* 物化臂，createElement/createHTMLDocument 均走宿主桥。
// https://webidl.spec.whatwg.org/#es-attributes
// https://webidl.spec.whatwg.org/#PutForwards
// https://drafts.csswg.org/cssom-view/#extensions-to-the-window-interface

#[test]
fn test_setter_argument_k173_pins() {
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
      var _k173 = {};
      // ① Animation id accessor 面＋行为
      var _animDesc = Object.getOwnPropertyDescriptor(globalThis.Animation.prototype, 'id');
      _k173['animDesc'] = (_animDesc && typeof _animDesc.get === 'function' && typeof _animDesc.set === 'function') ? 'get+set' : 'absent';
      var _anim = new globalThis.Animation();
      _k173['animInit'] = String(_anim.id);
      _animDesc.set.call(_anim);
      _k173['animNoArg'] = String(_anim.id);
      _animDesc.set.call(_anim, 'foo');
      _k173['animStr'] = String(_anim.id);
      try { _animDesc.set.call(undefined); _k173['animInvalid'] = 'no-throw'; }
      catch (e) { _k173['animInvalid'] = e.constructor.name; }
      // ② Document body setter 面＋行为（new Document() 无 documentElement → HRE）
      var _bodyDesc = Object.getOwnPropertyDescriptor(globalThis.Document.prototype, 'body');
      _k173['bodyDesc'] = (_bodyDesc && typeof _bodyDesc.get === 'function' && typeof _bodyDesc.set === 'function') ? 'get+set' : 'absent';
      var _ndoc = new globalThis.Document();
      try { _bodyDesc.set.call(_ndoc); _k173['bodyNoArg'] = 'no-throw'; }
      catch (e) { _k173['bodyNoArg'] = (e && e.name) ? e.name : e.constructor.name; }
      try { _bodyDesc.set.call(_ndoc, undefined); _k173['bodyUndef'] = 'no-throw'; }
      catch (e) { _k173['bodyUndef'] = (e && e.name) ? e.name : e.constructor.name; }
      try { _bodyDesc.set.call(_ndoc, 'text'); _k173['bodyStr'] = 'no-throw'; }
      catch (e) { _k173['bodyStr'] = e.constructor.name; }
      try { _bodyDesc.set.call({}); _k173['bodyInvalid'] = 'no-throw'; }
      catch (e) { _k173['bodyInvalid'] = e.constructor.name; }
      // 真 replace/append 面：div → HRE、body 元素 → 落位（setter 步骤 4/5）。
      // createHTMLDocument 文档（宿主回调注册后物化臂可用）。
      var _hdoc = globalThis.document.implementation.createHTMLDocument('');
      try { _bodyDesc.set.call(_hdoc, _hdoc.createElement('div')); _k173['bodyDiv'] = 'no-throw'; }
      catch (e) { _k173['bodyDiv'] = (e && e.name) ? e.name : e.constructor.name; }
      var _nb = _hdoc.createElement('body');
      _bodyDesc.set.call(_hdoc, _nb);
      _k173['bodyAppend'] = String(_hdoc.body === _nb);
      // ③ window [Replaceable] 写侧
      var _sxDesc = Object.getOwnPropertyDescriptor(globalThis, 'scrollX');
      _k173['scrollXDesc'] = (_sxDesc && typeof _sxDesc.set === 'function') ? 'has-set' : 'absent';
      _sxDesc.set.call(globalThis);
      _k173['scrollXAfter'] = String(globalThis.scrollX);
      var _slDesc = Object.getOwnPropertyDescriptor(globalThis, 'screenLeft');
      _k173['screenLeftDesc'] = (_slDesc && typeof _slDesc.get === 'function' && typeof _slDesc.set === 'function') ? 'get+set' : 'absent';
      _k173['screenLeftInit'] = String(globalThis.screenLeft);
      var _stDesc = Object.getOwnPropertyDescriptor(globalThis, 'screenTop');
      _k173['screenTopDesc'] = (_stDesc && typeof _stDesc.set === 'function') ? 'has-set' : 'absent';
      // ④ relList PutForwards 写侧＋四原型 accessor 互异
      var _rlDesc = Object.getOwnPropertyDescriptor(globalThis.HTMLAnchorElement.prototype, 'relList');
      _k173['relListDesc'] = (_rlDesc && typeof _rlDesc.set === 'function') ? 'has-set' : 'absent';
      var _a = globalThis.document.createElement('a');
      _k173['relListInit'] = String(_a.relList.length);
      _rlDesc.set.call(_a);
      _k173['relListAfter'] = String(_a.relList.length) + ':' + String(_a.relList[0]);
      _rlDesc.set.call(_a, 'tag');
      _k173['relListStr'] = String(_a.relList[0]);
      try { _rlDesc.set.call({}); _k173['relListInvalid'] = 'no-throw'; }
      catch (e) { _k173['relListInvalid'] = e.constructor.name; }
      var _seen = [], _dup = false;
      var _rlIfaces = ['HTMLAnchorElement', 'HTMLAreaElement', 'HTMLLinkElement', 'HTMLFormElement'];
      for (var i = 0; i < _rlIfaces.length; i++) {
        var d = Object.getOwnPropertyDescriptor(globalThis[_rlIfaces[i]].prototype, 'relList');
        if (!d || typeof d.set !== 'function') { _dup = true; break; }
        if (_seen.indexOf(d.set) !== -1) { _dup = true; break; }
        _seen.push(d.set);
      }
      _k173['relListUnique'] = _dup ? 'dup' : 'unique';
      globalThis.__k173 = JSON.stringify(_k173);
"#,
        )
        .unwrap();
    let raw = sandbox.execute("globalThis.__k173").unwrap().value;
    // ① Animation id
    assert!(
        raw.contains("\"animDesc\":\"get+set\""),
        "Animation.prototype id 必须有 get+set accessor（旧 gOPD 恒 undefined＝4F 根因）：{}",
        raw
    );
    assert!(
        raw.contains("\"animInit\":\"\"") && raw.contains("\"animNoArg\":\"undefined\""),
        "Animation id 初值 ''＋无参 set → 'undefined' stringified（setter-argument String 面）：{}",
        raw
    );
    assert!(
        raw.contains("\"animStr\":\"foo\""),
        "Animation id set('foo') 直存：{}", raw
    );
    assert!(
        raw.contains("\"animInvalid\":\"TypeError\""),
        "Animation id set invalid this → TypeError：{}", raw
    );
    // ② Document body
    assert!(
        raw.contains("\"bodyDesc\":\"get+set\""),
        "Document.prototype body 必须有 get+set（k122 generic route 替换面）：{}", raw
    );
    assert!(
        raw.contains("\"bodyNoArg\":\"HierarchyRequestError\"")
            && raw.contains("\"bodyUndef\":\"HierarchyRequestError\""),
        "body set 无参/undefined → HierarchyRequestError（spec 步骤 1；旧静默 no-op＝2F 根因）：{}",
        raw
    );
    assert!(
        raw.contains("\"bodyStr\":\"TypeError\""),
        "body set 非元素对象 → TypeError（IDL 转换层）：{}", raw
    );
    assert!(
        raw.contains("\"bodyInvalid\":\"TypeError\""),
        "body set invalid this → TypeError：{}", raw
    );
    assert!(
        raw.contains("\"bodyDiv\":\"HierarchyRequestError\""),
        "body set div → HierarchyRequestError（非 body/frameset 元素面）：{}", raw
    );
    assert!(
        raw.contains("\"bodyAppend\":\"true\""),
        "body set body 元素 append 落位（createHTMLDocument 面恒等）：{}", raw
    );
    // ③ window 几何
    assert!(
        raw.contains("\"scrollXDesc\":\"has-set\"") && raw.contains("\"scrollXAfter\":\"undefined\""),
        "window.scrollX [Replaceable] set CreateDataProperty（旧 get-only＝1F 根因）：{}", raw
    );
    assert!(
        raw.contains("\"screenLeftDesc\":\"get+set\"") && raw.contains("\"screenLeftInit\":\"0\""),
        "window.screenLeft 挂载 get+set（getter 0；旧未挂载＝1F 根因）：{}", raw
    );
    assert!(
        raw.contains("\"screenTopDesc\":\"has-set\""),
        "window.screenTop set 侧在案：{}", raw
    );
    // ④ relList PutForwards
    assert!(
        raw.contains("\"relListDesc\":\"has-set\""),
        "HTMLAnchorElement.prototype relList 必须有 set（旧 get-only＝2F 根因）：{}", raw
    );
    assert!(
        raw.contains("\"relListInit\":\"0\"") && raw.contains("\"relListAfter\":\"1:undefined\""),
        "relList set 无参 → rel 属性 'undefined'（length 1＋[0]='undefined'）：{}", raw
    );
    assert!(
        raw.contains("\"relListStr\":\"tag\""),
        "relList set('tag') 转发 rel 反射：{}", raw
    );
    assert!(
        raw.contains("\"relListInvalid\":\"TypeError\""),
        "relList set invalid this → TypeError：{}", raw
    );
    assert!(
        raw.contains("\"relListUnique\":\"unique\""),
        "四原型 relList accessor 函数对象互异（attributes-accessors unique-function-objects 面）：{}",
        raw
    );
}
