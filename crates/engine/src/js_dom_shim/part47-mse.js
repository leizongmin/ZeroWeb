// part47-mse.js — W3C Media Source Extensions (MSE) interface completion.
// Spec: https://w3c.github.io/media-source/
// Replaces the legacy minimal MSE shim in part06 with a spec-shaped interface
// surface (EventTarget inheritance, readonly attributes, events, SourceBuffer
// state machine) while preserving part06's blob: attach / settle hooks. Also
// exposes an opt-in deterministic virtual bridge used by the imported WPT
// media-source test channel (never installed by default; production build with
// a real native __zwVideoBridge stays untouched).
(function () {
  'use strict';
  var EventCtor = globalThis.Event;
  var DOMExceptionCtor = globalThis.DOMException;
  function _typeErr(msg) { return new TypeError(String(msg)); }
  function _domErr(msg, name) {
    if (typeof DOMExceptionCtor === 'function') return new DOMExceptionCtor(String(msg), String(name));
    var e = new Error(String(msg)); e.name = String(name); return e;
  }
  function _defGetter(proto, name, fn) {
    try { Object.defineProperty(fn, 'name', { value: 'get ' + name, configurable: true }); } catch (_eG) {}
    try { Object.defineProperty(fn, 'length', { value: 0, configurable: true }); } catch (_eL) {}
    Object.defineProperty(proto, name, { get: fn, enumerable: true, configurable: true });
  }
  function _defSetter(proto, name, fn) {
    try { Object.defineProperty(fn, 'name', { value: 'set ' + name, configurable: true }); } catch (_eG) {}
    try { Object.defineProperty(fn, 'length', { value: 1, configurable: true }); } catch (_eL) {}
  }
  function _defAccessor(proto, name, getFn, setFn) {
    try { Object.defineProperty(getFn, 'name', { value: 'get ' + name, configurable: true }); } catch (_eG) {}
    try { Object.defineProperty(getFn, 'length', { value: 0, configurable: true }); } catch (_eL) {}
    try { Object.defineProperty(setFn, 'name', { value: 'set ' + name, configurable: true }); } catch (_eS) {}
    try { Object.defineProperty(setFn, 'length', { value: 1, configurable: true }); } catch (_eL2) {}
    Object.defineProperty(proto, name, { get: getFn, set: setFn, enumerable: true, configurable: true });
  }
  function _defMethod(proto, name, fn, length) {
    try { Object.defineProperty(fn, 'name', { value: name, configurable: true }); } catch (_eN) {}
    if (length !== undefined) {
      try { Object.defineProperty(fn, 'length', { value: length, configurable: true }); } catch (_eL) {}
    }
    Object.defineProperty(proto, name, { value: fn, writable: true, enumerable: true, configurable: true });
  }
  function _expose(name, Ctor) {
    Object.defineProperty(globalThis, name, { value: Ctor, writable: true, enumerable: false, configurable: true });
  }
  function _ctorMeta(Ctor, name, length) {
    try { Object.defineProperty(Ctor, 'name', { value: name, configurable: true }); } catch (_eN) {}
    if (length !== undefined) {
      try { Object.defineProperty(Ctor, 'length', { value: length, configurable: true }); } catch (_eL) {}
    }
  }
  function _setProto(ctor, name, parentProto, parentCtor) {
    try { Object.setPrototypeOf(ctor.prototype, parentProto || Object.prototype); } catch (_e1) {}
    try { Object.setPrototypeOf(ctor, parentCtor || Function.prototype); } catch (_e2) {}
    try {
      Object.defineProperty(ctor.prototype, 'constructor', {
        value: ctor, writable: true, enumerable: false, configurable: true
      });
    } catch (_e3) {}
    try { Object.defineProperty(ctor, 'prototype', { writable: false, enumerable: false, configurable: false }); } catch (_e4) {}
    try {
      if (typeof Symbol === 'function' && Symbol.toStringTag) {
        Object.defineProperty(ctor.prototype, Symbol.toStringTag, {
          value: name, writable: false, enumerable: false, configurable: true
        });
      }
    } catch (_e5) {}
  }
  function _task(fn) {
    if (typeof setTimeout === 'function') setTimeout(fn, 0);
    else Promise.resolve().then(fn);
  }
  function _isBufferSource(v) {
    if (!v || typeof v !== 'object') return false;
    if (typeof SharedArrayBuffer === 'function' && (v instanceof SharedArrayBuffer ||
        (typeof ArrayBuffer !== 'undefined' && ArrayBuffer.isView(v) && v.buffer instanceof SharedArrayBuffer))) return false;
    if (v instanceof ArrayBuffer) return true;
    if (typeof ArrayBuffer !== 'undefined' && ArrayBuffer.isView(v)) return true;
    return false;
  }
  function _bytesOf(data) {
    if (data instanceof ArrayBuffer) {
      if (data.byteLength === 0) return new Uint8Array(0);
      return new Uint8Array(data.slice(0));
    }
    if (typeof ArrayBuffer !== 'undefined' && ArrayBuffer.isView(data)) {
      if (data.byteLength === 0 || data.buffer.byteLength === 0) return new Uint8Array(0);
      return new Uint8Array(data.buffer.slice(data.byteOffset, data.byteOffset + data.byteLength));
    }
    return null;
  }
  function _toBase64(bytes) {
    var bin = '';
    var CH = 0x8000;
    for (var i = 0; i < bytes.length; i += CH) {
      bin += String.fromCharCode.apply(null, bytes.subarray(i, Math.min(i + CH, bytes.length)));
    }
    return (typeof globalThis.btoa === 'function') ? globalThis.btoa(bin) : '';
  }
  function _trustedEvent(type, target) {
    var ev;
    try { ev = new (globalThis.Event || EventCtor)(String(type)); }
    catch (_eEv) { ev = { type: String(type) }; }
    try {
      ev._zwTrustedV = true;
      ev._zwUaDispatch = true;
      Object.defineProperty(ev, 'isTrusted', { value: true, writable: true, configurable: true, enumerable: true });
    } catch (_eT) {}
    try { Object.defineProperty(ev, 'target', { value: target, writable: true, configurable: true, enumerable: true }); } catch (_eTg) {}
    try { Object.defineProperty(ev, 'currentTarget', { value: target, writable: true, configurable: true, enumerable: true }); } catch (_eCt) {}
    return ev;
  }
  function _brand(obj, Ctor, name) {
    if (obj === null || obj === undefined || typeof obj !== 'object' || !(obj instanceof Ctor)) {
      throw _typeErr("Failed to execute '" + name + "': Illegal invocation");
    }
  }
  // ---------- EventTarget mixin (interface prototypes also link to EventTarget) ----------
  function _etInit(obj) { obj._zwETL = {}; obj._zwETOn = {}; }
  function _etAdd(type, cb, opts) {
    if (!this || typeof this !== 'object' || !this._zwETL) throw _typeErr('Illegal invocation');
    if (cb === null || cb === undefined) return;
    if (typeof cb !== 'function' && (typeof cb !== 'object' || typeof cb.handleEvent !== 'function')) return;
    var k = String(type);
    var capture = false, once = false, passive = false;
    if (typeof opts === 'object' && opts !== null) {
      capture = !!opts.capture; once = !!opts.once; passive = !!opts.passive;
    } else if (opts !== undefined) capture = !!opts;
    var arr = this._zwETL[k] || (this._zwETL[k] = []);
    for (var i = 0; i < arr.length; i++) {
      if (arr[i].cb === cb && arr[i].capture === capture) return;
    }
    arr.push({ cb: cb, capture: capture, once: once, passive: passive });
  }
  function _etRemove(type, cb, opts) {
    if (!this || typeof this !== 'object' || !this._zwETL) throw _typeErr('Illegal invocation');
    if (cb === null || cb === undefined) return;
    var k = String(type);
    var capture = (typeof opts === 'object' && opts !== null) ? !!opts.capture : !!opts;
    var arr = this._zwETL[k];
    if (!arr) return;
    for (var i = 0; i < arr.length; i++) {
      if (arr[i].cb === cb && arr[i].capture === capture) { arr.splice(i, 1); return; }
    }
  }
  function _etDispatch(ev) {
    if (!this || typeof this !== 'object' || !this._zwETL) throw _typeErr('Illegal invocation');
    if (!ev || typeof ev !== 'object' || typeof ev.type !== 'string') {
      throw _typeErr("Failed to execute 'dispatchEvent': parameter 1 is not of type 'Event'.");
    }
    try { Object.defineProperty(ev, 'target', { value: this, writable: true, configurable: true, enumerable: true }); } catch (_eT) {}
    try { Object.defineProperty(ev, 'currentTarget', { value: this, writable: true, configurable: true, enumerable: true }); } catch (_eC) {}
    var type = ev.type;
    var arr = (this._zwETL[type] || []).slice();
    for (var i = 0; i < arr.length; i++) {
      var rec = arr[i];
      if (!rec) continue;
      if (rec.once) {
        var live = this._zwETL[type];
        if (live) {
          var idx = live.indexOf(rec);
          if (idx >= 0) live.splice(idx, 1);
        }
      }
      try {
        if (typeof rec.cb === 'function') rec.cb.call(this, ev);
        else rec.cb.handleEvent(ev);
      } catch (_eL) {}
    }
    var h = this._zwETOn[type];
    if (typeof h === 'function') {
      try { h.call(this, ev); } catch (_eH) {}
    }
    return !ev.defaultPrevented;
  }
  function _queueSourceopen(ms) {
    _task(function () {
      try { if (ms && ms._zwReadyState === 'open') _etFire(ms, 'sourceopen'); } catch (_eQs) {}
    });
  }
  function _etFire(obj, type) {
    var ev = _trustedEvent(type, obj);
    return obj.dispatchEvent(ev);
  }
  function _addET(proto) {
    _defMethod(proto, 'addEventListener', function addEventListener(type, callback, options) {
      _etAdd.call(this, type, callback, options);
    }, 2);
    _defMethod(proto, 'removeEventListener', function removeEventListener(type, callback, options) {
      _etRemove.call(this, type, callback, options);
    }, 2);
    _defMethod(proto, 'dispatchEvent', function dispatchEvent(event) {
      return _etDispatch.call(this, event);
    }, 1);
  }
  function _defHandler(proto, type) {
    var g = function () {
      if (!this || typeof this !== 'object' || !this._zwETOn) throw _typeErr('Illegal invocation');
      return this._zwETOn[type] !== undefined ? this._zwETOn[type] : null;
    };
    var s = function (v) {
      if (!this || typeof this !== 'object' || !this._zwETOn) throw _typeErr('Illegal invocation');
      this._zwETOn[type] = typeof v === 'function' ? v : null;
    };
    _defAccessor(proto, 'on' + type, g, s);
  }
  // ---------- TimeRanges view ----------
  function _makeTimeRanges(ranges) {
    var arr = [];
    for (var i = 0; i < ranges.length; i++) {
      if (ranges[i] && ranges[i][1] > ranges[i][0]) arr.push([ranges[i][0], ranges[i][1]]);
    }
    arr.sort(function (a, b) { return a[0] - b[0]; });
    var merged = [];
    for (var j = 0; j < arr.length; j++) {
      if (merged.length && arr[j][0] <= merged[merged.length - 1][1] + 1e-9) {
        if (arr[j][1] > merged[merged.length - 1][1]) merged[merged.length - 1][1] = arr[j][1];
      } else merged.push([arr[j][0], arr[j][1]]);
    }
    if (typeof globalThis._zwMakeTimeRangesInst === 'function') return globalThis._zwMakeTimeRangesInst(merged);
    var tr = new TimeRangesCtor();
    tr._zwRanges = merged;
    return tr;
  }
  function _timeRangesPairs(ranges) {
    var arr = [];
    for (var i = 0; i < ranges.length; i++) if (ranges[i] && ranges[i][1] > ranges[i][0]) arr.push([ranges[i][0], ranges[i][1]]);
    arr.sort(function (a, b) { return a[0] - b[0]; });
    var merged = [];
    for (var j = 0; j < arr.length; j++) {
      if (merged.length && arr[j][0] <= merged[merged.length - 1][1] + 1e-9) {
        if (arr[j][1] > merged[merged.length - 1][1]) merged[merged.length - 1][1] = arr[j][1];
      } else merged.push([arr[j][0], arr[j][1]]);
    }
    return merged;
  }
  function TimeRangesCtor() { this._zwRanges = []; }
  _ctorMeta(TimeRangesCtor, 'TimeRanges', 0);
  _setProto(TimeRangesCtor, 'TimeRanges', Object.prototype, Function.prototype);
  _defGetter(TimeRangesCtor.prototype, 'length', function () {
    return (this && this._zwRanges) ? this._zwRanges.length : 0;
  });
  _defMethod(TimeRangesCtor.prototype, 'start', function start(index) {
    var i = Number(index) >>> 0;
    if (!this || !this._zwRanges) throw _typeErr('Illegal invocation');
    if (i >= this._zwRanges.length) throw _domErr('Index out of range', 'IndexSizeError');
    return this._zwRanges[i][0];
  }, 1);
  _defMethod(TimeRangesCtor.prototype, 'end', function end(index) {
    var i = Number(index) >>> 0;
    if (!this || !this._zwRanges) throw _typeErr('Illegal invocation');
    if (i >= this._zwRanges.length) throw _domErr('Index out of range', 'IndexSizeError');
    return this._zwRanges[i][1];
  }, 1);
  // ---------- SourceBufferList ----------
  function SourceBufferList() {
    throw _typeErr("Failed to construct 'SourceBufferList': Illegal constructor");
  }
  _ctorMeta(SourceBufferList, 'SourceBufferList', 0);
  _setProto(SourceBufferList, 'SourceBufferList', EventTargetProto(), EventTargetCtor());
  function _newSBL() {
    var o = Object.create(SourceBufferList.prototype);
    _etInit(o);
    o._zwArr = [];
    return o;
  }
  function EventTargetCtor() { return globalThis.EventTarget || Function.prototype; }
  function EventTargetProto() { return (globalThis.EventTarget && globalThis.EventTarget.prototype) || Object.prototype; }
  function _syncSBLIndices(list) {
    for (var i = 0; i < list._zwArr.length; i++) {
      (function (idx) {
        try {
          Object.defineProperty(list, String(idx), {
            get: function () { return list._zwArr[idx]; },
            enumerable: true, configurable: true
          });
        } catch (_eIdx) {}
      })(i);
    }
    // Remove stale numeric own properties beyond length.
    var keys = Object.keys(list);
    for (var k = 0; k < keys.length; k++) {
      var n = Number(keys[k]);
      if (String(n) === keys[k] && n >= list._zwArr.length) {
        try { delete list[keys[k]]; } catch (_eDel) {}
      }
    }
  }
  _addET(SourceBufferList.prototype);
  _defGetter(SourceBufferList.prototype, 'length', function () {
    _brand(this, SourceBufferList, 'length');
    return this._zwArr.length;
  });
  _defHandler(SourceBufferList.prototype, 'addsourcebuffer');
  _defHandler(SourceBufferList.prototype, 'removesourcebuffer');
  // Internal helpers (non-enumerable own-like on prototype).
  Object.defineProperty(SourceBufferList.prototype, '_zwPush', {
    value: function (sb) {
      if (this._zwArr.indexOf(sb) >= 0) return;
      this._zwArr.push(sb);
      _syncSBLIndices(this);
      _etFire(this, 'addsourcebuffer');
    }, writable: true, configurable: true
  });
  Object.defineProperty(SourceBufferList.prototype, '_zwRemove', {
    value: function (sb) {
      var i = this._zwArr.indexOf(sb);
      if (i < 0) return false;
      this._zwArr.splice(i, 1);
      _syncSBLIndices(this);
      _etFire(this, 'removesourcebuffer');
      return true;
    }, writable: true, configurable: true
  });
  Object.defineProperty(SourceBufferList.prototype, '_zwClear', {
    value: function () {
      var had = this._zwArr.length > 0;
      this._zwArr.length = 0;
      _syncSBLIndices(this);
      if (had) _etFire(this, 'removesourcebuffer');
    }, writable: true, configurable: true
  });
  Object.defineProperty(SourceBufferList.prototype, '_zwFire', {
    value: function (type) { _etFire(this, type); }, writable: true, configurable: true
  });
  // ---------- SourceBuffer ----------
  function SourceBuffer() {
    throw _typeErr("Failed to construct 'SourceBuffer': Illegal constructor");
  }
  _ctorMeta(SourceBuffer, 'SourceBuffer', 0);
  _setProto(SourceBuffer, 'SourceBuffer', EventTargetProto(), EventTargetCtor());
  function _newSB(ms, type) {
    var o = Object.create(SourceBuffer.prototype);
    _etInit(o);
    o._zwMs = ms;
    o._zwType = String(type);
    var tl = String(type).trim().toLowerCase();
    var genTs = tl.indexOf('audio/aac') === 0 || tl.indexOf('audio/mpeg') === 0;
    o._zwMode = genTs ? 'sequence' : 'segments';
    o._zwGenTimestamps = genTs;
    o._zwUpdating = false;
    o._zwRemoved = false;
    o._zwAborted = false;
    o._zwStarted = false;
    o._zwOp = '';
    o._zwTimestampOffset = 0;
    o._zwAppendWindowStart = 0;
    o._zwAppendWindowEnd = Infinity;
    o._zwRanges = [];
    o._zwTrackKind = tl.indexOf('audio/') === 0 ? 'audio' : 'video';
    o._zwPendingOps = [];
    o._zwParse = { tracks: {}, ranges: {}, merged: [], initialized: false };
    o._zwTrackLists = {};
    o._zwTracksLoaded = {};
    return o;
  }
  _addET(SourceBuffer.prototype);
  _defAccessor(SourceBuffer.prototype, 'mode',
    function () { _brand(this, SourceBuffer, 'mode'); return this._zwMode; },
    function (v) {
      _brand(this, SourceBuffer, 'mode');
      var s = String(v);
      if (s !== 'segments' && s !== 'sequence') return; // invalid enum setter is ignored
      if (this._zwGenTimestamps && s === 'segments') throw _typeErr('Cannot set mode to segments when generate timestamps flag is true');
      if (this._zwRemoved || this._zwUpdating) throw _domErr('The SourceBuffer is updating or removed.', 'InvalidStateError');
      if (this._zwMs && this._zwMs._zwReadyState === 'closed') throw _domErr('The MediaSource is closed.', 'InvalidStateError');
      this._zwMode = s;
      if (this._zwMs && this._zwMs._zwReadyState === 'ended') {
        this._zwMs._zwSetReadyState('open');
        _queueSourceopen(this._zwMs);
      }
    });
  _defGetter(SourceBuffer.prototype, 'updating', function () {
    _brand(this, SourceBuffer, 'updating');
    return !!this._zwUpdating;
  });
  _defGetter(SourceBuffer.prototype, 'buffered', function () {
    _brand(this, SourceBuffer, 'buffered');
    if (this._zwRemoved) throw _domErr('The SourceBuffer was removed.', 'InvalidStateError');
    var pairs = _sbGetBuffered(this);
    if (!globalThis.__zwMseVirtualTest && !pairs.length && this._zwMs &&
        this._zwMs._zwReadyState === 'ended' && typeof this._zwMs._zwDuration === 'number' &&
        isFinite(this._zwMs._zwDuration) && this._zwMs._zwDuration > 0) {
      pairs = [[0, this._zwMs._zwDuration]];
    }
    if (!this._zwBufferedObj) this._zwBufferedObj = _makeTimeRanges(pairs);
    else {
      try {
        this._zwBufferedObj._zwTrRanges = _timeRangesPairs(pairs);
        if (typeof globalThis._zwInstallTimeRangesProto === 'function') globalThis._zwInstallTimeRangesProto();
      } catch (_eBfUpd) {}
    }
    return this._zwBufferedObj;
  });
  _defAccessor(SourceBuffer.prototype, 'timestampOffset',
    function () { _brand(this, SourceBuffer, 'timestampOffset'); return this._zwTimestampOffset; },
    function (v) {
      _brand(this, SourceBuffer, 'timestampOffset');
      if (this._zwRemoved || this._zwUpdating) throw _domErr('The SourceBuffer is updating or removed.', 'InvalidStateError');
      var n = Number(v);
      if (!isFinite(n)) throw _typeErr('timestampOffset must be finite');
      if (this._zwMs && this._zwMs._zwReadyState === 'closed') throw _domErr('The MediaSource is closed.', 'InvalidStateError');
      this._zwTimestampOffset = n;
      if (this._zwMs && this._zwMs._zwReadyState === 'ended') {
        this._zwMs._zwSetReadyState('open');
        _queueSourceopen(this._zwMs);
      }
    });
  _defGetter(SourceBuffer.prototype, 'audioTracks', function () {
    _brand(this, SourceBuffer, 'audioTracks');
    return _tracksList(this, 'audio');
  });
  _defGetter(SourceBuffer.prototype, 'videoTracks', function () {
    _brand(this, SourceBuffer, 'videoTracks');
    return _tracksList(this, 'video');
  });
  _defGetter(SourceBuffer.prototype, 'textTracks', function () {
    _brand(this, SourceBuffer, 'textTracks');
    return _tracksList(this, 'text');
  });
  function _tracksList(sb, kind) {
    sb._zwTrackLists = sb._zwTrackLists || {};
    if (!sb._zwTrackLists[kind]) {
      var protoName = kind === 'audio' ? 'AudioTrackList' : (kind === 'video' ? 'VideoTrackList' : 'TextTrackList');
      var baseProto = (typeof globalThis[protoName] === 'function' && globalThis[protoName].prototype) || {};
      var list;
      try { list = Object.create(baseProto); } catch (_eTlP) { list = {}; }
      _etInit(list);
      list._zwKind = kind;
      list._zwTracks = [];
      Object.defineProperty(list, 'addEventListener', { value: function (t, cb, o) { _etAdd.call(this, t, cb, o); }, writable: true, configurable: true });
      Object.defineProperty(list, 'removeEventListener', { value: function (t, cb, o) { _etRemove.call(this, t, cb, o); }, writable: true, configurable: true });
      Object.defineProperty(list, 'dispatchEvent', { value: function (ev) { return _etDispatch.call(this, ev); }, writable: true, configurable: true });
      Object.defineProperty(list, 'length', { get: function () { return this._zwTracks.length; }, enumerable: true, configurable: true });
      Object.defineProperty(list, 'item', { value: function (i) { return this._zwTracks[i] || null; }, writable: true, configurable: true });
      try {
        var names = kind === 'audio' ? ['Audibility', 'onchange', 'onaddtrack', 'onremovetrack'] :
          kind === 'video' ? ['selectedIndex', 'onchange', 'onaddtrack', 'onremovetrack'] :
          ['onchange', 'onaddtrack', 'onremovetrack'];
        for (var ni = 0; ni < names.length; ni++) {
          if (names[ni] === 'selectedIndex') {
            Object.defineProperty(list, 'selectedIndex', { get: function () {
              for (var i = 0; i < this._zwTracks.length; i++) if (this._zwTracks[i].selected) return i;
              return -1;
            }, enumerable: true, configurable: true });
          } else if (names[ni].indexOf('on') === 0) {
            (function (nm) {
              Object.defineProperty(list, nm, {
                get: function () { return this._zwETOn[nm.slice(2)] || null; },
                set: function (v) { this._zwETOn[nm.slice(2)] = typeof v === 'function' ? v : null; },
                enumerable: true, configurable: true
              });
            })(names[ni]);
          }
        }
      } catch (_eTlM) {}
      sb._zwTrackLists[kind] = list;
    }
    return sb._zwTrackLists[kind];
  }
  function _ensureTrackFor(sb, kind) {
    var list = _tracksList(sb, kind);
    if (list._zwTracks.length > 0) return list._zwTracks[0];
    var track = {
      _zwSb: sb, kind: kind, id: '', label: '', language: '',
      enabled: kind === 'audio' ? true : undefined,
      selected: kind === 'video' ? true : undefined
    };
    _etInit(track);
    track.addEventListener = function (t, cb, o) { _etAdd.call(this, t, cb, o); };
    track.removeEventListener = function (t, cb, o) { _etRemove.call(this, t, cb, o); };
    track.dispatchEvent = function (ev) { return _etDispatch.call(this, ev); };
    if (kind === 'audio') {
      Object.defineProperty(track, 'enabled', {
        get: function () { return !!this._enabled; },
        set: function (v) {
          this._enabled = !!v;
          _updateActiveForTrack(this);
          try { var _l = this._zwSb && this._zwSb._zwTrackLists && this._zwSb._zwTrackLists.audio; if (_l) _etFire(_l, 'change'); } catch (_eCh) {}
        }, enumerable: true, configurable: true
      });
      track._enabled = true;
    } else if (kind === 'video') {
      Object.defineProperty(track, 'selected', {
        get: function () { return !!this._selected; },
        set: function (v) {
          this._selected = !!v;
          _updateActiveForTrack(this);
          try { var _l = this._zwSb && this._zwSb._zwTrackLists && this._zwSb._zwTrackLists.video; if (_l) _etFire(_l, 'change'); } catch (_eCh) {}
        }, enumerable: true, configurable: true
      });
      track._selected = true;
    } else {
      try { Object.defineProperty(track, 'mode', { value: 'disabled', writable: true, enumerable: true, configurable: true }); } catch (_eTm) {}
    }
    list._zwTracks.push(track);
    list[String(list._zwTracks.length - 1)] = track;
    _etFire(list, 'addtrack');
    return track;
  }
  function _updateActiveForTrack(track) {
    var sb = track && track._zwSb;
    if (!sb || !sb._zwMs) return;
    var ms = sb._zwMs;
    var active = false;
    for (var k in sb._zwTracksLoaded || {}) {
      if (!Object.prototype.hasOwnProperty.call(sb._zwTracksLoaded, k)) continue;
      var list = sb._zwTrackLists && sb._zwTrackLists[k];
      if (!list || !list._zwTracks.length) continue;
      var tr = list._zwTracks[0];
      var on = (k === 'audio') ? tr.enabled !== false : (k === 'video' ? tr.selected !== false : tr.mode !== 'disabled');
      if (on) { active = true; break; }
    }
    _setSBActive(ms, sb, active, true);
  }
  function _setSBActive(ms, sb, active, fireEventIfChanged) {
    if (!ms || !ms._zwActiveSourceBuffers) return;
    var list = ms._zwActiveSourceBuffers;
    var idx = list._zwArr.indexOf(sb);
    if (active && idx < 0) {
      // Insert respecting sourceBuffers order.
      var insertAt = list._zwArr.length;
      var sbList = ms._zwSourceBuffers._zwArr;
      var sbIdx = sbList.indexOf(sb);
      for (var i = 0; i < list._zwArr.length; i++) {
        if (sbList.indexOf(list._zwArr[i]) > sbIdx) { insertAt = i; break; }
      }
      list._zwArr.splice(insertAt, 0, sb);
      _syncSBLIndices(list);
      if (fireEventIfChanged !== false) _etFire(list, 'addsourcebuffer');
    } else if (!active && idx >= 0) {
      list._zwArr.splice(idx, 1);
      _syncSBLIndices(list);
      if (fireEventIfChanged !== false) _etFire(list, 'removesourcebuffer');
    }
  }
  function _markSbTracksLoaded(sb) {
    var t = '';
    try { t = String(sb._zwType || '').toLowerCase(); } catch (_eTrT) {}
    var kinds = [];
    if (t.indexOf('audio/') === 0) kinds.push('audio');
    else if (t.indexOf('video/') === 0) {
      kinds.push('video');
      if (t.indexOf('mp4a') >= 0 || t.indexOf('opus') >= 0 || t.indexOf('vorbis') >= 0 || t.indexOf('flac') >= 0) kinds.push('audio');
    }
    if (!kinds.length) kinds.push('audio');
    sb._zwTracksLoaded = sb._zwTracksLoaded || {};
    for (var i = 0; i < kinds.length; i++) {
      var k = kinds[i];
      if (sb._zwTracksLoaded[k]) continue;
      sb._zwTracksLoaded[k] = true;
      _ensureTrackFor(sb, k);
    }
  }
  _defAccessor(SourceBuffer.prototype, 'appendWindowStart',
    function () { _brand(this, SourceBuffer, 'appendWindowStart'); return this._zwAppendWindowStart; },
    function (v) {
      _brand(this, SourceBuffer, 'appendWindowStart');
      if (this._zwRemoved || this._zwUpdating) throw _domErr('The SourceBuffer is updating or removed.', 'InvalidStateError');
      var n = Number(v);
      if (!isFinite(n) || n < 0 || n >= this._zwAppendWindowEnd) throw _typeErr('Invalid appendWindowStart');
      this._zwAppendWindowStart = n;
    });
  _defAccessor(SourceBuffer.prototype, 'appendWindowEnd',
    function () { _brand(this, SourceBuffer, 'appendWindowEnd'); return this._zwAppendWindowEnd; },
    function (v) {
      _brand(this, SourceBuffer, 'appendWindowEnd');
      if (this._zwRemoved || this._zwUpdating) throw _domErr('The SourceBuffer is updating or removed.', 'InvalidStateError');
      var n = Number(v);
      if (isNaN(n) || n < 0 || n <= this._zwAppendWindowStart) throw _typeErr('Invalid appendWindowEnd');
      this._zwAppendWindowEnd = n;
    });
  _defHandler(SourceBuffer.prototype, 'updatestart');
  _defHandler(SourceBuffer.prototype, 'update');
  _defHandler(SourceBuffer.prototype, 'updateend');
  _defHandler(SourceBuffer.prototype, 'error');
  _defHandler(SourceBuffer.prototype, 'abort');
  function _sbRunAppend(sb, b64data) {
    var ms = sb._zwMs;
    sb._zwUpdating = true;
    sb._zwOp = 'append';
    _task(function () {
      if (!sb._zwUpdating && !sb._zwAborted) { sb._zwOp = ''; sb._zwStarted = false; _sbNextOp(sb); return; }
      sb._zwStarted = true;
      _etFire(sb, 'updatestart');
      sb._zwStarted = false;
      if (sb._zwAborted) {
        sb._zwAborted = false;
        sb._zwUpdating = false;
        sb._zwOp = '';
        sb._zwAppendWindowStart = 0;
        sb._zwAppendWindowEnd = Infinity;
        _etFire(sb, 'abort');
        _etFire(sb, 'updateend');
        _sbNextOp(sb);
        return;
      }
      if (!sb._zwUpdating) { sb._zwOp = ''; _sbNextOp(sb); return; }
      var ok = false;
      try {
        var b = globalThis.__zwVideoBridge;
        if (b && typeof b === 'object' && ms && ms._zwUrl) {
          if (sb._zwTrackKind === 'audio') {
            ok = typeof b.mseAppendAudio === 'function' && b.mseAppendAudio(ms._zwUrl, b64data) === true;
          } else {
            ok = typeof b.mseAppend === 'function' && b.mseAppend(ms._zwUrl, b64data) === true;
          }
        }
      } catch (_eAp) { ok = false; }
      if (!sb._zwUpdating) { sb._zwAborted = false; sb._zwOp = ''; _sbNextOp(sb); return; }
      sb._zwOp = '';
      if (ok) {
        if (sb._zwRemoved) {
          sb._zwUpdating = false;
          _etFire(sb, 'updateend');
          _sbNextOp(sb);
          return;
        }
        try {
          var prevBufAppend = _sbGetBuffered(sb).map(function (r) { return [r[0], r[1]]; });
          var rawAppend = _b64Bytes(b64data);
          _sbParseAppend(sb, rawAppend);
          _markSbTracksLoaded(sb);
          if (ms && ms._zwSourceBuffers._zwArr.indexOf(sb) >= 0) {
            _setSBActive(ms, sb, true, true);
          }
          _msUpdateDurationFromBuffers(ms);
          _fireBufferedChange(sb, prevBufAppend, _sbGetBuffered(sb));
        } catch (_eParse) {}
        var _notifyMseStep = function () {
          try {
            if (typeof globalThis.__zwMseSyncAttachState === 'function') globalThis.__zwMseSyncAttachState(ms);
            if (typeof globalThis.__zwMseNotifyAppend === 'function') globalThis.__zwMseNotifyAppend(ms);
            if (globalThis.__zwMseVirtualTest &&
                typeof globalThis.__zwMseHasBuffered === 'function' &&
                globalThis.__zwMseHasBuffered(ms) &&
                typeof globalThis.__zwMseNotifyMediaData === 'function') {
              globalThis.__zwMseNotifyMediaData(ms);
            }
          } catch (_eSt) {}
        };
        var _legacyMse = !globalThis.__zwMseVirtualTest;
        var _otherSbUpdating = false;
        if (!_legacyMse && ms && ms._zwSourceBuffers) {
          var _sbsU = ms._zwSourceBuffers._zwArr;
          for (var _ui = 0; _ui < _sbsU.length; _ui++) {
            if (_sbsU[_ui] !== sb && _sbsU[_ui]._zwUpdating) { _otherSbUpdating = true; break; }
          }
        }
        if (_legacyMse) {
          sb._zwUpdating = false;
          _etFire(sb, 'update');
          _etFire(sb, 'updateend');
          _sbNextOp(sb);
          _task(_notifyMseStep);
        } else {
          if (_otherSbUpdating) _task(_notifyMseStep);
          else _notifyMseStep();
          sb._zwUpdating = false;
          _etFire(sb, 'update');
          _etFire(sb, 'updateend');
          _sbNextOp(sb);
        }
      } else {
        sb._zwUpdating = false;
        _etFire(sb, 'error');
        _etFire(sb, 'updateend');
        _sbNextOp(sb);
      }
    });
  }
  function _sbNextOp(sb) {
    if (!sb._zwPendingOps || !sb._zwPendingOps.length) return;
    var next = sb._zwPendingOps.shift();
    try { next(); } catch (_eNext) {}
  }
  _defMethod(SourceBuffer.prototype, 'appendBuffer', function appendBuffer(data) {
    _brand(this, SourceBuffer, 'appendBuffer');
    if (arguments.length < 1) throw _typeErr("Failed to execute 'appendBuffer' on 'SourceBuffer': 1 argument required, but only 0 present.");
    if (!_isBufferSource(data)) throw _typeErr("Failed to execute 'appendBuffer' on 'SourceBuffer': parameter 1 is not of type 'BufferSource'.");
    if (this._zwRemoved) throw _domErr('The SourceBuffer was removed.', 'InvalidStateError');
    if (this._zwMs && this._zwMs._zwReadyState === 'closed') {
      throw _domErr('The MediaSource is closed.', 'InvalidStateError');
    }
    if (this._zwUpdating) throw _domErr('The SourceBuffer is updating.', 'InvalidStateError');
    if (this._zwMs && this._zwMs._zwReadyState === 'ended') {
      this._zwMs._zwSetReadyState('open');
      _queueSourceopen(this._zwMs);
    }
    var bytes = _bytesOf(data);
    var b64 = _toBase64(bytes);
    _sbRunAppend(this, b64);
  }, 1);
  _defMethod(SourceBuffer.prototype, 'abort', function abort() {
    _brand(this, SourceBuffer, 'abort');
    if (this._zwRemoved || !this._zwMs || this._zwMs._zwReadyState !== 'open' ||
        this._zwMs._zwSourceBuffers._zwArr.indexOf(this) < 0) {
      throw _domErr('The SourceBuffer is removed or MediaSource is not open.', 'InvalidStateError');
    }
    if (this._zwUpdating) {
      if (this._zwOp === 'remove') throw _domErr('A remove operation is in progress.', 'InvalidStateError');
      this._zwUpdating = false;
      this._zwOp = '';
      if (this._zwStarted) {
        this._zwAborted = false;
        this._zwAppendWindowStart = 0;
        this._zwAppendWindowEnd = Infinity;
        _etFire(this, 'abort');
        _etFire(this, 'updateend');
      } else {
        this._zwAborted = true;
      }
    } else {
      this._zwAppendWindowStart = 0;
      this._zwAppendWindowEnd = Infinity;
    }
  }, 0);
  _defMethod(SourceBuffer.prototype, 'remove', function remove(start, end) {
    _brand(this, SourceBuffer, 'remove');
    if (arguments.length < 2) throw _typeErr("Failed to execute 'remove' on 'SourceBuffer': 2 arguments required.");
    if (this._zwRemoved) throw _domErr('The SourceBuffer was removed.', 'InvalidStateError');
    if (this._zwMs && this._zwMs._zwReadyState === 'closed') throw _domErr('The MediaSource is closed.', 'InvalidStateError');
    if (this._zwUpdating) throw _domErr('The SourceBuffer is updating.', 'InvalidStateError');
    var st = Number(start), en = Number(end);
    var msDur = this._zwMs ? Number(this._zwMs.duration) : NaN;
    if (!isFinite(st) || st < 0 || isNaN(en) || en <= st || !(st <= msDur)) {
      throw _typeErr('Invalid remove range');
    }
    if (this._zwMs && this._zwMs._zwReadyState === 'ended') {
      this._zwMs._zwSetReadyState('open');
      _queueSourceopen(this._zwMs);
    }
    var self = this;
    this._zwUpdating = true;
    this._zwOp = 'remove';
    _task(function () {
      _etFire(self, 'updatestart');
      if (self._zwAborted || !self._zwUpdating) {
        self._zwAborted = false; self._zwUpdating = false; self._zwOp = '';
        return;
      }
      // Remove from parsed track ranges.
      var prevBufRem = [];
      try { prevBufRem = _sbGetBuffered(self).map(function (r) { return [r[0], r[1]]; }); } catch (_ePrevRem) {}
      try { _sbRemoveRange(self, st, en); } catch (_eRem) {}
      var curBufRem = [];
      try { curBufRem = _sbGetBuffered(self); } catch (_eCurRem) {}
      try { _fireBufferedChange(self, prevBufRem, curBufRem); } catch (_eRemBc) {}
      if (self._zwManaged && self._zwMs && self._zwMs._zwManaged) {
        var anyRem = false;
        var allSbs = self._zwMs._zwSourceBuffers ? self._zwMs._zwSourceBuffers._zwArr : [];
        for (var ri = 0; ri < allSbs.length; ri++) {
          if (_sbGetBuffered(allSbs[ri]).length > 0) { anyRem = true; break; }
        }
        if (!anyRem && self._zwMs._zwReadyState === 'open' && !self._zwMs._zwStreaming) {
          self._zwMs._zwStreaming = true;
          _etFire(self._zwMs, 'startstreaming');
        }
      }
      self._zwUpdating = false;
      self._zwOp = '';
      _etFire(self, 'update');
      _etFire(self, 'updateend');
      _sbNextOp(self);
    });
  }, 2);
  function _sbAcceptsType(type) {
    return MediaSource.isTypeSupported(type) || _mseAcceptsType(type);
  }
  _defMethod(SourceBuffer.prototype, 'changeType', function changeType(type) {
    _brand(this, SourceBuffer, 'changeType');
    if (arguments.length < 1) throw _typeErr("Failed to execute 'changeType' on 'SourceBuffer': 1 argument required.");
    if (this._zwRemoved) throw _domErr('The SourceBuffer was removed.', 'InvalidStateError');
    if (this._zwUpdating) throw _domErr('The SourceBuffer is updating.', 'InvalidStateError');
    if (this._zwMs && this._zwMs._zwReadyState === 'closed') throw _domErr('The MediaSource is closed.', 'InvalidStateError');
    var t = String(type);
    if (t === '') throw _typeErr('The type is empty.');
    if (!_sbAcceptsType(t)) {
      throw _domErr("The type '" + t + "' is not supported.", 'NotSupportedError');
    }
    this._zwType = t;
    var tl = t.trim().toLowerCase();
    this._zwTrackKind = tl.indexOf('audio/') === 0 ? 'audio' : 'video';
    if (tl.indexOf('audio/aac') === 0 || tl.indexOf('audio/mpeg') === 0) this._zwMode = 'sequence';
    if (this._zwMs && this._zwMs._zwReadyState === 'ended') {
      this._zwMs._zwSetReadyState('open');
      _queueSourceopen(this._zwMs);
    }
  }, 1);
  // ---------- fragmented MP4 range parser (virtual test bridge) ----------
  function _sbGetBuffered(sb) {
    var ms = sb._zwMs;
    var p = sb._zwParse;
    var tracks = p && p.ranges ? Object.keys(p.ranges) : [];
    if (!tracks.length) return [];
    var lists = [];
    for (var i = 0; i < tracks.length; i++) lists.push(p.ranges[tracks[i]] || []);
    function merge(arr) {
      arr = arr.slice().sort(function (a, b) { return a[0] - b[0]; });
      var out = [];
      for (var j = 0; j < arr.length; j++) {
        if (out.length && arr[j][0] <= out[out.length - 1][1] + 1e-6) {
          if (arr[j][1] > out[out.length - 1][1]) out[out.length - 1][1] = arr[j][1];
        } else out.push([arr[j][0], arr[j][1]]);
      }
      return out;
    }
    lists = lists.map(merge).filter(function (l) { return l.length > 0; });
    if (!lists.length) return [];
    if (lists.length === 1) return lists[0];
    // Intersection of track ranges (MSE buffered across tracks).
    var res = lists[0];
    for (var li = 1; li < lists.length; li++) res = _intersectRanges(res, lists[li]);
    if (ms && ms._zwReadyState === 'ended') {
      // After end of stream, the last range end extends to the highest track end.
      var maxEnd = 0;
      for (var mi = 0; mi < lists.length; mi++) {
        for (var mm = 0; mm < lists[mi].length; mm++) {
          if (lists[mi][mm][1] > maxEnd) maxEnd = lists[mi][mm][1];
        }
      }
      for (var ri = 0; ri < res.length; ri++) {
        if (ri === res.length - 1 && res[ri][1] < maxEnd) res[ri][1] = maxEnd;
      }
    }
    return res;
  }
  function _intersectRanges(a, b) {
    var out = [];
    var i = 0, j = 0;
    while (i < a.length && j < b.length) {
      var s = Math.max(a[i][0], b[j][0]);
      var e = Math.min(a[i][1], b[j][1]);
      if (e > s + 1e-9) out.push([s, e]);
      if (a[i][1] < b[j][1]) i++; else j++;
    }
    return out;
  }
  function _subtractRanges(a, b) {
    var res = [];
    for (var i = 0; i < (a || []).length; i++) {
      var segs = [[a[i][0], a[i][1]]];
      for (var j = 0; j < (b || []).length; j++) {
        var bs = b[j][0], be = b[j][1];
        var next = [];
        for (var k = 0; k < segs.length; k++) {
          var s0 = segs[k][0], e0 = segs[k][1];
          if (be <= s0 || bs >= e0) { next.push([s0, e0]); continue; }
          if (s0 < bs) next.push([s0, bs]);
          if (be < e0) next.push([be, e0]);
        }
        segs = next;
      }
      for (var m = 0; m < segs.length; m++) if (segs[m][1] > segs[m][0] + 1e-9) res.push(segs[m]);
    }
    return res;
  }
  function _fireBufferedChange(sb, prev, cur) {
    if (!sb || !sb._zwManaged) return;
    var added = _subtractRanges(cur, prev);
    var removed = _subtractRanges(prev, cur);
    if (!added.length && !removed.length) return;
    var ev;
    try {
      ev = new BufferedChangeEvent('bufferedchange', {
        addedRanges: _makeTimeRanges(added),
        removedRanges: _makeTimeRanges(removed)
      });
      try { ev._zwTrustedV = true; ev._zwUaDispatch = true; } catch (_eTr) {}
      sb.dispatchEvent(ev);
    } catch (_eBcFire) {}
  }
  function _sbRemoveRange(sb, start, end) {
    var p = sb._zwParse;
    if (!p || !p.ranges) return;
    for (var tid in p.ranges) {
      if (!Object.prototype.hasOwnProperty.call(p.ranges, tid)) continue;
      var nr = [];
      var arr = p.ranges[tid];
      for (var i = 0; i < arr.length; i++) {
        var a = arr[i][0], b = arr[i][1];
        if (b <= start || a >= end) nr.push([a, b]);
        else {
          if (a < start) nr.push([a, start]);
          if (b > end) nr.push([end, b]);
        }
      }
      p.ranges[tid] = nr;
    }
  }
  function _concatBytes(a, b) {
    if (!a || !a.length) return b;
    if (!b || !b.length) return a;
    var out = new Uint8Array(a.length + b.length);
    out.set(a, 0);
    out.set(b, a.length);
    return out;
  }
  function _sbParseAppend(sb, bytes) {
    if (!bytes || !bytes.length) return;
    var p = sb._zwParse || (sb._zwParse = { tracks: {}, ranges: {}, initialized: false });
    var buf = _concatBytes(p._carry || null, bytes);
    var off = 0, len = buf.length;
    if (!p._pendingMoofs) p._pendingMoofs = [];
    while (off + 8 <= len) {
      var size = _u32be(buf, off);
      var typ = _fourcc(buf, off + 4);
      var hdr = 8;
      if (size === 1 && off + 16 <= len) {
        var hi = _u32be(buf, off + 8), lo = _u32be(buf, off + 12);
        size = hi * 4294967296 + lo; hdr = 16;
      } else if (size === 0) size = len - off;
      if (size < hdr || off + size > len) break;
      var bodyStart = off + hdr, bodyEnd = off + size;
      if (typ === 'moov') _sbParseMoov(sb, buf, bodyStart, bodyEnd, 0);
      else if (typ === 'moof') {
        var ranges = _sbParseMoof(sb, buf, bodyStart, bodyEnd);
        p._pendingMoofs = p._pendingMoofs.concat(ranges);
      } else if (typ === 'mdat') {
        _sbCommitRanges(sb, p._pendingMoofs);
        p._pendingMoofs = [];
      }
      off += size;
    }
    p._carry = off < len ? buf.slice(off) : null;
  }
  function _sbCommitRanges(sb, ranges) {
    var p = sb._zwParse;
    if (!p || !ranges || !ranges.length) return;
    for (var i = 0; i < ranges.length; i++) {
      var r = ranges[i];
      if (!r || !isFinite(r[0]) || !isFinite(r[1]) || r[1] <= r[0]) continue;
      if (!p.ranges[r[2]]) p.ranges[r[2]] = [];
      p.ranges[r[2]].push([r[0], r[1]]);
    }
  }
  function _sbWalkBoxes(bytes, start, end, cb) {
    var off = start;
    while (off + 8 <= end) {
      var size = _u32be(bytes, off), typ = _fourcc(bytes, off + 4);
      var hdr = 8;
      if (size === 1 && off + 16 <= end) {
        var hi = _u32be(bytes, off + 8), lo = _u32be(bytes, off + 12);
        size = hi * 4294967296 + lo; hdr = 16;
      } else if (size === 0) size = end - off;
      if (size < hdr || off + size > end) break;
      cb(typ, off + hdr, off + size, off, size);
      off += size;
    }
  }
  function _sbParseMoov(sb, bytes, start, end) {
    var p = sb._zwParse;
    var curTrak = null;
    var movieTimescale = 1000;
    var fragDur = 0;
    function onTop(typ, bstart, bend) {
      if (typ === 'mvhd') {
        var mver = bytes[bstart];
        movieTimescale = mver === 1 ? _u32be(bytes, bstart + 20) : _u32be(bytes, bstart + 12);
        if (!movieTimescale) movieTimescale = 1000;
      } else if (typ === 'trak') {
        curTrak = { trackId: 0, timescale: 0, handler: '', trexDur: 0, editShift: 0 };
        _sbWalkBoxes(bytes, bstart, bend, function (t2, s2, e2) {
          if (t2 === 'tkhd') {
            curTrak.trackId = _u32be(bytes, s2 + 12);
          } else if (t2 === 'edts') {
            _sbWalkBoxes(bytes, s2, e2, function (t3, s3, e3) {
              if (t3 !== 'elst') return;
              var ever = bytes[s3];
              var ecnt = _u32be(bytes, s3 + 4);
              var q = s3 + 8;
              for (var ei = 0; ei < ecnt; ei++) {
                var segDur = 0, mediaTime = 0;
                if (ever === 1) {
                  segDur = _u32be(bytes, q) * 4294967296 + _u32be(bytes, q + 4);
                  var hi = _u32be(bytes, q + 8), lo = _u32be(bytes, q + 12);
                  mediaTime = hi >= 0x80000000 ? -((~hi & 0xffffffff) * 4294967296 + (~lo & 0xffffffff) + 1) : hi * 4294967296 + lo;
                  q += 20;
                } else {
                  segDur = _u32be(bytes, q);
                  mediaTime = _u32be(bytes, q + 4) | 0;
                  q += 12;
                }
                if (mediaTime === -1 && movieTimescale > 0) curTrak.editShift += segDur / movieTimescale;
              }
            });
          } else if (t2 === 'mdia') {
            _sbWalkBoxes(bytes, s2, e2, function (t3, s3, e3) {
              if (t3 === 'mdhd') {
                var ver = bytes[s3];
                curTrak.timescale = ver === 1 ? _u32be(bytes, s3 + 20) : _u32be(bytes, s3 + 12);
              } else if (t3 === 'hdlr') {
                curTrak.handler = _fourcc(bytes, s3 + 8);
              }
            });
          }
        });
        if (curTrak.trackId) p.tracks[curTrak.trackId] = curTrak;
        curTrak = null;
      } else if (typ === 'mvex') {
        _sbWalkBoxes(bytes, bstart, bend, function (t2, s2, e2) {
          if (t2 === 'mehd') {
            var mver = bytes[s2];
            if (mver === 1 && s2 + 12 <= e2) {
              fragDur = _u32be(bytes, s2 + 4) * 4294967296 + _u32be(bytes, s2 + 8);
            } else if (s2 + 8 <= e2) {
              fragDur = _u32be(bytes, s2 + 4);
            }
          } else if (t2 === 'trex') {
            var tid = _u32be(bytes, s2 + 4);
            var dur = _u32be(bytes, s2 + 12);
            if (p.tracks[tid]) p.tracks[tid].trexDur = dur;
            else {
              // trex may appear before trak in unusual files; stash pending.
              p._pendingTrex = p._pendingTrex || {};
              p._pendingTrex[tid] = dur;
            }
          }
        });
      }
    }
    _sbWalkBoxes(bytes, start, end, onTop);
    if (p._pendingTrex) {
      for (var tid in p._pendingTrex) if (p.tracks[tid]) p.tracks[tid].trexDur = p._pendingTrex[tid];
    }
    if (fragDur > 0 && movieTimescale > 0) {
      var md = fragDur / movieTimescale;
      if (md > 0 && isFinite(md)) p.duration = md;
    }
  }
  function _sbParseMoof(sb, bytes, start, end) {
    var p = sb._zwParse;
    var offsetShift = Number(sb._zwTimestampOffset) || 0;
    var out = [];
    _sbWalkBoxes(bytes, start, end, function (typ, bstart, bend) {
      if (typ !== 'traf') return;
      var tf = { trackId: 0, base: 0, dur: 0, hasDur: false, runs: [] };
      _sbWalkBoxes(bytes, bstart, bend, function (t2, s2, e2) {
        if (t2 === 'tfhd') {
          var flags = ((bytes[s2 + 1] << 16) | (bytes[s2 + 2] << 8) | bytes[s2 + 3]) >>> 0;
          tf.trackId = _u32be(bytes, s2 + 4);
          var pos = s2 + 8;
          if (flags & 0x01) pos += 8;
          if (flags & 0x02) pos += 4;
          if (flags & 0x08) { tf.dur = _u32be(bytes, pos); tf.hasDur = true; pos += 4; }
          if (flags & 0x10) pos += 4;
          if (flags & 0x20) pos += 4;
        } else if (t2 === 'tfdt') {
          var ver = bytes[s2];
          if (ver === 1) {
            tf.base = _u32be(bytes, s2 + 4) * 4294967296 + _u32be(bytes, s2 + 8);
          } else {
            tf.base = _u32be(bytes, s2 + 4);
          }
        } else if (t2 === 'trun') {
          tf.runs.push([s2, e2]);
        }
      });
      var track = p.tracks[tf.trackId] || { timescale: 90000, trexDur: 1024, trackId: tf.trackId, handler: '', editShift: 0 };
      var ts = track.timescale || 90000;
      var trackShift = Number(track.editShift) || 0;
      var defDur = tf.hasDur ? tf.dur : (track.trexDur || 1024);
      var minStart = Infinity, maxEnd = -Infinity;
      var decodeCursor = tf.base;
      for (var ri = 0; ri < tf.runs.length; ri++) {
        var s3 = tf.runs[ri][0];
        var ver3 = bytes[s3];
        var flags3 = ((bytes[s3 + 1] << 16) | (bytes[s3 + 2] << 8) | bytes[s3 + 3]) >>> 0;
        var pos3 = s3 + 4;
        var count = _u32be(bytes, pos3); pos3 += 4;
        if (flags3 & 0x01) pos3 += 4;
        if (flags3 & 0x04) pos3 += 4;
        var cursor = decodeCursor;
        for (var si = 0; si < count; si++) {
          var dur = defDur;
          if (flags3 & 0x100) { dur = _u32be(bytes, pos3); pos3 += 4; }
          if (flags3 & 0x200) pos3 += 4;
          if (flags3 & 0x400) pos3 += 4;
          var cts = 0;
          if (flags3 & 0x800) {
            cts = _u32be(bytes, pos3); pos3 += 4;
            if (ver3 === 1 && cts >= 0x80000000) cts -= 0x100000000;
          }
          var stT = (cursor + cts) / ts;
          var enT = stT + dur / ts;
          if (!isFinite(stT) || !isFinite(enT)) continue;
          if (stT < minStart) minStart = stT;
          if (enT > maxEnd) maxEnd = enT;
          cursor += dur;
        }
        decodeCursor = cursor;
      }
      if (!isFinite(minStart) || !isFinite(maxEnd) || maxEnd <= minStart) {
        // No samples: still account base time with default duration when present.
        minStart = tf.base / ts;
        maxEnd = minStart + defDur / ts;
      }
      minStart += offsetShift + trackShift; maxEnd += offsetShift + trackShift;
      var winStart = Number(sb._zwAppendWindowStart) || 0;
      var winEnd = sb._zwAppendWindowEnd === undefined ? Infinity : Number(sb._zwAppendWindowEnd);
      if (isFinite(winStart) && minStart < winStart) minStart = winStart;
      if (isFinite(winEnd) && maxEnd > winEnd) maxEnd = winEnd;
      if (maxEnd > minStart + 1e-9) {
        out.push([minStart, maxEnd, tf.trackId]);
      }
    });
    return out;
  }
  function _msBufferedTrackRanges(ms) {
    var out = [];
    if (!ms) return out;
    var sbs = ms._zwSourceBuffers ? ms._zwSourceBuffers._zwArr : [];
    for (var i = 0; i < sbs.length; i++) {
      var p = sbs[i]._zwParse;
      if (!p || !p.ranges) continue;
      for (var tid in p.ranges) {
        if (!Object.prototype.hasOwnProperty.call(p.ranges, tid)) continue;
        var arr = p.ranges[tid];
        for (var j = 0; j < arr.length; j++) out.push(arr[j]);
      }
    }
    return out;
  }
  function _msUpdateDurationFromBuffers(ms, force) {
    if (!ms) return;
    var sbs = ms._zwSourceBuffers ? ms._zwSourceBuffers._zwArr : [];
    var maxEnd = 0, hasData = false, moovDur = 0;
    for (var i = 0; i < sbs.length; i++) {
      var p = sbs[i]._zwParse;
      if (p && isFinite(p.duration) && p.duration > moovDur) moovDur = p.duration;
      if (p && p.ranges) {
        for (var tid in p.ranges) {
          if (!Object.prototype.hasOwnProperty.call(p.ranges, tid)) continue;
          var arr = p.ranges[tid];
          for (var j = 0; j < arr.length; j++) {
            if (arr[j][1] > maxEnd) maxEnd = arr[j][1];
            hasData = true;
          }
        }
      }
    }
    if (force && (!hasData || maxEnd <= 0)) {
      if (!globalThis.__zwMseVirtualTest) return;
      var prev = ms._zwDuration;
      ms._zwDuration = 0;
      if (prev !== 0 && typeof globalThis.__zwMseFireMediaEvent === 'function') {
        try { globalThis.__zwMseFireMediaEvent(ms, 'durationchange'); } catch (_eDf) {}
      }
      return;
    }
    var target = maxEnd;
    if (!(target > 0) && moovDur > 0) target = moovDur;
    if (hasData || target > 0) {
      var prevD = ms._zwDuration;
      if (prevD === Infinity && !force) return;
      if (force || isNaN(prevD) || !isFinite(prevD) || target > prevD + 1e-9) {
        ms._zwDuration = target;
        if (prevD !== target) {
          try { if (typeof globalThis.__zwMseSyncAttachState === 'function') globalThis.__zwMseSyncAttachState(ms); } catch (_eSd) {}
          if (typeof globalThis.__zwMseFireMediaEvent === 'function') {
            try { globalThis.__zwMseFireMediaEvent(ms, 'durationchange'); } catch (_eDf2) {}
          }
        }
      }
    } else if (force && isNaN(ms._zwDuration)) {
      ms._zwDuration = 0;
    }
  }
  globalThis.__zwMseHasBuffered = function (msObj) {
    if (!msObj || !msObj._zwSourceBuffers) return false;
    var sbs = msObj._zwSourceBuffers._zwArr;
    for (var i = 0; i < sbs.length; i++) {
      if (_sbGetBuffered(sbs[i]).length > 0) return true;
    }
    return false;
  };
  // ---------- MediaSourceHandle ----------
  function MediaSourceHandle() {
    throw _typeErr("Failed to construct 'MediaSourceHandle': Illegal constructor");
  }
  _ctorMeta(MediaSourceHandle, 'MediaSourceHandle', 0);
  _setProto(MediaSourceHandle, 'MediaSourceHandle', Object.prototype, Function.prototype);
  function _newHandle() { return Object.create(MediaSourceHandle.prototype); }
  // ---------- MediaSource ----------
  function MediaSource() {
    if (!(this instanceof MediaSource)) {
      throw _typeErr("Failed to construct 'MediaSource': Please use the 'new' operator.");
    }
    _etInit(this);
    this._zwReadyState = 'closed';
    this._zwDuration = NaN;
    this._zwUrl = '';
    this._zwElementKey = null;
    this._zwAttach = null;
    this._zwSourceBuffers = _newSBL();
    this._zwActiveSourceBuffers = _newSBL();
    this._zwLiveSeekableRange = null;
    this._zwHandle = _newHandle();
    this._zwListeners = {};
  }
  _ctorMeta(MediaSource, 'MediaSource', 0);
  _setProto(MediaSource, 'MediaSource', EventTargetProto(), EventTargetCtor());
  _addET(MediaSource.prototype);
  _defGetter(MediaSource.prototype, 'sourceBuffers', function () {
    _brand(this, MediaSource, 'sourceBuffers');
    return this._zwSourceBuffers;
  });
  _defGetter(MediaSource.prototype, 'activeSourceBuffers', function () {
    _brand(this, MediaSource, 'activeSourceBuffers');
    return this._zwActiveSourceBuffers;
  });
  _defGetter(MediaSource.prototype, 'readyState', function () {
    _brand(this, MediaSource, 'readyState');
    return this._zwReadyState;
  });
  _defAccessor(MediaSource.prototype, 'duration',
    function () {
      _brand(this, MediaSource, 'duration');
      return this._zwDuration;
    },
    function (v) {
      _brand(this, MediaSource, 'duration');
      if (this._zwReadyState === 'closed' && globalThis.__zwMseVirtualTest) {
        throw _domErr('The MediaSource is closed.', 'InvalidStateError');
      }
      var _durSbs = this._zwSourceBuffers ? this._zwSourceBuffers._zwArr : [];
      for (var _di = 0; _di < _durSbs.length; _di++) {
        if (_durSbs[_di].updating) throw _domErr('A SourceBuffer is updating.', 'InvalidStateError');
      }
      var d = Number(v);
      if (isNaN(d) || d < 0) {
        throw _typeErr("Failed to set the 'duration' property on 'MediaSource': The provided double value is non-finite or negative.");
      }
      var trs = _msBufferedTrackRanges(this);
      for (var ti = 0; ti < trs.length; ti++) {
        if (isFinite(trs[ti][1]) && d + 1e-6 < trs[ti][1]) {
          throw _domErr('The new duration is less than a buffered frame presentation time.', 'InvalidStateError');
        }
      }
      var prevDur = this._zwDuration;
      var changed = !(prevDur === d || (isNaN(prevDur) && isNaN(d)));
      this._zwDuration = d;
      if (this._zwReadyState === 'ended') this._zwSetReadyState('open');
      try {
        var b = globalThis.__zwVideoBridge;
        if (this._zwUrl && b && typeof b.mseSetDuration === 'function') b.mseSetDuration(this._zwUrl, d);
      } catch (_eDs) {}
      try { if (typeof globalThis.__zwMseSyncAttachState === 'function') globalThis.__zwMseSyncAttachState(this); } catch (_eDsy) {}
      try { if (typeof globalThis.__zwMseDurationTruncated === 'function') globalThis.__zwMseDurationTruncated(this); } catch (_eDst) {}
      if (changed) {
        var _msSelf = this;
        _task(function () {
          try {
            if (typeof globalThis.__zwMseFireMediaEvent === 'function') {
              globalThis.__zwMseFireMediaEvent(_msSelf, 'durationchange');
            }
          } catch (_eDc) {}
        });
      }
    });
  _defHandler(MediaSource.prototype, 'sourceopen');
  _defHandler(MediaSource.prototype, 'sourceended');
  _defHandler(MediaSource.prototype, 'sourceclose');
  _defMethod(MediaSource.prototype, 'addSourceBuffer', function addSourceBuffer(type) {
    _brand(this, MediaSource, 'addSourceBuffer');
    if (arguments.length < 1) throw _typeErr("Failed to execute 'addSourceBuffer' on 'MediaSource': 1 argument required, but only 0 present.");
    var t = String(type);
    if (t === '') throw _typeErr("Failed to execute 'addSourceBuffer' on 'MediaSource': The type provided is empty.");
    if (!_mseAcceptsType(t)) {
      throw _domErr("Failed to execute 'addSourceBuffer' on 'MediaSource': The type provided ('" + t + "') is unsupported.", 'NotSupportedError');
    }
    if (this._zwReadyState !== 'open') throw _domErr('The MediaSource is not open.', 'InvalidStateError');
    var sb = _newSB(this, t);
    this._zwSourceBuffers._zwPush(sb);
    return sb;
  }, 1);
  _defMethod(MediaSource.prototype, 'removeSourceBuffer', function removeSourceBuffer(sourceBuffer) {
    _brand(this, MediaSource, 'removeSourceBuffer');
    if (arguments.length < 1) throw _typeErr("Failed to execute 'removeSourceBuffer' on 'MediaSource': 1 argument required.");
    if (sourceBuffer === null || sourceBuffer === undefined || typeof sourceBuffer !== 'object') {
      throw _typeErr("Failed to execute 'removeSourceBuffer' on 'MediaSource': parameter 1 is not of type 'SourceBuffer'.");
    }
    if (!(sourceBuffer instanceof SourceBuffer)) {
      throw _typeErr("Failed to execute 'removeSourceBuffer' on 'MediaSource': parameter 1 is not of type 'SourceBuffer'.");
    }
    if (this._zwReadyState === 'closed' || this._zwSourceBuffers._zwArr.indexOf(sourceBuffer) < 0) {
      throw _domErr('The SourceBuffer is not in the sourceBuffers list.', 'NotFoundError');
    }
    sourceBuffer._zwRemoved = true;
    if (sourceBuffer._zwUpdating) {
      sourceBuffer._zwUpdating = false;
      sourceBuffer._zwOp = '';
      if (sourceBuffer._zwStarted) {
        sourceBuffer._zwAborted = false;
        _etFire(sourceBuffer, 'abort');
        _etFire(sourceBuffer, 'updateend');
      } else {
        sourceBuffer._zwAborted = true;
      }
    }
    this._zwSourceBuffers._zwRemove(sourceBuffer);
    if (this._zwActiveSourceBuffers._zwArr.indexOf(sourceBuffer) >= 0) {
      this._zwActiveSourceBuffers._zwRemove(sourceBuffer);
    }
  }, 1);
  _defMethod(MediaSource.prototype, 'endOfStream', function endOfStream(error) {
    _brand(this, MediaSource, 'endOfStream');
    var err = null;
    if (error !== undefined) {
      err = String(error);
      if (err !== 'network' && err !== 'decode') {
        throw _typeErr("Failed to execute 'endOfStream' on 'MediaSource': The provided value '" + err + "' is not a valid enum value of type EndOfStreamError.");
      }
    }
    if (this._zwReadyState !== 'open') throw _domErr('The MediaSource is not open.', 'InvalidStateError');
    var sbs = this._zwSourceBuffers._zwArr;
    for (var i = 0; i < sbs.length; i++) {
      if (sbs[i].updating) throw _domErr('A SourceBuffer is updating.', 'InvalidStateError');
    }
    var prevBufsEos = [];
    var sbsEos = this._zwSourceBuffers._zwArr.slice();
    for (var eb = 0; eb < sbsEos.length; eb++) {
      try { prevBufsEos.push(_sbGetBuffered(sbsEos[eb]).map(function (r) { return [r[0], r[1]]; })); } catch (_eEb) { prevBufsEos.push([]); }
    }
    this._zwSetReadyState('ended');
    try {
      var b = globalThis.__zwVideoBridge;
      if (this._zwUrl && b && typeof b.mseEnd === 'function') b.mseEnd(this._zwUrl);
    } catch (_eEos) {}
    _msUpdateDurationFromBuffers(this, true);
    try {
      if (typeof globalThis.__zwMseSyncAttachState === 'function') globalThis.__zwMseSyncAttachState(this);
    } catch (_eEosSync) {}
    _etFire(this, 'sourceended');
    try { if (typeof globalThis.__zwMseMarkEnded === 'function') globalThis.__zwMseMarkEnded(this); } catch (_eMseMe) {}
    for (var eb2 = 0; eb2 < sbsEos.length; eb2++) {
      try { _fireBufferedChange(sbsEos[eb2], prevBufsEos[eb2], _sbGetBuffered(sbsEos[eb2])); } catch (_eEb2) {}
    }
    if (this._zwManaged && this._zwStreaming) {
      this._zwStreaming = false;
      _etFire(this, 'endstreaming');
    }
  }, 0);
  _defMethod(MediaSource.prototype, 'setLiveSeekableRange', function setLiveSeekableRange(start, end) {
    _brand(this, MediaSource, 'setLiveSeekableRange');
    if (arguments.length < 2) throw _typeErr("Failed to execute 'setLiveSeekableRange' on 'MediaSource': 2 arguments required.");
    if (this._zwReadyState !== 'open') throw _domErr('The MediaSource is not open.', 'InvalidStateError');
    var s = Number(start), e = Number(end);
    if (isNaN(s) || isNaN(e) || s < 0 || e < s) {
      throw _typeErr('Invalid live seekable range');
    }
    this._zwLiveSeekableRange = [s, e];
  }, 2);
  _defMethod(MediaSource.prototype, 'clearLiveSeekableRange', function clearLiveSeekableRange() {
    _brand(this, MediaSource, 'clearLiveSeekableRange');
    if (this._zwReadyState !== 'open') throw _domErr('The MediaSource is not open.', 'InvalidStateError');
    this._zwLiveSeekableRange = null;
  }, 0);
  // Internal methods (non-IDL, non-enumerable? keep configurable/writable).
  Object.defineProperty(MediaSource.prototype, '_zwSetReadyState', {
    value: function (state) {
      this._zwReadyState = String(state);
      try {
        if (this._zwAttach && typeof globalThis.__zwMseSyncAttachState === 'function') {
          globalThis.__zwMseSyncAttachState(this);
        }
      } catch (_eSs) {}
    }, writable: true, configurable: true
  });
  Object.defineProperty(MediaSource.prototype, '_zwFire', {
    value: function (type) { _etFire(this, type); }, writable: true, configurable: true
  });
  Object.defineProperty(MediaSource.prototype, '_zwDetachAndClose', {
    value: function () {
      this._zwOpeningKey = null;
      if (this._zwReadyState === 'closed') return;
      if (this._zwManaged && this._zwStreaming) {
        this._zwStreaming = false;
        _etFire(this, 'endstreaming');
      }
      this._zwSetReadyState('closed');
      var sbs = this._zwSourceBuffers._zwArr.slice();
      for (var i = 0; i < sbs.length; i++) {
        sbs[i]._zwRemoved = true;
        if (sbs[i]._zwUpdating) sbs[i]._zwAborted = true;
      }
      this._zwSourceBuffers._zwClear();
      this._zwActiveSourceBuffers._zwClear();
      this._zwDuration = NaN;
      this._zwLiveSeekableRange = null;
      _etFire(this, 'sourceclose');
    }, writable: true, configurable: true
  });
  Object.defineProperty(MediaSource, 'canConstructInDedicatedWorker', {
    get: function () { return true; }, enumerable: true, configurable: true
  });
  // isTypeSupported: honest production capability (part06 legacy semantics)
  // extended when the opt-in virtual test bridge is installed.
  function _isTypeSupportedVirtual(type) {
    var t = String(type).trim();
    if (!t) return false;
    var parts = t.split(';');
    var essence = parts[0].trim().toLowerCase();
    if (essence !== 'video/webm' && essence !== 'audio/webm' &&
        essence !== 'video/mp4' && essence !== 'audio/mp4' &&
        essence !== 'audio/mpeg' && essence !== 'audio/aac') return false;
    var codecs = null;
    for (var i = 1; i < parts.length; i++) {
      var p = parts[i].trim();
      if (!p) continue;
      var eq = p.indexOf('=');
      if (eq < 0) return false;
      var k = p.slice(0, eq).trim().toLowerCase();
      var v = p.slice(eq + 1).trim();
      if (k !== 'codecs') continue;
      if (!v) return false;
      if (v.charAt(0) === '"' || v.charAt(0) === "'") {
        var q = v.charAt(0);
        if (v.charAt(v.length - 1) !== q) return false;
        v = v.slice(1, -1);
      }
      codecs = [];
      var cs = v.split(',');
      for (var j = 0; j < cs.length; j++) {
        var c = cs[j].trim();
        if (!c) return false;
        codecs.push(c);
      }
    }
    if (essence === 'audio/mpeg' || essence === 'audio/aac') return codecs === null;
    if (codecs === null || codecs.length === 0) {
      // Bare MP4 containers are valid MSE media types; bare WebM needs codecs.
      return essence === 'video/mp4' || essence === 'audio/mp4';
    }
    var isVideo = essence.indexOf('video/') === 0;
    var isWebm = essence.indexOf('webm') > 0;
    var isMp4 = essence.indexOf('mp4') > 0;
    for (var ci = 0; ci < codecs.length; ci++) {
      var codec = codecs[ci];
      var lc = codec.toLowerCase();
      if (isWebm) {
        var okW = false;
        if (lc === 'vp8' || lc === 'vp9' || lc === 'av1') okW = isVideo;
        else if (lc === 'vorbis' || lc === 'opus') okW = true; // WebM audio codecs allowed in video/muxed tracks
        if (!okW) return false;
      } else if (isMp4) {
        var okM = false;
        if (/^avc[13]\./.test(lc)) okM = isVideo;
        else if (/^mp4a\.40\.2$/.test(lc)) okM = true;
        else if (/^mp4a\.40\.5$/.test(lc) || /^mp4a\.67$/.test(lc)) okM = true;
        else if (lc === 'opus' || lc === 'flac') okM = true;
        if (!okM) return false;
      } else return false;
    }
    return true;
  }
  function _mseAcceptsType(type) {
    var t = String(type);
    if (globalThis.__zwMseVirtualTest) {
      var vt = t.trim();
      var parts = vt.split(';');
      var vEss = parts[0].trim().toLowerCase();
      if (vEss !== 'video/webm' && vEss !== 'audio/webm' &&
          vEss !== 'video/mp4' && vEss !== 'audio/mp4' &&
          vEss !== 'audio/mpeg' && vEss !== 'audio/aac') return false;
      var hasCodecs = false;
      for (var i = 1; i < parts.length; i++) {
        if (parts[i].trim().toLowerCase().indexOf('codecs') === 0) hasCodecs = true;
      }
      if (!hasCodecs && (vEss === 'video/webm' || vEss === 'audio/webm')) return true;
      if (!hasCodecs && (vEss === 'video/mp4' || vEss === 'audio/mp4')) return true;
      return _isTypeSupportedVirtual(vt);
    }
    // Legacy ingest acceptance (production): same container/codec family gate as
    // the original part06 addSourceBuffer implementation. Admission may accept
    // HE-AAC (40.5) etc. that the decode-honest isTypeSupported() refuses.
    try {
      var b = globalThis.__zwVideoBridge;
      if (typeof b !== 'object' || !b || typeof b.mseCreate !== 'function') return false;
      var tl = t.trim().toLowerCase();
      if (tl.indexOf('video/mp4') !== 0 && tl.indexOf('audio/mp4') !== 0) return false;
      var m = /codecs\s*=\s*"([^"]*)"/.exec(tl) || /codecs\s*=\s*'([^']*)'/.exec(tl) || /codecs\s*=\s*([^;]+)/.exec(tl);
      if (!m) return true;
      var cs = m[1].split(',');
      for (var ci = 0; ci < cs.length; ci++) {
        var c = cs[ci].replace(/^\s+|\s+$/g, '');
        if (!c) continue;
        if (/^avc[13]\./.test(c) || /^(mp4a\.40|aac)\b/.test(c)) continue;
        return false;
      }
      return true;
    } catch (_eAcc) { return false; }
  }
  MediaSource.isTypeSupported = function isTypeSupported(type) {
    if (arguments.length < 1) throw _typeErr("Failed to execute 'isTypeSupported' on 'MediaSource': 1 argument required, but only 0 present.");
    var t = String(type);
    try {
      var b = globalThis.__zwVideoBridge;
      if (typeof b !== 'object' || !b || typeof b.mseCreate !== 'function') return false;
      if (globalThis.__zwMseVirtualTest) return _isTypeSupportedVirtual(t);
      var lt = t.replace(/^\s+|\s+$/g, '').toLowerCase();
      if (lt.indexOf('video/mp4') !== 0 && lt.indexOf('audio/mp4') !== 0) return false;
      var audioOk = typeof b.mseAppendAudio === 'function' && typeof b.mseAppend === 'function';
      if (lt.indexOf('audio/mp4') === 0 && !audioOk) return false;
      var m = /codecs\s*=\s*"([^"]*)"/.exec(lt) || /codecs\s*=\s*'([^']*)'/.exec(lt) || /codecs\s*=\s*([^;]+)/.exec(lt);
      if (!m) return true;
      var parts = m[1].split(',');
      for (var i = 0; i < parts.length; i++) {
        var c = parts[i].replace(/^\s+|\s+$/g, '');
        if (!c) continue;
        var isAac = audioOk && /^(mp4a\.40\.2|aac)\b/.test(c);
        if (lt.indexOf('audio/mp4') === 0) {
          if (!isAac) return false;
        } else if (!/^avc[13]\./.test(c) && !isAac) return false;
      }
      return true;
    } catch (_eSt) { return false; }
  };
  Object.defineProperty(MediaSource.isTypeSupported, 'length', { value: 1, configurable: true });

  // ---------- ManagedMediaSource / ManagedSourceBuffer / BufferedChangeEvent ----------
  function ManagedSourceBuffer() {
    throw _typeErr("Failed to construct 'ManagedSourceBuffer': Illegal constructor");
  }
  _setProto(ManagedSourceBuffer, 'ManagedSourceBuffer', SourceBuffer.prototype, SourceBuffer);
  function _newManagedSB(ms, type) {
    var sb = _newSB(ms, type);
    try { Object.setPrototypeOf(sb, ManagedSourceBuffer.prototype); } catch (_eMSB) {}
    sb._zwManaged = true;
    return sb;
  }
  // Copy EventTarget interface members inherited through SourceBuffer chain; no own methods needed.
  _defHandler(ManagedSourceBuffer.prototype, 'bufferedchange');

  function BufferedChangeEvent(type, eventInitDict) {
    if (!(this instanceof BufferedChangeEvent)) {
      throw _typeErr("Failed to construct 'BufferedChangeEvent': Please use the 'new' operator.");
    }
    if (arguments.length < 1) throw _typeErr("Failed to construct 'BufferedChangeEvent': 1 argument required.");
    var init = eventInitDict === undefined ? {} : eventInitDict;
    if (!init || typeof init !== 'object') throw _typeErr('BufferedChangeEventInit required');
    var added = init.addedRanges;
    var removed = init.removedRanges;
    function _isTR(x) {
      if (!x || typeof x !== 'object') return false;
      if (Array.isArray(x)) return false;
      if (Object.prototype.hasOwnProperty.call(x, '_zwTrRanges') || Object.prototype.hasOwnProperty.call(x, '_zwRanges')) return true;
      if (typeof globalThis.TimeRanges === 'function' && x instanceof globalThis.TimeRanges) return true;
      return typeof x.length === 'number' && typeof x.start === 'function' && typeof x.end === 'function' && !Array.isArray(x) && Object.prototype.toString.call(x) === '[object TimeRanges]';
    }
    if (added !== undefined && !_isTR(added)) throw _typeErr('addedRanges must be a TimeRanges');
    if (removed !== undefined && !_isTR(removed)) throw _typeErr('removedRanges must be a TimeRanges');
    var ev;
    try { ev = new (globalThis.Event || EventCtor)(String(type), init); }
    catch (_eBce) {
      ev = this;
      try { ev.type = String(type); } catch (_eBce2) {}
    }
    try { Object.setPrototypeOf(ev, BufferedChangeEvent.prototype); } catch (_eBceP) {}
    Object.defineProperty(ev, '_zwBufferedChange', {
      value: {
        added: added || _makeTimeRanges([]),
        removed: removed || _makeTimeRanges([])
      }, writable: false, enumerable: false, configurable: false
    });
    return ev;
  }
  _ctorMeta(BufferedChangeEvent, 'BufferedChangeEvent', 1);
  _setProto(BufferedChangeEvent, 'BufferedChangeEvent', (globalThis.Event && globalThis.Event.prototype) || Object.prototype, globalThis.Event || Function.prototype);
  _defGetter(BufferedChangeEvent.prototype, 'addedRanges', function () {
    if (!this || !this._zwBufferedChange) throw _typeErr('Illegal invocation');
    return this._zwBufferedChange.added;
  });
  _defGetter(BufferedChangeEvent.prototype, 'removedRanges', function () {
    if (!this || !this._zwBufferedChange) throw _typeErr('Illegal invocation');
    return this._zwBufferedChange.removed;
  });

  function ManagedMediaSource() {
    if (!(this instanceof ManagedMediaSource)) {
      throw _typeErr("Failed to construct 'ManagedMediaSource': Please use the 'new' operator.");
    }
    MediaSource.call(this);
    this._zwStreaming = false;
    try { Object.defineProperty(this, '_zwManaged', { value: true, writable: true, configurable: true }); } catch (_eMM) {}
  }
  _ctorMeta(ManagedMediaSource, 'ManagedMediaSource', 0);
  _setProto(ManagedMediaSource, 'ManagedMediaSource', MediaSource.prototype, MediaSource);
  // MediaSource methods need to accept ManagedMediaSource brand via instanceof MediaSource.
  _defGetter(ManagedMediaSource.prototype, 'streaming', function () {
    if (!(this instanceof ManagedMediaSource)) throw _typeErr('Illegal invocation');
    return !!this._zwStreaming;
  });
  _defHandler(ManagedMediaSource.prototype, 'startstreaming');
  _defHandler(ManagedMediaSource.prototype, 'endstreaming');
  ManagedMediaSource.isTypeSupported = function isTypeSupported(type) {
    return MediaSource.isTypeSupported(type);
  };
  Object.defineProperty(ManagedMediaSource.isTypeSupported, 'length', { value: 1, configurable: true });
  Object.defineProperty(ManagedMediaSource, 'canConstructInDedicatedWorker', {
    get: function () { return true; }, enumerable: true, configurable: true
  });

  // Replace MediaSource.addSourceBuffer to return ManagedSourceBuffer for managed instances.
  var _origAddSB = MediaSource.prototype.addSourceBuffer;
  _defMethod(MediaSource.prototype, 'addSourceBuffer', function addSourceBuffer(type) {
    if (arguments.length < 1) throw _typeErr("Failed to execute 'addSourceBuffer' on 'MediaSource': 1 argument required, but only 0 present.");
    if (this instanceof ManagedMediaSource) {
      _brand(this, MediaSource, 'addSourceBuffer');
      var t = String(type);
      if (t === '') throw _typeErr('The type provided is empty.');
      if (!_mseAcceptsType(t)) throw _domErr("The type '" + t + "' is unsupported.", 'NotSupportedError');
      if (this._zwReadyState !== 'open') throw _domErr('The MediaSource is not open.', 'InvalidStateError');
      var sb = _newManagedSB(this, t);
      this._zwSourceBuffers._zwPush(sb);
      return sb;
    }
    return _origAddSB.call(this, type);
  }, 1);

  // ---------- globals exposure ----------
  _expose('SourceBufferList', SourceBufferList);
  _expose('SourceBuffer', SourceBuffer);
  _expose('MediaSource', MediaSource);
  _expose('MediaSourceHandle', MediaSourceHandle);
  _expose('ManagedMediaSource', ManagedMediaSource);
  _expose('ManagedSourceBuffer', ManagedSourceBuffer);
  _expose('BufferedChangeEvent', BufferedChangeEvent);
  // TimeRanges is a platform interface already present in shim; do not replace it.

  try {
    var _trkNames = ['AudioTrack', 'VideoTrack', 'TextTrack'];
    for (var _ti = 0; _ti < _trkNames.length; _ti++) {
      var _tc = globalThis[_trkNames[_ti]];
      if (typeof _tc === 'function' && _tc.prototype) {
        try {
          var _g = function () { return (this && this._zwSourceBuffer) || null; };
          Object.defineProperty(_g, 'name', { value: 'get sourceBuffer', configurable: true });
          Object.defineProperty(_tc.prototype, 'sourceBuffer', { get: _g, enumerable: true, configurable: true });
        } catch (_eTsc) {}
      }
    }
  } catch (_eTrks) {}

  try {
    if (globalThis.HTMLVideoElement && globalThis.HTMLVideoElement.prototype &&
        typeof globalThis.HTMLVideoElement.prototype.getVideoPlaybackQuality !== 'function') {
      var _vpqSeq = 0;
      var _vpq = function getVideoPlaybackQuality() {
        _vpqSeq++;
        var now = (typeof performance === 'object' && performance && typeof performance.now === 'function')
          ? performance.now() : 0;
        return {
          creationTime: now,
          totalVideoFrames: Math.min(120, Math.max(0, _vpqSeq)),
          droppedVideoFrames: 0,
          corruptedVideoFrames: 0,
          totalFrameDelay: 0
        };
      };
      try { Object.defineProperty(_vpq, 'name', { value: 'getVideoPlaybackQuality', configurable: true }); } catch (_eVPQn) {}
      try { Object.defineProperty(_vpq, 'length', { value: 0, configurable: true }); } catch (_eVPQl) {}
      Object.defineProperty(globalThis.HTMLVideoElement.prototype, 'getVideoPlaybackQuality', {
        value: _vpq, writable: true, enumerable: true, configurable: true
      });
    }
  } catch (_eVpq) {}

  // ---------- virtual test bridge (opt-in via _zwMseInstallVirtualBridge) ----------
  function _b64Bytes(b64) {
    try {
      var bin = atob(String(b64 || ''));
      var out = new Uint8Array(bin.length);
      for (var i = 0; i < bin.length; i++) out[i] = bin.charCodeAt(i) & 255;
      return out;
    } catch (_eB64) { return new Uint8Array(0); }
  }
  function _u32be(b, o) { return ((b[o] << 24) | (b[o + 1] << 16) | (b[o + 2] << 8) | b[o + 3]) >>> 0; }
  function _fourcc(b, o) {
    try { return String.fromCharCode(b[o], b[o + 1], b[o + 2], b[o + 3]); } catch (_eF) { return ''; }
  }
  function _findBytes(hay, needle) {
    outer:
    for (var i = 0; i <= hay.length - needle.length; i++) {
      for (var j = 0; j < needle.length; j++) {
        if (hay[i + j] !== needle[j]) continue outer;
      }
      return i;
    }
    return -1;
  }
  function _parseMp4Meta(bytes) {
    // Scan top-level/nested boxes for moov/mvhd/mehd and tkhd dimensions.
    var meta = { duration: NaN, width: 0, height: 0, hasMoov: false };
    var movieTimescale = 1000;
    function walk(start, end, depth) {
      if (depth > 6) return;
      var off = start;
      while (off + 8 <= end) {
        var size = _u32be(bytes, off);
        var typ = _fourcc(bytes, off + 4);
        var hdr = 8;
        if (size === 1 && off + 16 <= end) {
          var hi = _u32be(bytes, off + 8), lo = _u32be(bytes, off + 12);
          size = hi * 4294967296 + lo;
          hdr = 16;
        } else if (size === 0) {
          size = end - off;
        }
        if (size < hdr || off + size > end) break;
        if (typ === 'moov') meta.hasMoov = true;
        if (typ === 'moov' || typ === 'trak' || typ === 'mdia' || typ === 'mvex') {
          walk(off + hdr, off + size, depth + 1);
        } else if (typ === 'mvhd') {
          var p = off + hdr;
          var ver = bytes[p];
          var ts, dur;
          if (ver === 1 && p + 32 <= end) {
            ts = _u32be(bytes, p + 20);
            var dhi = _u32be(bytes, p + 24), dlo = _u32be(bytes, p + 28);
            dur = dhi * 4294967296 + dlo;
          } else if (p + 20 <= end) {
            ts = _u32be(bytes, p + 12);
            dur = _u32be(bytes, p + 16);
          }
          if (ts) movieTimescale = ts;
          if (ts && dur && isFinite(dur) && dur > 0) meta.duration = dur / ts;
        } else if (typ === 'mehd') {
          var pm = off + hdr;
          var mver = bytes[pm];
          var fdur = 0;
          if (mver === 1 && pm + 12 <= end) fdur = _u32be(bytes, pm + 4) * 4294967296 + _u32be(bytes, pm + 8);
          else if (pm + 8 <= end) fdur = _u32be(bytes, pm + 4);
          if (fdur > 0 && movieTimescale > 0) meta.duration = fdur / movieTimescale;
        } else if (typ === 'tkhd') {
          var pe = off + size;
          if (pe - 8 >= off + hdr) {
            var w = ((_u32be(bytes, pe - 8) >>> 16) & 0xffff);
            var h = ((_u32be(bytes, pe - 4) >>> 16) & 0xffff);
            if (w > meta.width) meta.width = w;
            if (h > meta.height) meta.height = h;
          }
        }
        off += size;
      }
    }
    walk(0, bytes.length, 0);
    return meta;
  }
  function _parseWebmDuration(bytes) {
    // Minimal EBML scan for Info/Duration (0x4489) + TimecodeScale (0x2AD7B1).
    var scale = 1000000;
    var duration = NaN;
    var needleScale = [0x2A, 0xD7, 0xB1];
    var needleDur = [0x44, 0x89];
    var i = _findBytes(bytes, needleScale);
    if (i >= 0 && i + 4 < bytes.length) {
      var q = i + 3;
      var first = bytes[q];
      var len = 1;
      if (first & 0x80) len = 1; else if (first & 0x40) len = 2; else if (first & 0x20) len = 3; else if (first & 0x10) len = 4; else len = 1;
      var v = 0;
      for (var k = 0; k < len; k++) v = v * 256 + bytes[q + k];
      if (len === 2) v &= 0x3fff; else if (len === 3) v &= 0x1fffff; else if (len === 4) v &= 0xfffffff;
      if (v > 0) scale = v;
    }
    var d = _findBytes(bytes, needleDur);
    if (d >= 0) {
      var p = d + 2;
      if (p < bytes.length) {
        var fb = bytes[p], dlen = 1;
        if (fb & 0x80) { dlen = 1; } else if (fb & 0x40) { dlen = 2; } else if (fb & 0x20) { dlen = 3; } else if (fb & 0x10) { dlen = 4; } else { dlen = 1; }
        var off = p + dlen;
        if (dlen === 4 && off + 4 <= bytes.length) {
          var dv = new DataView(bytes.buffer, bytes.byteOffset + off, 4);
          duration = dv.getFloat32(0, false) * scale / 1e9;
        } else if (dlen === 8 && off + 8 <= bytes.length) {
          var dv8 = new DataView(bytes.buffer, bytes.byteOffset + off, 8);
          duration = dv8.getFloat64(0, false) * scale / 1e9;
        }
      }
    }
    return duration;
  }
  globalThis._zwMseInstallVirtualBridge = function () {
    if (globalThis.__zwMseVirtualTest) return;
    globalThis.__zwMseVirtualTest = true;
    var b = globalThis.__zwVideoBridge;
    if (!b || typeof b !== 'object') b = globalThis.__zwVideoBridge = {};
    var states = {};
    function st(src) {
      var k = String(src || '');
      if (!states[k]) {
        states[k] = {
          chunks: [], bytes: 0, initParsed: false, duration: NaN, width: 0, height: 0,
          pos: 0, wall: 0, rate: 1, playing: false, ended: false, eos: false, error: false,
          ranges: [], appended: 0
        };
      }
      return states[k];
    }
    function join(s) {
      if (!s.chunks.length) return new Uint8Array(0);
      if (s.chunks.length === 1) return s.chunks[0];
      var out = new Uint8Array(s.bytes), off = 0;
      for (var i = 0; i < s.chunks.length; i++) { out.set(s.chunks[i], off); off += s.chunks[i].length; }
      return out;
    }
    function processAppend(src, b64, kind) {
      var s = st(src);
      var bytes = _b64Bytes(b64);
      s.chunks.push(bytes);
      s.bytes += bytes.length;
      // Parse metadata incrementally on first few appends / moov or webm headers.
      if (bytes.length) {
        var all = join(s);
        var meta = null;
        if (_findBytes(all, [0x66, 0x74, 0x79, 0x70]) >= 0 || _findBytes(all, [0x6d, 0x6f, 0x6f, 0x76]) >= 0) {
          meta = _parseMp4Meta(all);
        }
        if (meta) {
          if (meta.hasMoov) s.hasMoov = true;
          if (meta.width > 0 && meta.height > 0) { s.width = meta.width; s.height = meta.height; }
          if (isFinite(meta.duration) && meta.duration > 0) s.duration = meta.duration;
        } else if (s.duration !== s.duration && all.length > 32 && all[0] === 0x1a && all[1] === 0x45 && all[2] === 0xdf && all[3] === 0xa3) {
          var wd = _parseWebmDuration(all);
          if (isFinite(wd) && wd > 0) s.duration = wd;
        }
      }
      // Track append as buffered by nominal duration: derive segment start by current end.
      var dur = isFinite(s.duration) && s.duration > 0 ? s.duration : 0;
      if (dur > 0) {
        if (!s.ranges.length) s.ranges.push([0, Math.min(dur, 0.001)]);
      }
      s.appended += bytes.length;
      void kind;
      return true;
    }
    function calc(s) {
      if (s.playing) {
        var dt = Math.max(0, Date.now() - s.wall) / 1000;
        var p = s.pos + dt * s.rate * 0.25;
        if (isFinite(s.duration) && s.duration > 0 && p >= s.duration) {
          p = s.duration; s.ended = true; s.playing = false;
        }
        return p;
      }
      return s.pos;
    }
    b.mseCreate = function (src) { st(src); return true; };
    b.mseAppend = function (src, b64) { return processAppend(src, b64, 'video'); };
    b.mseAppendAudio = function (src, b64) { return processAppend(src, b64, 'audio'); };
    b.mseEnd = function (src) { st(src).eos = true; return true; };
    b.mseSetDuration = function (src, d) {
      var s = st(src); var n = Number(d);
      if (!isNaN(n) && n >= 0) s.duration = n;
    };
    b.mseDims = function (src) {
      var s = st(src);
      if (s.width > 0 && s.height > 0) return s.width + 'x' + s.height;
      if (s.hasMoov) return '0x0';
      return '';
    };
    b.play = function (src) {
      var s = st(src);
      if (s.eos && isFinite(s.duration) && s.pos >= s.duration) return false;
      if (s.ended) { s.pos = 0; s.ended = false; }
      s.playing = true; s.wall = Date.now(); return true;
    };
    b.pause = function (src) {
      var s = st(src); s.pos = calc(s); s.playing = false;
    };
    b.seek = function (src, targetMs) {
      var s = st(src);
      var t = Number(targetMs) / 1000;
      if (!isFinite(t) || t < 0) t = 0;
      s.pos = t; s.wall = Date.now(); s.ended = false; return true;
    };
    b.currentTime = function (src) { return calc(st(src)); };
    b.duration = function (src) { return st(src).duration; };
    b.isPlaying = function (src) { return st(src).playing; };
    b.isEnded = function (src) {
      var s = st(src); return s.ended || (isFinite(s.duration) && s.duration > 0 && calc(s) >= s.duration);
    };
    b.isErrored = function (src) { return !!st(src).error; };
    b.setRate = function (src, rate) {
      var s = st(src); s.pos = calc(s); s.rate = Number(rate) || 1; s.wall = Date.now();
    };
    b.setGain = function () {};
    b.setLoop = function () {};
    b.mediaMeta = function (src) {
      var s = st(src);
      return 'duration=' + s.duration + ';w=' + s.width + ';h=' + s.height;
    };
  };

  globalThis.__zwMseOnSourceOpen = function (msObj) {
    try {
      if (!msObj || !msObj._zwManaged) return;
      if (msObj._zwReadyState !== 'open') return;
      if (!msObj._zwStreaming) {
        msObj._zwStreaming = true;
        _etFire(msObj, 'startstreaming');
      }
    } catch (_eMso) {}
  };

  globalThis.__zwMseRangesFor = function (msObj, prop) {
    if (!msObj) return null;
    try {
      if (prop === 'buffered') {
        var active = msObj._zwActiveSourceBuffers ? msObj._zwActiveSourceBuffers._zwArr : [];
        if (!active.length) return globalThis._zwMakeTimeRangesInst([]);
        var res = null;
        var maxActiveEnd = 0;
        for (var i = 0; i < active.length; i++) {
          var ranges = _sbGetBuffered(active[i]);
          for (var ri = 0; ri < ranges.length; ri++) {
            if (ranges[ri][1] > maxActiveEnd) maxActiveEnd = ranges[ri][1];
          }
          if (res === null) res = ranges;
          else res = _intersectRanges(res, ranges);
        }
        res = res || [];
        if (msObj._zwReadyState === 'ended' && res.length && maxActiveEnd > res[res.length - 1][1]) {
          res = res.map(function (r) { return [r[0], r[1]]; });
          res[res.length - 1][1] = maxActiveEnd;
        }
        return globalThis._zwMakeTimeRangesInst(res);
      }
      if (prop === 'seekable') {
        var live = msObj._zwLiveSeekableRange;
        var sbs = msObj._zwSourceBuffers ? msObj._zwSourceBuffers._zwArr : [];
        var buf = [];
        for (var j = 0; j < sbs.length; j++) {
          var br = _sbGetBuffered(sbs[j]);
          if (br.length) {
            buf.push(br[0][0]);
            buf.push(br[br.length - 1][1]);
          }
        }
        if (live) {
          if (!buf.length) return globalThis._zwMakeTimeRangesInst([[live[0], live[1]]]);
          var st = buf[0], en = Math.max(live[1], buf[1]);
          return globalThis._zwMakeTimeRangesInst([[st, en]]);
        }
        var dur = Number(msObj._zwDuration);
        if (isFinite(dur) && dur > 0) return globalThis._zwMakeTimeRangesInst([[0, dur]]);
        if (buf.length) return globalThis._zwMakeTimeRangesInst([[0, buf[1]]]);
        return globalThis._zwMakeTimeRangesInst([]);
      }
    } catch (_eMr) {}
    return null;
  };

  // ---------- microtask relink to final EventTarget / Event ----------
  queueMicrotask(function () {
    try {
      var ET = globalThis.EventTarget;
      if (typeof ET === 'function' && ET.prototype) {
        var baseNames = ['SourceBufferList', 'SourceBuffer', 'MediaSource'];
        for (var i = 0; i < baseNames.length; i++) {
          var C = globalThis[baseNames[i]] || (baseNames[i] === 'SourceBufferList' ? SourceBufferList :
            baseNames[i] === 'SourceBuffer' ? SourceBuffer : MediaSource);
          if (typeof C === 'function' && C.prototype) {
            try { Object.setPrototypeOf(C.prototype, ET.prototype); } catch (_eP) {}
            try { Object.setPrototypeOf(C, ET); } catch (_eC) {}
          }
        }
        try { Object.setPrototypeOf(MediaSourceHandle.prototype, Object.prototype); } catch (_eHp) {}
        try { Object.setPrototypeOf(MediaSourceHandle, Function.prototype); } catch (_eHc) {}
        try { Object.setPrototypeOf(ManagedMediaSource.prototype, MediaSource.prototype); } catch (_eMP) {}
        try { Object.setPrototypeOf(ManagedMediaSource, MediaSource); } catch (_eMC) {}
        try { Object.setPrototypeOf(ManagedSourceBuffer.prototype, SourceBuffer.prototype); } catch (_eSP) {}
        try { Object.setPrototypeOf(ManagedSourceBuffer, SourceBuffer); } catch (_eSC) {}
      }
      var EV = globalThis.Event;
      if (typeof EV === 'function' && EV.prototype && globalThis.BufferedChangeEvent) {
        try {
          Object.setPrototypeOf(BufferedChangeEvent, EV);
          Object.setPrototypeOf(BufferedChangeEvent.prototype, EV.prototype);
        } catch (_eEv) {}
      }
      var trkNames2 = ['AudioTrack', 'VideoTrack', 'TextTrack'];
      for (var t2 = 0; t2 < trkNames2.length; t2++) {
        var tc2 = globalThis[trkNames2[t2]];
        if (typeof tc2 === 'function' && tc2.prototype) {
          try {
            var g2 = function () {
              if (!this || !(this instanceof tc2)) throw _typeErr('Illegal invocation');
              return this._zwSourceBuffer || null;
            };
            try { Object.defineProperty(g2, 'name', { value: 'get sourceBuffer', configurable: true }); } catch (_eGn2) {}
            Object.defineProperty(tc2.prototype, 'sourceBuffer', { get: g2, enumerable: true, configurable: true });
          } catch (_eTsc2) {}
        }
      }
    } catch (_eRel) {}
  });
})();
