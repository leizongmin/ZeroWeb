// 刀177 常驻钉测（2026-12-04，wptfyi-dom）：document.all HTMLAllCollection 落形
//——WPT webidl/ecmascript-binding/global-object-implicit-this-value.any 3F 面
//（getter/setter/operation 以 document.all 为 this 须 TypeError）。根因＝旧 shim
// 无 document.all（恒 undefined），window [Global] 三成员的 sloppy 门在函数入口
// 被 this-rule 替换 nullish→globalThis 放行＝"did not throw"（zz-k177-probe
// 两轮实证：undef=ok / obj=THROW 分裂）。刀形＝主文档 proxy get/has trap 顶部
// 'all' own 臂（own IDL 属性优先于 named properties），集合体复用
// _liveQueryCollection(null, _zwDocAllElements) 全形 HTMLCollection 语义，
// per-document 单例缓存身份稳定；三成员既有门（document/name 恒等门＋focus
// k139 门）对对象 this 自然抛，无需新门。
// FIXME: [[IsHTMLDDA]] 语义（typeof 'undefined'/ToBoolean false/宽松等值 null）
// 纯 JS 不可仿真＝引擎级 DDA 刀挂账（k174 起在案）；钉面按当前可实现形断言。
// iframe 子文档 proxy 未挂本臂（主文档 only）。
// https://html.spec.whatwg.org/multipage/legacy-dom-extensions.html#dom-document-all
// https://webidl.spec.whatwg.org/#dfn-attribute-getter
// https://webidl.spec.whatwg.org/#dfn-attribute-setter
// https://webidl.spec.whatwg.org/#dfn-create-operation-function

#[test]
fn test_document_all_k177_pins() {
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
      var _k177 = {};
      function _t(f) { try { f(); return 'no-throw'; }
        catch (e) { return (e && e.constructor) ? e.constructor.name : 'throw'; } }
      // 落形面：对象、非 undefined/null、身份稳定、'all' in document、集合形
      var _dall = document.all;
      _k177['typeOf'] = typeof _dall;
      _k177['notNullish'] = String(_dall !== undefined && _dall !== null);
      _k177['identity'] = String(_dall === document.all);
      _k177['inDoc'] = String('all' in document);
      _k177['isColl'] = String(!!_dall && typeof _dall.length === 'number'
        && typeof _dall.item === 'function' && typeof _dall.namedItem === 'function');
      _k177['itemOut'] = String(_dall.item(999));
      _k177['item0Node'] = String(_dall.item(0) && _dall.item(0).nodeType);
      _k177['namedMiss'] = String(_dall.namedItem('zzk177'));
      // invalid-this 三面（WPT 判据等形）：对象 this → TypeError
      _k177['gDocDall'] = _t(function () {
        void Object.getOwnPropertyDescriptor(window, 'document').get.call(document.all);
      });
      _k177['sNameDall'] = _t(function () {
        Object.getOwnPropertyDescriptor(window, 'name').set.call(document.all, 'zz');
      });
      _k177['oFocusDall'] = _t(function () { globalThis.focus.call(document.all); });
      // nullish→隐式全局既有零漂移面（WPT 同页 last block P 面——sloppy this-rule
      // 替换承担 spec nullish 臂；'name' set 用空串防写脏）
      _k177['gDocUndef'] = _t(function () {
        void Object.getOwnPropertyDescriptor(window, 'document').get.call(undefined);
      });
      _k177['sNameUndef'] = _t(function () {
        Object.getOwnPropertyDescriptor(window, 'name').set.call(undefined, '');
      });
      _k177['oFocusUndef'] = _t(function () { globalThis.focus.call(undefined); });
      // 普通对象 this 仍抛（非 nullish 不替换——既有门零漂移）
      _k177['gDocObj'] = _t(function () {
        void Object.getOwnPropertyDescriptor(window, 'document').get.call({});
      });
      _k177['sNameObj'] = _t(function () {
        Object.getOwnPropertyDescriptor(window, 'name').set.call({}, 'x');
      });
      _k177['oFocusObj'] = _t(function () { globalThis.focus.call({}); });
      // 主文档读面零漂移：named 查找/body/nodeType 不受 'all' 臂影响
      _k177['bodyOk'] = String(typeof document.body);
      _k177['nodeType'] = String(document.nodeType);
      globalThis.__zwK177Pin = JSON.stringify(_k177);
    "#,
        )
        .unwrap();
    let raw = sandbox.execute("globalThis.__zwK177Pin").unwrap().value;
    assert!(
        raw.contains("\"typeOf\":\"object\"") && raw.contains("\"notNullish\":\"true\"")
            && raw.contains("\"identity\":\"true\"") && raw.contains("\"inDoc\":\"true\"")
            && raw.contains("\"isColl\":\"true\""),
        "document.all 落形面：对象非 nullish、身份稳定、'all' in document、HTMLCollection 集合形（length/item/namedItem）：{}",
        raw
    );
    assert!(
        raw.contains("\"itemOut\":\"null\"") && raw.contains("\"namedMiss\":\"null\"")
            && raw.contains("\"item0Node\":\"1\""),
        "document.all 集合面：item(999) 越界 null、namedItem miss null、item(0) 元素 nodeType 1（harness 默认文档含 html/head/body 三元素，钉面不绑元素数）：{}",
        raw
    );
    assert!(
        raw.contains("\"gDocDall\":\"TypeError\"") && raw.contains("\"sNameDall\":\"TypeError\"")
            && raw.contains("\"oFocusDall\":\"TypeError\""),
        "invalid-this 三面（WPT 判据等形）：getter/setter/operation 以 document.all（对象）为 this 全 TypeError——attribute-getter 1.1.2.1 / attribute-setter 4.5.1 / create-operation-function 2.1.2.1：{}",
        raw
    );
    assert!(
        raw.contains("\"gDocUndef\":\"no-throw\"") && raw.contains("\"sNameUndef\":\"no-throw\"")
            && raw.contains("\"oFocusUndef\":\"no-throw\"")
            && raw.contains("\"gDocObj\":\"TypeError\"") && raw.contains("\"sNameObj\":\"TypeError\"")
            && raw.contains("\"oFocusObj\":\"TypeError\""),
        "nullish→隐式全局既有零漂移面（sloppy this-rule 替换承担 spec nullish 臂）＋普通对象 this 仍抛零漂移：{}",
        raw
    );
    assert!(
        raw.contains("\"bodyOk\":\"object\"") && raw.contains("\"nodeType\":\"9\""),
        "主文档读面零漂移：body 对象、nodeType 9（'all' 臂不触其他 named/own 读）：{}",
        raw
    );
}
