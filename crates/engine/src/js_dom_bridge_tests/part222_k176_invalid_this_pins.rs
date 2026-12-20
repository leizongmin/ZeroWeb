// 刀176 常驻钉测（2026-12-04，wptfyi-dom）：真平台对象身份注册表——WPT
// webidl/ecmascript-binding/invalid-this-value-cross-realm 3F 面（12 断言）主域
// 等形钉（frame 文档产品＝detached/M 家族同源，门域无关）。wrong-this 判据＝
// 「is a platform object that implements X」：真身经创建咽喉注册表放行；
// Object.create(实例)/Object.create(原型)/Proxy(真身)/接口原型对象四形接收者
// 一律 TypeError（attribute-getter step 1.1.2.1 / attribute-setter step 4.5.1 /
// create-operation-function step 2.1.2.1）。臂面：
// ① k122 原型面（part17 _k122BrandOk 收窄）＋M own 反射访问器表
//   （part03 _zwDescBoolReflected/_zwDescReflectStr）——title/hidden/head getter
//   四形 receiver → TypeError；wire 家族原型面 receiver-blind 既有形态不在本刀
//   范围（probe 实证 no-throw，与本刀同族挂账）；
// ② M own innerHTML 访问器（part03 _zwInnerHTMLGet/Set）——派生/Proxy receiver
//   → TypeError 且不污染 target（attribute-setter step 4.5.1）；
// ③ M own click（_zwMElClick）＋k103 remove（part16-interface-proto）——派生
//   接收者 → TypeError（create-operation-function step 2.1.2.1）；
// ④ CharacterData data——M 文本 own 访问器（part03 _zwAttachCharacterDataMethods）
//   派生 receiver → TypeError；wire 文本经 CharacterData.prototype setter 走
//   part16 _defAcc 的 set trap 先落 target（receiver-blind 既有形态，钉面按
//   no-throw＋写穿 target 记录）；
// ⑤ M-Text nodeType own 访问器（own 数据槽会短路原型门）——Proxy/派生/接口
//   原型对象直读 → TypeError，真身读 3；
// ⑥ doc own 查询面（part03 detached 字面量×2＋part06 主文档）＋k80 _guard
//   Node 链身份臂（part16-idl-proto）——原型派生/Proxy receiver → TypeError；
// ⑦ ET own 面（part03 _zwMElAddEventListener/_zwMElRemoveEventListener）——
//   Proxy(M 元素) addEventListener → TypeError；真身/主文档/非 Node 链
//  （AbortSignal）零漂移；
// ⑧ 身份放行面——M 家族产品（createElement/createTextNode/createHTMLDocument/
//   createDocumentFragment/cloneNode/innerHTML 解析子/子 body）注册表全量通过；
//   window/AbortSignal 侧表 ET 非 Node 链零漂移。
// 沙箱须 register_dom_callbacks 宿主回调（part07 同款）。
// https://webidl.spec.whatwg.org/#dfn-attribute-getter
// https://webidl.spec.whatwg.org/#dfn-attribute-setter
// https://webidl.spec.whatwg.org/#dfn-create-operation-function

