// 刀178 常驻钉测（2026-12-04，wptfyi-dom）：legacy-platform-object 四内方法簇
//（WebIDL §3.9 [[Set]]/[[DefineOwnProperty]]/[[GetOwnProperty]]/[[OwnPropertyKeys]]）
//——WPT webidl/ecmascript-binding/legacy-platform-object/{Set,DefineOwnProperty,
// GetOwnProperty,OwnPropertyKeys}.html 14F 面（Set 5＋DefineOwnProperty 4＋
// GetOwnProperty 2＋OwnPropertyKeys 3）。刀形六站点：
// ①childNodes R140 raw Array → Proxy-over-{}（canonical 索引 [[Set]] false＋ownKeys
//   精确 indices；raw arr 降内部 store，refresh/_zwLiveNLSync 闭包原地维护）；
// ②attributes（NamedNodeMap）set/defineProperty trap（canonical/visible named → false，
//   其余 expando）＋get/has/ownKeys/gOPD expando 臂；
// ③dataset defineProperty trap（accessor → false；data → named setter 忽略 flags）；
// ④classList gOPD/defineProperty/ownKeys 三 trap（index desc w:false＋define false＋
//   ownKeys 仅 indices）；
// ⑤element proxy SELECT 三臂（gOPD {w:true,e:true,c:true}／defineProperty accessor
//   false·data invoke setter／ownKeys indices）；
// ⑥datalist.options 四 trap 委托 fresh inner＋外层 expando store。
// 本钉按 WPT 判据等形断言六站点核心行为；语料契约面（childNodes iterator identity、
// item/越界、identity、NodeList instanceof）同钉防漂移。
// 断言形状纪律：_rk/_dj 产物本身是 JSON 字符串，外层 stringify 再编码＝raw 文本
// `"...":"[\"0\"]"` 转义串形——数组/desc 断言必须按转义形写，内嵌数组形恒 miss。
// https://webidl.spec.whatwg.org/#es-legacy-platform-object

