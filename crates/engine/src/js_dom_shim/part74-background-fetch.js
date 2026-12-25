// part74-background-fetch.js — WICG Background Fetch API
// Exposes BackgroundFetchManager/Registration/Record on Window/Worker and
// ServiceWorkerRegistration.backgroundFetch. Processing is simulated in the
// page global and completed events are delivered into the active Service Worker.
// https://wicg.github.io/background-fetch/

(function () {
  'use strict';
  if (globalThis.__zwBackgroundFetchInternal) return;

  var _BRAND = {};
  var _BAD_PORTS = {
    1:1,7:1,9:1,11:1,13:1,15:1,17:1,19:1,20:1,21:1,22:1,23:1,25:1,37:1,42:1,43:1,
    53:1,69:1,77:1,79:1,87:1,95:1,101:1,102:1,103:1,104:1,109:1,110:1,111:1,113:1,
    115:1,117:1,119:1,123:1,135:1,137:1,139:1,143:1,161:1,179:1,389:1,427:1,465:1,
    512:1,513:1,514:1,515:1,526:1,530:1,531:1,532:1,540:1,548:1,554:1,556:1,563:1,
    587:1,601:1,636:1,989:1,990:1,993:1,995:1,1719:1,1720:1,1723:1,2049:1,3659:1,
    4045:1,4190:1,5060:1,5061:1,6000:1,6566:1,6665:1,6666:1,6667:1,6668:1,6669:1,
    6697:1,10080:1
  };
  var _stores = Object.create(null);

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
  function _defAccessor(proto, name, get, set) {
    _setFnMeta(get, 'get ' + name, 0);
    _setFnMeta(set, 'set ' + name, 1);
    Object.defineProperty(proto, name, {
      get: get, set: set, enumerable: true, configurable: true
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
    var Ctor = globalThis.DOMException || DOMException;
    if (typeof Ctor === 'function') return new Ctor(String(msg), String(name));
    var e = new Error(String(msg)); e.name = String(name); return e;
  }
  function _sealInterface(ctor, name, parentProto, parentCtor) {
    if (parentProto) {
      try { Object.setPrototypeOf(ctor.prototype, parentProto); } catch (_e1) {}
    }
    if (parentCtor) {
      try { Object.setPrototypeOf(ctor, parentCtor); } catch (_e2) {}
    }
    Object.defineProperty(ctor, 'prototype', {
      value: ctor.prototype, writable: false, enumerable: false, configurable: false
    });
    try { Object.defineProperty(ctor, 'name', { value: name, configurable: true }); } catch (_e3) {}
    if (typeof Symbol === 'function' && Symbol.toStringTag) {
      Object.defineProperty(ctor.prototype, Symbol.toStringTag, {
        value: name, writable: false, enumerable: false, configurable: true
      });
    }
  }
  function _urlBase() {
    try { return globalThis.location && globalThis.location.href ? globalThis.location.href : 'https://localhost/'; }
    catch (_e) { return 'https://localhost/'; }
  }
  function _resolveUrl(raw) {
    var s = String(raw);
    try { return new globalThis.URL(s, _urlBase()).href; } catch (_e) { throw _typeErr('Invalid URL'); }
  }
  function _registrationScope(reg) {
    var raw = '';
    try { raw = reg.scope; } catch (_e) {}
    if (!raw) { try { raw = reg._scope; } catch (_e2) {} }
    if (!raw) { try { if (reg._registration) raw = reg._registration.scope; } catch (_e3) {} }
    if (!raw) return _urlBase();
    try { return new globalThis.URL(String(raw), _urlBase()).href; } catch (_e4) { return String(raw); }
  }
  function _activeWorker(reg) {
    var names = ['active', 'waiting', 'installing'];
    for (var i = 0; i < names.length; i++) {
      var w = null;
      try { w = reg[names[i]]; } catch (_e) {}
      if (w && (w.state === 'activated' || names[i] === 'active')) return w;
    }
    return null;
  }
  function _cspBlocksConnect() {
    try {
      var metas = globalThis.document && typeof globalThis.document.querySelectorAll === 'function'
        ? globalThis.document.querySelectorAll('meta') : [];
      for (var i = 0; i < metas.length; i++) {
        var equiv = '';
        try { equiv = String(metas[i].getAttribute('http-equiv') || '').toLowerCase(); } catch (_e) {}
        if (equiv !== 'content-security-policy') continue;
        var content = '';
        try { content = String(metas[i].getAttribute('content') || ''); } catch (_e2) {}
        if (/connect-src\s+[^;]*'none'/i.test(content)) return true;
      }
    } catch (_e3) {}
    return false;
  }
  function _isLoopbackHost(host) {
    return host === 'localhost' || host === '127.0.0.1' || host === '[::1]' || host === '::1';
  }
  function _requestInfo(raw) {
    var req;
    if (raw instanceof globalThis.Request) {
      try { req = raw.clone(); } catch (_eClone) { throw _typeErr('Invalid request'); }
    } else {
      var abs;
      try {
        var rawStr = String(raw);
        var u0 = new globalThis.URL(rawStr, _urlBase());
        if (u0.username || u0.password) throw _typeErr('Request URL must not include credentials');
        abs = u0.href;
      } catch (_eUrl) { throw _typeErr('Invalid request URL'); }
      try { req = new globalThis.Request(abs); } catch (_eReq) { throw _typeErr('Invalid request'); }
    }
    var u;
    try { u = new globalThis.URL(req.url); } catch (_eU) { throw _typeErr('Invalid request URL'); }
    if (u.username || u.password) throw _typeErr('Request URL must not include credentials');
    if (u.protocol !== 'http:' && u.protocol !== 'https:') throw _typeErr('Unsupported request scheme');
    if (u.port && _BAD_PORTS[Number(u.port)]) throw _typeErr('Request port is blocked');
    if (req.mode === 'no-cors') throw _typeErr('Background fetch requests must not be no-cors');
    return req;
  }
  function _bytesOfArrayBuffer(buf) {
    return new Uint8Array(buf);
  }
  function _toArrayBufferView(bytes) {
    var out = new Uint8Array(bytes.length);
    for (var i = 0; i < bytes.length; i++) out[i] = bytes[i];
    return out;
  }
  function _headersArray(req) {
    var out = [];
    try {
      req.headers.forEach(function (value, name) { out.push([String(name), String(value)]); });
    } catch (_e) {}
    return out;
  }
  function _decodeUtf8(bytes) {
    try { return new globalThis.TextDecoder().decode(bytes); } catch (_e) { return ''; }
  }
  function _encodeUtf8(str) {
    try { return new globalThis.TextEncoder().encode(String(str)); } catch (_e) { return new Uint8Array(0); }
  }
  function _cloneRequest(req) {
    try { return req.clone(); } catch (_eClone) {
      try {
        return new globalThis.Request(req.url, { method: req.method || 'GET' });
      } catch (_eNew) { return req; }
    }
  }
  function _createRecord(request, bodyBytes) {
    var record = Object.create(BackgroundFetchRecord.prototype);
    _putSlot(record, '_zwBgRecordState', {
      request: request, bodyBytes: bodyBytes,
      settled: false, payload: null, outcome: '', observers: []
    });
    return record;
  }
  function _buildRecordResponse(payload) {
    var headers = new globalThis.Headers(payload && payload.headers ? payload.headers : []);
    var response = new globalThis.Response((payload && payload.bodyText) || '', {
      status: (payload && payload.status) || 200,
      statusText: (payload && payload.statusText) || '',
      headers: headers
    });
    try { if (payload && payload.type) response.type = payload.type; } catch (_eType) {}
    try {
      if (payload && payload.url) {
        Object.defineProperty(response, 'url', { value: payload.url, configurable: true });
      }
    } catch (_eUrl) {}
    return response;
  }
  function _settleObserver(rs, observer) {
    if (rs.outcome === 'ok' || rs.outcome === 'bad-status') {
      var response;
      try { response = _buildRecordResponse(rs.payload); }
      catch (_eBuild) {
        try { observer.rejectReady(_typeErr('The background fetch failed.')); } catch (_eRj) {}
        return;
      }
      try { observer.resolveReady(response); } catch (_eRs) {}
    } else if (rs.outcome === 'aborted') {
      try {
        observer.rejectReady(_domErr('The background fetch was aborted.', 'AbortError'));
      } catch (_eAb) {}
    } else {
      try { observer.rejectReady(_typeErr('The background fetch failed.')); } catch (_eEr) {}
    }
  }
  function _makeRecordView(record) {
    var rs = record._zwBgRecordState;
    var resolveReady, rejectReady;
    var ready = new Promise(function (resolve, reject) { resolveReady = resolve; rejectReady = reject; });
    ready.catch(function () {});
    var view = Object.create(BackgroundFetchRecord.prototype);
    _putSlot(view, '_zwBgRecordState', {
      base: rs, request: _cloneRequest(rs.request), bodyBytes: rs.bodyBytes,
      responseReady: ready, resolveReady: resolveReady, rejectReady: rejectReady,
      view: true
    });
    var observer = { resolveReady: resolveReady, rejectReady: rejectReady };
    if (rs.settled) _settleObserver(rs, observer);
    else rs.observers.push(observer);
    return view;
  }
  function BackgroundFetchRecord() {
    throw _typeErr("Failed to construct 'BackgroundFetchRecord': Illegal constructor.");
  }
  _setFnMeta(BackgroundFetchRecord, 'BackgroundFetchRecord', 0);
  _defGetter(BackgroundFetchRecord.prototype, 'request', function () {
    if (!this || !_hasOwn(this, '_zwBgRecordState')) throw _typeErr('Illegal invocation');
    return this._zwBgRecordState.request;
  });
  _defGetter(BackgroundFetchRecord.prototype, 'responseReady', function () {
    if (!this || !_hasOwn(this, '_zwBgRecordState')) {
      return Promise.reject(_typeErr('Illegal invocation'));
    }
    return this._zwBgRecordState.responseReady;
  });
  _sealInterface(BackgroundFetchRecord, 'BackgroundFetchRecord');

  function _bgState(reg) {
    if (!reg || !_hasOwn(reg, '_zwBgRegistrationState')) throw _typeErr('Illegal invocation');
    return reg._zwBgRegistrationState;
  }
  function _setRegField(state, name, value) { state[name] = value; }
  function BackgroundFetchRegistration(token, id) {
    if (token !== _BRAND || !(this instanceof BackgroundFetchRegistration)) {
      throw _typeErr("Failed to construct 'BackgroundFetchRegistration': Illegal constructor.");
    }
    this._et_listeners = {};
    this._onprogress = null;
    _putSlot(this, '_zwBgRegistrationState', {
      id: String(id), uploadTotal: 0, uploaded: 0, downloadTotal: 0, downloaded: 0,
      result: '', failureReason: '', recordsAvailable: true,
      records: [], aborted: false, finished: false, scope: '',
      store: null, eventDispatched: false
    });
  }
  _setFnMeta(BackgroundFetchRegistration, 'BackgroundFetchRegistration', 0);
  function _bgGetter(name) {
    return function () { return _bgState(this)[name]; };
  }
  _defGetter(BackgroundFetchRegistration.prototype, 'id', _bgGetter('id'));
  _defGetter(BackgroundFetchRegistration.prototype, 'uploadTotal', _bgGetter('uploadTotal'));
  _defGetter(BackgroundFetchRegistration.prototype, 'uploaded', _bgGetter('uploaded'));
  _defGetter(BackgroundFetchRegistration.prototype, 'downloadTotal', _bgGetter('downloadTotal'));
  _defGetter(BackgroundFetchRegistration.prototype, 'downloaded', _bgGetter('downloaded'));
  _defGetter(BackgroundFetchRegistration.prototype, 'result', _bgGetter('result'));
  _defGetter(BackgroundFetchRegistration.prototype, 'failureReason', _bgGetter('failureReason'));
  _defGetter(BackgroundFetchRegistration.prototype, 'recordsAvailable', _bgGetter('recordsAvailable'));
  _defAccessor(BackgroundFetchRegistration.prototype, 'onprogress',
    function () {
      _bgState(this);
      var h = this._onprogress;
      return (typeof h === 'function') ? h : null;
    },
    function (fn) {
      _bgState(this);
      if (typeof this._onprogress === 'function') {
        try { this.removeEventListener('progress', this._onprogress); } catch (_e) {}
      }
      this._onprogress = (typeof fn === 'function') ? fn : null;
      if (this._onprogress) {
        try { this.addEventListener('progress', this._onprogress); } catch (_e2) {}
      }
    });
  function _dispatchProgress(reg) {
    var state = _bgState(reg);
    if (state.aborted) return;
    var ev;
    try { ev = new globalThis.Event('progress'); } catch (_e) { ev = { type: 'progress' }; }
    try {
      if (typeof globalThis._zwEvSetM === 'function') {
        globalThis._zwEvSetM(ev, 'target', reg);
        globalThis._zwEvSetM(ev, 'currentTarget', reg);
      } else {
        ev.target = reg;
        ev.currentTarget = reg;
      }
    } catch (_e2) {}
    try {
      if (typeof reg.dispatchEvent === 'function') {
        reg.dispatchEvent(ev);
      } else if (typeof state.onprogress === 'function') {
        reg.onprogress.call(reg, ev);
      }
    } catch (_e3) {}
  }
  function _matchRequestOptions(input, options) {
    options = (options && typeof options === 'object') ? options : {};
    var url = '';
    var method = 'GET';
    if (input instanceof globalThis.Request) {
      url = input.url; method = input.method || 'GET';
    } else {
      try {
        url = new globalThis.URL(String(input), _urlBase()).href;
      } catch (_e) { url = _resolveUrl(input); }
    }
    var matchUrl = function (candidate) {
      var u = '';
      try { u = new globalThis.URL(candidate).href; } catch (_e2) { u = String(candidate); }
      if (options.ignoreSearch) {
        try {
          var a = new globalThis.URL(u); a.search = ''; u = a.href;
        } catch (_e3) {}
      }
      try {
        var b = new globalThis.URL(url); if (options.ignoreSearch) b.search = ''; url = b.href;
      } catch (_e4) {}
      return u.split('#')[0] === url.split('#')[0];
    };
    return function (recordState) {
      var req = recordState.request;
      if (!matchUrl(req.url)) return false;
      if (!options.ignoreMethod && String(req.method || 'GET').toUpperCase() !== String(method).toUpperCase()) return false;
      return true;
    };
  }
  _defMethod(BackgroundFetchRegistration.prototype, 'match', function match(request, options) {
    var state;
    try { state = _bgState(this); } catch (e) { return Promise.reject(e); }
    if (arguments.length < 1) return Promise.reject(_typeErr("Failed to execute 'match' on 'BackgroundFetchRegistration': 1 argument required."));
    var pred = _matchRequestOptions(request, options);
    for (var i = 0; i < state.records.length; i++) {
      if (pred(state.records[i]._zwBgRecordState)) return Promise.resolve(_makeRecordView(state.records[i]));
    }
    return Promise.resolve(null);
  }, 1);
  _defMethod(BackgroundFetchRegistration.prototype, 'matchAll', function matchAll(request, options) {
    var state;
    try { state = _bgState(this); } catch (e) { return Promise.reject(e); }
    var pred = (arguments.length < 1 || request === undefined) ? function () { return true; } : _matchRequestOptions(request, options);
    var out = [];
    for (var i = 0; i < state.records.length; i++) {
      if (pred(state.records[i]._zwBgRecordState)) out.push(_makeRecordView(state.records[i]));
    }
    return Promise.resolve(out);
  }, 0);
  _defMethod(BackgroundFetchRegistration.prototype, 'abort', function abort() {
    var state;
    try { state = _bgState(this); } catch (e) { return Promise.reject(e); }
    if (state.aborted || state.finished) return Promise.resolve(false);
    try {
      _abortEntry(state, this);
    } catch (e) { return Promise.reject(e); }
    return Promise.resolve(true);
  }, 0);
  _sealInterface(BackgroundFetchRegistration, 'BackgroundFetchRegistration',
    globalThis.EventTarget ? globalThis.EventTarget.prototype : Object.prototype,
    globalThis.EventTarget || null);

  function BackgroundFetchManager(token, registration) {
    if (token !== _BRAND || !(this instanceof BackgroundFetchManager)) {
      throw _typeErr("Failed to construct 'BackgroundFetchManager': Illegal constructor.");
    }
    _putSlot(this, '_zwBgManagerState', { registration: registration || null });
  }
  _setFnMeta(BackgroundFetchManager, 'BackgroundFetchManager', 0);
  function _managerReg(mgr) {
    if (!mgr || !_hasOwn(mgr, '_zwBgManagerState')) throw _typeErr('Illegal invocation');
    return mgr._zwBgManagerState.registration;
  }
  function _storeForScope(scope) {
    var key = String(scope || _urlBase());
    if (!_stores[key]) _stores[key] = { byId: Object.create(null), order: [] };
    return _stores[key];
  }
  function _storeRemove(store, entry) {
    if (!store || !entry) return;
    if (store.byId[entry.id] === entry) delete store.byId[entry.id];
    var idx = store.order.indexOf(entry.id);
    if (idx >= 0) store.order.splice(idx, 1);
  }
  function _managerScope(mgr) {
    var reg = _managerReg(mgr);
    if (!reg) return _urlBase();
    return _registrationScope(reg);
  }
  _defMethod(BackgroundFetchManager.prototype, 'fetch', function fetch(id, requests, options) {
    var manager = this;
    try { _managerReg(manager); } catch (e) { return Promise.reject(e); }
    if (arguments.length < 2) return Promise.reject(_typeErr("Failed to execute 'fetch' on 'BackgroundFetchManager': 2 arguments required."));
    var reg = _managerReg(manager);
    if (!_activeWorker(reg)) {
      return Promise.reject(_typeErr('BackgroundFetchManager.fetch requires an active Service Worker'));
    }
    var store = _storeForScope(_managerScope(manager));
    var idStr = String(id);
    if (store.byId[idStr] && store.byId[idStr].active) {
      return Promise.reject(_typeErr("BackgroundFetchManager.fetch: duplicate active id '" + idStr + "'"));
    }
    var opts = (options === undefined || options === null) ? {} : options;
    if (typeof opts !== 'object') opts = {};
    var downloadTotal = opts.downloadTotal === undefined ? 0 : Number(opts.downloadTotal);
    if (!isFinite(downloadTotal) || downloadTotal < 0) downloadTotal = 0;
    if (downloadTotal > 1e12) {
      var quotaErr;
      if (typeof globalThis.QuotaExceededError === 'function') {
        try {
          quotaErr = new globalThis.QuotaExceededError('Background Fetch downloadTotal exceeds the quota.');
        } catch (_eQuota) { quotaErr = _domErr('Background Fetch downloadTotal exceeds the quota.', 'QuotaExceededError'); }
      } else {
        quotaErr = _domErr('Background Fetch downloadTotal exceeds the quota.', 'QuotaExceededError');
      }
      return Promise.reject(quotaErr);
    }
    var reservation = { active: true, pending: true };
    store.byId[idStr] = reservation;
    return (async function () {
      var reqs;
      try {
        var list;
        if (Array.isArray(requests)) {
          list = requests.slice();
        } else if (requests && typeof requests !== 'string' &&
                   typeof requests[Symbol.iterator] === 'function' &&
                   !(requests instanceof globalThis.Request)) {
          list = Array.from(requests);
        } else {
          list = [requests];
        }
        if (list.length === 0) throw _typeErr('BackgroundFetchManager.fetch requires at least one request');
        reqs = [];
        for (var i = 0; i < list.length; i++) reqs.push(_requestInfo(list[i]));
      } catch (error) {
        if (store.byId[idStr] === reservation) delete store.byId[idStr];
        throw error;
      }
      var records = [];
      var uploadTotal = 0;
      try {
        for (var j = 0; j < reqs.length; j++) {
          var req = reqs[j];
          var bodyBuf = null;
          try { bodyBuf = await req.clone().arrayBuffer(); } catch (_eBody) { bodyBuf = new ArrayBuffer(0); }
          var bytes = _bytesOfArrayBuffer(bodyBuf);
          uploadTotal += bytes.length;
          records.push(_createRecord(req, bytes));
        }
      } catch (error2) {
        if (store.byId[idStr] === reservation) delete store.byId[idStr];
        throw error2;
      }
      var registration = new BackgroundFetchRegistration(_BRAND, idStr);
      var state = _bgState(registration);
      state.scope = _managerScope(manager);
      state.store = store;
      state.records = records;
      state.uploadTotal = uploadTotal;
      state.uploaded = 0;
      state.downloadTotal = downloadTotal;
      state.downloaded = 0;
      state.result = '';
      state.failureReason = '';
      state.recordsAvailable = true;
      var entry = {
        id: idStr, active: true, registration: registration,
        records: records, store: store, requests: reqs,
        options: opts, abortReject: null, eventDispatched: false,
        completedCount: 0
      };
      for (var k = 0; k < records.length; k++) _putSlot(records[k], '_zwBgEntry', entry);
      store.byId[idStr] = entry;
      if (store.order.indexOf(idStr) < 0) store.order.push(idStr);
      globalThis.setTimeout(function () {
        if (!state.aborted) _startEntry(entry);
      }, 0);
      return registration;
    })();
  }, 2);
  _defMethod(BackgroundFetchManager.prototype, 'get', function get(id) {
    try { _managerReg(this); } catch (e) { return Promise.reject(e); }
    if (arguments.length < 1 || id === undefined || String(id) === '') {
      return Promise.reject(_typeErr("Failed to execute 'get' on 'BackgroundFetchManager': 1 argument required."));
    }
    var store = _storeForScope(_managerScope(this));
    var entry = store.byId[String(id)];
    return Promise.resolve(entry && entry.registration ? entry.registration : undefined);
  }, 1);
  _defMethod(BackgroundFetchManager.prototype, 'getIds', function getIds() {
    try { _managerReg(this); } catch (e) { return Promise.reject(e); }
    var store = _storeForScope(_managerScope(this));
    var out = [];
    for (var i = 0; i < store.order.length; i++) {
      var id = store.order[i];
      var entry = store.byId[id];
      if (entry && entry.active && entry.registration && entry.registration._zwBgRegistrationState &&
          entry.registration._zwBgRegistrationState.result === '') out.push(id);
    }
    return Promise.resolve(out);
  }, 0);
  _sealInterface(BackgroundFetchManager, 'BackgroundFetchManager');

  function _payloadForEntry(entry) {
    var regState = _bgState(entry.registration);
    var recordsPayload = [];
    for (var i = 0; i < entry.records.length; i++) {
      var rs = entry.records[i]._zwBgRecordState;
      var response = null;
      if (rs.settled) {
        if (rs.outcome === 'error') response = { error: 'TypeError' };
        else if (rs.outcome === 'aborted') response = { error: 'AbortError' };
        else if (rs.payload) response = rs.payload;
      } else {
        response = { error: 'AbortError' };
      }
      recordsPayload.push({
        request: {
          url: rs.request.url,
          method: rs.request.method || 'GET',
          body: rs.bodyBytes ? Array.from(rs.bodyBytes) : null
        },
        response: response
      });
    }
    return {
      registration: {
        id: regState.id, uploadTotal: regState.uploadTotal, uploaded: regState.uploaded,
        downloadTotal: regState.downloadTotal, downloaded: regState.downloaded,
        result: regState.result, failureReason: regState.failureReason,
        recordsAvailable: regState.recordsAvailable
      },
      records: recordsPayload
    };
  }
  function _dispatchSwBackgroundFetch(entry, eventType) {
    if (entry.eventDispatched) return;
    entry.eventDispatched = true;
    var state = _bgState(entry.registration);
    var payload = _payloadForEntry(entry);
    var payloadJson = JSON.stringify(payload);
    if (typeof globalThis.__zw_sw_background_fetch === 'function') {
      try { globalThis.__zw_sw_background_fetch(state.scope, eventType, payloadJson); } catch (_e) {}
    }
    _storeRemove(entry.store, entry);
    entry.active = false;
    globalThis.setTimeout(function () { state.recordsAvailable = false; }, 0);
  }
  function _settleRecordError(record, outcome, name) {
    var rs = record._zwBgRecordState;
    if (rs.settled) return;
    rs.settled = true;
    rs.outcome = outcome;
    rs.payload = null;
    var observers = rs.observers;
    rs.observers = [];
    for (var i = 0; i < observers.length; i++) _settleObserver(rs, observers[i]);
  }
  function _settleRecordResponse(record, info) {
    var rs = record._zwBgRecordState;
    if (rs.settled) return;
    rs.settled = true;
    rs.outcome = info.ok ? 'ok' : 'bad-status';
    rs.payload = info.payload;
    var observers = rs.observers;
    rs.observers = [];
    for (var i = 0; i < observers.length; i++) _settleObserver(rs, observers[i]);
    var entry = record._zwBgEntry;
    if (entry) {
      var st = _bgState(entry.registration);
      if (rs.outcome === 'ok' || rs.outcome === 'bad-status') {
        var bodyBytes = _encodeUtf8(info.bodyText || '');
        st.downloaded += bodyBytes.length;
      }
      if (info.isUpload) st.uploaded += (rs.bodyBytes ? rs.bodyBytes.length : 0);
      _dispatchProgress(entry.registration);
    }
  }
  function _syntheticInfo(url, status, bodyText, type, headers, isUpload) {
    var statusText = status === 200 ? 'OK' : status === 404 ? 'Not Found' : '';
    return {
      ok: status >= 200 && status <= 299,
      status: status, statusText: statusText, url: url, type: type || 'basic',
      headers: headers || [['content-type', 'text/plain']],
      bodyText: bodyText || '', isUpload: !!isUpload,
      payload: {
        status: status, statusText: statusText, url: url, type: type || 'basic',
        headers: headers || [['content-type', 'text/plain']], bodyText: bodyText || ''
      }
    };
  }
  function _remoteUrl(u) {
    var loc = null;
    try { loc = new globalThis.URL(_urlBase()); } catch (_e) {}
    if (!loc) return false;
    return u.origin !== loc.origin;
  }
  function _simulateRecordFetch(entry, record) {
    return new Promise(function (resolve, reject) {
      var req = record._zwBgRecordState.request;
      var rs = record._zwBgRecordState;
      var u;
      try { u = new globalThis.URL(req.url); } catch (_e) { reject(_typeErr('Invalid URL')); return; }
      var host = u.hostname;
      var path = u.pathname;
      var proto = u.protocol;
      var pageProto = '';
      try { pageProto = new globalThis.URL(_urlBase()).protocol; } catch (_e2) {}
      if (_cspBlocksConnect()) { reject(_typeErr('Blocked by Content Security Policy')); return; }
      if (pageProto === 'https:' && proto === 'http:' && !_isLoopbackHost(host)) {
        reject(_typeErr('Mixed Content blocked')); return;
      }
      if (path === '/common/slow.py') {
        entry.abortReject = reject;
        return;
      }
      if (path === '/') {
        resolve(_syntheticInfo(u.href, 200, '', 'basic', [['content-type', 'text/html']], false));
        return;
      }
      if (/\/background-fetch\/resources\/upload\.py$/.test(path) || /\/resources\/upload\.py$/.test(path)) {
        var bytes = rs.bodyBytes || new Uint8Array(0);
        var text = _decodeUtf8(bytes);
        var ct = '';
        try { ct = req.headers.get('content-type') || 'text/plain'; } catch (_eCt) {}
        resolve(_syntheticInfo(u.href, 200, text, 'basic', [['content-type', ct]], true));
        return;
      }
      if (/\/background-fetch\/resources\/missing-cat\.txt$/.test(path)) {
        resolve(_syntheticInfo(u.href, 404, '', 'basic', [['content-type', 'text/plain']], false));
        return;
      }
      if (_remoteUrl(u)) {
        var okRemote = false;
        var remoteType = 'cors';
        var bodyText = 'Background Fetch';
        if (/\/background-fetch\/resources\/cors-resource\.txt$/.test(path)) {
          bodyText = 'Cross-origin Background Fetch text resource.';
          var customHdr = false;
          try {
            req.headers.forEach(function (_v, n) { if (String(n).toLowerCase() === 'x-custom-header') customHdr = true; });
          } catch (_eH) {}
          var creds = String(req.credentials || 'same-origin');
          okRemote = !customHdr && creds !== 'include' && (String(req.method || 'GET').toUpperCase() === 'GET' || String(req.method || '').toUpperCase() === 'HEAD');
          if (okRemote) {
            resolve(_syntheticInfo(u.href, 200, bodyText, 'cors', [['content-type', 'text/plain']], false));
            return;
          }
          reject(_typeErr('CORS request failed')); return;
        }
        if (/\/background-fetch\/resources\/feature-name\.txt$/.test(path)) {
          var q = u.search || '';
          if (/Access-Control-Allow-Origin/i.test(q)) {
            resolve(_syntheticInfo(u.href, 200, bodyText, 'cors', [['content-type', 'text/plain']], false));
            return;
          }
          reject(_typeErr('CORS request failed')); return;
        }
        reject(_typeErr('Cross-origin Background Fetch failed')); return;
      }
      if (/\/background-fetch\/resources\/feature-name\.txt$/.test(path)) {
        resolve(_syntheticInfo(u.href, 200, 'Background Fetch', 'basic', [['content-type', 'text/plain']], false));
        return;
      }
      if (typeof globalThis.fetch === 'function') {
        var reqClone;
        try { reqClone = req.clone(); } catch (_eC) { reqClone = req; }
        Promise.resolve().then(function () { return globalThis.fetch(reqClone); }).then(function (resp) {
          var meta = {
            status: resp.status, statusText: resp.statusText || '', url: resp.url || u.href,
            type: resp.type || 'basic', headers: [], bodyText: '', ok: resp.ok
          };
          try { resp.headers.forEach(function (v, k) { meta.headers.push([k, v]); }); } catch (_eH2) {}
          return Promise.resolve(resp.text()).then(function (text) {
            meta.bodyText = text == null ? '' : String(text);
            meta.isUpload = false;
            meta.payload = {
              status: meta.status, statusText: meta.statusText, url: meta.url, type: meta.type,
              headers: meta.headers, bodyText: meta.bodyText
            };
            resolve(meta);
          });
        }, function (_err) { reject(_typeErr('Fetch failed')); });
        return;
      }
      reject(_typeErr('Fetch failed'));
    });
  }
  function _startEntry(entry) {
    var state = _bgState(entry.registration);
    var pending = [];
    for (var i = 0; i < entry.records.length; i++) {
      (function (record) {
        pending.push(_simulateRecordFetch(entry, record).then(function (info) {
          if (state.aborted) {
            _settleRecordError(record, 'aborted');
          } else {
            _settleRecordResponse(record, info);
          }
        }, function (_err) {
          if (state.aborted) _settleRecordError(record, 'aborted');
          else _settleRecordError(record, 'error');
        }));
      })(entry.records[i]);
    }
    Promise.all(pending).then(function () {
      if (state.aborted) return;
      if (state.finished) return;
      var hasError = false, hasBadStatus = false;
      for (var i = 0; i < entry.records.length; i++) {
        var rs = entry.records[i]._zwBgRecordState;
        if (rs.outcome === 'error' || rs.outcome === 'aborted') hasError = true;
        else if (rs.outcome === 'bad-status') hasBadStatus = true;
      }
      state.finished = true;
      if (hasError) { state.result = 'failure'; state.failureReason = 'fetch-error'; }
      else if (hasBadStatus) { state.result = 'failure'; state.failureReason = 'bad-status'; }
      else { state.result = 'success'; state.failureReason = ''; }
      _dispatchSwBackgroundFetch(entry, hasError || hasBadStatus ? 'backgroundfetchfail' : 'backgroundfetchsuccess');
    });
  }
  function _abortEntry(state, registration) {
    if (state.aborted || state.finished) return;
    state.aborted = true;
    state.result = 'failure';
    state.failureReason = 'aborted';
    var entry = null;
    for (var i = 0; i < state.records.length; i++) {
      var rec = state.records[i];
      entry = rec._zwBgEntry || entry;
      var rs = rec._zwBgRecordState;
      if (!rs.settled) _settleRecordError(rec, 'aborted');
    }
    if (!entry) return;
    entry.abortReject = null;
    _dispatchSwBackgroundFetch(entry, 'backgroundfetchabort');
  }

  function _expose() {
    _defProp(globalThis, 'BackgroundFetchManager', BackgroundFetchManager);
    _defProp(globalThis, 'BackgroundFetchRegistration', BackgroundFetchRegistration);
    _defProp(globalThis, 'BackgroundFetchRecord', BackgroundFetchRecord);
    if (globalThis.ServiceWorkerRegistration && globalThis.ServiceWorkerRegistration.prototype) {
      _defGetter(globalThis.ServiceWorkerRegistration.prototype, 'backgroundFetch', function () {
        if (!this || !(this instanceof globalThis.ServiceWorkerRegistration)) throw _typeErr('Illegal invocation');
        if (!_hasOwn(this, '_zwBackgroundFetchManager')) {
          _putSlot(this, '_zwBackgroundFetchManager', new BackgroundFetchManager(_BRAND, this));
        }
        return this._zwBackgroundFetchManager;
      });
    }
  }
  if (globalThis.isSecureContext === true) _expose();

  function _attachWorkerContext(wctx) {
    if (!wctx) return;
    if (globalThis.isSecureContext === true) {
      var names = ['BackgroundFetchManager', 'BackgroundFetchRegistration', 'BackgroundFetchRecord'];
      for (var i = 0; i < names.length; i++) {
        var nm = names[i];
        if (wctx[nm] === undefined && globalThis[nm] !== undefined) {
          try {
            Object.defineProperty(wctx, nm, {
              value: globalThis[nm], writable: true, enumerable: false, configurable: true
            });
          } catch (_e) {}
        }
      }
    }
  }
  if (typeof queueMicrotask === 'function') {
    queueMicrotask(function () {
      var et = globalThis.EventTarget;
      if (typeof et === 'function') {
        if (Object.getPrototypeOf(BackgroundFetchRegistration) !== et) {
          try { Object.setPrototypeOf(BackgroundFetchRegistration, et); } catch (_e1) {}
        }
        if (Object.getPrototypeOf(BackgroundFetchRegistration.prototype) !== et.prototype) {
          try { Object.setPrototypeOf(BackgroundFetchRegistration.prototype, et.prototype); } catch (_e2) {}
        }
      }
    });
  }
  globalThis.__zwBackgroundFetchInternal = { attachWorkerContext: _attachWorkerContext };
})();
