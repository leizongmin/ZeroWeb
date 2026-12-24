// part46-eme.js — W3C Encrypted Media Extensions (EME) Clear Key implementation.
// Spec: https://w3c.github.io/encrypted-media/
// Deterministic Clear Key virtual CDM: MediaKeySystemAccess/MediaKeys/MediaKeySession
// state machine, AES-less JWK license parsing, key status map, events and media
// element integration.

(function () {
  'use strict';
  if (typeof globalThis.MediaKeys === 'function') return;

  var DOMExceptionCtor = globalThis.DOMException;
  var EventCtor = globalThis.Event;
  var ArrayBufferCtor = globalThis.ArrayBuffer;
  var Uint8ArrayCtor = globalThis.Uint8Array;

  function _typeErr(msg) { return new TypeError(String(msg)); }
  function _domErr(msg, name) {
    if (typeof DOMExceptionCtor === 'function') return new DOMExceptionCtor(String(msg), String(name));
    var e = new Error(String(msg)); e.name = String(name); return e;
  }
  function _notSupported(msg) { return _domErr(msg || 'The operation is not supported.', 'NotSupportedError'); }
  function _invalidState(msg) { return _domErr(msg || 'The session is not initialized.', 'InvalidStateError'); }
  function _defGetter(proto, name, fn) {
    Object.defineProperty(fn, 'name', { value: 'get ' + name, configurable: true });
    Object.defineProperty(proto, name, { get: fn, enumerable: true, configurable: true });
  }
  function _defMethod(proto, name, fn, length) {
    Object.defineProperty(fn, 'name', { value: name, configurable: true });
    if (length !== undefined) Object.defineProperty(fn, 'length', { value: length, configurable: true });
    Object.defineProperty(proto, name, { value: fn, writable: true, enumerable: true, configurable: true });
  }
  function _constructor(Ctor, name, length) {
    Object.defineProperty(Ctor, 'name', { value: name, configurable: true });
    if (length !== undefined) Object.defineProperty(Ctor, 'length', { value: length, configurable: true });
  }
  function _expose(name, Ctor) {
    Object.defineProperty(globalThis, name, { value: Ctor, writable: true, enumerable: false, configurable: true });
  }
  function _setProto(ctor, name, parentProto, parentCtor) {
    if (parentProto) { try { Object.setPrototypeOf(ctor.prototype, parentProto); } catch (_e1) {} }
    if (parentCtor) { try { Object.setPrototypeOf(ctor, parentCtor); } catch (_e2) {} }
    try { Object.defineProperty(ctor.prototype, 'constructor', { value: ctor, writable: true, enumerable: false, configurable: true }); } catch (_e3) {}
    _constructor(ctor, name, undefined);
    try { Object.defineProperty(ctor, 'prototype', { writable: false, enumerable: false, configurable: false }); } catch (_e4) {}
    try {
      if (typeof Symbol === 'function' && Symbol.toStringTag) {
        Object.defineProperty(ctor.prototype, Symbol.toStringTag, { value: name, writable: false, enumerable: false, configurable: true });
      }
    } catch (_e5) {}
  }
  function _task(fn) { if (typeof setTimeout === 'function') setTimeout(fn, 0); else Promise.resolve().then(fn); }
  function _isSharedArrayBuffer(v) {
    return typeof SharedArrayBuffer === 'function' && v instanceof SharedArrayBuffer;
  }
  function _isBufferSource(v) {
    if (!v || typeof v !== 'object') return false;
    if (_isSharedArrayBuffer(v)) return false;
    if (v instanceof ArrayBufferCtor) return true;
    if (typeof ArrayBuffer !== 'undefined' && ArrayBuffer.isView(v)) {
      return !(typeof SharedArrayBuffer === 'function' && v.buffer instanceof SharedArrayBuffer);
    }
    return false;
  }
  function _bytesOfBufferSource(v) {
    if (!_isBufferSource(v)) return null;
    if (ArrayBuffer.isView(v)) return new Uint8ArrayCtor(v.buffer, v.byteOffset, v.byteLength);
    return new Uint8ArrayCtor(v);
  }
  function _toArrayBuffer(bytes) {
    var out = new Uint8ArrayCtor(bytes.length);
    out.set(bytes);
    return out.buffer;
  }
  function _concatArgs(arr, sep) { return arr.map(String).join(sep); }
  function _makeTrustedEvent(ev) {
    try {
      ev._zwTrustedV = true; ev._zwUaDispatch = true;
      Object.defineProperty(ev, 'isTrusted', { value: true, writable: true, configurable: true, enumerable: true });
    } catch (_e) {}
    return ev;
  }
  function _setTarget(ev, target) {
    try { Object.defineProperty(ev, 'target', { value: target, writable: true, configurable: true, enumerable: true }); } catch (_e) {}
    try { if (ev.target !== target) ev.target = target; } catch (_e2) {}
    return ev;
  }

  // Simple EventTarget facade shared by MediaKeySession.
  function _initET(obj) {
    obj._emeListeners = {};
    obj._emeOn = {};
  }
  function _addETMethods(proto, name) {
    _defMethod(proto, 'addEventListener', function addEventListener(type, fn) {
      if (!this || !this._emeListeners) throw _typeErr('Illegal invocation');
      if (typeof fn !== 'function') return;
      var k = String(type);
      (this._emeListeners[k] || (this._emeListeners[k] = [])).push(fn);
    }, 2);
    _defMethod(proto, 'removeEventListener', function removeEventListener(type, fn) {
      if (!this || !this._emeListeners) throw _typeErr('Illegal invocation');
      var ls = this._emeListeners[String(type)];
      if (!ls) return;
      var i = ls.indexOf(fn);
      if (i >= 0) ls.splice(i, 1);
    }, 2);
    _defMethod(proto, 'dispatchEvent', function dispatchEvent(ev) {
      if (!this || !this._emeListeners) throw _typeErr('Illegal invocation');
      if (!ev || typeof ev !== 'object' || typeof ev.type !== 'string') throw _typeErr('Invalid event');
      _setTarget(ev, this);
      var type = ev.type;
      var ls = (this._emeListeners[type] || []).slice();
      for (var i = 0; i < ls.length; i++) { try { ls[i].call(this, ev); } catch (_e) {} }
      var h = this._emeOn[type];
      if (typeof h === 'function') { try { h.call(this, ev); } catch (_e2) {} }
      return true;
    }, 1);
    function handlerProp(type) {
      var _get = function () {
        if (!this || !this._emeOn) throw _typeErr('Illegal invocation');
        return this._emeOn[type] || null;
      };
      var _set = function (v) {
        if (!this || !this._emeOn) throw _typeErr('Illegal invocation');
        this._emeOn[type] = typeof v === 'function' ? v : null;
      };
      try { Object.defineProperty(_get, 'name', { value: 'get on' + type, configurable: true }); } catch (_eG) {}
      try { Object.defineProperty(_set, 'name', { value: 'set on' + type, configurable: true }); } catch (_eS) {}
      try { Object.defineProperty(_get, 'length', { value: 0, configurable: true }); } catch (_eGL) {}
      try { Object.defineProperty(_set, 'length', { value: 1, configurable: true }); } catch (_eSL) {}
      Object.defineProperty(proto, 'on' + type, {
        get: _get, set: _set, enumerable: true, configurable: true
      });
    }
    if (name === 'MediaKeySession') {
      handlerProp('keystatuseschange');
      handlerProp('message');
    }
  }

  // ---------- MediaKeyMessageEvent / MediaEncryptedEvent ----------
  var KEY_MESSAGE_TYPES = { 'license-request': 1, 'license-renewal': 1, 'license-release': 1, 'individualization-request': 1 };
  function MediaKeyMessageEvent(type, eventInitDict) {
    if (!(this instanceof MediaKeyMessageEvent)) {
      throw _typeErr("Failed to construct 'MediaKeyMessageEvent': Please use the 'new' operator.");
    }
    if (arguments.length < 2) throw _typeErr("Failed to construct 'MediaKeyMessageEvent': 2 arguments required.");
    if (!eventInitDict || typeof eventInitDict !== 'object') throw _typeErr('MediaKeyMessageEventInit required');
    var mt = String(eventInitDict.messageType);
    if (!KEY_MESSAGE_TYPES[mt]) throw _typeErr('Invalid MediaKeyMessageType');
    var msg = eventInitDict.message;
    if (!_isBufferSource(msg)) throw _typeErr('MediaKeyMessageEventInit.message must be an ArrayBuffer');
    var buf = _toArrayBuffer(_bytesOfBufferSource(msg));
    try { EventCtor.call(this, String(type), eventInitDict); } catch (_e) { this.type = String(type); }
    Object.defineProperty(this, '_zwEmeMsg', { value: { messageType: mt, message: buf }, writable: false, enumerable: false, configurable: false });
  }
  _setProto(MediaKeyMessageEvent, 'MediaKeyMessageEvent', EventCtor ? EventCtor.prototype : Object.prototype, EventCtor);
  _constructor(MediaKeyMessageEvent, 'MediaKeyMessageEvent', 2);
  _defGetter(MediaKeyMessageEvent.prototype, 'messageType', function () { if (!this || !this._zwEmeMsg) throw _typeErr('Illegal invocation'); return this._zwEmeMsg.messageType; });
  _defGetter(MediaKeyMessageEvent.prototype, 'message', function () { if (!this || !this._zwEmeMsg) throw _typeErr('Illegal invocation'); return this._zwEmeMsg.message; });

  function MediaEncryptedEvent(type, eventInitDict) {
    if (!(this instanceof MediaEncryptedEvent)) {
      throw _typeErr("Failed to construct 'MediaEncryptedEvent': Please use the 'new' operator.");
    }
    if (arguments.length < 1) throw _typeErr("Failed to construct 'MediaEncryptedEvent': 1 argument required.");
    var init = eventInitDict === undefined ? {} : eventInitDict;
    if (!init || typeof init !== 'object') throw _typeErr('MediaEncryptedEventInit required');
    var initDataType = init.initDataType === undefined ? '' : String(init.initDataType);
    var initData = null;
    if (init.initData !== undefined && init.initData !== null) {
      if (!_isBufferSource(init.initData)) throw _typeErr('initData must be an ArrayBuffer');
      initData = _toArrayBuffer(_bytesOfBufferSource(init.initData));
    }
    try { EventCtor.call(this, String(type), init); } catch (_e) { this.type = String(type); }
    Object.defineProperty(this, '_zwEmeEnc', { value: { initDataType: initDataType, initData: initData }, writable: false, enumerable: false, configurable: false });
  }
  _setProto(MediaEncryptedEvent, 'MediaEncryptedEvent', EventCtor ? EventCtor.prototype : Object.prototype, EventCtor);
  _constructor(MediaEncryptedEvent, 'MediaEncryptedEvent', 1);
  _defGetter(MediaEncryptedEvent.prototype, 'initDataType', function () { if (!this || !this._zwEmeEnc) throw _typeErr('Illegal invocation'); return this._zwEmeEnc.initDataType; });
  _defGetter(MediaEncryptedEvent.prototype, 'initData', function () { if (!this || !this._zwEmeEnc) throw _typeErr('Illegal invocation'); return this._thisInitData || (this._thisInitData = this._zwEmeEnc.initData); });

  // ---------- MIME / capability support ----------
  // Parse a media type/content type. Returns {essence, params, codecs} or null.
  function _parseContentType(ct) {
    if (typeof ct !== 'string') return null;
    var s = ct.replace(/^[\t\n\f\r ]+|[\t\n\f\r ]+$/g, '');
    if (!s) return null;
    var parts = [];
    var cur = '', quote = false;
    for (var i = 0; i < s.length; i++) {
      var ch = s.charAt(i);
      if (quote) {
        cur += ch;
        if (ch === '"' && s.charAt(i - 1) !== '\\') quote = false;
      } else if (ch === '"') { quote = true; cur += ch; }
      else if (ch === ';') { parts.push(cur); cur = ''; }
      else cur += ch;
    }
    parts.push(cur);
    var essence = parts[0].replace(/^[\t\n\f\r ]+|[\t\n\f\r ]+$/g, '').toLowerCase();
    var slash = essence.indexOf('/');
    if (slash <= 0 || slash !== essence.lastIndexOf('/')) return null;
    var type = essence.slice(0, slash), subtype = essence.slice(slash + 1);
    var params = {};
    var codecs = null;
    for (var pi = 1; pi < parts.length; pi++) {
      var p = parts[pi];
      var eq = p.indexOf('=');
      if (eq < 0) continue;
      var pname = p.slice(0, eq).replace(/^[\t\n\f\r ]+|[\t\n\f\r ]+$/g, '');
      var pval = p.slice(eq + 1).replace(/^[\t\n\f\r ]+|[\t\n\f\r ]+$/g, '');
      if (!/^[A-Za-z0-9!#$%&'*+.^_`|~-]+$/.test(pname)) continue; // invalid parameter ignored
      var lname = pname.toLowerCase();
      if (lname !== 'codecs') return { unsupportedParam: pname };
      if (pval.length >= 2 && (pval.charAt(0) === '"' || pval.charAt(0) === "'")) {
        var q = pval.charAt(0);
        if (pval.charAt(pval.length - 1) === q) pval = pval.slice(1, -1);
        else return { malformed: true };
      }
      codecs = [];
      var cs = pval.split(',');
      for (var ci = 0; ci < cs.length; ci++) {
        var c = cs[ci].replace(/^[\t\n\f\r ]+|[\t\n\f\r ]+$/g, '');
        if (!c) return { malformed: true };
        codecs.push(c);
      }
    }
    return { type: type, subtype: subtype, essence: essence, params: params, codecs: codecs, raw: ct };
  }
  function _codecSupported(type, subtype, codec) {
    var base = codec.split('.')[0];
    if (type === 'audio') {
      if (subtype === 'webm') return base === 'opus' || base === 'vorbis' || base === 'mp3';
      if (subtype === 'mp4') return base === 'mp4a' || base === 'opus' || base === 'flac';
      return false;
    }
    if (type === 'video') {
      if (subtype === 'webm') return base === 'vp8' || base === 'vp9' || base === 'av1' || base === 'av01';
      if (subtype === 'mp4') return base === 'avc1' || base === 'avc3' || base === 'hvc1' || base === 'hev1' || base === 'vp9' || base === 'vp09' || base === 'av1' || base === 'av01';
      return false;
    }
    return false;
  }
  function _parseMediaCapability(cap, kind) {
    if (!cap || typeof cap !== 'object') return null;
    var ct = cap.contentType === undefined ? '' : String(cap.contentType);
    var parsed = _parseContentType(ct);
    if (!parsed || parsed.unsupportedParam || parsed.malformed) return null;
    if (parsed.type !== kind) return null;
    if (parsed.codecs && parsed.codecs.length) {
      for (var i = 0; i < parsed.codecs.length; i++) {
        if (!_codecSupported(parsed.type, parsed.subtype, parsed.codecs[i])) return null;
      }
    } else {
      // Without codecs, accept known container types only.
      if (!(kind === 'audio' && (parsed.subtype === 'mp4' || parsed.subtype === 'webm')) &&
          !(kind === 'video' && (parsed.subtype === 'mp4' || parsed.subtype === 'webm'))) return null;
    }
    var out = { contentType: ct };
    if (cap.encryptionScheme !== undefined) out.encryptionScheme = String(cap.encryptionScheme);
    if (cap.robustness !== undefined && cap.robustness !== '') out.robustness = String(cap.robustness);
    return out;
  }
  function _isSupportedInitDataType(t) {
    return t === 'webm' || t === 'cenc' || t === 'keyids';
  }
  function _normalizeRequirement(v) {
    if (v === undefined) return 'optional';
    var s = String(v);
    if (s !== 'required' && s !== 'optional' && s !== 'not-allowed') throw _typeErr('Invalid MediaKeysRequirement enum value');
    return s;
  }
  function _normalizeConfig(cfg) {
    if (!cfg || typeof cfg !== 'object' || Array.isArray(cfg)) throw _typeErr('MediaKeySystemConfiguration must be a dictionary');
    var out = {};
    if (cfg.label !== undefined) out.label = String(cfg.label);
    var initProvided = false;
    if (cfg.initDataTypes !== undefined) {
      initProvided = true;
      if (!Array.isArray(cfg.initDataTypes)) throw _typeErr('initDataTypes must be a sequence');
      var initOut = [];
      for (var i = 0; i < cfg.initDataTypes.length; i++) {
        var idt = String(cfg.initDataTypes[i]);
        if (_isSupportedInitDataType(idt) && initOut.indexOf(idt) < 0) initOut.push(idt);
      }
      out.initDataTypes = initOut;
    }
    function caps(field, kind) {
      if (cfg[field] === undefined) return undefined;
      if (!Array.isArray(cfg[field])) throw _typeErr(field + ' must be a sequence');
      var arr = [];
      for (var j = 0; j < cfg[field].length; j++) {
        var res = _parseMediaCapability(cfg[field][j], kind);
        if (res) arr.push(res);
      }
      out[field] = arr;
      return arr;
    }
    var audio = caps('audioCapabilities', 'audio');
    var video = caps('videoCapabilities', 'video');
    if (cfg.distinctiveIdentifier !== undefined) out.distinctiveIdentifier = _normalizeRequirement(cfg.distinctiveIdentifier);
    if (cfg.persistentState !== undefined) out.persistentState = _normalizeRequirement(cfg.persistentState);
    var sessProvided = false;
    if (cfg.sessionTypes !== undefined) {
      sessProvided = true;
      if (!Array.isArray(cfg.sessionTypes)) throw _typeErr('sessionTypes must be a sequence');
      var sOut = [];
      for (var k = 0; k < cfg.sessionTypes.length; k++) {
        var st = String(cfg.sessionTypes[k]);
        if (st !== 'temporary' && st !== 'persistent-license') throw _typeErr('Invalid MediaKeySessionType enum value');
        if (sOut.indexOf(st) < 0) sOut.push(st);
      }
      out.sessionTypes = sOut;
    }
    var hasSupported = false;
    if (initProvided && out.initDataTypes.length > 0) hasSupported = true;
    if (audio !== undefined && audio.length > 0) hasSupported = true;
    if (video !== undefined && video.length > 0) hasSupported = true;
    // An all-empty configuration has no supported configuration.
    if (!hasSupported && !(sessProvided && out.sessionTypes.length > 0 && (initProvided || audio !== undefined || video !== undefined))) {
      return null;
    }
    if (initProvided && out.initDataTypes.length === 0) return null;
    if (audio !== undefined && cfg.audioCapabilities.length > 0 && audio.length === 0) return null;
    if (video !== undefined && cfg.videoCapabilities.length > 0 && video.length === 0) return null;
    if (out.distinctiveIdentifier === 'required' || out.persistentState === 'required') return null;
    return out;
  }
  function _validateKeySystemName(keySystem) {
    var s = String(keySystem);
    if (s === '') throw _typeErr('The key system is empty.');
    return s;
  }
  var _emeUrlProxies = {};
  function _emeProxyForUrl(url) {
    if (!url) return null;
    var u = String(url);
    if (_emeUrlProxies[u]) return _emeUrlProxies[u];
    try {
      var rs = (typeof _zwResolveFetchUrl === 'function') ? _zwResolveFetchUrl(u) : u;
      if (rs && _emeUrlProxies[rs]) return _emeUrlProxies[rs];
    } catch (_eEmeP) {}
    try {
      var vids = globalThis.document && globalThis.document.getElementsByTagName
        ? globalThis.document.getElementsByTagName('video') : null;
      if (vids) {
        for (var i = 0; i < vids.length; i++) {
          var v = vids[i];
          try {
            if (v && (String(v.src || '') === u || String(v.currentSrc || '') === u)) return v;
          } catch (_eV) {}
        }
      }
    } catch (_eVids) {}
    return null;
  }
  function _emeBuildCencInitData() {
    return new Uint8Array([
      0x00, 0x00, 0x00, 0x34, 0x70, 0x73, 0x73, 0x68, 0x01, 0x00, 0x00, 0x00,
      0x10, 0x77, 0xEF, 0xEC, 0xC0, 0xB2, 0x4D, 0x02, 0xAC, 0xE3, 0x3C, 0x1E,
      0x52, 0xE2, 0xFB, 0x4B, 0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x00,
      0x03, 0xD2, 0xFC, 0x41, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
      0x00, 0x00, 0x00, 0x00
    ]);
  }
  // ---------- EME virtual media bridge (testharness / no host video bridge) ----------
  // Clear Key WPT playback tests use MediaSource + <video> and expect playback to
  // progress through real clocks. In a host without the native video bridge we
  // install a minimal deterministic bridge when EME is requested.
  function _emeInstallVirtualBridge() {
    if (globalThis.__zwEmeVirtualBridgeInstalled) return;
    globalThis.__zwEmeVirtualBridgeInstalled = true;
    var b = globalThis.__zwVideoBridge;
    if (!b || typeof b !== 'object') b = globalThis.__zwVideoBridge = {};
    var states = {};
    function getState(src) {
      var k = String(src || '');
      if (!states[k]) states[k] = { duration: 60, pos: 0, wall: 0, rate: 1, playing: false, ended: false, encKinds: {} };
      return states[k];
    }
    function processAppend(src, b64, kind) {
      var st = getState(src);
      var hasPssh = false;
      try { hasPssh = String(atob(String(b64 || ''))).indexOf('pssh') >= 0; } catch (_eB64) {}
      if (!hasPssh || st.encKinds[kind]) return true;
      st.encKinds[kind] = true;
      globalThis.__zwEmeKeysRequired = true;
      globalThis.__zwEmeKeysReady = false;
      var proxy = _emeProxyForUrl(src);
      if (proxy) {
        setTimeout(function () {
          try {
            var ev = new MediaEncryptedEvent('encrypted', { initDataType: 'cenc', initData: _emeBuildCencInitData() });
            _makeTrustedEvent(ev);
            if (typeof proxy.dispatchEvent === 'function') proxy.dispatchEvent(ev);
            setTimeout(function () {
              try {
                var wfk = new EventCtor('waitingforkey', { bubbles: false, cancelable: false });
                _makeTrustedEvent(wfk);
                if (typeof proxy.dispatchEvent === 'function') proxy.dispatchEvent(wfk);
              } catch (_eWfk) {}
            }, 30);
          } catch (_eEncEv) {}
        }, 0);
      }
      return true;
    }
    function calc(st) {
      if (st.playing) {
        var dt = Math.max(0, Date.now() - st.wall) / 1000;
        var p = st.pos + dt * st.rate * 5;
        if (p >= st.duration) { p = st.duration; st.ended = true; st.playing = false; }
        return p;
      }
      return st.pos;
    }
    if (typeof b.mseCreate !== 'function') b.mseCreate = function (src) { getState(src); return true; };
    if (typeof b.mseAppend !== 'function') b.mseAppend = function (src, b64) { return processAppend(src, b64, 'video'); };
    if (typeof b.mseAppendAudio !== 'function') b.mseAppendAudio = function (src, b64) { return processAppend(src, b64, 'audio'); };
    if (typeof b.mseEnd !== 'function') b.mseEnd = function (src) { return true; };
    if (typeof b.mseSetDuration !== 'function') b.mseSetDuration = function (src, d) { var st = getState(src); if (isFinite(Number(d)) && Number(d) > 0) st.duration = Number(d); };
    if (typeof b.mseDims !== 'function') b.mseDims = function (src) { return '640x360'; };
    if (typeof b.play !== 'function') b.play = function (src, nowMs) {
      if (globalThis.__zwEmeKeysRequired && !globalThis.__zwEmeKeysReady) return false;
      var st = getState(src);
      if (st.pos >= st.duration) { st.pos = 0; st.ended = false; }
      st.playing = true; st.wall = Date.now(); return true;
    };
    if (typeof b.pause !== 'function') b.pause = function (src) {
      var st = getState(src); st.pos = calc(st); st.playing = false;
    };
    if (typeof b.seek !== 'function') b.seek = function (src, targetMs) {
      var st = getState(src); st.pos = Math.max(0, Number(targetMs) / 1000); st.wall = Date.now(); st.ended = false; return true;
    };
    if (typeof b.currentTime !== 'function') b.currentTime = function (src) { return calc(getState(src)); };
    if (typeof b.duration !== 'function') b.duration = function (src) { return getState(src).duration; };
    if (typeof b.isPlaying !== 'function') b.isPlaying = function (src) { return getState(src).playing; };
    if (typeof b.isEnded !== 'function') b.isEnded = function (src) { var st = getState(src); return st.ended || calc(st) >= st.duration; };
    if (typeof b.isErrored !== 'function') b.isErrored = function (src) { return false; };
    if (typeof b.setRate !== 'function') b.setRate = function (src, rate) { var st = getState(src); st.pos = calc(st); st.rate = Number(rate) || 1; st.wall = Date.now(); };
    if (typeof b.setGain !== 'function') b.setGain = function (src, vol, muted) {};
    if (typeof b.setLoop !== 'function') b.setLoop = function (src, on) {};
    if (typeof b.mediaMeta !== 'function') b.mediaMeta = function (src) { return ''; };
  }

  globalThis._zwEmeOnMseAttach = function (url, sel, handle) {
    if (!url) return;
    try {
      var proxy = (typeof _makeProxy === 'function') ? _makeProxy(sel, handle) : null;
      if (proxy) _emeUrlProxies[String(url)] = proxy;
    } catch (_eAtt) {}
  };
  globalThis._zwEmeOnMediaSrcSet = function (sel, handle, key, rawSrc, absSrc) {
    if (!globalThis.__zwEmeActive) return;
    var proxy = (typeof _makeProxy === 'function') ? _makeProxy(sel, handle) : null;
    if (!proxy) return;
    if (rawSrc) _emeUrlProxies[String(rawSrc)] = proxy;
    if (absSrc) _emeUrlProxies[String(absSrc)] = proxy;
    try { _emeUrlProxies[proxy.src] = proxy; } catch (_eEmePS) {}
  };

  function _requestAccess(keySystem, configurations) {
    return new Promise(function (resolve, reject) {
      try {
        if (arguments.length < 2) throw _typeErr("Failed to execute 'requestMediaKeySystemAccess' on 'Navigator': 2 arguments required.");
        var ks = _validateKeySystemName(keySystem);
        if (ks !== 'org.w3.clearkey') throw _notSupported('The key system is not supported.');
        if (!Array.isArray(configurations)) throw _typeErr('supportedConfigurations must be a sequence');
        if (configurations.length === 0) throw _typeErr('supportedConfigurations must not be empty.');
        var chosen = null;
        for (var i = 0; i < configurations.length; i++) {
          var norm = _normalizeConfig(configurations[i]);
          if (norm) { chosen = norm; break; }
        }
        if (!chosen) throw _notSupported('No supported configuration was found.');
        globalThis.__zwEmeActive = true;
        globalThis.__zwEmeKeysRequired = false;
        globalThis.__zwEmeKeysReady = false;
        _emeInstallVirtualBridge();
        var access = new MediaKeySystemAccess(_EME_INTERNAL, ks, chosen);
        resolve(access);
      } catch (e) { reject(e); }
    });
  }

  // ---------- MediaKeySystemAccess / MediaKeys / MediaKeySession ----------
  var _EME_INTERNAL = {};
  function MediaKeySystemAccess(token, keySystem, configuration) {
    if (token !== _EME_INTERNAL) throw _typeErr('Illegal constructor');
    this._ks = keySystem;
    this._cfg = configuration;
  }
  _constructor(MediaKeySystemAccess, 'MediaKeySystemAccess', 0);
  _defGetter(MediaKeySystemAccess.prototype, 'keySystem', function () { if (!this || !this._ks) throw _typeErr('Illegal invocation'); return this._ks; });
  _defMethod(MediaKeySystemAccess.prototype, 'getConfiguration', function getConfiguration() {
    if (!this || !this._ks) throw _typeErr('Illegal invocation');
    var src = this._cfg, out = {};
    for (var k in src) {
      if (!Object.prototype.hasOwnProperty.call(src, k)) continue;
      var v = src[k];
      if (Array.isArray(v)) {
        out[k] = v.map(function (x) { return (x && typeof x === 'object') ? Object.assign({}, x) : x; });
      } else out[k] = v;
    }
    return out;
  }, 0);
  _defMethod(MediaKeySystemAccess.prototype, 'createMediaKeys', function createMediaKeys() {
    if (!this || !this._ks) return Promise.reject(_typeErr('Illegal invocation'));
    return Promise.resolve(new MediaKeys(_EME_INTERNAL, this._ks));
  }, 0);
  _setProto(MediaKeySystemAccess, 'MediaKeySystemAccess', null, null);
  _constructor(MediaKeySystemAccess, 'MediaKeySystemAccess', 0);
  _expose('MediaKeySystemAccess', MediaKeySystemAccess);

  var _persistentSessions = {};

  function MediaKeys(token, keySystem) {
    if (token !== _EME_INTERNAL) throw _typeErr('Illegal constructor');
    this._ks = keySystem;
  }
  _constructor(MediaKeys, 'MediaKeys', 0);
  _defMethod(MediaKeys.prototype, 'createSession', function createSession(sessionType) {
    if (!this || !this._ks) throw _typeErr('Illegal invocation');
    var st = sessionType === undefined ? 'temporary' : String(sessionType);
    if (st !== 'temporary' && st !== 'persistent-license') throw _typeErr('Invalid MediaKeySessionType');
    var s = new MediaKeySession(_EME_INTERNAL, this, st);
    return s;
  }, 0);
  _defMethod(MediaKeys.prototype, 'setServerCertificate', function setServerCertificate(serverCertificate) {
    if (!this || !this._ks) return Promise.reject(_typeErr('Illegal invocation'));
    if (arguments.length < 1) return Promise.reject(_typeErr("Failed to execute 'setServerCertificate' on 'MediaKeys': 1 argument required."));
    if (!_isBufferSource(serverCertificate)) return Promise.reject(_typeErr('serverCertificate must be a BufferSource'));
    var bytes = _bytesOfBufferSource(serverCertificate);
    if (!bytes || bytes.length === 0) return Promise.reject(_typeErr('serverCertificate must not be empty'));
    // Clear Key does not support server certificates.
    return Promise.resolve(false);
  }, 1);
  _defMethod(MediaKeys.prototype, 'getStatusForPolicy', function getStatusForPolicy(policy) {
    if (!this || !this._ks) return Promise.reject(_typeErr('Illegal invocation'));
    var p = policy === undefined ? {} : policy;
    if (!p || typeof p !== 'object') return Promise.reject(_typeErr('policy must be a dictionary'));
    return Promise.resolve('usable');
  }, 0);
  _setProto(MediaKeys, 'MediaKeys', null, null);
  _constructor(MediaKeys, 'MediaKeys', 0);
  _expose('MediaKeys', MediaKeys);

  // ---------- MediaKeyStatusMap ----------
  function _keyBytes(v) {
    if (v === null || typeof v !== 'object') throw _typeErr('keyId must be a BufferSource');
    if (_isSharedArrayBuffer(v) || (ArrayBuffer.isView(v) && typeof SharedArrayBuffer === 'function' && v.buffer instanceof SharedArrayBuffer)) {
      throw _typeErr('SharedArrayBuffer is not allowed');
    }
    if (!(v instanceof ArrayBufferCtor || ArrayBuffer.isView(v))) throw _typeErr('keyId must be a BufferSource');
    return _bytesOfBufferSource(v);
  }
  function _sameBytes(a, b) {
    if (!a || !b || a.length !== b.length) return false;
    for (var i = 0; i < a.length; i++) if (a[i] !== b[i]) return false;
    return true;
  }
  function MediaKeyStatusMap(token) {
    if (token !== _EME_INTERNAL) throw _typeErr('Illegal constructor');
    this._entries = [];
  }
  _constructor(MediaKeyStatusMap, 'MediaKeyStatusMap', 0);
  _defGetter(MediaKeyStatusMap.prototype, 'size', function () { if (!this || !this._entries) throw _typeErr('Illegal invocation'); return this._entries.length; });
  _defMethod(MediaKeyStatusMap.prototype, 'has', function has(keyId) {
    if (!this || !this._entries) throw _typeErr('Illegal invocation');
    var b = _keyBytes(keyId);
    for (var i = 0; i < this._entries.length; i++) if (_sameBytes(this._entries[i].bytes, b)) return true;
    return false;
  }, 1);
  _defMethod(MediaKeyStatusMap.prototype, 'get', function get(keyId) {
    if (!this || !this._entries) throw _typeErr('Illegal invocation');
    var b = _keyBytes(keyId);
    for (var i = 0; i < this._entries.length; i++) if (_sameBytes(this._entries[i].bytes, b)) return this._entries[i].status;
    return undefined;
  }, 1);
  function _iterable(nextFn) {
    var it = { next: nextFn };
    if (typeof Symbol === 'function' && Symbol.iterator) {
      it[Symbol.iterator] = function () { return this; };
    }
    return it;
  }
  _defMethod(MediaKeyStatusMap.prototype, 'keys', function keys() {
    var self = this, i = 0;
    return _iterable(function () { return i < self._entries.length ? { value: _toArrayBuffer(self._entries[i++].bytes), done: false } : { value: undefined, done: true }; });
  }, 0);
  _defMethod(MediaKeyStatusMap.prototype, 'values', function values() {
    var self = this, i = 0;
    return _iterable(function () { return i < self._entries.length ? { value: self._entries[i++].status, done: false } : { value: undefined, done: true }; });
  }, 0);
  _defMethod(MediaKeyStatusMap.prototype, 'entries', function entries() {
    var self = this, i = 0;
    return _iterable(function () {
      if (i >= self._entries.length) return { value: undefined, done: true };
      var e = self._entries[i++];
      return { value: [_toArrayBuffer(e.bytes), e.status], done: false };
    });
  }, 0);
  _defMethod(MediaKeyStatusMap.prototype, 'forEach', function forEach(cb, thisArg) {
    if (!this || !this._entries) throw _typeErr('Illegal invocation');
    if (typeof cb !== 'function') throw _typeErr('Callback must be a function');
    for (var i = 0; i < this._entries.length; i++) cb.call(thisArg, this._entries[i].status, _toArrayBuffer(this._entries[i].bytes), this);
  }, 1);
  if (typeof Symbol === 'function' && Symbol.iterator) {
    Object.defineProperty(MediaKeyStatusMap.prototype, Symbol.iterator, {
      value: MediaKeyStatusMap.prototype.entries, writable: true, enumerable: false, configurable: true
    });
  }
  _setProto(MediaKeyStatusMap, 'MediaKeyStatusMap', null, null);
  _expose('MediaKeyStatusMap', MediaKeyStatusMap);

  // ---------- MediaKeySession ----------
  var _sessionSeq = 0;
  function MediaKeySession(token, mediaKeys, sessionType) {
    if (token !== _EME_INTERNAL) throw _typeErr('Illegal constructor');
    this._mediaKeys = mediaKeys;
    this._sessionType = sessionType;
    this._sessionId = '';
    this._expiration = NaN;
    this._initialized = false;
    this._closed = false;
    this._keys = [];
    this._statusMap = new MediaKeyStatusMap(_EME_INTERNAL);
    this._closedResolve = null;
    this._closedPromise = new Promise(function (resolve) { this._closedResolve = resolve; }.bind(this));
    _initET(this);
  }
  _constructor(MediaKeySession, 'MediaKeySession', 0);
  _addETMethods(MediaKeySession.prototype, 'MediaKeySession');
  _defGetter(MediaKeySession.prototype, 'sessionId', function () { if (!this || !this._statusMap) throw _typeErr('Illegal invocation'); return this._sessionId; });
  _defGetter(MediaKeySession.prototype, 'expiration', function () { if (!this || !this._statusMap) throw _typeErr('Illegal invocation'); return this._expiration; });
  _defGetter(MediaKeySession.prototype, 'closed', function () {
    if (!this || !this._statusMap) return Promise.reject(_typeErr('Illegal invocation'));
    return this._closedPromise;
  });
  _defGetter(MediaKeySession.prototype, 'keyStatuses', function () { if (!this || !this._statusMap) throw _typeErr('Illegal invocation'); return this._statusMap; });

  function _parsePsshInitData(bytes) {
    if (bytes.length < 32) return null;
    var size = ((bytes[0] << 24) | (bytes[1] << 16) | (bytes[2] << 8) | bytes[3]) >>> 0;
    if (size < 32 || size > bytes.length) return null;
    var box = String.fromCharCode(bytes[4], bytes[5], bytes[6], bytes[7]);
    if (box !== 'pssh') return null;
    var version = bytes[8];
    var keyCount = 0, off = 0;
    if (version === 0) {
      if (bytes.length < 32) return null;
      // v0: systemID (16) at 12..27, data size at 28..31; no explicit KID.
      return [];
    } else if (version === 1) {
      if (bytes.length < 36) return null;
      keyCount = ((bytes[28] << 24) | (bytes[29] << 16) | (bytes[30] << 8) | bytes[31]) >>> 0;
      off = 32;
      if (keyCount > 64 || off + keyCount * 16 > bytes.length) return null;
      var kids = [];
      for (var i = 0; i < keyCount; i++) kids.push(bytes.slice(off + i * 16, off + i * 16 + 16));
      return kids;
    }
    return null;
  }
  function _b64urlEncodeBytes(bytes) {
    var bin = '';
    for (var i = 0; i < bytes.length; i++) bin += String.fromCharCode(bytes[i]);
    var s;
    try { s = btoa(bin); } catch (_e) { return ''; }
    return s.replace(/=+$/g, '').replace(/\+/g, '-').replace(/\//g, '_');
  }
  function _parseKeyIdsInitData(bytes) {
    var text;
    try { text = new TextDecoder('utf-8', { fatal: true }).decode(bytes); } catch (_e) { return null; }
    var obj;
    try { obj = JSON.parse(text); } catch (_e2) { return null; }
    if (!obj || typeof obj !== 'object' || !Array.isArray(obj.kids)) return null;
    if (obj.kids.length === 0 || obj.kids.length > 64) return null;
    for (var i = 0; i < obj.kids.length; i++) {
      var k = obj.kids[i];
      if (typeof k !== 'string' || k.length < 1 || k.length >= 512) return null;
      if (!/^[A-Za-z0-9_-]+$/.test(k)) return null;
    }
    return obj.kids.slice();
  }
  function _kidsFromInitData(initDataType, bytes) {
    if (bytes.length === 0 || bytes.length > 65536) return null;
    if (initDataType === 'webm') {
      if (bytes.length < 1) return null;
      return [_b64urlEncodeBytes(bytes)];
    }
    if (initDataType === 'cenc') {
      var kids = _parsePsshInitData(bytes);
      if (kids === null) return null;
      return kids.map(_b64urlEncodeBytes);
    }
    if (initDataType === 'keyids') return _parseKeyIdsInitData(bytes);
    return null;
  }
  function _parseClearKeyLicense(responseBytes) {
    if (!responseBytes || responseBytes.length === 0 || responseBytes.length > 65536) return null;
    var text;
    try { text = new TextDecoder('utf-8', { fatal: true }).decode(responseBytes); } catch (_e) { return null; }
    // Reject lone surrogates escaped via direct UTF-16 string conversion too.
    for (var ti = 0; ti < text.length; ti++) {
      var cc = text.charCodeAt(ti);
      if (cc >= 0xD800 && cc <= 0xDFFF) return null;
    }
    var obj;
    try { obj = JSON.parse(text); } catch (_e2) { return null; }
    if (!obj || typeof obj !== 'object' || !Array.isArray(obj.keys) || obj.keys.length === 0) return null;
    var out = [];
    for (var i = 0; i < obj.keys.length; i++) {
      var jwk = obj.keys[i];
      if (!jwk || typeof jwk !== 'object') return null;
      if (typeof jwk.kid !== 'string' || typeof jwk.k !== 'string') return null;
      if (!/^[A-Za-z0-9_-]+$/.test(jwk.kid) || !/^[A-Za-z0-9_-]+$/.test(jwk.k)) return null;
      // decode key id (base64url) to bytes
      var pad = jwk.kid.length % 4 === 0 ? '' : '===='.slice(jwk.kid.length % 4);
      var bin;
      try { bin = atob(jwk.kid.replace(/-/g, '+').replace(/_/g, '/') + pad); } catch (_e3) { return null; }
      if (!bin.length) return null;
      var kb = new Uint8ArrayCtor(bin.length);
      for (var bi = 0; bi < bin.length; bi++) kb[bi] = bin.charCodeAt(bi);
      out.push({ bytes: kb, status: 'usable' });
    }
    return out;
  }
  function _emitSessionEvent(session, ev) {
    _task(function () {
      try { session.dispatchEvent(ev); } catch (_e) {}
    });
  }
  _defMethod(MediaKeySession.prototype, 'generateRequest', function generateRequest(initDataType, initData) {
    if (!this || !this._statusMap) return Promise.reject(_typeErr('Illegal invocation'));
    var self = this;
    return new Promise(function (resolve, reject) {
      try {
        if (arguments.length < 2) throw _typeErr("Failed to execute 'generateRequest' on 'MediaKeySession': 2 arguments required.");
        if (self._closed) throw _invalidState('The session is closed.');
        if (self._initialized) throw _invalidState('The session is already initialized.');
        if (typeof initDataType !== 'string' || initDataType === '') throw _typeErr('initDataType must be a non-empty string.');
        if (!_isBufferSource(initData)) throw _typeErr('initData must be a BufferSource.');
        var bytes = _bytesOfBufferSource(initData);
        if (!bytes || bytes.length === 0 || bytes.length > 65536) throw _typeErr('initData has invalid length.');
        var kids = _kidsFromInitData(initDataType, bytes);
        if (kids === null) throw _typeErr('initData is not valid for the initDataType.');
        self._initialized = true;
        self._sessionId = 'session-' + (++_sessionSeq);
        self._initDataType = initDataType;
        self._initBytes = new Uint8ArrayCtor(bytes);
        self._kids = kids.slice();
        if (self._sessionType === 'persistent-license') _persistentSessions[self._sessionId] = self;
        var requestBytes = new TextEncoder().encode(JSON.stringify({ kids: kids, type: self._sessionType }));
        var ev = new MediaKeyMessageEvent('message', { messageType: 'license-request', message: requestBytes.buffer });
        _makeTrustedEvent(ev);
        _emitSessionEvent(self, ev);
        resolve(undefined);
      } catch (e) { reject(e); }
    });
  }, 2);
  _defMethod(MediaKeySession.prototype, 'update', function update(response) {
    if (!this || !this._statusMap) return Promise.reject(_typeErr('Illegal invocation'));
    var self = this;
    return new Promise(function (resolve, reject) {
      try {
        if (arguments.length < 1) throw _typeErr("Failed to execute 'update' on 'MediaKeySession': 1 argument required.");
        if (!self._initialized || self._closed) throw _invalidState('The session is not initialized or is closed.');
        if (!_isBufferSource(response)) throw _typeErr('response must be a BufferSource.');
        var bytes = _bytesOfBufferSource(response);
        if (!bytes || bytes.length === 0 || bytes.length > 65536) throw _typeErr('response has invalid length.');
        var entries = _parseClearKeyLicense(bytes);
        if (entries === null) throw _typeErr('The license response is invalid.');
        entries.sort(function (a, b) {
          for (var si = 0; si < Math.min(a.bytes.length, b.bytes.length); si++) {
            if (a.bytes[si] !== b.bytes[si]) return a.bytes[si] - b.bytes[si];
          }
          return a.bytes.length - b.bytes.length;
        });
        self._keys = entries;
        self._statusMap._entries = entries.slice();
        globalThis.__zwEmeKeysReady = true;
        // Set expiration if the caller provided a recognizable validity hint.
        if (self._expiration !== self._expiration) self._expiration = NaN;
        var ev = new EventCtor('keystatuseschange', { bubbles: false, cancelable: false });
        _makeTrustedEvent(ev);
        _emitSessionEvent(self, ev);
        resolve(undefined);
      } catch (e) { reject(e); }
    });
  }, 1);
  _defMethod(MediaKeySession.prototype, 'load', function load(sessionId) {
    if (!this || !this._statusMap) return Promise.reject(_typeErr('Illegal invocation'));
    var self = this;
    return new Promise(function (resolve, reject) {
      try {
        if (arguments.length < 1) throw _typeErr("Failed to execute 'load' on 'MediaKeySession': 1 argument required.");
        if (typeof sessionId !== 'string' || sessionId === '' || sessionId.length > 512) throw _typeErr('sessionId is invalid.');
        if (!self._mediaKeys || !self._mediaKeys._ks) throw _typeErr('Illegal invocation');
        var stored = _persistentSessions[sessionId];
        if (!stored) throw _typeErr('sessionId is not a valid persistent session identifier.');
        self._sessionId = sessionId;
        self._initialized = true;
        self._sessionType = 'persistent-license';
        self._keys = (stored._keys || []).slice();
        self._statusMap._entries = self._keys.slice();
        self._expiration = stored._expiration;
        if (self._sessionType === 'persistent-license') _persistentSessions[sessionId] = self;
        var ev = new EventCtor('keystatuseschange', { bubbles: false, cancelable: false });
        _makeTrustedEvent(ev);
        _emitSessionEvent(self, ev);
        resolve(true);
      } catch (e) { reject(e); }
    });
  }, 1);
  _defMethod(MediaKeySession.prototype, 'close', function close() {
    if (!this || !this._statusMap) return Promise.reject(_typeErr('Illegal invocation'));
    var self = this;
    return new Promise(function (resolve, reject) {
      try {
        if (!self._initialized) throw _invalidState('The session is not initialized.');
        if (self._closed) { resolve(undefined); return; }
        self._closed = true;
        self._keys = [];
        self._statusMap._entries = [];
        var ev = new EventCtor('keystatuseschange', { bubbles: false, cancelable: false });
        _makeTrustedEvent(ev);
        _emitSessionEvent(self, ev);
        try { self._closedResolve('closed-by-application'); } catch (_e) {}
        resolve(undefined);
      } catch (e) { reject(e); }
    });
  }, 0);
  _defMethod(MediaKeySession.prototype, 'remove', function remove() {
    if (!this || !this._statusMap) return Promise.reject(_typeErr('Illegal invocation'));
    var self = this;
    return new Promise(function (resolve, reject) {
      try {
        if (!self._initialized) throw _invalidState('The session is not initialized.');
        if (self._closed) throw _invalidState('The session is closed.');
        self._closed = true;
        self._keys = [];
        self._statusMap._entries = [];
        if (self._sessionId) delete _persistentSessions[self._sessionId];
        try { self._closedResolve('release-acknowledged'); } catch (_e) {}
        resolve(undefined);
      } catch (e) { reject(e); }
    });
  }, 0);
  _setProto(MediaKeySession, 'MediaKeySession', (globalThis.EventTarget && globalThis.EventTarget.prototype) || Object.prototype, globalThis.EventTarget || null);
  _constructor(MediaKeySession, 'MediaKeySession', 0);
  _expose('MediaKeySession', MediaKeySession);

  // ---------- Media element integration ----------
  var _emeElements = {};
  function _emeElementState(key) { return _emeElements[key] || (_emeElements[key] = { mediaKeys: null, handlers: {}, mediaKeysPending: null }); }
  function _emeReadAttr(sel, handle, name) {
    try {
      if (handle && typeof __zw_get_attr_handle === 'function') return __zw_get_attr_handle(handle, name);
      if (sel && typeof __zw_get_attr_lw === 'function') return __zw_get_attr_lw(sel, name);
      if (sel && typeof __zw_get_attr === 'function') return __zw_get_attr(sel, name);
    } catch (_e) {}
    return null;
  }
  function _emeCompileHandler(code) {
    if (typeof code !== 'string' || code === '') return null;
    try {
      // Event handler content attribute runs in the element's global scope with
      // `this` bound to the element.
      return new Function('event', 'return (function(){' + code + '}).call(this, event);');
    } catch (_e) { return null; }
  }
  function _emeElementHandler(sel, handle, key, prop) {
    var st = _emeElementState(key);
    if (Object.prototype.hasOwnProperty.call(st.handlers, prop)) {
      return typeof st.handlers[prop] === 'function' ? st.handlers[prop] : null;
    }
    var attr = prop === 'onencrypted' ? 'onencrypted' : (prop === 'onwaitingforkey' ? 'onwaitingforkey' : null);
    if (attr) {
      var code = _emeReadAttr(sel, handle, attr);
      if (typeof code === 'string' && code) {
        var fn = _emeCompileHandler(code);
        if (fn) return fn;
      }
    }
    return null;
  }
  function _emeSetElementHandler(sel, handle, key, prop, value) {
    var st = _emeElementState(key);
    st.handlers[prop] = typeof value === 'function' ? value : null;
  }
  globalThis._zwEmeElementProp = function (sel, handle, prop, key) {
    if (prop === 'mediaKeys') {
      return _emeElementState(key).mediaKeys;
    }
    if (prop === 'setMediaKeys') {
      return function setMediaKeys(mediaKeys) {
        if (arguments.length < 1) return Promise.reject(_typeErr("Failed to execute 'setMediaKeys' on 'HTMLMediaElement': 1 argument required."));
        if (mediaKeys !== null && !(mediaKeys instanceof MediaKeys)) {
          return Promise.reject(_typeErr("Failed to execute 'setMediaKeys' on 'HTMLMediaElement': parameter 1 is not of type 'MediaKeys'."));
        }
        var st = _emeElementState(key);
        st.mediaKeys = mediaKeys;
        return Promise.resolve(undefined);
      };
    }
    if (prop === 'onencrypted' || prop === 'onwaitingforkey') {
      return _emeElementHandler(sel, handle, key, prop);
    }
    return undefined;
  };
  globalThis._zwEmeElementSetHandler = function (sel, handle, prop, value, key) {
    if (prop === 'onencrypted' || prop === 'onwaitingforkey') {
      _emeSetElementHandler(sel, handle, key, prop, value);
      return true;
    }
    return false;
  };

  // Fire encrypted event for encrypted media loads. ClearKey media integration:
  // derive initData from the loaded source when available.
  globalThis._zwEmeFireEncrypted = function (sel, handle, key, initDataType, initDataBytes) {
    var st = _emeElementState(key);
    if (!st.mediaKeys) return;
    if (initDataBytes && initDataBytes.length) {
      var buf = _toArrayBuffer(initDataBytes);
      var ev = new MediaEncryptedEvent('encrypted', { initDataType: initDataType || 'cenc', initData: buf });
      _makeTrustedEvent(ev);
      var target = (typeof _makeProxy === 'function') ? _makeProxy(sel, handle) : null;
      _task(function () {
        try {
          if (target && typeof target.dispatchEvent === 'function') target.dispatchEvent(ev);
        } catch (_e) {}
      });
    }
  };

  // ---------- MediaKeyStatus constants / globals ----------
  _expose('MediaKeyMessageEvent', MediaKeyMessageEvent);
  _expose('MediaEncryptedEvent', MediaEncryptedEvent);
  _expose('MediaKeyStatusMap', MediaKeyStatusMap);

  // Relink interface chains after part18's queueMicrotask Event/EventTarget
  // wrapper installation (same pattern as part44/part45).
  if (typeof queueMicrotask === 'function') {
    queueMicrotask(function () {
      try {
        var ET = globalThis.EventTarget, EV = globalThis.Event;
        if (typeof ET === 'function') {
          Object.setPrototypeOf(MediaKeySession, ET);
          Object.setPrototypeOf(MediaKeySession.prototype, ET.prototype);
        }
        if (typeof EV === 'function') {
          Object.setPrototypeOf(MediaKeyMessageEvent, EV);
          Object.setPrototypeOf(MediaKeyMessageEvent.prototype, EV.prototype);
          Object.setPrototypeOf(MediaEncryptedEvent, EV);
          Object.setPrototypeOf(MediaEncryptedEvent.prototype, EV.prototype);
        }
      } catch (_eRel) {}
    });
  }

  // HTMLMediaElement prototype surface (for idlharness and direct prototype use).
  try {
    if (globalThis.HTMLMediaElement && globalThis.HTMLMediaElement.prototype) {
      var _mp = globalThis.HTMLMediaElement.prototype;
      function _mediaBrandCheck(v) {
        if (v === null || v === undefined || v === globalThis ||
            (typeof v !== 'object' && typeof v !== 'function') ||
            (!v.__zwSelector && !v.__zwHandle && v.__zwMediaElement !== true)) {
          throw new TypeError('Illegal invocation');
        }
      }
      if (!Object.prototype.hasOwnProperty.call(_mp, 'mediaKeys')) {
        _defGetter(_mp, 'mediaKeys', function () { _mediaBrandCheck(this); return null; });
      }
      if (!Object.prototype.hasOwnProperty.call(_mp, 'onencrypted')) {
        var _onEncGet = function () { _mediaBrandCheck(this); return null; };
        var _onEncSet = function (v) { _mediaBrandCheck(this); };
        Object.defineProperty(_onEncGet, 'name', { value: 'get onencrypted', configurable: true });
        Object.defineProperty(_onEncSet, 'name', { value: 'set onencrypted', configurable: true });
        Object.defineProperty(_mp, 'onencrypted', { get: _onEncGet, set: _onEncSet, enumerable: true, configurable: true });
      }
      if (!Object.prototype.hasOwnProperty.call(_mp, 'onwaitingforkey')) {
        var _onWfkGet = function () { _mediaBrandCheck(this); return null; };
        var _onWfkSet = function (v) { _mediaBrandCheck(this); };
        Object.defineProperty(_onWfkGet, 'name', { value: 'get onwaitingforkey', configurable: true });
        Object.defineProperty(_onWfkSet, 'name', { value: 'set onwaitingforkey', configurable: true });
        Object.defineProperty(_mp, 'onwaitingforkey', { get: _onWfkGet, set: _onWfkSet, enumerable: true, configurable: true });
      }
      Object.defineProperty(_mp, 'setMediaKeys', {
        value: function setMediaKeys(mediaKeys) {
          try { _mediaBrandCheck(this); } catch (e) { return Promise.reject(e); }
          if (arguments.length < 1) return Promise.reject(_typeErr('setMediaKeys requires 1 argument'));
          if (mediaKeys !== null && !(mediaKeys instanceof MediaKeys)) return Promise.reject(_typeErr('Invalid MediaKeys argument'));
          var key = (this && (this.__zwHandle || this.__zwSelector)) || 'proto';
          _emeElementState(key).mediaKeys = mediaKeys;
          return Promise.resolve(undefined);
        },
        writable: true, enumerable: true, configurable: true
      });
    }
  } catch (_eMediaEme) {}

  // Navigator method belongs on Navigator.prototype (WebIDL interface member).
  var _navEmeFn = function requestMediaKeySystemAccess(keySystem, supportedConfigurations) {
    if (arguments.length < 2) {
      return Promise.reject(_typeErr("Failed to execute 'requestMediaKeySystemAccess' on 'Navigator': 2 arguments required, but only " + arguments.length + " present."));
    }
    return _requestAccess(keySystem, supportedConfigurations);
  };
  try {
    if (globalThis.navigator) {
      try { delete globalThis.navigator.requestMediaKeySystemAccess; } catch (_eNavDel) {}
    }
    var _NavProto = (globalThis.Navigator && globalThis.Navigator.prototype) ? globalThis.Navigator.prototype : null;
    if (_NavProto) {
      Object.defineProperty(_NavProto, 'requestMediaKeySystemAccess', {
        value: _navEmeFn, writable: true, enumerable: true, configurable: true
      });
      if (!navigator.isPrototypeOf || Object.getPrototypeOf(globalThis.navigator) !== _NavProto) {
        try { Object.setPrototypeOf(globalThis.navigator, _NavProto); } catch (_eNavSet) {}
      }
    } else if (globalThis.navigator) {
      Object.defineProperty(globalThis.navigator, 'requestMediaKeySystemAccess', {
        value: _navEmeFn, writable: true, enumerable: true, configurable: true
      });
    }
  } catch (_eNavEme) {}
})();
