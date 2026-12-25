// part79-digital-credentials.js — Digital Credentials API
// DigitalCredential, navigator.credentials.get/create({digital}) validation and
// testdriver virtual wallet automation.
// https://w3c-fedid.github.io/digital-credentials/

(function () {
  'use strict';
  if (globalThis.__zwDigitalCredentialsInternal) return;
  if (globalThis.isSecureContext !== true) return;
  var core = globalThis.__zwCredentialsCore;
  if (!core) return;

  var _DOMExceptionCtor = globalThis.DOMException;
  var _TypeErrorCtor = globalThis.TypeError;
  var _CredentialCtor = core.Credential;
  var _BRAND = {};
  var _wallet = {
    mode: 'idle', protocol: null, data: null, pending: null
  };
  var _supportedProtocols = {
    'org-iso-mdoc': true,
    'openid4vp-v1-unsigned': true,
    'openid4vp-v1-signed': true,
    'openid4vp-v1-multisigned': true,
    'openid4vci': true,
    'openid4vci-v1': true
  };

  function _setFnMeta(fn, name, length) {
    if (name !== undefined) {
      try { Object.defineProperty(fn, 'name', { value: name, configurable: true }); } catch (_e1) {}
    }
    if (length !== undefined) {
      try { Object.defineProperty(fn, 'length', { value: length, configurable: true }); } catch (_e2) {}
    }
    return fn;
  }
  function _defGetter(proto, name, fn) {
    _setFnMeta(fn, 'get ' + name, 0);
    Object.defineProperty(proto, name, { get: fn, enumerable: true, configurable: true });
  }
  function _defMethod(proto, name, fn, length) {
    _setFnMeta(fn, name, length);
    Object.defineProperty(proto, name, { value: fn, writable: true, enumerable: true, configurable: true });
  }
  function _putSlot(obj, key, value) {
    Object.defineProperty(obj, key, { value: value, writable: false, enumerable: false, configurable: false });
  }
  function _hasOwn(obj, key) {
    if (!obj || (typeof obj !== 'object' && typeof obj !== 'function')) return false;
    try { return Object.prototype.hasOwnProperty.call(obj, key); } catch (_e) { return false; }
  }
  function _isObject(v) { return v !== null && (typeof v === 'object' || typeof v === 'function'); }
  function _typeErr(msg) { return new _TypeErrorCtor(String(msg)); }
  function _domErr(msg, name) {
    if (typeof _DOMExceptionCtor === 'function') return new _DOMExceptionCtor(String(msg), String(name));
    var e = new Error(String(msg)); e.name = String(name); return e;
  }
  function _abortValue(signal) {
    try { return core.abortSignalValue(signal); } catch (_eA) { return _domErr('The operation was aborted.', 'AbortError'); }
  }
  function _expose(name, value) {
    try {
      Object.defineProperty(globalThis, name, { value: value, writable: true, enumerable: false, configurable: true });
    } catch (_e) { globalThis[name] = value; }
  }
  function _sealInterface(ctor, name, parentProto, parentCtor) {
    if (parentProto) { try { Object.setPrototypeOf(ctor.prototype, parentProto); } catch (_e1) {} }
    if (parentCtor) { try { Object.setPrototypeOf(ctor, parentCtor); } catch (_e2) {} }
    try { Object.defineProperty(ctor, 'prototype', { value: ctor.prototype, writable: false, enumerable: false, configurable: false }); } catch (_e3) {}
    try { Object.defineProperty(ctor, 'name', { value: name, configurable: true }); } catch (_e4) {}
    if (typeof Symbol === 'function' && Symbol.toStringTag) {
      try { Object.defineProperty(ctor.prototype, Symbol.toStringTag, { value: name, writable: false, enumerable: false, configurable: true }); } catch (_e5) {}
    }
  }
  function _base64urlDecode(str, errName) {
    var s = String(str);
    if (!/^[A-Za-z0-9_-]*={0,2}$/.test(s) || s.replace(/=+$/, '').length % 4 === 1) {
      throw (errName === 'TypeError' ? _typeErr('Invalid base64url.') : _domErr('Invalid base64url.', errName || 'EncodingError'));
    }
    var norm = s.replace(/=+$/, '').replace(/-/g, '+').replace(/_/g, '/');
    while (norm.length % 4) norm += '=';
    var bin;
    try { bin = globalThis.atob(norm); } catch (_eB) { throw (errName === 'TypeError' ? _typeErr('Invalid base64url.') : _domErr('Invalid base64url.', errName || 'EncodingError')); }
    var out = new Uint8Array(bin.length);
    for (var i = 0; i < bin.length; i++) out[i] = bin.charCodeAt(i);
    return out;
  }
  function _decodeJsonBase64Url(text, errName) {
    var bytes = _base64urlDecode(text, errName);
    var str = '';
    try { str = decodeURIComponent(escape(String.fromCharCode.apply(null, bytes))); } catch (_eU8) { throw _typeErr('Invalid JSON payload.'); }
    var value;
    try { value = JSON.parse(str); } catch (_eJson) { throw _typeErr('Invalid JSON payload.'); }
    if (value === null || typeof value !== 'object' || Array.isArray(value)) throw _typeErr('JSON payload must be an object.');
    return value;
  }
  function _cloneJsonValue(v) {
    if (v === null) return null;
    var t = typeof v;
    if (t === 'string' || t === 'number' || t === 'boolean') return v;
    if (t === 'undefined') return undefined;
    if (Array.isArray(v)) {
      var arr = [];
      for (var i = 0; i < v.length; i++) {
        var av = _cloneJsonValue(v[i]);
        arr.push(av === undefined ? null : av);
      }
      return arr;
    }
    if (t === 'object') {
      var out = {};
      for (var k in v) {
        if (!_hasOwn(v, k)) continue;
        var val = v[k];
        if (typeof val === 'function' || typeof val === 'symbol' || typeof val === 'undefined') continue;
        if (_isObject(val) && typeof val.toJSON === 'function') {
          try { val = val.toJSON(); } catch (_eNestedJson) { throw _eNestedJson; }
        }
        out[k] = _cloneJsonValue(val);
      }
      return out;
    }
    return undefined;
  }
  function _serializeRequestData(data) {
    // WebIDL DigitalCredentialRequest data is serialized as JSON with JSON
    // semantics: toJSON is invoked, BigInt/circular values throw TypeError,
    // and a thrown value from toJSON propagates unchanged.
    var json = JSON.stringify(data);
    if (json === undefined) {
      throw _typeErr('The serialized request data is not an object.');
    }
    var value = JSON.parse(json);
    if (value === null || typeof value !== 'object' || Array.isArray(value)) {
      throw _typeErr('The serialized request data is not an object.');
    }
    return value;
  }
  function _validateProtocolData(protocol, data) {
    if (protocol === 'openid4vp-v1-unsigned') {
      if (!_isObject(data) || !_hasOwn(data, 'response_mode') || data.response_mode !== 'dc_api.jwt') {
        throw _typeErr('Invalid unsigned OpenID4VP request.');
      }
    } else if (protocol === 'openid4vp-v1-signed') {
      if (!_isObject(data) || typeof data.request !== 'string') throw _typeErr('Invalid signed OpenID4VP request.');
      var parts = data.request.split('.');
      if (parts.length !== 3 || !parts[0] || !parts[1] || !parts[2]) throw _typeErr('Invalid compact JWS request.');
      var payload = _decodeJsonBase64Url(parts[1], 'TypeError');
      if (!_hasOwn(payload, 'response_mode') || payload.response_mode !== 'dc_api.jwt') {
        throw _typeErr('Invalid OpenID4VP response_mode.');
      }
    } else if (protocol === 'openid4vp-v1-multisigned') {
      if (!_isObject(data) || typeof data.payload !== 'string') throw _typeErr('Invalid multisigned OpenID4VP request.');
      var mpayload = _decodeJsonBase64Url(data.payload, 'TypeError');
      if (!_hasOwn(mpayload, 'response_mode') || mpayload.response_mode !== 'dc_api.jwt') {
        throw _typeErr('Invalid OpenID4VP response_mode.');
      }
    }
  }
  function _parsePolicyAllowList(raw, topOrigin) {
    var out = { allowAll: false, allowSelf: false, origins: [] };
    var v = String(raw || '').replace(/^\s+|\s+$/g, '');
    if (v === '*') { out.allowAll = true; return out; }
    if (!v) return out;
    if (v.charAt(0) === '(' && v.charAt(v.length - 1) === ')') {
      v = v.slice(1, -1).replace(/^\s+|\s+$/g, '');
    }
    var toks = v ? v.split(/\s+/) : [];
    for (var i = 0; i < toks.length; i++) {
      var rawTok = String(toks[i]);
      var low = rawTok.toLowerCase();
      if (low === '*') out.allowAll = true;
      else if (low === 'self') out.allowSelf = true;
      else if (low === 'none') { /* empty */ }
      else {
        var q = rawTok.replace(/^['"]|['"]$/g, '');
        try { if (typeof globalThis.URL === 'function') q = new globalThis.URL(q, topOrigin).origin; } catch (_eDcPolUrl) {}
        if (q) out.origins.push(String(q));
      }
    }
    return out;
  }
  function _topPolicyDirective(feature) {
    try {
      var doc = globalThis.document;
      if (!doc || typeof doc.getElementsByTagName !== 'function') return null;
      var topOrigin = '';
      try { topOrigin = String(globalThis.location && globalThis.location.origin || ''); } catch (_eDcTopO) {}
      var metas = doc.getElementsByTagName('meta');
      for (var i = 0; i < metas.length; i++) {
        var he = '';
        try { he = String(metas[i].getAttribute('http-equiv') || '').toLowerCase(); } catch (_eDcHe) {}
        if (he !== 'permissions-policy') continue;
        var content = '';
        try { content = String(metas[i].getAttribute('content') || ''); } catch (_eDcCt) {}
        if (!content) continue;
        var parts = content.split(',');
        for (var p = 0; p < parts.length; p++) {
          var part = String(parts[p]).replace(/^\s+|\s+$/g, '');
          if (!part) continue;
          var eq = part.indexOf('=');
          if (eq < 0) {
            if (part.toLowerCase() === feature) return { allowAll: false, allowSelf: true, origins: [] };
            continue;
          }
          if (part.slice(0, eq).trim().toLowerCase() !== feature) continue;
          return _parsePolicyAllowList(part.slice(eq + 1).trim(), topOrigin);
        }
      }
    } catch (_eDcTopPolicy) {}
    return null;
  }
  function _policyAllowsOrigin(pol, frameOrigin, sameOrigin) {
    if (!pol) return false;
    if (pol.allowAll) return true;
    if (pol.allowSelf && sameOrigin) return true;
    for (var i = 0; i < pol.origins.length; i++) {
      if (pol.origins[i] === frameOrigin) return true;
    }
    return false;
  }
  function _framePolicyAllows(doc, feature) {
    var frameOrigin = '';
    var topOrigin = '';
    try { frameOrigin = String(core.docOrigin(doc) || ''); } catch (_eDcFo) { frameOrigin = ''; }
    try { topOrigin = String(globalThis.location && globalThis.location.origin || ''); } catch (_eDcTo) { topOrigin = ''; }
    var sameOrigin = !frameOrigin || !topOrigin || frameOrigin === topOrigin;
    var topPol = _topPolicyDirective(feature);
    if (!doc || doc === globalThis.document) {
      if (!topPol) return true;
      return _policyAllowsOrigin(topPol, topOrigin, true);
    }
    if (topPol) {
      return _policyAllowsOrigin(topPol, frameOrigin, sameOrigin);
    }
    var allow = '';
    try {
      if (typeof globalThis.__zwWebMcpFrameAllowFor === 'function') {
        allow = String(globalThis.__zwWebMcpFrameAllowFor(doc) || '');
      }
    } catch (_eDcAllow) { allow = ''; }
    var hasDirective = false;
    var allowAll = false;
    var allowSelf = false;
    var origins = [];
    if (allow) {
      var dirs = allow.split(';');
      for (var di = 0; di < dirs.length; di++) {
        var dir = String(dirs[di]).replace(/^\s+|\s+$/g, '');
        if (!dir) continue;
        var toks = dir.split(/\s+/);
        if (!toks.length || toks[0].toLowerCase() !== feature) continue;
        hasDirective = true;
        if (toks.length === 1) allowAll = true;
        for (var ti = 1; ti < toks.length; ti++) {
          var rawTok = String(toks[ti]);
          var tok = rawTok.toLowerCase();
          if (tok === '*') allowAll = true;
          else if (tok === "'self'") allowSelf = true;
          else if (tok === "'none'") { /* explicit empty allow list */ }
          else {
            var q = rawTok.replace(/^['"]|['"]$/g, '');
            try {
              if (typeof globalThis.URL === 'function') q = new globalThis.URL(q, topOrigin).origin;
            } catch (_eDcUrl) {}
            if (q) origins.push(String(q));
          }
        }
      }
    }
    if (!hasDirective) return sameOrigin;
    if (allowAll) return true;
    if (allowSelf && sameOrigin) return true;
    for (var oi = 0; oi < origins.length; oi++) {
      if (origins[oi] === frameOrigin) return true;
    }
    return false;
  }
  globalThis.__zwFramePolicyAllows = _framePolicyAllows;
  function _hasActivation() {
    try {
      if (typeof globalThis.__zwUserActivationIsActive === 'function') {
        return globalThis.__zwUserActivationIsActive() === true;
      }
    } catch (_eAct0) {}
    try {
      if (globalThis.navigator && globalThis.navigator.userActivation &&
          globalThis.navigator.userActivation.isActive) return true;
    } catch (_eAct) {}
    return false;
  }
  function _consumeActivation() {
    try {
      if (typeof globalThis.__zwConsumeUserActivation === 'function') {
        return globalThis.__zwConsumeUserActivation() === true;
      }
    } catch (_eActC) {}
    return false;
  }
  function _clearPending(reason) {
    var p = _wallet.pending;
    if (!p) return;
    _wallet.pending = null;
    try { if (p.timer !== null) globalThis.clearInterval(p.timer); } catch (_eCt) {}
    try { if (p.signal && p.onAbort) p.signal.removeEventListener('abort', p.onAbort); } catch (_eRa) {}
    try { p.reject(reason); } catch (_eRej) {}
  }
  function _parseDigitalRequests(options, isCreate) {
    if (!_isObject(options) || !_isObject(options.digital)) {
      throw _typeErr("The provided value is not of type 'DigitalCredential" + (isCreate ? 'Creation' : 'Request') + "Options'.");
    }
    var reqs = options.digital.requests;
    if (!Array.isArray(reqs) || reqs.length === 0) {
      throw _typeErr("The provided value is not of type 'sequence<DigitalCredential" + (isCreate ? 'Create' : 'Get') + "Request>'.");
    }
    var out = [];
    for (var i = 0; i < reqs.length; i++) {
      var r = reqs[i];
      if (!_isObject(r)) throw _typeErr('Digital credential request must be an object.');
      if (r.protocol === undefined) throw _typeErr("Failed to read the 'protocol' property: Required member is undefined.");
      if (r.data === undefined) throw _typeErr("Failed to read the 'data' property: Required member is undefined.");
      if (!_isObject(r.data)) throw _typeErr("Failed to read the 'data' property: The provided value is not of type 'object'.");
      var protocol = String(r.protocol);
      if (!Object.prototype.hasOwnProperty.call(_supportedProtocols, protocol)) continue;
      out.push({ protocol: protocol, rawData: r.data, data: null });
    }
    if (out.length === 0) {
      throw _typeErr('No supported digital credential protocol was requested.');
    }
    return out;
  }
  function _serializeRequests(reqs) {
    var out = [];
    for (var i = 0; i < reqs.length; i++) {
      var r = reqs[i];
      var data = _serializeRequestData(r.rawData);
      _validateProtocolData(r.protocol, data);
      out.push({ protocol: r.protocol, data: data });
    }
    return out;
  }
  function _makePublicDigitalCredential(protocol, data) {
    var obj = Object.create(DigitalCredential.prototype);
    var state = {
      protocol: protocol,
      data: data,
      tainted: null
    };
    _putSlot(obj, '_zwDigitalState', state);
    _putSlot(obj, '_zwCredState', { id: protocol || '', type: 'digital' });
    return obj;
  }
  function _settleRequest(doc, reqs, signal) {
    if (signal && signal.aborted) return Promise.reject(_abortValue(signal));
    if (_wallet.pending) {
      if (!core.docFullyActive(_wallet.pending.doc)) {
        _clearPending(_domErr('The requesting document is no longer active.', 'AbortError'));
      } else {
        // Queue the concurrent-request rejection as a task, not a synchronous
        // promise rejection (DOM manipulation task source).
        return new Promise(function (_resolve, reject) {
          globalThis.setTimeout(function () {
            reject(_domErr('A credential request is already pending.', 'NotAllowedError'));
          }, 0);
        });
      }
    }
    if (_wallet.mode === 'decline') {
      return Promise.reject(_domErr('The virtual wallet declined the request.', 'NotAllowedError'));
    }
    if (_wallet.mode === 'respond') {
      var match = null;
      for (var i = 0; i < reqs.length; i++) {
        if (!_wallet.protocol || reqs[i].protocol === _wallet.protocol) { match = reqs[i]; break; }
      }
      if (!match) return Promise.reject(_domErr('No matching protocol in the virtual wallet response.', 'NotAllowedError'));
      if (signal && signal.aborted) return Promise.reject(_abortValue(signal));
      return Promise.resolve(_makePublicDigitalCredential(match.protocol, _cloneJsonValue(_wallet.data)));
    }
    if (_wallet.mode !== 'wait' && _wallet.mode !== 'idle') {
      return Promise.reject(_domErr('No virtual wallet behavior is configured.', 'NotAllowedError'));
    }
    return new Promise(function (resolve, reject) {
      var p = {
        doc: doc, signal: signal, reject: reject, resolve: resolve,
        onAbort: null, timer: null
      };
      function abortPending(reason) {
        if (_wallet.pending !== p) return;
        _clearPending(reason);
      }
      if (signal && typeof signal.addEventListener === 'function') {
        p.onAbort = function () { abortPending(_abortValue(signal)); };
        try { signal.addEventListener('abort', p.onAbort, { once: true }); } catch (_eSig) {}
      }
      var checks = 0;
      p.timer = globalThis.setInterval(function () {
        checks++;
        if (_wallet.pending !== p) return;
        if (signal && signal.aborted) { abortPending(_abortValue(signal)); return; }
        if (!core.docFullyActive(doc)) {
          abortPending(_domErr('The requesting document is no longer active.', 'AbortError'));
          return;
        }
      }, 5);
      _wallet.pending = p;
    });
  }
  function _digitalFlow(options, signal, doc, isCreate) {
    if (core.docIsOpaque(doc)) return Promise.reject(_domErr('Opaque origin is not allowed.', 'SecurityError'));
    if (signal && signal.aborted) return Promise.reject(_abortValue(signal));
    var _policyFeature = isCreate ? 'digital-credentials-create' : 'digital-credentials-get';
    if (!_framePolicyAllows(doc, _policyFeature)) {
      return Promise.reject(_domErr('The feature is not allowed in this document.', 'NotAllowedError'));
    }
    var reqs;
    try { reqs = _parseDigitalRequests(options, isCreate); } catch (eParse) { return Promise.reject(eParse); }
    if (!_hasActivation()) return Promise.reject(_domErr('User activation is required.', 'NotAllowedError'));
    _consumeActivation();
    return Promise.resolve().then(function () {
      return _serializeRequests(reqs);
    }).then(function (serialized) {
      if (signal && signal.aborted) throw _abortValue(signal);
      return _settleRequest(doc, serialized, signal);
    });
  }

  function DigitalCredential(token, state) {
    if (token !== _BRAND || !(this instanceof DigitalCredential)) {
      throw _typeErr("Failed to construct 'DigitalCredential': Illegal constructor.");
    }
    _putSlot(this, '_zwDigitalState', state);
    _putSlot(this, '_zwCredState', { id: state.protocol || '', type: 'digital' });
  }
  _setFnMeta(DigitalCredential, 'DigitalCredential', 0);
  DigitalCredential.prototype = Object.create(_CredentialCtor.prototype);
  try { Object.defineProperty(DigitalCredential.prototype, 'constructor', { value: DigitalCredential, writable: true, enumerable: false, configurable: true }); } catch (_eDc) {}
  function _digitalState(obj) {
    if (!obj || !_hasOwn(obj, '_zwDigitalState')) throw _typeErr('Illegal invocation');
    return obj._zwDigitalState;
  }
  _defGetter(DigitalCredential.prototype, 'protocol', function () {
    return _digitalState(this).protocol;
  });
  _defGetter(DigitalCredential.prototype, 'data', function () {
    return _digitalState(this).data;
  });
  _defMethod(DigitalCredential.prototype, 'toJSON', function toJSON() {
    var st = _digitalState(this);
    return { protocol: st.protocol, data: st.data };
  }, 0);
  _defMethod(DigitalCredential, 'userAgentAllowsProtocol', function userAgentAllowsProtocol(protocol) {
    if (arguments.length < 1) throw _typeErr("Failed to execute 'userAgentAllowsProtocol' on 'DigitalCredential': 1 argument required, but only 0 present.");
    var p = String(protocol);
    if (!/^[a-z0-9]+(?:-[a-z0-9]+)*$/.test(p)) return false;
    return _supportedProtocols[p] === true;
  }, 1);
  _sealInterface(DigitalCredential, 'DigitalCredential', _CredentialCtor.prototype, _CredentialCtor);

  globalThis.__zwDigitalCredentialGet = function (options, signal, doc) {
    return _digitalFlow(options, signal, doc, false);
  };
  globalThis.__zwDigitalCredentialCreate = function (options, signal, doc) {
    return _digitalFlow(options, signal, doc, true);
  };

  globalThis.__zwVirtualWallet = {
    behavior: function () {
      var args = arguments;
      var mode = args.length > 0 ? String(args[0]) : '';
      if (mode === 'clear') {
        _clearPending(_domErr('The virtual wallet was reset.', 'AbortError'));
        _wallet.mode = 'idle';
        _wallet.protocol = null;
        _wallet.data = null;
        return Promise.resolve();
      }
      if (mode === 'wait') {
        _clearPending(_domErr('The virtual wallet was reset.', 'AbortError'));
        _wallet.mode = 'wait';
        _wallet.protocol = null;
        _wallet.data = null;
        return Promise.resolve();
      }
      if (mode === 'decline') {
        _wallet.mode = 'decline';
        _wallet.protocol = null;
        _wallet.data = null;
        return Promise.resolve();
      }
      if (mode === 'respond') {
        _wallet.mode = 'respond';
        _wallet.protocol = args.length > 1 && args[1] !== undefined ? String(args[1]) : null;
        _wallet.data = args.length > 2 ? args[2] : null;
        return Promise.resolve();
      }
      return Promise.reject(_domErr('Unknown virtual wallet behavior.', 'NotSupportedError'));
    }
  };

  _expose('DigitalCredential', DigitalCredential);
  globalThis.__zwDigitalCredentialsInternal = { wallet: _wallet, supportedProtocols: _supportedProtocols };
})();
