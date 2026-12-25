// part78-webauthn.js — Web Authentication Level 3 (PublicKeyCredential)
// Credential creation/get, authenticator responses, JSON helpers and virtual
// authenticator automation.
// https://w3c.github.io/webauthn/

(function () {
  'use strict';
  if (globalThis.__zwWebAuthnInternal) return;
  if (globalThis.isSecureContext !== true) return;
  var core = globalThis.__zwCredentialsCore;
  if (!core) return;

  var _DOMExceptionCtor = globalThis.DOMException;
  var _TypeErrorCtor = globalThis.TypeError;
  var _virtualAuthenticators = [];
  var _virtualAuthSeq = 0;
  var _authenticatorSelectionInfo = null;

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
  function _typeErr(msg) { return new _TypeErrorCtor(String(msg)); }
  function _domErr(msg, name) {
    if (typeof _DOMExceptionCtor === 'function') {
      return new _DOMExceptionCtor(String(msg), String(name));
    }
    var e = new Error(String(msg)); e.name = String(name); return e;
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
  function _expose(name, value) {
    try {
      Object.defineProperty(globalThis, name, {
        value: value, writable: true, enumerable: false, configurable: true
      });
    } catch (_e) { globalThis[name] = value; }
  }
  function _bufferSourceBytes(value, label) {
    if (value === null || value === undefined) {
      throw _typeErr("The provided value is not of type 'BufferSource'.");
    }
    var tag = Object.prototype.toString.call(value);
    if (tag === '[object ArrayBuffer]' || value instanceof ArrayBuffer) {
      return new Uint8Array(value).slice();
    }
    if (typeof globalThis.SharedArrayBuffer === 'function' &&
        (value instanceof globalThis.SharedArrayBuffer ||
         tag === '[object SharedArrayBuffer]')) {
      throw _typeErr("The provided value is not of type 'BufferSource'.");
    }
    if (typeof ArrayBuffer !== 'undefined' && ArrayBuffer.isView(value)) {
      var buf = value.buffer;
      var btag = Object.prototype.toString.call(buf);
      if (typeof globalThis.SharedArrayBuffer === 'function' &&
          (buf instanceof globalThis.SharedArrayBuffer || btag === '[object SharedArrayBuffer]')) {
        throw _typeErr("The provided value is not of type 'BufferSource'.");
      }
      return new Uint8Array(buf, value.byteOffset, value.byteLength).slice();
    }
    throw _typeErr("The provided value is not of type 'BufferSource'.");
  }
  function _copyBuffer(bytes) {
    var buf = new ArrayBuffer(bytes.length);
    var view = new Uint8Array(buf);
    for (var i = 0; i < bytes.length; i++) view[i] = bytes[i];
    return buf;
  }
  function _concatBytes(parts) {
    var total = 0;
    for (var i = 0; i < parts.length; i++) total += parts[i].length;
    var out = new Uint8Array(total);
    var off = 0;
    for (var j = 0; j < parts.length; j++) {
      out.set(parts[j], off);
      off += parts[j].length;
    }
    return out;
  }
  function _utf8Bytes(text) {
    if (typeof globalThis.TextEncoder === 'function') {
      return new globalThis.TextEncoder().encode(String(text));
    }
    var s = unescape(encodeURIComponent(String(text)));
    var out = new Uint8Array(s.length);
    for (var i = 0; i < s.length; i++) out[i] = s.charCodeAt(i);
    return out;
  }
  function _utf8Decode(bytes) {
    if (typeof globalThis.TextDecoder === 'function') {
      return new globalThis.TextDecoder().decode(bytes);
    }
    var s = '';
    for (var i = 0; i < bytes.length; i++) s += String.fromCharCode(bytes[i]);
    try { return decodeURIComponent(escape(s)); } catch (_e) { return s; }
  }
  function _base64urlEncode(bytes) {
    var bin = '';
    for (var i = 0; i < bytes.length; i++) bin += String.fromCharCode(bytes[i]);
    var b64 = '';
    try { b64 = globalThis.btoa(bin); } catch (_e) { b64 = ''; }
    return b64.replace(/\+/g, '-').replace(/\//g, '_').replace(/=+$/, '');
  }
  function _base64urlDecode(str, errType, errName) {
    var s = String(str);
    if (!/^[A-Za-z0-9_-]*={0,2}$/.test(s) || s.length % 4 === 1) {
      throw _decodeError(errType, errName || 'EncodingError');
    }
    var noPad = s.replace(/=+$/, '');
    if (noPad.length % 4 === 1) throw _decodeError(errType, errName || 'EncodingError');
    var norm = noPad.replace(/-/g, '+').replace(/_/g, '/');
    while (norm.length % 4) norm += '=';
    var bin;
    try { bin = globalThis.atob(norm); } catch (_e) {
      throw _decodeError(errType, errName || 'EncodingError');
    }
    var out = new Uint8Array(bin.length);
    for (var i = 0; i < bin.length; i++) out[i] = bin.charCodeAt(i);
    return out;
  }
  function _decodeError(errType, errName) {
    if (errType === 'TypeError') return _typeErr('Invalid base64url string.');
    return _domErr('Invalid base64url string.', errName || 'EncodingError');
  }
  function _equalBytes(a, b) {
    if (!a || !b || a.length !== b.length) return false;
    for (var i = 0; i < a.length; i++) if (a[i] !== b[i]) return false;
    return true;
  }
  function _randomBytes(n) {
    var out = new Uint8Array(n);
    try { globalThis.crypto.getRandomValues(out); } catch (_e) {
      for (var i = 0; i < n; i++) out[i] = (i * 37 + 11) & 255;
    }
    return out;
  }
  function _sha256(bytes) {
    try {
      if (globalThis.crypto && globalThis.crypto.subtle && typeof globalThis.crypto.subtle.digest === 'function') {
        return globalThis.crypto.subtle.digest('SHA-256', bytes).then(function (buf) {
          return new Uint8Array(buf);
        }, function () { return null; });
      }
    } catch (_e) {}
    return Promise.resolve(null);
  }
  function _cborHead(major, n) {
    if (n < 24) return new Uint8Array([(major << 5) | n]);
    if (n < 256) return new Uint8Array([(major << 5) | 24, n]);
    if (n < 65536) return new Uint8Array([(major << 5) | 25, (n >> 8) & 255, n & 255]);
    return new Uint8Array([(major << 5) | 26, (n >>> 24) & 255, (n >>> 16) & 255, (n >>> 8) & 255, n & 255]);
  }
  function _cborInt(n) {
    var major = n >= 0 ? 0 : 1;
    var v = n >= 0 ? n : (-1 - n);
    return _cborHead(major, v);
  }
  function _cborBytes(bytes) {
    return _concatBytes([_cborHead(2, bytes.length), bytes]);
  }
  function _cborText(text) {
    var b = _utf8Bytes(text);
    return _concatBytes([_cborHead(3, b.length), b]);
  }
  function _cborMap(entries) {
    var parts = [_cborHead(5, entries.length)];
    for (var i = 0; i < entries.length; i++) {
      parts.push(entries[i][0], entries[i][1]);
    }
    return _concatBytes(parts);
  }
  function _cborArray(values) {
    var parts = [_cborHead(4, values.length)];
    for (var i = 0; i < values.length; i++) parts.push(values[i]);
    return _concatBytes(parts);
  }
  function _bytesEqualString(bytes, str) {
    var other = _utf8Bytes(str);
    return _equalBytes(bytes, other);
  }

  function _virtualAuthGetConfig() {
    for (var i = _virtualAuthenticators.length - 1; i >= 0; i--) {
      if (_virtualAuthenticators[i]) return _virtualAuthenticators[i];
    }
    return null;
  }
  function _configFor(selection) {
    var list = _virtualAuthenticators.slice().reverse();
    for (var i = 0; i < list.length; i++) {
      var a = list[i];
      if (!a) continue;
      var cfg = a.config || {};
      if (cfg.isUserConsenting === false) continue;
      if (selection) {
        var att = selection.authenticatorAttachment;
        if (att === 'platform' && cfg.transport !== 'internal') continue;
        if (att === 'cross-platform' && cfg.transport === 'internal') continue;
        var rk = selection.residentKey;
        var reqRk = selection.requireResidentKey === true;
        if ((rk === 'required' || reqRk) && !cfg.hasResidentKey) continue;
        var uv = selection.userVerification;
        if (uv === 'required' && !cfg.hasUserVerification) continue;
      }
      return a;
    }
    return null;
  }
  function _validRpId(rpId, doc) {
    if (rpId === null || rpId === undefined) return false;
    var s = String(rpId);
    if (!s || s !== rpId && typeof rpId !== 'string') s = String(rpId);
    if (/[\/:?#\s]/.test(s)) return false;
    if (!/^[A-Za-z0-9](?:[A-Za-z0-9-]{0,61}[A-Za-z0-9])?(?:\.[A-Za-z0-9](?:[A-Za-z0-9-]{0,61}[A-Za-z0-9])?)*$/.test(s)) return false;
    if (/^-/.test(s) || /^[0-9]/.test(s)) return false;
    var host = '';
    try {
      if (doc === globalThis.document && globalThis.location) host = String(globalThis.location.hostname);
      else host = String(new URL(core.docOrigin(doc) === 'null' ? 'https://invalid' : core.docOrigin(doc)).hostname);
    } catch (_eH) { host = ''; }
    if (!host) return false;
    return s === host || (host.length > s.length && host.slice(-(s.length + 1)) === '.' + s);
  }
  function _normalizeRpId(rpId, doc) {
    if (rpId === undefined) return _defaultRpId(doc);
    var s = String(rpId);
    if (!_validRpId(s, doc)) throw _domErr('The relying party ID is not a valid domain.', 'SecurityError');
    return s;
  }
  function _defaultRpId(doc) {
    try {
      if (doc === globalThis.document && globalThis.location) return String(globalThis.location.hostname);
      var o = core.docOrigin(doc);
      return new URL(o).hostname;
    } catch (_e) { return 'localhost'; }
  }
  function _validatePublicKeyCreateOptions(pk, doc) {
    if (!_isObject(pk)) throw _typeErr("The provided value is not of type 'PublicKeyCredentialCreationOptions'.");
    if (!_isObject(pk.rp)) throw _typeErr("Failed to read the 'rp' property: The provided value is not of type 'PublicKeyCredentialRpEntity'.");
    if (pk.rp.name === undefined) throw _typeErr("Failed to read the 'name' property from 'PublicKeyCredentialEntity': Required member is undefined.");
    String(pk.rp.name);
    var rpId = _normalizeRpId(pk.rp.id, doc);
    if (!_isObject(pk.user)) throw _typeErr("Failed to read the 'user' property: The provided value is not of type 'PublicKeyCredentialUserEntity'.");
    var userIdBytes;
    try { userIdBytes = _bufferSourceBytes(pk.user.id); } catch (_eUid) { throw _typeErr("Failed to read the 'id' property from 'PublicKeyCredentialUserEntity': The provided value is not of type 'BufferSource'."); }
    if (userIdBytes.length > 64) {
      throw _typeErr("The user id must be at most 64 bytes long.");
    }
    if (pk.user.name === undefined) throw _typeErr("Failed to read the 'name' property from 'PublicKeyCredentialUserEntity': Required member is undefined.");
    if (pk.user.displayName === undefined) throw _typeErr("Failed to read the 'displayName' property from 'PublicKeyCredentialUserEntity': Required member is undefined.");
    String(pk.user.name); String(pk.user.displayName);
    if (pk.challenge === undefined) throw _typeErr("Failed to read the 'challenge' property from 'PublicKeyCredentialCreationOptions': Required member is undefined.");
    var challenge = _bufferSourceBytes(pk.challenge);
    if (pk.pubKeyCredParams === undefined) throw _typeErr("Failed to read the 'pubKeyCredParams' property from 'PublicKeyCredentialCreationOptions': Required member is undefined.");
    if (!Array.isArray(pk.pubKeyCredParams)) {
      throw _typeErr("Failed to read the 'pubKeyCredParams' property from 'PublicKeyCredentialCreationOptions': The provided value is not of type 'sequence<PublicKeyCredentialParameters>'.");
    }
    var params = pk.pubKeyCredParams;
    var normParams = [];
    var hasPubKeyType = params.length === 0;
    var hasSupportedAlg = params.length === 0;
    for (var i = 0; i < params.length; i++) {
      var p = params[i];
      if (!_isObject(p)) throw _typeErr("Failed to read the 'pubKeyCredParams' property: element is not a dictionary.");
      if (p.type === undefined || p.alg === undefined) throw _typeErr("Failed to read 'PublicKeyCredentialParameters': Required member is undefined.");
      var ptype = String(p.type);
      var palg = Number(p.alg);
      if (!isFinite(palg)) palg = 0;
      normParams.push({ type: ptype, alg: palg });
      if (ptype === 'public-key') {
        hasPubKeyType = true;
        if (palg === -7 || palg === -35 || palg === -36 || palg === -257) hasSupportedAlg = true;
      }
    }
    var excl = [];
    if (pk.excludeCredentials !== undefined) {
      if (!Array.isArray(pk.excludeCredentials)) throw _typeErr("Failed to read the 'excludeCredentials' property: The provided value is not of type 'sequence<PublicKeyCredentialDescriptor>'.");
      for (var e = 0; e < pk.excludeCredentials.length; e++) {
        var d = pk.excludeCredentials[e];
        if (!_isObject(d)) throw _typeErr("Failed to read 'PublicKeyCredentialDescriptor'.");
        if (d.type === undefined || d.id === undefined) throw _typeErr("Failed to read 'PublicKeyCredentialDescriptor': Required member is undefined.");
        String(d.type);
        excl.push({ id: _bufferSourceBytes(d.id), type: String(d.type) });
      }
    }
    var sel = null;
    if (pk.authenticatorSelection !== undefined && pk.authenticatorSelection !== null) {
      if (!_isObject(pk.authenticatorSelection)) throw _typeErr("Failed to read the 'authenticatorSelection' property: The provided value is not of type 'AuthenticatorSelectionCriteria'.");
      sel = {
        authenticatorAttachment: pk.authenticatorSelection.authenticatorAttachment === undefined || pk.authenticatorSelection.authenticatorAttachment === null ? null : String(pk.authenticatorSelection.authenticatorAttachment),
        residentKey: pk.authenticatorSelection.residentKey === undefined || pk.authenticatorSelection.residentKey === null ? null : String(pk.authenticatorSelection.residentKey),
        requireResidentKey: Boolean(pk.authenticatorSelection.requireResidentKey),
        userVerification: pk.authenticatorSelection.userVerification === undefined || pk.authenticatorSelection.userVerification === null ? null : String(pk.authenticatorSelection.userVerification)
      };
    }
    var timeout;
    if (pk.timeout !== undefined) {
      timeout = Number(pk.timeout);
      if (!isFinite(timeout)) timeout = 0;
      timeout = timeout < 0 ? Math.ceil(timeout) : Math.floor(timeout);
      if (timeout < 0 || timeout > 4294967295) timeout = 0;
    }
    var attestation = pk.attestation === undefined ? 'none' : String(pk.attestation);
    if (attestation !== 'none' && attestation !== 'indirect' && attestation !== 'direct' && attestation !== 'enterprise') attestation = 'none';
    var hints = [];
    if (pk.hints !== undefined) {
      if (!Array.isArray(pk.hints)) throw _typeErr("Failed to read 'hints' property.");
      for (var h = 0; h < pk.hints.length; h++) hints.push(String(pk.hints[h]));
    }
    var ext;
    if (pk.extensions === undefined || pk.extensions === null) ext = {};
    else {
      if (!_isObject(pk.extensions)) throw _typeErr("The provided value is not of type 'AuthenticationExtensionsClientInputs'.");
      ext = pk.extensions;
    }
    return {
      rp: { id: rpId, name: String(pk.rp.name) },
      user: { id: userIdBytes, name: String(pk.user.name), displayName: String(pk.user.displayName) },
      challenge: challenge,
      pubKeyCredParams: normParams,
      hasPubKeyType: hasPubKeyType,
      hasSupportedAlg: hasSupportedAlg,
      excludeCredentials: excl,
      authenticatorSelection: sel,
      timeout: timeout,
      attestation: attestation,
      hints: hints,
      extensions: ext
    };
  }
  function _validatePublicKeyGetOptions(pk, doc) {
    if (!_isObject(pk)) throw _typeErr("The provided value is not of type 'PublicKeyCredentialRequestOptions'.");
    if (pk.challenge === undefined) throw _typeErr("Failed to read the 'challenge' property from 'PublicKeyCredentialRequestOptions': Required member is undefined.");
    var challenge = _bufferSourceBytes(pk.challenge);
    var rpId = _normalizeRpId(pk.rpId, doc);
    var allow = [];
    if (pk.allowCredentials !== undefined) {
      if (!Array.isArray(pk.allowCredentials)) throw _typeErr("Failed to read 'allowCredentials'.");
      for (var i = 0; i < pk.allowCredentials.length; i++) {
        var d = pk.allowCredentials[i];
        if (!_isObject(d)) throw _typeErr("Failed to read 'PublicKeyCredentialDescriptor'.");
        if (d.type === undefined || d.id === undefined) throw _typeErr("Failed to read 'PublicKeyCredentialDescriptor': Required member is undefined.");
        allow.push({ id: _bufferSourceBytes(d.id), type: String(d.type), transports: d.transports });
      }
    }
    var uv = pk.userVerification === undefined ? 'preferred' : String(pk.userVerification);
    var timeout;
    if (pk.timeout !== undefined) {
      timeout = Number(pk.timeout);
      if (!isFinite(timeout)) timeout = 0;
      timeout = timeout < 0 ? Math.ceil(timeout) : Math.floor(timeout);
      if (timeout < 0 || timeout > 4294967295) timeout = 0;
    }
    var hints = [];
    if (pk.hints !== undefined) {
      if (!Array.isArray(pk.hints)) throw _typeErr("Failed to read 'hints' property.");
      for (var h = 0; h < pk.hints.length; h++) hints.push(String(pk.hints[h]));
    }
    var ext;
    if (pk.extensions === undefined || pk.extensions === null) ext = {};
    else {
      if (!_isObject(pk.extensions)) throw _typeErr("The provided value is not of type 'AuthenticationExtensionsClientInputs'.");
      ext = pk.extensions;
    }
    return {
      challenge: challenge, rpId: rpId, allowCredentials: allow,
      userVerification: uv, timeout: timeout, hints: hints,
      extensions: ext
    };
  }

  // ===== Authenticator response classes =====
  function AuthenticatorResponse(token, state) {
    if (token !== _respBrand || !(this instanceof AuthenticatorResponse)) {
      throw _typeErr("Failed to construct 'AuthenticatorResponse': Illegal constructor.");
    }
    _putSlot(this, '_zwAuthRespState', state);
  }
  var _respBrand = {};
  _setFnMeta(AuthenticatorResponse, 'AuthenticatorResponse', 0);
  function _respState(obj) {
    if (!obj || !_hasOwn(obj, '_zwAuthRespState')) throw _typeErr('Illegal invocation');
    return obj._zwAuthRespState;
  }
  _defGetter(AuthenticatorResponse.prototype, 'clientDataJSON', function () {
    return _respState(this).clientDataJSON;
  });
  _sealInterface(AuthenticatorResponse, 'AuthenticatorResponse');

  function _makeAuthResponse(ctor, proto, state) {
    var obj = Object.create(proto);
    _putSlot(obj, '_zwAuthRespState', state);
    return obj;
  }
  function AuthenticatorAttestationResponse(token, state) {
    if (token !== _respBrand || !(this instanceof AuthenticatorAttestationResponse)) {
      throw _typeErr("Failed to construct 'AuthenticatorAttestationResponse': Illegal constructor.");
    }
    _putSlot(this, '_zwAuthRespState', state);
  }
  _setFnMeta(AuthenticatorAttestationResponse, 'AuthenticatorAttestationResponse', 0);
  AuthenticatorAttestationResponse.prototype = Object.create(AuthenticatorResponse.prototype);
  try { Object.defineProperty(AuthenticatorAttestationResponse.prototype, 'constructor', { value: AuthenticatorAttestationResponse, writable: true, enumerable: false, configurable: true }); } catch (_eAr1) {}
  _defGetter(AuthenticatorAttestationResponse.prototype, 'attestationObject', function () {
    return _respState(this).attestationObject;
  });
  _defMethod(AuthenticatorAttestationResponse.prototype, 'getTransports', function getTransports() {
    return _respState(this).transports.slice();
  }, 0);
  _defMethod(AuthenticatorAttestationResponse.prototype, 'getAuthenticatorData', function getAuthenticatorData() {
    return _respState(this).authenticatorData;
  }, 0);
  _defMethod(AuthenticatorAttestationResponse.prototype, 'getPublicKey', function getPublicKey() {
    return _respState(this).publicKey;
  }, 0);
  _defMethod(AuthenticatorAttestationResponse.prototype, 'getPublicKeyAlgorithm', function getPublicKeyAlgorithm() {
    return _respState(this).publicKeyAlgorithm;
  }, 0);
  _sealInterface(AuthenticatorAttestationResponse, 'AuthenticatorAttestationResponse',
    AuthenticatorResponse.prototype, AuthenticatorResponse);

  function AuthenticatorAssertionResponse(token, state) {
    if (token !== _respBrand || !(this instanceof AuthenticatorAssertionResponse)) {
      throw _typeErr("Failed to construct 'AuthenticatorAssertionResponse': Illegal constructor.");
    }
    _putSlot(this, '_zwAuthRespState', state);
  }
  _setFnMeta(AuthenticatorAssertionResponse, 'AuthenticatorAssertionResponse', 0);
  AuthenticatorAssertionResponse.prototype = Object.create(AuthenticatorResponse.prototype);
  try { Object.defineProperty(AuthenticatorAssertionResponse.prototype, 'constructor', { value: AuthenticatorAssertionResponse, writable: true, enumerable: false, configurable: true }); } catch (_eAr2) {}
  _defGetter(AuthenticatorAssertionResponse.prototype, 'authenticatorData', function () {
    return _respState(this).authenticatorData;
  });
  _defGetter(AuthenticatorAssertionResponse.prototype, 'signature', function () {
    return _respState(this).signature;
  });
  _defGetter(AuthenticatorAssertionResponse.prototype, 'userHandle', function () {
    return _respState(this).userHandle;
  });
  _sealInterface(AuthenticatorAssertionResponse, 'AuthenticatorAssertionResponse',
    AuthenticatorResponse.prototype, AuthenticatorResponse);

  function _responseToJSON(response) {
    if (!response || typeof response !== 'object') return {};
    var st = _respState(response);
    var out = {};
    out.clientDataJSON = _base64urlEncode(new Uint8Array(st.clientDataJSON));
    if (_hasOwn(st, 'attestationObject')) {
      out.attestationObject = _base64urlEncode(new Uint8Array(st.attestationObject));
      out.authenticatorData = _base64urlEncode(new Uint8Array(st.authenticatorData));
      if (st.publicKey !== null && st.publicKey !== undefined) {
        out.publicKey = _base64urlEncode(new Uint8Array(st.publicKey));
      }
      out.publicKeyAlgorithm = st.publicKeyAlgorithm;
      out.transports = st.transports.slice();
    } else {
      out.authenticatorData = _base64urlEncode(new Uint8Array(st.authenticatorData));
      out.signature = _base64urlEncode(new Uint8Array(st.signature));
      if (st.userHandle !== null && st.userHandle !== undefined) {
        out.userHandle = _base64urlEncode(new Uint8Array(st.userHandle));
      }
    }
    return out;
  }

  // ===== PublicKeyCredential =====
  var CredentialCtor = core.Credential;
  function PublicKeyCredential(token, state) {
    if (token !== _pkcBrand || !(this instanceof PublicKeyCredential)) {
      throw _typeErr("Failed to construct 'PublicKeyCredential': Illegal constructor.");
    }
    _putSlot(this, '_zwPkcState', state);
  }
  var _pkcBrand = {};
  _setFnMeta(PublicKeyCredential, 'PublicKeyCredential', 0);
  PublicKeyCredential.prototype = Object.create(CredentialCtor.prototype);
  try { Object.defineProperty(PublicKeyCredential.prototype, 'constructor', { value: PublicKeyCredential, writable: true, enumerable: false, configurable: true }); } catch (_ePk1) {}
  function _pkcState(obj) {
    if (!obj || !_hasOwn(obj, '_zwPkcState')) throw _typeErr('Illegal invocation');
    return obj._zwPkcState;
  }
  _defGetter(PublicKeyCredential.prototype, 'id', function () {
    return _pkcState(this).id;
  });
  _defGetter(PublicKeyCredential.prototype, 'type', function () {
    return _pkcState(this).type;
  });
  _defGetter(PublicKeyCredential.prototype, 'rawId', function () {
    return _pkcState(this).rawId;
  });
  _defGetter(PublicKeyCredential.prototype, 'response', function () {
    return _pkcState(this).response;
  });
  _defGetter(PublicKeyCredential.prototype, 'authenticatorAttachment', function () {
    return _pkcState(this).authenticatorAttachment;
  });
  _defMethod(PublicKeyCredential.prototype, 'getClientExtensionResults', function getClientExtensionResults() {
    var st = _pkcState(this);
    var src = st.clientExtensionResults || {};
    var out = {};
    for (var k in src) if (_hasOwn(src, k)) out[k] = src[k];
    return out;
  }, 0);
  _defMethod(PublicKeyCredential.prototype, 'toJSON', function toJSON() {
    var st = _pkcState(this);
    var out = {
      id: st.id,
      rawId: _base64urlEncode(new Uint8Array(st.rawId)),
      response: _responseToJSON(st.response),
      clientExtensionResults: this.getClientExtensionResults(),
      type: st.type
    };
    if (st.authenticatorAttachment !== null && st.authenticatorAttachment !== undefined) {
      out.authenticatorAttachment = st.authenticatorAttachment;
    }
    return out;
  }, 0);
  _sealInterface(PublicKeyCredential, 'PublicKeyCredential', CredentialCtor.prototype, CredentialCtor);

  function _makePublicKeyCredential(rawIdBytes, response, attachment, extensions) {
    var obj = Object.create(PublicKeyCredential.prototype);
    var state = {
      id: _base64urlEncode(rawIdBytes),
      type: 'public-key',
      rawId: _copyBuffer(rawIdBytes),
      response: response,
      authenticatorAttachment: attachment === undefined ? null : attachment,
      clientExtensionResults: extensions || {}
    };
    _putSlot(obj, '_zwPkcState', state);
    _putSlot(obj, '_zwCredState', { id: state.id, type: state.type });
    return obj;
  }
  function _makeAttestationResponse(clientDataBytes, attestationBytes, authDataBytes, publicKeyBytes, publicKeyAlg, transports) {
    return _makeAuthResponse(_respBrand, AuthenticatorAttestationResponse.prototype, {
      clientDataJSON: _copyBuffer(clientDataBytes),
      attestationObject: _copyBuffer(attestationBytes),
      authenticatorData: _copyBuffer(authDataBytes),
      publicKey: publicKeyBytes === null || publicKeyBytes === undefined ? null : _copyBuffer(publicKeyBytes),
      publicKeyAlgorithm: publicKeyAlg,
      transports: transports.slice()
    });
  }
  function _makeAssertionResponse(clientDataBytes, authDataBytes, signatureBytes, userHandleBytes) {
    return _makeAuthResponse(_respBrand, AuthenticatorAssertionResponse.prototype, {
      clientDataJSON: _copyBuffer(clientDataBytes),
      authenticatorData: _copyBuffer(authDataBytes),
      signature: _copyBuffer(signatureBytes),
      userHandle: userHandleBytes === null || userHandleBytes === undefined ? null : _copyBuffer(userHandleBytes)
    });
  }

  function _extractJsonBytes(value, label) {
    if (value === undefined) return undefined;
    if (typeof value !== 'string') {
      throw _typeErr("Failed to read the '" + label + "' property: The provided value is not of type 'Base64URLString'.");
    }
    return _base64urlDecode(value, 'DOMException', 'EncodingError');
  }
  function _convertJsonDescriptor(desc) {
    if (!_isObject(desc)) throw _typeErr("Failed to read 'PublicKeyCredentialDescriptorJSON'.");
    if (desc.type === undefined || desc.id === undefined) throw _typeErr("Failed to read 'PublicKeyCredentialDescriptorJSON': Required member is undefined.");
    var out = { type: String(desc.type), id: _extractJsonBytes(desc.id, 'id') };
    if (desc.transports !== undefined) {
      if (!Array.isArray(desc.transports)) throw _typeErr("Failed to read 'transports'.");
      out.transports = desc.transports.map(String);
    }
    return out;
  }
  function _convertPrfValuesJson(value) {
    if (value === undefined) return undefined;
    if (!_isObject(value)) throw _typeErr("Failed to read PRF values.");
    var out = {};
    if (value.first !== undefined) out.first = _extractJsonBytes(value.first, 'first');
    if (value.second !== undefined) out.second = _extractJsonBytes(value.second, 'second');
    return out;
  }
  function _convertExtensionsToJson(ext, isRequest) {
    if (ext === undefined) return undefined;
    if (!_isObject(ext)) throw _typeErr("Failed to read 'extensions'.");
    var out = {};
    for (var k in ext) {
      if (!_hasOwn(ext, k)) continue;
      var v = ext[k];
      if (k === 'largeBlob' && _isObject(v)) {
        var lb = {};
        if (v.support !== undefined) lb.support = String(v.support);
        if (v.read !== undefined) lb.read = Boolean(v.read);
        if (v.write !== undefined) lb.write = _extractJsonBytes(v.write, 'write');
        out.largeBlob = lb;
      } else if (k === 'credBlob' && v !== undefined) {
        out.credBlob = _extractJsonBytes(v, 'credBlob');
      } else if (k === 'prf' && _isObject(v)) {
        var prf = {};
        if (v.eval !== undefined) prf.eval = _convertPrfValuesJson(v.eval);
        if (v.evalByCredential !== undefined && _isObject(v.evalByCredential)) {
          var ebc = {};
          for (var ck in v.evalByCredential) {
            if (_hasOwn(v.evalByCredential, ck)) ebc[ck] = _convertPrfValuesJson(v.evalByCredential[ck]);
          }
          prf.evalByCredential = ebc;
        }
        out.prf = prf;
      } else {
        out[k] = v;
      }
    }
    return out;
  }
  var _CLIENT_CAPABILITIES = [
    'conditionalCreate', 'conditionalGet', 'hybridTransport', 'passkeyPlatformAuthenticator',
    'signalAllAcceptedCredentials', 'signalCurrentUserDetails', 'signalUnknownCredential',
    'userVerifyingPlatformAuthenticator'
  ];
  _defMethod(PublicKeyCredential, 'isConditionalMediationAvailable', function isConditionalMediationAvailable() {
    return Promise.resolve(true);
  }, 0);
  _defMethod(PublicKeyCredential, 'isUserVerifyingPlatformAuthenticatorAvailable', function isUserVerifyingPlatformAuthenticatorAvailable() {
    var found = false;
    for (var i = 0; i < _virtualAuthenticators.length; i++) {
      var cfg = _virtualAuthenticators[i] && _virtualAuthenticators[i].config || {};
      if (cfg.transport === 'internal' && cfg.hasUserVerification && cfg.isUserConsenting !== false) found = true;
    }
    return Promise.resolve(found);
  }, 0);
  _defMethod(PublicKeyCredential, 'getClientCapabilities', function getClientCapabilities() {
    var out = {};
    for (var i = 0; i < _CLIENT_CAPABILITIES.length; i++) out[_CLIENT_CAPABILITIES[i]] = true;
    return Promise.resolve(out);
  }, 0);
  _defMethod(PublicKeyCredential, 'parseCreationOptionsFromJSON', function parseCreationOptionsFromJSON(options) {
    if (arguments.length < 1 || !_isObject(options)) {
      throw _typeErr("Failed to execute 'parseCreationOptionsFromJSON' on 'PublicKeyCredential': The provided value is not of type 'PublicKeyCredentialCreationOptionsJSON'.");
    }
    if (!_isObject(options.rp) || !_isObject(options.user)) throw _typeErr("Failed to read required members.");
    if (options.user.id === undefined || options.challenge === undefined || options.pubKeyCredParams === undefined) {
      throw _typeErr("Failed to read required members.");
    }
    var out = {
      rp: { name: String(options.rp.name === undefined ? '' : options.rp.name) },
      user: {
        id: _extractJsonBytes(options.user.id, 'id'),
        name: String(options.user.name === undefined ? '' : options.user.name),
        displayName: String(options.user.displayName === undefined ? '' : options.user.displayName)
      },
      challenge: _extractJsonBytes(options.challenge, 'challenge'),
      pubKeyCredParams: Array.isArray(options.pubKeyCredParams) ? options.pubKeyCredParams.map(function (p) {
        return { type: String(p.type), alg: Number(p.alg) };
      }) : [],
      hints: Array.isArray(options.hints) ? options.hints.map(String) : [],
      attestation: options.attestation === undefined ? 'none' : String(options.attestation)
    };
    if (options.rp.id !== undefined) out.rp.id = String(options.rp.id);
    if (options.timeout !== undefined) out.timeout = Number(options.timeout);
    if (options.excludeCredentials !== undefined) {
      if (!Array.isArray(options.excludeCredentials)) throw _typeErr("Failed to read 'excludeCredentials'.");
      out.excludeCredentials = options.excludeCredentials.map(_convertJsonDescriptor);
    }
    if (options.authenticatorSelection !== undefined && options.authenticatorSelection !== null) {
      out.authenticatorSelection = options.authenticatorSelection;
    }
    if (options.attestationFormats !== undefined) out.attestationFormats = Array.isArray(options.attestationFormats) ? options.attestationFormats.map(String) : [];
    if (options.extensions !== undefined) out.extensions = _convertExtensionsToJson(options.extensions, false);
    return out;
  }, 1);
  _defMethod(PublicKeyCredential, 'parseRequestOptionsFromJSON', function parseRequestOptionsFromJSON(options) {
    if (arguments.length < 1 || !_isObject(options)) {
      throw _typeErr("Failed to execute 'parseRequestOptionsFromJSON' on 'PublicKeyCredential': The provided value is not of type 'PublicKeyCredentialRequestOptionsJSON'.");
    }
    if (options.challenge === undefined) throw _typeErr("Failed to read the 'challenge' property.");
    var out = {
      challenge: _extractJsonBytes(options.challenge, 'challenge'),
      allowCredentials: [],
      userVerification: options.userVerification === undefined ? 'preferred' : String(options.userVerification),
      hints: Array.isArray(options.hints) ? options.hints.map(String) : []
    };
    if (options.timeout !== undefined) out.timeout = Number(options.timeout);
    if (options.rpId !== undefined) out.rpId = String(options.rpId);
    if (options.allowCredentials !== undefined) {
      if (!Array.isArray(options.allowCredentials)) throw _typeErr("Failed to read 'allowCredentials'.");
      out.allowCredentials = options.allowCredentials.map(_convertJsonDescriptor);
    }
    if (options.extensions !== undefined) out.extensions = _convertExtensionsToJson(options.extensions, true);
    return out;
  }, 1);
  function _validateSignalBase(options, needCredentialId, needAll, needUserDetails) {
    if (!_isObject(options)) throw _typeErr("options is not a dictionary.");
    if (options.rpId === undefined) throw _typeErr("rpId required.");
    var rpId = String(options.rpId);
    if (!_validRpId(rpId, globalThis.document)) throw _domErr('Invalid RP ID.', 'SecurityError');
    var out = { rpId: rpId };
    if (needCredentialId) {
      if (options.credentialId === undefined) throw _typeErr("credentialId required.");
      out.credentialId = _base64urlDecode(options.credentialId, 'TypeError');
    }
    if (needAll || needUserDetails) {
      if (options.userId === undefined) throw _typeErr("userId required.");
      out.userId = _base64urlDecode(options.userId, 'TypeError');
    }
    if (needAll) {
      if (options.allAcceptedCredentialIds === undefined || !Array.isArray(options.allAcceptedCredentialIds)) throw _typeErr("allAcceptedCredentialIds must be a sequence.");
      out.allAcceptedCredentialIds = options.allAcceptedCredentialIds.map(function (v) { return _base64urlDecode(v, 'TypeError'); });
    }
    if (needUserDetails) {
      if (options.name === undefined || options.displayName === undefined) throw _typeErr("name and displayName required.");
      out.name = String(options.name);
      out.displayName = String(options.displayName);
    }
    return out;
  }
  _defMethod(PublicKeyCredential, 'signalUnknownCredential', function signalUnknownCredential(options) {
    var req;
    try { req = _validateSignalBase(options, true, false, false); } catch (e) { return Promise.reject(e); }
    for (var i = 0; i < _virtualAuthenticators.length; i++) {
      var auth = _virtualAuthenticators[i];
      if (!auth) continue;
      auth.credentials = (auth.credentials || []).filter(function (cred) {
        if (!cred || cred.rpId !== req.rpId) return true;
        return !_equalBytes(cred.rawId, req.credentialId);
      });
    }
    return Promise.resolve(undefined);
  }, 1);
  _defMethod(PublicKeyCredential, 'signalAllAcceptedCredentials', function signalAllAcceptedCredentials(options) {
    var req;
    try { req = _validateSignalBase(options, false, true, false); } catch (e) { return Promise.reject(e); }
    for (var i = 0; i < _virtualAuthenticators.length; i++) {
      var auth = _virtualAuthenticators[i];
      if (!auth) continue;
      auth.credentials = (auth.credentials || []).filter(function (cred) {
        if (!cred || cred.rpId !== req.rpId) return true;
        if (!cred.userHandle || !_equalBytes(cred.userHandle, req.userId)) return true;
        for (var j = 0; j < req.allAcceptedCredentialIds.length; j++) {
          if (_equalBytes(cred.rawId, req.allAcceptedCredentialIds[j])) return true;
        }
        return false;
      });
    }
    return Promise.resolve(undefined);
  }, 1);
  _defMethod(PublicKeyCredential, 'signalCurrentUserDetails', function signalCurrentUserDetails(options) {
    var req;
    try { req = _validateSignalBase(options, false, false, true); } catch (e) { return Promise.reject(e); }
    for (var i = 0; i < _virtualAuthenticators.length; i++) {
      var auth = _virtualAuthenticators[i];
      if (!auth) continue;
      for (var j = 0; j < (auth.credentials || []).length; j++) {
        var cred = auth.credentials[j];
        if (!cred || cred.rpId !== req.rpId) continue;
        if (!cred.userHandle || !_equalBytes(cred.userHandle, req.userId)) continue;
        cred.userName = req.name;
        cred.userDisplayName = req.displayName;
      }
    }
    return Promise.resolve(undefined);
  }, 1);

  // ===== Virtual authenticator generation =====
  function _rawSigToDer(raw) {
    try {
      if (!raw || raw.length !== 64) return raw;
      function encInt(bytes) {
        var start = 0;
        while (start < bytes.length - 1 && bytes[start] === 0) start++;
        var body = bytes.slice(start);
        if (body[0] & 0x80) {
          var b2 = new Uint8Array(body.length + 1); b2[0] = 0; b2.set(body, 1); body = b2;
        }
        return _concatBytes([new Uint8Array([0x02, body.length]), body]);
      }
      var r = encInt(raw.slice(0, 32));
      var s = encInt(raw.slice(32));
      var seq = _concatBytes([r, s]);
      if (seq.length < 128) {
        return _concatBytes([new Uint8Array([0x30, seq.length]), seq]);
      }
      return _concatBytes([new Uint8Array([0x30, 0x81, seq.length]), seq]);
    } catch (_eDer) { return raw; }
  }
  function _generateKeyMaterial() {
    var pairPromise;
    try {
      if (globalThis.crypto && globalThis.crypto.subtle && typeof globalThis.crypto.subtle.generateKey === 'function') {
        pairPromise = globalThis.crypto.subtle.generateKey(
          { name: 'ECDSA', namedCurve: 'P-256' }, true, ['sign', 'verify']);
      }
    } catch (_eGen) {}
    if (!pairPromise) {
      return Promise.resolve({
        privateKey: null, publicKey: null,
        x: _randomBytes(32), y: _randomBytes(32),
        spki: null
      });
    }
    return pairPromise.then(function (pair) {
      var exported = [];
      try { exported.push(globalThis.crypto.subtle.exportKey('jwk', pair.publicKey)); } catch (_e1) { exported.push(Promise.resolve(null)); }
      try { exported.push(globalThis.crypto.subtle.exportKey('spki', pair.publicKey)); } catch (_e2) { exported.push(Promise.resolve(null)); }
      return Promise.all(exported).then(function (vals) {
        var jwk = vals[0] || {};
        var spki = vals[1] ? new Uint8Array(vals[1]) : null;
        var x = _randomBytes(32), y = _randomBytes(32);
        if (jwk && jwk.x && jwk.y) {
          try { x = _base64urlDecode(jwk.x, 'DOMException', 'EncodingError'); y = _base64urlDecode(jwk.y, 'DOMException', 'EncodingError'); } catch (_eXy) {}
        }
        return { privateKey: pair.privateKey, publicKey: pair.publicKey, x: x, y: y, spki: spki };
      });
    }, function () {
      return { privateKey: null, publicKey: null, x: _randomBytes(32), y: _randomBytes(32), spki: null };
    });
  }
  function _spkiFromCoordinates(x, y) {
    var prefix = new Uint8Array([
      0x30, 0x59, 0x30, 0x13, 0x06, 0x07, 0x2a, 0x86, 0x48, 0xce, 0x3d, 0x02, 0x01,
      0x06, 0x08, 0x2a, 0x86, 0x48, 0xce, 0x3d, 0x03, 0x01, 0x07, 0x03, 0x42, 0x00, 0x04
    ]);
    function pad32(v) {
      var out = new Uint8Array(32);
      if (v && v.length) out.set(v.slice(-32), 32 - Math.min(32, v.length));
      return out;
    }
    return _concatBytes([prefix, pad32(x), pad32(y)]);
  }
  function _cosePublicKey(x, y) {
    var xb = new Uint8Array(32), yb = new Uint8Array(32);
    try {
      if (x && x.length) xb.set(x.slice(-32), 32 - Math.min(32, x.length));
      if (y && y.length) yb.set(y.slice(-32), 32 - Math.min(32, y.length));
    } catch (_ePad) {}
    return _cborMap([
      [_cborInt(1), _cborInt(2)],
      [_cborInt(3), _cborInt(-7)],
      [_cborInt(-1), _cborInt(1)],
      [_cborInt(-2), _cborBytes(xb)],
      [_cborInt(-3), _cborBytes(yb)]
    ]);
  }
  function _transportAttachment(cfg) {
    return cfg && cfg.transport === 'internal' ? 'platform' : 'cross-platform';
  }
  function _makeAttAuthData(rpId, flags, signCount, credIdBytes, keyMaterial) {
    return _sha256(_utf8Bytes(rpId)).then(function (rpHash) {
      if (!rpHash) rpHash = new Uint8Array(32);
      var count = new Uint8Array(4);
      count[0] = (signCount >>> 24) & 255; count[1] = (signCount >>> 16) & 255;
      count[2] = (signCount >>> 8) & 255; count[3] = signCount & 255;
      var aaguid = new Uint8Array(16);
      var len = new Uint8Array(2);
      len[0] = (credIdBytes.length >> 8) & 255; len[1] = credIdBytes.length & 255;
      var cose = _cosePublicKey(keyMaterial.x, keyMaterial.y);
      return {
        hash: rpHash,
        bytes: _concatBytes([rpHash, new Uint8Array([flags]), count, aaguid, len, credIdBytes, cose])
      };
    });
  }
  function _makeResultFlags(cfg, selection) {
    var flags = 0x01; // UP
    if (cfg && cfg.hasUserVerification && cfg.isUserVerified !== false) flags |= 0x04;
    if (cfg && cfg.hasUserVerification && cfg.isUserVerified === false && selection && selection.userVerification === 'required') {
      // Authenticator config indicates user verification is configured, but
      // virtual testdriver isUserVerified is false; UV false.
    }
    return flags;
  }
  function _clientDataObject(type, challengeBytes, doc) {
    var origin = 'null';
    try {
      if (doc === globalThis.document && globalThis.location) origin = String(globalThis.location.origin);
      else origin = core.docOrigin(doc);
    } catch (_eO) {}
    return { type: type, challenge: _base64urlEncode(challengeBytes), origin: origin, crossOrigin: false };
  }
  function _extDictionary(value, label) {
    if (value === undefined || value === null) return {};
    if (!_isObject(value)) throw _typeErr("The provided value is not of type '" + label + "'.");
    return value;
  }
  function _supportsExtension(cfg, name) {
    try { return !!(cfg && Array.isArray(cfg.extensions) && cfg.extensions.indexOf(name) >= 0); } catch (_eExtSup) { return false; }
  }
  function _prfOutputBytes(input) {
    var bytes = _bufferSourceBytes(input);
    var out = new Uint8Array(32);
    var h = 2166136261 >>> 0;
    for (var i = 0; i < bytes.length; i++) { h ^= bytes[i]; h = Math.imul(h, 16777619) >>> 0; }
    for (var j = 0; j < 32; j++) {
      out[j] = (h >>> ((j % 4) * 8)) & 255;
      h = Math.imul(h ^ (j + 1), 16777619) >>> 0;
    }
    return _copyBuffer(out);
  }
  function _prfResultsFromInput(ev) {
    var e = _extDictionary(ev, 'AuthenticationExtensionsPRFValues');
    var out = {};
    if (e.first !== undefined) out.first = _prfOutputBytes(e.first);
    if (e.second !== undefined) out.second = _prfOutputBytes(e.second);
    return out;
  }
  function _processCreateExtensions(ext, cfg, ctx) {
    ext = _extDictionary(ext, 'AuthenticationExtensionsClientInputs');
    var out = {};
    if (ext.appid !== undefined || ext.appidExclude !== undefined) {
      throw _domErr('The appid extension is not supported.', 'NotSupportedError');
    }
    if (ext.remoteDesktopClientOverride !== undefined) {
      throw _domErr('The remoteDesktopClientOverride extension is not authorized.', 'NotAllowedError');
    }
    if (ext.credProps === true) {
      var sel = ctx.authenticatorSelection || {};
      var proto = String((cfg && cfg.protocol) || '');
      var hasRes = !!(cfg && cfg.hasResidentKey);
      var hasRk = true, rkVal = false;
      if (hasRes && proto.indexOf('ctap2') === 0) {
        if (sel.requireResidentKey === true || sel.residentKey === 'required' || sel.residentKey === 'preferred') rkVal = true;
        else if (proto !== 'ctap2_1' && sel.residentKey === 'discouraged') hasRk = false;
      }
      out.credProps = hasRk ? { rk: rkVal } : {};
      ctx._credPropsRk = hasRk && rkVal;
    }
    if (ext.largeBlob !== undefined) {
      var lb = _extDictionary(ext.largeBlob, 'AuthenticationExtensionsLargeBlobInputs');
      var supportsLb = _supportsExtension(cfg, 'largeBlob');
      if (!supportsLb) {
        if (lb.read === true || lb.write !== undefined) throw _domErr('largeBlob write/read are not supported by the authenticator.', 'NotSupportedError');
        if (lb.support === 'required') throw _domErr('largeBlob support is required but not available.', 'NotAllowedError');
        out.largeBlob = { supported: false };
      } else {
        out.largeBlob = { supported: true };
        if (lb.write !== undefined) {
          ctx._largeBlob = _bufferSourceBytes(lb.write);
          out.largeBlob.written = true;
        }
      }
    }
    if (ext.prf !== undefined) {
      var prf = _extDictionary(ext.prf, 'AuthenticationExtensionsPRFInputs');
      if (prf.evalByCredential !== undefined) {
        throw _domErr('evalByCredential is not supported at registration.', 'NotSupportedError');
      }
      var supportsPrf = _supportsExtension(cfg, 'prf');
      var prfOut = { enabled: supportsPrf };
      if (supportsPrf && prf.eval !== undefined) {
        prfOut.results = _prfResultsFromInput(prf.eval);
      }
      out.prf = prfOut;
    }
    if (ext.credBlob !== undefined) {
      var credBlob = _bufferSourceBytes(ext.credBlob);
      var supportsCredBlob = _supportsExtension(cfg, 'credBlob');
      out.credBlob = supportsCredBlob;
      if (supportsCredBlob) ctx._credBlob = credBlob;
    }
    if (ext.minPinLength === true && _supportsExtension(cfg, 'minPinLength')) {
      ctx._minPinLength = true;
    }
    return out;
  }
  function _validateGetExtensions(ext, cfg, ctx) {
    ext = _extDictionary(ext, 'AuthenticationExtensionsClientInputs');
    if (ext.credProps !== undefined) throw _domErr('credProps is only supported at registration.', 'NotSupportedError');
    if (ext.payment !== undefined) throw _domErr('payment is only supported at registration.', 'NotAllowedError');
    if (ext.remoteDesktopClientOverride !== undefined) throw _domErr('The remoteDesktopClientOverride extension is not authorized.', 'NotAllowedError');
    if (ext.prf !== undefined) {
      var prf = _extDictionary(ext.prf, 'AuthenticationExtensionsPRFInputs');
      if (prf.eval !== undefined) {
        var ev = _extDictionary(prf.eval, 'AuthenticationExtensionsPRFValues');
        if (ev.first !== undefined) _bufferSourceBytes(ev.first);
        if (ev.second !== undefined) _bufferSourceBytes(ev.second);
      }
      if (prf.evalByCredential !== undefined) {
        if (!ctx.allowCredentials.length) throw _domErr('evalByCredential requires allowCredentials.', 'NotSupportedError');
        var map = _extDictionary(prf.evalByCredential, 'record<DOMString, AuthenticationExtensionsPRFValues>');
        for (var key in map) {
          if (!_hasOwn(map, key)) continue;
          var rawKey;
          try { rawKey = _base64urlDecode(key, 'DOMException', 'SyntaxError'); } catch (_eKey) { throw _domErr('Invalid base64url credential ID in evalByCredential.', 'SyntaxError'); }
          var allowMatch = false;
          for (var i = 0; i < ctx.allowCredentials.length; i++) {
            if (ctx.allowCredentials[i].type === 'public-key' && _equalBytes(ctx.allowCredentials[i].id, rawKey)) { allowMatch = true; break; }
          }
          if (!allowMatch) throw _domErr('evalByCredential entry does not match allowCredentials.', 'SyntaxError');
          var pev = _extDictionary(map[key], 'AuthenticationExtensionsPRFValues');
          if (pev.first !== undefined) _bufferSourceBytes(pev.first);
          if (pev.second !== undefined) _bufferSourceBytes(pev.second);
        }
      }
    }
    if (ext.largeBlob !== undefined) {
      var lb = _extDictionary(ext.largeBlob, 'AuthenticationExtensionsLargeBlobInputs');
      if (lb.write !== undefined) _bufferSourceBytes(lb.write);
      var supportsLb = _supportsExtension(cfg, 'largeBlob');
      if (!supportsLb) {
        if (lb.support !== undefined) throw _domErr('largeBlob support is not available.', 'NotSupportedError');
        if (lb.read === true && lb.write !== undefined) throw _domErr('largeBlob read/write are not supported by the authenticator.', 'NotSupportedError');
      }
    }
  }
  function _buildGetExtensions(ext, cfg, ctx, chosen) {
    ext = _extDictionary(ext, 'AuthenticationExtensionsClientInputs');
    var out = {};
    if (ext.prf !== undefined) {
      var prf = _extDictionary(ext.prf, 'AuthenticationExtensionsPRFInputs');
      var supportsPrf = _supportsExtension(cfg, 'prf');
      var prfOut = { enabled: supportsPrf };
      if (supportsPrf) {
        var results = null;
        if (prf.eval !== undefined) results = _prfResultsFromInput(prf.eval);
        if (prf.evalByCredential !== undefined) {
          var map = prf.evalByCredential;
          var match = null;
          for (var key in map) {
            if (!_hasOwn(map, key)) continue;
            var rawKey = _base64urlDecode(key, 'DOMException', 'SyntaxError');
            if (_equalBytes(chosen.rawId, rawKey)) { match = map[key]; break; }
          }
          if (match !== null && match !== undefined) results = _prfResultsFromInput(match);
        }
        if (results !== null) prfOut.results = results;
      }
      out.prf = prfOut;
    }
    if (ext.largeBlob !== undefined) {
      var lb = _extDictionary(ext.largeBlob, 'AuthenticationExtensionsLargeBlobInputs');
      var supportsLb = _supportsExtension(cfg, 'largeBlob');
      if (!supportsLb) {
        if (lb.write !== undefined) out.largeBlob = { written: false };
        else out.largeBlob = {};
      } else if (lb.write !== undefined) {
        chosen.largeBlob = _bufferSourceBytes(lb.write);
        out.largeBlob = { written: true };
      } else if (lb.read === true) {
        out.largeBlob = {};
        if (chosen.largeBlob) out.largeBlob.blob = _copyBuffer(chosen.largeBlob);
      } else {
        out.largeBlob = {};
      }
    }
    if (ext.getCredBlob === true) {
      var supportsCredBlob = _supportsExtension(cfg, 'credBlob');
      if (supportsCredBlob) out.getCredBlob = chosen.credBlob ? _copyBuffer(chosen.credBlob) : new ArrayBuffer(0);
      else out.getCredBlob = false;
    }
    return out;
  }

  function _checkCrossOriginCreatePolicy(doc) {
    if (!doc || doc === globalThis.document) return;
    var origin = '';
    var topOrigin = '';
    try { origin = String(core.docOrigin(doc) || ''); } catch (_eCo1) { origin = ''; }
    try { topOrigin = String(globalThis.location && globalThis.location.origin || ''); } catch (_eCo2) { topOrigin = ''; }
    if (!origin || !topOrigin || origin === topOrigin) return;
    var allow = '';
    try {
      if (typeof globalThis.__zwWebMcpFrameAllowFor === 'function') {
        allow = String(globalThis.__zwWebMcpFrameAllowFor(doc) || '');
      }
    } catch (_eCoAllow) { allow = ''; }
    var allows = /(^|[;,\s"'])publickey-credentials-create(?=$|[;,\s"'])/i.test(allow);
    if (!allows) throw _domErr('The publickey-credentials-create feature is not enabled in this document.', 'NotAllowedError');
    var fwin = null;
    try { fwin = doc.__zwFrameWin439 || null; } catch (_eCoWin) { fwin = null; }
    var active = false;
    try {
      if (typeof globalThis.__zwFrameUserActivationActive === 'function') {
        active = globalThis.__zwFrameUserActivationActive(fwin) === true;
      }
    } catch (_eCoAct) { active = false; }
    if (!active) throw _domErr('User activation is required in this frame.', 'NotAllowedError');
    try {
      if (typeof globalThis.__zwConsumeFrameUserActivation === 'function') {
        globalThis.__zwConsumeFrameUserActivation(fwin);
      }
    } catch (_eCoConsume) {}
  }
  function _createPublicKey(options, signal, doc) {
    var ctx;
    try {
      if (core.docIsOpaque(doc)) throw _domErr('Opaque origin is not allowed.', 'SecurityError');
      ctx = _validatePublicKeyCreateOptions(options.publicKey, doc);
    } catch (eVal) { return Promise.reject(eVal); }
    return core.runWithAbort(signal, function () {
      _checkCrossOriginCreatePolicy(doc);
      if (!ctx.hasPubKeyType) throw _domErr('No supported public-key credential type was requested.', 'NotSupportedError');
      if (!ctx.hasSupportedAlg) throw _domErr('No supported public-key algorithm was requested.', 'NotAllowedError');
      var selected = _configFor(ctx.authenticatorSelection);
      if (!selected) throw _domErr('No authenticator is available for the requested options.', 'NotAllowedError');
      if (selected.config && selected.config.isUserConsenting === false) {
        throw _domErr('User declined the request.', 'NotAllowedError');
      }
      var extOut = _processCreateExtensions(ctx.extensions, selected.config, ctx);
      for (var e = 0; e < ctx.excludeCredentials.length; e++) {
        var creds = selected.credentials || [];
        for (var j = 0; j < creds.length; j++) {
          if (_equalBytes(creds[j].rawId, ctx.excludeCredentials[e].id)) {
            throw _domErr('The credential is already registered.', 'InvalidStateError');
          }
        }
      }
      var credId = _randomBytes(16);
      var flags = _makeResultFlags(selected.config, ctx.authenticatorSelection);
      return _generateKeyMaterial().then(function (keyMat) {
        if (signal && signal.aborted) throw core.abortSignalValue(signal);
        return _makeAttAuthData(ctx.rp.id, flags, 0, credId, keyMat).then(function (authData) {
          var authBytes = authData.bytes;
          if (ctx._minPinLength) authBytes = _concatBytes([authBytes, _utf8Bytes('minPinLength')]);
          var clientDataBytes = _utf8Bytes(JSON.stringify(_clientDataObject('webauthn.create', ctx.challenge, doc)));
          var attObj = _cborMap([
            [_cborText('fmt'), _cborText('none')],
            [_cborText('attStmt'), _cborMap([])],
            [_cborText('authData'), _cborBytes(authBytes)]
          ]);
          var transports = [];
          if (selected.config && selected.config.transport) transports.push(String(selected.config.transport));
          var publicKey = keyMat.spki || _spkiFromCoordinates(keyMat.x, keyMat.y);
          var response = _makeAttestationResponse(clientDataBytes, attObj, authBytes, publicKey, -7, transports);
          var attachment = _transportAttachment(selected.config);
          var resident = Boolean(selected.config && selected.config.hasResidentKey) &&
            Boolean(ctx.authenticatorSelection &&
              (ctx.authenticatorSelection.residentKey === 'required' || ctx.authenticatorSelection.requireResidentKey === true));
          if (ctx._credPropsRk) resident = true;
          var credRecord = {
            rawId: credId.slice(), rpId: ctx.rp.id, privateKey: keyMat.privateKey,
            signCount: 0, userHandle: ctx.user.id.slice(),
            userName: ctx.user.name, userDisplayName: ctx.user.displayName,
            isResidentCredential: resident,
            transports: transports.slice(), attachment: attachment, extensions: extOut,
            credBlob: ctx._credBlob ? ctx._credBlob.slice() : null,
            largeBlob: ctx._largeBlob ? ctx._largeBlob.slice() : null
          };
          selected.credentials = selected.credentials || [];
          selected.credentials.push(credRecord);
          return _makePublicKeyCredential(credId, response, attachment, extOut);
        });
      });
    });
  }
  function _signWithKey(credRecord, data) {
    try {
      if (credRecord.privateKey && globalThis.crypto && globalThis.crypto.subtle &&
          typeof globalThis.crypto.subtle.sign === 'function') {
        return globalThis.crypto.subtle.sign({ name: 'ECDSA', hash: { name: 'SHA-256' } }, credRecord.privateKey, data)
          .then(function (sig) { return _rawSigToDer(new Uint8Array(sig)); })
          .catch(function () { return _randomBytes(72); });
      }
    } catch (_eSign) {}
    return Promise.resolve(_randomBytes(72));
  }
  function _getPublicKey(options, signal, doc) {
    var ctx;
    try {
      if (core.docIsOpaque(doc)) throw _domErr('Opaque origin is not allowed.', 'SecurityError');
      ctx = _validatePublicKeyGetOptions(options.publicKey, doc);
    } catch (eVal) { return Promise.reject(eVal); }
    var _uiMode = options.uiMode === undefined ? 'default' : String(options.uiMode);
    var _mediation = options.mediation === undefined ? 'optional' : String(options.mediation);
    return core.runWithAbort(signal, function () {
      if (_uiMode === 'immediate') {
        if (_mediation === 'conditional') {
          throw _domErr('uiMode "immediate" cannot be used with conditional mediation.', 'NotSupportedError');
        }
        if (ctx.allowCredentials.length > 0) {
          throw _domErr('Immediate mediation does not allow allowCredentials.', 'NotAllowedError');
        }
        var _act = false;
        try {
          if (typeof globalThis.__zwUserActivationIsActive === 'function') {
            _act = globalThis.__zwUserActivationIsActive() === true;
          }
        } catch (_eUiAct) {}
        if (!_act) {
          try {
            if (globalThis.navigator && globalThis.navigator.userActivation &&
                globalThis.navigator.userActivation.isActive === true) _act = true;
          } catch (_eUiAct2) {}
        }
        if (!_act) throw _domErr('User activation is required for immediate mediation.', 'NotAllowedError');
        try {
          if (typeof globalThis.__zwConsumeUserActivation === 'function') {
            globalThis.__zwConsumeUserActivation();
          }
        } catch (_eUiConsume) {}
      }
      var selected = null;
      for (var ai = _virtualAuthenticators.length - 1; ai >= 0; ai--) {
        var a = _virtualAuthenticators[ai];
        if (!a) continue;
        var cfg = a.config || {};
        if (cfg.isUserConsenting === false) continue;
        if (ctx.userVerification === 'required' && !cfg.hasUserVerification) continue;
        selected = a;
        break;
      }
      if (!selected) throw _domErr('No authenticator is available.', 'NotAllowedError');
      _validateGetExtensions(ctx.extensions, selected.config, ctx);
      var creds = selected.credentials || [];
      var chosen = null;
      if (ctx.allowCredentials.length) {
        for (var i = 0; i < ctx.allowCredentials.length && !chosen; i++) {
          var allow = ctx.allowCredentials[i];
          if (allow.type !== 'public-key') continue;
          for (var j = 0; j < creds.length; j++) {
            if (creds[j].rpId === ctx.rpId && _equalBytes(creds[j].rawId, allow.id)) { chosen = creds[j]; break; }
          }
        }
      } else {
        for (var k = creds.length - 1; k >= 0; k--) {
          if (creds[k].rpId === ctx.rpId && creds[k].isResidentCredential) { chosen = creds[k]; break; }
        }
      }
      if (!chosen) throw _domErr('No matching credential found.', 'NotAllowedError');
      var extent = _buildGetExtensions(ctx.extensions, selected.config, ctx, chosen);
      var flags = 0x01;
      try {
        if (selected.config && selected.config.hasUserVerification && selected.config.isUserVerified !== false) flags |= 0x04;
      } catch (_eFl) { flags = 0x01; }
      var nextCount = (chosen.signCount || 0) + 1;
      chosen.signCount = nextCount;
      return _sha256(_utf8Bytes(ctx.rpId)).then(function (rpHash) {
        if (!rpHash) rpHash = new Uint8Array(32);
        var count = new Uint8Array(4);
        count[0] = (nextCount >>> 24) & 255; count[1] = (nextCount >>> 16) & 255;
        count[2] = (nextCount >>> 8) & 255; count[3] = nextCount & 255;
        var authData = _concatBytes([rpHash, new Uint8Array([flags]), count]);
        var clientDataBytes = _utf8Bytes(JSON.stringify(_clientDataObject('webauthn.get', ctx.challenge, doc)));
        return _sha256(clientDataBytes).then(function (cdHash) {
          if (!cdHash) cdHash = new Uint8Array(32);
          return _signWithKey(chosen, _concatBytes([authData, cdHash]));
        }).then(function (sig) {
          var userHandle = chosen.isResidentCredential && chosen.userHandle ? chosen.userHandle.slice() : null;
          var response = _makeAssertionResponse(clientDataBytes, authData, sig, userHandle);
          var attachment = _transportAttachment(selected.config);
          return _makePublicKeyCredential(chosen.rawId, response, attachment, extent);
        });
      });
    });
  }

  globalThis.__zwWebAuthnCreate = function (options, signal, doc) {
    try {
      if (!options || !_isObject(options.publicKey)) {
        return Promise.reject(_typeErr("Failed to read the 'publicKey' property: The provided value is not of type 'PublicKeyCredentialCreationOptions'."));
      }
      return _createPublicKey(options, signal, doc);
    } catch (e) { return Promise.reject(e); }
  };
  globalThis.__zwWebAuthnGet = function (options, signal, doc) {
    try {
      if (!options || !_isObject(options.publicKey)) {
        return Promise.reject(_typeErr("Failed to read the 'publicKey' property: The provided value is not of type 'PublicKeyCredentialRequestOptions'."));
      }
      return _getPublicKey(options, signal, doc);
    } catch (e) { return Promise.reject(e); }
  };

  _expose('PublicKeyCredential', PublicKeyCredential);
  _expose('AuthenticatorResponse', AuthenticatorResponse);
  _expose('AuthenticatorAttestationResponse', AuthenticatorAttestationResponse);
  _expose('AuthenticatorAssertionResponse', AuthenticatorAssertionResponse);

  globalThis.__zwVirtualAuthenticator = {
    add: function (config) {
      var id = 'va-' + (++_virtualAuthSeq);
      var cfg = {};
      if (_isObject(config)) {
        for (var k in config) if (_hasOwn(config, k)) cfg[k] = config[k];
      }
      _virtualAuthenticators.push({ id: id, config: cfg, credentials: [] });
      return Promise.resolve(id);
    },
    remove: function (id) {
      for (var i = 0; i < _virtualAuthenticators.length; i++) {
        if (_virtualAuthenticators[i] && _virtualAuthenticators[i].id === id) {
          _virtualAuthenticators.splice(i, 1);
          return Promise.resolve(undefined);
        }
      }
      return Promise.resolve(undefined);
    },
    addCredential: function (id, credential) {
      var auth = null;
      for (var i = 0; i < _virtualAuthenticators.length; i++) {
        if (_virtualAuthenticators[i] && _virtualAuthenticators[i].id === id) { auth = _virtualAuthenticators[i]; break; }
      }
      if (!auth || !_isObject(credential)) return Promise.resolve(undefined);
      var raw = null;
      try { raw = _base64urlDecode(String(credential.credentialId || ''), 'DOMException', 'EncodingError'); } catch (_eC) {}
      var rec = {
        rawId: raw || new Uint8Array(0),
        rpId: credential.rpId === undefined ? _defaultRpId(globalThis.document) : String(credential.rpId),
        privateKey: null, signCount: Number(credential.signCount) || 0,
        userHandle: credential.userHandle ? _bufferSourceBytes(credential.userHandle) : null,
        userName: credential.userName === undefined ? '' : String(credential.userName),
        userDisplayName: credential.userDisplayName === undefined ? '' : String(credential.userDisplayName),
        isResidentCredential: Boolean(credential.isResidentCredential),
        transports: auth.config && auth.config.transport ? [String(auth.config.transport)] : [],
        attachment: _transportAttachment(auth.config), extensions: {}
      };
      auth.credentials = auth.credentials || [];
      auth.credentials.push(rec);
      return Promise.resolve(undefined);
    },
    getCredentials: function (id) {
      var auth = null;
      for (var i = 0; i < _virtualAuthenticators.length; i++) {
        if (_virtualAuthenticators[i] && _virtualAuthenticators[i].id === id) { auth = _virtualAuthenticators[i]; break; }
      }
      if (!auth) return Promise.resolve([]);
      return Promise.resolve((auth.credentials || []).map(function (c) {
        var credId = '';
        try { credId = globalThis.btoa(String.fromCharCode.apply(null, c.rawId)); } catch (_eB64) {}
        return {
          credentialId: credId,
          rpId: c.rpId,
          signCount: c.signCount || 0,
          userName: c.userName || '',
          userDisplayName: c.userDisplayName || '',
          isResidentCredential: Boolean(c.isResidentCredential)
        };
      }));
    }
  };

  globalThis.__zwWebAuthnInternal = { virtualAuthenticators: _virtualAuthenticators };
})();