#[test]
fn test_lpo_internal_methods_k178_pins() {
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
      var _k178 = {};
      function _t(f) { try { f(); return 'no-throw'; }
        catch (e) { return (e && e.constructor) ? e.constructor.name : 'throw'; } }
      // 描述符字段化（元素值不 JSON——proxy stringify 面不可控）。
      function _dj(o) {
        return o ? '{"w":' + o.writable + ',"e":' + o.enumerable + ',"c":' + o.configurable + '}'
                 : 'undefined';
      }
      function _rk(o) {
        return JSON.stringify(Reflect.ownKeys(o),
          function (k, v) { return typeof v === 'symbol' ? 'sym' : v; });
      }
      // ① childNodes：Proxy-over-{} MOP 面＋语料契约面
      var _cnEl = document.createElement('div');
      _cnEl.appendChild(document.createElement('span'));
      _cnEl.appendChild(document.createElement('span'));
      var _cn = _cnEl.childNodes;
      _k178['cnIdent'] = String(_cn === _cnEl.childNodes);
      _k178['cnKeys'] = _rk(_cn);
      _k178['cnStrict'] = _t(function () { 'use strict'; _cn['5'] = 'foo'; });
      _k178['cnSloppyMiss'] = (function () { _cn['5'] = 'bar'; return String(_cn['5'] === undefined); })();
      _k178['cnIt'] = String(_cn[Symbol.iterator] === Array.prototype[Symbol.iterator]);
      _k178['cnKeysFn'] = String(_cn.keys === Array.prototype.keys);
      _k178['cnForEach'] = String(_cn.forEach === Array.prototype.forEach);
      _k178['cnIndexOf'] = String(_cn.indexOf(_cn[0]));
      _k178['cnIndexOfIn'] = String('indexOf' in _cn);
      _k178['cnInNL'] = String(_cn instanceof globalThis.NodeList);
      _k178['cnItem'] = String(_cn.item(0) && _cn.item(0).nodeType);
      _k178['cnHas2'] = String(2 in _cn);
      _k178['cnGopd0'] = _dj(Object.getOwnPropertyDescriptor(_cn, '0'));
      _k178['cnSym'] = (function () { var s = Symbol('k178'); _cn[s] = 'v'; return String(_cn[s] === 'v'); })();
      // ② attributes：expando 写读回（sloppy/strict/symbol）＋visible named 拒写
      var _atEl = document.createElement('div');
      _atEl.setAttribute('id', 'k178');
      _atEl.setAttribute('class', 'c');
      var _at = _atEl.attributes;
      _k178['atNamed'] = (function () { _at.foo = 'foo'; return String(_at.foo === 'foo'); })();
      _k178['atNamedStrict'] = _t(function () { 'use strict'; _at.foo = 'foo2'; });
      _k178['atNamedStrictRead'] = String(_at.foo);
      _k178['atSym'] = (function () { var s = Symbol('k178a'); _at[s] = 'v'; return String(_at[s] === 'v'); })();
      _k178['atVisibleStrict'] = _t(function () { 'use strict'; _at.id = 'zz'; });
      _k178['atIdxStrict'] = _t(function () { 'use strict'; _at['0'] = 'zz'; });
      _k178['atKeys'] = _rk(_at);
      // ③ dataset：defineProperty accessor false / data invoke setter 忽略 flags。
      // c:false 显式 desc 是 V8 Proxy 不变量天花板（WPT DefineOwnProperty「named
      // property setter support」2F 之一——truish 返回须 target 真持有 non-configurable，
      // 而后者不可隐藏/不可报 c:true，闭死）；c 缺省 desc 不进校验窗，setter 正常落位。
      var _ds = document.createElement('span').dataset;
      _k178['dsAcc'] = _t(function () { Object.defineProperty(_ds, 'foo', {get: function () {}}); });
      _k178['dsAccSet'] = _t(function () { Object.defineProperty(_ds, 'foo', {set: function () {}}); });
      _k178['dsData'] = _t(function () {
        Object.defineProperty(_ds, 'foo',
          {value: 'fc', writable: false, enumerable: false, configurable: false});
      });
      _k178['dsDataCA'] = _t(function () { Object.defineProperty(_ds, 'foo', {value: 'fc'}); });
      _k178['dsDataGopd'] = _dj(Object.getOwnPropertyDescriptor(_ds, 'foo'));
      _k178['dsDataRead'] = String(_ds.foo);
      _k178['dsAcc2'] = _t(function () { Object.defineProperty(_ds, 'foo', {set: function () {}}); });
      _k178['dsDataGopd2'] = _dj(Object.getOwnPropertyDescriptor(_ds, 'foo'));
      _k178['dsAttr'] = String(document.createElement === null ? '' :
        (function () { var _dse = _ds; return 'skip'; })());
      // ④ classList：index desc／define false／ownKeys indices
      var _sp = document.createElement('span');
      _sp.className = 'foo';
      var _cl = _sp.classList;
      _k178['clGopd'] = _dj(Object.getOwnPropertyDescriptor(_cl, '0'));
      _k178['clGopdVal'] = String(Object.getOwnPropertyDescriptor(_cl, '0').value);
      _k178['clKeys'] = JSON.stringify(Object.keys(_cl));
      _k178['clDpData'] = _t(function () { Object.defineProperty(_cl, '0', {value: true, writable: true}); });
      _k178['clDpIdx2'] = _t(function () { Object.defineProperty(_cl, '1', {value: true, writable: true}); });
      _k178['clDpAcc'] = _t(function () { Object.defineProperty(_cl, '0', {get: function () {}}); });
      _k178['clStrictSet'] = _t(function () { 'use strict'; _cl[0] = 'bar'; });
      _k178['clRead0'] = String(_cl[0]);
      // ⑤ select：gOPD 空 undefined／data define invoke setter／keys indices。
      // c:false 显式 desc 同 dataset 天花板（WPT「indexed property setter support」2F
      // 之一）；c 缺省 desc 经 setter 正常落 option。
      var _sel = document.createElement('select');
      _k178['selGopdEmpty'] = _dj(Object.getOwnPropertyDescriptor(_sel, '0'));
      var _op0 = document.createElement('option');
      _k178['selDpAcc'] = _t(function () { Object.defineProperty(_sel, '0', {get: function () {}}); });
      _k178['selDpData'] = _t(function () {
        Object.defineProperty(_sel, '0',
          {value: _op0, writable: false, enumerable: false, configurable: false});
      });
      _k178['selDpDataCA'] = _t(function () { Object.defineProperty(_sel, '0', {value: _op0}); });
      _k178['selGopd'] = _dj(Object.getOwnPropertyDescriptor(_sel, '0'));
      _k178['selGopdVal'] = String(Object.getOwnPropertyDescriptor(_sel, '0').value === _op0);
      _k178['selKeys'] = JSON.stringify(Object.keys(_sel));
      _k178['selLen'] = String(_sel.length);
      _k178['selDpAcc2'] = _t(function () { Object.defineProperty(_sel, '0', {get: function () {}}); });
      _k178['selGopd2'] = _dj(Object.getOwnPropertyDescriptor(_sel, '0'));
      // ⑥ datalist.options：named desc e:false／define named false／expando 案
      var _dl = document.createElement('datalist');
      var _do0 = document.createElement('option');
      _do0.id = 'foo';
      _dl.appendChild(_do0);
      var _hc = _dl.options;
      _k178['hcNamedGopd'] = _dj(Object.getOwnPropertyDescriptor(_hc, 'foo'));
      _k178['hcMissGopd'] = _dj(Object.getOwnPropertyDescriptor(_hc, 'bar'));
      _k178['hcDpNamedData'] = _t(function () { Object.defineProperty(_hc, 'foo', {value: true, writable: true}); });
      _k178['hcDpNamedAcc'] = _t(function () { Object.defineProperty(_hc, 'foo', {get: function () {}}); });
      var _do1 = document.createElement('option');
      _do1.id = 'bar';
      _k178['hcDpExpando'] = _t(function () { Object.defineProperty(_hc, 'bar', {value: _do1, writable: true}); });
      _k178['hcExpandoRead'] = String(_hc['bar'] === _do1);
      _k178['hcStrictNamed'] = _t(function () { 'use strict'; _hc['foo'] = document.documentElement; });
      _k178['hcNamedHeld'] = String(_hc['foo'] === _do0);
      _k178['hcKeys'] = JSON.stringify(Object.keys(_hc));
      globalThis.__zwK178Pin = JSON.stringify(_k178);
    "#,
        )
        .unwrap();
    let raw = sandbox.execute("globalThis.__zwK178Pin").unwrap().value;
    // ① childNodes：identity／ownKeys 精确 indices／strict TypeError／sloppy 不落／
    // Array generics identity／NodeList instanceof／item/越界/has/gOPD/symbol expando。
    assert!(
        raw.contains("\"cnIdent\":\"true\"")
            && raw.contains("\"cnKeys\":\"[\\\"0\\\",\\\"1\\\"]\"")
            && raw.contains("\"cnStrict\":\"TypeError\"")
            && raw.contains("\"cnSloppyMiss\":\"true\"")
            && raw.contains("\"cnIt\":\"true\"")
            && raw.contains("\"cnKeysFn\":\"true\"")
            && raw.contains("\"cnForEach\":\"true\"")
            && raw.contains("\"cnIndexOf\":\"0\"")
            && raw.contains("\"cnIndexOfIn\":\"true\"")
            && raw.contains("\"cnInNL\":\"true\"")
            && raw.contains("\"cnItem\":\"1\"")
            && raw.contains("\"cnHas2\":\"false\"")
            && raw.contains("\"cnGopd0\":\"{\\\"w\\\":false,\\\"e\\\":true,\\\"c\\\":true}\"")
            && raw.contains("\"cnSym\":\"true\""),
        "childNodes Proxy-over-{{}} MOP 面＋语料契约面：{}",
        raw
    );
    // ② attributes：named/symbol expando 写读回（sloppy/strict 双形——strict expando
    // 写亦成功，'foo' 非 visible named 无拒写，读回新值 foo2）、visible named 与
    // canonical 索引 strict TypeError、ownKeys indices+named+expando 序。
    assert!(
        raw.contains("\"atNamed\":\"true\"")
            && raw.contains("\"atNamedStrict\":\"no-throw\"")
            && raw.contains("\"atNamedStrictRead\":\"foo2\"")
            && raw.contains("\"atSym\":\"true\"")
            && raw.contains("\"atVisibleStrict\":\"TypeError\"")
            && raw.contains("\"atIdxStrict\":\"TypeError\"")
            && raw.contains("\"atKeys\":\"[\\\"0\\\",\\\"1\\\",\\\"id\\\",\\\"class\\\",\\\"foo\\\",\\\"sym\\\"]\""),
        "attributes expando 面＋拒写面＋ownKeys 序：{}",
        raw
    );
    // ③ dataset：accessor（get/set 双形）TypeError；c:false desc TypeError（V8 Proxy
    // 不变量天花板钉）；c 缺省 desc no-throw 且 invoke setter 忽略 flags（gOPD 仍
    // w/e/c 全 true）、值读回；define 后 accessor 再 define 仍 TypeError。
    assert!(
        raw.contains("\"dsAcc\":\"TypeError\"")
            && raw.contains("\"dsAccSet\":\"TypeError\"")
            && raw.contains("\"dsData\":\"TypeError\"")
            && raw.contains("\"dsDataCA\":\"no-throw\"")
            && raw.contains("\"dsDataGopd\":\"{\\\"w\\\":true,\\\"e\\\":true,\\\"c\\\":true}\"")
            && raw.contains("\"dsDataRead\":\"fc\"")
            && raw.contains("\"dsAcc2\":\"TypeError\"")
            && raw.contains("\"dsDataGopd2\":\"{\\\"w\\\":true,\\\"e\\\":true,\\\"c\\\":true}\""),
        "dataset defineProperty 面：{}",
        raw
    );
    // ④ classList：index desc {w:false,e:true,c:true}、define data/accessor/越界全
    // TypeError、strict 写 TypeError、读回不变、Object.keys 仅 indices。
    assert!(
        raw.contains("\"clGopd\":\"{\\\"w\\\":false,\\\"e\\\":true,\\\"c\\\":true}\"")
            && raw.contains("\"clGopdVal\":\"foo\"")
            && raw.contains("\"clKeys\":\"[\\\"0\\\"]\"")
            && raw.contains("\"clDpData\":\"TypeError\"")
            && raw.contains("\"clDpIdx2\":\"TypeError\"")
            && raw.contains("\"clDpAcc\":\"TypeError\"")
            && raw.contains("\"clStrictSet\":\"TypeError\"")
            && raw.contains("\"clRead0\":\"foo\""),
        "classList 三 trap 面：{}",
        raw
    );
    // ⑤ select：空 select gOPD undefined、accessor define TypeError、c:false data
    // define TypeError（天花板钉）、c 缺省 data define 经 setter 落 option（desc
    // {w:true,e:true,c:true}＋value identity）、keys ["0"]、length 1、define 后
    // accessor 再 define 仍 TypeError 且 desc 不变。
    assert!(
        raw.contains("\"selGopdEmpty\":\"undefined\"")
            && raw.contains("\"selDpAcc\":\"TypeError\"")
            && raw.contains("\"selDpData\":\"TypeError\"")
            && raw.contains("\"selDpDataCA\":\"no-throw\"")
            && raw.contains("\"selGopd\":\"{\\\"w\\\":true,\\\"e\\\":true,\\\"c\\\":true}\"")
            && raw.contains("\"selGopdVal\":\"true\"")
            && raw.contains("\"selKeys\":\"[\\\"0\\\"]\"")
            && raw.contains("\"selLen\":\"1\"")
            && raw.contains("\"selDpAcc2\":\"TypeError\"")
            && raw.contains("\"selGopd2\":\"{\\\"w\\\":true,\\\"e\\\":true,\\\"c\\\":true}\""),
        "element proxy SELECT 三臂：{}",
        raw
    );
    // ⑥ datalist.options：named desc {w:false,e:false,c:true}、miss undefined、
    // named define data/accessor TypeError、expando define no-throw 读回、strict
    // named 写 TypeError、named 值保持、keys ["0"]。
    assert!(
        raw.contains("\"hcNamedGopd\":\"{\\\"w\\\":false,\\\"e\\\":false,\\\"c\\\":true}\"")
            && raw.contains("\"hcMissGopd\":\"undefined\"")
            && raw.contains("\"hcDpNamedData\":\"TypeError\"")
            && raw.contains("\"hcDpNamedAcc\":\"TypeError\"")
            && raw.contains("\"hcDpExpando\":\"no-throw\"")
            && raw.contains("\"hcExpandoRead\":\"true\"")
            && raw.contains("\"hcStrictNamed\":\"TypeError\"")
            && raw.contains("\"hcNamedHeld\":\"true\"")
            && raw.contains("\"hcKeys\":\"[\\\"0\\\"]\""),
        "datalist.options 四 trap 面：{}",
        raw
    );
}
