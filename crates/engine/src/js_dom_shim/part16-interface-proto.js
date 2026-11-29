// part16（2026-11-29 wptfyi-dom DC-2 刀80）：接口原型结构合规。
//
// 目标面：dom/idlharness 三页池（刀79 解锁，solo 1,246P/3,334F/0T）中
// 「接口原型结构」失败族——①接口对象 prototype 槽 writable（WPT 断言
// writable/enumerable/configurable 三 false，trial2 计 60F）；②原型成员缺席
// （"The prototype object must have a property X" / "interface prototype object
// missing non-static operation"，Node/Event/NodeIterator/NodeList 簇）；
// ③常量缺席（NodeFilter/XPathResult 构造器静态面）。成员挂载走「路由转发」：
// 原型方法/访问器不携带实现，读时经 this[name] 落到既有供给面（proxy get trap
// 先于原型命中＝代理域读数不变；plain 实例域 own 成员先命中）。spec
// https://webidl.spec.whatwg.org/#interface-prototype-object （原型成员 enumerable
// 应为 true）——本刀显式取 enumerable:false：shim R3042/R3046 枚举契约
//（for-in/Object.keys 仅含 expando）为真实页面回归钉（scrollTop/scrollLeft
// enumerable:true 先例回滚在档），代理 getPrototypeOf trap 使原型链进入元素
// for-in 遍历，enumerable:true 会破钉；enumerable 断言面（206F）留档为已知偏差。
//
// 防递归（刀80b 修订）：plain 裸树域成员缺席时 this[name] 经原型链回到本路由
// 函数＝委托自环（初版 in-flight WeakSet 把合法自环判成 Illegal invocation，
// window 语料 setup 相 xmlDoc.createElementNS 的 e2.nodeValue 赋值即崩）。现按
// (o,name) 粒度委托回环检测：回环即裸域无更近供给——getter 返 undefined、
// writable setter 落 own 数据槽（刀79 前 plain 域语义；proxy 域 set/get trap
// 先行永不进入路由函数，见 ZZ-proxy 探针 set trap 忽略形实证）。readonly
// routed 补 own 槽 setter：shim 内部 detached/XML face 闭包对裸元素有
// ownerDocument/tagName/nodeName 等 own 写契约（part03 createElementNS 32073
// 起），初版 acc-set 形 sloppy 静默吞写＝第二处回归。方法身份面：defineProperty
// 补 name/length（idlharness 断言 op.name === 成员名、op.length === 必参个数）。
(function () {
  // --- 刀80-A：接口对象 prototype 槽冻结（writable/enumerable/configurable 三 false，
  // 值恒等）。sloppy 赋值在冻结后静默 no-op、strict 抛 TypeError——shim 自身如需
  // 重赋原型须走 defineProperty；电池门与 solo 钉页验证无重赋路径。列表取 trial2
  // writable 槽实证面（30 接口），缺失或已冻结的条目静默跳过。
  var _k80Freeze = ['Node', 'Element', 'HTMLElement', 'Document', 'XMLDocument',
    'DocumentFragment', 'DocumentType', 'CharacterData', 'Text', 'Comment',
    'ProcessingInstruction', 'CDATASection', 'Attr', 'NamedNodeMap', 'NodeList',
    'HTMLCollection', 'EventTarget', 'Event', 'CustomEvent', 'Range', 'AbstractRange',
    'StaticRange', 'DOMTokenList', 'DOMImplementation', 'TreeWalker', 'NodeIterator',
    'NodeFilter', 'XPathResult', 'XPathExpression', 'ShadowRoot', 'MutationObserver',
    'MutationRecord', 'AbortController', 'AbortSignal'];
  for (var _k80i = 0; _k80i < _k80Freeze.length; _k80i++) {
    var _k80n = _k80Freeze[_k80i];
    var _k80c = globalThis[_k80n];
    if (typeof _k80c !== 'function') continue;
    var _k80d = null;
    try { _k80d = Object.getOwnPropertyDescriptor(_k80c, 'prototype'); } catch (_k80eA) { continue; }
    if (!_k80d || !_k80d.writable) continue;
    try {
      Object.defineProperty(_k80c, 'prototype', {
        value: _k80d.value, writable: false, enumerable: false, configurable: false });
    } catch (_k80eB) {}
  }

  // --- 刀80-B：原型成员挂载（路由转发形）。
  // 委托回环标记：o -> {name: true}（同 (o,name) 二次进入＝裸域委托自环）。
  var _k80Deleg = new WeakMap();
  function _k80Guard(o, proto) {
    if (o == null || o !== Object(o) || o === proto) throw new TypeError('Illegal invocation');
    return true;
  }
  // own 数据槽写（刀79 前 plain 域赋值语义；enumerable 同普通赋值）。
  function _k80Slot(o, name, v) {
    Object.defineProperty(o, name,
      { value: v, writable: true, enumerable: true, configurable: true });
  }

  // 操作：读 this[name]（proxy trap / plain own 先命中）后 apply；产物为另一
  // 路由函数（自身经原型链命中＝值属性读不重入，route 标记判）或缺席时抛
  // Illegal invocation。
  function _k80DefOp(proto, name, arity) {
    if (typeof proto !== 'object' || proto === null) return;
    if (typeof proto[name] === 'function') return;
    var fn = function () {
      var _o = this;
      _k80Guard(_o, proto);
      var _f = _o[name];
      if (typeof _f !== 'function' || _f.__zwK80Route === true) {
        throw new TypeError('Illegal invocation');
      }
      return _f.apply(_o, arguments);
    };
    fn.__zwK80Route = true;
    try { Object.defineProperty(fn, 'name', { value: name, configurable: true }); } catch (_k80eN) {}
    try { Object.defineProperty(fn, 'length', { value: arity, configurable: true }); } catch (_k80eL) {}
    try { Object.defineProperty(proto, name, { value: fn, writable: true, configurable: true }); } catch (_k80eP) {}
  }

  // 属性：访问器形（getter 路由读；setter 见下）。原型自取值
  //（idlharness assert_throws_js 面）由 _k80Guard 的 proto 同一性分支抛 TypeError。
  // 刀81：Event 实例内部槽真实现优先——`_makeEvent` 产物（part03）公开成员数据在
  // own 内部槽 `_zwEvD`（own 物化降级面，idlharness assert_inherits 要求成员在原型
  // 不在实例）；`defaultPrevented`/`srcElement` 为派生面（flag 镜像/target 别名）。
  // 非 `_makeEvent` 产物无此槽，走既有路由转发（裸树域语义不变）。
  function _k80DefAcc(proto, name, writable) {
    if (typeof proto !== 'object' || proto === null) return;
    if (name in proto) return;
    var desc = {
      get: function () {
        var _o = this;
        var _d = _o._zwEvD;
        if (_d) {
          if (name === 'defaultPrevented') return !!_o._defaultPrevented;
          if (name === 'srcElement') return _d.target;
          if (name in _d) return _d[name];
        }
        var _lg = _k80Deleg.get(_o);
        // 委托回环＝裸域无更近供给——返 undefined（刀79 前缺席语义）。
        if (_lg && _lg[name]) return undefined;
        _k80Guard(_o, proto);
        var _v;
        if (!_lg) { _lg = {}; _k80Deleg.set(_o, _lg); }
        _lg[name] = true;
        try { _v = _o[name]; } finally { _lg[name] = false; }
        if (_v && _v.__zwK80Route === true) {
          throw new TypeError('Illegal invocation');
        }
        return _v;
      },
      set: undefined,
      enumerable: false,
      configurable: true,
    };
    // setter（刀81 统一形）：Event 内部槽域（`_zwEvD`）——槽内成员一律回写槽（IDL
    // readonly 成员在旧 own 数据属性形态一直可写，initEvent/initCustomEvent 重置面
    // 依赖；srcElement/defaultPrevented 派生面无槽键，静默丢弃＝sloppy readonly
    // spec 语义，R138 preventDefault 与 initEvent 同步写 flag 行自愈）；非 Event
    // 产物——writable 走既有委托（回环落 own 槽），readonly 落 own 槽（detached/
    // XML face own 写契约，part03 createElementNS 起）。
    desc.set = function (v) {
      var _o = this;
      if (_o === proto || _o == null || _o !== Object(_o)) return;
      var _d = _o._zwEvD;
      if (_d) {
        if (name in _d) { _d[name] = v; return; }
        return;
      }
      var _lg = _k80Deleg.get(_o);
      if (_lg && _lg[name]) { _k80Slot(_o, name, v); return; }
      if (!writable) { _k80Slot(_o, name, v); return; }
      if (!_lg) { _lg = {}; _k80Deleg.set(_o, _lg); }
      _lg[name] = true;
      try { _o[name] = v; } finally { _lg[name] = false; }
    };
    try { Object.defineProperty(proto, name, desc); } catch (_k80eAc) {}
  }

  // Node 原型（dom.idl interface Node；isConnected/常量/remove/cloneNode 等既有
  // 供给守卫跳过）。事件处理器属性（on*）属 EventTarget 词汇表由宿主面另行供给。
  var _k80Node = globalThis.Node && globalThis.Node.prototype;
  if (_k80Node) {
    _k80DefAcc(_k80Node, 'nodeType', false);
    _k80DefAcc(_k80Node, 'nodeName', false);
    _k80DefAcc(_k80Node, 'baseURI', false);
    _k80DefAcc(_k80Node, 'ownerDocument', false);
    _k80DefAcc(_k80Node, 'parentNode', false);
    _k80DefAcc(_k80Node, 'parentElement', false);
    _k80DefAcc(_k80Node, 'childNodes', false);
    _k80DefAcc(_k80Node, 'firstChild', false);
    _k80DefAcc(_k80Node, 'lastChild', false);
    _k80DefAcc(_k80Node, 'previousSibling', false);
    _k80DefAcc(_k80Node, 'nextSibling', false);
    _k80DefAcc(_k80Node, 'nodeValue', true);
    _k80DefAcc(_k80Node, 'textContent', true);
    _k80DefOp(_k80Node, 'getRootNode', 0);
    _k80DefOp(_k80Node, 'hasChildNodes', 0);
    _k80DefOp(_k80Node, 'normalize', 0);
    _k80DefOp(_k80Node, 'isEqualNode', 1);
    _k80DefOp(_k80Node, 'isSameNode', 1);
    _k80DefOp(_k80Node, 'compareDocumentPosition', 1);
    _k80DefOp(_k80Node, 'contains', 1);
    _k80DefOp(_k80Node, 'lookupPrefix', 1);
    _k80DefOp(_k80Node, 'lookupNamespaceURI', 1);
    _k80DefOp(_k80Node, 'isDefaultNamespace', 1);
    _k80DefOp(_k80Node, 'insertBefore', 2);
    _k80DefOp(_k80Node, 'appendChild', 1);
    _k80DefOp(_k80Node, 'replaceChild', 2);
    _k80DefOp(_k80Node, 'removeChild', 1);
  }

  // Event 原型（dom.idl interface Event；常量 NONE/CAPTURING_PHASE/AT_TARGET/
  // BUBBLING_PHASE 与 initEvent 既有；isTrusted 为 [LegacyUnforgeable] 实例面
  // 不挂原型）。
  var _k80Event = globalThis.Event && globalThis.Event.prototype;
  if (_k80Event) {
    _k80DefAcc(_k80Event, 'type', false);
    _k80DefAcc(_k80Event, 'target', false);
    _k80DefAcc(_k80Event, 'srcElement', false);
    _k80DefAcc(_k80Event, 'currentTarget', false);
    _k80DefAcc(_k80Event, 'eventPhase', false);
    _k80DefAcc(_k80Event, 'bubbles', false);
    _k80DefAcc(_k80Event, 'cancelable', false);
    _k80DefAcc(_k80Event, 'defaultPrevented', false);
    _k80DefAcc(_k80Event, 'composed', false);
    _k80DefAcc(_k80Event, 'timeStamp', false);
    _k80DefAcc(_k80Event, 'returnValue', true);
    _k80DefAcc(_k80Event, 'cancelBubble', true);
    _k80DefOp(_k80Event, 'composedPath', 0);
    _k80DefOp(_k80Event, 'stopPropagation', 0);
    _k80DefOp(_k80Event, 'stopImmediatePropagation', 0);
    _k80DefOp(_k80Event, 'preventDefault', 0);
  }

  // NodeIterator 原型（dom.idl interface NodeIterator——trial2 缺席面 5 属性 +
  // 3 操作）。
  var _k80Ni = globalThis.NodeIterator && globalThis.NodeIterator.prototype;
  if (_k80Ni) {
    _k80DefAcc(_k80Ni, 'root', false);
    _k80DefAcc(_k80Ni, 'referenceNode', false);
    _k80DefAcc(_k80Ni, 'pointerBeforeReferenceNode', false);
    _k80DefAcc(_k80Ni, 'filter', false);
    _k80DefAcc(_k80Ni, 'whatToShow', false);
    _k80DefOp(_k80Ni, 'detach', 0);
    _k80DefOp(_k80Ni, 'nextNode', 0);
    _k80DefOp(_k80Ni, 'previousNode', 0);
  }

  // NodeList 原型（trial2 缺席面 item 操作；length 属性既有供给跳过）。
  var _k80Nl = globalThis.NodeList && globalThis.NodeList.prototype;
  if (_k80Nl) _k80DefOp(_k80Nl, 'item', 1);

  // --- 刀80-C：常量命名空间接口静态面（NodeFilter/XPathResult——构造器常量，
  // enum:false 与 Node 常量 R80 先例同形）。
  var _k80Consts = {
    NodeFilter: {
      FILTER_ACCEPT: 1, FILTER_REJECT: 2, FILTER_SKIP: 3,
      SHOW_ALL: 0xFFFFFFFF, SHOW_ELEMENT: 0x00000001, SHOW_ATTRIBUTE: 0x00000002,
      SHOW_TEXT: 0x00000004, SHOW_CDATA_SECTION: 0x00000008,
      SHOW_ENTITY_REFERENCE: 0x00000010, SHOW_ENTITY: 0x00000020,
      SHOW_PROCESSING_INSTRUCTION: 0x00000040, SHOW_COMMENT: 0x00000080,
      SHOW_DOCUMENT: 0x00000100, SHOW_DOCUMENT_TYPE: 0x00000200,
      SHOW_DOCUMENT_FRAGMENT: 0x00000400, SHOW_NOTATION: 0x00000800,
    },
    XPathResult: {
      ANY_TYPE: 0, NUMBER_TYPE: 1, STRING_TYPE: 2, BOOLEAN_TYPE: 3,
      UNORDERED_NODE_ITERATOR_TYPE: 4, ORDERED_NODE_ITERATOR_TYPE: 5,
      UNORDERED_NODE_SNAPSHOT_TYPE: 6, ORDERED_NODE_SNAPSHOT_TYPE: 7,
      FIRST_ORDERED_NODE_TYPE: 8, ANY_UNORDERED_NODE_TYPE: 9,
      FIRST_UNORDERED_NODE_TYPE: 10,
    },
  };
  for (var _k80cn in _k80Consts) {
    if (!Object.prototype.hasOwnProperty.call(_k80Consts, _k80cn)) continue;
    var _k80cc = globalThis[_k80cn];
    if (typeof _k80cc !== 'function') continue;
    var _k80tbl = _k80Consts[_k80cn];
    for (var _k80ck in _k80tbl) {
      if (!Object.prototype.hasOwnProperty.call(_k80tbl, _k80ck)) continue;
      try {
        Object.defineProperty(_k80cc, _k80ck,
          { value: _k80tbl[_k80ck], enumerable: false, configurable: true, writable: true });
      } catch (_k80eC) {}
    }
  }
})();
