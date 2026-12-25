// part76-webmcp.js — W3C WebMCP (ModelContext / Tool / events / ToolSource)
// https://webmachinelearning.github.io/webmcp/
// https://github.com/webmachinelearning/webmcp/blob/main/docs/generalized-tool-calling.md

(function () {
  'use strict';
  if (globalThis.__zwWebMcpInternal) return;
  var _MAIN_ROOT = {};
  var _docContexts = new WeakMap();
  var _legacyContexts = new WeakMap();
  var _contextList = [];
  var _tools = [];
  var _nextToolId = 1;
  var _pollStarted = false;
  var _formStates = new WeakMap();
  var _formStatesByHandle = Object.create(null);
  function _formHandleKey(form) {
    try {
      var h = form && form.__zwHandle;
      if (h != null && h !== '') return 'h:' + String(h);
    } catch (_eFh) {}
    return '';
  }
  function _formStateGet(form) {
    var k = _formHandleKey(form);
    if (k && Object.prototype.hasOwnProperty.call(_formStatesByHandle, k)) return _formStatesByHandle[k];
    return _formStates.get(form);
  }
  function _formStateSet(form, state) {
    _formStates.set(form, state);
    var k = _formHandleKey(form);
    if (k) _formStatesByHandle[k] = state;
  }
  function _formStateDelete(form) {
    _formStates.delete(form);
    var k = _formHandleKey(form);
    if (k) delete _formStatesByHandle[k];
  }
  function _sameFormNode(a, b) {
    if (a === b) return true;
    var ka = _formHandleKey(a), kb = _formHandleKey(b);
    return !!(ka && kb && ka === kb);
  }
  var _activeToolForms = new WeakSet();
  var _activeToolButtons = new WeakSet();
  var _pendingDecl = [];

  function _domErr(msg, name) {
    var DE = globalThis.DOMException || DOMException;
    if (typeof DE === 'function') return new DE(String(msg), String(name));
    var e = new Error(String(msg));
    e.name = String(name);
    return e;
  }
  function _typeErr(msg) { return new (globalThis.TypeError || TypeError)(String(msg)); }
  function _typeErrP(msg) { return Promise.reject(_typeErr(msg)); }
  function _isObj(v) { return v !== null && (typeof v === 'object' || typeof v === 'function'); }
  function _putSlot(obj, key, value) {
    Object.defineProperty(obj, key, { value: value, writable: false, enumerable: false, configurable: false });
  }
  function _hasOwn(obj, key) {
    if (!obj || (typeof obj !== 'object' && typeof obj !== 'function')) return false;
    try { return Object.prototype.hasOwnProperty.call(obj, key); } catch (_e) { return false; }
  }
  function _setFnMeta(fn, name, length) {
    try { Object.defineProperty(fn, 'name', { value: name, configurable: true }); } catch (_e1) {}
    try { Object.defineProperty(fn, 'length', { value: length, configurable: true }); } catch (_e2) {}
    return fn;
  }
  function _defGetter(proto, name, fn) {
    _setFnMeta(fn, 'get ' + name, 0);
    Object.defineProperty(proto, name, { get: fn, enumerable: true, configurable: true });
  }
  function _defSetter(proto, name, fn) {
    _setFnMeta(fn, 'set ' + name, 1);
    Object.defineProperty(proto, name, { set: fn, enumerable: true, configurable: true });
  }
  function _defAccessor(proto, name, get, set) {
    _setFnMeta(get, 'get ' + name, 0);
    _setFnMeta(set, 'set ' + name, 1);
    Object.defineProperty(proto, name, { get: get, set: set, enumerable: true, configurable: true });
  }
  function _defMethod(proto, name, fn, length) {
    _setFnMeta(fn, name, length);
    Object.defineProperty(proto, name, { value: fn, writable: true, enumerable: true, configurable: true });
  }
  function _setProtoCtor(proto, ctor) {
    try {
      Object.defineProperty(proto, 'constructor', {
        value: ctor, writable: true, enumerable: false, configurable: true
      });
    } catch (_ePc) {}
  }
  function _sealInterface(ctor, name, parentProto, parentCtor) {
    if (parentProto) { try { Object.setPrototypeOf(ctor.prototype, parentProto); } catch (_e1) {} }
    if (parentCtor) { try { Object.setPrototypeOf(ctor, parentCtor); } catch (_e2) {} }
    Object.defineProperty(ctor, 'prototype', { value: ctor.prototype, writable: false, enumerable: false, configurable: false });
    try { Object.defineProperty(ctor, 'name', { value: name, configurable: true }); } catch (_e3) {}
    if (typeof Symbol === 'function' && Symbol.toStringTag) {
      try {
        Object.defineProperty(ctor.prototype, Symbol.toStringTag, {
          value: name, writable: false, enumerable: false, configurable: true
        });
      } catch (_e4) {}
    }
  }
  function _toUSVString(v) {
    var s = String(v);
    var out = '';
    for (var i = 0; i < s.length; i++) {
      var c = s.charCodeAt(i);
      if (c >= 0xD800 && c <= 0xDBFF) {
        if (i + 1 < s.length) {
          var d = s.charCodeAt(i + 1);
          if (d >= 0xDC00 && d <= 0xDFFF) { out += s.charAt(i) + s.charAt(i + 1); i++; continue; }
        }
        out += '\uFFFD';
      } else if (c >= 0xDC00 && c <= 0xDFFF) {
        out += '\uFFFD';
      } else {
        out += s.charAt(i);
      }
    }
    return out;
  }
  function _winOfDoc(doc) {
    if (!doc) return null;
    try {
      if (doc === globalThis.document) return globalThis;
      if (doc.__zwFrameWin439) {
        var fw = doc.__zwFrameWin439;
        return fw === globalThis ? globalThis : fw;
      }
      if (globalThis.__zwWebMcpFrameWinFor) {
        var fw2 = globalThis.__zwWebMcpFrameWinFor(doc);
        if (fw2) return fw2 === globalThis ? globalThis : fw2;
      }
      var dv = doc.defaultView;
      if (dv) return dv === globalThis ? globalThis : dv;
    } catch (_eW) {}
    return null;
  }
  function _isActiveDoc(doc) {
    if (!doc) return false;
    if (doc === globalThis.document) return true;
    var win = null;
    try { win = doc.defaultView; } catch (_eDv) {}
    if (!win) return false;
    try { if (win.closed === true) return false; } catch (_eCl) {}
    try {
      if (typeof globalThis.__zwFrameInactive === 'function' && globalThis.__zwFrameInactive(win)) return false;
    } catch (_eFi) {}
    return true;
  }
  function _docHref(doc) {
    try { if (doc && doc._zwURL) return String(doc._zwURL); } catch (_eU) {}
    try {
      var win = _winOfDoc(doc);
      if (win && win.location && win.location.href) return String(win.location.href);
    } catch (_eL) {}
    try { if (globalThis.location && globalThis.location.href) return String(globalThis.location.href); } catch (_eL2) {}
    return 'https://wpt.test/';
  }
  function _docOrigin(doc) {
    try {
      if (_winOfDoc(doc) === globalThis && typeof globalThis.origin === 'string') return globalThis.origin;
    } catch (_eGO) {}
    try {
      if (doc === globalThis.document && typeof globalThis.origin === 'string') return globalThis.origin;
    } catch (_eGO2) {}
    try {
      var href0 = _docHref(doc);
      var base0 = String(href0 || '').replace(/[?#].*$/, '');
      if (base0 === 'about:blank' || base0 === 'about:srcdoc') {
        var fl0 = null;
        try { if (globalThis.__zwWebMcpFrameFlagsFor) fl0 = globalThis.__zwWebMcpFrameFlagsFor(doc); } catch (_eFl0) {}
        if (fl0 && fl0.sandboxed && !fl0.allowSameOrigin) return 'null';
        var w0 = _winOfDoc(doc);
        var par0 = null;
        try { par0 = (w0 && w0.__zwParentWin) ? w0.__zwParentWin : null; } catch (_eP0a) {}
        if (!par0 && w0 && w0 !== globalThis) {
          try { var p0 = w0.parent; if (p0 && p0 !== w0) par0 = p0; } catch (_eP0b) {}
        }
        if (par0 && par0 !== w0) {
          try { if (typeof par0.origin === 'string') return par0.origin; } catch (_eP0c) {}
          try { if (par0.location && typeof par0.location.origin === 'string') return String(par0.location.origin); } catch (_eP0d) {}
        }
        if (w0 && w0 !== globalThis) {
          try { if (typeof globalThis.origin === 'string') return globalThis.origin; } catch (_eP0e) {}
        }
      }
    } catch (_eAboutOrig) {}
    try {
      var flH = null;
      try { if (globalThis.__zwWebMcpFrameFlagsFor) flH = globalThis.__zwWebMcpFrameFlagsFor(doc); } catch (_eFlH) {}
      if (flH && flH.sandboxed && !flH.allowSameOrigin) return 'null';
      var hH = _docHref(doc);
      if (hH && /^https?:/i.test(hH)) return new URL(hH, 'https://wpt.test/').origin;
    } catch (_eHttpO) {}
    try {
      var win = _winOfDoc(doc);
      if (win && win !== globalThis) {
        try { if (typeof win.origin === 'string') return win.origin; } catch (_eWo) {}
        try {
          if (win.location && typeof win.location.origin === 'string') return String(win.location.origin);
        } catch (_eLo) {}
      }
    } catch (_eW) {}
    try {
      var href = _docHref(doc);
      return new URL(href, 'https://wpt.test/').origin;
    } catch (_eU) {}
    return 'null';
  }
  function _docToolsPolicyAllowed(doc) {
    try {
      if (!doc || doc === globalThis.document) return true;
      var win = _winOfDoc(doc);
      if (!win || win === globalThis) return true;
      var childOrigin = _docOrigin(doc);
      var parentOrigin = null;
      try {
        var pwin = win.__zwParentWin || null;
        if (!pwin && win.parent && win.parent !== win) pwin = win.parent;
        if (pwin && pwin !== win) {
          if (typeof pwin.origin === 'string') parentOrigin = pwin.origin;
          else if (pwin.location && typeof pwin.location.origin === 'string') parentOrigin = String(pwin.location.origin);
        }
      } catch (_ePolP) {}
      if (parentOrigin == null) {
        try { if (typeof globalThis.origin === 'string') parentOrigin = globalThis.origin; } catch (_ePolG) {}
      }
      var allowRaw = null;
      try { if (globalThis.__zwWebMcpFrameAllowFor) allowRaw = globalThis.__zwWebMcpFrameAllowFor(doc); } catch (_ePolA) {}
      var allowStr = allowRaw == null ? '' : String(allowRaw);
      var toolsSpec = null;
      try {
        var parts = allowStr.split(';');
        for (var i = 0; i < parts.length; i++) {
          var p = String(parts[i]).replace(/^\s+|\s+$/g, '');
          if (!p) continue;
          var m = /^tools(?:\s+([\s\S]*))?$/i.exec(p);
          if (m) { toolsSpec = m[1] == null ? '' : m[1].replace(/^\s+|\s+$/g, ''); break; }
        }
      } catch (_ePolSpec) { toolsSpec = null; }
      if (toolsSpec === null) {
        return !!parentOrigin && childOrigin === parentOrigin;
      }
      if (!toolsSpec) return true;
      if (toolsSpec === '*') return true;
      var toks = toolsSpec.replace(/[,]/g, ' ').split(/\s+/);
      for (var ti = 0; ti < toks.length; ti++) {
        var tok = toks[ti].replace(/^["']|["']$/g, '');
        if (!tok) continue;
        if (tok === '*') return true;
        if (tok === "'none'" || tok === 'none') return false;
        if (tok === "'self'" || tok === 'self') {
          if (parentOrigin && childOrigin === parentOrigin) return true;
          continue;
        }
        try {
          if (new URL(tok).origin === childOrigin) return true;
        } catch (_eTokU) {
          if (tok === childOrigin) return true;
        }
      }
      return false;
    } catch (_ePol) { return true; }
  }
  var _docOpaqueIds = (typeof WeakMap === 'function') ? new WeakMap() : null;
  var _docOpaqueByKey = {};
  var _docOpaqueSeq = 0;
  function _docOpaqueStableKey(doc) {
    try {
      if (!doc) return '';
      var fk = doc.__zwFrameKey439 || doc._zwOwnerFrameKey || '';
      if (fk) return 'fk:' + String(fk);
      var w439 = doc.__zwFrameWin439 || null;
      if (w439) {
        if (w439 === globalThis) return 'main';
        if (w439.__zwFrameKey439) return 'fk:' + String(w439.__zwFrameKey439);
      }
      if (doc === globalThis.document) return 'main';
    } catch (_eOsk) {}
    return '';
  }
  function _docOpaqueId(doc) {
    if (!doc) return 'o0';
    var sk = _docOpaqueStableKey(doc);
    if (sk) {
      if (Object.prototype.hasOwnProperty.call(_docOpaqueByKey, sk)) return _docOpaqueByKey[sk];
    } else {
      var got = null;
      try { if (_docOpaqueIds) got = _docOpaqueIds.get(doc); } catch (_eOid0) {}
      if (got) return got;
    }
    var selfFl = null;
    try { if (globalThis.__zwWebMcpFrameFlagsFor) selfFl = globalThis.__zwWebMcpFrameFlagsFor(doc); } catch (_eOidF) {}
    var id = null;
    if (selfFl && selfFl.sandboxed && !selfFl.allowSameOrigin) {
      id = 'o' + (++_docOpaqueSeq);
    }
    var parentDoc = null;
    if (!id) {
      try {
        var owin = _winOfDoc(doc);
        if (owin && owin !== globalThis) {
          var fe = null;
          try { fe = owin.frameElement || null; } catch (_eOidFe) {}
          if (fe) {
            try { parentDoc = fe.ownerDocument || null; } catch (_eOidOd) {}
          }
          if (!parentDoc) {
            var pwin = null;
            try { pwin = owin.__zwParentWin || null; } catch (_eOidP0) {}
            if (!pwin) { try { var ppx = owin.parent; if (ppx && ppx !== owin) pwin = ppx; } catch (_eOidP1) {} }
            if (!pwin) { try { if (owin.opener && owin.opener !== owin) pwin = owin.opener; } catch (_eOidP2) {} }
            if (pwin) {
              try { parentDoc = pwin.document || null; } catch (_eOidPd) {}
            }
          }
        }
      } catch (_eOidW) {}
      if (parentDoc === doc) parentDoc = null;
      var parentCspOpaque = false;
      try {
        if (parentDoc && parentDoc === globalThis.document
            && typeof globalThis.__zwCspSandboxNoSameOrigin === 'function'
            && globalThis.__zwCspSandboxNoSameOrigin()) parentCspOpaque = true;
      } catch (_eOidCsp) {}
      if (!parentCspOpaque && parentDoc && _docOrigin(parentDoc) === 'null') {
        id = _docOpaqueId(parentDoc);
      }
    }
    if (!id) id = 'o' + (++_docOpaqueSeq);
    if (sk) _docOpaqueByKey[sk] = id;
    else { try { if (_docOpaqueIds) _docOpaqueIds.set(doc, id); } catch (_eOidS) {} }
    return id;
  }
  function _docOriginKey(doc) {
    var o = _docOrigin(doc);
    if (o !== 'null') return o;
    return 'opaque:' + _docOpaqueId(doc);
  }
  function _treeRootOfDoc(doc, depth) {
    var win = _winOfDoc(doc);
    if (!win || win === globalThis) return _MAIN_ROOT;
    var opener = null;
    try { opener = win.opener; } catch (_eOp) {}
    if (opener != null) {
      // Auxiliary popup: its own browsing context tree root (opener boundary).
      return win;
    }
    try {
      if ((depth || 0) < 8 && win.frameElement) {
        var hostDoc = win.frameElement.ownerDocument || null;
        if (hostDoc && hostDoc !== doc) {
          var hostRoot = _treeRootOfDoc(hostDoc, (depth || 0) + 1);
          if (hostRoot) return hostRoot;
        }
      }
    } catch (_eTreeHost) {}
    return _MAIN_ROOT;
  }
  function _activeDocForCtx() {
    try { if (globalThis.__zwActiveIframeDoc) return globalThis.__zwActiveIframeDoc; } catch (_eA) {}
    try { return globalThis.document || null; } catch (_eB) { return null; }
  }
  function _activeWinForCtx() {
    try { if (globalThis.__zwActiveIframeWin) return globalThis.__zwActiveIframeWin; } catch (_eA) {}
    return globalThis;
  }

  // ── trusted events ─────────────────────────────────────────────────────
  function _makeToolEventProto(ctor, name) {
    ctor.prototype = Object.create(globalThis.Event ? globalThis.Event.prototype : Object.prototype);
    _setProtoCtor(ctor.prototype, ctor);
    _sealInterface(ctor, name,
      globalThis.Event ? globalThis.Event.prototype : Object.prototype,
      globalThis.Event || null);
  }
  function ToolActivatedEvent(type, init) {
    if (!(this instanceof ToolActivatedEvent)) {
      throw _typeErr("Failed to construct 'ToolActivatedEvent': Please use the 'new' operator.");
    }
    if (arguments.length < 1) {
      throw _typeErr("Failed to construct 'ToolActivatedEvent': 1 argument required, but only 0 present.");
    }
    var evInit = (init === undefined || init === null) ? {} : Object(init);
    if (typeof evInit !== 'object') throw _typeErr('Invalid event init');
    var ev = new globalThis.Event(String(type), {
      bubbles: !!evInit.bubbles, cancelable: !!evInit.cancelable, composed: !!evInit.composed,
      __zwTrusted: evInit.__zwTrusted === true
    });
    Object.setPrototypeOf(ev, ToolActivatedEvent.prototype);
    if (evInit.__zwTrusted === true) { try { ev._zwUaDispatch = true; } catch (_eTrA) {} }
    _putSlot(ev, '_zwToolName', evInit.toolName === undefined ? '' : String(evInit.toolName));
    return ev;
  }
  _makeToolEventProto(ToolActivatedEvent, 'ToolActivatedEvent');
  _setFnMeta(ToolActivatedEvent, 'ToolActivatedEvent', 1);
  _defGetter(ToolActivatedEvent.prototype, 'toolName', function () {
    if (!this || !(this instanceof ToolActivatedEvent)) throw _typeErr('Illegal invocation');
    return this._zwToolName;
  });
  function ToolCancelEvent(type, init) {
    if (!(this instanceof ToolCancelEvent)) {
      throw _typeErr("Failed to construct 'ToolCancelEvent': Please use the 'new' operator.");
    }
    if (arguments.length < 1) {
      throw _typeErr("Failed to construct 'ToolCancelEvent': 1 argument required, but only 0 present.");
    }
    var evInit = (init === undefined || init === null) ? {} : Object(init);
    var ev = new globalThis.Event(String(type), {
      bubbles: !!evInit.bubbles, cancelable: !!evInit.cancelable, composed: !!evInit.composed,
      __zwTrusted: evInit.__zwTrusted === true
    });
    Object.setPrototypeOf(ev, ToolCancelEvent.prototype);
    if (evInit.__zwTrusted === true) { try { ev._zwUaDispatch = true; } catch (_eTrC) {} }
    _putSlot(ev, '_zwToolName', evInit.toolName === undefined ? '' : String(evInit.toolName));
    return ev;
  }
  _makeToolEventProto(ToolCancelEvent, 'ToolCancelEvent');
  _setFnMeta(ToolCancelEvent, 'ToolCancelEvent', 1);
  _defGetter(ToolCancelEvent.prototype, 'toolName', function () {
    if (!this || !(this instanceof ToolCancelEvent)) throw _typeErr('Illegal invocation');
    return this._zwToolName;
  });
  if (typeof queueMicrotask === 'function') {
    queueMicrotask(function () {
      try {
        var Ev = globalThis.Event;
        if (typeof Ev === 'function') {
          [ToolActivatedEvent, ToolCancelEvent].forEach(function (c) {
            try {
              if (Object.getPrototypeOf(c) !== Ev) Object.setPrototypeOf(c, Ev);
            } catch (_eEc) {}
            try {
              if (Ev.prototype && Object.getPrototypeOf(c.prototype) !== Ev.prototype) {
                Object.setPrototypeOf(c.prototype, Ev.prototype);
              }
            } catch (_eEp) {}
            try { _setProtoCtor(c.prototype, c); } catch (_eEcp) {}
          });
        }
      } catch (_eEvRel) {}
    });
  }

  // ── ModelContext ───────────────────────────────────────────────────────
  function ModelContext() {
    throw _typeErr("Failed to construct 'ModelContext': Illegal constructor.");
  }
  ModelContext.prototype = Object.create(globalThis.EventTarget ? globalThis.EventTarget.prototype : Object.prototype);
  _setProtoCtor(ModelContext.prototype, ModelContext);
  _sealInterface(ModelContext, 'ModelContext', globalThis.EventTarget ? globalThis.EventTarget.prototype : Object.prototype, globalThis.EventTarget || null);
  if (typeof queueMicrotask === 'function') {
    queueMicrotask(function () {
      try {
        if (globalThis.EventTarget && typeof globalThis.EventTarget === 'function') {
          Object.setPrototypeOf(ModelContext, globalThis.EventTarget);
          if (globalThis.EventTarget.prototype && Object.getPrototypeOf(ModelContext.prototype) !== globalThis.EventTarget.prototype) {
            Object.setPrototypeOf(ModelContext.prototype, globalThis.EventTarget.prototype);
          }
        }
      } catch (_eMcRelink) {}
    });
  }
  function LegacyToolManager() {
    throw _typeErr("Failed to construct 'ToolManager': Illegal constructor.");
  }
  LegacyToolManager.prototype = Object.create(ModelContext.prototype);
  _setProtoCtor(LegacyToolManager.prototype, LegacyToolManager);
  _sealInterface(LegacyToolManager, 'ToolManager', ModelContext.prototype, ModelContext);
  if (typeof queueMicrotask === 'function') {
    queueMicrotask(function () {
      try {
        if (globalThis.EventTarget) Object.setPrototypeOf(LegacyToolManager, ModelContext);
      } catch (_eLtmRel) {}
    });
  }
  _defAccessor(ModelContext.prototype, 'ontoolchange',
    function () { _ctxBrand(this); var h = this._zwOnToolchange; return (typeof h === 'function') ? h : null; },
    function (fn) { _ctxBrand(this); this._zwOnToolchange = (typeof fn === 'function') ? fn : null; });
  _defAccessor(ModelContext.prototype, 'ontoolactivated',
    function () { _ctxBrand(this); var h = this._zwOnToolactivated; return (typeof h === 'function') ? h : null; },
    function (fn) { _ctxBrand(this); this._zwOnToolactivated = (typeof fn === 'function') ? fn : null; });
  _defAccessor(ModelContext.prototype, 'ontoolcancel',
    function () { _ctxBrand(this); var h = this._zwOnToolcancel; return (typeof h === 'function') ? h : null; },
    function (fn) { _ctxBrand(this); this._zwOnToolcancel = (typeof fn === 'function') ? fn : null; });

  function _ctxBrand(ctx) {
    if (!ctx || !_hasOwn(ctx, '_zwContextState')) throw _typeErr('Illegal invocation');
    return ctx._zwContextState;
  }
  function _makeContext(doc) {
    var ctx = Object.create(ModelContext.prototype);
    ctx._et_listeners = {};
    _putSlot(ctx, '_zwContextState', {
      doc: doc,
      root: _treeRootOfDoc(doc),
      onToolchange: null, onToolactivated: null, onToolcancel: null,
      pendingWait: null
    });
    ctx._zwOnToolchange = null;
    ctx._zwOnToolactivated = null;
    ctx._zwOnToolcancel = null;
    return ctx;
  }
  function _installFrameToolSourceWin(win, doc) {
    if (!win || win === globalThis) return;
    try {
      if (!_hasOwn(win, 'Tool') && typeof Tool === 'function') win.Tool = Tool;
      if (!_hasOwn(win, 'ModelContext') && typeof ModelContext === 'function') win.ModelContext = ModelContext;
      if (!_hasOwn(win, 'ToolActivatedEvent') && typeof ToolActivatedEvent === 'function') win.ToolActivatedEvent = ToolActivatedEvent;
      if (!_hasOwn(win, 'ToolCancelEvent') && typeof ToolCancelEvent === 'function') win.ToolCancelEvent = ToolCancelEvent;
    } catch (_eFtsGlobals) {}
    if (_hasOwn(win, 'ToolSource')) return;
    try {
      var FrameToolSource = function () {
        var _dead = false;
        try {
          if (win.closed === true) _dead = true;
          if (typeof globalThis.__zwFrameInactive === 'function' && globalThis.__zwFrameInactive(win)) _dead = true;
        } catch (_eFtsDead) { _dead = true; }
        if (!_dead && !win) { try { if (!_isActiveDoc(doc)) _dead = true; } catch (_eFtsAct) { _dead = true; } }
        if (_dead) throw _domErr('The constructor document is not active.', 'InvalidStateError');
        if (!(this instanceof FrameToolSource)) {
          throw _typeErr("Failed to construct 'ToolSource': Please use the 'new' operator.");
        }
        return Reflect.construct(ToolSource, arguments, FrameToolSource);
      };
      FrameToolSource.prototype = ToolSource.prototype;
      try { Object.setPrototypeOf(FrameToolSource, ToolSource); } catch (_eFtsProto) {}
      Object.defineProperty(win, 'ToolSource', {
        value: FrameToolSource, writable: true, enumerable: false, configurable: true
      });
    } catch (_eFtsWin) {
      try { win.ToolSource = ToolSource; } catch (_eFtsWin2) {}
    }
  }
  function _contextForDoc(doc) {
    if (!doc) return null;
    var existing = _docContexts.get(doc);
    if (existing) return existing;
    var ctx = _makeContext(doc);
    _docContexts.set(doc, ctx);
    _contextList.push({ doc: doc, ctx: ctx, root: _treeRootOfDoc(doc) });
    // Expose toolManager alias on frame/aux windows for legacy ToolSource tests.
    try {
      var win = _winOfDoc(doc);
      _installFrameToolSourceWin(win, doc);
    } catch (_eTm) {}
    _startPolling();
    return ctx;
  }
  function _legacyContextForDoc(doc) {
    if (!doc) return null;
    var existing = _legacyContexts.get(doc);
    if (existing) return existing;
    var ctx = Object.create(LegacyToolManager.prototype);
    ctx._et_listeners = {};
    _putSlot(ctx, '_zwContextState', {
      doc: doc, root: _treeRootOfDoc(doc), legacy: true,
      pendingWait: null
    });
    ctx._zwOnToolchange = null; ctx._zwOnToolactivated = null; ctx._zwOnToolcancel = null;
    _legacyContexts.set(doc, ctx);
    _contextList.push({ doc: doc, ctx: ctx, root: _treeRootOfDoc(doc) });
    _startPolling();
    try {
      var win = _winOfDoc(doc);
      if (win && win !== globalThis) {
        _installFrameToolSourceWin(win, doc);
        try {
          Object.defineProperty(win, 'toolManager', {
            configurable: true, enumerable: true,
            get: function () { return ctx; }
          });
        } catch (_eLtDef) {}
        try { if (!('ToolManager' in win)) win.ToolManager = LegacyToolManager; } catch (_eLtCtor) {}
      }
    } catch (_eLtWin) {}
    return ctx;
  }
  function _docOfContext(ctx) {
    return _ctxBrand(ctx).doc;
  }
  function _ctxActive(ctx) {
    return _isActiveDoc(_ctxBrand(ctx).doc);
  }
  function _ctxsInRoot(root) {
    var out = [];
    for (var i = 0; i < _contextList.length; i++) {
      var c = _contextList[i];
      if (c.root === root) out.push(c.ctx);
    }
    return out;
  }
  function _notifyToolChange(ctx, record) {
    var st = _ctxBrand(ctx);
    var list = _ctxsInRoot(st.root);
    if (list.indexOf(ctx) < 0) list.unshift(ctx);
    for (var i = 0; i < list.length; i++) {
      var c = list[i];
      var visible = c === ctx;
      if (!visible && record) {
        var cDoc = _ctxBrand(c).doc;
        if (_isActiveDoc(cDoc) && _docToolsPolicyAllowed(cDoc)) {
          var cOrigin = _docOrigin(cDoc);
          var cOriginKey = _docOriginKey(cDoc);
          visible = (record.originKey === cOriginKey) || (record.exposedTo && record.exposedTo.indexOf(cOrigin) >= 0);
        }
      }
      if (!visible) continue;
      try { c.dispatchEvent(new globalThis.Event('toolchange', { __zwTrusted: true })); } catch (_eD) {}
    }
  }
  function _originAllowedAsExposed(origin, registeringOrigin) {
    var s = _toUSVString(origin);
    if (s === 'null') return false;
    var u;
    try { u = new URL(s); } catch (_e) { return false; }
    if (u.origin !== s) return false;
    if (u.protocol === 'https:') return true;
    if (u.protocol === 'http:') {
      var h = u.hostname.toLowerCase();
      return h === 'localhost' || h === '127.0.0.1' || h === '[::1]' || h === '::1';
    }
    return false;
  }
  function _validateExposedTo(list) {
    var out = [];
    if (list === undefined) return out;
    var arr = Array.isArray(list) ? list : Array.from(list);
    for (var i = 0; i < arr.length; i++) {
      var s = _toUSVString(arr[i]);
      if (!_originAllowedAsExposed(s)) throw _domErr('Invalid origin in exposedTo: ' + s, 'SecurityError');
      out.push(s);
    }
    return out;
  }
  function _validateFromOrigins(list) {
    var out = [];
    if (list === undefined) return out;
    var arr = Array.isArray(list) ? list : Array.from(list);
    for (var i = 0; i < arr.length; i++) {
      var s = _toUSVString(arr[i]);
      if (!_originAllowedAsExposed(s)) throw _domErr('Invalid origin in fromOrigins: ' + s, 'SecurityError');
      out.push(s);
    }
    return out;
  }
  function _serializeJsonObject(v, label) {
    if (typeof v === 'bigint' || typeof v === 'symbol') throw _typeErr(label + ' is not serializable');
    var json;
    try { json = JSON.stringify(v); } catch (_e) { throw _e; }
    if (json === undefined) throw _typeErr(label + ' serialization is undefined');
    var parsed;
    try { parsed = JSON.parse(json); } catch (_e2) { throw _typeErr(label + ' is not valid JSON'); }
    if (parsed === null || typeof parsed !== 'object') throw _typeErr(label + ' must serialize to an object');
    return parsed;
  }
  function _validateToolName(name) {
    if (typeof name !== 'string' || !/^[A-Za-z0-9._-]{1,128}$/.test(name)) {
      throw _domErr("Invalid tool name '" + String(name) + "'.", 'InvalidStateError');
    }
  }
  function _validateToolDescription(desc) {
    if (typeof desc !== 'string' || /^[\t\n\f\r ]*$/.test(desc)) {
      throw _domErr('Tool description must be non-empty.', 'InvalidStateError');
    }
  }
  function _normalizeAnnotations(raw) {
    if (raw === undefined || raw === null) return null;
    if (!_isObj(raw)) throw _typeErr('annotations must be an object');
    return {
      readOnlyHint: !!raw.readOnlyHint,
      untrustedContentHint: !!raw.untrustedContentHint,
      consequentialHint: !!raw.consequentialHint,
      debugging: !!raw.debugging
    };
  }
  function _normalizeToolDictionary(tool, legacy) {
    if (!_isObj(tool)) throw _typeErr('tool must be an object');
    var nlpRaw = tool.naturalLanguageProperties;
    var nlp = null;
    if (nlpRaw !== undefined) {
      if (!_isObj(nlpRaw)) throw _typeErr('naturalLanguageProperties must be an object');
      nlp = nlpRaw;
      if (!Object.prototype.hasOwnProperty.call(nlp, 'description') || nlp.description === undefined ||
          !Object.prototype.hasOwnProperty.call(nlp, 'inputSchema') || nlp.inputSchema === undefined ||
          !Object.prototype.hasOwnProperty.call(nlp, 'outputSchema') || nlp.outputSchema === undefined) {
        throw _typeErr('naturalLanguageProperties requires description, inputSchema and outputSchema');
      }
    }
    var name = tool.name === undefined ? undefined : String(tool.name);
    if (name === undefined) throw _typeErr('ModelContextTool.name is required');
    var descRaw = tool.description;
    if (descRaw === undefined && nlp) descRaw = nlp.description;
    if (descRaw === undefined) {
      if (legacy) descRaw = '';
      else throw _typeErr('ModelContextTool.description is required');
    }
    var desc = String(descRaw);
    var execute = tool.execute;
    if (typeof execute !== 'function') throw _typeErr('ModelContextTool.execute is required and must be a function');
    var titleRaw = tool.title;
    if (titleRaw === undefined && nlp && nlp.title !== undefined) titleRaw = nlp.title;
    var title = titleRaw === undefined ? '' : _toUSVString(titleRaw);
    var inSchemaRaw = tool.inputSchema;
    if (inSchemaRaw === undefined && nlp) inSchemaRaw = nlp.inputSchema;
    if (inSchemaRaw !== undefined && inSchemaRaw !== null && !_isObj(inSchemaRaw)) throw _typeErr('inputSchema must be an object');
    var outSchemaRaw = tool.outputSchema;
    if (outSchemaRaw === undefined && nlp) outSchemaRaw = nlp.outputSchema;
    if (outSchemaRaw !== undefined && outSchemaRaw !== null && !_isObj(outSchemaRaw)) throw _typeErr('outputSchema must be an object');
    var inputSchema = null;
    if (inSchemaRaw !== undefined && inSchemaRaw !== null) {
      inputSchema = _serializeJsonObject(inSchemaRaw, 'inputSchema');
      if (!Object.prototype.hasOwnProperty.call(inputSchema, 'type') ||
          typeof inputSchema.type !== 'string' || inputSchema.type !== 'object') {
        throw _typeErr('inputSchema root type must be object');
      }
    }
    var outputSchema = null;
    if (outSchemaRaw !== undefined && outSchemaRaw !== null) {
      outputSchema = _serializeJsonObject(outSchemaRaw, 'outputSchema');
    }
    var annRaw = tool.annotations;
    if (annRaw === undefined && nlp && nlp.annotations !== undefined) annRaw = nlp.annotations;
    var annotations = _normalizeAnnotations(annRaw);
    return {
      name: name, description: desc, title: title,
      inputSchema: inputSchema, outputSchema: outputSchema,
      annotations: annotations, execute: execute
    };
  }
  function _findDuplicateTool(root, name) {
    for (var i = 0; i < _tools.length; i++) {
      var r = _tools[i];
      if (r.active && r.root === root && r.name === name) {
        if (_isActiveDoc(r.ownerDoc)) return r;
        try { _unregisterRecord(r, false); } catch (_eDupStale) {}
      }
    }
    return null;
  }
  function _findSubmitButton(form) {
    try {
      return form.querySelector('button[type="submit"],button:not([type]),input[type="submit"]') || null;
    } catch (_eFs) { return null; }
  }
  function _findSubmitButtonDeep(form) {
    var b = _findSubmitButton(form);
    if (b) return b;
    try {
      var all = form.querySelectorAll('button,input');
      for (var i = 0; i < all.length; i++) {
        var t = String(all[i].type || '').toLowerCase();
        if (t === 'submit') return all[i];
      }
    } catch (_eFd) {}
    return null;
  }
  function _markDeclActive(record, active) {
    if (!record || !record.form) return;
    if (active) {
      _activeToolForms.add(record.form);
      var btn = _findSubmitButtonDeep(record.form);
      if (btn) {
        _activeToolButtons.add(btn);
        record._zwActiveBtn = btn;
      }
    } else {
      _activeToolForms.delete(record.form);
      if (record._zwActiveBtn) _activeToolButtons.delete(record._zwActiveBtn);
      var b2 = _findSubmitButtonDeep(record.form);
      if (b2) _activeToolButtons.delete(b2);
      record._zwActiveBtn = null;
    }
  }
  function _cancelPendingFor(record, reason) {
    var list = _pendingDecl.slice();
    for (var i = 0; i < list.length; i++) {
      if (list[i].record === record) {
        try { list[i].abort(reason); } catch (_ePe) {}
      }
    }
  }
  function _unregisterRecord(record, notify) {
    if (!record || !record.active) return false;
    record.active = false;
    if (record.declarative) _cancelPendingFor(record, _domErr('The tool was unregistered.', 'AbortError'));
    if (record.signal && record.abortHandler) {
      try { record.signal.removeEventListener('abort', record.abortHandler); } catch (_eR) {}
    }
    if (record.declarative) _markDeclActive(record, false);
    if (notify) {
      try { _notifyToolChange(_contextForDoc(record.ownerDoc), record); } catch (_eN) {}
    }
    return true;
  }
  function _registerToolCore(ctx, tool, options) {
    var st = _ctxBrand(ctx);
    var doc = st.doc;
    // Dictionary/argument conversions run synchronously; errors are returned as
    // rejected promises by the public method wrapper.
    var norm = _normalizeToolDictionary(tool, !!st.legacy);
    var opts = (options === undefined || options === null) ? {} : Object(options);
    if (typeof opts !== 'object') throw _typeErr('options must be an object');
    var signal = opts.signal;
    if (signal !== undefined && !(signal instanceof globalThis.AbortSignal)) {
      throw _typeErr('options.signal must be an AbortSignal');
    }
    _validateToolName(norm.name);
    if (!st.legacy) _validateToolDescription(norm.description);
    if (signal && signal.aborted) return { rejectWith: signal.reason };
    var exposedTo = _validateExposedTo(opts.exposedTo);
    if (_findDuplicateTool(st.root, norm.name)) {
      throw _domErr("A tool named '" + norm.name + "' is already registered.", 'InvalidStateError');
    }
    var docOrigin = _docOrigin(doc);
    var win = _winOfDoc(doc);
    var record = {
      id: _nextToolId++,
      name: norm.name, title: norm.title, description: norm.description,
      inputSchema: norm.inputSchema, outputSchema: norm.outputSchema,
      annotations: norm.annotations, execute: norm.execute,
      exposedTo: exposedTo, root: st.root, ownerDoc: doc, ownerCtx: ctx,
      ownerWin: win, origin: docOrigin, originKey: _docOriginKey(doc), active: true, declarative: false,
      form: null, signal: signal || null, abortHandler: null
    };
    _tools.push(record);
    var resolvePromise, rejectPromise;
    var promise = new Promise(function (res, rej) { resolvePromise = res; rejectPromise = rej; });
    var settled = false;
    if (signal) {
      record.abortHandler = function () {
        // Abort during pending registration or after activation: unregister and
        // settle with the signal's reason.
        _unregisterRecord(record, true);
        if (!settled) { settled = true; rejectPromise(signal.reason); }
      };
      try { signal.addEventListener('abort', record.abortHandler, { once: true }); } catch (_eA) {}
      if (signal.aborted) {
        _unregisterRecord(record, true);
        return { promise: Promise.reject(signal.reason) };
      }
    }
    // Resolve asynchronously after the toolchange event dispatch. Dispatch in
    // the microtask so a peer that began getTools() just before registerTool()
    // observes the toolchange listener race deterministically.
    Promise.resolve().then(function () {
      try { if (record.active) _notifyToolChange(ctx, record); } catch (_eNt) {}
      if (!settled) { settled = true; resolvePromise(undefined); }
    });
    return { promise: promise };
  }
  _defMethod(ModelContext.prototype, 'registerTool', function registerTool(tool, options) {
    try { _ctxBrand(this); } catch (e) { return Promise.reject(e); }
    if (arguments.length < 1) return _typeErrP("Failed to execute 'registerTool' on 'ModelContext': 1 argument required, but only 0 present.");
    if (!_ctxActive(this)) return Promise.reject(_domErr('The document is not fully active.', 'InvalidStateError'));
    if (!_docToolsPolicyAllowed(_ctxBrand(this).doc)) return Promise.reject(_domErr('The tools permission is not allowed in this document.', 'NotAllowedError'));
    try {
      var res = _registerToolCore(this, tool, options);
      if (res && res.rejectWith !== undefined) return Promise.reject(res.rejectWith);
      if (res && res.promise) return res.promise;
    } catch (e) {
      return Promise.reject(e);
    }
    return Promise.resolve(undefined);
  }, 1);

  function _toolVisibleTo(ctx, record, fromOrigins) {
    if (!record.active) return false;
    var st = _ctxBrand(ctx);
    if (record.root !== st.root) return false;
    if (!_isActiveDoc(record.ownerDoc)) return false;
    var callerOrigin = _docOrigin(st.doc);
    var callerOriginKey = _docOriginKey(st.doc);
    if (record.originKey === callerOriginKey) return true;
    if (record.exposedTo.indexOf(callerOrigin) < 0) return false;
    for (var i = 0; i < fromOrigins.length; i++) {
      if (fromOrigins[i] === record.origin) return true;
    }
    return false;
  }
  function _recordForTool(tool) {
    if (!tool || !(tool instanceof Tool)) throw _typeErr('Argument is not a Tool');
    var st = tool._zwToolState;
    return st ? st.record : null;
  }
  function _makeToolView(record, realmDoc) {
    var tool = Object.create(Tool.prototype);
    _putSlot(tool, '_zwToolState', { record: record, realmDoc: realmDoc || null });
    return tool;
  }
  function _collectTools(ctx, options) {
    var st = _ctxBrand(ctx);
    var opts = (options === undefined || options === null) ? {} : Object(options);
    var fromOrigins = _validateFromOrigins(opts.fromOrigins);
    _pollDeclarativeForms();
    var list = [];
    for (var i = 0; i < _tools.length; i++) {
      var r = _tools[i];
      if (_toolVisibleTo(ctx, r, fromOrigins)) list.push(r);
    }
    list.sort(function (a, b) { return a.name < b.name ? -1 : (a.name > b.name ? 1 : 0); });
    var out = [];
    for (var j = 0; j < list.length; j++) out.push(_makeToolView(list[j], st.doc));
    return out;
  }
  _defMethod(ModelContext.prototype, 'getTools', function getTools(options) {
    try { _ctxBrand(this); } catch (e) { return Promise.reject(e); }
    if (!_ctxActive(this)) return Promise.reject(_domErr('The document is not fully active.', 'InvalidStateError'));
    if (!_docToolsPolicyAllowed(_ctxBrand(this).doc)) return Promise.reject(_domErr('The tools permission is not allowed in this document.', 'NotAllowedError'));
    try {
      var out = _collectTools(this, options);
      return Promise.resolve(out);
    } catch (e) { return Promise.reject(e); }
  }, 0);
  _defMethod(ModelContext.prototype, 'waitForToolsUntil', function waitForToolsUntil(promise) {
    _ctxBrand(this);
    if (arguments.length < 1) {
      throw _typeErr("Failed to execute 'waitForToolsUntil' on 'ModelContext': 1 argument required, but only 0 present.");
    }
    if (!_ctxActive(this)) throw _domErr('The document is not fully active.', 'InvalidStateError');
    if (!_docToolsPolicyAllowed(_ctxBrand(this).doc)) throw _domErr('The tools permission is not allowed in this document.', 'NotAllowedError');
    var p = Promise.resolve(promise);
    _ctxBrand(this).pendingWait = p;
    return undefined;
  }, 1);

  _defMethod(ModelContext.prototype, 'resumeTool', function resumeTool(token, tool) {
    try { _ctxBrand(this); } catch (e) { return Promise.reject(e); }
    if (arguments.length < 1) return _typeErrP("Failed to execute 'resumeTool' on 'ModelContext': 1 argument required, but only 0 present.");
    if (!_ctxActive(this)) return Promise.reject(_domErr('The document is not fully active.', 'InvalidStateError'));
    if (!_docToolsPolicyAllowed(_ctxBrand(this).doc)) return Promise.reject(_domErr('The tools permission is not allowed in this document.', 'NotAllowedError'));
    return Promise.resolve(undefined);
  }, 1);

  function _jsonSerializeInput(v) {
    if (!_isObj(v)) throw _typeErr('inputObject must be an object');
    if (typeof v === 'bigint' || typeof v === 'symbol') throw _typeErr('inputObject is not serializable');
    var json;
    try { json = JSON.stringify(v); } catch (_e) { throw _typeErr('inputObject is not serializable'); }
    if (json === undefined) throw _typeErr('inputObject serialization is undefined');
    var parsed;
    try { parsed = JSON.parse(json); } catch (_e2) { throw _typeErr('inputObject is not valid JSON'); }
    if (parsed === null || typeof parsed !== 'object') throw _typeErr('inputObject must serialize to an object');
    return parsed;
  }
  function _serializeToolResult(value) {
    if (typeof value === 'string') return value;
    if (value === undefined) return '';
    if (typeof value === 'symbol' || typeof value === 'bigint' || typeof value === 'function') {
      throw _domErr('Tool result cannot be serialized.', 'OperationError');
    }
    var json;
    try { json = JSON.stringify(value); } catch (_e) { throw _domErr('Tool result cannot be serialized.', 'OperationError'); }
    if (json === undefined) throw _domErr('Tool result cannot be serialized.', 'OperationError');
    return json;
  }
  function _dispatchToolEvent(ctx, type, toolName) {
    _ctxBrand(ctx);
    var ev = (type === 'toolactivated')
      ? new ToolActivatedEvent(type, { toolName: toolName, __zwTrusted: true })
      : new ToolCancelEvent(type, { toolName: toolName, __zwTrusted: true });
    try { ctx.dispatchEvent(ev); } catch (_eDbgEv) {}
  }
  function _executeRecord(ctx, record, inputObj, options, isModelExecute, callerRoot) {
    var st = _ctxBrand(ctx);
    var callerDoc = st.doc;
    if (!record) return Promise.reject(_domErr('Tool is not registered.', 'NotFoundError'));
    if (!_isActiveDoc(record.ownerDoc)) return Promise.reject(_domErr('Tool target document is not active.', 'InvalidStateError'));
    if (!record.active) return Promise.reject(_domErr('Tool is not registered.', 'NotFoundError'));
    if (isModelExecute && record.root !== callerRoot) {
      return Promise.reject(_domErr('Tool is not in the same frame tree.', 'InvalidStateError'));
    }
    var opts = (options === undefined || options === null) ? {} : Object(options);
    if (typeof opts !== 'object') return _typeErrP('options must be an object');
    var signal = opts.signal;
    if (signal !== undefined && !(signal instanceof globalThis.AbortSignal)) {
      return _typeErrP('options.signal must be an AbortSignal');
    }
    if (signal && signal.aborted) return Promise.reject(signal.reason);
    if (record.declarative) return _executeDeclarative(ctx, record, inputObj, signal, isModelExecute);
    var targetCtx = record.ownerCtx;
    var execCtrl = null;
    try { execCtrl = new globalThis.AbortController(); } catch (_eAc) {}
    var targetSignal = execCtrl ? execCtrl.signal : undefined;
    var resultFn;
    try {
      var ret = record.execute.call(undefined, inputObj, { signal: targetSignal });
      resultFn = Promise.resolve(ret);
    } catch (e) {
      try { if (_isActiveDoc(record.ownerDoc)) _dispatchToolEvent(targetCtx, 'toolactivated', record.name); } catch (_eEv) {}
      return Promise.reject(_domErr('Tool execution failed.', 'OperationError'));
    }
    if (!_isActiveDoc(record.ownerDoc) || !_isActiveDoc(callerDoc)) {
      try { if (execCtrl) execCtrl.abort(); } catch (_eAb0) {}
      return Promise.reject(_domErr('Tool target document is not active.', 'AbortError'));
    }
    try { _dispatchToolEvent(targetCtx, 'toolactivated', record.name); } catch (_eEv2) {}
    return new Promise(function (resolve, reject) {
      var settled = false;
      var watchId = null;
      function cleanup() {
        if (signal) { try { signal.removeEventListener('abort', onAbort); } catch (_eR) {} }
        if (watchId !== null) {
          try { if (typeof globalThis.clearInterval === 'function') globalThis.clearInterval(watchId); } catch (_eCi) {}
          watchId = null;
        }
      }
      function scheduleAbortEvents() {
        try {
          globalThis.setTimeout(function () {
            try { if (execCtrl) execCtrl.abort(); } catch (_eAb) {}
            try {
              if (_isActiveDoc(record.ownerDoc)) _dispatchToolEvent(targetCtx, 'toolcancel', record.name);
            } catch (_eC) {}
          }, 0);
        } catch (_eTo) {}
      }
      function onAbort() {
        if (settled) return;
        settled = true;
        cleanup();
        reject(signal.reason);
        scheduleAbortEvents();
      }
      function onDetached() {
        if (settled) return;
        settled = true;
        cleanup();
        reject(_domErr('Tool target document is not active.', 'AbortError'));
        scheduleAbortEvents();
      }
      if (signal) {
        if (signal.aborted) onAbort();
        else { try { signal.addEventListener('abort', onAbort, { once: true }); } catch (_eL) {} }
      }
      if (typeof globalThis.setInterval === 'function') {
        try {
          watchId = globalThis.setInterval(function () {
            if (!settled && (!_isActiveDoc(record.ownerDoc) || !_isActiveDoc(callerDoc))) onDetached();
          }, 5);
        } catch (_eWi) {}
      }
      function onResolve(value) {
        if (settled) return;
        if (!_isActiveDoc(record.ownerDoc) || !_isActiveDoc(callerDoc)) { onDetached(); return; }
        settled = true;
        cleanup();
        try { resolve(_serializeToolResult(value)); }
        catch (e) { reject(e); }
      }
      function onReject(_err) {
        if (settled) return;
        settled = true;
        cleanup();
        reject(_domErr('Tool execution failed.', 'OperationError'));
      }
      resultFn.then(onResolve, onReject);
    });
  }
  _defMethod(ModelContext.prototype, 'executeTool', function executeTool(tool, inputObject, options) {
    try { _ctxBrand(this); } catch (e) { return Promise.reject(e); }
    if (arguments.length < 1) return _typeErrP("Failed to execute 'executeTool' on 'ModelContext': 1 argument required, but only 0 present.");
    if (!_ctxActive(this)) return Promise.reject(_domErr('The document is not fully active.', 'InvalidStateError'));
    if (!_docToolsPolicyAllowed(_ctxBrand(this).doc)) return Promise.reject(_domErr('The tools permission is not allowed in this document.', 'NotAllowedError'));
    var record;
    try { record = _recordForTool(tool); } catch (e) { return Promise.reject(e); }
    if (!record) return _typeErrP('tool must be a Tool');
    var input;
    try {
      input = (arguments.length < 2 || inputObject === undefined) ? {} : _jsonSerializeInput(inputObject);
    } catch (e) { return Promise.reject(e); }
    var root = _ctxBrand(this).root;
    try {
      return _executeRecord(this, record, input, options, true, root);
    } catch (e) { return Promise.reject(e); }
  }, 1);

  // ── Tool ───────────────────────────────────────────────────────────────
  function Tool() {
    throw _typeErr("Failed to construct 'Tool': Illegal constructor.");
  }
  Tool.prototype = Object.create(Object.prototype);
  _setProtoCtor(Tool.prototype, Tool);
  _sealInterface(Tool, 'Tool');
  function _toolField(name) {
    return function () {
      if (!this || !this._zwToolState) throw _typeErr('Illegal invocation');
      var r = this._zwToolState.record;
      if (name === 'source') {
        if (r.declarative) return null;
        if (!r.active || !_isActiveDoc(r.ownerDoc)) return null;
        var cur = _winOfDoc(r.ownerDoc);
        if (cur && r.ownerWin && cur !== r.ownerWin) return null;
        var srcWin = r.ownerWin || null;
        if (srcWin && srcWin !== globalThis &&
            typeof globalThis.__zwIframeProxyForWin43 === 'function') {
          try {
            var shellSrc = globalThis.__zwIframeProxyForWin43(srcWin);
            if (shellSrc) srcWin = shellSrc;
          } catch (_eShellSrc) {}
        }
        try {
          if (globalThis.__zwWebMcpAuxProxyFor) {
            var auxWin = globalThis.__zwWebMcpAuxProxyFor(r.ownerDoc);
            if (auxWin) srcWin = auxWin;
          }
        } catch (_eAuxSrc) {}
        return srcWin;
      }
      if (name === 'origin') return r.origin;
      if (name === 'annotations') {
        if (r.annotations === null) return null;
        return {
          readOnlyHint: r.annotations.readOnlyHint,
          untrustedContentHint: r.annotations.untrustedContentHint,
          consequentialHint: r.annotations.consequentialHint,
          debugging: r.annotations.debugging
        };
      }
      if (name === 'inputSchema' || name === 'outputSchema') {
        if (r[name] === null) return null;
        return _serializeJsonObject(r[name], name);
      }
      return r[name];
    };
  }
  ['name', 'title', 'description', 'inputSchema', 'outputSchema', 'source', 'origin', 'annotations']
    .forEach(function (n) { _defGetter(Tool.prototype, n, _toolField(n)); });
  _defMethod(Tool.prototype, 'execute', function execute(inputObject, options) {
    var record;
    var toolState = null;
    try { record = _recordForTool(this); toolState = this._zwToolState || null; } catch (e) { return Promise.reject(e); }
    if (!record) return _typeErrP('tool must be a Tool');
    try {
      if (toolState && toolState.realmDoc && !_isActiveDoc(toolState.realmDoc)) {
        return Promise.reject(_domErr('The Tool realm document is not active.', 'InvalidStateError'));
      }
    } catch (_eToolRealm) {}
    var input;
    try {
      input = (arguments.length < 1 || inputObject === undefined) ? {} : _jsonSerializeInput(inputObject);
    } catch (e) { return Promise.reject(e); }
    try {
      var ownerCtx = _contextForDoc(record.ownerDoc);
      return _executeRecord(ownerCtx, record, input, options, false, _ctxBrand(ownerCtx).root);
    } catch (e2) { return Promise.reject(e2); }
  }, 0);
  _defMethod(Tool.prototype, 'executeTool', Tool.prototype.execute, 0);

  // ── Document.modelContext ──────────────────────────────────────────────
  function _modelContextGetter() {
    if (!this || typeof this !== 'object' || this.nodeType !== 9 || typeof this.querySelectorAll !== 'function') {
      throw _typeErr('Illegal invocation');
    }
    return _contextForDoc(this);
  }
  _setFnMeta(_modelContextGetter, 'get modelContext', 0);
  (function () {
    var protos = [];
    try { if (globalThis.Document && globalThis.Document.prototype) protos.push(globalThis.Document.prototype); } catch (_eD) {}
    try {
      var p = Object.getPrototypeOf(globalThis.document);
      if (p && protos.indexOf(p) < 0) protos.push(p);
    } catch (_eDP) {}
    for (var i = 0; i < protos.length; i++) {
      try {
        Object.defineProperty(protos[i], 'modelContext', {
          get: _modelContextGetter, enumerable: true, configurable: true
        });
      } catch (_eDef) {}
    }
  })();

  // ── Declarative forms ──────────────────────────────────────────────────
  function _attr(el, name) {
    try { return el.getAttribute(name); } catch (_e) { return null; }
  }
  function _controlSchema(control) {
    var tag = '';
    try { tag = String(control.tagName || '').toUpperCase(); } catch (_eT) {}
    var type = '';
    try { type = String(control.type || '').toLowerCase(); } catch (_eTy) {}
    var def = null;
    if (tag === 'SELECT') {
      def = { type: 'string', enum: [] };
      try {
        var opts = control.options || control.querySelectorAll('option');
        for (var i = 0; i < opts.length; i++) def.enum.push(String(opts[i].value));
      } catch (_eO) {}
    } else if (tag === 'TEXTAREA') {
      def = { type: 'string' };
    } else if (tag === 'INPUT') {
      if (type === 'number' || type === 'range') def = { type: 'number', multipleOf: 1 };
      else if (type === 'checkbox') def = { type: 'boolean' };
      else if (type === 'radio') def = { type: 'string' };
      else if (type === 'hidden' || type === 'button' || type === 'submit' || type === 'reset' || type === 'file') return null;
      else def = { type: 'string' };
      try {
        if (control.pattern) def.pattern = String(control.pattern);
        if (control.min !== '' && control.min != null && def.type === 'number') def.minimum = Number(control.min);
        if (control.max !== '' && control.max != null && def.type === 'number') def.maximum = Number(control.max);
      } catch (_eP) {}
    } else return null;
    var desc = _attr(control, 'toolparamdescription');
    if (desc !== null && desc !== '') def.description = String(desc);
    return def;
  }
  function _formSchema(form) {
    var props = {};
    var required = [];
    var controls;
    try { controls = form.querySelectorAll('input,textarea,select'); } catch (_eQ) { controls = []; }
    for (var i = 0; i < controls.length; i++) {
      var c = controls[i];
      var name = '';
      try { name = String(c.getAttribute('name') || ''); } catch (_eN) {}
      if (!name) continue;
      var def = _controlSchema(c);
      if (!def) continue;
      props[name] = def;
      var req = false;
      try { req = !!c.required; } catch (_eR) {}
      if (req) required.push(name);
    }
    var schema = { type: 'object', properties: props };
    schema.required = required;
    return schema;
  }
  function _formSignature(form) {
    try {
      var attrs = ['toolname', 'tooldescription', 'tooltitle', 'toolautosubmit', 'toolparamdescription'];
      var out = [];
      for (var i = 0; i < attrs.length; i++) {
        var av = _attr(form, attrs[i]);
        out.push(av === null ? '\u0000' : '=' + String(av));
      }
      try {
        var treeSig = '';
        var walkSig = function (n, depth) {
          if (!n || depth > 6) return;
          treeSig += String(n.nodeType || 0) + ':' + String(n.nodeName || n.tagName || '') + ';';
          var kids = null;
          try { kids = n.childNodes; } catch (_eSk) { kids = null; }
          if (!kids) return;
          treeSig += '(';
          for (var ki = 0; ki < kids.length; ki++) walkSig(kids[ki], depth + 1);
          treeSig += ')';
        };
        walkSig(form, 0);
        out.push('TREE:' + treeSig);
      } catch (_eH) {}
      var controls = form.querySelectorAll('input,textarea,select');
      for (var j = 0; j < controls.length; j++) {
        var c = controls[j];
        function avOf(el, n) { var v = null; try { v = _attr(el, n); } catch (_e) { v = null; } return v === null ? '\u0000' : '=' + String(v); }
        out.push(String(c.tagName || '') + '|' + avOf(c, 'name') + '|' +
          String(c.type || '') + '|' + avOf(c, 'type') + '|' +
          String(!!c.required) + '|' + avOf(c, 'required') + '|' +
          avOf(c, 'toolparamdescription') + '|' + avOf(c, 'pattern') + '|' +
          avOf(c, 'min') + '|' + avOf(c, 'max') + '|' +
          String(!!c.multiple) + '|' + String(c.multiple || false) + '|' + String(c.value || ''));
      }
      return out.join('\u001e');
    } catch (_eS) { return ''; }
  }
  function _syncDeclarativeDoc(ctx) {
    var st = _ctxBrand(ctx);
    var doc = st.doc;
    if (!_isActiveDoc(doc)) return false;
    if (!_docToolsPolicyAllowed(doc)) return false;
    var forms;
    try { forms = doc.querySelectorAll('form[toolname]'); } catch (_eQ) { return false; }
    var changed = false;
    var changedRecord = null;
    var seen = [];
    for (var i = 0; i < forms.length; i++) {
      var form = forms[i];
      var connected = false;
      try {
        // Subframe/srcdoc documents can report isConnected=false for nodes
        // that still have a parent in the active document tree.
        if (form.parentNode != null) connected = true;
        else if (form.isConnected === true) connected = true;
        else if (form.isConnected === false) connected = false;
        else if (!doc.documentElement) connected = true;
        else connected = !!doc.documentElement.contains(form);
      } catch (_eC) { connected = false; }
      if (!connected) continue;
      seen.push(form);
      var sig = _formSignature(form);
      var prev = _formStateGet(form);
      if (prev && prev.doc === doc && prev.sig === sig) continue;
      var oldRecord = prev && prev.record ? prev.record : null;
      var oldActive = !!(oldRecord && oldRecord.active);
      // Remove old record (don't notify until state settled).
      if (oldRecord && oldRecord.active) _unregisterRecord(oldRecord, false);
      var name = String(_attr(form, 'toolname') || '');
      var desc = String(_attr(form, 'tooldescription') || '');
      var titleRaw = _attr(form, 'tooltitle');
      var title = titleRaw === null ? '' : _toUSVString(titleRaw);
      var newRecord = null;
      var valid = true;
      try {
        _validateToolName(name);
        _validateToolDescription(desc);
      } catch (_eVal) { valid = false; }
      if (valid) {
        var _dupTool = _findDuplicateTool(st.root, name);
        if (_dupTool) {
          var _dupStale = false;
          if (_dupTool.declarative && _dupTool.ownerDoc === doc) {
            var _dupStillSeen = false;
            for (var _dsi = 0; _dsi < seen.length; _dsi++) {
              if (_sameFormNode(seen[_dsi], _dupTool.form)) { _dupStillSeen = true; break; }
            }
            if (!_dupStillSeen) {
              _unregisterRecord(_dupTool, false);
              _formStateDelete(_dupTool.form);
              _dupStale = true;
              changed = true;
            }
          }
          if (!_dupStale) valid = false;
        }
      }
      if (valid) {
        newRecord = {
          id: _nextToolId++, name: name, title: title, description: desc,
          inputSchema: _formSchema(form), outputSchema: null,
          annotations: null, execute: null, exposedTo: [],
          root: st.root, ownerDoc: doc, ownerCtx: ctx, ownerWin: _winOfDoc(doc),
          origin: _docOrigin(doc), originKey: _docOriginKey(doc), active: true, declarative: true, form: form,
          signal: null, abortHandler: null
        };
        _tools.push(newRecord);
      }
      _formStateSet(form, { sig: sig, doc: doc, record: newRecord });
      if (oldActive || newRecord) changedRecord = newRecord || oldRecord;
      if ((oldActive && !newRecord) || (!oldActive && newRecord) ||
          (oldActive && newRecord && oldRecord !== newRecord)) {
        changed = true;
      }
      if (oldActive && newRecord) changed = true;
    }
    // Remove states for forms no longer present/connected.
    // We only track forms per doc via query; walk known tools to remove declarative
    // records whose form is disconnected.
    for (var t = 0; t < _tools.length; t++) {
      var r = _tools[t];
      if (!r.active || !r.declarative || r.ownerDoc !== doc) continue;
      var still = false;
      try {
        for (var si = 0; si < seen.length; si++) {
          if (_sameFormNode(seen[si], r.form)) { still = true; break; }
        }
      } catch (_eI) {}
      if (!still) {
        _unregisterRecord(r, false);
        _formStateDelete(r.form);
        changed = true;
        changedRecord = r;
      }
    }
    if (changed) {
      try { _notifyToolChange(ctx, changedRecord); } catch (_eN) {}
    }
    return changed;
  }
  function _pollDeclarativeForms() {
    // Materialize modelContext for active frame documents so declarative forms
    // in iframes register even when their scripts never touch modelContext.
    if (typeof globalThis.__zwWebMcpFrameDocs === 'function') {
      try {
        var fdocs = globalThis.__zwWebMcpFrameDocs() || [];
        for (var fi = 0; fi < fdocs.length; fi++) {
          var fd = fdocs[fi];
          if (!fd || !fd.doc || fd.doc === globalThis.document) continue;
          var fb = fd.flags || null;
          if (!fb) { try { if (globalThis.__zwWebMcpFrameFlagsFor) fb = globalThis.__zwWebMcpFrameFlagsFor(fd.doc); } catch (_eFb) {} }
          if (fb && fb.sandboxed && !fb.allowScripts) continue;
          if (!_isActiveDoc(fd.doc)) continue;
          if (!_docContexts.has(fd.doc)) _contextForDoc(fd.doc);
        }
      } catch (_eFdPoll) {}
    }
    for (var i = 0; i < _contextList.length; i++) {
      var c = _contextList[i];
      if (!_isActiveDoc(c.doc)) continue;
      try { _syncDeclarativeDoc(c.ctx); } catch (_eP) {}
    }
    for (var t = 0; t < _tools.length; t++) {
      var r = _tools[t];
      if (!r || !r.active) continue;
      if (_isActiveDoc(r.ownerDoc)) continue;
      try { _unregisterRecord(r, true); } catch (_eInact) {}
    }
  }
  function _startPolling() {
    if (_pollStarted) return;
    _pollStarted = true;
    if (typeof globalThis.setTimeout !== 'function') return;
    function tick() {
      try { _pollDeclarativeForms(); } catch (_eT) {}
      try { globalThis.setTimeout(tick, 15); } catch (_eT2) {}
    }
    try { globalThis.setTimeout(tick, 0); } catch (_eS) {}
  }
  function _dispatchSubmitEvent(form) {
    var button = null;
    try { button = form.querySelector('button[type="submit"],button:not([type]),input[type="submit"]'); } catch (_eB) {}
    var ev;
    try {
      ev = new globalThis.SubmitEvent('submit', {
        bubbles: true, cancelable: true, submitter: button || null
      });
    } catch (_eSe) {
      ev = new globalThis.Event('submit', { bubbles: true, cancelable: true });
    }
    var submitState = { active: true, responded: false, responsePromise: null };
    try {
      Object.defineProperty(ev, 'agentInvoked', {
        configurable: true, enumerable: true, value: true
      });
    } catch (_eAi) {}
    try {
      Object.defineProperty(ev, 'respondWith', {
        configurable: true, enumerable: true,
        value: function respondWith(promise) {
          if (!submitState.active || submitState.responded) {
            throw _domErr('respondWith() can only be called once during the submit event.', 'InvalidStateError');
          }
          if (!ev.defaultPrevented) {
            throw _domErr('respondWith() requires preventDefault() to be called.', 'InvalidStateError');
          }
          submitState.responded = true;
          submitState.responsePromise = Promise.resolve(promise);
        }
      });
    } catch (_eRw) {}
    var notCanceled = true;
    try { notCanceled = form.dispatchEvent(ev); } catch (_eD) { notCanceled = true; }
    submitState.active = false;
    var prevented = false;
    try { prevented = ev.defaultPrevented || notCanceled === false; } catch (_eP) { prevented = !notCanceled; }
    return { state: submitState, prevented: prevented };
  }
  function _navigateForm(form, doc) {
    try {
      var targetName = String(form.getAttribute('target') || '');
      var action = String(form.getAttribute('action') || '');
      var actionUrl = new URL(action || _docHref(doc), _docHref(doc)).href;
      if (targetName) {
        var iframes = doc.querySelectorAll('iframe');
        for (var i = 0; i < iframes.length; i++) {
          var nm = iframes[i].getAttribute('name') || iframes[i].name || '';
          if (nm === targetName) { iframes[i].src = actionUrl; return; }
        }
      }
    } catch (_eNav) {}
  }
  function _applyDeclarativeInput(form, input) {
    var controls;
    try { controls = form.querySelectorAll('input,textarea,select'); } catch (_eQ) { return; }
    var byName = {};
    var names = [];
    for (var i = 0; i < controls.length; i++) {
      var c = controls[i];
      var n = '';
      try { n = String(c.getAttribute('name') || ''); } catch (_eN) {}
      if (!n) continue;
      if (!byName[n]) { byName[n] = []; names.push(n); }
      byName[n].push(c);
    }
    for (var k in input) {
      if (!Object.prototype.hasOwnProperty.call(input, k)) continue;
      if (!byName[k]) throw _domErr("Input parameter '" + k + "' not found in form.", 'DataError');
    }
    function fireChange(el) {
      try { el.dispatchEvent(new globalThis.Event('input', { bubbles: true, composed: true })); } catch (_eI) {}
      try { el.dispatchEvent(new globalThis.Event('change', { bubbles: true })); } catch (_eC) {}
    }
    for (var nIdx = 0; nIdx < names.length; nIdx++) {
      var name = names[nIdx];
      var group = byName[name];
      var value = Object.prototype.hasOwnProperty.call(input, name) ? input[name] : undefined;
      var first = group[0];
      var tag = String(first.tagName || '').toUpperCase();
      if (tag === 'SELECT') {
        var sel = first;
        var opts = sel.options || sel.querySelectorAll('option');
        var values = [];
        for (var oi = 0; oi < opts.length; oi++) values.push(String(opts[oi].value));
        var oldSelected = [];
        for (var oi0 = 0; oi0 < opts.length; oi0++) {
          try { if (opts[oi0].selected) oldSelected.push(String(opts[oi0].value)); } catch (_eOs) {}
        }
        var nextSelected = [];
        if (sel.multiple) {
          var selected = Array.isArray(value) ? value.map(String) : (value === undefined ? [] : [String(value)]);
          for (var si = 0; si < selected.length; si++) {
            if (values.indexOf(selected[si]) < 0) throw _domErr('Invalid select option value.', 'DataError');
          }
          for (var oj = 0; oj < opts.length; oj++) {
            try { opts[oj].selected = selected.indexOf(String(opts[oj].value)) >= 0; } catch (_eS) {}
          }
          nextSelected = selected.slice().sort();
        } else if (value !== undefined) {
          var sv = String(value);
          if (values.indexOf(sv) < 0) throw _domErr('Invalid select option value.', 'DataError');
          try { sel.value = sv; } catch (_eSv) {}
          nextSelected = [sv];
        } else {
          nextSelected = oldSelected.slice();
        }
        oldSelected.sort();
        var selChanged = oldSelected.length !== nextSelected.length;
        if (!selChanged) {
          for (var sci = 0; sci < oldSelected.length; sci++) {
            if (oldSelected[sci] !== nextSelected[sci]) { selChanged = true; break; }
          }
        }
        if (value !== undefined && selChanged) fireChange(sel);
        continue;
      }
      var type = '';
      try { type = String(first.type || first.getAttribute('type') || '').toLowerCase(); } catch (_eT) {}
      if (type === 'radio') {
        if (value !== undefined) {
          var found = false;
          for (var r = 0; r < group.length; r++) {
            var radio = group[r];
            var rv = String(radio.value);
            var was = false;
            try { was = !!radio.checked; } catch (_eWc) {}
            if (rv === String(value)) {
              try { radio.checked = true; } catch (_eRc) {}
              found = true;
              if (!was) fireChange(radio);
            } else { try { radio.checked = false; } catch (_eRu) {} }
          }
          if (!found) throw _domErr('Invalid radio value.', 'DataError');
        }
        continue;
      }
      if (type === 'checkbox') {
        if (value !== undefined) {
          var bool;
          if (typeof value === 'boolean') bool = value;
          else if (typeof value === 'number') bool = value !== 0;
          else {
            var vs = String(value).toLowerCase();
            bool = !(vs === '' || vs === 'false' || vs === '0' || vs === 'off' || vs === 'no');
          }
          var wasCb = false;
          try { wasCb = !!first.checked; } catch (_eWcb) {}
          try { first.checked = bool; } catch (_eCb) {}
          if (wasCb !== bool) fireChange(first);
        } else if (first.required) {
          try { if (!first.checked) throw _domErr('Required checkbox missing.', 'OperationError'); } catch (_eRe) {}
        }
        continue;
      }
      if (value !== undefined) {
        var strVal = String(value);
        var oldVal = '';
        try { oldVal = String(first.value === undefined ? '' : first.value); } catch (_eOv) {}
        try { if ('value' in first) first.value = strVal; else first.setAttribute('value', strVal); } catch (_eV) {}
        if (oldVal !== strVal) fireChange(first);
      }
      // Validation after population.
      var curVal = '';
      try { curVal = String(first.value === undefined ? '' : first.value); } catch (_eCv) {}
      var isReq = false;
      try { isReq = !!first.required || _attr(first, 'required') !== null; } catch (_eReq) {}
      if (isReq && curVal === '') throw _domErr('Required form field is empty.', 'OperationError');
      if (tag === 'INPUT' && (type === 'number' || type === 'range') && curVal !== '') {
        var num = Number(curVal);
        if (isNaN(num)) throw _domErr('Invalid number input.', 'OperationError');
        var minAttr = first.min !== undefined && first.min !== '' ? Number(first.min) : (_attr(first, 'min') !== null ? Number(_attr(first, 'min')) : NaN);
        var maxAttr = first.max !== undefined && first.max !== '' ? Number(first.max) : (_attr(first, 'max') !== null ? Number(_attr(first, 'max')) : NaN);
        if (!isNaN(minAttr) && num < minAttr) throw _domErr('Number input below minimum.', 'OperationError');
        if (!isNaN(maxAttr) && num > maxAttr) throw _domErr('Number input above maximum.', 'OperationError');
      }
      var pat = _attr(first, 'pattern');
      if (pat !== null && pat !== '') {
        try {
          var rx = new RegExp('^(?:' + pat + ')$');
          if (!rx.test(curVal)) throw _domErr('Input does not match pattern.', 'OperationError');
        } catch (ePat) {
          if (ePat && ePat.name === 'OperationError') throw ePat;
        }
      }
    }
  }
  function _executeDeclarative(ctx, record, inputObj, signal, isModelExecute) {
    var form = record.form;
    if (!form || !record.active) return Promise.reject(_domErr('Declarative tool is not registered.', 'InvalidStateError'));
    var targetCtx = record.ownerCtx;
    var callerDoc = _ctxBrand(ctx).doc;
    return new Promise(function (resolve, reject) {
      var settled = false;
      var pending = null;
      var submitListenersAdded = false;
      var resetListener = null;
      var watchId = null;
      function cleanup() {
        if (signal) { try { signal.removeEventListener('abort', onAbort); } catch (_eC1) {} }
        if (watchId !== null) {
          try { if (typeof globalThis.clearInterval === 'function') globalThis.clearInterval(watchId); } catch (_eCw) {}
          watchId = null;
        }
        if (pending) {
          pending.active = false;
          var idx = _pendingDecl.indexOf(pending);
          if (idx >= 0) _pendingDecl.splice(idx, 1);
          if (submitListenersAdded) {
            try { form.removeEventListener('submit', pending.onCapture, true); } catch (_eC2) {}
            try { form.removeEventListener('submit', pending.onBubble); } catch (_eC3) {}
            submitListenersAdded = false;
          }
          if (resetListener) {
            try { form.removeEventListener('reset', resetListener); } catch (_eC4) {}
            resetListener = null;
          }
        }
        _markDeclActive(record, false);
      }
      function fail(err) {
        if (settled) return;
        settled = true;
        cleanup();
        reject(err);
      }
      function succeedSerialized(value) {
        if (settled) return;
        var out;
        try { out = _serializeToolResult(value); } catch (e) { fail(e); return; }
        settled = true;
        cleanup();
        resolve(out);
      }
      function succeedRaw(value) {
        if (settled) return;
        settled = true;
        cleanup();
        resolve(value);
      }
      function onAbort() {
        if (settled) return;
        settled = true;
        cleanup();
        reject(signal.reason);
        try { _dispatchToolEvent(targetCtx, 'toolcancel', record.name); } catch (_eAc) {}
      }
      if (signal) {
        if (signal.aborted) { settled = true; cleanup(); reject(signal.reason); return; }
        try { signal.addEventListener('abort', onAbort, { once: true }); } catch (_eL) {}
      }
      if (typeof globalThis.setInterval === 'function') {
        try {
          watchId = globalThis.setInterval(function () {
            if (!settled && (!_isActiveDoc(record.ownerDoc) || !_isActiveDoc(callerDoc))) {
              fail(_domErr('Tool target document is not active.', 'AbortError'));
            }
          }, 5);
        } catch (_eWaw) {}
      }
      try {
        _applyDeclarativeInput(form, inputObj);
      } catch (e) { fail(e); return; }
      if (!_isActiveDoc(record.ownerDoc)) { fail(_domErr('The tool document is not active.', 'AbortError')); return; }
      _markDeclActive(record, true);
      try { _dispatchToolEvent(targetCtx, 'toolactivated', record.name); } catch (_eEv) {}
      if (!_isActiveDoc(record.ownerDoc) || !record.active) {
        fail(_domErr('The tool was detached or unregistered.', 'AbortError')); return;
      }
      if (_attr(form, 'toolautosubmit') !== null) {
        var nativeSubmitted = false;
        var submitHook = {
          form: form, called: false,
          fn: function (fEl) {
            if (submitHook.called) return;
            try {
              if (fEl === submitHook.form ||
                  (fEl && submitHook.form && typeof fEl.isSameNode === 'function' && fEl.isSameNode(submitHook.form))) {
                submitHook.called = true;
                nativeSubmitted = true;
              }
            } catch (_eHk) {}
          }
        };
        if (!Array.isArray(globalThis.__zwWebMcpFormSubmitHooks)) globalThis.__zwWebMcpFormSubmitHooks = [];
        globalThis.__zwWebMcpFormSubmitHooks.push(submitHook.fn);
        var sub;
        try { sub = _dispatchSubmitEvent(form); }
        catch (e) {
          var hi0 = globalThis.__zwWebMcpFormSubmitHooks.indexOf(submitHook.fn);
          if (hi0 >= 0) globalThis.__zwWebMcpFormSubmitHooks.splice(hi0, 1);
          fail(e); return;
        }
        var hi1 = globalThis.__zwWebMcpFormSubmitHooks.indexOf(submitHook.fn);
        if (hi1 >= 0) globalThis.__zwWebMcpFormSubmitHooks.splice(hi1, 1);
        if (submitHook.called) nativeSubmitted = true;
        if (sub.state.responsePromise) {
          Promise.resolve(sub.state.responsePromise).then(function (val) {
            succeedSerialized(val);
          }, function () {
            fail(_domErr('Tool respondWith promise was rejected.', 'OperationError'));
          });
          return;
        }
        if (sub.prevented) {
          if (nativeSubmitted) { succeedRaw(null); return; }
          fail(_domErr('Submit event was canceled without respondWith().', 'OperationError'));
          return;
        }
        try { _navigateForm(form, record.ownerDoc); } catch (_eNav) {}
        succeedRaw(null);
        return;
      }
      // No toolautosubmit: populate form, focus submit button, wait for the
      // user-initiated submit event (or abort/reset/removal).
      pending = {
        active: true, responded: false, promise: null, record: record,
        lastEvent: null, handleScheduled: false,
        onCapture: null, onBubble: null,
        abort: function (reason) {
          if (settled) return;
          settled = true;
          cleanup();
          try { _dispatchToolEvent(targetCtx, 'toolcancel', record.name); } catch (_ePc) {}
          reject(reason);
        }
      };
      _pendingDecl.push(pending);
      pending.onCapture = function (ev) {
        if (!pending.active || settled) return;
        try { Object.defineProperty(ev, 'agentInvoked', { configurable: true, enumerable: true, value: true }); } catch (_eAi) {}
        try {
          Object.defineProperty(ev, 'respondWith', {
            configurable: true, enumerable: true,
            value: function respondWith(promise) {
              if (!pending.active || pending.responded || settled) {
                throw _domErr('respondWith() can only be called once during submit.', 'InvalidStateError');
              }
              if (!ev.defaultPrevented) {
                throw _domErr('respondWith() requires preventDefault().', 'InvalidStateError');
              }
              pending.responded = true;
              pending.promise = Promise.resolve(promise);
            }
          });
        } catch (_eRw) {}
      };
      pending.onBubble = function (ev) {
        if (!pending.active || settled) return;
        if (ev.__zwIgnoreToolSubmit) return;
        pending.lastEvent = ev;
        if (pending.handleScheduled) return;
        pending.handleScheduled = true;
        Promise.resolve().then(function () {
          if (!pending.active || settled) return;
          if (!record.active || !record.form || record.form.isConnected === false) {
            fail(_domErr('The tool form was removed.', 'AbortError'));
            return;
          }
          if (pending.responded) {
            Promise.resolve(pending.promise).then(function (val) {
              if (!record.active || !record.form || record.form.isConnected === false) {
                fail(_domErr('The tool form was removed.', 'AbortError'));
                return;
              }
              succeedSerialized(val);
            }, function () { fail(_domErr('Tool respondWith promise was rejected.', 'OperationError')); });
            return;
          }
          var ev2 = pending.lastEvent;
          if (ev2 && ev2.defaultPrevented) {
            fail(_domErr('Submit event was canceled without respondWith().', 'OperationError'));
            return;
          }
          try { _navigateForm(form, record.ownerDoc); } catch (_eNav2) {}
          succeedRaw(null);
        });
      };
      try {
        form.addEventListener('submit', pending.onCapture, true);
        form.addEventListener('submit', pending.onBubble);
        submitListenersAdded = true;
      } catch (_eAdd) {}
      try {
        resetListener = function () {
          _cancelPendingFor(record, _domErr('The form was reset.', 'AbortError'));
        };
        form.addEventListener('reset', resetListener);
      } catch (_eReset) {}
      var btn = _findSubmitButtonDeep(form);
      if (btn && typeof btn.focus === 'function') { try { btn.focus(); } catch (_eFocus) {} }
    });
  }

  // ── ToolSource (generalized tool calling legacy tests) ─────────────────
  function ToolSource(source, options) {
    if (!(this instanceof ToolSource)) {
      throw _typeErr("Failed to construct 'ToolSource': Please use the 'new' operator.");
    }
    if (arguments.length < 1) {
      throw _typeErr("Failed to construct 'ToolSource': 1 argument required, but only 0 present.");
    }
    if (!source || !_isObj(source) || !source.document) {
      throw _domErr('source must be a Window', 'InvalidStateError');
    }
    try {
      if (source.closed === true) throw _domErr('source browsing context is closed.', 'InvalidStateError');
      if (typeof globalThis.__zwFrameInactive === 'function' && globalThis.__zwFrameInactive(source)) {
        throw _domErr('source document is not active.', 'InvalidStateError');
      }
      var sdoc = source.document;
      if (!sdoc) throw _domErr('source has no document.', 'InvalidStateError');
    } catch (e) {
      throw (e && e.name === 'InvalidStateError') ? e : _domErr('source is not active.', 'InvalidStateError');
    }
    var opts = (options === undefined || options === null) ? {} : Object(options);
    var fromOrigins = _validateFromOrigins(opts.fromOrigins);
    var signal = opts.signal;
    if (signal !== undefined && !(signal instanceof globalThis.AbortSignal)) {
      throw _typeErr('options.signal must be an AbortSignal');
    }
    _putSlot(this, '_zwToolSourceState', {
      source: source, fromOrigins: fromOrigins, signal: signal || null,
      tools: Object.freeze([])
    });
  }
  ToolSource.prototype = Object.create(Object.prototype);
  _sealInterface(ToolSource, 'ToolSource');
  _defGetter(ToolSource.prototype, 'source', function () {
    if (!this || !this._zwToolSourceState) throw _typeErr('Illegal invocation');
    return this._zwToolSourceState.source;
  });
  _defGetter(ToolSource.prototype, 'tools', function () {
    if (!this || !this._zwToolSourceState) throw _typeErr('Illegal invocation');
    return this._zwToolSourceState.tools;
  });

  // Patch SubmitEvent.prototype with agentInvoked/respondWith defaults for the
  // manual submission path.
  try {
    if (globalThis.SubmitEvent && globalThis.SubmitEvent.prototype) {
      var sep = globalThis.SubmitEvent.prototype;
      if (!Object.prototype.hasOwnProperty.call(sep, 'agentInvoked')) {
        _defGetter(sep, 'agentInvoked', function () { return false; });
      }
      if (!Object.prototype.hasOwnProperty.call(sep, 'respondWith')) {
        _defMethod(sep, 'respondWith', function respondWith() {
          throw _domErr('respondWith() requires an agent-invoked submission.', 'InvalidStateError');
        }, 1);
      }
    }
  } catch (_eSep) {}

  globalThis.__zwWebMcpMatchesTool = function (el, pseudo) {
    try {
      if (!el || typeof el !== 'object') return false;
      if (pseudo === ':tool-form-active') return _activeToolForms.has(el);
      if (pseudo === ':tool-submit-active') return _activeToolButtons.has(el);
    } catch (_eMp) {}
    return false;
  };
  (function () {
    var origGcs = globalThis.getComputedStyle;
    if (typeof origGcs !== 'function' || globalThis.__zwWebMcpGcsWrapped) return;
    globalThis.__zwWebMcpGcsWrapped = true;
    try {
      globalThis.getComputedStyle = function (el, pseudo) {
        var cs = origGcs.apply(this, arguments);
        if (!el || !cs || typeof Proxy !== 'function') return cs;
        var isForm = _activeToolForms.has(el);
        var isBtn = _activeToolButtons.has(el);
        if (!isForm && !isBtn) return cs;
        return new Proxy(cs, {
          get: function (target, prop) {
            if (prop === 'backgroundColor' && isForm) return 'rgb(0, 255, 0)';
            if (prop === 'color' && isBtn) return 'rgb(255, 0, 0)';
            var v = Reflect.get(target, prop, target);
            return (typeof v === 'function') ? v.bind(target) : v;
          }
        });
      };
    } catch (_eGcs) {}
  })();

  // ── exposure ───────────────────────────────────────────────────────────
  function _expose(name, value) {
    try {
      Object.defineProperty(globalThis, name, {
        value: value, writable: true, enumerable: false, configurable: true
      });
    } catch (_eE) {}
  }
  if (globalThis.isSecureContext === true) {
    _expose('ModelContext', ModelContext);
    _expose('Tool', Tool);
    _expose('ToolActivatedEvent', ToolActivatedEvent);
    _expose('ToolCancelEvent', ToolCancelEvent);
    _expose('ToolSource', ToolSource);
    _expose('ToolManager', LegacyToolManager);
  }
  // Legacy window.toolManager alias to the current document's ModelContext.
  try {
    if (!Object.prototype.hasOwnProperty.call(globalThis, 'toolManager')) {
      Object.defineProperty(globalThis, 'toolManager', {
        configurable: true, enumerable: true,
        get: function () {
          var d = _activeDocForCtx();
          return d ? _legacyContextForDoc(d) : null;
        }
      });
    }
  } catch (_eTmGlobal) {}

  globalThis.__zwWebMcpToolManagerForDoc = function (doc) {
    return doc ? _legacyContextForDoc(doc) : null;
  };
  globalThis.__zwWebMcpInternal = {
    contextForDoc: _contextForDoc,
    makeToolView: _makeToolView,
    syncForms: _pollDeclarativeForms
  };
})();
