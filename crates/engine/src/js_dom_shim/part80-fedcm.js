// part80-fedcm.js — Federated Credential Management API (FedCM)
// IdentityCredential / IdentityProvider, navigator.credentials.get({identity})
// dispatch and test-only backend bridge for the FedCM WPT harness.
// https://fedidcg.github.io/FedCM/

(function () {
  'use strict';
  if (globalThis.__zwFedCmInternal) return;
  var core = globalThis.__zwCredentialsCore;
  if (!core) return;

  var _BRAND = {};
  var _DOMExceptionCtor = globalThis.DOMException;
  var _TypeErrorCtor = globalThis.TypeError;
  var _CredentialCtor = core.Credential;

  function _typeErr(msg) { return new _TypeErrorCtor(String(msg)); }
  function _domErr(msg, name) {
    if (typeof _DOMExceptionCtor === 'function') return new _DOMExceptionCtor(String(msg), String(name));
    var e = new Error(String(msg));
    e.name = String(name);
    return e;
  }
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
    Object.defineProperty(proto, name, {
      value: fn, writable: true, enumerable: true, configurable: true
    });
  }
  function _putSlot(obj, key, value) {
    Object.defineProperty(obj, key, { value: value, writable: false, enumerable: false, configurable: false });
  }
  function _hasOwn(obj, key) {
    if (!obj || (typeof obj !== 'object' && typeof obj !== 'function')) return false;
    try { return Object.prototype.hasOwnProperty.call(obj, key); } catch (_e) { return false; }
  }
  function _sealInterface(ctor, name, parentProto, parentCtor) {
    if (parentProto) { try { Object.setPrototypeOf(ctor.prototype, parentProto); } catch (_e1) {} }
    if (parentCtor) { try { Object.setPrototypeOf(ctor, parentCtor); } catch (_e2) {} }
    try {
      Object.defineProperty(ctor, 'prototype', {
        value: ctor.prototype, writable: false, enumerable: false, configurable: false
      });
    } catch (_e3) {}
    try { Object.defineProperty(ctor, 'name', { value: name, configurable: true }); } catch (_e4) {}
    if (typeof Symbol === 'function' && Symbol.toStringTag) {
      try {
        Object.defineProperty(ctor.prototype, Symbol.toStringTag, {
          value: name, writable: false, enumerable: false, configurable: true
        });
      } catch (_e5) {}
    }
  }
  function _expose(name, value) {
    try {
      Object.defineProperty(globalThis, name, {
        value: value, writable: true, enumerable: false, configurable: true
      });
    } catch (_e) { globalThis[name] = value; }
  }

  // ===== IdentityCredential =====
  function IdentityCredential(token, state) {
    if (token !== _BRAND || !(this instanceof IdentityCredential)) {
      throw _typeErr("Failed to construct 'IdentityCredential': Illegal constructor.");
    }
    _putSlot(this, '_zwIdentityState', state || { token: '', isAutoSelected: false });
    _putSlot(this, '_zwCredState', {
      id: state && state.id !== undefined ? String(state.id) : '',
      type: 'identity'
    });
  }
  _setFnMeta(IdentityCredential, 'IdentityCredential', 0);
  IdentityCredential.prototype = Object.create(_CredentialCtor.prototype);
  try {
    Object.defineProperty(IdentityCredential.prototype, 'constructor', {
      value: IdentityCredential, writable: true, enumerable: false, configurable: true
    });
  } catch (_eIcC) {}
  function _identityState(self) {
    if (!self || !_hasOwn(self, '_zwIdentityState')) throw _typeErr('Illegal invocation');
    return self._zwIdentityState;
  }
  _defGetter(IdentityCredential.prototype, 'token', function () {
    return _identityState(this).token;
  });
  _defGetter(IdentityCredential.prototype, 'isAutoSelected', function () {
    return _identityState(this).isAutoSelected === true;
  });
  _defMethod(IdentityCredential, 'disconnect', function disconnect(options) {
    if (typeof globalThis.__zwFedCmBackendDisconnect !== 'function') {
      return Promise.reject(_domErr('FedCM is not supported.', 'NotSupportedError'));
    }
    try {
      return globalThis.__zwFedCmBackendDisconnect(options);
    } catch (e) {
      return Promise.reject(e);
    }
  }, 1);
  _sealInterface(IdentityCredential, 'IdentityCredential', _CredentialCtor.prototype, _CredentialCtor);

  // ===== IdentityProvider =====
  function IdentityProvider() {
    throw _typeErr("Failed to construct 'IdentityProvider': Illegal constructor.");
  }
  _defMethod(IdentityProvider, 'getUserInfo', function getUserInfo(options) {
    if (typeof globalThis.__zwFedCmBackendGetUserInfo !== 'function') {
      return Promise.reject(_domErr('FedCM is not supported.', 'NotSupportedError'));
    }
    try {
      return globalThis.__zwFedCmBackendGetUserInfo(options);
    } catch (e) {
      return Promise.reject(e);
    }
  }, 1);

  function _makeCredential(state) {
    return new IdentityCredential(_BRAND, state || { token: '', isAutoSelected: false });
  }

  globalThis.__zwFedCmGet = function (options, signal, doc) {
    if (signal && signal.aborted) {
      return Promise.reject(core.abortSignalValue(signal));
    }
    if (typeof globalThis.__zwFedCmBackendGet !== 'function') {
      return Promise.reject(_domErr('FedCM is not supported.', 'NotSupportedError'));
    }
    var p;
    try {
      p = globalThis.__zwFedCmBackendGet(options, signal, doc);
    } catch (e) {
      return Promise.reject(e);
    }
    return Promise.resolve(p).then(function (state) {
      if (state instanceof IdentityCredential) return state;
      return _makeCredential(state);
    });
  };

  _expose('IdentityCredential', IdentityCredential);
  _expose('IdentityProvider', IdentityProvider);
  globalThis.__zwFedCmInternal = {
    makeCredential: _makeCredential,
    brand: _BRAND
  };
})();
