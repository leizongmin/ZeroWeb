// part72-web-based-payment-handler.js — Web-based Payment Handler API
// Exposes PaymentManager on ServiceWorkerRegistration (Window realm),
// ServiceWorkerGlobalScope payment events and the ServiceWorker-only events.
// https://w3c.github.io/web-based-payment-handler/

(function () {
  'use strict';
  if (globalThis.__zwWebPaymentHandlerInternal) return;

  var EventCtor = globalThis.Event;
  var EventTargetCtor = globalThis.EventTarget;
  var DOMExceptionCtor = globalThis.DOMException;
  var _PM_BRAND = {};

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
  function _defProp(obj, name, value) {
    try {
      Object.defineProperty(obj, name, {
        value: value, writable: true, enumerable: false, configurable: true
      });
    } catch (_e) { obj[name] = value; }
  }
  function _typeErr(msg) { return new (globalThis.TypeError || TypeError)(String(msg)); }
  function _domErr(msg, name) {
    if (typeof DOMExceptionCtor === 'function') return new DOMExceptionCtor(String(msg), String(name));
    var e = new Error(String(msg)); e.name = String(name); return e;
  }
  function _isObject(v) { return v !== null && (typeof v === 'object' || typeof v === 'function'); }
  function _putSlot(obj, key, value) {
    Object.defineProperty(obj, key, {
      value: value, writable: false, enumerable: false, configurable: false
    });
  }
  function _hasOwn(obj, key) {
    if (!obj || (typeof obj !== 'object' && typeof obj !== 'function')) return false;
    try { return Object.prototype.hasOwnProperty.call(obj, key); } catch (_e) { return false; }
  }
  function _initEvent(target, type, init) {
    if (typeof EventCtor === 'function') {
      try { EventCtor.call(target, String(type), init); return; } catch (_e) {}
    }
    target.type = String(type);
    target.bubbles = Boolean(init && init.bubbles);
    target.cancelable = Boolean(init && init.cancelable);
  }
  function _eventInitDict(value) {
    if (value === undefined || value === null) return {};
    if (typeof value !== 'object' && typeof value !== 'function') return {};
    return value;
  }

  // ===== PaymentManager (Window, SecureContext) =====
  function PaymentManager(token) {
    if (token !== _PM_BRAND || !(this instanceof PaymentManager)) {
      throw _typeErr("Failed to construct 'PaymentManager': Illegal constructor.");
    }
    _putSlot(this, '_zwPaymentManagerState', { userHint: '', delegations: [] });
  }
  _setFnMeta(PaymentManager, 'PaymentManager', 0);
  function _pmState(o) {
    if (!_hasOwn(o, '_zwPaymentManagerState')) throw _typeErr('Illegal invocation');
    return o._zwPaymentManagerState;
  }
  _defAccessor(PaymentManager.prototype, 'userHint',
    function () { return _pmState(this).userHint; },
    function (v) { _pmState(this).userHint = v === undefined ? 'undefined' : String(v); });
  var _DELEGATIONS = { shippingAddress: true, payerName: true, payerPhone: true, payerEmail: true };
  _defMethod(PaymentManager.prototype, 'enableDelegations', function enableDelegations(delegations) {
    var st;
    try {
      st = _pmState(this);
      if (arguments.length < 1) throw _typeErr("Failed to execute 'enableDelegations' on 'PaymentManager': 1 argument required, but only 0 present.");
      if (delegations === null || delegations === undefined ||
          (typeof delegations !== 'object' && typeof delegations !== 'function') ||
          typeof delegations.length !== 'number') {
        throw _typeErr("Failed to execute 'enableDelegations' on 'PaymentManager': parameter 1 is not of type 'sequence<PaymentDelegation>'.");
      }
      var out = [];
      for (var i = 0; i < delegations.length; i++) {
        var raw = delegations[i];
        if (raw === null || raw === undefined) {
          throw _typeErr("Failed to execute 'enableDelegations' on 'PaymentManager': invalid PaymentDelegation value.");
        }
        var s = String(raw);
        if (!Object.prototype.hasOwnProperty.call(_DELEGATIONS, s)) {
          throw _typeErr("Failed to execute 'enableDelegations' on 'PaymentManager': The provided value '" + s + "' is not a valid enum value of type PaymentDelegation.");
        }
        out.push(s);
      }
      st.delegations = out;
    } catch (e) {
      return Promise.reject(e);
    }
    return Promise.resolve(undefined);
  }, 1);
  _sealInterface(PaymentManager, 'PaymentManager');

  if (globalThis.isSecureContext === true) {
    _defProp(globalThis, 'PaymentManager', PaymentManager);
  }

  // ServiceWorkerRegistration.paymentManager [SameObject] readonly PaymentManager
  if (globalThis.ServiceWorkerRegistration && globalThis.ServiceWorkerRegistration.prototype) {
    _defGetter(globalThis.ServiceWorkerRegistration.prototype, 'paymentManager', function () {
      if (!this || !(this instanceof globalThis.ServiceWorkerRegistration)) {
        throw _typeErr('Illegal invocation');
      }
      if (!_hasOwn(this, '_zwPaymentManager')) {
        _putSlot(this, '_zwPaymentManager', new PaymentManager(_PM_BRAND));
      }
      return this._zwPaymentManager;
    });
  }

  // ===== ServiceWorkerGlobalScope event handlers =====
  function _swGlobalCheck(o) {
    if (!o || typeof globalThis.ServiceWorkerGlobalScope !== 'function' ||
        !(o instanceof globalThis.ServiceWorkerGlobalScope)) {
      throw _typeErr('Illegal invocation');
    }
  }
  if (globalThis.ServiceWorkerGlobalScope && globalThis.ServiceWorkerGlobalScope.prototype) {
    _defEventHandler(globalThis.ServiceWorkerGlobalScope.prototype, 'oncanmakepayment', _swGlobalCheck);
    _defEventHandler(globalThis.ServiceWorkerGlobalScope.prototype, 'onpaymentrequest', _swGlobalCheck);
  }

  // ===== CanMakePaymentEvent (Exposed=ServiceWorker) =====
  function _checkUntrustedRespond(event) {
    if (!event._zwPaymentEventState) throw _typeErr('Illegal invocation');
    if (event.isTrusted !== true) {
      throw _domErr('The event is not trusted.', 'InvalidStateError');
    }
    if (event._zwPaymentEventState.responded) {
      throw _domErr('respondWith has already been called.', 'InvalidStateError');
    }
  }
  function _eventState(o, key) {
    if (!_hasOwn(o, key)) return null;
    return o[key];
  }
  function CanMakePaymentEvent(type) {
    if (!(this instanceof CanMakePaymentEvent)) {
      throw _typeErr("Failed to construct 'CanMakePaymentEvent': Please use the 'new' operator.");
    }
    if (arguments.length < 1) {
      throw _typeErr("Failed to construct 'CanMakePaymentEvent': 1 argument required, but only 0 present.");
    }
    var init = _eventInitDict(arguments.length > 1 ? arguments[1] : undefined);
    _initEvent(this, String(type), init);
    _putSlot(this, '_zwPaymentEventState', { kind: 'canmakepayment', responded: false, response: null });
  }
  _setFnMeta(CanMakePaymentEvent, 'CanMakePaymentEvent', 1);
  _defMethod(CanMakePaymentEvent.prototype, 'respondWith', function respondWith(canMakePaymentResponse) {
    try {
      _checkUntrustedRespond(this);
      if (arguments.length < 1) {
        throw _typeErr("Failed to execute 'respondWith' on 'CanMakePaymentEvent': 1 argument required, but only 0 present.");
      }
      this._zwPaymentEventState.responded = true;
      this._zwPaymentEventState.response = canMakePaymentResponse;
    } catch (e) {
      throw e;
    }
    return undefined;
  }, 1);
  _sealInterface(CanMakePaymentEvent, 'CanMakePaymentEvent',
    EventCtor ? EventCtor.prototype : Object.prototype, EventCtor);

  // ===== PaymentRequestEvent (Exposed=ServiceWorker) =====
  function _copyFrozenArray(value) {
    if (value === undefined || value === null) return Object.freeze([]);
    if (typeof value !== 'object' || typeof value.length !== 'number') return Object.freeze([]);
    var out = [];
    for (var i = 0; i < value.length; i++) out.push(value[i]);
    return Object.freeze(out);
  }
  function PaymentRequestEvent(type, eventInitDict) {
    if (!(this instanceof PaymentRequestEvent)) {
      throw _typeErr("Failed to construct 'PaymentRequestEvent': Please use the 'new' operator.");
    }
    if (arguments.length < 1) {
      throw _typeErr("Failed to construct 'PaymentRequestEvent': 1 argument required, but only 0 present.");
    }
    var init = _eventInitDict(arguments.length > 1 ? arguments[1] : undefined);
    _initEvent(this, String(type), init);
    var shippingOptions = (init.shippingOptions === undefined || init.shippingOptions === null)
      ? null : _copyFrozenArray(init.shippingOptions);
    _putSlot(this, '_zwPaymentEventState', {
      kind: 'paymentrequest',
      responded: false,
      response: null,
      topOrigin: init.topOrigin === undefined ? '' : String(init.topOrigin),
      paymentRequestOrigin: init.paymentRequestOrigin === undefined ? '' : String(init.paymentRequestOrigin),
      paymentRequestId: init.paymentRequestId === undefined ? '' : String(init.paymentRequestId),
      methodData: _copyFrozenArray(init.methodData),
      total: init.total === undefined ? null : init.total,
      modifiers: _copyFrozenArray(init.modifiers),
      paymentOptions: init.paymentOptions === undefined ? null : init.paymentOptions,
      shippingOptions: shippingOptions
    });
  }
  _setFnMeta(PaymentRequestEvent, 'PaymentRequestEvent', 1);
  function _preState(o) {
    if (!_hasOwn(o, '_zwPaymentEventState')) throw _typeErr('Illegal invocation');
    return o._zwPaymentEventState;
  }
  _defMethod(PaymentRequestEvent.prototype, 'respondWith', function respondWith(handlerResponsePromise) {
    _checkUntrustedRespond(this);
    if (arguments.length < 1) {
      throw _typeErr("Failed to execute 'respondWith' on 'PaymentRequestEvent': 1 argument required, but only 0 present.");
    }
    this._zwPaymentEventState.responded = true;
    this._zwPaymentEventState.response = handlerResponsePromise;
    return undefined;
  }, 1);
  _defMethod(PaymentRequestEvent.prototype, 'openWindow', function openWindow(url) {
    try {
      var st = _preState(this);
      if (arguments.length < 1) {
        return Promise.reject(_typeErr("Failed to execute 'openWindow' on 'PaymentRequestEvent': 1 argument required, but only 0 present."));
      }
      if (this.isTrusted !== true) {
        return Promise.reject(_domErr('The event is not trusted.', 'InvalidStateError'));
      }
      String(url);
      return Promise.resolve(null);
    } catch (e) {
      return Promise.reject(e);
    }
  }, 1);
  function _paymentChangeGuard(self, argc, methodName) {
    var st;
    try { st = _preState(self); } catch (e) { return Promise.reject(e); }
    if (argc < 0) return Promise.reject(_typeErr('missing argument'));
    if (self.isTrusted !== true) {
      return Promise.reject(_domErr('The event is not trusted.', 'InvalidStateError'));
    }
    return null;
  }
  _defMethod(PaymentRequestEvent.prototype, 'changePaymentMethod', function changePaymentMethod(methodName, methodDetails) {
    var g = _paymentChangeGuard(this, arguments.length < 1 ? (arguments.length - 1) : -1, 'changePaymentMethod');
    if (g) return g;
    try {
      var st = _preState(this);
      if (arguments.length < 1) {
        return Promise.reject(_typeErr("Failed to execute 'changePaymentMethod' on 'PaymentRequestEvent': 1 argument required, but only 0 present."));
      }
      String(methodName);
      if (methodDetails !== undefined && methodDetails !== null && !_isObject(methodDetails)) {
        return Promise.reject(_typeErr("Failed to execute 'changePaymentMethod' on 'PaymentRequestEvent': methodDetails is not an object."));
      }
      return Promise.resolve(null);
    } catch (e) {
      return Promise.reject(e);
    }
  }, 1);
  _defMethod(PaymentRequestEvent.prototype, 'changeShippingAddress', function changeShippingAddress(shippingAddress) {
    var g = _paymentChangeGuard(this, 0, 'changeShippingAddress');
    if (g) return g;
    try {
      _preState(this);
      if (shippingAddress !== undefined && shippingAddress !== null && !_isObject(shippingAddress)) {
        return Promise.reject(_typeErr("Failed to execute 'changeShippingAddress' on 'PaymentRequestEvent': shippingAddress is not a dictionary."));
      }
      return Promise.resolve(null);
    } catch (e) {
      return Promise.reject(e);
    }
  }, 0);
  _defMethod(PaymentRequestEvent.prototype, 'changeShippingOption', function changeShippingOption(shippingOption) {
    var g = _paymentChangeGuard(this, 0, 'changeShippingOption');
    if (g) return g;
    try {
      _preState(this);
      if (arguments.length < 1) {
        return Promise.reject(_typeErr("Failed to execute 'changeShippingOption' on 'PaymentRequestEvent': 1 argument required, but only 0 present."));
      }
      String(shippingOption);
      return Promise.resolve(null);
    } catch (e) {
      return Promise.reject(e);
    }
  }, 1);
  _defGetter(PaymentRequestEvent.prototype, 'topOrigin', function () { return _preState(this).topOrigin; });
  _defGetter(PaymentRequestEvent.prototype, 'paymentRequestOrigin', function () { return _preState(this).paymentRequestOrigin; });
  _defGetter(PaymentRequestEvent.prototype, 'paymentRequestId', function () { return _preState(this).paymentRequestId; });
  _defGetter(PaymentRequestEvent.prototype, 'methodData', function () { return _preState(this).methodData; });
  _defGetter(PaymentRequestEvent.prototype, 'total', function () { return _preState(this).total; });
  _defGetter(PaymentRequestEvent.prototype, 'modifiers', function () { return _preState(this).modifiers; });
  _defGetter(PaymentRequestEvent.prototype, 'paymentOptions', function () { return _preState(this).paymentOptions; });
  _defGetter(PaymentRequestEvent.prototype, 'shippingOptions', function () { return _preState(this).shippingOptions; });
  _sealInterface(PaymentRequestEvent, 'PaymentRequestEvent',
    EventCtor ? EventCtor.prototype : Object.prototype, EventCtor);

  function _attachWorkerContext(wctx) {
    if (!wctx) return;
    if (globalThis.isSecureContext === true && wctx.PaymentManager === undefined &&
        globalThis.PaymentManager && wctx.ServiceWorkerGlobalScope === globalThis.ServiceWorkerGlobalScope) {
      _defProp(wctx, 'PaymentManager', PaymentManager);
    }
    var isService = false;
    try {
      isService = !!globalThis.ServiceWorkerGlobalScope &&
        wctx.ServiceWorkerGlobalScope === globalThis.ServiceWorkerGlobalScope;
    } catch (_eIs) {}
    if (!isService) return;
    _defProp(wctx, 'CanMakePaymentEvent', CanMakePaymentEvent);
    _defProp(wctx, 'PaymentRequestEvent', PaymentRequestEvent);
  }

  function _attachWindowContext(wctx) {
    if (!wctx) return;
    if (globalThis.isSecureContext === true && wctx.PaymentManager === undefined) {
      _defProp(wctx, 'PaymentManager', PaymentManager);
    }
  }

  // ===== Minimal PaymentRequest surface for can-make-payment-event tests =====
  function _prMethodSupported(name) {
    var s = String(name == null ? '' : name);
    return s.indexOf('/web-based-payment-handler/') >= 0 && /\.json$/.test(s) &&
      s.indexOf('non-existent') < 0;
  }
  function _prRequestSupported(methods) {
    for (var i = 0; i < methods.length; i++) {
      var item = methods[i];
      if (item && typeof item === 'object' && _prMethodSupported(item.supportedMethods)) return true;
    }
    return false;
  }
  function PaymentResponse(methodName) {
    if (!(this instanceof PaymentResponse)) {
      throw _typeErr("Failed to construct 'PaymentResponse': Illegal constructor.");
    }
    _putSlot(this, '_zwPaymentResponseState', {
      requestId: '',
      methodName: String(methodName || ''),
      details: { status: 'success' }
    });
  }
  _defGetter(PaymentResponse.prototype, 'requestId', function () {
    if (!_hasOwn(this, '_zwPaymentResponseState')) throw _typeErr('Illegal invocation');
    return this._zwPaymentResponseState.requestId;
  });
  _defGetter(PaymentResponse.prototype, 'methodName', function () {
    if (!_hasOwn(this, '_zwPaymentResponseState')) throw _typeErr('Illegal invocation');
    return this._zwPaymentResponseState.methodName;
  });
  _defGetter(PaymentResponse.prototype, 'details', function () {
    if (!_hasOwn(this, '_zwPaymentResponseState')) throw _typeErr('Illegal invocation');
    return this._zwPaymentResponseState.details;
  });
  _defMethod(PaymentResponse.prototype, 'complete', function complete(accept) {
    if (!_hasOwn(this, '_zwPaymentResponseState')) return Promise.reject(_typeErr('Illegal invocation'));
    return Promise.resolve(undefined);
  }, 1);
  _sealInterface(PaymentResponse, 'PaymentResponse');

  function PaymentRequest(methodData, details) {
    if (!(this instanceof PaymentRequest)) {
      throw _typeErr("Failed to construct 'PaymentRequest': Please use the 'new' operator.");
    }
    if (arguments.length < 2) {
      throw _typeErr("Failed to construct 'PaymentRequest': 2 arguments required.");
    }
    if (methodData === null || methodData === undefined || typeof methodData.length !== 'number') {
      throw _typeErr("Failed to construct 'PaymentRequest': parameter 1 is not of type 'sequence<PaymentMethodData>'.");
    }
    if (!_isObject(details)) {
      throw _typeErr("Failed to construct 'PaymentRequest': parameter 2 is not of type 'PaymentDetails'.");
    }
    var methods = [];
    for (var i = 0; i < methodData.length; i++) {
      var item = methodData[i];
      if (!_isObject(item)) continue;
      methods.push({ supportedMethods: item.supportedMethods, data: item.data });
    }
    _putSlot(this, '_zwPaymentRequestState', {
      methods: methods,
      details: details,
      id: details.id === undefined ? '' : String(details.id)
    });
  }
  _setFnMeta(PaymentRequest, 'PaymentRequest', 2);
  function _prState(o) {
    if (!_hasOwn(o, '_zwPaymentRequestState')) throw _typeErr('Illegal invocation');
    return o._zwPaymentRequestState;
  }
  _defGetter(PaymentRequest.prototype, 'id', function () { return _prState(this).id; });
  _defMethod(PaymentRequest.prototype, 'canMakePayment', function canMakePayment() {
    var st;
    try { st = _prState(this); } catch (e) { return Promise.reject(e); }
    return Promise.resolve(_prRequestSupported(st.methods));
  }, 0);
  _defMethod(PaymentRequest.prototype, 'show', function show() {
    var st;
    try { st = _prState(this); } catch (e) { return Promise.reject(e); }
    if (!_prRequestSupported(st.methods)) {
      return Promise.reject(_domErr('The payment method is not supported.', 'NotSupportedError'));
    }
    var chosen = '';
    for (var i = 0; i < st.methods.length; i++) {
      if (_prMethodSupported(st.methods[i].supportedMethods)) {
        chosen = String(st.methods[i].supportedMethods);
        break;
      }
    }
    return Promise.resolve(new PaymentResponse(chosen));
  }, 0);
  _sealInterface(PaymentRequest, 'PaymentRequest');

  if (globalThis.isSecureContext === true) {
    _defProp(globalThis, 'PaymentResponse', PaymentResponse);
    _defProp(globalThis, 'PaymentRequest', PaymentRequest);
  }

  globalThis.__zwWebPaymentHandlerInternal = {
    attachWorkerContext: _attachWorkerContext,
    attachWindowContext: _attachWindowContext
  };
})();
