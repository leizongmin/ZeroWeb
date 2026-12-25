// part70-presentation-api.js — W3C Presentation API (Controlling User Agent)
// Exposes Navigator.presentation, Presentation, PresentationRequest and the
// related EventTarget/Event interfaces + sandboxing gate.
// https://w3c.github.io/presentation-api/

(function () {
  'use strict';
  if (globalThis.__zwPresentationApiInternal) return;
  if (globalThis.isSecureContext !== true) return;
  if (typeof globalThis.Event !== 'function' || typeof globalThis.EventTarget !== 'function') return;

  var EventCtor = globalThis.Event;
  var EventTargetCtor = globalThis.EventTarget;
  var DOMExceptionCtor = globalThis.DOMException;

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
  function _defEventHandler(proto, propName, check) {
    var slot = '_zwOn_' + propName;
    var type = propName.slice(2);
    _defAccessor(proto, propName,
      function () {
        check.call(this);
        var h = this[slot];
        return (typeof h === 'function') ? h : null;
      },
      function (v) {
        check.call(this);
        var prev = this[slot];
        if (typeof prev === 'function' && typeof this.removeEventListener === 'function') {
          try { this.removeEventListener(type, prev); } catch (_eRm) {}
        }
        if (typeof v === 'function') {
          this[slot] = v;
          if (typeof this.addEventListener === 'function') {
            try { this.addEventListener(type, v); } catch (_eAdd) {}
          }
        } else {
          this[slot] = null;
        }
      });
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
  function _expose(name, value) {
    try {
      Object.defineProperty(globalThis, name, {
        value: value, writable: true, enumerable: false, configurable: true
      });
    } catch (_e) { globalThis[name] = value; }
  }
  function _typeErr(msg) { return new (globalThis.TypeError || TypeError)(String(msg)); }
  function _domErr(msg, name) {
    if (typeof DOMExceptionCtor === 'function') return new DOMExceptionCtor(String(msg), String(name));
    var e = new Error(String(msg)); e.name = String(name); return e;
  }
  function _isObject(v) { return v !== null && (typeof v === 'object' || typeof v === 'function'); }
  function _initEventTarget(target) {
    if (typeof EventTargetCtor === 'function') {
      try { EventTargetCtor.call(target); } catch (_e) {}
    }
    if (!target._et_listeners) target._et_listeners = {};
  }
  function _initEvent(target, type, init) {
    if (typeof EventCtor === 'function') {
      try { EventCtor.call(target, String(type), init); return; } catch (_e) {}
    }
    target.type = String(type);
    target.bubbles = Boolean(init && init.bubbles);
    target.cancelable = Boolean(init && init.cancelable);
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
  function _docBase() {
    try {
      if (globalThis.document && globalThis.document.baseURI) return String(globalThis.document.baseURI);
    } catch (_e1) {}
    try {
      if (globalThis.location && globalThis.location.href) return String(globalThis.location.href);
    } catch (_e2) {}
    return 'https://localhost/';
  }
  function _parseURL(raw, base) {
    if (typeof globalThis.URL !== 'function') return null;
    try { return new globalThis.URL(String(raw), base); } catch (_e) { return null; }
  }
  function _hasUserActivation() {
    try {
      if (globalThis.navigator && globalThis.navigator.userActivation &&
          globalThis.navigator.userActivation.isActive === true) {
        return true;
      }
    } catch (_e) {}
    return false;
  }

  // ===== Presentation =====
  function Presentation() {
    throw _typeErr("Failed to construct 'Presentation': Illegal constructor.");
  }
  _setFnMeta(Presentation, 'Presentation', 0);
  function _presentationState(o) {
    if (!_hasOwn(o, '_zwPresentationState')) throw _typeErr('Illegal invocation');
    return o._zwPresentationState;
  }
  _defAccessor(Presentation.prototype, 'defaultRequest',
    function () {
      return _presentationState(this).defaultRequest;
    },
    function (value) {
      var st = _presentationState(this);
      if (value === null || value === undefined) {
        st.defaultRequest = null;
        return;
      }
      if (!_hasOwn(value, '_zwPresentationRequestState')) {
        throw _typeErr("Failed to set the 'defaultRequest' property on 'Presentation': Failed to convert value to 'PresentationRequest'.");
      }
      st.defaultRequest = value;
    });
  _defGetter(Presentation.prototype, 'receiver', function () {
    var st = _presentationState(this);
    return st.receiver || null;
  });
  _sealInterface(Presentation, 'Presentation');

  function _makePresentation() {
    var obj = Object.create(Presentation.prototype);
    _putSlot(obj, '_zwPresentationState', { defaultRequest: null, receiver: null });
    return obj;
  }

  // ===== PresentationConnectionAvailableEvent =====
  function PresentationConnectionAvailableEvent(type, eventInitDict) {
    if (!(this instanceof PresentationConnectionAvailableEvent)) {
      throw _typeErr("Failed to construct 'PresentationConnectionAvailableEvent': Please use the 'new' operator.");
    }
    if (arguments.length < 2) {
      throw _typeErr("Failed to construct 'PresentationConnectionAvailableEvent': 2 arguments required.");
    }
    if (!_isObject(eventInitDict)) {
      throw _typeErr("Failed to construct 'PresentationConnectionAvailableEvent': parameter 2 is not of type 'PresentationConnectionAvailableEventInit'.");
    }
    var conn = eventInitDict.connection;
    if (conn === undefined || conn === null) {
      throw _typeErr("Failed to construct 'PresentationConnectionAvailableEvent': Required member connection is undefined.");
    }
    if (!_hasOwn(conn, '_zwPresentationConnectionState')) {
      throw _typeErr("Failed to construct 'PresentationConnectionAvailableEvent': Failed to read the 'connection' property: not a PresentationConnection.");
    }
    _initEvent(this, String(type), eventInitDict);
    _putSlot(this, '_zwPCAEState', { connection: conn });
  }
  _setFnMeta(PresentationConnectionAvailableEvent, 'PresentationConnectionAvailableEvent', 2);
  _defGetter(PresentationConnectionAvailableEvent.prototype, 'connection', function () {
    if (!_hasOwn(this, '_zwPCAEState')) throw _typeErr('Illegal invocation');
    return this._zwPCAEState.connection;
  });
  _sealInterface(PresentationConnectionAvailableEvent, 'PresentationConnectionAvailableEvent',
    EventCtor.prototype, EventCtor);

  // ===== PresentationConnectionCloseEvent =====
  var _CLOSE_REASONS = { error: true, closed: true, wentaway: true };
  function PresentationConnectionCloseEvent(type, eventInitDict) {
    if (!(this instanceof PresentationConnectionCloseEvent)) {
      throw _typeErr("Failed to construct 'PresentationConnectionCloseEvent': Please use the 'new' operator.");
    }
    if (arguments.length < 2) {
      throw _typeErr("Failed to construct 'PresentationConnectionCloseEvent': 2 arguments required.");
    }
    if (!_isObject(eventInitDict)) {
      throw _typeErr("Failed to construct 'PresentationConnectionCloseEvent': parameter 2 is not of type 'PresentationConnectionCloseEventInit'.");
    }
    var rawReason = eventInitDict.reason;
    if (rawReason === undefined || rawReason === null) {
      throw _typeErr("Failed to construct 'PresentationConnectionCloseEvent': Required member reason is undefined.");
    }
    var reason = String(rawReason);
    if (!Object.prototype.hasOwnProperty.call(_CLOSE_REASONS, reason)) {
      throw _typeErr("Failed to construct 'PresentationConnectionCloseEvent': The provided value '" + reason + "' is not a valid enum value of type PresentationConnectionCloseReason.");
    }
    var message = eventInitDict.message === undefined ? '' : String(eventInitDict.message);
    _initEvent(this, String(type), eventInitDict);
    _putSlot(this, '_zwPCCEState', { reason: reason, message: message });
  }
  _setFnMeta(PresentationConnectionCloseEvent, 'PresentationConnectionCloseEvent', 2);
  _defGetter(PresentationConnectionCloseEvent.prototype, 'reason', function () {
    if (!_hasOwn(this, '_zwPCCEState')) throw _typeErr('Illegal invocation');
    return this._zwPCCEState.reason;
  });
  _defGetter(PresentationConnectionCloseEvent.prototype, 'message', function () {
    if (!_hasOwn(this, '_zwPCCEState')) throw _typeErr('Illegal invocation');
    return this._zwPCCEState.message;
  });
  _sealInterface(PresentationConnectionCloseEvent, 'PresentationConnectionCloseEvent',
    EventCtor.prototype, EventCtor);

  // ===== PresentationAvailability =====
  function PresentationAvailability() {
    throw _typeErr("Failed to construct 'PresentationAvailability': Illegal constructor.");
  }
  _setFnMeta(PresentationAvailability, 'PresentationAvailability', 0);
  function _availabilityState(o) {
    if (!_hasOwn(o, '_zwPresentationAvailabilityState')) throw _typeErr('Illegal invocation');
    return o._zwPresentationAvailabilityState;
  }
  _defGetter(PresentationAvailability.prototype, 'value', function () {
    return Boolean(_availabilityState(this).value);
  });
  _defEventHandler(PresentationAvailability.prototype, 'onchange', function () {
    _availabilityState(this);
  });
  _sealInterface(PresentationAvailability, 'PresentationAvailability',
    EventTargetCtor.prototype, EventTargetCtor);
  function _makeAvailability(value) {
    var obj = Object.create(PresentationAvailability.prototype);
    _initEventTarget(obj);
    _putSlot(obj, '_zwPresentationAvailabilityState', { value: Boolean(value) });
    return obj;
  }

  // ===== PresentationConnection =====
  function PresentationConnection() {
    throw _typeErr("Failed to construct 'PresentationConnection': Illegal constructor.");
  }
  _setFnMeta(PresentationConnection, 'PresentationConnection', 0);
  function _connectionState(o) {
    if (!_hasOwn(o, '_zwPresentationConnectionState')) throw _typeErr('Illegal invocation');
    return o._zwPresentationConnectionState;
  }
  _defGetter(PresentationConnection.prototype, 'id', function () {
    return _connectionState(this).id;
  });
  _defGetter(PresentationConnection.prototype, 'url', function () {
    return _connectionState(this).url;
  });
  _defGetter(PresentationConnection.prototype, 'state', function () {
    return _connectionState(this).state;
  });
  _defAccessor(PresentationConnection.prototype, 'binaryType',
    function () { return _connectionState(this).binaryType; },
    function (v) {
      var st = _connectionState(this);
      var mode = String(v);
      if (mode !== 'blob' && mode !== 'arraybuffer') {
        throw _typeErr("Failed to set the 'binaryType' property on 'PresentationConnection': The provided value '" + mode + "' is not a valid enum value of type BinaryType.");
      }
      st.binaryType = mode;
    });
  _defMethod(PresentationConnection.prototype, 'close', function close() {
    var st = _connectionState(this);
    if (st.state === 'closed' || st.state === 'terminated') return undefined;
    st.state = 'closed';
    return undefined;
  }, 0);
  _defMethod(PresentationConnection.prototype, 'terminate', function terminate() {
    var st = _connectionState(this);
    st.state = 'terminated';
    return undefined;
  }, 0);
  _defMethod(PresentationConnection.prototype, 'send', function send(message) {
    var st = _connectionState(this);
    if (arguments.length < 1) throw _typeErr("Failed to execute 'send' on 'PresentationConnection': 1 argument required.");
    var kind = 'string';
    if (typeof message === 'string') kind = 'string';
    else if (typeof Blob === 'function' && message instanceof Blob) kind = 'blob';
    else if (typeof ArrayBuffer === 'function' && message instanceof ArrayBuffer) kind = 'arraybuffer';
    else if (typeof ArrayBuffer === 'function' && ArrayBuffer.isView &&
             ArrayBuffer.isView(message)) kind = 'view';
    else throw _typeErr("Failed to execute 'send' on 'PresentationConnection': parameter 1 is not of type 'DOMString' or 'Blob' or 'ArrayBuffer' or 'ArrayBufferView'.");
    if (st.state !== 'connected') {
     	st.state = st.state;
    }
    if (!Array.isArray(st.sent)) st.sent = [];
    st.sent.push({ kind: kind, value: message });
    return undefined;
  }, 1);
  _defEventHandler(PresentationConnection.prototype, 'onconnect', function () { _connectionState(this); });
  _defEventHandler(PresentationConnection.prototype, 'onclose', function () { _connectionState(this); });
  _defEventHandler(PresentationConnection.prototype, 'onterminate', function () { _connectionState(this); });
  _defEventHandler(PresentationConnection.prototype, 'onmessage', function () { _connectionState(this); });
  _sealInterface(PresentationConnection, 'PresentationConnection',
    EventTargetCtor.prototype, EventTargetCtor);

  // ===== PresentationRequest =====
  var _SUPPORTED_SCHEMES = { 'http:': true, 'https:': true, 'cast:': true };
  function PresentationRequest(urls) {
    if (!(this instanceof PresentationRequest)) {
      throw _typeErr("Failed to construct 'PresentationRequest': Please use the 'new' operator.");
    }
    if (arguments.length < 1) {
      throw _typeErr("Failed to construct 'PresentationRequest': 1 argument required, but only 0 present.");
    }
    var rawList;
    if (typeof urls === 'string') {
      rawList = [urls];
    } else {
      var isSeq = false;
      if (Array.isArray(urls)) {
        isSeq = true;
        rawList = urls.slice();
      } else if (urls !== null && typeof urls === 'object') {
        var iterFn = null;
        try { iterFn = urls[Symbol.iterator]; } catch (_eIt) { iterFn = null; }
        if (typeof iterFn === 'function') {
          isSeq = true;
          rawList = [];
          var it = iterFn.call(urls);
          var step;
          while (!(step = it.next()).done) rawList.push(step.value);
        }
      }
      if (!isSeq) {
        throw _typeErr("Failed to construct 'PresentationRequest': parameter 1 is not of type 'USVString' or 'sequence<USVString>'.");
      }
    }
    if (rawList.length === 0) {
      throw _domErr("Failed to construct 'PresentationRequest': No presentation URLs were provided.", 'NotSupportedError');
    }
    var base = _docBase();
    var accepted = [];
    for (var i = 0; i < rawList.length; i++) {
      var raw = String(rawList[i]);
      var parsed = _parseURL(raw, base);
      if (!parsed) {
        throw _domErr("Failed to construct 'PresentationRequest': Failed to parse presentation URL '" + raw + "'.", 'SyntaxError');
      }
      var protocol = String(parsed.protocol || '').toLowerCase();
      if (protocol === 'http:' && globalThis.isSecureContext === true) {
        throw _domErr("Failed to construct 'PresentationRequest': The presentation URL '" + raw + "' is not authenticated.", 'SecurityError');
      }
      if (!Object.prototype.hasOwnProperty.call(_SUPPORTED_SCHEMES, protocol)) {
        continue;
      }
      accepted.push(String(parsed.href || raw));
    }
    if (accepted.length === 0) {
      throw _domErr("Failed to construct 'PresentationRequest': No supported presentation URL was provided.", 'NotSupportedError');
    }
    _initEventTarget(this);
    _putSlot(this, '_zwPresentationRequestState', {
      urls: accepted,
      availability: null,
      availabilityPromise: null
    });
  }
  _setFnMeta(PresentationRequest, 'PresentationRequest', 1);
  function _requestState(o) {
    if (!_hasOwn(o, '_zwPresentationRequestState')) throw _typeErr('Illegal invocation');
    return o._zwPresentationRequestState;
  }
  _defEventHandler(PresentationRequest.prototype, 'onconnectionavailable', function () {
    _requestState(this);
  });
  _defMethod(PresentationRequest.prototype, 'start', function start() {
    var st;
    try { st = _requestState(this); } catch (e) { return Promise.reject(e); }
    if (!_hasUserActivation()) {
      return Promise.reject(_domErr("Failed to execute 'start' on 'PresentationRequest': The request requires a user gesture.", 'InvalidAccessError'));
    }
    return Promise.reject(_domErr("Failed to execute 'start' on 'PresentationRequest': No presentation display is available.", 'NotFoundError'));
  }, 0);
  _defMethod(PresentationRequest.prototype, 'reconnect', function reconnect(presentationId) {
    try {
      _requestState(this);
      if (arguments.length < 1) {
        throw _typeErr("Failed to execute 'reconnect' on 'PresentationRequest': 1 argument required, but only 0 present.");
      }
      String(presentationId);
    } catch (e) {
      return Promise.reject(e);
    }
    return Promise.reject(_domErr("Failed to execute 'reconnect' on 'PresentationRequest': No presentation with the given ID exists.", 'NotFoundError'));
  }, 1);
  _defMethod(PresentationRequest.prototype, 'getAvailability', function getAvailability() {
    var st;
    try { st = _requestState(this); } catch (e) { return Promise.reject(e); }
    if (!st.availability) {
      st.availability = _makeAvailability(true);
    }
    var availability = st.availability;
    return new Promise(function (resolve) { resolve(availability); });
  }, 0);
  _sealInterface(PresentationRequest, 'PresentationRequest',
    EventTargetCtor.prototype, EventTargetCtor);

  // ===== PresentationReceiver =====
  function PresentationReceiver() {
    throw _typeErr("Failed to construct 'PresentationReceiver': Illegal constructor.");
  }
  _setFnMeta(PresentationReceiver, 'PresentationReceiver', 0);
  function _receiverState(o) {
    if (!_hasOwn(o, '_zwPresentationReceiverState')) throw _typeErr('Illegal invocation');
    return o._zwPresentationReceiverState;
  }
  _defGetter(PresentationReceiver.prototype, 'connectionList', function () {
    if (!_hasOwn(this, '_zwPresentationReceiverState')) {
      return Promise.reject(_typeErr('Illegal invocation'));
    }
    return _receiverState(this).connectionList;
  });
  _sealInterface(PresentationReceiver, 'PresentationReceiver');

  // ===== PresentationConnectionList =====
  function PresentationConnectionList() {
    throw _typeErr("Failed to construct 'PresentationConnectionList': Illegal constructor.");
  }
  _setFnMeta(PresentationConnectionList, 'PresentationConnectionList', 0);
  function _connectionListState(o) {
    if (!_hasOwn(o, '_zwPresentationConnectionListState')) throw _typeErr('Illegal invocation');
    return o._zwPresentationConnectionListState;
  }
  _defGetter(PresentationConnectionList.prototype, 'connections', function () {
    var st = _connectionListState(this);
    if (!st.frozenConnections) {
      st.frozenConnections = Object.freeze(st.connections.slice());
    }
    return st.frozenConnections;
  });
  _defEventHandler(PresentationConnectionList.prototype, 'onconnectionavailable', function () {
    _connectionListState(this);
  });
  _sealInterface(PresentationConnectionList, 'PresentationConnectionList',
    EventTargetCtor.prototype, EventTargetCtor);

  // ===== Navigator.prototype.presentation =====
  if (globalThis.Navigator && globalThis.Navigator.prototype) {
    _defGetter(globalThis.Navigator.prototype, 'presentation', function () {
      if (!globalThis.Navigator || !(this instanceof globalThis.Navigator)) {
        throw _typeErr('Illegal invocation');
      }
      if (!_hasOwn(this, '_zwPresentationObject')) {
        _putSlot(this, '_zwPresentationObject', _makePresentation());
      }
      return this._zwPresentationObject;
    });
  }

  _expose('Presentation', Presentation);
  _expose('PresentationRequest', PresentationRequest);
  _expose('PresentationAvailability', PresentationAvailability);
  _expose('PresentationConnectionAvailableEvent', PresentationConnectionAvailableEvent);
  _expose('PresentationConnection', PresentationConnection);
  _expose('PresentationConnectionCloseEvent', PresentationConnectionCloseEvent);
  _expose('PresentationReceiver', PresentationReceiver);
  _expose('PresentationConnectionList', PresentationConnectionList);

  globalThis.__zwPresentationApiInternal = {};

  if (typeof queueMicrotask === 'function') {
    queueMicrotask(function () {
      var et = globalThis.EventTarget;
      if (typeof et === 'function') {
        [PresentationRequest, PresentationAvailability, PresentationConnection, PresentationConnectionList]
          .forEach(function (c) {
            if (typeof c !== 'function') return;
            if (Object.getPrototypeOf(c) !== et) {
              try { Object.setPrototypeOf(c, et); } catch (_e1) {}
            }
            if (c.prototype && Object.getPrototypeOf(c.prototype) !== et.prototype) {
              try { Object.setPrototypeOf(c.prototype, et.prototype); } catch (_e2) {}
            }
          });
      }
      var ev = globalThis.Event;
      if (typeof ev === 'function') {
        [PresentationConnectionAvailableEvent, PresentationConnectionCloseEvent]
          .forEach(function (c) {
            if (typeof c !== 'function') return;
            if (Object.getPrototypeOf(c) !== ev) {
              try { Object.setPrototypeOf(c, ev); } catch (_e3) {}
            }
            if (c.prototype && Object.getPrototypeOf(c.prototype) !== ev.prototype) {
              try { Object.setPrototypeOf(c.prototype, ev.prototype); } catch (_e4) {}
            }
          });
      }
    });
  }
})();
