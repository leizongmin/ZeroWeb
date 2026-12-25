// part77-credentials.js — Credential Management Level 1
// Credential / PasswordCredential / FederatedCredential / CredentialsContainer and
// navigator.credentials, plus dispatch to WebAuthn / Digital Credentials / FedCM.
// https://w3c.github.io/webappsec-credential-management/
// https://w3c.github.io/webappsec-credential-management/#algorithm-request
// https://w3c.github.io/webappsec-credential-management/#algorithm-create
// https://w3c.github.io/webappsec-credential-management/#algorithm-store

(function () {
  'use strict';
  if (globalThis.__zwCredentialsCore) return;
  if (globalThis.isSecureContext !== true) return;

  var _BRAND = {};
  var _DOMExceptionCtor = globalThis.DOMException;
  var _TypeErrorCtor = globalThis.TypeError;
  var _containers = null;
  try { _containers = (typeof WeakMap === 'function') ? new WeakMap() : null; } catch (_eCnt) { _containers = null; }
  var _defaultContainer = null;
  var _storedCredentials = [];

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
    Object.defineProperty(proto, name, {
      get: fn, enumerable: true, configurable: true
    });
  }
  function _defMethod(proto, name, fn, length) {
    _setFnMeta(fn, name, length);
    Object.defineProperty(proto, name, {
      value: fn, writable: true, enumerable: true, configurable: true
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
  function _isObject(v) {
    return v !== null && (typeof v === 'object' || typeof v === 'function');
  }
  function _typeErr(msg) {
    return new _TypeErrorCtor(String(msg));
  }
  function _domErr(msg, name) {
    if (typeof _DOMExceptionCtor === 'function') {
      return new _DOMExceptionCtor(String(msg), String(name));
    }
    var e = new Error(String(msg));
    e.name = String(name);
    return e;
  }
  function _expose(name, value) {
    try {
      Object.defineProperty(globalThis, name, {
        value: value, writable: true, enumerable: false, configurable: true
      });
    } catch (_e) { globalThis[name] = value; }
  }
  function _sealInterface(ctor, name, parentProto, parentCtor) {
    if (parentProto) {
      try { Object.setPrototypeOf(ctor.prototype, parentProto); } catch (_e1) {}
    }
    if (parentCtor) {
      try { Object.setPrototypeOf(ctor, parentCtor); } catch (_e2) {}
    }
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
  function _credentialState(obj) {
    if (!obj || !_hasOwn(obj, '_zwCredState')) {
      throw _typeErr('Illegal invocation');
    }
    return obj._zwCredState;
  }
  function _docWindow(doc) {
    if (!doc) return null;
    try {
      if (doc.__zwFrameWin439) return doc.__zwFrameWin439;
      if (doc.defaultView) return doc.defaultView;
    } catch (_eW) {}
    return null;
  }
  function _docHref(doc) {
    try {
      if (doc && doc._zwURL) return String(doc._zwURL);
      if (doc && doc.location && doc.location.href) return String(doc.location.href);
      var w = _docWindow(doc);
      if (w && w.location && w.location.href) return String(w.location.href);
    } catch (_eH) {}
    return '';
  }
  function _docOrigin(doc, _odDepth) {
    _odDepth = _odDepth || 0;
    try {
      if (!doc) return 'null';
      if (doc === globalThis.document && typeof globalThis.__zwCspSandboxNoSameOrigin === 'function' &&
          globalThis.__zwCspSandboxNoSameOrigin()) {
        return 'null';
      }
      var _odFlags = doc.__zwFrameFlags44b || null;
      if (!_odFlags && typeof globalThis.__zwWebMcpFrameFlagsFor === 'function') {
        try { _odFlags = globalThis.__zwWebMcpFrameFlagsFor(doc) || null; } catch (_eOdFl) { _odFlags = null; }
      }
      if (_odFlags && _odFlags.sandboxed && !_odFlags.allowSameOrigin) {
        return 'null';
      }
      var raw = String(doc._zwCSPMetaRaw || doc._zwCSPHttpRaw || '');
      if (raw) {
        var dirs = raw.split(';');
        for (var i = 0; i < dirs.length; i++) {
          var toks = String(dirs[i]).trim().split(/\s+/);
          if (toks.length && toks[0].toLowerCase() === 'sandbox') {
            var allowSame = false;
            for (var j = 1; j < toks.length; j++) {
              if (String(toks[j]).toLowerCase() === 'allow-same-origin') allowSame = true;
            }
            if (!allowSame) return 'null';
          }
        }
      }
      if (_odDepth < 8) {
        var _odHref = _docHref(doc);
        if (!_odHref || _odHref === 'about:blank' || _odHref === 'about:srcdoc' ||
            _odHref.indexOf('javascript:') === 0) {
          var _odW = _docWindow(doc);
          if (_odW) {
            try {
              var _odPw = _odW.parent;
              if (_odPw && _odPw !== _odW) {
                var _odPdoc = _odPw.document;
                if (_odPdoc && _odPdoc !== doc) {
                  var _odParentOrigin = _docOrigin(_odPdoc, _odDepth + 1);
                  if (_odParentOrigin) return _odParentOrigin;
                }
              }
            } catch (_eOdParent) {}
          }
        }
      }
      if (doc === globalThis.document && globalThis.location) return String(globalThis.location.origin || '');
      var w = _docWindow(doc);
      try {
        if (w && w.location && w.location.origin != null) {
          var wo = String(w.location.origin);
          if (wo) return wo;
        }
      } catch (_eWLoc) {}
      try {
        if (doc.location && doc.location.origin != null) {
          var lo = String(doc.location.origin);
          if (lo) return lo;
        }
      } catch (_eDLoc) {}
      var href = _docHref(doc);
      try {
        if (href && typeof globalThis.URL === 'function') return new globalThis.URL(href).origin;
      } catch (_eHrefO) {}
    } catch (_eO) {}
    return 'null';
  }
  function _docIsOpaque(doc) {
    try { return _docOrigin(doc) === 'null'; } catch (_e) { return false; }
  }
  function _docFullyActive(doc) {
    try {
      if (!doc) return false;
      if (doc === globalThis.document) return true;
      var w = _docWindow(doc);
      if (!w) return false;
      try { if (w.closed === true) return false; } catch (_eCl) {}
      if (typeof globalThis.__zwFrameInactive === 'function' &&
          globalThis.__zwFrameInactive(w)) return false;
      return true;
    } catch (_eAct) { return false; }
  }
  function _topOriginMatches(doc) {
    try {
      if (!doc) return false;
      var origin = _docOrigin(doc);
      if (doc === globalThis.document) return true;
      var w = _docWindow(doc);
      if (!w) return false;
      // Credential Management "same-origin with its ancestors": every ancestor
      // document must share this document's origin, not just the top-level one.
      var anc = null;
      try { anc = w.__zwParentWin || null; } catch (_eAnc0) { anc = null; }
      var ancGuard = 0;
      while (anc && anc !== w && anc !== globalThis && ancGuard++ < 32) {
        var ancDoc = null;
        try { ancDoc = anc.document || null; } catch (_eAncDoc) { ancDoc = null; }
        if (ancDoc && _docOrigin(ancDoc) !== origin) return false;
        var ancNext = null;
        try { ancNext = anc.__zwParentWin || null; } catch (_eAncN) { ancNext = null; }
        if (!ancNext || ancNext === anc) {
          try { ancNext = anc.parent || null; } catch (_eAncP) { ancNext = null; }
        }
        if (!ancNext || ancNext === anc) break;
        anc = ancNext;
      }
      var topWin = w;
      var guard = 0;
      while (topWin && guard++ < 32) {
        var next = null;
        try { next = topWin.top; } catch (_eTop) { next = null; }
        if (next && next !== topWin) {
          topWin = next;
          continue;
        }
        var par = null;
        try { par = topWin.parent; } catch (_ePar) { par = null; }
        if (par && par !== topWin) { topWin = par; continue; }
        break;
      }
      var topOrigin = null;
      try {
        if (topWin === w) topOrigin = origin;
        else if (topWin && topWin.location && topWin.location.origin != null) topOrigin = String(topWin.location.origin);
      } catch (_eTopO) { topOrigin = null; }
      if (topOrigin == null) topOrigin = origin;
      return topOrigin === origin;
    } catch (_eTO) { return false; }
  }
  function _userActivationActive() {
    try {
      if (typeof globalThis.__zwUserActivationIsActive === 'function') {
        return globalThis.__zwUserActivationIsActive() === true;
      }
    } catch (_eUa0) {}
    try {
      if (globalThis.navigator && globalThis.navigator.userActivation &&
          globalThis.navigator.userActivation.isActive === true) return true;
    } catch (_eUa) {}
    try { if (globalThis.__zwUserActivated === true) return true; } catch (_eUa2) {}
    return false;
  }
  function _consumeUserActivation() {
    try {
      if (typeof globalThis.__zwConsumeUserActivation === 'function') {
        return globalThis.__zwConsumeUserActivation() === true;
      }
    } catch (_eUaC) {}
    return false;
  }
  function _originKey(doc) {
    try { return _docOrigin(doc) || 'null'; } catch (_e) { return 'null'; }
  }
  function _signalOf(options) {
    if (!_isObject(options)) return null;
    var s = options.signal;
    if (s === undefined) return null;
    if (s === null) return null;
    if (typeof s !== 'object') throw _typeErr('Failed to read the \'signal\' property from options: The provided value is not of type \'AbortSignal\'.');
    return s;
  }
  function _abortSignalValue(signal) {
    var reason;
    try { reason = signal.reason; } catch (_eR) { reason = undefined; }
    if (reason === undefined) return _domErr('The operation was aborted.', 'AbortError');
    return reason;
  }
  function _runWithAbort(signal, asyncWork) {
    if (signal && signal.aborted) return Promise.reject(_abortSignalValue(signal));
    return new Promise(function (resolve, reject) {
      var settled = false;
      var listener = null;
      function finish(fn, value) {
        if (settled) return;
        settled = true;
        if (signal && listener) {
          try { signal.removeEventListener('abort', listener); } catch (_eRem) {}
        }
        fn(value);
      }
      if (signal && typeof signal.addEventListener === 'function') {
        listener = function () { finish(reject, _abortSignalValue(signal)); };
        try { signal.addEventListener('abort', listener, { once: true }); } catch (_eAdd) {}
      }
      Promise.resolve().then(function () {
        if (settled) return;
        try { return asyncWork(); } catch (e) { throw e; }
      }).then(function (v) { finish(resolve, v); }, function (e) { finish(reject, e); });
    });
  }
  function _rejectLater(err) {
    return new Promise(function (_res, rej) {
      Promise.resolve().then(function () { rej(err); });
    });
  }

  // ===== Credential =====
  function Credential(token, state) {
    if (token !== _BRAND || !(this instanceof Credential)) {
      throw _typeErr("Failed to construct 'Credential': Illegal constructor.");
    }
    _putSlot(this, '_zwCredState', state);
  }
  _setFnMeta(Credential, 'Credential', 0);
  _defGetter(Credential.prototype, 'id', function () {
    return _credentialState(this).id;
  });
  _defGetter(Credential.prototype, 'type', function () {
    return _credentialState(this).type;
  });
  _defMethod(Credential, 'isConditionalMediationAvailable', function isConditionalMediationAvailable() {
    return Promise.resolve(false);
  }, 0);
  _sealInterface(Credential, 'Credential');

  function _makeCredentialObject(ctor, proto, state, extra) {
    var obj = Object.create(proto);
    _putSlot(obj, '_zwCredState', state);
    if (extra) {
      for (var k in extra) {
        if (_hasOwn(extra, k)) _putSlot(obj, k, extra[k]);
      }
    }
    return obj;
  }

  // ===== PasswordCredential =====
  function _formFieldValue(field) {
    try {
      if (field.value != null) return String(field.value);
    } catch (_eVal) {}
    try { return String(field.getAttribute('value') || ''); } catch (_eAttr) { return ''; }
  }
  function _passwordFromForm(form) {
    var id = '', password = '', iconURL = '', name = '';
    var hasPassword = false;
    var controls = null;
    try { controls = form.querySelectorAll('input,select,textarea'); } catch (_eQ) { controls = null; }
    if (!controls) {
      try { controls = form.elements || []; } catch (_eEl) { controls = []; }
    }
    for (var i = 0; i < controls.length; i++) {
      var el = controls[i];
      if (!el) continue;
      var ac = '';
      try { ac = String(el.getAttribute('autocomplete') || '').toLowerCase(); } catch (_eAc) {}
      var toks = ac.split(/\s+/);
      if (!id && toks.indexOf('username') >= 0) id = _formFieldValue(el);
      else if (!hasPassword && (toks.indexOf('current-password') >= 0 || toks.indexOf('new-password') >= 0)) {
        hasPassword = true;
        password = _formFieldValue(el);
      } else if (!iconURL && toks.indexOf('photo') >= 0) {
        iconURL = _formFieldValue(el);
      } else if (!name && toks.indexOf('name') >= 0) {
        name = _formFieldValue(el);
      }
    }
    return { id: id, password: password, iconURL: iconURL, name: name, hasPassword: hasPassword };
  }
  function _passwordCredentialFromInit(init) {
    if (init === null || init === undefined || (typeof init !== 'object' && typeof init !== 'function')) {
      throw _typeErr("Failed to construct 'PasswordCredential': The provided value is not of type '(HTMLFormElement or PasswordCredentialData)'.");
    }
    if (init.nodeType === 1 && String(init.tagName || '').toUpperCase() === 'FORM') {
      var fv = _passwordFromForm(init);
      if (!fv.hasPassword) {
        throw _typeErr("Failed to construct 'PasswordCredential': The provided HTMLFormElement does not contain a password field.");
      }
      return { id: fv.id, type: 'password', password: fv.password, name: fv.name, iconURL: fv.iconURL, origin: _originKey(globalThis.document) };
    }
    var orig = init.origin;
    return {
      id: init.id === undefined || init.id === null ? '' : String(init.id),
      type: 'password',
      password: init.password === undefined || init.password === null ? '' : String(init.password),
      name: init.name === undefined || init.name === null ? '' : String(init.name),
      iconURL: init.iconURL === undefined || init.iconURL === null ? '' : String(init.iconURL),
      origin: orig === undefined || orig === null ? _originKey(globalThis.document) : String(orig)
    };
  }
  function PasswordCredential(init) {
    if (!(this instanceof PasswordCredential)) {
      throw _typeErr("Failed to construct 'PasswordCredential': Please use the 'new' operator.");
    }
    if (arguments.length < 1) {
      throw _typeErr("Failed to construct 'PasswordCredential': 1 argument required, but only 0 present.");
    }
    var st = _passwordCredentialFromInit(init);
    _putSlot(this, '_zwCredState', st);
  }
  _setFnMeta(PasswordCredential, 'PasswordCredential', 1);
  PasswordCredential.prototype = Object.create(Credential.prototype);
  try { Object.defineProperty(PasswordCredential.prototype, 'constructor', { value: PasswordCredential, writable: true, enumerable: false, configurable: true }); } catch (_ePc) {}
  _defGetter(PasswordCredential.prototype, 'password', function () {
    return _credentialState(this).password;
  });
  _defGetter(PasswordCredential.prototype, 'name', function () {
    return _credentialState(this).name;
  });
  _defGetter(PasswordCredential.prototype, 'iconURL', function () {
    return _credentialState(this).iconURL;
  });
  _sealInterface(PasswordCredential, 'PasswordCredential', Credential.prototype, Credential);

  // ===== FederatedCredential =====
  function FederatedCredential(init) {
    if (!(this instanceof FederatedCredential)) {
      throw _typeErr("Failed to construct 'FederatedCredential': Please use the 'new' operator.");
    }
    if (arguments.length < 1) {
      throw _typeErr("Failed to construct 'FederatedCredential': 1 argument required, but only 0 present.");
    }
    if (init === null || init === undefined || (typeof init !== 'object' && typeof init !== 'function')) {
      throw _typeErr("Failed to construct 'FederatedCredential': The provided value is not of type 'FederatedCredentialInit'.");
    }
    var proto = init.protocol;
    _putSlot(this, '_zwCredState', {
      id: init.id === undefined || init.id === null ? '' : String(init.id),
      type: 'federated',
      provider: init.provider === undefined || init.provider === null ? '' : String(init.provider),
      protocol: proto === undefined || proto === null ? null : String(proto),
      name: init.name === undefined || init.name === null ? '' : String(init.name),
      iconURL: init.iconURL === undefined || init.iconURL === null ? '' : String(init.iconURL),
      origin: init.origin === undefined || init.origin === null ? _originKey(globalThis.document) : String(init.origin)
    });
  }
  _setFnMeta(FederatedCredential, 'FederatedCredential', 1);
  FederatedCredential.prototype = Object.create(Credential.prototype);
  try { Object.defineProperty(FederatedCredential.prototype, 'constructor', { value: FederatedCredential, writable: true, enumerable: false, configurable: true }); } catch (_eFc) {}
  _defGetter(FederatedCredential.prototype, 'provider', function () {
    return _credentialState(this).provider;
  });
  _defGetter(FederatedCredential.prototype, 'protocol', function () {
    return _credentialState(this).protocol;
  });
  _defGetter(FederatedCredential.prototype, 'name', function () {
    return _credentialState(this).name;
  });
  _defGetter(FederatedCredential.prototype, 'iconURL', function () {
    return _credentialState(this).iconURL;
  });
  _sealInterface(FederatedCredential, 'FederatedCredential', Credential.prototype, Credential);

  // ===== OTPCredential (WebOTP) =====
  // https://github.com/WICG/WebOTP
  function OTPCredential(token, state) {
    if (token !== _BRAND || !(this instanceof OTPCredential)) {
      throw _typeErr("Failed to construct 'OTPCredential': Illegal constructor.");
    }
    _putSlot(this, '_zwCredState', state);
  }
  _setFnMeta(OTPCredential, 'OTPCredential', 0);
  OTPCredential.prototype = Object.create(Credential.prototype);
  try { Object.defineProperty(OTPCredential.prototype, 'constructor', { value: OTPCredential, writable: true, enumerable: false, configurable: true }); } catch (_eOtpC) {}
  _defGetter(OTPCredential.prototype, 'code', function () {
    return _credentialState(this).code;
  });
  _sealInterface(OTPCredential, 'OTPCredential', Credential.prototype, Credential);

  function _otpGet(options, signal, doc) {
    if (!_isObject(options.otp)) {
      return Promise.reject(_typeErr("Failed to read the 'otp' property from 'CredentialRequestOptions': The provided value is not of type 'OTPCredentialRequestOptions'."));
    }
    var transport = options.otp.transport;
    if (transport !== undefined) {
      if (!Array.isArray(transport)) {
        return Promise.reject(_typeErr("Failed to read the 'transport' property from 'OTPCredentialRequestOptions': The provided value is not of type 'sequence<OTPTransport>'."));
      }
      for (var ti = 0; ti < transport.length; ti++) {
        if (String(transport[ti]) !== 'sms') {
          return Promise.reject(_typeErr("Failed to read the 'transport' property from 'OTPCredentialRequestOptions': The provided value '" + String(transport[ti]) + "' is not a valid enum value of type OTPTransport."));
        }
      }
    }
    if (_docIsOpaque(doc)) return Promise.reject(_domErr('Opaque origin is not allowed.', 'SecurityError'));
    var policyOk = true;
    if (typeof globalThis.__zwFramePolicyAllows === 'function') {
      try { policyOk = globalThis.__zwFramePolicyAllows(doc, 'otp-credentials') !== false; } catch (_eOtpPol) { policyOk = true; }
    } else if (doc && doc !== globalThis.document) {
      try {
        policyOk = _docOrigin(doc) === String(globalThis.location && globalThis.location.origin || '');
      } catch (_eOtpPol2) { policyOk = false; }
    }
    if (!policyOk) {
      return Promise.reject(_domErr('The feature is not allowed in this document.', 'NotAllowedError'));
    }
    var receivers = globalThis.__zwOtpMockReceivers;
    var mock = receivers && receivers.length ? receivers[receivers.length - 1] : null;
    if (!mock || typeof mock.receive !== 'function') {
      return Promise.reject(_domErr('OTP Credential is not supported.', 'NotSupportedError'));
    }
    return _runWithAbort(signal, function () {
      return mock.receive();
    }).then(function (resp) {
      if (signal && signal.aborted) throw _abortSignalValue(signal);
      var status = resp && resp.status;
      if (status === 0) {
        return new OTPCredential(_BRAND, {
          id: '', type: 'otp',
          code: resp.otp === undefined || resp.otp === null ? '' : String(resp.otp)
        });
      }
      if (status === 2 || status === 3) {
        throw _domErr('The OTP request was cancelled.', 'AbortError');
      }
      throw _domErr('No OTP was provided.', 'NotAllowedError');
    });
  }

  // ===== CredentialsContainer =====
  function CredentialsContainer(token, state) {
    if (token !== _BRAND) {
      throw _typeErr("Failed to construct 'CredentialsContainer': Illegal constructor.");
    }
    _putSlot(this, '_zwCredContainerState', state);
  }
  _setFnMeta(CredentialsContainer, 'CredentialsContainer', 0);
  function _containerState(self) {
    if (!self || !_hasOwn(self, '_zwCredContainerState')) {
      throw _typeErr('Illegal invocation');
    }
    return self._zwCredContainerState;
  }
  function _activeDocFor(self) {
    var st = _containerState(self);
    return st && st.doc ? st.doc : globalThis.document;
  }
  function _normalizeGetOptions(options) {
    if (options === undefined || options === null) return {};
    if (!_isObject(options)) return {};
    return options;
  }
  function _normalizeCreateOptions(options) {
    if (options === undefined || options === null) return {};
    if (!_isObject(options)) return {};
    return options;
  }
  function _validateRequestMembers(options) {
    var count = 0;
    if (options.password === true) count++;
    if (options.federated !== undefined) count++;
    if (options.publicKey !== undefined) count++;
    if (options.digital !== undefined) count++;
    if (options.identity !== undefined) count++;
    if (options.otp !== undefined) count++;
    return count;
  }
  function _validateCreateMembers(options) {
    var types = [];
    if (options.password !== undefined) {
      // PasswordCredentialInit union: HTMLFormElement or PasswordCredentialData dictionary
      if (!_isObject(options.password)) throw _typeErr("Failed to execute 'create' on 'CredentialsContainer': The provided value is not of type 'PasswordCredentialInit'.");
      types.push('password');
    }
    if (options.federated !== undefined) {
      if (!_isObject(options.federated)) throw _typeErr("Failed to execute 'create' on 'CredentialsContainer': The provided value is not of type 'FederatedCredentialInit'.");
      types.push('federated');
    }
    if (options.publicKey !== undefined) {
      if (!_isObject(options.publicKey)) throw _typeErr("Failed to execute 'create' on 'CredentialsContainer': The provided value is not of type 'PublicKeyCredentialCreationOptions'.");
      types.push('publicKey');
    }
    if (options.digital !== undefined) {
      if (!_isObject(options.digital)) throw _typeErr("Failed to execute 'create' on 'CredentialsContainer': The provided value is not of type 'DigitalCredentialCreationOptions'.");
      types.push('digital');
    }
    if (options.identity !== undefined) {
      if (!_isObject(options.identity)) throw _typeErr("Failed to execute 'create' on 'CredentialsContainer': The provided value is not of type 'IdentityCredentialRequestOptions'.");
      types.push('identity');
    }
    if (options.otp !== undefined) {
      if (!_isObject(options.otp)) throw _typeErr("Failed to execute 'create' on 'CredentialsContainer': The provided value is not of type 'OTPCredentialRequestOptions'.");
      types.push('otp');
    }
    return types;
  }
  function _performPasswordGet(doc, options) {
    if (_docIsOpaque(doc)) return Promise.reject(_domErr('Opaque origin is not allowed.', 'SecurityError'));
    if (!_topOriginMatches(doc)) return Promise.reject(_domErr('Cross-origin frame cannot access credentials.', 'NotAllowedError'));
    var origin = _originKey(doc);
    var match = null;
    for (var i = _storedCredentials.length - 1; i >= 0; i--) {
      var rec = _storedCredentials[i];
      if (rec && rec.origin === origin && (rec.credential.type === 'password' || rec.credential.type === 'federated')) {
        match = rec.credential;
        break;
      }
    }
    return Promise.resolve(match);
  }
  function _dispatchPublicKeyCreate(options, signal, doc) {
    if (typeof globalThis.__zwWebAuthnCreate === 'function') {
      return globalThis.__zwWebAuthnCreate(options, signal, doc);
    }
    return Promise.reject(_domErr('WebAuthn is not supported.', 'NotSupportedError'));
  }
  function _dispatchPublicKeyGet(options, signal, doc) {
    if (typeof globalThis.__zwWebAuthnGet === 'function') {
      return globalThis.__zwWebAuthnGet(options, signal, doc);
    }
    return Promise.reject(_domErr('WebAuthn is not supported.', 'NotSupportedError'));
  }
  function _dispatchDigitalCreate(options, signal, doc) {
    if (typeof globalThis.__zwDigitalCredentialCreate === 'function') {
      return globalThis.__zwDigitalCredentialCreate(options, signal, doc);
    }
    return Promise.reject(_domErr('Digital Credentials are not supported.', 'NotSupportedError'));
  }
  function _dispatchDigitalGet(options, signal, doc) {
    if (typeof globalThis.__zwDigitalCredentialGet === 'function') {
      return globalThis.__zwDigitalCredentialGet(options, signal, doc);
    }
    return Promise.reject(_domErr('Digital Credentials are not supported.', 'NotSupportedError'));
  }
  function _dispatchIdentityGet(options, signal, doc) {
    if (typeof globalThis.__zwFedCmGet === 'function') {
      return globalThis.__zwFedCmGet(options, signal, doc);
    }
    return Promise.reject(_domErr('FedCM is not supported.', 'NotSupportedError'));
  }

  _defMethod(CredentialsContainer.prototype, 'get', function get(options) {
    var self = this;
    var st;
    try { st = _containerState(self); } catch (e) { return Promise.reject(e); }
    var doc = st.doc || globalThis.document;
    if (!_docFullyActive(doc)) {
      return Promise.reject(_domErr('The document is not fully active.', 'InvalidStateError'));
    }
    var opts = _normalizeGetOptions(options);
    var signal;
    try { signal = _signalOf(opts); } catch (eSig) { return Promise.reject(eSig); }
    var count = 0;
    try { count = _validateRequestMembers(opts); } catch (eReq) { return Promise.reject(eReq); }
    // WebIDL argument conversion of PublicKeyCredentialRequestOptions precedes
    // the signal-aborted step (SharedArrayBuffer badargs tests pass an aborted
    // signal while expecting TypeError). Other types keep abort precedence.
    if (signal && signal.aborted && !(count === 1 && opts.publicKey !== undefined)) {
      return Promise.reject(_abortSignalValue(signal));
    }
    if (count === 0) {
      return _runWithAbort(signal, function () {
        throw _domErr('No matching credential type found.', 'NotSupportedError');
      });
    }
    if (count > 1) {
      // The legacy password+federated combination is a valid request shape;
      // it reaches the fetch stage and requires user activation there.
      if (count === 2 && opts.password === true && opts.federated !== undefined) {
        if (_docIsOpaque(doc)) return Promise.reject(_domErr('Opaque origin is not allowed.', 'SecurityError'));
        if (!_topOriginMatches(doc)) return Promise.reject(_domErr('Cross-origin frame cannot access credentials.', 'NotAllowedError'));
        return _runWithAbort(signal, function () {
          if (!_userActivationActive()) throw _domErr('User activation is required.', 'NotAllowedError');
          var origin = _originKey(doc);
          for (var i = _storedCredentials.length - 1; i >= 0; i--) {
            var rec = _storedCredentials[i];
            if (!rec || rec.origin !== origin) continue;
            var ty = rec.credential && rec.credential.type;
            if (ty === 'password' || ty === 'federated') return rec.credential;
          }
          return null;
        });
      }
      return _runWithAbort(signal, function () {
        throw _domErr('Multiple credential types are not supported.', 'NotSupportedError');
      });
    }
    if (opts.password === true || opts.federated !== undefined) {
      // Valid combination password+federated is allowed to reach the fetch stage.
      var both = (opts.password === true && opts.federated !== undefined);
      if (_docIsOpaque(doc)) return Promise.reject(_domErr('Opaque origin is not allowed.', 'SecurityError'));
      if (!_topOriginMatches(doc)) return Promise.reject(_domErr('Cross-origin frame cannot access credentials.', 'NotAllowedError'));
      if (both && !_userActivationActive()) {
        return Promise.reject(_domErr('User activation is required.', 'NotAllowedError'));
      }
      return _runWithAbort(signal, function () {
        var origin = _originKey(doc);
        for (var i = _storedCredentials.length - 1; i >= 0; i--) {
          var rec = _storedCredentials[i];
          if (!rec || rec.origin !== origin) continue;
          var ty = rec.credential && rec.credential.type;
          if (opts.password === true && ty === 'password') return rec.credential;
          if (opts.federated !== undefined && ty === 'federated') return rec.credential;
        }
        if (both) throw _domErr('No matching credential.', 'NotAllowedError');
        return null;
      });
    }
    if (opts.publicKey !== undefined) {
      return _dispatchPublicKeyGet(opts, signal, doc);
    }
    if (opts.digital !== undefined) {
      return _dispatchDigitalGet(opts, signal, doc);
    }
    if (opts.identity !== undefined) {
      return _dispatchIdentityGet(opts, signal, doc);
    }
    if (opts.otp !== undefined) {
      if (typeof globalThis.__zwOtpCredentialGet === 'function') {
        return globalThis.__zwOtpCredentialGet(opts, signal, doc);
      }
      return _otpGet(opts, signal, doc);
    }
    return Promise.reject(_domErr('No matching credential type found.', 'NotSupportedError'));
  }, 0);

  _defMethod(CredentialsContainer.prototype, 'create', function create(options) {
    var self = this;
    var st;
    try { st = _containerState(self); } catch (e) { return Promise.reject(e); }
    var doc = st.doc || globalThis.document;
    if (!_docFullyActive(doc)) {
      return Promise.reject(_domErr('The document is not fully active.', 'InvalidStateError'));
    }
    var opts = _normalizeCreateOptions(options);
    var signal;
    try { signal = _signalOf(opts); } catch (eSig) { return Promise.reject(eSig); }
    var types = [];
    try { types = _validateCreateMembers(opts); } catch (eReq) { return Promise.reject(eReq); }
    if (signal && signal.aborted && !(types.length === 1 && types[0] === 'publicKey')) {
      return Promise.reject(_abortSignalValue(signal));
    }
    if (types.length === 0) {
      return _runWithAbort(signal, function () {
        throw _domErr('No matching credential type found.', 'NotSupportedError');
      });
    }
    if (types.length > 1) {
      return _runWithAbort(signal, function () {
        throw _domErr('Multiple credential types are not supported.', 'NotSupportedError');
      });
    }
    var type = types[0];
    if (type === 'password' || type === 'federated') {
      if (_docIsOpaque(doc)) return Promise.reject(_domErr('Opaque origin is not allowed.', 'SecurityError'));
      return _runWithAbort(signal, function () {
        var cred;
        if (type === 'password') cred = new PasswordCredential(opts.password);
        else cred = new FederatedCredential(opts.federated);
        try {
          _storedCredentials.push({ credential: cred, origin: _originKey(doc) });
        } catch (_eStore) {}
        return cred;
      });
    }
    if (type === 'publicKey') {
      return _dispatchPublicKeyCreate(opts, signal, doc);
    }
    if (type === 'digital') {
      return _dispatchDigitalCreate(opts, signal, doc);
    }
    return _runWithAbort(signal, function () {
      throw _domErr('The credential type is not supported.', 'NotSupportedError');
    });
  }, 0);

  _defMethod(CredentialsContainer.prototype, 'store', function store(credential) {
    var st;
    try { st = _containerState(this); } catch (e) { return Promise.reject(e); }
    var doc = st.doc || globalThis.document;
    if (!_docFullyActive(doc)) {
      return Promise.reject(_domErr('The document is not fully active.', 'InvalidStateError'));
    }
    if (arguments.length < 1) {
      return Promise.reject(_typeErr("Failed to execute 'store' on 'CredentialsContainer': 1 argument required, but only 0 present."));
    }
    if (!credential || (typeof credential !== 'object' && typeof credential !== 'function') ||
        !_hasOwn(credential, '_zwCredState')) {
      return Promise.reject(_typeErr("Failed to execute 'store' on 'CredentialsContainer': parameter 1 is not of type 'Credential'."));
    }
    var state = _credentialState(credential);
    if (state.type !== 'password' && state.type !== 'federated') {
      return Promise.reject(_domErr('Storing this credential type is not supported.', 'NotSupportedError'));
    }
    if (_docIsOpaque(doc)) return Promise.reject(_domErr('Opaque origin is not allowed.', 'SecurityError'));
    var origin = _originKey(doc);
    for (var i = 0; i < _storedCredentials.length; i++) {
      var rec = _storedCredentials[i];
      if (rec && rec.credential === credential) return Promise.resolve(undefined);
    }
    _storedCredentials.push({ credential: credential, origin: origin });
    return Promise.resolve(undefined);
  }, 1);

  _defMethod(CredentialsContainer.prototype, 'preventSilentAccess', function preventSilentAccess() {
    var st;
    try { st = _containerState(this); } catch (e) { return Promise.reject(e); }
    var doc = st.doc || globalThis.document;
    if (!_docFullyActive(doc)) {
      return Promise.reject(_domErr('The document is not fully active.', 'InvalidStateError'));
    }
    if (_docIsOpaque(doc)) return Promise.reject(_domErr('Opaque origin is not allowed.', 'SecurityError'));
    return Promise.resolve(undefined);
  }, 0);
  _sealInterface(CredentialsContainer, 'CredentialsContainer');

  // ===== navigator.credentials =====
  function _containerForNavigator(nav) {
    var doc = null;
    try { doc = nav.__zwOwnerDoc || globalThis.document; } catch (_eNd) { doc = globalThis.document; }
    var container = null;
    if (_containers && nav && (typeof nav === 'object' || typeof nav === 'function')) {
      try { container = _containers.get(nav) || null; } catch (_eGet) { container = null; }
      if (container && container._zwCredContainerState &&
          container._zwCredContainerState.doc === doc) return container;
    }
    container = new CredentialsContainer(_BRAND, { doc: doc, navigator: nav || null, origin: _originKey(doc) });
    if (_containers && nav && (typeof nav === 'object' || typeof nav === 'function')) {
      try { _containers.set(nav, container); } catch (_eSet) {}
    }
    return container;
  }
  if (typeof globalThis.Navigator === 'function' && globalThis.Navigator.prototype) {
    _defGetter(globalThis.Navigator.prototype, 'credentials', function () {
      if (!(this instanceof globalThis.Navigator)) throw _typeErr('Illegal invocation');
      var _nDoc = null;
      try { _nDoc = this.__zwOwnerDoc || null; } catch (_eNavDoc) { _nDoc = null; }
      if (_nDoc && typeof globalThis.__zwDocIsSecureContext === 'function' &&
          !globalThis.__zwDocIsSecureContext(_nDoc)) return undefined;
      return _containerForNavigator(this);
    });
  }
  if (globalThis.navigator && Object.prototype.hasOwnProperty.call(globalThis.navigator, 'credentials')) {
    try { delete globalThis.navigator.credentials; } catch (_eDelCred) {}
  }

  _expose('Credential', Credential);
  _expose('PasswordCredential', PasswordCredential);
  _expose('FederatedCredential', FederatedCredential);
  _expose('OTPCredential', OTPCredential);
  _expose('CredentialsContainer', CredentialsContainer);
  globalThis.__zwOtpCredentialGet = _otpGet;

  globalThis.__zwCredentialsCore = {
    brand: _BRAND,
    Credential: Credential,
    PasswordCredential: PasswordCredential,
    FederatedCredential: FederatedCredential,
    OTPCredential: OTPCredential,
    CredentialsContainer: CredentialsContainer,
    makeCredentialObject: _makeCredentialObject,
    docOrigin: _docOrigin,
    docFullyActive: _docFullyActive,
    docIsOpaque: _docIsOpaque,
    runWithAbort: _runWithAbort,
    abortSignalValue: _abortSignalValue,
    typeError: _typeErr,
    domError: _domErr
  };
})();
