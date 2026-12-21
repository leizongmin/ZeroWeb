// part12（2026-11-22 wptfyi-dom DC-2 切片 5 刀①）：Trusted Types API 工厂核心面。
//
// 目标面：trusted-types 上游语料（DC-2 切片 4 census：wholesale
// "trustedTypes is not defined" 149 处——工厂面整缺；F 大头
// TrustedTypePolicyFactory-createPolicy-createXYZTests 28F /
// TrustedTypePolicyFactory-getPropertyType.tentative 28F /
// trusted-types-createHTMLDocument 12F / constants 6F / non-tt-policy-name 5F，
// 以及 sink 赋值 accepts 面 Element-setAttribute/Document-write 等依赖工厂
// 产物的族）。
//
// 规范：https://w3c.github.io/webappsec-trusted-types/dist/spec/
//   - createPolicy 算法：#dom-trustedtypepolicyfactory-createpolicy
//     （回调返 undefined → TypeError、返 null → 空串、其余 String 化；多参
//     原样透传——createXYZTests "Arbitrary number of arguments" 实证）
//   - is* 判定：#is-trusted-type（须内部品牌，不得走 instanceof/原型链——
//     isXXX 语料 Object.create(html) instanceof 真 而 is* 假实证）
//   - sink 映射表：#the-default-policy-helpers（getPropertyType 属性名大小写
//     敏感、标签 ASCII 不敏感；getAttributeType 属性 ASCII 不敏感、带 ns 限
//     定——空/HTML ns 走 HTML 面、SVG ns 仅 script[href] 且 attrNs 空或
//     xlink；qualified "xlink:href" 不命中）
//   - unenforced（无 CSP enforcement）面：重复 policy 名容忍、任意 policy
//     名（含空串/非 ASCII）合法——createPolicy-unenforced /
//     non-tt-policy-name 语料实证；'default' 名创建即置 defaultPolicy。
//
// 划界（刀②③后续）：sink enforcement（require-trusted-types-for CSP 门——
// block-string-assignment-to-* / metadata / cspTests 簇的 TypeError 断言面）
// 与 Sanitizer（san 语料）不在本刀；本刀只加工厂，不改任何 sink（innerHTML/
// setAttribute 等既有行为零变化，对既有通道零回归面）。零新 Rust 桥。
//
// 挂载：js_dom_bridge.rs 拼接链尾（part11-computed-color.js 后，part10/11
// 自包含 IIFE 先例）；引用面仅限 globalThis 契约（window===globalThis，
// part06——window.trustedTypes 与裸 trustedTypes 双访问形态同点覆盖）。
(function () {
  'use strict';
  if (globalThis.TrustedHTML) return; // 幂等（shim 重装配边界）

  // ===== 1. 内部品牌（WeakSet——is* 判定不看原型链）=====
  // 每类一个 WeakSet；工厂产出的对象入集，is* 即 has。Object.create 派生、
  // Object.assign 克隆（自有品牌槽不可枚举也不会被复制）均不入集。
  var _zwTtHtmlSet = new WeakSet();
  var _zwTtScriptSet = new WeakSet();
  var _zwTtScriptUrlSet = new WeakSet();
  // 刀k385b（sanitizer-api）：TrustedHTMLParserOptions 品牌实例载荷快照仓——
  // 实例本体零公开成员（immutable 语料 `"sanitizer" in options === false` /
  // `"runScripts" in options === false` 面钉死实例不可见槽），数据经 WeakMap
  // 私槽携带，消费面经 `__zwTtPoView` 取普通视图（part15 审门单点转换）。
  var _zwTtPoSnaps = new WeakMap();

  // ===== 2. 接口对象（WebIDL interface object 形态：函数 + prototype；
  // 非构造——调用抛 TypeError Illegal constructor）=====
  var _zwTtIllegalCtor = function (name) {
    return function () {
      throw new TypeError('Illegal constructor: ' + name);
    };
  };
  var _zwTtMakeInterface = function (name, bareProto) {
    var f = _zwTtIllegalCtor(name);
    // 原型挂 stringifier 基座（数据槽由工厂实例以不可枚举自有属性携带）。
    // 刀k385b：bareProto——TrustedHTMLParserOptions 专用（sethtml-with-trustedtypes-
    // immutable 页 `Object.getOwnPropertyNames(TrustedHTMLParserOptions.prototype)`
    // assert_array_equals ["constructor"] 面钉死原型无公开成员——stringifier 基座
    // （toString/valueOf）对该数据载荷接口非 spec 形，其余 Trusted 接口不动）。
    var proto = {};
    if (bareProto !== true) {
      Object.defineProperty(proto, 'toString', {
        value: function () {
          return this.__zwTtData;
        },
        writable: true, enumerable: false, configurable: true
      });
      Object.defineProperty(proto, 'valueOf', {
        value: function () {
          return this.__zwTtData;
        },
        writable: true, enumerable: false, configurable: true
      });
    }
    Object.defineProperty(f, 'prototype', { value: proto });
    // 刀㉑（wptfyi-dom s10k21）：WebIDL interface prototype object 强制自有
    // `constructor`（writable/non-enum/configurable，值＝接口对象）——缺位时
    // Trusted 实例 `x.constructor.name` 落 Object.prototype 链读出 "Object"，
    // HTMLElement-generic 以 `value.constructor.name != getPropertyType(...)`
    // 计 expect_exception，把「接受真 Trusted 值」的正确行为误判成 fail
    //（20 face：innerHTML/srcdoc/text/innerText/textContent × Trusted ×
    // connected 域；script.src 域 sink 类型感知拒错型 Trusted 值不受影响）。
    // https://webidl.spec.whatwg.org/#interface-prototype-object
    Object.defineProperty(proto, 'constructor',
      { value: f, writable: true, enumerable: false, configurable: true });
    Object.defineProperty(f, 'name', { value: name });
    return f;
  };
  var TrustedHTML = _zwTtMakeInterface('TrustedHTML');
  var TrustedScript = _zwTtMakeInterface('TrustedScript');
  var TrustedScriptURL = _zwTtMakeInterface('TrustedScriptURL');
  // 切片 8（wptfyi-dom，2026-11-24）：TrustedParserOptions 接口对象（WICG
  // declarative-partial-updates——pass-trusted 页 `TrustedParserOptions` on
  // globalThis + `createParserOptions` 产物 instanceof 断言面；旧版缺接口对象，
  // globalThis 直读 ReferenceError 10F）。brand 槽复用 __zwTtData 数据通道。
  // 刀k342（wptfyi-dom DC-3 后新语料，2026-12-11）：上游更名
  // TrustedParserOptions → **TrustedHTMLParserOptions**（promoted 语料
  // recorded_type === "TrustedHTMLParserOptions" 断言面；stream pass-trusted 页
  // instanceof 新名）。旧名不注册——sethtml-with-trustedtypes-immutable 页
  // `assert_false("TrustedParserOptions" in window)` 钉旧名非暴露面；品牌实例
  // prototype 挂新名，印键 `__zwTtParserOptions` 不变（part13/15 消费零扰）。
  // 刀k385b：bareProto=true——原型 own 名单恒 ["constructor"]（immutable 页
  // no-public-members 面；载荷改走 _zwTtPoSnaps 私槽，见 createParserOptions
  // 包装层）。
  var TrustedHTMLParserOptions = _zwTtMakeInterface('TrustedHTMLParserOptions', true);
  var TrustedTypePolicy = _zwTtMakeInterface('TrustedTypePolicy');
  var TrustedTypePolicyFactory = _zwTtMakeInterface('TrustedTypePolicyFactory');
  // 刀㊺（wptfyi-dom s10k45）：serializable toJSON 槽——spec TrustedHTML/
  // TrustedScript/TrustedScriptURL 三接口 serializable（WebIDL serializable
  // 对象 → prototype toJSON 返回序列化值），JSON.stringify({x: 实例}) 经 toJSON
  // 出数据串；缺位时实例落 Object 普通序列化 '{}'（trusted-types-tojson 3 断言
  // 面）。仅三数据接口挂载——TrustedParserOptions/TrustedTypePolicy/
  // TrustedTypePolicyFactory 非 serializable，不挂 toJSON。
  // https://webidl.spec.whatwg.org/#es-serializable
  var _zwTtToJSON = function () {
    return this.__zwTtData;
  };
  Object.defineProperty(TrustedHTML.prototype, 'toJSON', {
    value: _zwTtToJSON, writable: true, enumerable: false, configurable: true
  });
  Object.defineProperty(TrustedScript.prototype, 'toJSON', {
    value: _zwTtToJSON, writable: true, enumerable: false, configurable: true
  });
  Object.defineProperty(TrustedScriptURL.prototype, 'toJSON', {
    value: _zwTtToJSON, writable: true, enumerable: false, configurable: true
  });

  // 实例造器：原型挂接口 prototype、数据槽不可枚举自有（Object.assign 不复制、
  // Object.create 派生不成自有）、入品牌集。
  var _zwTtCreate = function (iface, brandSet, data) {
    var o = Object.create(iface.prototype);
    Object.defineProperty(o, '__zwTtData', { value: data });
    brandSet.add(o);
    return o;
  };

  // ===== 2b. fromLiteral 静态方法（刀㉓ wptfyi-dom s10k23，2026-11-25）=====
  // trusted-types-from-literal.tentative 语料 21F（三接口 × supported/Basic/
  // Empty/emoji/Multi-line/Bound/normalization；21 throws 面旧缺方法 TypeError
  // 意外绿＝落刀后须以真 TypeError 保信）。判据链：
  //   IsTemplateStringObject 近似——模板对象是引擎内部槽（[[RawStrings]]）JS 层
  //   不可见，spec 检查以 frozen 数组 + frozen raw + 长度一致近似
  //  （Object.freeze(["abc"]) 无 raw → 抛＝「frozen non-literal throws」面）；
  //   substitutions 非空 → TypeError（`a${x}b` 表达式面）；
  //   TrustedHTML 归一化＝parse-then-serialize（innerHTML roundtrip 经 bypass
  //   单次透传——fromLiteral 是 Trusted 构造面不经 enforcement；`<b>`→`<b></b>`
  //   尾部断言面），TrustedScript/TrustedScriptURL 不归一化。
  // https://w3c.github.io/trusted-types/dist/spec/#dom-trustedhtml-fromliteral
  var _zwTtIsTemplateStringObject = function (x) {
    if (!x || typeof x !== 'object' || !Array.isArray(x)) return false;
    if (!Object.isFrozen(x)) return false;
    var raw = x.raw;
    if (!raw || typeof raw !== 'object' || !Array.isArray(raw)
        || !Object.isFrozen(raw)) return false;
    return raw.length === x.length;
  };
  var _zwTtFromLiteral = function (iface, brandSet, normalize) {
    return function (strings) {
      if (!_zwTtIsTemplateStringObject(strings)) {
        throw new TypeError(
          'fromLiteral can only be used as a template literal, e.g. '
          + iface.name + '.fromLiteral`...`;');
      }
      if (arguments.length > 1) {
        throw new TypeError(
          'fromLiteral template literal cannot contain expressions.');
      }
      var s = '';
      for (var i = 0; i < strings.length; i++) s += String(strings[i]);
      if (normalize && typeof document !== 'undefined' && document
          && document.implementation
          && typeof document.implementation.createHTMLDocument === 'function'
          && typeof globalThis.__zwTtBypassNextSink === 'function') {
        try {
          var _flDoc = document.implementation.createHTMLDocument('tt');
          var _flDiv = _flDoc.createElement('div');
          globalThis.__zwTtBypassNextSink();
          _flDiv.innerHTML = s;
          s = _flDiv.innerHTML;
        } catch (_eNorm) {}
      }
      return _zwTtCreate(iface, brandSet, s);
    };
  };
  Object.defineProperty(TrustedHTML, 'fromLiteral',
    { value: _zwTtFromLiteral(TrustedHTML, _zwTtHtmlSet, true),
      writable: true, enumerable: false, configurable: true });
  Object.defineProperty(TrustedScript, 'fromLiteral',
    { value: _zwTtFromLiteral(TrustedScript, _zwTtScriptSet, false),
      writable: true, enumerable: false, configurable: true });
  Object.defineProperty(TrustedScriptURL, 'fromLiteral',
    { value: _zwTtFromLiteral(TrustedScriptURL, _zwTtScriptUrlSet, false),
      writable: true, enumerable: false, configurable: true });

  // ===== 3. sink 映射表（规范 #the-default-policy-helpers）=====
  // 标签/属性 ASCII 大小写折叠（'ſ' 等非 ASCII 不折叠——语料 ſscript 期望 null）。
  // RegExp 免疫（s10k51 t262 气球根因，同 _zwAsciiLower part05——exec 被语料
  // 覆写时 /[A-Z]/g 全局 replace 的 @@replace 循环不终止）。charCode 循环零
  // RegExp 面，语义同。
  var _zwTtAsciiLower = function (s) {
    s = String(s);
    var out = '';
    for (var i = 0; i < s.length; i++) {
      var c = s.charCodeAt(i);
      out += c >= 65 && c <= 90 ? String.fromCharCode(c + 32) : s.charAt(i);
    }
    return out;
  };
  var _zwTtNsHtml = 'http://www.w3.org/1999/xhtml';
  var _zwTtNsSvg = 'http://www.w3.org/2000/svg';
  var _zwTtNsXlink = 'http://www.w3.org/1999/xlink';

  // 属性面：tag（ASCII-ci）× prop（cs）→ 类型或 null。innerHTML/outerHTML 跨
  // elementNs 普适（语料 NSURI_ARRAY 全 ns 断言 TrustedHTML）；其余规则在
  // elementNs 空/null/HTML 门外（非 HTML ns 一律 null，大小写敏感）。
  var _zwTtGetPropertyType = function (tag, prop, elementNs) {
    var p = String(prop);
    if (p === 'innerHTML' || p === 'outerHTML') return 'TrustedHTML';
    if (elementNs !== undefined && elementNs !== null && elementNs !== '' &&
        elementNs !== _zwTtNsHtml) return null;
    var t = _zwTtAsciiLower(tag);
    if (t === 'script') {
      if (p === 'src') return 'TrustedScriptURL';
      if (p === 'text' || p === 'innerText' || p === 'textContent') return 'TrustedScript';
    }
    if (t === 'iframe' && p === 'srcdoc') return 'TrustedHTML';
    return null;
  };

  // 事件处理器内容属性清单（HTML spec #event-handlers-on-elements 固定表——
  // getAttributeType 语料 ondoesnotexist 期望 null：on* 非「前缀」匹配而按
  // 此清单判定；清单覆盖语料 attributes.js 探针集 + WHATWG 全集）。
  var _zwTtEventHandlers = {};
  ('onabort onauxclick onbeforeinput onbeforematch onbeforetoggle onbeforecopy ' +
   'onbeforecut onbeforepaste onblur oncancel oncanplay oncanplaythrough onchange ' +
   'onclick onclose oncontextlost oncontextmenu oncontextrestored oncopy oncuechange ' +
   'oncut ondblclick ondrag ondragend ondragenter ondragleave ondragover ondragstart ' +
   'ondrop ondurationchange onemptied onended onerror onfocus onformdata ' +
   // Fullscreen API #api：Document/Element 事件处理器内容属性（onfullscreen*）——
   // s10k101：升级面 enumerable 后 TT 枚举域暴露缺口，getAttributeType 须同判。
   'onfullscreenchange onfullscreenerror oninput ' +
   'oninvalid onkeydown onkeypress onkeyup onload onloadeddata onloadedmetadata ' +
   'onloadstart onmousedown onmouseenter onmouseleave onmousemove onmouseout ' +
   'onmouseover onmouseup onmousewheel onpaste onpause onplay onplaying onprogress ' +
   'onratechange onreset onresize onscroll onscrollend onsecuritypolicyviolation ' +
   // 刀158（s10k157 语料 pin html.idl 四接口全集对齐，19 名缺口）：
   // WindowEventHandlers mixin（body/frameset 反射面：onafterprint…onunload）＋
   // GlobalEventHandlers oncommand（invoker commands）。TT 判定按属性名单不按
   // 元素——div[onafterprint] 亦为 sink（TT spec
   // #abstract-opdef-get-trusted-type-data-for-attribute，set-event-handlers
   // 语料 DIV 臂实证）。
   // https://html.spec.whatwg.org/multipage/webappapis.html#event-handlers-on-elements
   'oncommand onafterprint onbeforeprint onbeforeunload onhashchange ' +
   'onlanguagechange onmessage onmessageerror onoffline ononline onpagehide ' +
   'onpagereveal onpageshow onpageswap onpopstate onrejectionhandled onstorage ' +
   'onunhandledrejection onunload ' +
   // onwaitingforkey（HTMLMediaElement encrypted-media 扩展）＋ onbegin
   //（SVGAnimationElement）——语料 helper match[0] 只取首 interface 块未入主
   // 循环名集，set-event-handlers 特例组字面钉面（div 设亦须咨询 policy）。
   'onbegin onwaitingforkey ' +
   'onseeked onseeking onselect onslotchange onstalled onsuspend onsubmit ' +
   'ontimeupdate ontoggle onvolumechange onwaiting onwebkitanimationend ' +
   'onwebkitanimationiteration onwebkitanimationstart onwebkittransitionend onwheel')
    .split(' ').forEach(function (h) { _zwTtEventHandlers[h] = true; });

  // 属性面（getAttributeType）：tag ASCII-ci × attr ASCII-ci × elementNs × attrNs。
  // 事件处理器：真实清单成员 × elementNs ∈ {空, HTML, SVG, MathML} × attrNs 必空
  // → TrustedScript（attributes.js：SVG g[ondblclick]/MathML mrow[onmousedown]
  // 真、FOO ns/attrNs 非空/伪名 ondoesnotexist 均假）。
  // HTML 面：iframe[srcdoc] → TrustedHTML；script[src] → TrustedScriptURL。
  // SVG 面（elementNs 精确匹配、大小写敏感）：script[href] 且 attrNs 空或
  // xlink → TrustedScriptURL；qualified 名 'xlink:href' 不命中（须传局部名）。
  var _zwTtGetAttributeType = function (tag, attr, elementNs, attrNs) {
    var en = elementNs === undefined || elementNs === null ? '' : elementNs;
    var an = attrNs === undefined || attrNs === null ? '' : attrNs;
    var t = _zwTtAsciiLower(tag);
    var a = _zwTtAsciiLower(attr);
    if (an === '' && _zwTtEventHandlers[a] &&
        (en === '' || en === _zwTtNsHtml || en === _zwTtNsSvg ||
         en === 'http://www.w3.org/1998/Math/MathML')) {
      return 'TrustedScript';
    }
    if (en === '' || en === _zwTtNsHtml) {
      if (an !== '') return null;
      if (t === 'iframe' && a === 'srcdoc') return 'TrustedHTML';
      if (t === 'script' && a === 'src') return 'TrustedScriptURL';
      return null;
    }
    if (en === _zwTtNsSvg) {
      if (t === 'script' && a === 'href' && (an === '' || an === _zwTtNsXlink)) {
        return 'TrustedScriptURL';
      }
      return null;
    }
    return null;
  };

  // ===== 4. 工厂单例 =====
  var _zwTtDefaultPolicy = null;
  // 刀③⑤：名单域重名追踪（仅 CSP trusted-types 指令存在时启用——
  // 无指令页重名容忍；'allow-duplicates' 在列时也容忍）。
  var _zwTtCreatedNames = null;
  // 刀k346：回调返 null/undefined 出生的 TrustedType 印记（default policy sink
  // 咨询点拒绝判据——直调面空串容忍与 sink 面拒绝语义分域的载体）
  var _zwTtNullBorn = null;
  var _zwTtEmptyHtml = null;
  var _zwTtEmptyScript = null;

  // 策略方法造器：回调缺席 → TypeError；回调抛错原样透传；返 undefined/null →
  // 空串（spec「create a trusted type」算法 step：回调不返值取空串——crbug
  // 430335244 回归语义，旧版「undefined 抛 TypeError」口径已被现行 spec 与语料
  // policy-without-return-value 判读淘汰）、其余 String 化
  //（#dom-trustedtypepolicy-createhtml 算法）。多参原样透传给回调（createXYZTests
  // 三参/缺参实证）。
  // https://www.w3.org/TR/trusted-types/#create-a-trusted-type-algorithm
  var _zwTtPolicyMethod = function (cb, iface, brandSet, typeName) {
    return function () {
      if (typeof cb !== 'function') {
        throw new TypeError('The ' + typeName + ' callback is not defined for this policy.');
      }
      var r = cb.apply(undefined, arguments);
      // TT spec「create a trusted type」算法：policy function 不返值取空串
      //（crbug 430335244 回归语义，语料 policy-without-return-value 页头注释引
      // spec step 4 + createXXX 判据 [s => null, ""]——刀k342 曾在本共享包装臂
      // 一刀切 throw，电池 A/B 定谳 tt 腿 −10P 回归 pwrv/createXXX/createXYZ
      // 三页族＝刀㊴ 29f40a997 空串容形成果回退）。拒绝面分域保留：default
      // policy 在 **sink 咨询点**（part15 _ttHtml）返 null/undefined = 拒绝 →
      // TypeError（positional-methods-with-trusted-types「throws TypeError when
      // the default policy rejects the input」42 案）——null 出生印记经
      // `__zwTtNullBornHas` 仅供咨询点消费，直调面零感知。
      // https://www.w3.org/TR/trusted-types/#create-a-trusted-type-algorithm
      var data = (r === undefined || r === null) ? '' : String(r);
      var o = _zwTtCreate(iface, brandSet, data);
      if (r === undefined || r === null) {
        if (_zwTtNullBorn === null) _zwTtNullBorn = new WeakSet();
        _zwTtNullBorn.add(o);
      }
      return o;
    };
  };
  // 刀k346 跨 part 面：null 出生印记查询（part15 _ttHtml 咨询点消费；
  // part 文件 IIFE 单元边界——跨单元经 globalThis，无条件 defineProperty
  // 同 __zwTtEnforced 风格——重装配刷新闭包防 stale WeakSet）
  Object.defineProperty(globalThis, '__zwTtNullBornHas', {
    value: function (o) {
      return _zwTtNullBorn !== null && _zwTtNullBorn.has(o);
    }, writable: true, configurable: true
  });
  // 刀k385b：品牌 TrustedHTMLParserOptions → 普通视图（WeakMap 快照浅拷贝）。
  // 消费面仅 part15 审门单点（branded 直通臂＋default createParserOptions 咨询
  // 产物臂——wrapper 对一切产物品牌化，两臂同转换）；非品牌输入回空对象
  //（sanitizer/runScripts 双缺席＝零消毒＋runScripts 缺省，消费端 safe 门兜底）。
  Object.defineProperty(globalThis, '__zwTtPoView', {
    value: function (po) {
      var snap = (po && typeof po === 'object') ? _zwTtPoSnaps.get(po) : undefined;
      if (!snap) return {};
      var view = {};
      var vk = Object.keys(snap);
      for (var vi = 0; vi < vk.length; vi++) {
        try { view[vk[vi]] = snap[vk[vi]]; } catch (_ePoVw) {}
      }
      return view;
    }, writable: true, configurable: true
  });

  var trustedTypesInstance = {};
  trustedTypesInstance.__proto__ = TrustedTypePolicyFactory.prototype;

  var _zwTtCreatePolicy = function (name, callbacks) {
    var n = String(name);
    // 刀㊶（trusted-types eval-no-csp-no-tt 族 eval(TrustedScript) 6F）：TT API
    // 已用即武装 eval 集成——spec TT §eval()-integration 在 TT **支持即**生效
    //（无 CSP/无 enforcement 页 eval(TrustedScript) 也须 ToString 编译；现门只在
    // CSP/enforced 页装全包装 → no-csp 页 eval 保原生 → TS 对象直穿非串不转换
    // → 返回对象本身）。k29 返修二边界（全局包 eval 退化直接 eval 声明落点）
    // 决定**窄条件**：仅在页面实际调用 createPolicy 时装薄包装（TS 转换单臂，
    // 其余实参形态原样透传 native——不接管 String/CSP face，不触 dom 语料
    // 非 TT 页）。全包装已在位时薄装 no-op（全包装 TS 臂已覆盖）。
    // https://w3c.github.io/webappsec-trusted-types/dist/spec/#eval-integration
    globalThis.__zwTtApiUsed = true;
    if (typeof globalThis.__zwMaybeInstallEvalThinGate === 'function') {
      try { globalThis.__zwMaybeInstallEvalThinGate(); } catch (_eK41T) {}
    }
    // 刀③⑤：CSP trusted-types 名单指令门（spec
    // https://w3c.github.io/webappsec-trusted-types/dist/spec/
    // #should-block-create-policy ）——解析态由 part14 meta 扫描提供
    // （装配序 part12 先于 part14，运行时经 globalThis 桥）。名单指令
    // 存在时：'allow-duplicates' 缺席 → 重名阻断；名单外名字阻断。
    // 无指令页保持重名容忍（createPolicy-unenforced 语料实证）。
    var gate = globalThis.__zwTtPolicyAllowed;
    var stateFn = globalThis.__zwTtCspState;
    if (typeof gate === 'function' && typeof stateFn === 'function') {
      var st = stateFn();
      if (st && st.hasList) {
        // 刀㊸（wptfyi-dom s10k43）：名册归属按**活动文档**（spec 每 Document 独立
        // factory——帧内 createPolicy 重名唯一性不跨帧）。`__zwTtActivePolicyNames`
        // 帧上下文（`__zwActiveIframeDoc` 槽位窗）返 per-doc 名册，主文档返 null
        // 回落主名册 `_zwTtCreatedNames`。dup 检查与 push 用同一引用。
        var _own43 = (typeof globalThis.__zwTtActivePolicyNames === 'function')
          ? globalThis.__zwTtActivePolicyNames() : null;
        if (_own43 == null) _own43 = _zwTtCreatedNames;
        if (!st.allowDuplicates && _own43 !== null
            && _own43.indexOf(n) >= 0) {
          // 刀㉗：重名 block 面违规派发同名单 block 面（语料 cspTests duplicate
          // 面断言 violation.originalPolicy.includes(名单) ＋ sample == clip(名)
          // ——Chrome 对两 block 面同发违规事件）。刀㉘：blockedURI =
          // 'trusted-types-policy'（spec TT §violation record，语料
          // trusted-types-reporting 同字段断言）。
          if (typeof globalThis.__zwTtViolation === 'function') {
            try { globalThis.__zwTtViolation('', n, st.listPolicy, 'enforce', 'trusted-types', 'trusted-types-policy'); } catch (_eDpV) {}
          }
          throw new TypeError(
            "Refused to create a TrustedTypePolicy with name '" + n + "' since a policy with the same name already exists.");
        }
        if (!gate(n)) {
          // 刀㉗：名单 block 违规派发（spec TT §create-a-trusted-type-violation-record
          // ——directive 'trusted-types'，originalPolicy = 名单政策原文
          //（part14 state.listPolicy），sample = 政策名截断、无 sink 前缀；
          // 语料 clipping-of-sample createPolicy 面 assert_equals(violation.
          // originalPolicy, "trusted-types 'none'") ＋ sample == clip(name)；
          // helper cspDirectives 收集 'trusted-types'）。刀㉘：blockedURI =
          // 'trusted-types-policy' 同重名面。
          if (typeof globalThis.__zwTtViolation === 'function') {
            try { globalThis.__zwTtViolation('', n, st.listPolicy, 'enforce', 'trusted-types', 'trusted-types-policy'); } catch (_eCpV) {}
          }
          throw new TypeError(
            "Refused to create a TrustedTypePolicy with name '" + n + "'.");
        }
        if (_own43 === null) _own43 = _zwTtCreatedNames = [];
        _own43.push(n);
      }
    }
    // 刀㊺（wptfyi-dom s10k45）：'default' 重名阻断**无条件**——default policy 唯一
    // 性是 factory 内在规则（spec create-a-TrustedTypePolicy 默认策略唯一性步），不走
    // CSP 名单路径、无 violation 事件派发；无名单页与 'allow-duplicates' 页均须
    // throw（trusted-types-duplicate-names 两页实证——原实现重名检查全在 hasList
    // 分支内且 'allow-duplicates' 豁免面只覆盖普通重名，两页各 1F）。位置在名单门
    // 之后：名单外名字先走名单 block（violation 面优先——spec
    // §should-block-create-policy 步先于 default 唯一性步）。
    // https://w3c.github.io/webappsec-trusted-types/dist/spec/#create-a-trustedtypepolicy
    if (n === 'default' && _zwTtDefaultPolicy !== null) {
      throw new TypeError(
        "Refused to create a TrustedTypePolicy with name 'default' since a policy with the same name already exists.");
    }
    var cbs = callbacks === undefined || callbacks === null ? {} : callbacks;
    var policy = Object.create(TrustedTypePolicy.prototype);
    Object.defineProperty(policy, 'name', {
      value: n, writable: false, enumerable: true, configurable: true
    });
    // 回调缺席容忍（{} / null 均 legal——unenforced 语料实证）；方法逐成员装配。
    Object.defineProperty(policy, 'createHTML', {
      value: _zwTtPolicyMethod(cbs.createHTML, TrustedHTML, _zwTtHtmlSet, 'createHTML'),
      writable: true, enumerable: true, configurable: true
    });
    Object.defineProperty(policy, 'createScript', {
      value: _zwTtPolicyMethod(cbs.createScript, TrustedScript, _zwTtScriptSet, 'createScript'),
      writable: true, enumerable: true, configurable: true
    });
    Object.defineProperty(policy, 'createScriptURL', {
      value: _zwTtPolicyMethod(cbs.createScriptURL, TrustedScriptURL, _zwTtScriptUrlSet, 'createScriptURL'),
      writable: true, enumerable: true, configurable: true
    });
    // 刀㉖：raw 回调寄存（非枚举 own 槽）——sink 管道（part14 enforced/RO 臂）
    // 绑 raw 而非包装方法：包装层的 undefined→TypeError / null→'' 语义只服务
    // 直调面（#dom-trustedtypepolicy-createhtml 算法）；sink 面的 null/undefined
    // 处置随执法模式分型（enforced → TypeError + 违规；RO → 原样透传 + report
    // 违规，语料 default-policy null/undefined 面分型断言）。
    Object.defineProperty(policy, '__zwRawCbs', {
      value: cbs, writable: false, enumerable: false, configurable: true
    });
    // 切片 7（wptfyi-dom，2026-11-23）：TrustedParserOptions 面（WICG
    // declarative-partial-updates parser options 管道——位置方法族 options
    // 包装，part15 _processOptions 消费面）。回调缺席不装配（消费面 typeof
    // 门回落透传）；回调异常原样传播（parser-options 页 assert_throws_
    // exactly / e.message 断言——不经 _zwTtPolicyMethod 的 TypeError 包装）；
    // 产物盖 `__zwTtParserOptions` 印（TrustedParserOptions 标记对象——
    // part15 跳过 default policy 二次包装的判定键）。
    // 切片 8：对象产物包装为 **TrustedHTMLParserOptions 实例**（刀k342 更名，
    // pass-trusted 页 instanceof 断言）——回调产物自有属性平铺到品牌实例
    // （下游 processed.runScripts/sanitizer 读面穿透；嵌套 sanitizer 配置共享
    // 引用，语义等同直传），印随实例走。非对象产物 TypeError（刀k342 校验，
    // 旧透传形态废止——with-parser-options 页 bad_value 矩阵）。
    // https://github.com/WICG/declarative-partial-updates
    if (typeof cbs.createParserOptions === 'function') {
      Object.defineProperty(policy, 'createParserOptions', {
        // 刀k342：签名扩三参（options, type, sink）——spec createParserOptions
        // 回调 type 恒 "TrustedHTMLParserOptions"、sink = sink 名
        //（positional/order 语料 recorded_sink 断言面；setter 面 part13/part06
        // 单参调用 → type/sink undefined 原样转发，既有行为零漂移）。
        value: function (options, type, sink) {
          // 刀⑩（dc2-s10k10）：回调实参 sanitizer 归一 Sanitizer 实例（immutable
          // 语料 clone testing 三案——dict/预设字符串/实例均以 Sanitizer 传回调；
          // 实例形 clone 隔离：回调 removeElement 不得影响 caller 原件）。
          var _poNorm = options;
          if (options && typeof options === 'object' && options.sanitizer != null
              && typeof globalThis.Sanitizer === 'function') {
            var _sanV = options.sanitizer;
            try {
              if (_sanV instanceof globalThis.Sanitizer) {
                _poNorm = Object.assign({}, options,
                  { sanitizer: new globalThis.Sanitizer(_sanV.get()) });
              } else if (typeof _sanV === 'object') {
                // 刀⑩b：空 dict＝默认配置（spec SanitizerConfig 全成员缺省 →
                // default allow-list——immutable「doesn't mutate original object」
                // 脸 {sanitizer:{}} 经归一须产出可消毒默认实例；空 dict 直灌得
                // 空允许表会整树滤光）。
                var _cl10 = JSON.parse(JSON.stringify(_sanV));
                var _clHas = false;
                for (var _clK in _cl10) {
                  if (Object.prototype.hasOwnProperty.call(_cl10, _clK)) { _clHas = true; break; }
                }
                _poNorm = Object.assign({}, options,
                  { sanitizer: _clHas ? new globalThis.Sanitizer(_cl10) : new globalThis.Sanitizer('default') });
              } else if (_sanV === 'default') {
                _poNorm = Object.assign({}, options,
                  { sanitizer: new globalThis.Sanitizer('default') });
              }
            } catch (_eP10Norm) { _poNorm = options; }
          }
          // 刀k342：三参透传回调（type/sink 第二三参）。
          // 刀k385：extra args 全量透传（unvetted-createParserOptions 页
          // 「forwards extra arguments」——callback 形 (options, type, sink,
          // ...rest)，`policy.createParserOptions(opts, "arg1", 42, obj)` 第 4+
          // 参原样达回调；旧形固定 3 参截断。3 参调用 rest 空＝零漂移）。
          var _restK385 = Array.prototype.slice.call(arguments, 3);
          var out = cbs.createParserOptions.apply(this, [_poNorm, type, sink].concat(_restK385));
          // 刀k342：返回值校验——非对象（null/undefined/number/string/bool）
          // TypeError（with-parser-options 页 bad_value 六案 + part13 同消息
          // 备份检查；本层先抛后，part13 检查对 setter 面成为不可达兼容层，
          // 观测行为同型）。
          // 刀k495 stage-2 RO 臂：report-only 页校验不执法——原样返回未品牌
          // 产物（violation＋透传处置由 part15 _processOptions CPO-null RO
          // 臂持有；enforced 页校验照旧）。
          if (out === null || typeof out !== 'object') {
            if (typeof globalThis.__zwTtRoActive === 'function' && globalThis.__zwTtRoActive()) {
              return out;
            }
            throw new globalThis.TypeError(
              "The default policy's createParserOptions must return an object.");
          }
          // 刀k385b：品牌实例零公开成员（immutable 页三面——instanceof 断言 +
          // `"sanitizer"/"runScripts" in options === false`——回调产物键平铺自有
          // 属性旧形使 in 判定恒真，废止）。载荷快照入 WeakMap 私槽
          //（`__zwTtPoSnaps`），值保持回调原形（Sanitizer 实例/配置 dict/
          // 函数形——sink 消费端 `_zwSanResolveOptions` 三形归一读不变）。
          var branded = Object.create(TrustedHTMLParserOptions.prototype);
          var _poKeys385b = Object.keys(out);
          var _poSnap385b = {};
          for (var _pkt385b = 0; _pkt385b < _poKeys385b.length; _pkt385b++) {
            try { _poSnap385b[_poKeys385b[_pkt385b]] = out[_poKeys385b[_pkt385b]]; } catch (_eTpoCp) {}
          }
          try { _zwTtPoSnaps.set(branded, _poSnap385b); } catch (_eTpoWm) {}
          try { branded.__zwTtParserOptions = true; } catch (_eTpoSt) {}
          return branded;
        },
        writable: true, enumerable: true, configurable: true
      });
    }
    // unenforced 面：重复名容忍（不查重）；'default' 名创建即置 defaultPolicy
    // （defaultPolicy 语料实证）。
    if (n === 'default') _zwTtDefaultPolicy = policy;
    return policy;
  };

  Object.defineProperty(trustedTypesInstance, 'createPolicy', {
    value: _zwTtCreatePolicy, writable: true, enumerable: true, configurable: true
  });
  Object.defineProperty(trustedTypesInstance, 'isHTML', {
    value: function (v) { return _zwTtHtmlSet.has(v); },
    writable: true, enumerable: true, configurable: true
  });
  Object.defineProperty(trustedTypesInstance, 'isScript', {
    value: function (v) { return _zwTtScriptSet.has(v); },
    writable: true, enumerable: true, configurable: true
  });
  Object.defineProperty(trustedTypesInstance, 'isScriptURL', {
    value: function (v) { return _zwTtScriptUrlSet.has(v); },
    writable: true, enumerable: true, configurable: true
  });
  Object.defineProperty(trustedTypesInstance, 'getPropertyType', {
    value: _zwTtGetPropertyType, writable: true, enumerable: true, configurable: true
  });
  Object.defineProperty(trustedTypesInstance, 'getAttributeType', {
    value: _zwTtGetAttributeType, writable: true, enumerable: true, configurable: true
  });
  // defaultPolicy/emptyHTML/emptyScript：只读 accessor（赋值静默失败——
  // defaultPolicy/constants 语料实证）。
  Object.defineProperty(trustedTypesInstance, 'defaultPolicy', {
    get: function () { return _zwTtDefaultPolicy; },
    enumerable: true, configurable: true
  });
  Object.defineProperty(trustedTypesInstance, 'emptyHTML', {
    get: function () {
      if (_zwTtEmptyHtml === null) _zwTtEmptyHtml = _zwTtCreate(TrustedHTML, _zwTtHtmlSet, '');
      return _zwTtEmptyHtml;
    },
    enumerable: true, configurable: true
  });
  Object.defineProperty(trustedTypesInstance, 'emptyScript', {
    get: function () {
      if (_zwTtEmptyScript === null) _zwTtEmptyScript = _zwTtCreate(TrustedScript, _zwTtScriptSet, '');
      return _zwTtEmptyScript;
    },
    enumerable: true, configurable: true
  });

  // ===== 5. 全局注册（接口对象 + 单例；window===globalThis 双访问形态覆盖）=====
  globalThis.TrustedHTML = TrustedHTML;
  globalThis.TrustedScript = TrustedScript;
  globalThis.TrustedScriptURL = TrustedScriptURL;
  globalThis.TrustedHTMLParserOptions = TrustedHTMLParserOptions;
  globalThis.TrustedTypePolicy = TrustedTypePolicy;
  globalThis.TrustedTypePolicyFactory = TrustedTypePolicyFactory;
  globalThis.trustedTypes = trustedTypesInstance;
})();
