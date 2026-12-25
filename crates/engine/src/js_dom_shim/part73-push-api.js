// part73-push-api.js — W3C Push API
// PushManager / PushSubscriptionOptions / PushSubscription /
// Window.pushManager / ServiceWorkerRegistration.pushManager and push service
// delivery into the Service Worker runtime.
// https://w3c.github.io/push-api/

(function () {
  'use strict';
  if (globalThis.__zwPushApiInternal) return;

  var _BRAND = {};
  var _EventCtor = globalThis.Event;
  var _DOMExceptionCtor = globalThis.DOMException;
  var _PUSH_SCOPE_ROOT = '/';
  var _pushStore = Object.create(null);
  var _pushEndpoints = Object.create(null);
  var _nextSubscriptionId = 1;
  // FrozenArray<DOMString>：Object.freeze 下普通数组在非严格调用方（runner worker
  // wrapper 丢失指令序）赋值静默失败，测试要求写入抛 TypeError；用属性访问器承载
  // 第 0 项使冻结数组在严格/非严格上下文均按只读元素拒绝写入，同对象语义不变。
  var _supportedEncodings = [];
  Object.defineProperty(_supportedEncodings, '0', {
    get: function () { return 'aes128gcm'; },
    set: function () { throw _typeErr('supportedContentEncodings is read-only'); },
    enumerable: true,
    configurable: false
  });
  Object.freeze(_supportedEncodings);

  function _setFnMeta(fn, name, length) {
    if (name !== undefined) {
      try { Object.defineProperty(fn, 'name', { value: name, configurable: true }); } catch (_e1) {}
    }
    if (length !== undefined) {
      try { Object.defineProperty(fn, 'length', { value: length, configurable: true }); } catch (_e2) {}
    }
    return fn;
  }
  function _defMethod(proto, name, fn, length) {
    _setFnMeta(fn, name, length);
    Object.defineProperty(proto, name, {
      value: fn, writable: true, enumerable: true, configurable: true
    });
  }
  function _defGetter(proto, name, fn) {
    _setFnMeta(fn, 'get ' + name, 0);
    Object.defineProperty(proto, name, {
      get: fn, enumerable: true, configurable: true
    });
  }
  function _defProp(obj, name, value) {
    try {
      Object.defineProperty(obj, name, {
        value: value, writable: true, enumerable: false, configurable: true
      });
    } catch (_e) { obj[name] = value; }
  }
  function _putSlot(obj, key, value) {
    Object.defineProperty(obj, key, {
      value: value, writable: false, enumerable: false, configurable: false
    });
  }
  function _hasOwn(obj, key) {
    if (!obj || (typeof obj !== 'object' && typeof obj !== 'function')) return false;
    try { return Object.prototype.hasOwnProperty.call(obj, key); } catch (_e) { return false; }
  }
  function _typeErr(msg) { return new (globalThis.TypeError || TypeError)(String(msg)); }
  function _domErr(msg, name) {
    if (typeof _DOMExceptionCtor === 'function') return new _DOMExceptionCtor(String(msg), String(name));
    var e = new Error(String(msg)); e.name = String(name); return e;
  }
  function _isObject(v) { return v !== null && (typeof v === 'object' || typeof v === 'function'); }
  function _sealInterface(ctor, name) {
    Object.defineProperty(ctor, 'prototype', {
      value: ctor.prototype, writable: false, enumerable: false, configurable: false
    });
    try { Object.defineProperty(ctor, 'name', { value: name, configurable: true }); } catch (_e) {}
    if (typeof Symbol === 'function' && Symbol.toStringTag) {
      Object.defineProperty(ctor.prototype, Symbol.toStringTag, {
        value: name, writable: false, enumerable: false, configurable: true
      });
    }
  }
  function _illegalCtor(ctor) {
    if (!new.target || !(this instanceof ctor)) {
      throw _typeErr("Failed to construct '" + ctor.name + "': Illegal constructor.");
    }
  }

  function _encodeBase64Url(bytes) {
    var bin = '';
    for (var i = 0; i < bytes.length; i++) bin += String.fromCharCode(bytes[i]);
    var b64 = '';
    try { b64 = globalThis.btoa(bin); } catch (_e) { b64 = ''; }
    return b64.replace(/\+/g, '-').replace(/\//g, '_').replace(/=+$/, '');
  }
  function _decodeBase64Url(str) {
    var s = String(str);
    if (!/^[A-Za-z0-9_-]*={0,2}$/.test(s) || s.length % 4 === 1) {
      throw _domErr("Failed to execute 'subscribe' on 'PushManager': The provided applicationServerKey is not valid base64url.", 'InvalidCharacterError');
    }
    var norm = s.replace(/-/g, '+').replace(/_/g, '/');
    while (norm.length % 4) norm += '=';
    var bin;
    try { bin = globalThis.atob(norm); } catch (_e) {
      throw _domErr("Failed to execute 'subscribe' on 'PushManager': The provided applicationServerKey is not valid base64url.", 'InvalidCharacterError');
    }
    var out = new Uint8Array(bin.length);
    for (var i = 0; i < bin.length; i++) out[i] = bin.charCodeAt(i);
    return out;
  }
  function _toBufferSourceBytes(value) {
    if (value instanceof ArrayBuffer) return new Uint8Array(value);
    if (globalThis.SharedArrayBuffer && value instanceof globalThis.SharedArrayBuffer) {
      return new Uint8Array(value);
    }
    if (typeof ArrayBuffer !== 'undefined' && ArrayBuffer.isView(value)) {
      return new Uint8Array(value.buffer, value.byteOffset, value.byteLength);
    }
    var tag = Object.prototype.toString.call(value);
    if (tag === '[object ArrayBuffer]') return new Uint8Array(value);
    return null;
  }
  function _copyArrayBuffer(bytes) {
    var buf = new ArrayBuffer(bytes.length);
    var view = new Uint8Array(buf);
    for (var i = 0; i < bytes.length; i++) view[i] = bytes[i];
    return buf;
  }
  function _concatBytes(parts) {
    var total = 0;
    for (var i = 0; i < parts.length; i++) total += parts[i].length;
    var out = new Uint8Array(total);
    var offset = 0;
    for (var j = 0; j < parts.length; j++) {
      out.set(parts[j], offset);
      offset += parts[j].length;
    }
    return out;
  }
  function _utf8Bytes(text) {
    if (typeof globalThis.TextEncoder === 'function') return new globalThis.TextEncoder().encode(String(text));
    var s = unescape(encodeURIComponent(String(text)));
    var out = new Uint8Array(s.length);
    for (var i = 0; i < s.length; i++) out[i] = s.charCodeAt(i);
    return out;
  }
  function _scopeRoot() {
    try {
      if (globalThis.location && globalThis.location.href) {
        return new globalThis.URL(_PUSH_SCOPE_ROOT, globalThis.location.href).href;
      }
    } catch (_e) {}
    return 'https://localhost/';
  }
  function _normalizeScope(raw) {
    var s = raw === undefined || raw === null ? '' : String(raw);
    if (!s) return _scopeRoot();
    try {
      if (globalThis.URL) return new globalThis.URL(s, _scopeRoot()).href;
    } catch (_e) {}
    return s;
  }
  function _registrationScope(registration) {
    var raw = '';
    try { raw = registration.scope; } catch (_e) {}
    if (!raw) {
      try { raw = registration._scope; } catch (_e2) {}
    }
    if (!raw) {
      try {
        if (registration._registration) raw = registration._registration.scope;
      } catch (_e3) {}
    }
    return _normalizeScope(raw);
  }
  function _pushPermissionState() {
    try {
      if (typeof globalThis.__zwPermissionState === 'function') {
        var st = globalThis.__zwPermissionState('push');
        if (st === 'granted' || st === 'denied' || st === 'prompt') return st;
      }
    } catch (_e) {}
    return 'prompt';
  }
  function _notificationPermissionDenied() {
    try {
      if (typeof globalThis.__zwPermissionState === 'function' &&
          globalThis.__zwPermissionState('notifications') === 'denied') {
        return true;
      }
    } catch (_e) {}
    try {
      if (globalThis.Notification && globalThis.Notification.permission === 'denied') return true;
    } catch (_e2) {}
    return false;
  }
  function _makeEndpoint() {
    var id = _nextSubscriptionId++;
    try {
      if (globalThis.location && globalThis.location.href && globalThis.URL) {
        return new globalThis.URL('/__zw_push__/subscription/' + id, globalThis.location.href).href;
      }
    } catch (_e) {}
    return 'https://localhost/__zw_push__/subscription/' + id;
  }

  // ===== PushSubscriptionOptions =====
  function PushSubscriptionOptions(token) {
    if (token !== _BRAND || !(this instanceof PushSubscriptionOptions)) {
      throw _typeErr("Failed to construct 'PushSubscriptionOptions': Illegal constructor.");
    }
  }
  _setFnMeta(PushSubscriptionOptions, 'PushSubscriptionOptions', 0);
  function _optionsState(o) {
    if (!_hasOwn(o, '_zwPushSubscriptionOptionsState')) throw _typeErr('Illegal invocation');
    return o._zwPushSubscriptionOptionsState;
  }
  function _makeOptions(userVisibleOnly, applicationServerKey) {
    var o = new PushSubscriptionOptions(_BRAND);
    _putSlot(o, '_zwPushSubscriptionOptionsState', {
      userVisibleOnly: Boolean(userVisibleOnly),
      applicationServerKey: applicationServerKey === null || applicationServerKey === undefined
        ? null : applicationServerKey
    });
    return o;
  }
  _defGetter(PushSubscriptionOptions.prototype, 'userVisibleOnly', function () {
    return _optionsState(this).userVisibleOnly;
  });
  _defGetter(PushSubscriptionOptions.prototype, 'applicationServerKey', function () {
    return _optionsState(this).applicationServerKey;
  });
  _sealInterface(PushSubscriptionOptions, 'PushSubscriptionOptions');

  // ===== PushSubscription =====
  function PushSubscription(token, record) {
    if (token !== _BRAND || !(this instanceof PushSubscription)) {
      throw _typeErr("Failed to construct 'PushSubscription': Illegal constructor.");
    }
    _putSlot(this, '_zwPushSubscriptionRecord', record);
    _putSlot(this, '_zwPushSubscriptionOptions', _makeOptions(record.userVisibleOnly, record.applicationServerKey));
  }
  _setFnMeta(PushSubscription, 'PushSubscription', 0);
  function _subRecord(o) {
    if (!_hasOwn(o, '_zwPushSubscriptionRecord')) throw _typeErr('Illegal invocation');
    return o._zwPushSubscriptionRecord;
  }
  _defGetter(PushSubscription.prototype, 'endpoint', function () {
    return _subRecord(this).endpoint;
  });
  _defGetter(PushSubscription.prototype, 'expirationTime', function () {
    _subRecord(this);
    return null;
  });
  _defGetter(PushSubscription.prototype, 'options', function () {
    _subRecord(this);
    return this._zwPushSubscriptionOptions;
  });
  _defMethod(PushSubscription.prototype, 'getKey', function getKey(name) {
    var record = _subRecord(this);
    if (arguments.length < 1) {
      throw _typeErr("Failed to execute 'getKey' on 'PushSubscription': 1 argument required, but only 0 present.");
    }
    var keyName = String(name);
    if (keyName !== 'p256dh' && keyName !== 'auth') {
      throw _typeErr("Failed to execute 'getKey' on 'PushSubscription': The provided value '" + keyName + "' is not a valid enum value of type PushEncryptionKeyName.");
    }
    if (record.unsubscribed) return null;
    return _copyArrayBuffer(keyName === 'p256dh' ? record.p256dh : record.auth);
  }, 1);
  _defMethod(PushSubscription.prototype, 'unsubscribe', function unsubscribe() {
    var record;
    try { record = _subRecord(this); } catch (e) { return Promise.reject(e); }
    if (record.unsubscribed) return Promise.resolve(false);
    record.unsubscribed = true;
    if (_pushStore[record.scopeKey] === record) delete _pushStore[record.scopeKey];
    if (record.endpoint && _pushEndpoints[record.endpoint] === record) delete _pushEndpoints[record.endpoint];
    return Promise.resolve(true);
  }, 0);
  _defMethod(PushSubscription.prototype, 'toJSON', function toJSON() {
    var record = _subRecord(this);
    return {
      endpoint: record.endpoint,
      expirationTime: null,
      keys: {
        p256dh: _encodeBase64Url(record.p256dh),
        auth: _encodeBase64Url(record.auth)
      }
    };
  }, 0);
  _sealInterface(PushSubscription, 'PushSubscription');

  // ===== PushManager =====
  function PushManager(token, registration) {
    if (token !== _BRAND || !(this instanceof PushManager)) {
      throw _typeErr("Failed to construct 'PushManager': Illegal constructor.");
    }
    _putSlot(this, '_zwPushManagerRegistration', registration || null);
  }
  _setFnMeta(PushManager, 'PushManager', 0);
  _defGetter(PushManager, 'supportedContentEncodings', function () {
    return _supportedEncodings;
  });
  function _managerScope(o) {
    if (!_hasOwn(o, '_zwPushManagerRegistration')) throw _typeErr('Illegal invocation');
    var reg = o._zwPushManagerRegistration;
    if (!reg) return _scopeRoot();
    return _registrationScope(reg);
  }
  function _parseOptions(options) {
    var opts = options === undefined || options === null ? {} : options;
    if (!_isObject(opts)) opts = {};
    var userVisibleOnly = Boolean(opts.userVisibleOnly);
    var rawKey = opts.applicationServerKey;
    var keyBytes = null;
    if (rawKey !== undefined && rawKey !== null) {
      if (typeof rawKey === 'string') {
        keyBytes = _decodeBase64Url(rawKey);
      } else {
        var copied = _toBufferSourceBytes(rawKey);
        if (!copied) {
          throw _typeErr("Failed to execute 'subscribe' on 'PushManager': applicationServerKey is not a BufferSource or DOMString.");
        }
        keyBytes = new Uint8Array(copied.length);
        keyBytes.set(copied);
      }
      if (keyBytes.length !== 65 || keyBytes[0] !== 0x04) {
        throw _domErr("Failed to execute 'subscribe' on 'PushManager': The provided applicationServerKey is not a valid P-256 public key.", 'InvalidAccessError');
      }
    }
    return {
      userVisibleOnly: userVisibleOnly,
      rawKeyBytes: keyBytes,
      applicationServerKey: keyBytes === null ? null : _copyArrayBuffer(keyBytes)
    };
  }
  async function _createSubscriptionRecord(scope, parsed) {
    if (!globalThis.crypto || !globalThis.crypto.subtle) {
      throw _domErr("Push subscription requires crypto.subtle.", 'NotSupportedError');
    }
    var keys = await globalThis.crypto.subtle.generateKey(
      { name: 'ECDH', namedCurve: 'P-256' }, true, ['deriveBits']);
    var rawPublic = await globalThis.crypto.subtle.exportKey('raw', keys.publicKey);
    var p256dh = new Uint8Array(rawPublic);
    if (p256dh.length !== 65) {
      throw _domErr('Generated ECDH public key has unexpected length.', 'OperationError');
    }
    var auth = new Uint8Array(16);
    globalThis.crypto.getRandomValues(auth);
    var endpoint = _makeEndpoint();
    var record = {
      endpoint: endpoint,
      scope: scope,
      scopeKey: scope,
      userVisibleOnly: parsed.userVisibleOnly,
      applicationServerKey: parsed.applicationServerKey,
      p256dh: p256dh,
      auth: auth,
      privateKey: keys.privateKey,
      unsubscribed: false,
      subscription: null
    };
    record.subscription = new PushSubscription(_BRAND, record);
    _pushStore[scope] = record;
    _pushEndpoints[endpoint] = record;
    return record;
  }
  _defMethod(PushManager.prototype, 'subscribe', function subscribe() {
    var self = this;
    try { if (!_hasOwn(this, '_zwPushManagerRegistration')) throw _typeErr('Illegal invocation'); } catch (e) {
      return Promise.reject(e);
    }
    var parsed;
    try {
      parsed = _parseOptions(arguments.length > 0 ? arguments[0] : undefined);
    } catch (e2) {
      return Promise.reject(e2);
    }
    if (_notificationPermissionDenied()) {
      return Promise.reject(_domErr('Push permission is denied.', 'NotAllowedError'));
    }
    var scope;
    try { scope = _managerScope(self); } catch (e3) { return Promise.reject(e3); }
    var existing = _pushStore[scope];
    if (existing && !existing.unsubscribed) {
      return Promise.resolve(existing.subscription);
    }
    return _createSubscriptionRecord(scope, parsed).then(function (record) {
      return record.subscription;
    });
  }, 0);
  _defMethod(PushManager.prototype, 'getSubscription', function getSubscription() {
    var scope;
    try { scope = _managerScope(this); } catch (e) { return Promise.reject(e); }
    var record = _pushStore[scope];
    if (!record || record.unsubscribed) return Promise.resolve(null);
    return Promise.resolve(record.subscription);
  }, 0);
  _defMethod(PushManager.prototype, 'permissionState', function permissionState() {
    try { _managerScope(this); } catch (e) { return Promise.reject(e); }
    return Promise.resolve(_pushPermissionState());
  }, 0);
  _sealInterface(PushManager, 'PushManager');

  // ===== Secure-context exposure =====
  var _pushWindowManager = null;
  function _exposeSecureSurface() {
    _defProp(globalThis, 'PushManager', PushManager);
    _defProp(globalThis, 'PushSubscriptionOptions', PushSubscriptionOptions);
    _defProp(globalThis, 'PushSubscription', PushSubscription);
    // Window 接口属性在 [Global] globalThis 上挂 own 访问器（不得落 Window.prototype）。
    _defGetter(globalThis, 'pushManager', function () {
      if (this !== undefined && this !== null && this !== globalThis &&
          !(globalThis.Window && this instanceof globalThis.Window)) {
        throw _typeErr('Illegal invocation');
      }
      if (!_pushWindowManager) _pushWindowManager = new PushManager(_BRAND, null);
      return _pushWindowManager;
    });
    if (globalThis.ServiceWorkerRegistration && globalThis.ServiceWorkerRegistration.prototype) {
      _defGetter(globalThis.ServiceWorkerRegistration.prototype, 'pushManager', function () {
        if (!this || !(this instanceof globalThis.ServiceWorkerRegistration)) {
          throw _typeErr('Illegal invocation');
        }
        if (!_hasOwn(this, '_zwPushManager')) {
          _putSlot(this, '_zwPushManager', new PushManager(_BRAND, this));
        }
        return this._zwPushManager;
      });
    }
  }
  if (globalThis.isSecureContext === true) _exposeSecureSurface();

  // ===== Push service fetch interception & ECE decryption =====
  async function _bodyToBytes(body) {
    if (body === undefined || body === null) return null;
    if (typeof body === 'string') return _utf8Bytes(body);
    if (body instanceof ArrayBuffer) return new Uint8Array(body.slice(0));
    if (typeof ArrayBuffer !== 'undefined' && ArrayBuffer.isView(body)) {
      var copy = new Uint8Array(body.byteLength);
      copy.set(new Uint8Array(body.buffer, body.byteOffset, body.byteLength));
      return copy;
    }
    if (typeof body.arrayBuffer === 'function') {
      return new Uint8Array(await body.arrayBuffer());
    }
    return _utf8Bytes(String(body));
  }
  async function _hkdf(saltBytes, ikmBytes, infoBytes, length) {
    var key = await globalThis.crypto.subtle.importKey(
      'raw', ikmBytes, { name: 'HKDF' }, false, ['deriveBits']);
    var bits = await globalThis.crypto.subtle.deriveBits(
      { name: 'HKDF', hash: 'SHA-256', salt: saltBytes, info: infoBytes },
      key, length * 8);
    return new Uint8Array(bits);
  }
  async function _eceDecrypt(record, bodyBytes) {
    if (!globalThis.crypto || !globalThis.crypto.subtle) {
      throw new Error('crypto.subtle unavailable');
    }
    if (bodyBytes.length < 22) throw new Error('invalid aes128gcm payload');
    var salt = bodyBytes.slice(0, 16);
    var idLen = bodyBytes[20];
    if (bodyBytes.length < 21 + idLen) throw new Error('invalid aes128gcm header');
    var keyId = bodyBytes.slice(21, 21 + idLen);
    var ciphertext = bodyBytes.slice(21 + idLen);
    var serverPublic = await globalThis.crypto.subtle.importKey(
      'raw', keyId, { name: 'ECDH', namedCurve: 'P-256' }, true, []);
    var sharedBits = await globalThis.crypto.subtle.deriveBits(
      { name: 'ECDH', public: serverPublic }, record.privateKey, 256);
    var keyInfo = _concatBytes([
      _utf8Bytes('WebPush: info\0'),
      record.p256dh,
      keyId
    ]);
    var ikm = await _hkdf(record.auth, new Uint8Array(sharedBits), keyInfo, 32);
    var cek = await _hkdf(salt, ikm, _utf8Bytes('Content-Encoding: aes128gcm\0'), 16);
    var nonce = await _hkdf(salt, ikm, _utf8Bytes('Content-Encoding: nonce\0'), 12);
    var aesKey = await globalThis.crypto.subtle.importKey(
      'raw', cek, { name: 'AES-GCM' }, false, ['decrypt']);
    var plainBuffer = await globalThis.crypto.subtle.decrypt(
      { name: 'AES-GCM', iv: nonce, tagLength: 128 }, aesKey, ciphertext);
    var plain = new Uint8Array(plainBuffer);
    var end = plain.length;
    while (end > 0 && plain[end - 1] === 0) end--;
    if (end > 0 && (plain[end - 1] === 2 || plain[end - 1] === 1)) end--;
    return plain.slice(0, end);
  }
  function _dispatchPushToWorker(record, bytes) {
    if (typeof globalThis.__zw_sw_push !== 'function') return false;
    var dataArg = bytes === null ? '__zw_null__' : Array.prototype.join.call(bytes, ',');
    try {
      globalThis.__zw_sw_push(record.scope, dataArg);
      return true;
    } catch (_e) {
      return false;
    }
  }
  var _originalFetch = globalThis.fetch;
  if (typeof _originalFetch === 'function' && globalThis.isSecureContext === true) {
    var _pushAwareFetch = function fetch(input, init) {
      var endpoint = '';
      try {
        if (input && typeof input === 'object' && typeof input.url === 'string') {
          endpoint = input.url;
        } else {
          var base = globalThis.location && globalThis.location.href;
          endpoint = base && globalThis.URL
            ? new globalThis.URL(String(input), base).href : String(input);
        }
      } catch (_eUrl) {
        endpoint = '';
      }
      var record = endpoint ? _pushEndpoints[endpoint] : null;
      if (!record) return _originalFetch.apply(this, arguments);
      var self = this;
      var initObj = init && typeof init === 'object' ? init : {};
      var body = initObj.body;
      if (body === undefined && input && typeof input === 'object' && typeof input.arrayBuffer === 'function') {
        return Promise.resolve().then(function () {
          return input.clone().arrayBuffer().then(function (buf) {
            var view = new Uint8Array(buf);
            return view.length ? view : new Uint8Array(0);
          }, function () { return null; });
        }).then(function (bytes) {
          return _finishPushFetch(record, bytes, self, arguments);
        });
      }
      return _bodyToBytes(body).then(function (bytes) {
        return _finishPushFetch(record, bytes, self);
      });
    };
    _setFnMeta(_pushAwareFetch, 'fetch', 1);
    try { Object.defineProperty(_pushAwareFetch, 'length', { value: 1, configurable: true }); } catch (_eLen) {}
    globalThis.fetch = _pushAwareFetch;
  }
  function _finishPushFetch(record, bytes, thisArg) {
    var work = bytes === null ? Promise.resolve(null) : _eceDecrypt(record, bytes);
    return work.then(function (plain) {
      _dispatchPushToWorker(record, plain);
      if (typeof globalThis.Response === 'function') {
        try {
          return new globalThis.Response(null, { status: 201, statusText: 'Created' });
        } catch (_eResp) {
          try { return new globalThis.Response('', { status: 201 }); } catch (_eResp2) {}
        }
      }
      return { ok: true, status: 201, statusText: 'Created' };
    });
  }

  function _attachWorkerContext(wctx) {
    if (!wctx) return;
    if (globalThis.isSecureContext === true) {
      var names = ['PushManager', 'PushSubscriptionOptions', 'PushSubscription'];
      for (var i = 0; i < names.length; i++) {
        var nm = names[i];
        if (wctx[nm] === undefined && globalThis[nm] !== undefined) {
          try {
            Object.defineProperty(wctx, nm, {
              value: globalThis[nm], writable: true, enumerable: false, configurable: true
            });
          } catch (_eAttach) {}
        }
      }
    }
  }

  globalThis.__zwPushApiInternal = {
    attachWorkerContext: _attachWorkerContext
  };
})();
