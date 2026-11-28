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
//   trap 分支先于原型命中、plain own 先命中；in-flight WeakSet 截断 plain 域重入）。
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
  var _k80InFlight = new WeakSet();
  function _guard(o, proto) {
    if (o == null || o !== Object(o) || o === proto) throw new TypeError('Illegal invocation');
    if (_k80InFlight.has(o)) throw new TypeError('Illegal invocation');
    _k80InFlight.add(o);
  }
  function _release(o) { _k80InFlight.delete(o); }

  // 操作路由转发（lead _k80DefOp 同形：读 this[name] 落既有供给面后 apply；重入/
  // 缺席抛 Illegal invocation——WebIDL 非平台对象 this 同形 TypeError）。
  function _defOp(proto, name, arity, iface) {
    if (!proto || typeof proto !== 'object') return;
    if (typeof proto[name] === 'function') return;
    var fn = function () {
      var _o = this;
      _guard(_o, proto);
      var _f;
      try { _f = _o[name]; } finally { _release(_o); }
      if (typeof _f !== 'function' || _f.__zwK80Route === true) {
        throw new TypeError('Illegal invocation');
      }
      return _f.apply(_o, arguments);
    };
    fn.__zwK80Route = true;
    try { Object.defineProperty(fn, 'name', { value: name, configurable: true }); } catch (eN) {}
    try { Object.defineProperty(fn, 'length', { value: arity, configurable: true }); } catch (eL) {}
    try { Object.defineProperty(proto, name, { value: fn, writable: true, enumerable: false, configurable: true }); } catch (eP) {}
  }
  // 属性路由转发访问器（只读无 setter；非只读 setter 落 this[name] 写＝proxy set
  // trap 先行、plain 域 own 写；e:false 防原型面进 for-in）。
  function _defAcc(proto, name, writable, iface) {
    if (!proto || typeof proto !== 'object') return;
    if (name in proto) return;
    var desc = {
      get: function () {
        var _o = this;
        _guard(_o, proto);
        var _v;
        try { _v = _o[name]; } finally { _release(_o); }
        if (_v === undefined || (_v && _v.__zwK80Route === true)) {
          throw new TypeError('Illegal invocation');
        }
        return _v;
      },
      set: undefined,
      enumerable: false,
      configurable: true,
    };
    if (writable) {
      desc.set = function (v) {
        var _o = this;
        _guard(_o, proto);
        try { _o[name] = v; } finally { _release(_o); }
      };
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
        Object.defineProperty(_I, 'prototype', { value: { __proto__: null }, writable: false, enumerable: false, configurable: false });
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
          try { _defAcc(_P, _k, _t.a[_ci][1] !== 1, _name); } catch (eAttr) {}
        }
        for (_ci = 0; _ci < _t.o.length; _ci++) {
          _k = _t.o[_ci][0];
          try { _defOp(_P, _k, _t.o[_ci][1], _name); } catch (eOp) {}
        }
      }
      // 原型链 relink（IDL inheritance；lead 无此面）。两端均在才挂。
      if (_t.i && globalThis[_t.i] && globalThis[_t.i].prototype) {
        _relinkP.push([_P, globalThis[_t.i].prototype]);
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
    if (_isFn && _t.i && typeof globalThis[_t.i] === 'function') {
      _relinkI.push([_I, globalThis[_t.i]]);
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
    try { Object.setPrototypeOf(_relinkP[_ri][0], _relinkP[_ri][1]); } catch (eRelP) {}
  }
  for (var _ri2 = 0; _ri2 < _relinkI.length; _ri2++) {
    try { Object.setPrototypeOf(_relinkI[_ri2][0], _relinkI[_ri2][1]); } catch (eRelI) {}
  }
})();
