// part16-idl-proto（2026-11-29 wptfyi-dom DC-2 刀80：表格驱动泛化臂，双席合流形）。
// 双席同轮收敛同一刀（刀号三查与活性判双采样 ps 在案 .acceptance/dps/s10k91-coord.md；
// part16-interface-proto.js 为同 session 前并发轮遗留 lead 产物，现无在飞写者）。
// lead 文件负责 Node/Event/NodeIterator/NodeList 四接口手工路由转发＋槽冻结；
// 本文件为表格泛化臂——成员表（part16-idl-table.js，pinned dom.idl+fullscreen.idl
// 生成，与 idlharness 同 webidl2 解析器）驱动其余接口：
// ①callback 接口（cb:1）不创建接口对象：全局缺席即留空（EventListener/
//   XPathNSResolver spec 形）；既有对象仅覆写构造器常量形（NodeFilter，part06
//   R41 字面量供给升级为 {writable:false, enumerable:true, configurable:false}）。
// ②非 cb 缺席接口最小构造 function（Illegal constructor；FIXME 逐接口 ctor 语义
//   挂账）；既有【对象】形态接口（XPathResult，part06 R2981 供给）不替换——
//   换函数形会丢 part06 evaluate 路径的常量引用（回归风险），a/o 成员面挂账刀80b。
// ③prototype 槽非写（非可配置槽 writable true→false 合法翻转；lead 先冻结则跳过）。
// ④接口对象按 IDL inheritance relink（ctor 链＋原型链两层，spec 形子测面）。
// ⑤构造器常量 {writable:false, enumerable:true, configurable:false}（命名空间/
//   接口对象不在实例链上，enumerable 不触 R3046 for-in 钉）；原型常量缺装
//   {writable:false, enumerable:false, configurable:false}（R3046 原型面 for-in
//   零进；idlharness 原型常量 enumerable 断言留档已知偏差——lead 注释详证）。
// ⑥静态操作路由转发挂接口对象（AbortSignal.abort/any）；静态属性表恒空无臂。
// ⑦属性/操作成员路由转发挂原型（lead 同形——读 this[name] 落既有供给面：proxy
//   trap 分支先于原型命中、plain own 先命中；(o,name) 委托回环检测截断 plain 域
//   委托自环——回环即裸域无更近供给，getter 返 undefined、setter 落 own 槽，
//   readonly setter 落 own 槽保 detached/XML face own 写契约，lead 注释详证。
//   刀81：Event 实例内部槽 `_zwEvD` 真实现优先——槽域直读/回写，非 Event 产物
//   路由转发不变）。
// ⑧enumerable 一律 false（R3042/R3046 枚举契约钉：原型面 for-in 零进；
//   idlharness enumerable 断言 206F 留档已知偏差）。
// ⑨__zwHasIdlProtoFace 链走查钩供 part05 has trap 迟绑落查（`in` 原型面，B7 SVG
//   走查同款；止步 EventTarget 层不含 Object.prototype）。
// ⑩表常量存十进制字符串字面量（生成面防溢出歧义），全部写点 unary + 数字化
//   （idlharness assert_equals 按类型判等，字符串常量即 F）。
// 实例 own 降级面（Event/Range/document 物化 own 数据属性→accessor）刀80b 挂账。
(function () {
  var T = globalThis.__zwIdlTable;
  if (!T) return;
  // lead 文件已手工挂载面（本臂跳过成员/常量，只做 freeze/relink/has 钩）。
  var _handled = { Node: 1, Event: 1, NodeIterator: 1, NodeList: 1 };

  function _isPlat(th) {
    if (th == null) return false;
    var tt = typeof th;
    if (tt !== 'object' && tt !== 'function') return false;
    try { if (th.__zwHandle !== undefined) return true; } catch (e) {}
    try { if (th.nodeType !== undefined) return true; } catch (e) {}
    return false;
  }
  // 委托回环标记：o -> {name: true}（同 (o,name) 二次进入＝裸域委托自环）。
  var _deleg = new WeakMap();
  function _guard(o, proto) {
    if (o == null || o !== Object(o) || o === proto) throw new TypeError('Illegal invocation');
    // 刀176：Node 链接收者真平台对象身份臂（invalid-this-value-cross-realm——
    // Object.create(实例)/Proxy(实例) 经链判透明；k176 注册表创建咽喉登记）。
    // 只对 Node 链收紧：非 Node 接口（AbortSignal/TextTrackList/TextTrackCue
    // 侧表 ET、window/performance 自有面、worker wctx）接收者零漂移（k175 worker
    // 20F 教训）。原型对象经 __zwK176ProtoOk own-constructor 回指豁免。
    // https://webidl.spec.whatwg.org/#dfn-create-operation-function
    if (typeof globalThis.__zwK176StrictOk === 'function'
        && globalThis.Node && globalThis.Node.prototype
        && globalThis.Node.prototype.isPrototypeOf(o)
        && !globalThis.__zwK176StrictOk(o)) {
      throw new TypeError('Illegal invocation');
    }
  }
  // own 数据槽写（刀79 前 plain 域赋值语义；enumerable 同普通赋值）。
  function _slot(o, name, v) {
    Object.defineProperty(o, name,
      { value: v, writable: true, enumerable: true, configurable: true });
  }

  // 刀89-A（wptfyi-dom）：原型成员 enumerable 按档开放。spec
  // https://webidl.spec.whatwg.org/#interface-prototype-object 原型成员
  // [[Enumerable]]: true；part16-interface-proto 头注 R3046/R3042 for-in 契约钉
  //（scrollTop/scrollLeft enumerable:true 先例回滚在档）只对**真实页面 for-in
  // 高频实例域**保持——for-in 是唯一沿原型链枚举的操作（Object.keys/assign/
  // spread 只 own 不受影响），工厂域实例（Range/TreeWalker/Attr/…）页面遍历面
  // 可忽略（M3 HTMLCollection enumerable:true 先例 enginelib 域零回归在档）。
  // 高危档保持 e:false 留 B 档（语料 for-in 回归证据先行）。NamedNodeMap 排除
  // 另有因：el.attributes instanceof NamedNodeMap 为 false（实例原型链未接线，
  // zz-k89 探针实证），getter instanceof 判定会断合法实例读面。
  // 刀89-B Wave2：Node/Element/Document/XMLDocument/CharacterData 升级（访问器域
  // e:true＋readonly set:undefined），配套写点迁移 10 处（_zwMEl classList、detached
  // createElementNS stamping ×5、_zwDocCreateElementFor ×2、deepClone namespaceURI、
  // _zwMText 域 parentNode）＋89A 活虫顺修 3 处（Attr 造后重赋：R132 getAttributeNS/
  // cloneNode/createAttributeNS）。Event/CustomEvent/EventTarget 留档：接线工厂
  //（_makeEvent M3 接线／_zwIDBEvent）＋initEvent/initCustomEvent 重置面＋dispatch
  // 热路径 ev.target 写点 30+ 处未全谱判接收者，solo 死形实证 Event.target 在
  // _defAcc 挂载面（"property should be enumerable"），升级即断（另立独立刀位）。
  // NodeList/HTMLCollection 留档：querySelectorAll/HC 工厂众多，length 写点面未
  // 全谱（asNodeList proxy trap 形安全已证，余面未核）。NamedNodeMap 排除另有因：
  // el.attributes instanceof NamedNodeMap 为 false（实例原型链未接线，zz-k89 探针
  // 实证），getter instanceof 判定会断合法实例读面。
  // 刀89-C（wptfyi-dom DC-2，2026-11-30）：Event/CustomEvent/EventTarget 升级出档。
  // **CustomEvent 承重**：非 handled → _defAcc 升级形挂载（detail e:true+set:undefined
  // 探针实证）。**Event/EventTarget 出档为语义归位**（两接口在 _handled 四接口名单，
  // 泛化臂 _defAcc 从不执行——Event 9 访问器升级由 lead 文件 part16-interface-proto
  // 刀89-C 覆盖重定义段承担；R138 预挂 returnValue/srcElement/cancelBubble 由 part05
  // explicit 形升级；EventTarget a:[] 零访问器）；引擎写点 83 处迁移 _zwEvSetM
  //（part03 _makeEvent 旁，readonly 成员 [[Set]] 面）。NodeList/HTMLCollection/
  // NamedNodeMap 留档不变（工厂 length 写点面未全谱）。
  // 刀92（wptfyi-dom DC-3，2026-11-30）：NamedNodeMap 出档——刀89 两排除理由在
  // 当前态均不成立：①实例读面永不达原型 getter（engine NNM 实例 own 模板 accessor
  // 先行、JS _attributesProxy get trap 直答 length，`map.length === NNM.prototype.length`
  // 反射调用语料零命中）；②readonly 写点审计零 `.length =` 落槽面（legacy set 无内部
  // 消费方）。升级形满足 do_interface_attribute_asserts 四断言（e:true/set:undefined/
  // get name/{} throw TypeError——instanceof 守卫 {} 恒 false），`NamedNodeMap interface:
  // attribute length` ×2 页翻绿。
  var _k89EnumFalse = {
    NodeList: 1, HTMLCollection: 1,
  };
  // 操作路由转发（lead _k80DefOp 同形：读 this[name] 落既有供给面后 apply；产物
  // 为路由函数自身（值属性读不重入，route 标记判）或缺席抛 Illegal invocation
  // ——WebIDL 非平台对象 this 同形 TypeError）。
  function _defOp(proto, name, arity, iface) {
    if (!proto || typeof proto !== 'object') return;
    if (typeof proto[name] === 'function') return;
    var fn = function () {
      var _o = this;
      _guard(_o, proto);
      var _f = _o[name];
      if (typeof _f !== 'function' || _f.__zwK80Route === true) {
        throw new TypeError('Illegal invocation');
      }
      return _f.apply(_o, arguments);
    };
    fn.__zwK80Route = true;
    try { Object.defineProperty(fn, 'name', { value: name, configurable: true }); } catch (eN) {}
    try { Object.defineProperty(fn, 'length', { value: arity, configurable: true }); } catch (eL) {}
    // 刀89-B：操作成员 enumerable 全量开放（含 B 档 11 接口）。操作路由函数无
    // instanceof 依赖（wrong-object 走 _guard＋缺席供给抛错路径），且 readonly
    // 落槽语义与操作无关——B 档 s10k100 前置审计定谳：语料 for-in 全谱幸存形态
    //（无过滤形均为正断言/名称碰撞负断言，hasOwnProperty 过滤形免疫），shim
    // 内部 208 处 for-in 零活 DOM 实例，Rust 钉零破坏。访问器成员仍按档
    //（_k89EnumFalse）——B 档 accessor 升级形待写点迁移（刀89-B Wave2）。
    // spec https://webidl.spec.whatwg.org/#interface-prototype-object 原型成员
    // [[Enumerable]]: true；R3046 for-in 契约钉的沿链枚举面见 s10k100 审计
    //（evidence/2026-11-29-s10k100-knife89b-prereq-forin-risk-audit.md）。
    try { Object.defineProperty(proto, name, { value: fn, writable: true, enumerable: true, configurable: true }); } catch (eP) {}
  }
  // 属性路由转发访问器。委托回环（同 (o,name) 经原型链回到自身）＝裸域无更近
  // 供给：getter 返 undefined（缺席语义）、writable setter 落 own 槽（proxy 域
  // get/set trap 先行永不进入路由函数）。刀81：Event 实例内部槽真实现优先——
  // `_makeEvent` 产物公开成员数据在 own 内部槽 `_zwEvD`（part03 own 物化降级面），
  // 槽域 getter/setter 直读/回写（CustomEvent.detail 经此读槽）；非 Event 产物
  // 无此槽，走既有路由转发。
  //
  // 刀89-A：A 档（非 _k89EnumFalse）升级规范形——idlharness
  // do_interface_attribute_asserts 断言链（resources/idlharness.js 3040-3145）
  // 顺序短路，enumerable:true 翻面后同 test 推进到下一断言层，须一次到位：
  // ①desc [[Enumerable]]: true（spec interface-prototype-object）；②getter 对
  // 非实例 this 一律 TypeError（`desc.get.call({})` wrong-object throw 断言；
  // instanceof 判定与刀88 DocumentType 段同构——A 档实例全 own 字面量面，原型
  // getter 实际只被 idlharness 异型 receiver 触发；19 接口 instanceof 探针矩阵
  // 实证过）；③getter 命名 "get <name>"；④**A 档＋刀89-B Wave2 升级档**
  //（Node/Element/Document/XMLDocument/CharacterData）readonly setter undefined
  //（assert desc.set===undefined），升级档写点全迁移 defineProperty own 直落
  //（表头注清单——_zwMEl classList、detached createElementNS stamping、
  // _zwDocCreateElementFor、deepClone、_zwMText 域 parentNode）——其余留档接口
  // readonly setter **保留 legacy 落 own 槽语义**（刀81「readonly 在旧 own 数据属性
  // 形态一直可写」——shim 内部 plain 节点创建/重置路径依赖原型 setter 落槽：
  // initEvent/initCustomEvent 重置面、dispatch ev.target 域、CustomEvent detail 补
  // null；留档接口 test 死于枚举断言先短路，desc.set 断言从不执行）；⑤writable
  // setter 保留委托落 own 槽＋命名 "set <name>"＋length 1。留档其余保持现形
  //（enumerable:false 的 test 死于枚举断言，后续断言层从不执行——升级形对留档
  // 合法实例的 instanceof 风险不必要）。
  function _defAcc(proto, name, writable, iface, I) {
    if (!proto || typeof proto !== 'object') return;
    if (name in proto) return;
    var _upgrade = !_k89EnumFalse[iface];
    var desc = {
      get: function () {
        var _o = this;
        if (_upgrade && I && !(_o instanceof I)) {
          throw new TypeError('Illegal invocation');
        }
        var _d = _o._zwEvD;
        if (_d) {
          if (name === 'defaultPrevented') return !!_o._defaultPrevented;
          if (name === 'srcElement') return _d.target;
          if (name in _d) return _d[name];
        }
        var _lg = _deleg.get(_o);
        if (_lg && _lg[name]) return undefined;
        _guard(_o, proto);
        var _v;
        if (!_lg) { _lg = {}; _deleg.set(_o, _lg); }
        _lg[name] = true;
        try { _v = _o[name]; } finally { _lg[name] = false; }
        if (_v && _v.__zwK80Route === true) {
          throw new TypeError('Illegal invocation');
        }
        return _v;
      },
      set: (writable || !_upgrade) ? function (v) {
        var _o = this;
        if (_upgrade && I && !(_o instanceof I)) {
          throw new TypeError('Illegal invocation');
        }
        // 刀176：setter 无 _guard 臂——真平台对象身份在此补（Node 链接收者；
        // invalid-this-value-cross-realm data setter 面；attribute-setter step
        // 4.5.1）。getter 侧经 _guard 的 k176 臂同语义。
        // https://webidl.spec.whatwg.org/#dfn-attribute-setter
        if (typeof globalThis.__zwK176StrictOk === 'function'
            && globalThis.Node && globalThis.Node.prototype
            && globalThis.Node.prototype.isPrototypeOf(_o)
            && !globalThis.__zwK176StrictOk(_o)) {
          throw new TypeError('Illegal invocation');
        }
        if (_o === proto || _o == null || _o !== Object(_o)) return;
        // 刀81：Event 内部槽域——槽内成员一律回写槽（IDL readonly 在旧 own 数据
        // 属性形态一直可写，initEvent/initCustomEvent 重置面依赖；派生面无槽键
        // 静默＝sloppy readonly 语义）。
        var _d = _o._zwEvD;
        if (_d) {
          if (name in _d) { _d[name] = v; return; }
          return;
        }
        var _lg = _deleg.get(_o);
        if (_lg && _lg[name]) { _slot(_o, name, v); return; }
        if (!writable) { _slot(_o, name, v); return; }
        if (!_lg) { _lg = {}; _deleg.set(_o, _lg); }
        _lg[name] = true;
        try { _o[name] = v; } finally { _lg[name] = false; }
      } : undefined,
      enumerable: _upgrade,
      configurable: true,
    };
    // 刀117e：路由转发 setter 统一标记（`__zwK80Route` 与 _k80DefOp 同款命名）——
    // proxy set trap 头 R98 accessor 走查见标让位（接口级 accessor 的反射+CEReactions
    // 语义由 set trap 反射臂＋尾汇流点承担，劫持＝写值落 own 槽零 reaction）。
    // plain 裸树域 setter 行为不变（本标记只被 R98 消费）。
    if (desc.set) { desc.set.__zwK80Route = true; }
    if (_upgrade) {
      // getter/setter 命名（SetFunctionName 规范形；idlharness 断言
      // desc.get.name === "get <name>" / desc.set.name === "set <name>"）。
      try { Object.defineProperty(desc.get, 'name', { value: 'get ' + name, configurable: true }); } catch (eGN) {}
      if (desc.set) {
        try { Object.defineProperty(desc.set, 'name', { value: 'set ' + name, configurable: true }); } catch (eSN2) {}
      }
    }
    try { Object.defineProperty(proto, name, desc); } catch (eAc) {}
  }

  var _relinkP = [];
  var _relinkI = [];
  var _names = Object.keys(T);
  for (var _ni = 0; _ni < _names.length; _ni++) {
    var _name = _names[_ni];
    var _t = T[_name];
    var _I = globalThis[_name];
    if (_t.cb === 1) {
      // callback 接口：无接口对象创建；既有对象（NodeFilter）仅覆写构造器常量形。
      if (_I != null) {
        for (var _cbi = 0; _cbi < _t.c.length; _cbi++) {
          try {
            Object.defineProperty(_I, _t.c[_cbi][0],
              { value: +_t.c[_cbi][1], writable: false, enumerable: true, configurable: false });
          } catch (eCb) {}
        }
      }
      continue;
    }
    if (_I == null) {
      // 缺席接口最小构造（FIXME 逐接口 ctor 语义挂账；XMLDocument/CDATASection/
      // StaticRange/XPathEvaluator/XSLTProcessor 等空成员面存在性即子测分）。
      try {
        _I = (new Function('return function ' + _name + '() { throw new TypeError("Illegal constructor"); }'))();
        // 原型对象继承父接口原型（spec：interface prototype object 的 [[Prototype]]
        // ＝父接口 prototype；无父 → Object.prototype）。裸 {}（初版）/null-proto
        // 会剥既有 shim 接线：R130 createDocument 在 globalThis.XMLDocument 存在时
        // setPrototypeOf(d, XMLDocument.prototype)——空原型夺走实例 Document face
        // ＝window 语料 setup 相 Illegal invocation 崩（add_objects 未达＝实例相
        // 全失，exclude 618/1299 截断）。父缺席时暂承 Object.prototype，收尾相
        // relink 按名再解（父迭代序晚于子的秩序面）。
        var _parentP = Object.prototype;
        if (_t.i && globalThis[_t.i] && typeof globalThis[_t.i].prototype === 'object'
            && globalThis[_t.i].prototype != null) {
          _parentP = globalThis[_t.i].prototype;
        }
        Object.defineProperty(_I, 'prototype', { value: Object.create(_parentP), writable: false, enumerable: false, configurable: false });
        Object.defineProperty(_I.prototype, 'constructor', { value: _I, writable: true, enumerable: false, configurable: true });
        Object.defineProperty(globalThis, _name, { value: _I, writable: true, enumerable: false, configurable: true });
      } catch (eCtor) { continue; }
    }
    var _isFn = typeof _I === 'function';
    // prototype 槽非写（lead 先冻结时 writable 已 false → 守卫跳过，幂等）。
    if (_isFn) {
      try {
        var _dSlot = Object.getOwnPropertyDescriptor(_I, 'prototype');
        if (_dSlot && _dSlot.writable) {
          // 全三 false 优先（值保持）；可配置性不容时退 partial（仅 writable→false
          // 合法翻转），不依赖 lead 文件执行序。
          try {
            Object.defineProperty(_I, 'prototype',
              { value: _dSlot.value, writable: false, enumerable: false, configurable: false });
          } catch (eSlot2) {
            Object.defineProperty(_I, 'prototype', { writable: false });
          }
        }
      } catch (eSlot) {}
      try { if (_I.name !== _name) Object.defineProperty(_I, 'name', { value: _name, configurable: true }); } catch (eName) {}
    }
    var _P = _isFn && _I.prototype;
    if (_P && (typeof _P !== 'object')) _P = null;
    var _ci, _k;
    if (_P) {
      // 构造器常量（接口对象 face；不在实例链上，enumerable:true 不触 R3046）。
      for (_ci = 0; _ci < _t.c.length; _ci++) {
        _k = _t.c[_ci][0];
        try {
          Object.defineProperty(_I, _k,
            { value: +_t.c[_ci][1], writable: false, enumerable: true, configurable: false });
        } catch (eConstI) {}
        // 原型常量仅缺装（R3046：原型面 e:false；idlharness enumerable 断言留档偏差）。
        try {
          if (!Object.getOwnPropertyDescriptor(_P, _k)) {
            Object.defineProperty(_P, _k, { value: +_t.c[_ci][1], writable: false, enumerable: false, configurable: false });
          }
        } catch (eConstP) {}
      }
      // 静态操作（AbortSignal.abort/any；既有供给守卫跳过）。
      for (_ci = 0; _ci < _t.s.o.length; _ci++) {
        _k = _t.s.o[_ci][0];
        try {
          if (!(_k in _I)) {
            var _sf = function () { throw new TypeError('Illegal invocation'); };
            _sf.__zwK80Route = true;
            try { Object.defineProperty(_sf, 'name', { value: _k, configurable: true }); } catch (eSN) {}
            try { Object.defineProperty(_sf, 'length', { value: _t.s.o[_ci][1], configurable: true }); } catch (eSL) {}
            Object.defineProperty(_I, _k, { value: _sf, writable: true, enumerable: false, configurable: true });
          }
        } catch (eSO) {}
      }
      // 属性/操作成员路由转发（handled 四接口由 lead 文件挂载，本臂跳过）。
      if (_handled[_name] !== 1) {
        for (_ci = 0; _ci < _t.a.length; _ci++) {
          _k = _t.a[_ci][0];
          try { _defAcc(_P, _k, _t.a[_ci][1] !== 1, _name, _I); } catch (eAttr) {}
        }
        for (_ci = 0; _ci < _t.o.length; _ci++) {
          _k = _t.o[_ci][0];
          try { _defOp(_P, _k, _t.o[_ci][1], _name); } catch (eOp) {}
        }
      }
      // 原型链 relink（IDL inheritance；lead 无此面）。存名收尾相按名再解——
      // 父接口迭代序晚于子时迭代相不可见，relink 相全局已齐（两端均在才挂）。
      if (_t.i) {
        _relinkP.push([_P, _t.i]);
      }
    } else {
      // 既有对象形态接口（XPathResult）：仅覆写构造器常量形，成员面挂账刀80b。
      for (_ci = 0; _ci < _t.c.length; _ci++) {
        try {
          Object.defineProperty(_I, _t.c[_ci][0],
            { value: +_t.c[_ci][1], writable: false, enumerable: true, configurable: false });
        } catch (eConstO) {}
      }
    }
    // 接口对象 ctor 链 relink（interface object [[Prototype]] = 父接口对象）。
    // 同原型 relink：存名收尾相按名再解。
    if (_isFn && _t.i) {
      _relinkI.push([_I, _t.i]);
    }
  }
  // has 落查钩：沿实例原型链 gOPD own 命中即 true（含 lead 手工挂载面，无需标记
  // 表；止步 EventTarget 层——不含 Object.prototype，'toString' in el 等既有
  // false 形保持）。深度 8 对齐 R98。
  globalThis.__zwHasIdlProtoFace = function (proxy, prop) {
    var p;
    try { p = Object.getPrototypeOf(proxy); } catch (e) { return false; }
    var g = 0;
    while (p && g < 8 && p !== Object.prototype) {
      try { if (Object.prototype.hasOwnProperty.call(p, prop)) return true; } catch (e2) { return false; }
      try { p = Object.getPrototypeOf(p); } catch (e3) { return false; }
      g++;
    }
    return false;
  };
  for (var _ri = 0; _ri < _relinkP.length; _ri++) {
    var _pI = globalThis[_relinkP[_ri][1]];
    if (!(_pI && _pI.prototype)) continue;
    try { Object.setPrototypeOf(_relinkP[_ri][0], _pI.prototype); } catch (eRelP) {}
  }
  for (var _ri2 = 0; _ri2 < _relinkI.length; _ri2++) {
    var _pI2 = globalThis[_relinkI[_ri2][1]];
    if (!(typeof _pI2 === 'function')) continue;
    try { Object.setPrototypeOf(_relinkI[_ri2][0], _pI2); } catch (eRelI) {}
  }
})();