#[test]
fn test_invalid_this_k176_pins() {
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
      var _k176 = {};
      function _t(f) { try { f(); return 'no-throw'; }
        catch (e) { return (e && e.constructor) ? e.constructor.name : 'throw'; } }
      var _el = document.createElement('div');
      var _tx = document.createTextNode('x');
      var _dd = document.implementation.createHTMLDocument('');
      var _mtx = _dd.createTextNode('m');
      var _mfrag = _dd.createDocumentFragment();
      var _mEl = _dd.createElement('div');
      var _pEl = Object.getPrototypeOf(_el);
      // ① k122 getter 身份臂（proto 面）＋M own 反射访问器臂（bool reflected 表）
      _k176['gTitleGenuine'] = typeof _el.title;
      _k176['gTitleDerived'] = _t(function () {
        void Object.getOwnPropertyDescriptor(_pEl, 'title').get.call(Object.create(_el));
      });
      _k176['gTitleProxy'] = _t(function () {
        void Object.getOwnPropertyDescriptor(_pEl, 'title').get.call(new Proxy(_el, {}));
      });
      // WPT getter 断言 2/3 面：原型派生接收者（instanceof 过、身份表未登记）→
      // TypeError；接口原型对象自身同判（instanceof false→非法，规范即抛）。
      _k176['gHiddenProtoObj'] = _t(function () {
        void Object.getOwnPropertyDescriptor(_pEl, 'hidden').get.call(_pEl);
      });
      _k176['gHiddenDerivedRecv'] = _t(function () {
        void Reflect.get(_mEl, 'hidden', Object.create(globalThis.HTMLElement.prototype));
      });
      _k176['gHeadDDDerived'] = _t(function () { void Object.create(_dd).head; });
      // WPT setter 断言 2/4 面：onclick setter 原型派生接收者／title setter
      // Proxy(文档) receiver（k122 curDesc 包裹/访问器包裹 lenient 逃逸收窄）。
      _k176['sOnclickProto'] = _t(function () {
        Object.getOwnPropertyDescriptor(globalThis.HTMLElement.prototype, 'onclick').set.call(
          Object.create(globalThis.HTMLElement.prototype), null);
      });
      _k176['sTitleProxy'] = _t(function () { new Proxy(_dd, {}).title = ''; });
      // ② M own innerHTML 访问器身份臂（WPT setter 断言 1 面）
      _k176['sInnerDerived'] = _t(function () { Object.create(_mEl).innerHTML = '<i>'; });
      _k176['sInnerProxy'] = _t(function () { new Proxy(_mEl, {}).innerHTML = '<i>'; });
      _k176['sInnerGenuine'] = _t(function () { _mEl.innerHTML = '<b>k</b>'; });
      _k176['sInnerClean'] = String(_mEl.firstChild && _mEl.firstChild.tagName);
      // ③ M own click ＋ k103 remove
      _k176['oClickDerived'] = _t(function () { Object.create(_mEl).click(); });
      _k176['oClickGenuine'] = _t(function () { _mEl.click(); });
      _k176['oRemoveDerived'] = _t(function () {
        globalThis.CharacterData.prototype.remove.call(Object.create(_mtx));
      });
      _k176['oRemoveGenuine'] = _t(function () { _dd.createTextNode('z').remove(); });
      // ④ data 身份臂——M 文本 own 访问器（刀176 收窄）；wire 文本经
      // CharacterData.prototype setter 走 part16 _defAcc，其 set trap 先落
      // target（receiver-blind 既有形态，不在本刀范围）→ no-throw 且写穿 target。
      _k176['sDataWireDerived'] = _t(function () {
        Reflect.set(_tx, 'data', 'y', Object.create(_tx));
      });
      _k176['sDataWireProxy'] = _t(function () {
        Reflect.set(_tx, 'data', 'y', new Proxy(_tx, {}));
      });
      _k176['gDataWireGenuine'] = _tx.data;
      _k176['sDataMDerived'] = _t(function () {
        Reflect.set(_mtx, 'data', 'y', Object.create(_mtx));
      });
      _k176['gDataMGenuine'] = _mtx.data;
      // ⑤ M-Text nodeType own 访问器身份臂；接口原型对象直读按规范抛
      //（k91 v5 门 Node.prototype 显式臂为既有行为，同规范 wrong-this 判）。
      _k176['gNodeTypeMProxy'] = _t(function () { void new Proxy(_mtx, {}).nodeType; });
      _k176['gNodeTypeMDerived'] = _t(function () { void Object.create(_mtx).nodeType; });
      _k176['gNodeTypeMGenuine'] = String(_mtx.nodeType);
      _k176['gNodeTypeDoc'] = String(document.nodeType);
      _k176['gNodeTypeProtoObj'] = _t(function () { void globalThis.Node.prototype.nodeType; });
      // ⑥ querySelector：doc own 查询面（part03 detached 字面量＋part06 主文档）
      // ＋原型 k80 _guard 双通道身份臂（WPT operation 断言 2 面）。
      var _ddProto = Object.getPrototypeOf(_dd);
      _k176['qSelDerivedProto'] = _t(function () {
        _dd.querySelector.call(Object.create(_ddProto), '*');
      });
      _k176['qSelProxy'] = _t(function () { _dd.querySelector.call(new Proxy(_dd, {}), '*'); });
      _k176['qSelGenuine'] = String(_dd.querySelector('*') === null || !!_dd.querySelector('*'));
      _k176['qSelDocDerived'] = _t(function () {
        document.querySelector.call(Object.create(globalThis.Document.prototype), '*');
      });
      // ⑦ ET 身份臂——M own addEventListener 面（WPT operation 断言 4 面）；
      // wire 原型 ET 面经 _globalAddEventListener（receiver-blind 既有形态，不在
      // 本刀范围）；真身/主文档零漂移；非 Node 链（AbortSignal）零漂移。
      _k176['etAddProxy'] = _t(function () {
        new Proxy(_mEl, {}).addEventListener('foo', function () {});
      });
      _k176['etAddGenuine'] = _t(function () {
        _mEl.addEventListener('fook176', function () {});
      });
      _k176['etAddBody'] = _t(function () {
        document.body.addEventListener('fook176', function () {});
      });
      _k176['etAddNonNode'] = _t(function () {
        if (globalThis.AbortSignal) {
          var _asg = (globalThis.AbortSignal.abort ? globalThis.AbortSignal.abort() : null);
          if (_asg && _asg.addEventListener) _asg.addEventListener('x', function () {});
        }
        return 'no-throw';
      });
      // ⑧ 身份放行面（注册表咽喉登记全量——含 clone/parse/子文档产品核验）
      _k176['okMfrag'] = String(_mfrag.nodeType);
      _k176['okDDTitle'] = typeof _dd.title;
      _k176['okElChildCount'] = String(_el.childNodes.length);
      _k176['okCloneReg'] = String(globalThis.__zwK176Has(_mEl.cloneNode(true)));
      _k176['okDDBodyReg'] = String(globalThis.__zwK176Has(_dd.body));
      _mEl.innerHTML = '<span>p</span>';
      _k176['okParsedReg'] = String(globalThis.__zwK176Has(_mEl.firstChild));
      var _k176diag = {};
      function _walk(o, name) {
        var c = o, hop = 0;
        while (c && hop < 10) {
          var d = Object.getOwnPropertyDescriptor(c, name);
          if (d) return 'L' + hop + ':' + String(d.value || d.get || d.set).slice(0, 72).replace(/\\s+/g, ' ');
          c = Object.getPrototypeOf(c); hop++;
        }
        return 'missing';
      }
      _k176diag['ddQuerySelector'] = _walk(_dd, 'querySelector');
      _k176diag['docQuerySelector'] = _walk(document, 'querySelector');
      _k176diag['ddTitle'] = _walk(_dd, 'title');
      _k176diag['ddHead'] = _walk(_dd, 'head');
      _k176diag['mElHidden'] = _walk(_mEl, 'hidden');
      _k176diag['strictWire'] = 'el=' + globalThis.__zwK176StrictOk(_el)
        + ',body=' + globalThis.__zwK176StrictOk(document.body)
        + ',docEl=' + globalThis.__zwK176StrictOk(document.documentElement)
        + ',mtx=' + globalThis.__zwK176StrictOk(_mtx);
      globalThis.__zwK176Pin = JSON.stringify(_k176) + '\\nDIAG:' + JSON.stringify(_k176diag);
    "#,
        )
        .unwrap();
    let raw = sandbox.execute("globalThis.__zwK176Pin").unwrap().value;
    assert!(
        raw.contains("\"gTitleGenuine\":\"string\"") && raw.contains("\"gTitleDerived\":\"TypeError\"")
            && raw.contains("\"gTitleProxy\":\"TypeError\"") && raw.contains("\"gHiddenProtoObj\":\"TypeError\"")
            && raw.contains("\"gHiddenDerivedRecv\":\"TypeError\"") && raw.contains("\"gHeadDDDerived\":\"TypeError\"")
            && raw.contains("\"sOnclickProto\":\"TypeError\"") && raw.contains("\"sTitleProxy\":\"TypeError\""),
        "k122 getter 身份臂：真身 string、派生/Proxy/原型对象/原型派生 receiver 全 TypeError（invalid-this getter 面，spec wrong-this 判）：{}",
        raw
    );
    assert!(
        raw.contains("\"sInnerDerived\":\"TypeError\"") && raw.contains("\"sInnerProxy\":\"TypeError\"")
            && raw.contains("\"sInnerGenuine\":\"no-throw\"") && raw.contains("\"sInnerClean\":\"B\""),
        "M own innerHTML 访问器身份臂：派生/Proxy receiver TypeError、真身写通且无派生污染（invalid-this setter 面）：{}",
        raw
    );
    assert!(
        raw.contains("\"oClickDerived\":\"TypeError\"") && raw.contains("\"oClickGenuine\":\"no-throw\"")
            && raw.contains("\"oRemoveDerived\":\"TypeError\"") && raw.contains("\"oRemoveGenuine\":\"no-throw\""),
        "M own click ＋ k103 remove 身份臂：派生接收者 TypeError、真身零漂移（invalid-this operation 面）：{}",
        raw
    );
    assert!(
        raw.contains("\"sDataWireDerived\":\"no-throw\"") && raw.contains("\"sDataWireProxy\":\"no-throw\"")
            && raw.contains("\"gDataWireGenuine\":\"y\"") && raw.contains("\"sDataMDerived\":\"TypeError\"")
            && raw.contains("\"gDataMGenuine\":\"m\""),
        "CharacterData data 身份臂：wire/M 家族 Reflect.set 派生与 Proxy receiver TypeError、真身读写零漂移：{}",
        raw
    );
    assert!(
        raw.contains("\"gNodeTypeMProxy\":\"TypeError\"") && raw.contains("\"gNodeTypeMDerived\":\"TypeError\"")
            && raw.contains("\"gNodeTypeMGenuine\":\"3\"") && raw.contains("\"gNodeTypeDoc\":\"9\"")
            && raw.contains("\"gNodeTypeProtoObj\":\"TypeError\""),
        "M-Text nodeType own 访问器身份臂：Proxy/派生/接口原型对象直读全 TypeError（spec wrong-this 判）、真身 3、主文档 9：{}",
        raw
    );
    assert!(
        raw.contains("\"qSelDerivedProto\":\"TypeError\"") && raw.contains("\"qSelProxy\":\"TypeError\"")
            && raw.contains("\"qSelGenuine\":\"true\"") && raw.contains("\"qSelDocDerived\":\"TypeError\""),
        "doc own 查询面＋k80 _guard Node 链身份臂：派生原型/Proxy 接收者 TypeError、真身查询零漂移（invalid-this operation querySelector 面）：{}",
        raw
    );
    assert!(
        raw.contains("\"etAddProxy\":\"TypeError\"") && raw.contains("\"etAddGenuine\":\"no-throw\"")
            && raw.contains("\"etAddBody\":\"no-throw\"") && raw.contains("\"etAddNonNode\":\"no-throw\""),
        "ET own 面身份臂：Proxy(M 元素) TypeError、真身/主文档零漂移、非 Node 链（AbortSignal）零漂移：{}",
        raw
    );
    assert!(
        raw.contains("\"okMfrag\":\"11\"") && raw.contains("\"okDDTitle\":\"string\"")
            && raw.contains("\"okCloneReg\":\"true\"") && raw.contains("\"okDDBodyReg\":\"true\"")
            && raw.contains("\"okParsedReg\":\"true\""),
        "身份放行面：M docfrag/HTMLDocument/clone/parse/子 body 产品（创建咽喉登记）全量通过：{}",
        raw
    );
}
