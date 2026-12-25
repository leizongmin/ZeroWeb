// part64-web-nfc.js — Web NFC API (https://w3c.github.io/web-nfc/)
// Exposes NDEFMessage, NDEFRecord, NDEFReader, NDEFReadingEvent,
// WebNFCTest mock backend and the mock comparison helpers used by the corpus.

(function () {
  'use strict';
  if (globalThis.__zwWebNfcInternal) return;
  if (globalThis.isSecureContext !== true) return;
  if (typeof globalThis.NDEFReader === 'function' && globalThis.NDEFReader.prototype &&
      typeof globalThis.NDEFReader.prototype.scan === 'function') {
    return;
  }

  var EventTargetCtor = globalThis.EventTarget;
  var EventCtor = globalThis.Event;
  var DOMExceptionCtor = globalThis.DOMException;
  var TextEncoderCtor = globalThis.TextEncoder;
  var _MAX_NESTING = 32;
  var _FAKE_TAG_SERIAL = 'c0:45:00:02';
  var _recordBrand = {};

  function _domErr(msg, name) {
    if (typeof DOMExceptionCtor === 'function') return new DOMExceptionCtor(String(msg || ''), String(name || 'Error'));
    var e = new Error(String(msg || ''));
    e.name = String(name || 'Error');
    return e;
  }
  function _typeErr(msg) {
    return new (globalThis.TypeError || TypeError)(String(msg || ''));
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
    Object.defineProperty(proto, name, { value: fn, writable: true, enumerable: true, configurable: true });
  }
  function _defEventHandler(proto, propName, check) {
    var slot = '_zwOn_' + propName;
    function getter() {
      check.call(this);
      var h = this[slot];
      return (typeof h === 'function') ? h : null;
    }
    function setter(v) {
      check.call(this);
      this[slot] = (typeof v === 'function') ? v : null;
    }
    _setFnMeta(getter, 'get ' + propName, 0);
    _setFnMeta(setter, 'set ' + propName, 1);
    Object.defineProperty(proto, propName, {
      get: getter, set: setter, enumerable: true, configurable: true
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
  function _expose(name, ctor) {
    Object.defineProperty(globalThis, name, {
      value: ctor, writable: true, enumerable: false, configurable: true
    });
  }
  function _initEventTarget(target) {
    if (typeof EventTargetCtor === 'function') {
      try { EventTargetCtor.call(target); } catch (_e) {}
    }
    if (!target._et_listeners) target._et_listeners = {};
  }
  function _initEvent(target, type, init) {
    if (typeof EventCtor === 'function') {
      try { EventCtor.call(target, type, init); return; } catch (_e) {}
    }
    target.type = String(type);
    target.bubbles = Boolean(init && init.bubbles);
    target.cancelable = Boolean(init && init.cancelable);
  }
  function _isBufferSource(v) {
    if (typeof ArrayBuffer === 'function' && v instanceof ArrayBuffer) return true;
    return !!(typeof ArrayBuffer === 'function' && ArrayBuffer.isView && ArrayBuffer.isView(v));
  }
  function _copyBytes(v) {
    if (typeof ArrayBuffer === 'function' && v instanceof ArrayBuffer) {
      var s = new Uint8Array(v);
      var o = new Uint8Array(s.length);
      o.set(s);
      return o;
    }
    if (typeof ArrayBuffer === 'function' && ArrayBuffer.isView && ArrayBuffer.isView(v)) {
      var sv = new Uint8Array(v.buffer, v.byteOffset, v.byteLength);
      var ov = new Uint8Array(sv.length);
      ov.set(sv);
      return ov;
    }
    return null;
  }
  function _bytesToView(bytes) {
    var b = new Uint8Array(bytes.length);
    b.set(bytes);
    return new DataView(b.buffer);
  }
  function _isAbortSignal(v) {
    if (typeof globalThis.AbortSignal === 'function' && v instanceof globalThis.AbortSignal) return true;
    return false;
  }
  function _documentLang() {
    try {
      var html = globalThis.document && globalThis.document.documentElement;
      var l = html && typeof html.getAttribute === 'function' ? html.getAttribute('lang') : null;
      return l ? String(l) : 'en';
    } catch (_e) { return 'en'; }
  }
  function _isTopLevel() {
    try {
      if (globalThis.__zwActiveIframeWin) return false;
      if (globalThis.__zwActiveIframeDoc) return false;
      return globalThis.top === globalThis || globalThis.top === globalThis.window;
    } catch (_e) { return false; }
  }
  function _validUrl(s) {
    try {
      if (typeof globalThis.URL === 'function') {
        new globalThis.URL(s);
        return true;
      }
      return /^[A-Za-z][A-Za-z0-9+.-]*:/.test(s);
    } catch (_e) { return false; }
  }

  var _STANDARD_TYPES = {
    empty: 1, text: 1, url: 1, 'absolute-url': 1, mime: 1, 'smart-poster': 1, unknown: 1
  };
  function _classifyRecordType(rt) {
    if (Object.prototype.hasOwnProperty.call(_STANDARD_TYPES, rt)) return rt;
    if (rt.charAt(0) === ':') {
      var rest = rt.slice(1);
      if (!rest || rest.length > 255 || !/^[a-z0-9][A-Za-z0-9]*$/.test(rest)) {
        throw _typeErr('Invalid local record type.');
      }
      return 'local';
    }
    var ci = rt.indexOf(':');
    if (ci > 0 && rt.length <= 255 && /^[\x00-\x7F]+$/.test(rt) && rt.indexOf(':', ci + 1) < 0) {
      var dom = rt.slice(0, ci);
      var typ = rt.slice(ci + 1);
      if (dom && typ && /^[A-Za-z0-9.-]+$/.test(dom) && /^[A-Za-z0-9*._-]+$/.test(typ)) {
        return 'external';
      }
    }
    throw _typeErr("Failed to construct 'NDEFRecord': Invalid recordType.");
  }

  // Build an NDEFRecord object without calling the public constructor.
  function _buildRecord(init, allowLocal, ctx) {
    if (!init || typeof init !== 'object') throw _typeErr('recordInit is not an object.');
    if (init.recordType === undefined || init.recordType === null) throw _typeErr('recordType is required.');
    var rt = String(init.recordType);
    var kind = _classifyRecordType(rt);
    if (kind === 'local' && !allowLocal) {
      throw _typeErr('Local type records must be embedded in another record.');
    }
    var hasId = init.id !== undefined;
    var id = hasId ? String(init.id) : null;
    var hasMt = init.mediaType !== undefined;
    var mt = (init.mediaType === undefined || init.mediaType === null) ? null : String(init.mediaType);
    var state = {
      recordType: rt, kind: kind, mediaType: null, id: null,
      encoding: null, lang: null, dataView: null, payloadRecords: null
    };
    if (rt === 'empty') {
      if (hasId || hasMt || init.encoding !== undefined || init.lang !== undefined) {
        throw _typeErr('id/mediaType/encoding/lang do not apply to empty records.');
      }
      return _makeRecordObject(state);
    }
    if (rt !== 'mime' && hasMt) throw _typeErr('mediaType only applies to mime records.');
    state.id = id;
    if (rt === 'text') {
      var enc = (init.encoding === undefined || init.encoding === null) ? 'utf-8' : String(init.encoding);
      if (enc !== 'utf-8' && enc !== 'utf-16' && enc !== 'utf-16be' && enc !== 'utf-16le') {
        throw _typeErr('Invalid text record encoding.');
      }
      var lang = (init.lang === undefined || init.lang === null) ? _documentLang() : String(init.lang);
      if (lang.length >= 64) throw _domErr('lang is too long.', 'SyntaxError');
      var d = init.data;
      if (d === undefined || d === null) throw _typeErr('text record requires data.');
      var bytes;
      if (typeof d === 'string') {
        if (enc !== 'utf-8') throw _typeErr('DOMString text data requires utf-8 encoding.');
        bytes = new TextEncoderCtor().encode(d);
      } else if (_isBufferSource(d)) {
        bytes = _copyBytes(d);
      } else {
        throw _typeErr('Invalid text record data.');
      }
      state.encoding = enc;
      state.lang = lang;
      state.dataView = _bytesToView(bytes);
      return _makeRecordObject(state);
    }
    if (rt === 'url' || rt === 'absolute-url') {
      var u = init.data;
      if (typeof u !== 'string') throw _typeErr('URL record data must be a string.');
      if (!_validUrl(u)) throw _domErr('Invalid URL.', 'SyntaxError');
      state.dataView = _bytesToView(new TextEncoderCtor().encode(u));
      return _makeRecordObject(state);
    }
    if (rt === 'mime') {
      state.mediaType = (mt === null || mt === '') ? 'application/octet-stream' : mt;
      if (!_isBufferSource(init.data)) throw _typeErr('mime record data must be a BufferSource.');
      state.dataView = _bytesToView(_copyBytes(init.data));
      return _makeRecordObject(state);
    }
    if (rt === 'unknown') {
      if (!_isBufferSource(init.data)) throw _typeErr('unknown record data must be a BufferSource.');
      state.dataView = _bytesToView(_copyBytes(init.data));
      return _makeRecordObject(state);
    }
    if (rt === 'smart-poster') {
      var spData = init.data;
      if (!spData || typeof spData !== 'object' || _isBufferSource(spData) || !Array.isArray(spData.records)) {
        throw _typeErr('smart-poster data must be an NDEFMessageInit.');
      }
      var spRecs = _buildMessage(spData, ctx, false, true);
      var uriCount = 0, titleCount = 0, typeCount = 0, sizeCount = 0, actionCount = 0;
      for (var i = 0; i < spRecs.length; i++) {
        var srec = spRecs[i]._zwNdef;
        if (srec.recordType === 'url' || srec.recordType === 'absolute-url') uriCount++;
        else if (srec.recordType === 'text') titleCount++;
        else if (srec.recordType === ':t') typeCount++;
        else if (srec.recordType === ':s') {
          sizeCount++;
          if (!srec.dataView || srec.dataView.byteLength !== 4) {
            throw _typeErr('smart-poster size record must be 4 bytes.');
          }
        } else if (srec.recordType === ':act') {
          actionCount++;
          if (!srec.dataView || srec.dataView.byteLength !== 1) {
            throw _typeErr('smart-poster action record must be 1 byte.');
          }
        }
      }
      if (uriCount !== 1) throw _typeErr('smart-poster must contain exactly one URI record.');
      if (titleCount > 1 || typeCount > 1 || sizeCount > 1 || actionCount > 1) {
        throw _typeErr('smart-poster contains duplicate special records.');
      }
      state.payloadRecords = spRecs;
      return _makeRecordObject(state);
    }
    // external or local: data is BufferSource or NDEFMessageInit
    var xd = init.data;
    if (xd === undefined || xd === null) throw _typeErr('Record requires data.');
    if (_isBufferSource(xd)) {
      state.dataView = _bytesToView(_copyBytes(xd));
      return _makeRecordObject(state);
    }
    if (typeof xd === 'object' && !Array.isArray(xd) && Array.isArray(xd.records)) {
      state.payloadRecords = _buildMessage(xd, ctx, false, true);
      return _makeRecordObject(state);
    }
    throw _typeErr('Record data must be BufferSource or NDEFMessageInit.');
  }

  function _makeRecordObject(state) {
    var obj = Object.create(NDEFRecord.prototype);
    Object.defineProperty(obj, '_zwNdef', {
      value: state, writable: false, enumerable: false, configurable: false
    });
    return obj;
  }
  function _recordCheck() {
    if (!this || !this._zwNdef) throw _typeErr('Illegal invocation');
  }

  function _buildMessage(init, ctx, allowEmpty, allowLocal) {
    if (!init || typeof init !== 'object' || !Array.isArray(init.records)) {
      throw _typeErr('messageInit.records is required.');
    }
    if (ctx.seen.has(init)) throw _typeErr('Recursive NDEFMessageInit.');
    if (ctx.depth >= _MAX_NESTING) throw _typeErr('Maximum NDEF nesting level exceeded.');
    ctx.depth++;
    ctx.seen.add(init);
    try {
      if (init.records.length === 0 && !allowEmpty) {
        throw _typeErr('records is required and must not be empty.');
      }
      var recs = [];
      for (var i = 0; i < init.records.length; i++) {
        recs.push(_buildRecord(init.records[i], allowLocal, ctx));
      }
      return recs;
    } finally {
      ctx.seen.delete(init);
      ctx.depth--;
    }
  }
  function _makeMessageObject(recs) {
    var obj = Object.create(NDEFMessage.prototype);
    Object.defineProperty(obj, '_zwNdefMessage', {
      value: { records: Object.freeze(recs.slice()) },
      writable: false, enumerable: false, configurable: false
    });
    return obj;
  }
  function _makeMessageFromRecords(recs) {
    return _makeMessageObject(recs);
  }
  function _buildReadingEventInternal(serial, records) {
    var ev = Object.create(NDEFReadingEvent.prototype);
    _initEvent(ev, 'reading', {});
    Object.defineProperty(ev, '_zwReadingSerial', {
      value: String(serial == null ? '' : serial), writable: false, enumerable: false, configurable: false
    });
    Object.defineProperty(ev, '_zwReadingMessage', {
      value: _makeMessageObject(records), writable: false, enumerable: false, configurable: false
    });
    return ev;
  }

  // ===== NDEFRecord =====
  function NDEFRecord(recordInit) {
    if (!(this instanceof NDEFRecord)) throw _typeErr("Failed to construct 'NDEFRecord': Please use the 'new' operator.");
    if (arguments.length < 1) throw _typeErr("Failed to construct 'NDEFRecord': 1 argument required.");
    var ctx = { seen: new Set(), depth: 0 };
    return _buildRecord(recordInit, false, ctx);
  }
  _defGetter(NDEFRecord.prototype, 'recordType', function () {
    _recordCheck.call(this);
    return this._zwNdef.recordType;
  });
  _defGetter(NDEFRecord.prototype, 'mediaType', function () {
    _recordCheck.call(this);
    return this._zwNdef.mediaType;
  });
  _defGetter(NDEFRecord.prototype, 'id', function () {
    _recordCheck.call(this);
    return this._zwNdef.id;
  });
  _defGetter(NDEFRecord.prototype, 'data', function () {
    _recordCheck.call(this);
    return this._zwNdef.dataView;
  });
  _defGetter(NDEFRecord.prototype, 'encoding', function () {
    _recordCheck.call(this);
    return this._zwNdef.encoding;
  });
  _defGetter(NDEFRecord.prototype, 'lang', function () {
    _recordCheck.call(this);
    return this._zwNdef.lang;
  });
  _defMethod(NDEFRecord.prototype, 'toRecords', function toRecords() {
    _recordCheck.call(this);
    var st = this._zwNdef;
    if (st.kind === 'smart-poster' || st.kind === 'external' || st.kind === 'local') {
      return st.payloadRecords || null;
    }
    throw _domErr('toRecords() is only supported for smart-poster, external and local records.', 'NotSupportedError');
  }, 0);
  _sealInterface(NDEFRecord, 'NDEFRecord', Object.prototype, null);

  // ===== NDEFMessage =====
  function NDEFMessage(messageInit) {
    if (!(this instanceof NDEFMessage)) throw _typeErr("Failed to construct 'NDEFMessage': Please use the 'new' operator.");
    if (arguments.length < 1) throw _typeErr("Failed to construct 'NDEFMessage': 1 argument required.");
    if (!messageInit || typeof messageInit !== 'object') throw _typeErr('messageInit is not an object.');
    var ctx = { seen: new Set(), depth: 0 };
    var recs = _buildMessage(messageInit, ctx, false, false);
    return _makeMessageObject(recs);
  }
  _defGetter(NDEFMessage.prototype, 'records', function () {
    if (!this || !this._zwNdefMessage) throw _typeErr('Illegal invocation');
    return this._zwNdefMessage.records;
  });
  _sealInterface(NDEFMessage, 'NDEFMessage', Object.prototype, null);

  // ===== NDEFReadingEvent =====
  function NDEFReadingEvent(type, readingEventInitDict) {
    if (!(this instanceof NDEFReadingEvent)) throw _typeErr("Failed to construct 'NDEFReadingEvent': Please use the 'new' operator.");
    if (arguments.length < 2) throw _typeErr("Failed to construct 'NDEFReadingEvent': 2 arguments required.");
    if (!readingEventInitDict || typeof readingEventInitDict !== 'object') {
      throw _typeErr("Failed to construct 'NDEFReadingEvent': parameter 2 is not of type 'NDEFReadingEventInit'.");
    }
    if (readingEventInitDict.message === undefined || readingEventInitDict.message === null) {
      throw _typeErr("Failed to construct 'NDEFReadingEvent': Failed to read the 'message' property from 'NDEFReadingEventInit': Required member is undefined.");
    }
    var ctx = { seen: new Set(), depth: 0 };
    var recs = _buildMessage(readingEventInitDict.message, ctx, false, false);
    _initEvent(this, String(type), readingEventInitDict);
    var serial = readingEventInitDict.serialNumber;
    Object.defineProperty(this, '_zwReadingSerial', {
      value: (serial === undefined || serial === null) ? '' : String(serial),
      writable: false, enumerable: false, configurable: false
    });
    Object.defineProperty(this, '_zwReadingMessage', {
      value: _makeMessageObject(recs), writable: false, enumerable: false, configurable: false
    });
  }
  _defGetter(NDEFReadingEvent.prototype, 'serialNumber', function () {
    if (!this || !Object.prototype.hasOwnProperty.call(this, '_zwReadingSerial')) throw _typeErr('Illegal invocation');
    return this._zwReadingSerial;
  });
  _defGetter(NDEFReadingEvent.prototype, 'message', function () {
    if (!this || !Object.prototype.hasOwnProperty.call(this, '_zwReadingMessage')) throw _typeErr('Illegal invocation');
    return this._zwReadingMessage;
  });
  _sealInterface(NDEFReadingEvent, 'NDEFReadingEvent',
    EventCtor ? EventCtor.prototype : Object.prototype, EventCtor);

  // ===== MockNFC / WebNFCTest =====
  var _testState = { initialized: false, mockNFC: null };
  // Minimal test_driver fallback for pages that do not load testdriver.js.
  if (typeof globalThis.test_driver === 'undefined') {
    try { globalThis.test_driver = {}; } catch (_eTdInit) {}
  }
  if (globalThis.test_driver && typeof globalThis.test_driver.set_permission !== 'function') {
    globalThis.test_driver.set_permission = function set_permission(descriptor, state) {
      if (typeof globalThis.__zwSetPermission !== 'function') {
        return Promise.reject(new Error('testdriver set_permission is not supported'));
      }
      return Promise.resolve(globalThis.__zwSetPermission(descriptor && descriptor.name, state));
    };
  }
  function _isStatus(v, name, fallback) {
    var ns = globalThis.NFCHWStatus;
    var want = (ns && typeof ns[name] !== 'undefined') ? ns[name] : fallback;
    return v === want;
  }
  function MockNFC() {
    this.hwStatus = 1;
    this.closedPipe = false;
    this.pushCompleted = true;
    this.mroCompleted = true;
    this.isFormattedTag = false;
    this.dataTransferFails = false;
    this.operationsSuspended = false;
    this.readingMessages = [];
    this.activeScans = [];
    this.pushedMessage_ = null;
    this.writeOptions_ = null;
    this.pendingPush = null;
    this.pendingMRO = null;
  }
  MockNFC.prototype.reset = function reset() {
    this.hwStatus = 1;
    this.closedPipe = false;
    this.pushCompleted = true;
    this.mroCompleted = true;
    this.isFormattedTag = false;
    this.dataTransferFails = false;
    this.operationsSuspended = false;
    this.readingMessages = [];
    for (var i = 0; i < this.activeScans.length; i++) {
      try {
        this.activeScans[i].active = false;
        if (this.activeScans[i].reader) this.activeScans[i].reader._zwScanActive = false;
      } catch (_e) {}
    }
    this.activeScans = [];
    this.pushedMessage_ = null;
    this.writeOptions_ = null;
    this.cancelPendingPushOperation();
    this.cancelPendingMakeReadOnlyOperation();
  };
  MockNFC.prototype.setHWStatus = function setHWStatus(status) { this.hwStatus = status; };
  MockNFC.prototype.setIsFormattedTag = function setIsFormattedTag(v) { this.isFormattedTag = Boolean(v); };
  MockNFC.prototype.setPendingPushCompleted = function setPendingPushCompleted(v) { this.pushCompleted = Boolean(v); };
  MockNFC.prototype.setPendingMakeReadOnlyCompleted = function setPendingMakeReadOnlyCompleted(v) { this.mroCompleted = Boolean(v); };
  MockNFC.prototype.simulateClosedPipe = function simulateClosedPipe() { this.closedPipe = true; };
  MockNFC.prototype.simulateDataTransferFails = function simulateDataTransferFails() { this.dataTransferFails = true; };
  MockNFC.prototype.suspendNFCOperations = function suspendNFCOperations() { this.operationsSuspended = true; };
  MockNFC.prototype.resumeNFCOperations = function resumeNFCOperations() { this.operationsSuspended = false; };
  MockNFC.prototype.pushedMessage = function pushedMessage() { return this.pushedMessage_; };
  MockNFC.prototype.writeOptions = function writeOptions() { return this.writeOptions_; };
  MockNFC.prototype.watchOptions = function watchOptions() { return {}; };
  MockNFC.prototype.cancelPendingPushOperation = function cancelPendingPushOperation() {
    if (this.pendingPush) {
      var p = this.pendingPush;
      this.pendingPush = null;
      try { p.reject(_domErr('Operation cancelled.', 'AbortError')); } catch (_e) {}
    }
    this.pushedMessage_ = null;
    this.writeOptions_ = null;
    this.pushCompleted = true;
  };
  MockNFC.prototype.cancelPendingMakeReadOnlyOperation = function cancelPendingMakeReadOnlyOperation() {
    if (this.pendingMRO) {
      var p = this.pendingMRO;
      this.pendingMRO = null;
      try { p.reject(_domErr('Operation cancelled.', 'AbortError')); } catch (_e) {}
    }
    this.mroCompleted = true;
  };
  MockNFC.prototype.simulateNonNDEFTagDiscovered = function simulateNonNDEFTagDiscovered() {
    var scans = this.activeScans.slice();
    for (var i = 0; i < scans.length; i++) {
      var entry = scans[i];
      if (!entry || !entry.active || !entry.reader) continue;
      var ev = new EventCtor('readingerror');
      try { entry.reader.dispatchEvent(ev); } catch (_e1) {}
    }
    if (this.pendingPush) {
      var pp = this.pendingPush;
      this.pendingPush = null;
      try { pp.reject(_domErr('The NFC device does not expose NDEF technology.', 'NotSupportedError')); } catch (_e2) {}
    }
    if (this.pendingMRO) {
      var pm = this.pendingMRO;
      this.pendingMRO = null;
      try { pm.reject(_domErr('The NFC device does not expose NDEF technology.', 'NotSupportedError')); } catch (_e3) {}
    }
  };
  MockNFC.prototype.setReadingMessage = function setReadingMessage(message) {
    this.readingMessages.push(message);
    if (this.operationsSuspended) return;
    var scans = this.activeScans.slice();
    for (var i = 0; i < scans.length; i++) {
      (function (entry) {
        Promise.resolve().then(function () {
          if (!entry || !entry.active || !entry.reader) return;
          var ctx = { seen: new Set(), depth: 0 };
          var recs;
          try { recs = _buildMessage(message, ctx, true, true); } catch (_e) { recs = []; }
          var ev = _buildReadingEventInternal(_FAKE_TAG_SERIAL, recs);
          try { entry.reader.dispatchEvent(ev); } catch (_e2) {}
        });
      })(scans[i]);
    }
  };
  function WebNFCTest() {
    Object.freeze(this);
  }
  WebNFCTest.prototype.initialize = function initialize() {
    if (_testState.initialized) return Promise.reject(new Error('Call reset() before initialize().'));
    var r = null;
    try {
      if (globalThis.test_driver && typeof globalThis.test_driver.set_permission === 'function') {
        r = globalThis.test_driver.set_permission({ name: 'nfc' }, 'granted');
      } else if (typeof globalThis.__zwSetPermission === 'function') {
        r = globalThis.__zwSetPermission('nfc', 'granted');
      }
    } catch (_e) { r = null; }
    return Promise.resolve(r).then(function () {
      if (!_testState.mockNFC) _testState.mockNFC = new MockNFC();
      _testState.initialized = true;
    });
  };
  WebNFCTest.prototype.reset = function reset() {
    if (!_testState.initialized) return Promise.reject(new Error('Call initialize() before reset().'));
    if (_testState.mockNFC) _testState.mockNFC.reset();
    _testState.initialized = false;
    return Promise.resolve();
  };
  WebNFCTest.prototype.getMockNFC = function getMockNFC() { return _testState.mockNFC; };

  function _getMock() {
    return _testState.mockNFC || null;
  }
  function _permissionGranted() {
    try {
      if (typeof globalThis.__zwPermissionState === 'function') {
        return globalThis.__zwPermissionState('nfc') === 'granted';
      }
    } catch (_e) {}
    return true;
  }
  function _hwError(mock) {
    if (_isStatus(mock.hwStatus, 'DISABLED', 3)) return _domErr('The NFC hardware is disabled.', 'NotReadableError');
    if (_isStatus(mock.hwStatus, 'NOT_SUPPORTED', 2)) return _domErr('The NFC hardware is not supported.', 'NotSupportedError');
    return null;
  }
  function _toMockBytes(dataView) {
    if (!dataView) return new Uint8Array(0);
    var b = new Uint8Array(dataView.byteLength);
    for (var i = 0; i < dataView.byteLength; i++) b[i] = dataView.getUint8(i);
    return b;
  }
  function _recordToMock(rec) {
    var st = rec._zwNdef;
    var out = {
      recordType: st.recordType,
      mediaType: st.mediaType,
      id: st.id,
      encoding: null,
      lang: null,
      data: st.payloadRecords ? new Uint8Array(0) : _toMockBytes(st.dataView)
    };
    if (st.recordType === 'text') {
      out.encoding = st.encoding;
      out.lang = st.lang;
    }
    if (st.payloadRecords) {
      out.payloadMessage = { data: [] };
      for (var i = 0; i < st.payloadRecords.length; i++) out.payloadMessage.data.push(_recordToMock(st.payloadRecords[i]));
    }
    return out;
  }
  function _recordsToMock(recs) {
    var arr = [];
    for (var i = 0; i < recs.length; i++) arr.push(_recordToMock(recs[i]));
    return { data: arr };
  }
  function _messageSourceToMock(source) {
    var recs;
    if (typeof source === 'string') {
      var ctx1 = { seen: new Set(), depth: 0 };
      recs = [_buildRecord({ recordType: 'text', data: source }, false, ctx1)];
    } else if (_isBufferSource(source)) {
      var ctx2 = { seen: new Set(), depth: 0 };
      recs = [_buildRecord({ recordType: 'mime', data: source, mediaType: 'application/octet-stream' }, false, ctx2)];
    } else if (source && typeof source === 'object' && Array.isArray(source.records)) {
      var ctx3 = { seen: new Set(), depth: 0 };
      recs = _buildMessage(source, ctx3, false, false);
    } else {
      throw _typeErr('Invalid NDEFMessageSource.');
    }
    return _recordsToMock(recs);
  }

  // ===== NDEFReader =====
  function NDEFReader() {
    if (!(this instanceof NDEFReader)) throw _typeErr("Failed to construct 'NDEFReader': Please use the 'new' operator.");
    if (arguments.length > 0) throw _typeErr("Failed to construct 'NDEFReader': 0 arguments required.");
    if (!_isTopLevel()) throw _domErr('Web NFC is not available in an embedded iframe.', 'InvalidStateError');
    _initEventTarget(this);
    Object.defineProperty(this, '_zwScanActive', {
      value: false, writable: true, enumerable: false, configurable: false
    });
  }
  _setFnMeta(NDEFReader, 'NDEFReader', 0);
  function _readerCheck() {
    if (!this || !(this instanceof NDEFReader)) throw _typeErr('Illegal invocation');
  }
  _defEventHandler(NDEFReader.prototype, 'onreading', _readerCheck);
  _defEventHandler(NDEFReader.prototype, 'onreadingerror', _readerCheck);

  function _validateSignalOption(o) {
    if (!o || typeof o !== 'object') throw _typeErr('options is not an object.');
    var sig = o.signal;
    if (sig !== undefined && sig !== null && !_isAbortSignal(sig)) {
      throw _typeErr('signal is not of type AbortSignal.');
    }
    return sig || null;
  }

  _defMethod(NDEFReader.prototype, 'scan', function scan(options) {
    if (!this || !(this instanceof NDEFReader)) return Promise.reject(_typeErr('Illegal invocation'));
    var opts = (options === undefined || options === null) ? {} : options;
    if (typeof opts !== 'object') return Promise.reject(_typeErr('scan options is not an object.'));
    var sig;
    try { sig = _validateSignalOption(opts); } catch (e) { return Promise.reject(e); }
    if (sig && sig.aborted) return Promise.reject(_domErr('The signal is aborted.', 'AbortError'));
    if (!_permissionGranted()) return Promise.reject(_domErr('Permission denied.', 'NotAllowedError'));
    if (this._zwScanActive) return Promise.reject(_domErr('A scan is already ongoing.', 'InvalidStateError'));
    var mock = _getMock();
    if (!mock || mock.closedPipe) return Promise.reject(_domErr('Web NFC is not available.', 'NotSupportedError'));
    var hw = _hwError(mock);
    if (hw) return Promise.reject(hw);
    var self = this;
    return new Promise(function (resolve, reject) {
      var entry = { reader: self, active: true, signal: sig, abortHandler: null };
      var settled = false;
      function removeScan() {
        if (!entry.active) return;
        entry.active = false;
        self._zwScanActive = false;
        var idx = mock.activeScans.indexOf(entry);
        if (idx >= 0) mock.activeScans.splice(idx, 1);
        if (sig && entry.abortHandler) {
          try { sig.removeEventListener('abort', entry.abortHandler); } catch (_e) {}
        }
      }
      function onAbort() {
        removeScan();
        if (!settled) {
          settled = true;
          reject(_domErr('The scan was aborted.', 'AbortError'));
        }
      }
      self._zwScanActive = true;
      if (sig) {
        entry.abortHandler = onAbort;
        try { sig.addEventListener('abort', onAbort); } catch (_e) {}
      }
      mock.activeScans.push(entry);
      Promise.resolve().then(function () {
        if (settled) return;
        if (sig && sig.aborted) { onAbort(); return; }
        settled = true;
        resolve(undefined);
      });
    });
  }, 0);

  _defMethod(NDEFReader.prototype, 'write', function write(message, options) {
    if (!this || !(this instanceof NDEFReader)) return Promise.reject(_typeErr('Illegal invocation'));
    if (arguments.length < 1) return Promise.reject(_typeErr("Failed to execute 'write' on 'NDEFReader': 1 argument required."));
    var opts = (options === undefined || options === null) ? {} : options;
    if (typeof opts !== 'object') return Promise.reject(_typeErr('options is not an object.'));
    var sig;
    try { sig = _validateSignalOption(opts); } catch (e) { return Promise.reject(e); }
    if (sig && sig.aborted) return Promise.reject(_domErr('The signal is aborted.', 'AbortError'));
    if (!_permissionGranted()) return Promise.reject(_domErr('Permission denied.', 'NotAllowedError'));
    var mock = _getMock();
    if (!mock || mock.closedPipe) return Promise.reject(_domErr('Web NFC is not available.', 'NotSupportedError'));
    var hw = _hwError(mock);
    if (hw) return Promise.reject(hw);
    var mockMsg;
    try { mockMsg = _messageSourceToMock(message); } catch (e) { return Promise.reject(e); }
    var overwrite = (opts.overwrite === undefined) ? true : Boolean(opts.overwrite);
    return new Promise(function (resolve, reject) {
      var settled = false;
      var token = { reject: null };
      var abortHandler = null;
      function cleanup() {
        if (sig && abortHandler) {
          try { sig.removeEventListener('abort', abortHandler); } catch (_e) {}
        }
      }
      function finishReject(err) {
        if (settled) return;
        settled = true;
        cleanup();
        if (mock.pendingPush === token) mock.pendingPush = null;
        reject(err);
      }
      function finishResolve() {
        if (settled) return;
        settled = true;
        cleanup();
        if (mock.pendingPush === token) mock.pendingPush = null;
        resolve(undefined);
      }
      abortHandler = function () {
        if (settled) return;
        if (mock.pendingPush === token) mock.pendingPush = null;
        finishReject(_domErr('The write was aborted.', 'AbortError'));
      };
      if (sig) {
        try { sig.addEventListener('abort', abortHandler); } catch (_e) {}
      }
      Promise.resolve().then(function () {
        if (settled) return;
        if (sig && sig.aborted) { abortHandler(); return; }
        if (!_permissionGranted()) { finishReject(_domErr('Permission denied.', 'NotAllowedError')); return; }
        if (!mock || mock.closedPipe) { finishReject(_domErr('Web NFC is not available.', 'NotSupportedError')); return; }
        var hw2 = _hwError(mock);
        if (hw2) { finishReject(hw2); return; }
        if (mock.pendingPush) {
          var old = mock.pendingPush;
          mock.pendingPush = null;
          mock.pushCompleted = true;
          old.reject(_domErr('The operation was replaced.', 'AbortError'));
          // Let the cancelled promise rejection handlers run before this write
          // settles (mirrors the browser's task ordering).
          Promise.resolve().then(function () { _pushProceed(); });
          return;
        }
        _pushProceed();
        function _pushProceed() {
          if (settled) return;
          mock.pushedMessage_ = mockMsg;
          mock.writeOptions_ = { overwrite: overwrite };
          if (!mock.pushCompleted) {
            token.reject = finishReject;
            mock.pendingPush = token;
            return;
          }
          if (mock.isFormattedTag && !overwrite) {
            finishReject(_domErr('The tag already contains data and overwrite is false.', 'NotAllowedError'));
            return;
          }
          if (mock.dataTransferFails) {
            finishReject(_domErr('Data transfer failed.', 'NetworkError'));
            return;
          }
          finishResolve();
        }
      });
    });
  }, 1);

  _defMethod(NDEFReader.prototype, 'makeReadOnly', function makeReadOnly(options) {
    if (!this || !(this instanceof NDEFReader)) return Promise.reject(_typeErr('Illegal invocation'));
    var opts = (options === undefined || options === null) ? {} : options;
    if (typeof opts !== 'object') return Promise.reject(_typeErr('options is not an object.'));
    var sig;
    try { sig = _validateSignalOption(opts); } catch (e) { return Promise.reject(e); }
    if (sig && sig.aborted) return Promise.reject(_domErr('The signal is aborted.', 'AbortError'));
    if (!_permissionGranted()) return Promise.reject(_domErr('Permission denied.', 'NotAllowedError'));
    var mock = _getMock();
    if (!mock || mock.closedPipe) return Promise.reject(_domErr('Web NFC is not available.', 'NotSupportedError'));
    var hw = _hwError(mock);
    if (hw) return Promise.reject(hw);
    return new Promise(function (resolve, reject) {
      var settled = false;
      var token = { reject: null };
      var abortHandler = null;
      function cleanup() {
        if (sig && abortHandler) {
          try { sig.removeEventListener('abort', abortHandler); } catch (_e) {}
        }
      }
      function finishReject(err) {
        if (settled) return;
        settled = true;
        cleanup();
        if (mock.pendingMRO === token) mock.pendingMRO = null;
        reject(err);
      }
      function finishResolve() {
        if (settled) return;
        settled = true;
        cleanup();
        if (mock.pendingMRO === token) mock.pendingMRO = null;
        resolve(undefined);
      }
      abortHandler = function () {
        if (settled) return;
        if (mock.pendingMRO === token) mock.pendingMRO = null;
        finishReject(_domErr('The makeReadOnly was aborted.', 'AbortError'));
      };
      if (sig) {
        try { sig.addEventListener('abort', abortHandler); } catch (_e) {}
      }
      Promise.resolve().then(function () {
        if (settled) return;
        if (sig && sig.aborted) { abortHandler(); return; }
        if (!_permissionGranted()) { finishReject(_domErr('Permission denied.', 'NotAllowedError')); return; }
        if (!mock || mock.closedPipe) { finishReject(_domErr('Web NFC is not available.', 'NotSupportedError')); return; }
        var hw2 = _hwError(mock);
        if (hw2) { finishReject(hw2); return; }
        if (mock.pendingMRO) {
          var old = mock.pendingMRO;
          mock.pendingMRO = null;
          mock.mroCompleted = true;
          old.reject(_domErr('The operation was replaced.', 'AbortError'));
        }
        if (!mock.mroCompleted) {
          token.reject = finishReject;
          mock.pendingMRO = token;
          return;
        }
        if (mock.dataTransferFails) {
          finishReject(_domErr('Data transfer failed.', 'NetworkError'));
          return;
        }
        finishResolve();
      });
    });
  }, 0);

  _sealInterface(NDEFReader, 'NDEFReader',
    EventTargetCtor ? EventTargetCtor.prototype : Object.prototype, EventTargetCtor);

  // ===== Mock comparison helper globals used by nfc-helpers.js =====
  function _toByteArrayData(data) {
    if (typeof ArrayBuffer === 'function' && data instanceof ArrayBuffer) return new Uint8Array(data);
    if (typeof ArrayBuffer === 'function' && ArrayBuffer.isView && ArrayBuffer.isView(data)) {
      return new Uint8Array(data.buffer, data.byteOffset, data.byteLength);
    }
    var bytes = new Uint8Array(0);
    var tmp = data;
    if (typeof tmp === 'object' || typeof tmp === 'number') tmp = JSON.stringify(tmp);
    if (typeof tmp === 'string') bytes = new TextEncoderCtor().encode(tmp);
    return bytes;
  }
  globalThis.compareNDEFRecords = function compareNDEFRecords(providedRecord, receivedRecord) {
    assert_equals(providedRecord.recordType, receivedRecord.recordType);
    if (providedRecord.id === undefined) assert_equals(null, receivedRecord.id);
    else assert_equals(providedRecord.id, receivedRecord.id);
    if (providedRecord.mediaType === undefined) assert_equals(null, receivedRecord.mediaType);
    else assert_equals(providedRecord.mediaType, receivedRecord.mediaType);
    assert_not_equals(providedRecord.recordType, 'empty');
    if (providedRecord.recordType === 'text') {
      assert_equals(providedRecord.encoding == null ? 'utf-8' : providedRecord.encoding, receivedRecord.encoding);
      assert_equals(providedRecord.lang == null ? 'en' : providedRecord.lang, receivedRecord.lang);
    } else {
      assert_equals(null, receivedRecord.encoding);
      assert_equals(null, receivedRecord.lang);
    }
    assert_array_equals(_toByteArrayData(providedRecord.data), new Uint8Array(receivedRecord.data));
  };
  globalThis.assertNDEFWriteOptionsEqual = function assertNDEFWriteOptionsEqual(provided, received) {
    if (provided.overwrite !== undefined) assert_equals(provided.overwrite, !!received.overwrite);
    else assert_equals(!!received.overwrite, true);
  };
  globalThis.assertNDEFReaderOptionsEqual = function assertNDEFReaderOptionsEqual(provided, received) {
    if (provided.url !== undefined) assert_equals(provided.url, received.url);
    else assert_equals(received.url, '');
    if (provided.mediaType !== undefined) assert_equals(provided.mediaType, received.mediaType);
    else assert_equals(received.mediaType, '');
    if (provided.recordType !== undefined) assert_equals(provided.recordType, received.recordType);
  };
  globalThis.WebNFCTest = WebNFCTest;
  _expose('NDEFRecord', NDEFRecord);
  _expose('NDEFMessage', NDEFMessage);
  _expose('NDEFReadingEvent', NDEFReadingEvent);
  _expose('NDEFReader', NDEFReader);

  globalThis.__zwWebNfcInternal = {};

  if (typeof queueMicrotask === 'function') {
    queueMicrotask(function () {
      var et = globalThis.EventTarget;
      if (typeof et === 'function') {
        ['NDEFReader'].forEach(function (nm) {
          var c = globalThis[nm];
          if (typeof c === 'function' && Object.getPrototypeOf(c) !== et) {
            try { Object.setPrototypeOf(c, et); } catch (_e1) {}
          }
        });
      }
      var ev = globalThis.Event;
      if (typeof ev === 'function') {
        ['NDEFReadingEvent'].forEach(function (nm) {
          var c = globalThis[nm];
          if (typeof c === 'function' && Object.getPrototypeOf(c) !== ev) {
            try { Object.setPrototypeOf(c, ev); } catch (_e2) {}
          }
        });
      }
    });
  }
})();
