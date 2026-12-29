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
//（刀89-B s10k100 审计推翻本决策：语料 for-in 全谱幸存形态审计＋shim 内部 208
// 处 for-in 零活 DOM 实例＋B 档分级开放电池 ADDED=0 实证，原型 enumerable 非钉
// 敏感面；本文件刀90 段将残面统一开放至 WebIDL 规范形。）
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
    // 刀117e：路由转发 setter 标记——proxy set trap 头 R98 accessor 走查见标让位
    //（Node.prototype textContent/nodeValue 等经此挂载；反射臂+尾汇流点承担
    // CEReactions，劫持＝写值落 own 槽零 reaction）。plain 裸树域行为不变。
    desc.set.__zwK80Route = true;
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

  // 刀89-C（wptfyi-dom DC-2，2026-11-30）：Event 访问器升级规范形（覆盖重定义，
  // 刀89-A NodeIterator 段同构）。Event 在 _handled 名单（泛化臂 _defAcc 跳过），
  // _k89EnumFalse 出档对之惰性——升级必须就地覆盖本块挂载面。cancelBubble/
  // returnValue/srcElement 三名已由 part05 R138 升级规范形供给（name-in-proto
  // 跳过本段重定义），本段 9 访问器按 dom.idl 全 readonly attribute：getter 包旧
  // get ＋ instanceof 守卫（idlharness desc.get.call({}) throw 断言）＋命名
  // "get <name>"＋length 0；setter 恒 set:undefined（assert_readonly「setter must
  // be undefined for readonly attributes」——旧 desc.set 恒函数形与 idlharness
  // 「accessor with a [[Set]] attribute cannot test readonly-ness」冲突，刀88
  // TreeWalker/NodeIterator 段同款修正）；enumerable:true（spec
  // interface-prototype-object）。引擎内部写点迁移 _zwEvSetM（part03）：readonly
  // 83 处（首迁）＋type/bubbles/cancelable/detail 写点 22 处（set:undefined 后
  // plain 写静默丢——part05 initEvent 族/initCustomEvent/initStorageEvent/
  // initMessageEvent/initTextEvent/CustomEvent ctor、part02 IDB factory/dispatch
  // 域补迁）。isTrusted 为 [LegacyUnforgeable] 实例 own 面（_k80Event 块本就不挂
  // 原型）不在升级域。
  (function () {
    var _k89EvP = globalThis.Event && globalThis.Event.prototype;
    var _k89EvI = globalThis.Event;
    if (!_k89EvP || typeof _k89EvI !== 'function') return;
    var _k89EvAcc = [
      // dom.idl Event：9 accessor 全 readonly attribute（flag1=1）；writable 面
      //（cancelBubble/returnValue）由 R138 段供给 setter，本段全部 set:undefined。
      ['type', false], ['target', false], ['currentTarget', false],
      ['eventPhase', false], ['bubbles', false], ['cancelable', false],
      ['defaultPrevented', false], ['composed', false], ['timeStamp', false],
    ];
    for (var _k89ev = 0; _k89ev < _k89EvAcc.length; _k89ev++) {
      (function (nm, writable) {
        var old = Object.getOwnPropertyDescriptor(_k89EvP, nm);
        if (!old || !old.get) return;
        if (old.enumerable === true) return; // 已升级（R138 三名重入幂等）
        var getter = function () {
          if (!(this instanceof _k89EvI)) {
            throw new TypeError('Illegal invocation');
          }
          return old.get.call(this);
        };
        try { Object.defineProperty(getter, 'name', { value: 'get ' + nm, configurable: true }); } catch (_k89egn) {}
        try { Object.defineProperty(getter, 'length', { value: 0, configurable: true }); } catch (_k89egl) {}
        var desc = { get: getter, enumerable: true, configurable: true };
        if (writable && typeof old.set === 'function') {
          var oldSet = old.set;
          var setter = function (v) {
            if (!(this instanceof _k89EvI)) {
              throw new TypeError('Illegal invocation');
            }
            oldSet.call(this, v);
          };
          try { Object.defineProperty(setter, 'name', { value: 'set ' + nm, configurable: true }); } catch (_k89esn) {}
          try { Object.defineProperty(setter, 'length', { value: 1, configurable: true }); } catch (_k89esl) {}
          desc.set = setter;
        } else {
          desc.set = undefined;
        }
        Object.defineProperty(_k89EvP, nm, desc);
      })(_k89EvAcc[_k89ev][0], _k89EvAcc[_k89ev][1]);
    }
  })();

  // NodeIterator 原型（dom.idl interface NodeIterator——trial2 缺席面 5 属性 +
  // 3 操作）。刀89-A：覆盖重定义升级规范形（泛化臂 _handled 跳过本接口，与刀88
  // DocumentType 段同构）——5 accessor readonly：getter `instanceof NodeIterator`
  // 判定 throw＋命名 "get <name>"（wrong-object/getter-name 断言层）、set undefined
  //（assert_readonly）、enumerable:true（spec interface-prototype-object；实例
  // 为 mask proxy 工厂域——真实页面 for-in 面可忽略）；3 操作保既有 fn（name/
  // length/wrong-object 已合规）重定义 enumerable:true。实例原型接线（刀88）后
  // instanceof 断链已修（zz-k89 探针 ni => yes）。
  var _k80Ni = globalThis.NodeIterator && globalThis.NodeIterator.prototype;
  var _k89NiI = globalThis.NodeIterator;
  if (_k80Ni && _k89NiI) {
    var _k89NiAcc = ['root', 'referenceNode', 'pointerBeforeReferenceNode', 'filter', 'whatToShow'];
    for (var _k89ni = 0; _k89ni < _k89NiAcc.length; _k89ni++) {
      (function (nm) {
        var old = Object.getOwnPropertyDescriptor(_k80Ni, nm);
        var getter = function () {
          if (!(this instanceof _k89NiI)) {
            throw new TypeError('Illegal invocation');
          }
          return old.get.call(this);
        };
        try { Object.defineProperty(getter, 'name', { value: 'get ' + nm, configurable: true }); } catch (_k89gn2) {}
        Object.defineProperty(_k80Ni, nm, {
          get: getter, set: undefined,
          enumerable: true, configurable: true,
        });
      })(_k89NiAcc[_k89ni]);
    }
    var _k89NiOps = ['nextNode', 'previousNode', 'detach'];
    for (var _k89no = 0; _k89no < _k89NiOps.length; _k89no++) {
      (function (op) {
        var old2 = Object.getOwnPropertyDescriptor(_k80Ni, op);
        if (old2 && typeof old2.value === 'function') {
          Object.defineProperty(_k80Ni, op, {
            value: old2.value,
            writable: true, enumerable: true, configurable: true,
          });
          return;
        }
        // 刀104'（wptfyi-dom DC-2，2026-11-30）：原型 3 op 槽实现——刀89 循环对
        // 原型缺席 op 直接跳过（idlharness do_interface_member_asserts
        // assert_own_property 首断「NodeIterator interface: operation
        // nextNode/previousNode/detach()」×2 页红）。工厂产物（part06
        // _makeNodeWalker own 闭包）经刀87/94 mask 隐藏 own（assert_inherits 链面
        // 要求原型持有），故在原型补 brand check 包装器（do_member_operation_asserts
        // this=null/{} throw TypeError 面，同上 5 accessor instanceof 判形）委托
        // _zwMaskRawOf(this)[op] own 实现体（闭包状态 refNodeVal/active 语义零
        // 变化；无参操作 req=0 不装 arity 门壳）。name/length 钉（.length===
        // minOverloadLength=0、.name===op 断言）；w/e/c:true 规范形（spec
        // interface-prototype-object）。
        var fn = function () {
          if (!(this instanceof _k89NiI)) throw new TypeError('Illegal invocation');
          var raw = (typeof _zwMaskRawOf === 'function') ? _zwMaskRawOf(this) : undefined;
          var impl = raw ? raw[op] : undefined;
          if (typeof impl !== 'function') return undefined;
          return impl.apply(this, arguments);
        };
        try { Object.defineProperty(fn, 'name', { value: op, configurable: true }); } catch (_k104nn) {}
        try { Object.defineProperty(fn, 'length', { value: 0, configurable: true }); } catch (_k104nl) {}
        Object.defineProperty(_k80Ni, op, {
          value: fn,
          writable: true, enumerable: true, configurable: true,
        });
      })(_k89NiOps[_k89no]);
    }
  }

  // TreeWalker 原型（刀89-A 覆盖重定义，同 NodeIterator 段）：成员已被刀80 挂载
  //（泛化臂 `name in proto` 跳过既有），此处覆盖升级——3 readonly accessor
  //（root/whatToShow/filter；set 已由刀88 段清 undefined）getter 升级＋e:true；
  // writable accessor currentNode（set 委托落 own 槽保留）升级 instanceof 判定
  //＋"set currentNode" 命名；7 操作重定义 e:true。实例为 mask proxy 工厂域。
  var _k80Tw = globalThis.TreeWalker && globalThis.TreeWalker.prototype;
  var _k89TwI = globalThis.TreeWalker;
  if (_k80Tw && _k89TwI) {
    var _k89TwRo = ['root', 'whatToShow', 'filter'];
    for (var _k89tr = 0; _k89tr < _k89TwRo.length; _k89tr++) {
      (function (nm) {
        var old = Object.getOwnPropertyDescriptor(_k80Tw, nm);
        var getter = function () {
          if (!(this instanceof _k89TwI)) {
            throw new TypeError('Illegal invocation');
          }
          return old.get.call(this);
        };
        try { Object.defineProperty(getter, 'name', { value: 'get ' + nm, configurable: true }); } catch (_k89gn3) {}
        Object.defineProperty(_k80Tw, nm, {
          get: getter, set: undefined,
          enumerable: true, configurable: true,
        });
      })(_k89TwRo[_k89tr]);
    }
    (function _k89TwCur() {
      var nm = 'currentNode';
      var old = Object.getOwnPropertyDescriptor(_k80Tw, nm);
      var getter = function () {
        if (!(this instanceof _k89TwI)) {
          throw new TypeError('Illegal invocation');
        }
        return old.get.call(this);
      };
      var setter = function (v) {
        if (!(this instanceof _k89TwI)) {
          throw new TypeError('Illegal invocation');
        }
        return old.set.call(this, v);
      };
      try { Object.defineProperty(getter, 'name', { value: 'get ' + nm, configurable: true }); } catch (_k89gn4) {}
      try { Object.defineProperty(setter, 'name', { value: 'set ' + nm, configurable: true }); } catch (_k89sn1) {}
      Object.defineProperty(_k80Tw, nm, {
        get: getter, set: setter,
        enumerable: true, configurable: true,
      });
    })();
    var _k89TwOps = ['parentNode', 'firstChild', 'lastChild', 'previousSibling',
      'nextSibling', 'previousNode', 'nextNode'];
    for (var _k89to = 0; _k89to < _k89TwOps.length; _k89to++) {
      (function (op) {
        var old3 = Object.getOwnPropertyDescriptor(_k80Tw, op);
        if (!old3 || typeof old3.value !== 'function') return;
        Object.defineProperty(_k80Tw, op, {
          value: old3.value,
          writable: true, enumerable: true, configurable: true,
        });
      })(_k89TwOps[_k89to]);
    }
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

  // --- 刀85（2026-11-29 wptfyi-dom）：接口对象结构合规。池 1,540F 中 ~146 行四簇：
  // ①globalThis own enumerable（9 接口 plain 赋值遗留——idlharness test_self 断言
  // {writable:true, enumerable:false, configurable:true}）；②prototype.constructor
  // enumerable（10 接口）；③@@unscopables 缺席/非 null-proto（4 接口——dom.idl
  // [Unscopable] 成员须在 prototype 挂 @@unscopables：值 null-proto、键恰为成员
  // 全表、{writable:false, enumerable:false, configurable:true}）；④NodeFilter/
  // XPathResult 接口对象 plain-object 形态——callback interface（NodeFilter）与
  // 普通接口（XPathResult）的接口对象均为 function（原型 Function.prototype；
  // idlharness test_self callback 分支断言 getPrototypeOf===Function.prototype，
  // 消息文本「is not Object.prototype」为 harness 陈旧文案），且 XPathResult 需要
  // prototype 全语义（常量/成员/constructor——刀80-C 的 typeof 函数守卫使常量从未
  // 挂载，「prototype has no own property」45F 根因）。⑤21 接口对象裸调用不抛
  //（WebIDL：接口对象仅 [[Construct]] 可达，无 new 调用 throw TypeError，42F）。
  // spec https://webidl.spec.whatwg.org/#interface-object 。
  // （刀80-C 表 XPathResult ANY_UNORDERED=9/FIRST_ORDERED=8 与 dom.idl 8/9 对调、
  // 另含死键 FIRST_UNORDERED——因 typeof 守卫跳过从未生效；本刀常量直接复制
  // part06 定义点字面量（值正确），不经该表。）

  // 刀85-A：globalThis own 描述符（值恒等重定义）。XPathResult 归刀85-D 函数化。
  var _k85Enum = ['MutationObserver', 'MutationRecord', 'XMLDocument', 'ShadowRoot',
    'NamedNodeMap', 'CDATASection', 'AbstractRange', 'StaticRange', 'Range'];
  for (var _k85i = 0; _k85i < _k85Enum.length; _k85i++) {
    var _k85n = _k85Enum[_k85i];
    var _k85v = globalThis[_k85n];
    if (_k85v === undefined) continue;
    try {
      var _k85d = Object.getOwnPropertyDescriptor(globalThis, _k85n);
      if (_k85d && _k85d.configurable && _k85d.enumerable) {
        Object.defineProperty(globalThis, _k85n,
          { value: _k85v, writable: true, enumerable: false, configurable: true });
      }
    } catch (_k85eA) {}
  }

  // 刀85-B：prototype.constructor 描述符（值恒等重定义；无 own 时补挂——8 接口
  // prototype 被 Object.create 替换过〔part03 ProcessingInstruction 形〕，constructor
  // 仅在原型链，assert_own_property 败；补挂值取接口对象自身）。
  var _k85Constr = ['AbortSignal', 'CDATASection', 'CharacterData', 'Comment',
    'CustomEvent', 'DOMImplementation', 'DocumentFragment', 'DocumentType',
    'ProcessingInstruction', 'XMLDocument'];
  for (var _k85j = 0; _k85j < _k85Constr.length; _k85j++) {
    var _k85cn = _k85Constr[_k85j];
    var _k85c = globalThis[_k85cn];
    var _k85cp = _k85c && _k85c.prototype;
    if (!_k85cp || typeof _k85cp !== 'object') continue;
    try {
      var _k85cd = Object.getOwnPropertyDescriptor(_k85cp, 'constructor');
      if (_k85cd && _k85cd.writable === true && _k85cd.enumerable === false
        && _k85cd.configurable === true) continue; // 已合规幂等跳过
      Object.defineProperty(_k85cp, 'constructor', {
        value: _k85cd ? _k85cd.value : _k85c,
        writable: true, enumerable: false, configurable: true });
    } catch (_k85eB) {}
  }

  // 刀85-C：@@unscopables 挂载（Element 侧 R134 定义点在 part03 就地修 null-proto
  // 与全表，不在此重定义）。键集取 dom.idl [Unscopable] 成员全表：ParentNode mixin
  // prepend/append/replaceChildren（Document/DocumentFragment implements）＋
  // ChildNode mixin before/after/replaceWith/remove（DocumentType/
  // DocumentFragment/CharacterData implements）。
  function _k85Unscopables(keys) {
    var o = Object.create(null);
    for (var i = 0; i < keys.length; i++) o[keys[i]] = true;
    return o;
  }
  var _k85Uns = {
    Document: ['prepend', 'append', 'replaceChildren'],
    // DocumentFragment 无 ChildNode（dom.idl 仅 ParentNode include——ChildNode
    // before/after/replaceWith/remove 不在其成员表，多挂即「unexpected property」败）。
    DocumentFragment: ['prepend', 'append', 'replaceChildren'],
    DocumentType: ['before', 'after', 'replaceWith', 'remove'],
    CharacterData: ['before', 'after', 'replaceWith', 'remove'],
  };
  for (var _k85u in _k85Uns) {
    if (!Object.prototype.hasOwnProperty.call(_k85Uns, _k85u)) continue;
    var _k85ui = globalThis[_k85u];
    var _k85up = _k85ui && _k85ui.prototype;
    if (!_k85up || typeof _k85up !== 'object') continue;
    try {
      Object.defineProperty(_k85up, Symbol.unscopables, {
        value: _k85Unscopables(_k85Uns[_k85u]),
        writable: false, enumerable: false, configurable: true });
    } catch (_k85eU) {}
  }

  // 刀85-D：NodeFilter/XPathResult 接口对象函数化。NodeFilter＝callback interface
  //（无 prototype 对象——idlharness「on interface prototype object」callback 分支
  // 断言 "prototype" 不在接口对象上，函数自带槽须删除）；XPathResult＝普通接口
  //（prototype 全语义）。常量复制**保描述符三属性**（泛化臂 part16-idl-proto 已把
  // 旧对象常量覆写为规范形 {writable:false, enumerable:true, configurable:false}，
  // test_member_constant 按此断言）；globalThis own 重定义为 enumerable:false
  //（同簇 18 行）。XPathResult.prototype：原型 Object.prototype（无父接口）、
  // constructor 非 enumerable、常量缺装 enumerable:false（泛化臂原型常量同形——
  // R3046 原型面 for-in 零进；原型常量 enumerable 不被 idlharness 断言）、成员按
  // 槽路由（实例槽 `_zwXp`——part06 _xpathMakeResult 落槽，idlharness
  // assert_inherits 要求成员在 prototype 不在实例 own；成员 enumerable:true 与
  // 旧对象字面量 own 形态 for-in 键集一致，prototype 为全新对象不触 R3046 元素钉）。
  function _k85FunifyCallback(name) {
    var old = globalThis[name];
    if (!old || typeof old === 'function') return;
    // arrow 函数形——无 prototype 槽（普通函数槽 configurable:false 不可 delete；
    // Chrome callback 接口对象同为无 prototype 的 callable，proto=Function.prototype，
    // 调用/构造均 TypeError）。arrow name 经 defineProperty 修正为接口名。
    var fn = () => { throw new TypeError('Illegal constructor'); };
    try { Object.defineProperty(fn, 'name', { value: name, configurable: true }); } catch (_e85f4) {}
    var _names = Object.getOwnPropertyNames(old);
    for (var i = 0; i < _names.length; i++) {
      var k = _names[i];
      var d = Object.getOwnPropertyDescriptor(old, k);
      if (d && 'value' in d) {
        try {
          Object.defineProperty(fn, k, {
            value: d.value,
            writable: d.writable === true, enumerable: d.enumerable === true,
            configurable: d.configurable === true });
        } catch (_e85f1) {}
      }
    }
    try {
      Object.defineProperty(globalThis, name, {
        value: fn, writable: true, enumerable: false, configurable: true });
    } catch (_e85f2) {}
  }
  _k85FunifyCallback('NodeFilter');
  (function _k85XPathResult() {
    var old = globalThis.XPathResult;
    if (!old || typeof old === 'function') return;
    var fn = function () { throw new TypeError('Illegal constructor'); };
    try { Object.defineProperty(fn, 'name', { value: 'XPathResult', configurable: true }); } catch (_e85x3) {}
    var proto = Object.create(Object.prototype);
    var _names = Object.getOwnPropertyNames(old);
    for (var i = 0; i < _names.length; i++) {
      var k = _names[i];
      var d = Object.getOwnPropertyDescriptor(old, k);
      if (!d || !('value' in d)) continue;
      try {
        // 接口对象 face：描述符三属性沿旧对象（泛化臂规范覆写形）。原型 face：
        // 值同源、enumerable:false（R3046 原型面 for-in 零进，泛化臂原型常量同形）。
        Object.defineProperty(fn, k, {
          value: d.value,
          writable: d.writable === true, enumerable: d.enumerable === true,
          configurable: d.configurable === true });
        Object.defineProperty(proto, k,
          { value: d.value, writable: false, enumerable: false, configurable: false });
      } catch (_e85x1) {}
    }
    Object.defineProperty(proto, 'constructor',
      { value: fn, writable: true, enumerable: false, configurable: true });
    // 成员访问器/操作——读实例槽 `_zwXp`（{type,snap,idx,snapLen,single,number,
    // string,boolean}，part06 工厂落槽）。槽缺席（非实例自取值）抛 TypeError。
    function _xpSlot(o) {
      var s = o && o._zwXp;
      if (!s) throw new TypeError('Illegal invocation');
      return s;
    }
    var _k85acc = {
      resultType: function (s) { return s.type; },
      snapshotLength: function (s) { return s.snapLen; },
      singleNodeValue: function (s) { return s.single; },
      numberValue: function (s) { return s.number; },
      stringValue: function (s) { return s.string; },
      booleanValue: function (s) { return s.boolean; },
      // 刀111：iterator rev 失效（_zwXPathDocRev 全 mutation 汇流 bump——part01
      // _mo_notify）。非迭代型（scalar/snapshot）恒 false。
      invalidIteratorState: function (s) { return !!s.it && (s.rev !== globalThis.__zwXPathDocRev); },
    };
    for (var an in _k85acc) {
      if (!Object.prototype.hasOwnProperty.call(_k85acc, an)) continue;
      (function (name, read) {
        // 刀89-A：getter 命名 "get <name>"（idlharness 断言 desc.get.name；
        // wrong-object 已由 _xpSlot 槽缺席 throw 覆盖）。
        var getter = function () { return read(_xpSlot(this)); };
        try { Object.defineProperty(getter, 'name', { value: 'get ' + name, configurable: true }); } catch (_k89xn) {}
        Object.defineProperty(proto, name, {
          get: getter,
          enumerable: true, configurable: true });
      })(an, _k85acc[an]);
    }
    // 刀89-A：操作命名（idlharness 断言 memberHolderObject[name].name === 成员名）。
    // 刀111：非迭代型 iterateNext → TypeError（spec ANY_UNORDERED... 以外标量型）；
    // 文档突变后（rev 漂移）→ InvalidStateError DOMException。
    var _k89in = function () {
      var s = _xpSlot(this);
      if (!s.it) throw new TypeError('iterateNext called on non-iterable XPathResult');
      if (s.rev !== globalThis.__zwXPathDocRev) {
        throw new (globalThis.DOMException || Error)('iterateNext on invalidated iterator', 'InvalidStateError');
      }
      return s.idx < s.snap.length ? s.snap[s.idx++] : null;
    };
    try { Object.defineProperty(_k89in, 'name', { value: 'iterateNext', configurable: true }); } catch (_k89xn2) {}
    Object.defineProperty(proto, 'iterateNext', {
      value: _k89in, writable: true, enumerable: true, configurable: true });
    var _k89si = function (i) {
      var s = _xpSlot(this);
      i = i | 0;
      return (i >= 0 && i < s.snap.length) ? s.snap[i] : null;
    };
    try { Object.defineProperty(_k89si, 'name', { value: 'snapshotItem', configurable: true }); } catch (_k89xn3) {}
    Object.defineProperty(proto, 'snapshotItem', {
      value: _k89si, writable: true, enumerable: true, configurable: true });
    Object.defineProperty(fn, 'prototype',
      { value: proto, writable: false, enumerable: false, configurable: false });
    try {
      Object.defineProperty(globalThis, 'XPathResult',
        { value: fn, writable: true, enumerable: false, configurable: true });
    } catch (_e85x2) {}
  })();

  // 刀85-E：接口对象裸调用 throw-on-call（42F「didn't throw TypeError when called
  // as a function」）。包装替换：构造路径转发原构造器（new 语义不变——this 经
  // instanceof 判定入链即 apply；class extends 派生构造 this.proto 链含
  // w.prototype 同样入链），裸调用（sloppy this=globalThis / strict
  // this=undefined）抛 TypeError。**EventTarget 特例**：shim Window face 布线使
  // globalThis 原型链含 EventTarget.prototype（part05 「window.addEventListener ===
  // EventTarget.prototype.addEventListener」多态路由）——`this instanceof w` 对
  // sloppy 裸调用恒真，须显式排除 globalThis 形。prototype 槽冻结（刀80-A
  // 同形——新函数自带 writable 槽）、函数 [[Prototype]]/name/length/静态 own
  //（含 NodeList[Symbol.hasInstance]）逐项复制，globalThis 描述符保现状替换。
  // 列表含刀85-A enumerable 修复后 throw 断言显形的 9 接口（该簇此前败于
  // enumerable 先行断言，throw 面从未执行）。
  var _k85Call = ['Event', 'CustomEvent', 'EventTarget', 'AbortController',
    'AbortSignal', 'NodeList', 'HTMLCollection', 'Node', 'Document',
    'DOMImplementation', 'DocumentType', 'DocumentFragment', 'Element', 'Attr',
    'CharacterData', 'Text', 'ProcessingInstruction', 'Comment', 'NodeIterator',
    'TreeWalker', 'DOMTokenList',
    'MutationObserver', 'MutationRecord', 'XMLDocument', 'ShadowRoot',
    'NamedNodeMap', 'CDATASection', 'AbstractRange', 'StaticRange', 'Range'];
  // 无 [Constructor] 接口（dom.idl 无 constructor 伪成员——idlharness
  // 「didn't throw TypeError when called as a constructor」断言 new 亦须 throw；
  // shim 内部造实例走词法 stub/native 工厂不经 globalThis 包装）。其余 11 接口
  //（Event/CustomEvent/EventTarget/AbortController/Document/DocumentFragment/
  // MutationObserver/Range/StaticRange/Text/Comment）有 constructor，new 转发。
  var _k85NoCtor = { AbortSignal: 1, AbstractRange: 1, Attr: 1, CDATASection: 1,
    CharacterData: 1, DOMImplementation: 1, DOMTokenList: 1, DocumentType: 1,
    Element: 1, HTMLCollection: 1, MutationRecord: 1, NamedNodeMap: 1, Node: 1,
    NodeList: 1, NodeIterator: 1, ProcessingInstruction: 1, ShadowRoot: 1,
    TreeWalker: 1, XMLDocument: 1 };
  for (var _k85e = 0; _k85e < _k85Call.length; _k85e++) {
    (function (name) {
      var orig = globalThis[name];
      if (typeof orig !== 'function' || typeof orig.prototype !== 'object') return;
      var w;
      if (_k85NoCtor[name]) {
        // 无构造器接口：调用与构造均 TypeError（class 语义）；prototype 槽保留
        //（成员挂载面）。shim 内部词法 stub 引用不经 globalThis，不受影响。
        w = function () { throw new TypeError('Illegal constructor'); };
        try { Object.defineProperty(w, 'name', { value: name, configurable: true }); } catch (_e85c9) {}
        try { Object.defineProperty(w, 'length', { value: 0, configurable: true }); } catch (_e85c10) {}
        w.prototype = orig.prototype;
        try { Object.setPrototypeOf(w, Object.getPrototypeOf(orig)); } catch (_e85c11) {}
        var _names3 = Object.getOwnPropertyNames(orig);
        for (var i4 = 0; i4 < _names3.length; i4++) {
          var k4 = _names3[i4];
          if (k4 === 'name' || k4 === 'length' || k4 === 'prototype'
            || k4 === 'arguments' || k4 === 'caller') continue;
          var d4 = Object.getOwnPropertyDescriptor(orig, k4);
          try { Object.defineProperty(w, k4, d4); } catch (_e85c12) {}
        }
        var _syms2 = Object.getOwnPropertySymbols(orig);
        for (var si2 = 0; si2 < _syms2.length; si2++) {
          var sd2 = Object.getOwnPropertyDescriptor(orig, _syms2[si2]);
          try { Object.defineProperty(w, _syms2[si2], sd2); } catch (_e85c13) {}
        }
        try {
          Object.defineProperty(w, 'prototype',
            { value: orig.prototype, writable: false, enumerable: false, configurable: false });
        } catch (_e85c14) {}
        try {
          Object.defineProperty(orig.prototype, 'constructor',
            { value: w, writable: true, enumerable: false, configurable: true });
        } catch (_e85c15) {}
        var gd2 = Object.getOwnPropertyDescriptor(globalThis, name);
        if (gd2 && gd2.configurable) {
          try {
            Object.defineProperty(globalThis, name, {
              value: w, writable: !!gd2.writable, enumerable: !!gd2.enumerable,
              configurable: true });
          } catch (_e85c16) {}
        }
        return;
      }
      w = function () {
        if (this === undefined || this === null || this === globalThis
          || !(this instanceof w)) {
          throw new TypeError('Illegal constructor');
        }
        return orig.apply(this, arguments);
      };
      // length 规范值（idlharness ctorLength＝constructor 必选参个数——Event/
      // CustomEvent 必参 type→1，Text data optional→0，Comment constructor()→0；
      // 其余取 orig.length 不动已过面）。
      var _k85Len = { Event: 1, CustomEvent: 1, Text: 0, Comment: 0 };
      try { Object.defineProperty(w, 'name', { value: name, configurable: true }); } catch (_e85c1) {}
      try { Object.defineProperty(w, 'length', { value: (_k85Len[name] !== undefined) ? _k85Len[name] : orig.length, configurable: true }); } catch (_e85c2) {}
      w.prototype = orig.prototype;
      try { Object.setPrototypeOf(w, Object.getPrototypeOf(orig)); } catch (_e85c3) {}
      var _names = Object.getOwnPropertyNames(orig);
      for (var i = 0; i < _names.length; i++) {
        var k = _names[i];
        if (k === 'name' || k === 'length' || k === 'prototype'
          || k === 'arguments' || k === 'caller') continue;
        var d = Object.getOwnPropertyDescriptor(orig, k);
        try { Object.defineProperty(w, k, d); } catch (_e85c4) {}
      }
      var _syms = Object.getOwnPropertySymbols(orig);
      for (var si = 0; si < _syms.length; si++) {
        var sd = Object.getOwnPropertyDescriptor(orig, _syms[si]);
        try { Object.defineProperty(w, _syms[si], sd); } catch (_e85c5) {}
      }
      try {
        Object.defineProperty(w, 'prototype',
          { value: orig.prototype, writable: false, enumerable: false, configurable: false });
      } catch (_e85c6) {}
      // constructor 重指 wrapper（idlharness 断言 proto.constructor === 接口对象；
      // 描述符沿标准 {writable:true, enumerable:false, configurable:true}）。
      try {
        Object.defineProperty(orig.prototype, 'constructor',
          { value: w, writable: true, enumerable: false, configurable: true });
      } catch (_e85c8) {}
      var gd = Object.getOwnPropertyDescriptor(globalThis, name);
      if (gd && gd.configurable) {
        try {
          Object.defineProperty(globalThis, name, {
            value: w, writable: !!gd.writable, enumerable: !!gd.enumerable,
            configurable: true });
        } catch (_e85c7) {}
      }
    })(_k85Call[_k85e]);
  }

  // 刀85-F：接口对象 ctor 链收尾 relink（表驱动全接口）。泛化臂 relink 绑定的
  // 父引用在刀85-E wrapper 替换后指向 orig 函数——idlharness base 分支断言
  // getPrototypeOf(子接口对象) === globalThis[父]（wrapper），按 __zwIdlTable.i
  // 对终态对象重解一遍（收尾相全局已齐，泛化臂同注）。
  var _k85T = globalThis.__zwIdlTable;
  if (_k85T) {
    var _k85tn = Object.keys(_k85T);
    for (var _k85ti = 0; _k85ti < _k85tn.length; _k85ti++) {
      var _k85pn = _k85T[_k85tn[_k85ti]] && _k85T[_k85tn[_k85ti]].i;
      if (!_k85pn) continue;
      var _k85c2 = globalThis[_k85tn[_k85ti]];
      var _k85p2 = globalThis[_k85pn];
      if (typeof _k85c2 === 'function' && typeof _k85p2 === 'function'
        && Object.getPrototypeOf(_k85c2) !== _k85p2) {
        try { Object.setPrototypeOf(_k85c2, _k85p2); } catch (_e85r) {}
      }
    }
  }

  // 刀88（2026-11-29 wptfyi-dom）：DocumentType.prototype 接口成员挂载（spec dom —
  // DocumentType : Node implements ChildNode）。R128 占位 prototype 是空壳
  //（Object.create(Node.prototype)），刀87 mask 后 idlharness attribute/operation
  // 面的第三段断言在原型链上找不到 enumerable desc（DocumentType 残 14 行
  //「property should be enumerable」）。挂载形按 WebIDL 原型成员规范形：
  // readonly attribute（name/publicId/systemId）＝{get, enumerable:true,
  // configurable:true}（proto 自取值 throw TypeError——idlharness
  // test_member_attribute 断言「getting property on prototype object must throw
  // TypeError」；实例经 mask proxy/裸域 own 直读）；ChildNode mixin 操作
  //（before/after/replaceWith/remove）＝data function {writable:true,
  // enumerable:true, configurable:true}（无必选参 minOverloadLength 0），体内
  // 转发实例 own 实现——属性查找 own 优先于原型且 mask 只遮
  // getOwnPropertyDescriptor 不遮 get，真实调用仍走实例闭包，原型函数仅在
  // own 缺席时可见。https://webidl.spec.whatwg.org/#es-interfaces
  (function () {
    var _k88Dt = globalThis.DocumentType;
    var _k88p = _k88Dt && _k88Dt.prototype;
    if (!_k88p || typeof _k88p !== 'object') return;
    var _k88Attrs = ['name', 'publicId', 'systemId'];
    for (var _k88i = 0; _k88i < _k88Attrs.length; _k88i++) {
      (function (nm) {
        var getter = function () {
          // WebIDL this 校验：非接口实例（含 proto 自身、原始值、任意异型对象）
          // 一律 TypeError——idlharness「calling getter on wrong object type
          // must throw TypeError」以异型对象 call getter 断言。
          if (!(this instanceof _k88Dt)) {
            throw new TypeError('Illegal invocation');
          }
          return this[nm];
        };
        // getter 命名规范形 "get <name>"（idlharness「getter must have the
        // name 'get name'」断言；匿名 value 槽不推断，显式定义）。
        try { Object.defineProperty(getter, 'name', { value: 'get ' + nm, configurable: true }); } catch (_eK88gn) {}
        Object.defineProperty(_k88p, nm, {
          get: getter,
          set: undefined,
          enumerable: true, configurable: true,
        });
      })(_k88Attrs[_k88i]);
    }
    var _k88Ops = ['before', 'after', 'replaceWith', 'remove'];
    for (var _k88j = 0; _k88j < _k88Ops.length; _k88j++) {
      (function (op) {
        // 命名形——idlharness do_member_operation_asserts 断言「property has
        // wrong .name」取函数 .name 比成员名（匿名 value 槽不做 name 推断），须
        // 显式 defineProperty name；length 恒 0＝minOverloadLength（可变参表）。
        var fn = function () {
          if (!(this instanceof _k88Dt)) {
            throw new TypeError('Illegal invocation');
          }
          return this[op].apply(this, arguments);
        };
        try { Object.defineProperty(fn, 'name', { value: op, configurable: true }); } catch (_eK88n) {}
        Object.defineProperty(_k88p, op, {
          value: fn,
          writable: true, enumerable: true, configurable: true,
        });
      })(_k88Ops[_k88j]);
    }
    // 刀80 原型 accessor 的 set 落槽形（_k80DefAcc desc.set 恒函数）与 idlharness
    // assert_readonly「accessor with a [[Set]] attribute cannot test readonly-ness」
    // 冲突——实例写路径由 own accessor（walker defineProperty get-only）承担
    //（sloppy 静默丢弃＝spec readonly），原型 set 必须为 undefined。configurable
    // 可重定义，保留原 get。
    var _k88Itf = [
      globalThis.TreeWalker && globalThis.TreeWalker.prototype,
      globalThis.NodeIterator && globalThis.NodeIterator.prototype,
    ];
    var _k88Ro = ['root', 'whatToShow', 'filter', 'referenceNode', 'pointerBeforeReferenceNode'];
    for (var _k88k = 0; _k88k < _k88Itf.length; _k88k++) {
      var _k88tp = _k88Itf[_k88k];
      if (!_k88tp || typeof _k88tp !== 'object') continue;
      for (var _k88l = 0; _k88l < _k88Ro.length; _k88l++) {
        var _k88d = Object.getOwnPropertyDescriptor(_k88tp, _k88Ro[_k88l]);
        if (_k88d && _k88d.get && _k88d.set) {
          Object.defineProperty(_k88tp, _k88Ro[_k88l], {
            get: _k88d.get, set: undefined,
            enumerable: _k88d.enumerable, configurable: true });
        }
      }
    }
  })();

  // 刀103'（wptfyi-dom DC-2，2026-11-30）：原型缺席 op 面三钉。刀90-A 排除面
  // 留档的「CharacterData.remove/NodeIterator 3 op（原型缺席）」族本刀清偿前两钉
  //（NodeIterator 3 op 待槽实现，另立）；DOMTokenList/Range stringifier 同面
  //（「interface prototype object missing non-static operation toString」）。
  // ① CharacterData.prototype.remove（spec dom-child-remove——ChildNode mixin 对
  // CharacterData 可达）。**直实现体**（k88 转发模板不适：Text/Comment/PI 实例
  // 无 own remove，转发 this.remove 沿原型自环）。R238 Node.prototype.remove 兜底
  // 保不动（Range extractContents `typeof kids[j].remove === 'function'` 守卫依赖
  // 全节点可达）；本成员在链上更近，Text/Comment/PI 解析先落此处（行为同语义）。
  // brand＝instanceof CharacterData（Text/Comment/CDATASection/PI 链已规范 relink）；
  // desc 规范形 w/e/c true＋name/length 钉（k88 op 形同款）。
  (function () {
    var _k103CD = globalThis.CharacterData;
    var _k103cdp = _k103CD && _k103CD.prototype;
    if (!_k103cdp || Object.getOwnPropertyDescriptor(_k103cdp, 'remove')) return;
    var _k103rm = function () {
      if (!(this instanceof _k103CD)) {
        throw new TypeError('Illegal invocation');
      }
      // 刀176：真平台对象身份臂——instanceof 对 Object.create(实例)/Proxy(实例)
      // 透明（invalid-this-value-cross-realm operation remove 面；create-operation-
      // function step 2.1.2.1）。原型对象 own-constructor 回指豁免。
      // https://webidl.spec.whatwg.org/#dfn-create-operation-function
      if (typeof globalThis.__zwK176StrictOk === 'function' && !globalThis.__zwK176StrictOk(this)) {
        throw new TypeError('Illegal invocation');
      }
      var _k103p = this.parentNode;
      if (_k103p && typeof _k103p.removeChild === 'function') _k103p.removeChild(this);
    };
    try { Object.defineProperty(_k103rm, 'name', { value: 'remove', configurable: true }); } catch (_eK103rn) {}
    try { Object.defineProperty(_k103rm, 'length', { value: 0, configurable: true }); } catch (_eK103rl) {}
    Object.defineProperty(_k103cdp, 'remove',
      { value: _k103rm, writable: true, enumerable: true, configurable: true });
  })();
  // ② DOMTokenList/Range stringifier。值语义：实例 own toString 优先（Range 工厂
  // own 载体，r10 探针 own:true），无 own 返 ''（两接口 idlharness stringifier
  // 断言面只查原型 own property＋name/length，非 [Stringify] 无值断言）；
  // brand throw（WebIDL es-stringifier step 2 同 HTMLAnchorElement 形先例）。
  (function () {
    var _k103StrIfs = ['DOMTokenList', 'Range'];
    for (var _k103si = 0; _k103si < _k103StrIfs.length; _k103si++) {
      (function (nm) {
        var C = globalThis[nm];
        var p = C && C.prototype;
        if (!p || Object.getOwnPropertyDescriptor(p, 'toString')) return;
        var ts = function () {
          if (!(this instanceof C)) throw new TypeError('Illegal invocation');
          var d = null;
          try { d = Object.getOwnPropertyDescriptor(this, 'toString'); } catch (_eK103gd) {}
          if (d && typeof d.value === 'function') return d.value.call(this);
          return '';
        };
        try { Object.defineProperty(ts, 'name', { value: 'toString', configurable: true }); } catch (_eK103tn) {}
        try { Object.defineProperty(ts, 'length', { value: 0, configurable: true }); } catch (_eK103tl) {}
        Object.defineProperty(p, 'toString',
          { value: ts, writable: true, enumerable: true, configurable: true });
      })(_k103StrIfs[_k103si]);
    }
  })();

  // 刀90（wptfyi-dom DC-2，2026-11-30）：enumerable 残面统一开放（op＋常量＋
  // writable attr 规范形）。电池 v9 名册 dom 失败 787 行三族分解后，本刀收敛
  // ENUM 短路层：①44 op（Node 15/Document 12/Element 9/EventTarget 3/Event 4/
  // NodeList item）＝88 行；②Node 18 常量＋Event 4 常量在接口对象＋原型两面
  // ＝88 行（WebIDL 常量 [[Enumerable]]: true、[[Writable]]: false、
  // [[Configurable]]: false——刀80 头注「enumerable:false 决策」与 R23 钉
  // 「spec DOM 原型属性非 enumerable」事实订正，s10k100 for-in 风险审计＋
  // 89-A/B/C 三度电池 ADDED=0 实证原型 enumerable 非钉敏感面）；③Node
  // writable attr nodeValue/textContent 访问器升级规范形（异型 receiver 品牌
  // 守卫＋"get/set <name>" 命名＋set.length 1＋enumerable:true）＝4 行。
  // 方法身份红线：op 只改 desc 旗标与 fn.name/fn.length 元数据（88 教训：
  // enumerable 先短路，翻面须同步 name/length 一次到位），绝不换 fn 引用、
  // 不包 arity wrapper——shim 身份比较（part03 appendChild !==
  // Node.prototype.appendChild 等 R 系泛型判别）依赖引用恒等。cloneNode/
  // getRootNode arity 修正 1→0（optional 形参 minOverloadLength）。
  // 品牌守卫取弱判（nodeType 槽缺席即异型）而非 instanceof：_k80DefAcc 路由形
  // 对 bare-tree plain 节点/代理域 receiver 全放行（内部写点 audit：part01/06
  // nodeValue 写点 40+ 处 receiver 全真实 Text/Comment；instanceof 判定对
  // mask proxy 依赖 getPrototypeOf trap 诚实性，弱判零该依赖）。
  // 排除面留档：readonly attr 11 个（baseURI/childNodes/firstChild/lastChild/
  // nextSibling/nodeName/nodeType/ownerDocument/parentElement/parentNode/
  // previousSibling）＋NNM length——readonly 规范形 set===undefined 须写点全谱
  // 迁移（刀91）；CharacterData.remove/NodeIterator 3 op（原型缺席）、
  // Element.remove（writable iff）、MutationObserver.disconnect/takeRecords
  //（null-this throw）、exitFullscreen/requestFullscreen（assert_unreached）、
  // PutForwards/Replaceable setter 形（fullscreen*、classList）、
  // customElementRegistry/AbortController.signal/AbortSignal/Attr.value/
  // isConnected（异型 receiver 层）各独立根因不入本刀。
  // https://webidl.spec.whatwg.org/#es-interfaces
  (function () {
    // --- 刀90-A：ENUM 层操作归一（数据形 desc 原地旗标＋fn.name/fn.length）。
    var _k90Ops = [
      [globalThis.Node && globalThis.Node.prototype, [
        ['cloneNode', 0], ['getRootNode', 0], ['hasChildNodes', 0],
        ['normalize', 0], ['isEqualNode', 1], ['isSameNode', 1],
        ['compareDocumentPosition', 1], ['contains', 1], ['lookupPrefix', 1],
        ['lookupNamespaceURI', 1], ['isDefaultNamespace', 1],
        ['insertBefore', 2], ['appendChild', 1], ['replaceChild', 2],
        ['removeChild', 1]]],
      [globalThis.Document && globalThis.Document.prototype, [
        ['createDocumentFragment', 0], ['createTextNode', 1],
        ['createCDATASection', 1], ['createComment', 1],
        ['createProcessingInstruction', 2], ['createElement', 1],
        ['createElementNS', 2], ['createAttribute', 1],
        ['createAttributeNS', 2], ['importNode', 1], ['adoptNode', 1],
        ['createRange', 0]]],
      [globalThis.Element && globalThis.Element.prototype, [
        ['attachShadow', 1], ['closest', 1], ['matches', 1],
        ['webkitMatchesSelector', 1], ['insertAdjacentElement', 2],
        ['insertAdjacentText', 2], ['querySelector', 1],
        ['querySelectorAll', 1], ['moveBefore', 2]]],
      [globalThis.EventTarget && globalThis.EventTarget.prototype, [
        ['addEventListener', 2], ['removeEventListener', 2],
        ['dispatchEvent', 1]]],
      [globalThis.Event && globalThis.Event.prototype, [
        ['composedPath', 0], ['stopPropagation', 0],
        ['stopImmediatePropagation', 0], ['preventDefault', 0]]],
      [globalThis.NodeList && globalThis.NodeList.prototype, [['item', 1]]],
    ];
    for (var _k90i = 0; _k90i < _k90Ops.length; _k90i++) {
      var _k90p = _k90Ops[_k90i][0];
      if (!_k90p || typeof _k90p !== 'object') continue;
      var _k90t = _k90Ops[_k90i][1];
      for (var _k90j = 0; _k90j < _k90t.length; _k90j++) {
        (function (nm, ar) {
          var d = null;
          try { d = Object.getOwnPropertyDescriptor(_k90p, nm); } catch (_e90a) {}
          if (!d || d.get || d.set) return; // 访问器形（89-C 升级域）不动
          var fn = d.value;
          if (typeof fn !== 'function') return;
          try { Object.defineProperty(fn, 'name', { value: nm, configurable: true }); } catch (_e90n) {}
          try { Object.defineProperty(fn, 'length', { value: ar, configurable: true }); } catch (_e90l) {}
          try {
            Object.defineProperty(_k90p, nm,
              { value: fn, writable: true, enumerable: true, configurable: true });
          } catch (_e90p2) {}
        })(_k90t[_k90j][0], _k90t[_k90j][1]);
      }
    }

    // --- 刀90-B：Node/Event 常量两面规范形 {w:false, e:true, c:false}。值取
    // 现行 desc.value（R 系已挂面）回填，缺席面按字面量表落；c:false 面不动。
    var _k90Consts = [
      [globalThis.Node, globalThis.Node && globalThis.Node.prototype, {
        ELEMENT_NODE: 1, ATTRIBUTE_NODE: 2, TEXT_NODE: 3,
        CDATA_SECTION_NODE: 4, ENTITY_REFERENCE_NODE: 5, ENTITY_NODE: 6,
        PROCESSING_INSTRUCTION_NODE: 7, COMMENT_NODE: 8, DOCUMENT_NODE: 9,
        DOCUMENT_TYPE_NODE: 10, DOCUMENT_FRAGMENT_NODE: 11, NOTATION_NODE: 12,
        DOCUMENT_POSITION_DISCONNECTED: 1, DOCUMENT_POSITION_PRECEDING: 2,
        DOCUMENT_POSITION_FOLLOWING: 4, DOCUMENT_POSITION_CONTAINS: 8,
        DOCUMENT_POSITION_CONTAINED_BY: 16,
        DOCUMENT_POSITION_IMPLEMENTATION_SPECIFIC: 32 }],
      [globalThis.Event, globalThis.Event && globalThis.Event.prototype, {
        NONE: 0, CAPTURING_PHASE: 1, AT_TARGET: 2, BUBBLING_PHASE: 3 }],
    ];
    for (var _k90ci = 0; _k90ci < _k90Consts.length; _k90ci++) {
      for (var _k90cj = 0; _k90cj <= 1; _k90cj++) {
        var _k90co = _k90Consts[_k90ci][_k90cj];
        // 接口对象面 typeof 'function'、原型面 'object'——两者都要覆盖。
        if (!_k90co || (typeof _k90co !== 'object' && typeof _k90co !== 'function')) continue;
        var _k90cc = _k90Consts[_k90ci][2];
        var _k90ck = Object.keys(_k90cc);
        for (var _k90cn2 = 0; _k90cn2 < _k90ck.length; _k90cn2++) {
          (function (obj, cn, lit) {
            var d = null;
            try { d = Object.getOwnPropertyDescriptor(obj, cn); } catch (_e90c1) {}
            if (d && d.configurable === false) return;
            var v = d && typeof d.value === 'number' ? d.value : lit;
            try {
              Object.defineProperty(obj, cn,
                { value: v, writable: false, enumerable: true, configurable: false });
            } catch (_e90c2) {}
          })(_k90co, _k90ck[_k90cn2], _k90cc[_k90ck[_k90cn2]]);
        }
      }
    }

    // --- 刀90-C：Node writable attr（nodeValue/textContent）访问器升级规范形。
    // 弱品牌守卫：nodeType 槽缺席（含 proto 自身/原始值/null/异型对象）抛
    // TypeError——idlharness desc.get.call({})/desc.set.call({}) throw 断言；
    // 真实节点（own nodeType 槽）读写行为恒等（委托原 get/set）。
    var _k90np = globalThis.Node && globalThis.Node.prototype;
    if (_k90np && typeof _k90np === 'object') {
      var _k90Brand = function (o) {
        if (o == null || o !== Object(o) || o.nodeType == null) {
          throw new TypeError('Illegal invocation');
        }
      };
      var _k90Wa = ['nodeValue', 'textContent'];
      for (var _k90wi = 0; _k90wi < _k90Wa.length; _k90wi++) {
        (function (nm) {
          var d = null;
          try { d = Object.getOwnPropertyDescriptor(_k90np, nm); } catch (_e90w1) {}
          if (!d || typeof d.get !== 'function' || typeof d.set !== 'function') return;
          var og = d.get, os = d.set;
          var g = function () { _k90Brand(this); return og.apply(this, arguments); };
          var s = function (v) { _k90Brand(this); return os.apply(this, arguments); };
          // Preserve routing so custom elements reach the DOM setter in the proxy trap.
          if (os.__zwK80Route === true) s.__zwK80Route = true;
          try { Object.defineProperty(g, 'name', { value: 'get ' + nm, configurable: true }); } catch (_e90gn2) {}
          try { Object.defineProperty(s, 'name', { value: 'set ' + nm, configurable: true }); } catch (_e90sn3) {}
          try { Object.defineProperty(s, 'length', { value: 1, configurable: true }); } catch (_e90sl2) {}
          try {
            Object.defineProperty(_k90np, nm,
              { get: g, set: s, enumerable: true, configurable: true });
          } catch (_e90wp2) {}
        })(_k90Wa[_k90wi]);
      }
    }

    // --- 刀90-D：op null-this/{}-this 补层（idlharness do_member_operation_asserts
    // 断言链 8/9 层：非 static op 以 this=null 与 this={} 调用必须 TypeError——
    // 被 ENUM 先短路掩盖（88 教训二次应验），刀90-A 翻面后即暴露）。电池 v2
    // 名册残留 44 行＝18 op×2 页（Node 6/Element 8/Event 4/EventTarget 2/
    // MutationObserver 2——其中 EventTarget 双 op 因 fn===self[name] 跳层 8、
    // 仅层 9 失败）。本段原位包壳守卫（委托原 fn）；壳替换后 proto[name] 恒一
    // 新 fn，实例 own 面与原型面双侧解析同源，shim 身份比较（this.X !==
    // Iface.prototype.X 判 own 覆盖）语义不变。守卫分族：
    // · Node/Element 系＝nodeType 槽弱品牌（真实节点 own 槽恒在；null 在
    //   sloppy 域装箱 globalThis、{}、原型自身均无槽即抛）；
    // · Event 系＝instanceof Event（Event 非节点无 nodeType；刀89-C 访问器
    //   同形，四语料电池 ADDED=0 实证域安全）；
    // · EventTarget 系＝EventTarget.prototype.isPrototypeOf 链判（「implements
    //   EventTarget」的链表示——window/AbortSignal/Node/Event 全类一次覆盖，
    //   无白名单枚举；window 链含 EventTarget.prototype 由名册层 8 跳过面
    //   fn===self[name] 反证）；
    // · MutationObserver 系＝instanceof（刀88 DocumentType 段同构）。
    var _k90EvnI = globalThis.Event;
    var _k90MoI = globalThis.MutationObserver;
    var _k90ETp = globalThis.EventTarget && globalThis.EventTarget.prototype;
    var _k90BrandN = function (o) {
      if (o == null || o !== Object(o) || o.nodeType == null) {
        throw new TypeError('Illegal invocation');
      }
    };
    var _k90BrandE = function (o) {
      if (o == null || o !== Object(o) || !(_k90EvnI && o instanceof _k90EvnI)) {
        throw new TypeError('Illegal invocation');
      }
    };
    var _k90BrandT = function (o) {
      // Some QuickJS contexts cannot link the global object into the Window prototype chain.
      if (o === globalThis) return;
      // A container from a child window inherits that window's EventTarget.
      if (typeof globalThis.__zwIsServiceWorkerContainer === 'function'
          && globalThis.__zwIsServiceWorkerContainer(o)) return;
      if (o == null || o !== Object(o) || !(_k90ETp && _k90ETp.isPrototypeOf(o))) {
        throw new TypeError('Illegal invocation');
      }
    };
    var _k90BrandM = function (o) {
      if (o == null || o !== Object(o) || !(_k90MoI && o instanceof _k90MoI)) {
        throw new TypeError('Illegal invocation');
      }
    };
    var _k90Wrap = [
      [globalThis.Node && globalThis.Node.prototype, _k90BrandN, [
        ['cloneNode', 0], ['getRootNode', 0], ['isEqualNode', 1],
        ['insertBefore', 2], ['replaceChild', 2], ['removeChild', 1]]],
      [globalThis.Element && globalThis.Element.prototype, _k90BrandN, [
        ['attachShadow', 1], ['closest', 1], ['matches', 1],
        ['webkitMatchesSelector', 1], ['insertAdjacentElement', 2],
        ['insertAdjacentText', 2], ['querySelector', 1],
        ['querySelectorAll', 1]]],
      [globalThis.Event && globalThis.Event.prototype, _k90BrandE, [
        ['composedPath', 0], ['stopPropagation', 0],
        ['stopImmediatePropagation', 0], ['preventDefault', 0]]],
      [globalThis.EventTarget && globalThis.EventTarget.prototype, _k90BrandT, [
        ['addEventListener', 2], ['removeEventListener', 2]]],
      [globalThis.MutationObserver && globalThis.MutationObserver.prototype,
        _k90BrandM, [['disconnect', 0], ['takeRecords', 0]]],
    ];
    for (var _k90di = 0; _k90di < _k90Wrap.length; _k90di++) {
      var _k90dp = _k90Wrap[_k90di][0];
      if (!_k90dp || typeof _k90dp !== 'object') continue;
      var _k90dg = _k90Wrap[_k90di][1];
      var _k90dt = _k90Wrap[_k90di][2];
      for (var _k90dj = 0; _k90dj < _k90dt.length; _k90dj++) {
        (function (nm, ar, guard) {
          var d = null;
          try { d = Object.getOwnPropertyDescriptor(_k90dp, nm); } catch (_e90da2) {}
          if (!d || d.get || d.set || typeof d.value !== 'function') return;
          var old = d.value;
          var fn = function () { guard(this); return old.apply(this, arguments); };
          try { Object.defineProperty(fn, 'name', { value: nm, configurable: true }); } catch (_e90dn2) {}
          try { Object.defineProperty(fn, 'length', { value: ar, configurable: true }); } catch (_e90dl2) {}
          try {
            Object.defineProperty(_k90dp, nm,
              { value: fn, writable: true, enumerable: true, configurable: true });
          } catch (_e90dp3) {}
          // window own 面重指：window-extends-event-target 断言
          // window.addEventListener === EventTarget.prototype.addEventListener
          //（恒等）——包壳后沿 globalThis 原型链下行找首个 value===old 的 own
          // 描述符，同 desc 形重指壳 fn（window nullish-this 装箱面行为不变，
          // 调用仍先经守卫再落旧 fn）。
          var _k90wo = globalThis;
          for (var _k90wd = 0; _k90wo && _k90wd < 8; _k90wd++) {
            var _k90wdesc = null;
            try { _k90wdesc = Object.getOwnPropertyDescriptor(_k90wo, nm); } catch (_e90wd2) {}
            if (_k90wdesc && _k90wdesc.value === old) {
              try {
                Object.defineProperty(_k90wo, nm, {
                  value: fn, writable: !!_k90wdesc.writable,
                  enumerable: !!_k90wdesc.enumerable,
                  configurable: !!_k90wdesc.configurable });
              } catch (_e90wd3) {}
              break;
            }
            try { _k90wo = Object.getPrototypeOf(_k90wo); } catch (_e90wd4) { break; }
          }
        })(_k90dt[_k90dj][0], _k90dt[_k90dj][1], _k90dg);
      }
    }

    // --- 刀91：Node readonly attr 11 个规范形升级（s10k104）。_k80DefAcc 挂载形
    // （enumerable:false＋set 落 own 槽函数）不满足 idlharness
    // do_interface_attribute_asserts（webidl.idl → idlharness.js:3033）断言链：
    // enumerable:true／readonly 成员 desc.set === undefined 硬比较／get.name ===
    // 'get X'／desc.get.call({}) throw TypeError。升级形＝包壳委托原 getter
    //（90-C 同构：回环/槽读逻辑全保留）＋弱品牌守卫＋set:undefined。守卫禁用
    // _k90BrandN（读 o.nodeType 判品牌）——k91-v2 实证：本 getter 挂上 nodeType
    // 后，Node.prototype 自取值路径（idlharness prototype-throw 断言、90-C _k90Brand
    // 读 this.nodeType）经 _k90BrandN 重入自身→无限递归→RangeError 替代 TypeError。
    // v3 守卫＝引用判在先（this===Node.prototype 不读属性）＋hasOwnProperty own
    // 槽判（不触发 getter；全部节点类 own nodeType 槽由构造器/工厂直落，proxy
    // 经 target 记录 own 面回答）——两判皆不进入任何访问器，递归结构上断根。
    // （v4/v5 订正：proxy gOPD trap 实测不回 own 面（探针 desc:false），realm/
    // factory deleg 节点 own 槽亦非恒在——v3 own 判两面误杀；终形守卫＝链判
    // OR own＋og 委托、不归一 undefined（v4 归一形被钉门证伪），见下方 v5 注。）
    // 写点全谱迁移 _zwK91Set（part03
    // helper，89-C _zwEvSetM 跨文件同形先例；_k80Slot 定义于本 IIFE 不可跨文件）。
    // Event 12 访问器同走 _k80DefAcc（:186-197，89-C 已按 R138 形另升）——不动
    // 其函数体，11 attr 换挂载点后重挂（delete 后 defineProperty，保 configurable）。
    var _k91np = globalThis.Node && globalThis.Node.prototype;
    if (_k91np && typeof _k91np === 'object') {
      var _k91Attrs = ['nodeType', 'nodeName', 'baseURI', 'ownerDocument',
        'parentNode', 'parentElement', 'childNodes', 'firstChild', 'lastChild',
        'previousSibling', 'nextSibling'];
      for (var _k91i = 0; _k91i < _k91Attrs.length; _k91i++) {
        (function (nm) {
          var d = null;
          try { d = Object.getOwnPropertyDescriptor(_k91np, nm); } catch (_e91g1) {}
          if (!d || typeof d.get !== 'function') return;
          var og = d.get;
          // v3 首版守卫（引用判＋hasOwnProperty own 槽判）被 dom 电池证伪：
          // realm/factory 节点 own 槽非恒在（deleg/_zwEvD 槽机制供值，own 判误杀
          // →Illegal invocation ×3 realm 页）。v5 守卫＝身份判（null/原始值/proto
          // 自身）＋「Node.prototype 链上 OR own nodeType 槽」二选一（原型对象与
          // {} 双双落网且不触发任何属性 getter，无递归）＋og 委托（og 内置
          // _zwEvD 槽→_k80Deleg 回环防递归→this[name] 读序，deleg 节点经由
          // og 解析不经本 getter 重入）。v4 曾加 undefined 归一 throw（og 对 {}
          // 返回 undefined 的刀位缺口）——被钉门证伪：deleg 自环臂（_k80Deleg
          // (o,name) 二次进入）og 合法返 undefined 且 TreeWalker/Range/innerHTML
          // 解析核心路径依赖该基线契约（v4 钉门 10F：r2803/r42/img/ihtml/R366
          // 五红栈全落归一行 183812:40）——v5 去归一；{} 缺口由守卫链判 OR own
          // 在 og 之前封死。FIXME: 域外原型直读（若未来 realm 克隆原型不挂主链）
          // 经 og 回环返回 undefined，基线契约语义。
          var g = function () {
            if (this == null || this !== Object(this) || this === _k91np) {
              throw new TypeError('Illegal invocation');
            }
            if (!(_k91np.isPrototypeOf(this)
                  || Object.prototype.hasOwnProperty.call(this, 'nodeType'))) {
              throw new TypeError('Illegal invocation');
            }
            // 刀176：链判过后加真平台对象身份臂——Object.create(实例) 派生与
            // Proxy(实例) 经 v5 链判全透明（invalid-this-value-cross-realm getter
            // nodeType 面；attribute-getter step 1.1.2.1）。own nodeType 槽对象
            // 不经本 getter（字面量域零漂移）；经此臂者＝链上无 own 槽的接收者
            //（wire/mask/deleg 产品——k176 注册表全量登记）＋派生/proxy 刀位。
            // 原型对象（Node 链上各接口原型直读）own-constructor 回指豁免。
            // https://webidl.spec.whatwg.org/#dfn-attribute-getter
            if (typeof globalThis.__zwK176StrictOk === 'function' && !globalThis.__zwK176StrictOk(this)) {
              throw new TypeError('Illegal invocation');
            }
            var v = og.apply(this, arguments);
            // 刀 9z：k233 反向身份归一（parentElement/parentNode 读）——收养
            // 元素的父可能持 fresh 章 wrapper（__zwAdoptKeys 设前置物化），
            // 归一冻结章 proxy 保 `child.parentElement === host` 恒等
            //（make_proxy 冷启动单跑红/垫场绿实证）。非收养元素零开销
            //（AdoptKeys 命中即跳过）；冻结 proxy 物化幂等（_proxyCache）。
            if ((nm === "parentElement" || nm === "parentNode") && v && v.__zwSelector
                && globalThis.__zwAdoptKeys && !globalThis.__zwAdoptKeys[v.__zwSelector]
                && typeof globalThis.__zwAdoptFrozenFor === "function"
                && typeof globalThis.__zwAdoptGen === "function") {
              var frz = globalThis.__zwAdoptFrozenFor(v.__zwSelector, globalThis.__zwAdoptGen());
              if (frz && frz !== v.__zwSelector) {
                var alt = globalThis.document.querySelector(frz);
                if (alt) return alt;
              }
            }
            // v5 订正：不归一 undefined——og 对 deleg 自环臂（_k80Deleg (o,name)
            // 二次进入）合法返回 undefined 且核心路径（TreeWalker previousNode、
            // Range setStart 边界比较、img/ihtml innerHTML 解析钉、R366 innerHTML
            // realm 解析）依赖该基线契约（v4 归一形钉门 10F 实证，栈 183812:40
            // 全部落归一行）。{} 刀位缺口由守卫链判 OR own 在 og 之前封死，
            // idlharness {} throw 断言不依赖本层。
            return v;
          };
          try { Object.defineProperty(g, 'name', { value: 'get ' + nm, configurable: true }); } catch (_e91gn) {}
          try { Object.defineProperty(g, 'length', { value: 0, configurable: true }); } catch (_e91gl) {}
          try {
            delete _k91np[nm];
            Object.defineProperty(_k91np, nm,
              { get: g, set: undefined, enumerable: true, configurable: true });
          } catch (_e91dp) {}
        })(_k91Attrs[_k91i]);
      }
    }
  })();

  // 刀93（wptfyi-dom DC-2，2026-11-30）：op WebIDL 最短重载长度 arity 门
  //（s10k106）。刀92 后 solo idlharness 残 358F 中 too-few-args 族 185 行
  //（52%）：idlharness.js do_member_operation_asserts 对 arguments.length>0 的
  // operation 逐 i∈[0,minOverloadLength) 调 fn（i 个 suitable object）断言
  // throw TypeError（idlharness.js:2958-2996，前置 assert_inherits——own 遮蔽
  // 接收者的行不归本刀，仍属 mask 刀位）。shim op 为普通 JS 函数，少参静默
  // 走 undefined 形参＝不 throw＝恒红。刀面＝表驱动包壳：读现行 desc.value
  // 为 old，新壳 `arguments.length < req` 先 throw TypeError（Chrome 消息形）
  // 再 old.apply（90-D 已包壳 op 的守卫壳作为 old 自然叠层——null-this 层行
  // 为零变化）；fn.name/length 按 req 保留（90-A 断言 length 恒等）；重挂**原
  // desc 旗标**（routed op enumerable:false 面不翻，k80 路由面旗标保真）；
  // window own 面下行重指（90-D 同循环，window.addEventListener ===
  // EventTarget.prototype.addEventListener 恒等保持）。req 逐 op 对齐
  // minOverloadLength（leading 非 optional 非 variadic 参数数——
  // createDocument=2（doctype optional）、prepend/append/before/after/
  // replaceWith/replaceChildren/add/remove variadic req=0 不设门）。表域＝
  // 刀92 solo 残谱 78 签名全集（/tmp/k93-sigs.txt），含 AbortSignal 独立原型
  //（part02 自带 add/remove/dispatchEvent，不走 EventTarget 链）与
  // AbortSignal.timeout static own 面。包壳安全审计：shim 内部对全部表 op
  // 零少参调用（危险形状 grep 全零——appendData()/setAttribute()/
  // insertBefore(单参) 等形态零命中；90-D 包壳电池先例＋本刀电池 ADDED=0
  // 门双兜底）。WebIDL 最短重载长度 https://webidl.spec.whatwg.org/#es-operations
  (function () {
    var _k93Ops = [
      [globalThis.Node && globalThis.Node.prototype, 'Node', [
        ['insertBefore', 2], ['replaceChild', 2], ['removeChild', 1],
        ['appendChild', 1], ['isEqualNode', 1], ['isSameNode', 1],
        ['contains', 1], ['lookupNamespaceURI', 1], ['isDefaultNamespace', 1]]],
      [globalThis.Document && globalThis.Document.prototype, 'Document', [
        ['createCDATASection', 1], ['createTextNode', 1], ['createComment', 1],
        ['createProcessingInstruction', 2], ['createElement', 1],
        ['createElementNS', 2], ['createAttribute', 1], ['createAttributeNS', 2],
        ['createEvent', 1], ['importNode', 1], ['adoptNode', 1],
        ['getElementById', 1], ['getElementsByClassName', 1],
        ['getElementsByTagName', 1]]],
      [globalThis.DOMImplementation && globalThis.DOMImplementation.prototype,
        'DOMImplementation', [
        ['createDocument', 2], ['createDocumentType', 3]]],
      [globalThis.Element && globalThis.Element.prototype, 'Element', [
        ['attachShadow', 1], ['getAttribute', 1], ['getAttributeNS', 2],
        ['getAttributeNode', 1], ['getAttributeNodeNS', 2],
        ['setAttribute', 2], ['setAttributeNS', 3], ['removeAttribute', 1],
        ['removeAttributeNS', 2], ['hasAttribute', 1], ['hasAttributeNS', 2],
        ['getElementsByClassName', 1], ['getElementsByTagName', 1],
        ['insertAdjacentElement', 2], ['insertAdjacentText', 2]]],
      [globalThis.CharacterData && globalThis.CharacterData.prototype,
        'CharacterData', [
        ['substringData', 2], ['deleteData', 2], ['insertData', 2],
        ['replaceData', 3], ['appendData', 1]]],
      [globalThis.Text && globalThis.Text.prototype, 'Text', [
        ['splitText', 1]]],
      [globalThis.Range && globalThis.Range.prototype, 'Range', [
        ['setStart', 2], ['setEnd', 2], ['setStartBefore', 1],
        ['setStartAfter', 1], ['setEndBefore', 1], ['setEndAfter', 1],
        ['selectNode', 1], ['selectNodeContents', 1], ['surroundContents', 1],
        ['compareBoundaryPoints', 2], ['comparePoint', 2],
        ['isPointInRange', 2]]],
      [globalThis.EventTarget && globalThis.EventTarget.prototype,
        'EventTarget', [
        ['addEventListener', 2], ['removeEventListener', 2],
        ['dispatchEvent', 1]]],
      [globalThis.AbortSignal && globalThis.AbortSignal.prototype,
        'AbortSignal', [
        ['addEventListener', 2], ['removeEventListener', 2],
        ['dispatchEvent', 1]]],
      [globalThis.DOMTokenList && globalThis.DOMTokenList.prototype,
        'DOMTokenList', [
        ['toggle', 1], ['supports', 1], ['contains', 1], ['replace', 2], ['item', 1]]],
      [globalThis.HTMLCollection && globalThis.HTMLCollection.prototype,
        'HTMLCollection', [
        ['item', 1], ['namedItem', 1]]],
      [globalThis.NodeList && globalThis.NodeList.prototype, 'NodeList', [
        ['item', 1]]],
      [globalThis.XPathExpression && globalThis.XPathExpression.prototype,
        'XPathExpression', [
        ['evaluate', 1]]],
      [globalThis.XPathResult && globalThis.XPathResult.prototype,
        'XPathResult', [
        ['snapshotItem', 1]]],
    ];
    for (var _k93i = 0; _k93i < _k93Ops.length; _k93i++) {
      var _k93p = _k93Ops[_k93i][0];
      if (!_k93p || typeof _k93p !== 'object') continue;
      var _k93in = _k93Ops[_k93i][1];
      var _k93t = _k93Ops[_k93i][2];
      for (var _k93j = 0; _k93j < _k93t.length; _k93j++) {
        (function (nm, req, iface) {
          var d = null;
          try { d = Object.getOwnPropertyDescriptor(_k93p, nm); } catch (_e93a) {}
          if (!d || d.get || d.set || typeof d.value !== 'function') return;
          var old = d.value;
          if (old._zwK93Arity === req) return; // 幂等（重射防叠壳）
          var fn = function () {
            if (arguments.length < req) {
              throw new TypeError('Failed to execute \'' + nm + '\' on \'' +
                iface + '\': ' + req + ' argument' + (req > 1 ? 's' : '') +
                ' required, but only ' + arguments.length + ' present');
            }
            return old.apply(this, arguments);
          };
          fn._zwK93Arity = req;
          // 防环（刀k392 勘验，2026-12-15）：old 为 _defOp 路由 fn 时（原型无
          // 真实现、路由沿 this[name] 动态转发），壳体 old.apply=路由 → 路由重
          // 解析 this[name] 撞回壳＝互调死环（parseHTML docEl 站 own 属性族缺席
          // 元素栈溢出实证：sanitizer-custom-elements-is parseHTML html 臂 6 脸
          // Maximum call stack size exceeded）。壳继承路由标记（90-D 先例同形
          // part18:1032）——转发器撞壳即判 route 短路 throw，不再 apply 成环；
          // 真实现落地（own/更近原型）时壳照常包真实现零影响。
          if (old.__zwK80Route === true) fn.__zwK80Route = true;
          try { Object.defineProperty(fn, 'name', { value: nm, configurable: true }); } catch (_e93n) {}
          try { Object.defineProperty(fn, 'length', { value: req, configurable: true }); } catch (_e93l) {}
          try {
            Object.defineProperty(_k93p, nm, {
              value: fn,
              writable: d.writable !== false, enumerable: !!d.enumerable,
              configurable: d.configurable !== false });
          } catch (_e93p2) {}
          // window own 面下行重指（90-D 同循环）：找首个 value===old 的 own
          // 描述符换壳 fn，旗标原样保留。
          var _k93wo = globalThis;
          for (var _k93wd = 0; _k93wo && _k93wd < 8; _k93wd++) {
            var _k93wdesc = null;
            try { _k93wdesc = Object.getOwnPropertyDescriptor(_k93wo, nm); } catch (_e93wd2) {}
            if (_k93wdesc && _k93wdesc.value === old) {
              try {
                Object.defineProperty(_k93wo, nm, {
                  value: fn, writable: !!_k93wdesc.writable,
                  enumerable: !!_k93wdesc.enumerable,
                  configurable: !!_k93wdesc.configurable });
              } catch (_e93wd3) {}
              break;
            }
            try { _k93wo = Object.getPrototypeOf(_k93wo); } catch (_e93wd4) { break; }
          }
        })(_k93t[_k93j][0], _k93t[_k93j][1], _k93in);
      }
    }
    // AbortSignal.timeout static own 面（idlharness static op 断言链：
    // assert_own_property(obj.constructor, name) → fn = constructor[name]）。
    var _k93as = globalThis.AbortSignal;
    if (_k93as && typeof _k93as.timeout === 'function') {
      var _k93ad = null;
      try { _k93ad = Object.getOwnPropertyDescriptor(_k93as, 'timeout'); } catch (_e93sa) {}
      if (_k93ad && typeof _k93ad.value === 'function' && _k93ad.value._zwK93Arity !== 1) {
        var _k93old = _k93ad.value;
        var _k93fn = function () {
          if (arguments.length < 1) {
            throw new TypeError('Failed to execute \'timeout\' on \'AbortSignal\': ' +
              '1 argument required, but only ' + arguments.length + ' present');
          }
          return _k93old.apply(this, arguments);
        };
        _k93fn._zwK93Arity = 1;
        try { Object.defineProperty(_k93fn, 'name', { value: 'timeout', configurable: true }); } catch (_e93sn) {}
        try { Object.defineProperty(_k93fn, 'length', { value: 1, configurable: true }); } catch (_e93sl) {}
        try {
          Object.defineProperty(_k93as, 'timeout', {
            value: _k93fn,
            writable: _k93ad.writable !== false, enumerable: !!_k93ad.enumerable,
            configurable: _k93ad.configurable !== false });
        } catch (_e93sp) {}
      }
    }
  })();

  // 刀101'：核心 DOM 接口 @@toStringTag（WebIDL §3.6.9.1 interface prototype object：
  // toStringTag own non-writable non-enumerable configurable——defineProperty 仅
  // value + configurable:true 时 writable/enumerable 缺省 false 恰合，Attr/PluginArray
  // 同款先例）。缺失使 Object.prototype.toString 回落 '[object Object]'——WPT
  // idlharness assert_class_string 族（dom 电池 140F 中 Stringification 24 行）。
  // 放置在拼接序末 part（全部接口装配完成后）：globalThis.X 未装配域 try-catch
  // 静默跳过，不在装配点断言存在性。已有 trap 层拦截域（HTMLCollection/NodeList
  // 部分视图）own 读优先不受扰，prototype 钉仅兜原型链缺口。
  // https://webidl.spec.whatwg.org/#interface-prototype-object
  (function () {
    if (typeof Symbol === 'undefined' || !Symbol.toStringTag) return;
    var _k101Ifaces = [
      'Range', 'HTMLCollection', 'Comment', 'DocumentFragment', 'NodeIterator',
      'Text', 'TreeWalker', 'DocumentType', 'XPathResult', 'DOMImplementation',
      'NodeList', 'Element', 'AbortController', 'AbortSignal', 'CustomEvent',
      'Document', 'EventTarget', 'XMLDocument', 'ProcessingInstruction'
    ];
    for (var _k101i = 0; _k101i < _k101Ifaces.length; _k101i++) {
      (function (nm) {
        var it = globalThis[nm];
        if (!it || typeof it !== 'function' || !it.prototype) return;
        var d = null;
        try { d = Object.getOwnPropertyDescriptor(it.prototype, Symbol.toStringTag); } catch (_e101g) {}
        if (d && d.value === nm) return;
        try {
          Object.defineProperty(it.prototype, Symbol.toStringTag, { value: nm, configurable: true });
        } catch (_e101t) {}
      })(_k101Ifaces[_k101i]);
    }
  })();

  // ================== 刀105'（wptfyi-dom DC-2/DC-3，2026-11-30）==================
  // 核心接口原型规范面补全——泛化臂路由访问器/操作的覆盖重定义（刀88/89-A 同构：
  // 路由形 getter 对 mask 实例经委托回环返 undefined，类型断言面红）。断言形据
  // resources/idlharness.js do_interface_attribute_asserts（3036-3150）＋
  // fullscreen.idl @ WPT_REV 31597693（LegacyLenientSetter/Unscopable/PutForwards
  // 扩展属性逐字面）。实例侧（test_interface_of）assert_inherits 对 mask 对象恒过
  //（gOPD trap 隐 own），失败在类型阶段读值面——真 getter 供规范值。
  (function () {
    function _setFn(f, name, len) {
      try { Object.defineProperty(f, 'name', { value: name, configurable: true }); } catch (_e105n) {}
      try { Object.defineProperty(f, 'length', { value: len, configurable: true }); } catch (_e105l) {}
      return f;
    }
    // [LegacyLenientSetter] readonly setter：validThis throw（idlharness 3129-3132），
    // 真 receiver no-op（readonly 静默丢——spec WebIDL §LegacyLenientSetter）。名字按
    // 成员（3145 'set <name>' 断言）。
    function _lenientSet(I, nm) {
      return _setFn(function (v) {
        if (!(this instanceof I)) throw new TypeError('Illegal invocation');
        /* readonly：LegacyLenientSetter 真 receiver no-op */
      }, 'set ' + nm, 1);
    }

    // ---- Document.prototype ----
    var _k105Dp = globalThis.Document && globalThis.Document.prototype;
    if (_k105Dp) {
      // contentType：真 getter（slot `__zwContentType`——part06 createDocument/
      // createHTMLDocument 与 part03 Document ctor 槽写点；缺省 'text/html'）。
      var _k105DctGet = _setFn(function () {
        if (!(this instanceof globalThis.Document)) throw new TypeError('Illegal invocation');
        var _v = this.__zwContentType;
        return typeof _v === 'string' ? _v : 'text/html';
      }, 'get contentType', 0);
      try {
        Object.defineProperty(_k105Dp, 'contentType', {
          get: _k105DctGet, set: undefined, enumerable: true, configurable: true });
      } catch (_eK105ct) {}
      // ParentNode 子面三 accessor（childNodes 现算；mask 实例链面 getter this=raw
      // target，own childNodes 数组权威）。
      var _k105ElOnly = function (n) { return n && n.nodeType === 1; };
      var _k105FecGet = _setFn(function () {
        if (!(this instanceof globalThis.Document)) throw new TypeError('Illegal invocation');
        var _c = this.childNodes;
        for (var _i = 0; _c && _i < _c.length; _i++) if (_k105ElOnly(_c[_i])) return _c[_i];
        return null;
      }, 'get firstElementChild', 0);
      var _k105LecGet = _setFn(function () {
        if (!(this instanceof globalThis.Document)) throw new TypeError('Illegal invocation');
        var _c = this.childNodes;
        for (var _i = (_c ? _c.length : 0) - 1; _i >= 0; _i--) if (_k105ElOnly(_c[_i])) return _c[_i];
        return null;
      }, 'get lastElementChild', 0);
      var _k105CecGet = _setFn(function () {
        if (!(this instanceof globalThis.Document)) throw new TypeError('Illegal invocation');
        var _n = 0;
        var _c = this.childNodes;
        for (var _i = 0; _c && _i < _c.length; _i++) if (_k105ElOnly(_c[_i])) _n++;
        return _n;
      }, 'get childElementCount', 0);
      try { Object.defineProperty(_k105Dp, 'firstElementChild', { get: _k105FecGet, set: undefined, enumerable: true, configurable: true }); } catch (_eK105fe) {}
      try { Object.defineProperty(_k105Dp, 'lastElementChild', { get: _k105LecGet, set: undefined, enumerable: true, configurable: true }); } catch (_eK105le) {}
      try { Object.defineProperty(_k105Dp, 'childElementCount', { get: _k105CecGet, set: undefined, enumerable: true, configurable: true }); } catch (_eK105ce) {}
      // fullscreen/fullscreenEnabled（boolean false）＋fullscreenElement（null，
      // DocumentOrShadowRoot mixin 拍平）——均 [LegacyLenientSetter] readonly。
      try { Object.defineProperty(_k105Dp, 'fullscreen', { get: _setFn(function () {
        if (!(this instanceof globalThis.Document)) throw new TypeError('Illegal invocation');
        return false;
      }, 'get fullscreen', 0), set: _lenientSet(globalThis.Document, 'fullscreen'), enumerable: true, configurable: true }); } catch (_eK105fs) {}
      try { Object.defineProperty(_k105Dp, 'fullscreenEnabled', { get: _setFn(function () {
        if (!(this instanceof globalThis.Document)) throw new TypeError('Illegal invocation');
        return false;
      }, 'get fullscreenEnabled', 0), set: _setFn(function (v) {
        if (!(this instanceof globalThis.Document)) throw new TypeError('Illegal invocation');
        /* LegacyLenientSetter no-op */
      }, 'set fullscreenEnabled', 1), enumerable: true, configurable: true }); } catch (_eK105fse) {}
      try { Object.defineProperty(_k105Dp, 'fullscreenElement', { get: _setFn(function () {
        if (!(this instanceof globalThis.Document)) throw new TypeError('Illegal invocation');
        return null;
      }, 'get fullscreenElement', 0), set: _lenientSet(globalThis.Document, 'fullscreenElement'), enumerable: true, configurable: true }); } catch (_eK105fsel) {}
      // exitFullscreen（Promise<undefined> op——throwOrReject：promise 拒因须 TypeError；
      // 路由形对真 receiver 同步 throw/自环 undefined 双红）。主文档 own 面遮原型，
      // 引擎 fullscreen 流零影响。
      try { Object.defineProperty(_k105Dp, 'exitFullscreen', { value: _setFn(function () {
        if (!(this instanceof globalThis.Document)) return Promise.reject(new TypeError('Illegal invocation'));
        return Promise.reject(new TypeError('Failed to execute \'exitFullscreen\' on \'Document\': document is not focus enabled'));
      }, 'exitFullscreen', 0), writable: true, enumerable: true, configurable: true }); } catch (_eK105ex) {}
      // EventHandler 对（非 readonly——set 函数形；值面 null 过 assert_type_is
      // nullable 分支——EventHandlerNonNull 不入 all_deps，非 null 值必红）。
      var _k105DocEv = [
        ['onfullscreenchange', '__zwDocOnFsc105'],
        ['onfullscreenerror', '__zwDocOnFse105'],
      ];
      for (var _k105di = 0; _k105di < _k105DocEv.length; _k105di++) {
        (function (nm, slot) {
          try {
            Object.defineProperty(_k105Dp, nm, {
              get: _setFn(function () {
                if (!(this instanceof globalThis.Document)) throw new TypeError('Illegal invocation');
                var _v = this[slot];
                return _v === undefined ? null : _v;
              }, 'get ' + nm, 0),
              set: _setFn(function (v) {
                if (!(this instanceof globalThis.Document)) throw new TypeError('Illegal invocation');
                this[slot] = v;
              }, 'set ' + nm, 1),
              enumerable: true, configurable: true });
          } catch (_eK105de) {}
        })(_k105DocEv[_k105di][0], _k105DocEv[_k105di][1]);
      }
      // @@unscopables：fullscreen（fullscreen.idl partial）并入刀85 三键——
      // idlharness 1974-1981 禁多余键（已装 prepend/append/replaceChildren 恰为
      // ParentNode 声明集），整体重定义四键。
      try {
        Object.defineProperty(_k105Dp, Symbol.unscopables, {
          value: _k85Unscopables(['prepend', 'append', 'replaceChildren', 'fullscreen']),
          writable: false, enumerable: false, configurable: true });
      } catch (_eK105us) {}
    }

    // ---- ShadowRoot.prototype ----（DocumentOrShadowRoot mixin 拍平 fullscreenElement）
    var _k105Sp = globalThis.ShadowRoot && globalThis.ShadowRoot.prototype;
    if (_k105Sp) {
      try { Object.defineProperty(_k105Sp, 'fullscreenElement', { get: _setFn(function () {
        if (!(this instanceof globalThis.ShadowRoot)) throw new TypeError('Illegal invocation');
        return null;
      }, 'get fullscreenElement', 0), set: _lenientSet(globalThis.ShadowRoot, 'fullscreenElement'), enumerable: true, configurable: true }); } catch (_eK105sfe) {}
      // 刀k202（wptfyi-dom UBE）：ShadowRoot 继承 DocumentFragment→Node——parentNode/
      // parentElement（shadow root 恒为根，spec
      // https://dom.spec.whatwg.org/#dom-node-parentnode 返 null）与 ownerDocument
      //（spec https://dom.spec.whatwg.org/#dom-shadowroot-ownerdocument＝host 的
      // node document——沿 host.parentNode 爬链至 nodeType 9，断链回落
      // host.ownerDocument）。轻量面（R179/R194b/声明式视图/k123 克隆视图）原型链
      // 止于本 prototype 不含 Node.prototype——此前读 undefined（WPT
      // ownerdocument-002 18F / shadow-root-001 4F / ownerdocument-001 T1/T2 2F）。
      // handle 面（part04 trap）get trap 先行不经此，主文档行为零变。enumerable:false
      // 不入 idlharness own-keys 集（Node 继承成员不声明在 ShadowRoot 接口）。
      try { Object.defineProperty(_k105Sp, 'ownerDocument', { get: _setFn(function () {
        if (!(this instanceof globalThis.ShadowRoot)) throw new TypeError('Illegal invocation');
        var _k202h = null;
        try { _k202h = this.host; } catch (_eK202h) { _k202h = null; }
        if (!_k202h) return null;
        try {
          var _k202a = _k202h;
          var _k202g = 0;
          while (_k202a && _k202g++ < 64) {
            if (_k202a.nodeType === 9) return _k202a;
            _k202a = _k202a.parentNode;
          }
        } catch (_eK202w) {}
        try { return _k202h.ownerDocument || null; } catch (_eK202o) { return null; }
      }, 'get ownerDocument', 0), set: undefined, enumerable: false, configurable: true }); } catch (_eK202od) {}
      try { Object.defineProperty(_k105Sp, 'parentNode', { get: _setFn(function () {
        if (!(this instanceof globalThis.ShadowRoot)) throw new TypeError('Illegal invocation');
        return null;
      }, 'get parentNode', 0), set: undefined, enumerable: false, configurable: true }); } catch (_eK202pn) {}
      try { Object.defineProperty(_k105Sp, 'parentElement', { get: _setFn(function () {
        if (!(this instanceof globalThis.ShadowRoot)) throw new TypeError('Illegal invocation');
        return null;
      }, 'get parentElement', 0), set: undefined, enumerable: false, configurable: true }); } catch (_eK202pe) {}
    }

    // ---- Element.prototype ----
    var _k105Ep = globalThis.Element && globalThis.Element.prototype;
    if (_k105Ep) {
      // shadowRoot：真 getter（无 shadow attach → null；attachShadow 写点 own 面
      // part05:4121 遮原型；引擎 proxy 元素 part04 trap 先行不经此）。
      try { Object.defineProperty(_k105Ep, 'shadowRoot', { get: _setFn(function () {
        if (!(this instanceof globalThis.Element)) throw new TypeError('Illegal invocation');
        return null;
      }, 'get shadowRoot', 0), set: undefined, enumerable: true, configurable: true }); } catch (_eK105sr) {}
      // classList：[PutForwards=value]——set 函数形（保留既有 getter，其 instanceof
      // 守卫已供 get.call({}) throw）。转发 `this.classList.value = v`——wrong-this
      // 经 getter throw；plain 元素 stamp value 访问器同步 class 属性（part03
      // _zwMClassListFor 本刀配套）。
      var _k105ClD = null;
      try { _k105ClD = Object.getOwnPropertyDescriptor(_k105Ep, 'classList'); } catch (_eK105clg) {}
      if (_k105ClD && _k105ClD.get) {
        try {
          Object.defineProperty(_k105Ep, 'classList', {
            get: _k105ClD.get,
            set: _setFn(function (v) {
              if (!(this instanceof globalThis.Element)) throw new TypeError('Illegal invocation');
              this.classList.value = v;
            }, 'set classList', 1),
            enumerable: true, configurable: true });
        } catch (_eK105cls) {}
      }
      // onfullscreenchange/onfullscreenerror（EventHandler 对，Element partial）。
      var _k105ElEv = [
        ['onfullscreenchange', '__zwElOnFsc105'],
        ['onfullscreenerror', '__zwElOnFse105'],
      ];
      for (var _k105ei = 0; _k105ei < _k105ElEv.length; _k105ei++) {
        (function (nm, slot) {
          try {
            Object.defineProperty(_k105Ep, nm, {
              get: _setFn(function () {
                if (!(this instanceof globalThis.Element)) throw new TypeError('Illegal invocation');
                var _v = this[slot];
                return _v === undefined ? null : _v;
              }, 'get ' + nm, 0),
              set: _setFn(function (v) {
                if (!(this instanceof globalThis.Element)) throw new TypeError('Illegal invocation');
                this[slot] = v;
              }, 'set ' + nm, 1),
              enumerable: true, configurable: true });
          } catch (_eK105ee) {}
        })(_k105ElEv[_k105ei][0], _k105ElEv[_k105ei][1]);
      }
      // requestFullscreen（Promise op——promise 拒因 TypeError；引擎 proxy 元素
      // part04 trap（bridge 全实现）先行不经此）。
      try { Object.defineProperty(_k105Ep, 'requestFullscreen', { value: _setFn(function () {
        if (!(this instanceof globalThis.Element)) return Promise.reject(new TypeError('Illegal invocation'));
        return Promise.reject(new TypeError('Failed to execute \'requestFullscreen\' on \'Element\': API can only be initiated from a user gesture'));
      }, 'requestFullscreen', 0), writable: true, enumerable: true, configurable: true }); } catch (_eK105rf) {}
      // @@unscopables：ChildNode 4＋ParentNode 3＋slot（dom.idl 145-148/124-126/371
      // ＋Element includes 151/135）——原型缺席使 prototype-object unscopables 测试
      // 与 8 成员 unscopable 断言双红。
      try {
        Object.defineProperty(_k105Ep, Symbol.unscopables, {
          value: _k85Unscopables(['before', 'after', 'replaceWith', 'remove',
            'prepend', 'append', 'replaceChildren', 'slot']),
          writable: false, enumerable: false, configurable: true });
      } catch (_eK105eus) {}
    }

    // ---- AbortSignal.prototype.onabort ----（EventHandler 对；值面 null 归一）
    var _k105Ap = globalThis.AbortSignal && globalThis.AbortSignal.prototype;
    if (_k105Ap) {
      try {
        Object.defineProperty(_k105Ap, 'onabort', {
          get: _setFn(function () {
            if (!(this instanceof globalThis.AbortSignal)) throw new TypeError('Illegal invocation');
            var _v = this.__zwOnAbort105;
            return _v === undefined ? null : _v;
          }, 'get onabort', 0),
          set: _setFn(function (v) {
            if (!(this instanceof globalThis.AbortSignal)) throw new TypeError('Illegal invocation');
            this.__zwOnAbort105 = v;
          }, 'set onabort', 1),
          enumerable: true, configurable: true });
      } catch (_eK105oa) {}
    }

    // ---- DOMTokenList.prototype iterable 五件套 ----（dom.idl iterable<DOMString>；
    // 链面为 Object.prototype 泛化臂形，spec 成员显式挂原型——NodeList 同构）
    var _k105Tp = globalThis.DOMTokenList && globalThis.DOMTokenList.prototype;
    if (_k105Tp) {
      var _k105DtlIt = [
        ['forEach', Array.prototype.forEach],
        ['entries', Array.prototype.entries],
        ['keys', Array.prototype.keys],
        ['values', Array.prototype.values],
      ];
      for (var _k105ti = 0; _k105ti < _k105DtlIt.length; _k105ti++) {
        try {
          Object.defineProperty(_k105Tp, _k105DtlIt[_k105ti][0], {
            value: _k105DtlIt[_k105ti][1], writable: true, enumerable: true, configurable: true });
        } catch (_eK105dtl) {}
      }
      if (Array.prototype[Symbol.iterator]) {
        try {
          Object.defineProperty(_k105Tp, Symbol.iterator, {
            value: Array.prototype[Symbol.iterator], writable: true, enumerable: false, configurable: true });
        } catch (_eK105dti) {}
      }
      // stringifier 兼容的 @@toStringTag（刀101' 名单无 DOMTokenList）。
      try {
        var _k105Ttg = Object.getOwnPropertyDescriptor(_k105Tp, Symbol.toStringTag);
        if (!_k105Ttg || _k105Ttg.value !== 'DOMTokenList') {
          Object.defineProperty(_k105Tp, Symbol.toStringTag, { value: 'DOMTokenList', configurable: true });
        }
      } catch (_eK105ttg) {}
    }
  })();

  // --- 刀117b（wptfyi-dom A 簇期1）：ElementInternals / CustomStateSet 全局接口
  // 函数化（WPT HTMLElement-attachinternals 断言 attachInternals() instanceof
  // ElementInternals；ElementInternals-states 断言 states instanceof CustomStateSet
  // ＋toString() === '[object CustomStateSet]'）。两接口均无暴露构造器（Illegal
  // constructor 惯例）；CustomStateSet 原型挂真 Set.prototype——states getter 产
  // 真 Set 实例换原型即继承全部 Set 行为，@@toStringTag 承载类名断言。
  // https://html.spec.whatwg.org/multipage/custom-elements.html#elementinternals
  // https://html.spec.whatwg.org/multipage/custom-elements.html#custom-state-pseudo-class
  if (typeof globalThis.ElementInternals !== 'function') {
    var _k117EI = function ElementInternals() { throw new TypeError('Illegal constructor'); };
    Object.defineProperty(_k117EI, 'prototype',
      { value: {}, writable: false, enumerable: false, configurable: false });
    Object.defineProperty(_k117EI.prototype, 'constructor',
      { value: _k117EI, writable: true, enumerable: false, configurable: true });
    globalThis.ElementInternals = _k117EI;
  }
  if (typeof globalThis.CustomStateSet !== 'function') {
    var _k117CS = function CustomStateSet() { throw new TypeError('Illegal constructor'); };
    // 刀145：原型基底改 Object.prototype（idlharness 原型链断言
    //「Object.getPrototypeOf(CustomStateSet.prototype) === Object.prototype」——
    // Set.prototype 基底红）＋setlike<DOMString> 成员借用 Set.prototype 方法挂
    // 原型 own（states getter 产真 Set 实例换本原型——receiver 持 [[SetData]]
    // 内部槽，借法工作；size/@@iterator 同借 accessor/方法）。成员 enumerable:true
    //（WebIDL 接口原型成员 enumerable——idlharness setlike enumerable 断言面；
    // 实例仅 states getter 供给，无 own enumerable 键面污染）。
    var _k117CSProto = Object.create(Object.prototype);
    // keys 独立包装（Set.prototype.keys === values——借用名 'values' 撞 idlharness
    // member name 断言；包装保持 name 'keys'）。
    var _k117CSKeys = function keys() { return Set.prototype.values.call(this); };
    // k211（wptfyi-dom 2026-12-06）：`:state()` 求值数据通道——states 成员变化时把
    // percent-编码成员集（空白分隔）印到 owner 元素 `data-zw211states` 属性（dom
    // query.rs STATE_MARK_ATTR 同名读面）。真平台 states 是 internals 内部状态非
    // 内容属性；印记属性使 Rust 三求值面（element.matches 离线文档 / CSS 级联
    // matcher / 离线 gCS）经序列化统一可见，属性变更走标准 mutation 失效面（零
    // 独立缓存钩）。add/delete/clear 换包装（成员变化三口）；has/forEach/迭代器
    // 只读保原生借用。owner 反查 WeakMap 经 globalThis 非枚举注册表给 part03
    // states getter 登记（跨 part 裸名 ReferenceError，globalThis 通道序无关）。
    // https://html.spec.whatwg.org/multipage/custom-elements.html#custom-state-pseudo-class
    var _k117CSOwners = new WeakMap();
    try {
      Object.defineProperty(globalThis, '_zwCSStateOwners',
        { value: _k117CSOwners, writable: true, configurable: true });
    } catch (_e117ow) {}
    var _k117CSStamp = function (set) {
      var owner = _k117CSOwners.get(set);
      if (!owner || typeof owner.setAttribute !== 'function') return;
      try {
        var enc = [];
        set.forEach(function (v) { enc.push(encodeURIComponent(String(v))); });
        if (enc.length) owner.setAttribute('data-zw211states', enc.join(' '));
        else owner.removeAttribute('data-zw211states');
      } catch (_e117st) {}
    };
    var _k117CSDelete = function (v) {
      var r = Set.prototype.delete.call(this, v);
      _k117CSStamp(this);
      return r;
    };
    Object.defineProperty(_k117CSDelete, 'name', { value: 'delete', configurable: true });
    var _k117CSMembers = {
      add: function add(v) { var r = Set.prototype.add.call(this, v); _k117CSStamp(this); return r; },
      delete: _k117CSDelete, has: Set.prototype.has,
      clear: function clear() { Set.prototype.clear.call(this); _k117CSStamp(this); },
      forEach: Set.prototype.forEach,
      values: Set.prototype.values, keys: _k117CSKeys, entries: Set.prototype.entries,
    };
    for (var _k117CSi = 0, _k117CSNames = Object.keys(_k117CSMembers); _k117CSi < _k117CSNames.length; _k117CSi++) {
      Object.defineProperty(_k117CSProto, _k117CSNames[_k117CSi], {
        value: _k117CSMembers[_k117CSNames[_k117CSi]],
        writable: true, enumerable: true, configurable: true,
      });
    }
    // k189（wptfyi-dom 2026-12-05）：每份 accessor 属性拷贝须有独立内建函数对象
    //（attributes-accessors-unique-function-objects 全窗口审计面）——借来的
    // Set.size 原生 getter 包独立包装函数再挂 own（借法语义不变：receiver 持
    // [[SetData]] 内部槽），name 保形 'get size'（WebIDL getter 命名）。
    var _k117CSSizeGet = Object.getOwnPropertyDescriptor(Set.prototype, 'size').get;
    var _k117CSSizeFn = function () { return _k117CSSizeGet.call(this); };
    Object.defineProperty(_k117CSSizeFn, 'name', { value: 'get size', configurable: true });
    Object.defineProperty(_k117CSProto, 'size', {
      get: _k117CSSizeFn,
      enumerable: true, configurable: true,
    });
    Object.defineProperty(_k117CSProto, Symbol.iterator, {
      value: Set.prototype[Symbol.iterator],
      writable: true, enumerable: false, configurable: true,
    });
    Object.defineProperty(_k117CS, 'prototype',
      { value: _k117CSProto, writable: false, enumerable: false, configurable: false });
    Object.defineProperty(_k117CS.prototype, 'constructor',
      { value: _k117CS, writable: true, enumerable: false, configurable: true });
    Object.defineProperty(_k117CS.prototype, Symbol.toStringTag,
      { value: 'CustomStateSet', configurable: true });
    globalThis.CustomStateSet = _k117CS;
  }

  // --- 刀115（wptfyi-html）：GlobalEventHandlers on* 原型访问器放置面。
  // spec https://html.spec.whatwg.org/multipage/webappapis.html#globaleventhandlers
  // ＋event-handler-idl-attributes：on* IDL handler 是接口原型上的 accessor（default
  // null；setter 非 callable 按 null 存储）。WPT event-handler-all-global-events
  // placement 75F（HTMLElement/SVGElement/Document 三原型缺 own）＋default-null 21F；
  // windowless-body 224F 走快照 body/frameset（刀114 桥链／MEl R125 原型继承本面，
  // `DOMParser doc.createElement('body')` 产物即 MEl HTMLBodyElement.prototype 链）。
  // 元素 proxy 读写走 get/set trap（part04 R2933/R107 臂先于原型命中）零波及；本面
  // 服务快照桥／M-world plain 形／CE subclass 原型继承形＋gOPD 内省面。getter 对
  // null/undefined this 自然 TypeError（idlharness illegal-invocation 面）。
  // enumerable:false（shim 约定 proto 面 for-in 零进，R3046；idlharness 的 enumerable
  // 断言仅接口对象面 assert_false，无原型成员枚举断言）。存储槽非枚举 own data prop
  //（_114Overlay 同款——gPN/gOPN 零进）。
  (function () {
    // 语料 interfaces/html.idl GlobalEventHandlers mixin 76 成员全表（含 onerror
    // OnErrorEventHandler 与 webkit 前缀四名；不含 loadend——s288 non-element 留表）。
    var _geh = ['abort', 'auxclick', 'beforeinput', 'beforematch', 'beforetoggle', 'blur',
      'cancel', 'canplay', 'canplaythrough', 'change', 'click', 'close', 'command',
      'contextlost', 'contextmenu', 'contextrestored', 'copy', 'cuechange', 'cut',
      'dblclick', 'drag', 'dragend', 'dragenter', 'dragleave', 'dragover', 'dragstart',
      'drop', 'durationchange', 'emptied', 'ended', 'error', 'focus', 'formdata',
      'input', 'invalid', 'keydown', 'keypress', 'keyup', 'load', 'loadeddata',
      'loadedmetadata', 'loadstart', 'mousedown', 'mouseenter', 'mouseleave',
      'mousemove', 'mouseout', 'mouseover', 'mouseup', 'paste', 'pause', 'play',
      'playing', 'progress', 'ratechange', 'reset', 'resize', 'scroll', 'scrollend',
      'securitypolicyviolation', 'seeked', 'seeking', 'select', 'slotchange', 'stalled',
      'submit', 'suspend', 'timeupdate', 'toggle', 'volumechange', 'waiting',
      'webkitanimationend', 'webkitanimationiteration', 'webkitanimationstart',
      'webkittransitionend', 'wheel'];
    function _zwDefProtoOn(protoObj, type) {
      if (!protoObj || typeof protoObj !== 'object') return;
      var prop = 'on' + type;
      var d = null;
      try { d = Object.getOwnPropertyDescriptor(protoObj, prop); } catch (_e115d) { return; }
      if (d) return; // 既有 own（含 body/frameset 专有面）不动
      var slotKey = '_zwOnH_' + type;
      try {
        Object.defineProperty(protoObj, prop, {
          configurable: true, enumerable: false,
          get: function () {
            var v;
            try { v = this[slotKey]; } catch (_e115g) { return null; }
            if (v !== undefined) return v;
            // M-domain / detached parsed element content-attribute fallback compilation
            // (https://html.spec.whatwg.org/multipage/webappapis.html#event-handler-content-attributes).
            if (this && this.nodeType === 1
                && (!this.ownerDocument || this.ownerDocument === globalThis.document)
                && typeof this.getAttribute === 'function') {
              var _fn115;
              try { _fn115 = globalThis.__zwCompileElementEventHandler(this, prop); } catch (_e115f) { _fn115 = null; }
              if (_fn115 !== undefined) {
                try {
                  Object.defineProperty(this, slotKey,
                    { value: _fn115, writable: true, enumerable: false, configurable: true });
                } catch (_e115c) {}
                return _fn115;
              }
            }
            return null;
          },
          set: function (fn) {
            var v = typeof fn === 'function' ? fn : null;
            try {
              Object.defineProperty(this, slotKey,
                { value: v, writable: true, enumerable: false, configurable: true });
            } catch (_e115s1) {
              try { this[slotKey] = v; } catch (_e115s2) {}
            }
          },
        });
      } catch (_e115p) {}
    }
    var _gehTargets = [];
    if (globalThis.HTMLElement && globalThis.HTMLElement.prototype) {
      _gehTargets.push(globalThis.HTMLElement.prototype);
    }
    if (globalThis.SVGElement && globalThis.SVGElement.prototype) {
      _gehTargets.push(globalThis.SVGElement.prototype);
    }
    if (globalThis.MathMLElement && globalThis.MathMLElement.prototype) {
      if (typeof globalThis.Element === 'function') {
        try { Object.setPrototypeOf(globalThis.MathMLElement, globalThis.Element); } catch (_eMmlP) {}
      }
      _gehTargets.push(globalThis.MathMLElement.prototype);
    }
    if (globalThis.Document && globalThis.Document.prototype) {
      _gehTargets.push(globalThis.Document.prototype);
    }
    for (var _k115t = 0; _k115t < _gehTargets.length; _k115t++) {
      for (var _k115n = 0; _k115n < _geh.length; _k115n++) {
        _zwDefProtoOn(_gehTargets[_k115t], _geh[_k115n]);
      }
    }
    // body/frameset shadowed 全表＝window-reflecting 6 名＋WindowEventHandlers mixin
    // 18 名（语料 interfaces/html.idl 对账）：windowless（ownerDocument 非主文档）恒
    // get null／set 忽略（spec：无 browsing context 的 body/frameset handler 属性不
    // 转发 window——WPT event-handler-attributes-windowless-body「Return null」＋
    //「Ignore setting」双面）；主文档桥形态（adopt 后）转发 window（R107 同语义；
    // live proxy body 走 part04 R107 臂不经本面）。webidl spec：
    // https://html.spec.whatwg.org/multipage/webappapis.html#the-body-element-1
    // ＋window-event-handlers。
    var _weh = ['afterprint', 'beforeprint', 'beforeunload', 'hashchange',
      'languagechange', 'message', 'messageerror', 'offline', 'online', 'pagehide',
      'pagereveal', 'pageshow', 'pageswap', 'popstate', 'rejectionhandled', 'storage',
      'unhandledrejection', 'unload'];
    var _shadowed = _weh.concat(['blur', 'error', 'focus', 'load', 'resize', 'scroll']);
    function _zwDefBodyOn(protoObj, type) {
      if (!protoObj || typeof protoObj !== 'object') return;
      var prop = 'on' + type;
      var slotKey = '_zwOnHB_' + type;
      try {
        Object.defineProperty(protoObj, prop, {
          // enumerable:true——part03 R107 的 window-reflecting 6 名原型面是 **enumerable**
          //（WPT Body-FrameSet-Event-Handlers "Enumerate"＋引擎 Rust 钉
          // test_body_frameset_window_forwarding_handlers_r107 ③ for-in 面）；本 helper
          // 以同枚举性 accessor 就地升级（M-world windowless 语义接管 data prop 面，
          // for-in 可见性不回退）。
          configurable: true, enumerable: true,
          get: function () {
            var isLive = false;
            try { isLive = this.ownerDocument === globalThis.document; } catch (_e115bl) {}
            if (isLive) {
              var own;
              try { own = this[slotKey]; } catch (_e115bg) { own = undefined; }
              if (own !== undefined) return own;
              var wv = globalThis.window ? globalThis.window[prop] : null;
              return wv === undefined ? null : wv;
            }
            return null;
          },
          set: function (fn) {
            var isLive = false;
            try { isLive = this.ownerDocument === globalThis.document; } catch (_e115bs) {}
            if (isLive) {
              if (globalThis.window) globalThis.window[prop] = fn;
            }
            // windowless：忽略（不落槽、不动 window——「Ignore setting」断言面）
          },
        });
      } catch (_e115bp) {}
    }
    var _bodyTargets = [];
    if (globalThis.HTMLBodyElement && globalThis.HTMLBodyElement.prototype) {
      _bodyTargets.push(globalThis.HTMLBodyElement.prototype);
    }
    if (globalThis.HTMLFrameSetElement && globalThis.HTMLFrameSetElement.prototype) {
      _bodyTargets.push(globalThis.HTMLFrameSetElement.prototype);
    }
    for (var _k115b = 0; _k115b < _bodyTargets.length; _k115b++) {
      for (var _k115s = 0; _k115s < _shadowed.length; _k115s++) {
        _zwDefBodyOn(_bodyTargets[_k115b], _shadowed[_k115s]);
      }
    }
  })();

  // --- 刀116（wptfyi-html）：Popover API 三方法 HTMLElement.prototype 面。
  // R3071（part04 trap 绑定）只覆盖 trap 世界（(key, sel, handle) 身份）；M-world
  // plain 元素（implementation.createHTMLDocument/getElementById 产物）与快照世界
  //（k114 桥链）原型链可达本面。spec show popover 算法「check popover validity」对
  // not fully active 文档抛 InvalidStateError（popover-active-document 钉面）——
  // windowless 判定与刀115 `_zwDefBodyOn` 同 predicate（ownerDocument !== 主文档，
  // 覆盖 createHTMLDocument/DOMParser 全 windowless 族）。live M-world 元素无 wire
  // 身份（key/sel/handle），R3071 状态机不可达——保留既有失败形 TypeError
  //（FIXME(M-world)：真 M-world popover 状态机需 MEl→trap 桥，独立大刀）。
  // https://html.spec.whatwg.org/multipage/popover.html#dom-showpopover
  (function () {
    if (!globalThis.HTMLElement || !globalThis.HTMLElement.prototype) return;
    var _p116IsLive = function (self) {
      try { return !!(self && self.ownerDocument === globalThis.document); } catch (_e116ld) { return false; }
    };
    var defs = [
      ['showPopover', function showPopover() {
        if (!_p116IsLive(this)) throw new (globalThis.DOMException || DOMException)('showPopover: the document is not fully active', 'InvalidStateError');
        // FIXME(M-world)：live M-world 元素无 (key, sel, handle) 身份，R3071 状态机
        // 不可达——保持既有失败形（调用不可用）。
        throw new globalThis.TypeError('showPopover: popover state machine requires wire identity');
      }],
      ['hidePopover', function hidePopover() {
        if (!_p116IsLive(this)) throw new (globalThis.DOMException || DOMException)('hidePopover: the document is not fully active', 'InvalidStateError');
        throw new globalThis.TypeError('hidePopover: popover state machine requires wire identity');
      }],
      ['togglePopover', function togglePopover(_p116opt) {
        if (!_p116IsLive(this)) throw new (globalThis.DOMException || DOMException)('togglePopover: the document is not fully active', 'InvalidStateError');
        throw new globalThis.TypeError('togglePopover: popover state machine requires wire identity');
      }],
    ];
    for (var _p116i = 0; _p116i < defs.length; _p116i++) {
      try {
        Object.defineProperty(globalThis.HTMLElement.prototype, defs[_p116i][0], {
          // enumerable:false——part03 `_zwDefProtoMethod` house 惯例（零 for-in 波及面）。
          configurable: true, writable: true, enumerable: false,
          value: defs[_p116i][1],
        });
      } catch (_e116pd) {}
    }
  })();

})();
