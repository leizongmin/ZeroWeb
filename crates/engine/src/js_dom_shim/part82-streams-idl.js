// part82-streams-idl.js — Streams API WebIDL surface (constructors/prototypes/brand checks).
// 补齐 ReadableStream/WritableStream/TransformStream 与其 reader/controller/strategy
// 接口对象的 prototype 方法、accessor、name/length 与 @@toStringTag（WPT streams/idlharness）。
(function () {
  'use strict';
  function _zwOp(proto, name, len, fn) {
    try { Object.defineProperty(fn, 'name', { value: name, configurable: true }); } catch (_eN) {}
    try { Object.defineProperty(fn, 'length', { value: len, configurable: true }); } catch (_eL) {}
    Object.defineProperty(proto, name, { value: fn, writable: true, enumerable: true, configurable: true });
  }
  function _zwGet(proto, name, getter) {
    try { Object.defineProperty(getter, 'name', { value: 'get ' + name, configurable: true }); } catch (_eN2) {}
    Object.defineProperty(proto, name, { get: getter, enumerable: true, configurable: true });
  }
  function _zwFinish(ctor, name, len) {
    try { Object.defineProperty(ctor, 'name', { value: name, configurable: true }); } catch (_eFn) {}
    try { Object.defineProperty(ctor, 'length', { value: len, configurable: true }); } catch (_eFl) {}
    var proto = ctor.prototype;
    try { Object.defineProperty(ctor, 'prototype', { value: proto, writable: false, enumerable: false, configurable: false }); } catch (_eFp) {}
    try { Object.defineProperty(proto, Symbol.toStringTag, { value: name, writable: false, enumerable: false, configurable: true }); } catch (_eFt) {}
    try { Object.defineProperty(globalThis, name, { value: ctor, writable: true, enumerable: false, configurable: true }); } catch (_eFg) {}
  }
  function _zwHas(obj, key) {
    return obj != null && Object.prototype.hasOwnProperty.call(obj, key);
  }

  // ── ReadableStream ──
  var RS = globalThis.ReadableStream;
  if (typeof RS === 'function') {
    _zwFinish(RS, 'ReadableStream', 0);
    var rp = RS.prototype;
    _zwGet(rp, 'locked', function () {
      if (!this || this._zwRsBrand !== true) throw new TypeError('Illegal invocation');
      return this._locked;
    });
    _zwOp(rp, 'getReader', 0, function () {
      if (!this || this._zwRsBrand !== true || typeof this._zwGetReaderImpl !== 'function') throw new TypeError('Illegal invocation');
      return this._zwGetReaderImpl.apply(this, arguments);
    });
    _zwOp(rp, 'cancel', 0, function () {
      if (!this || this._zwRsBrand !== true || typeof this._zwCancelImpl !== 'function') {
        return Promise.reject(new TypeError('Illegal invocation'));
      }
      return this._zwCancelImpl.apply(this, arguments);
    });
    _zwOp(rp, 'values', 0, function () {
      if (!this || this._zwRsBrand !== true || typeof this._zwValuesImpl !== 'function') throw new TypeError('Illegal invocation');
      return this._zwValuesImpl.apply(this, arguments);
    });
    _zwOp(rp, 'tee', 0, function () {
      if (!this || this._zwRsBrand !== true || typeof this._zwTeeImpl !== 'function') throw new TypeError('Illegal invocation');
      return this._zwTeeImpl.apply(this, arguments);
    });
    _zwOp(rp, 'pipeTo', 1, function () {
      if (!this || this._zwRsBrand !== true || typeof this._zwPipeToImpl !== 'function') {
        return Promise.reject(new TypeError('pipeTo: Illegal invocation'));
      }
      return this._zwPipeToImpl.apply(this, arguments);
    });
    _zwOp(rp, 'pipeThrough', 1, function () {
      if (!this || this._zwRsBrand !== true || typeof this._zwPipeThroughImpl !== 'function') throw new TypeError('Illegal invocation');
      return this._zwPipeThroughImpl.apply(this, arguments);
    });
    var aiFn = function () {
      if (!this || this._zwRsBrand !== true || typeof this._zwValuesImpl !== 'function') throw new TypeError('Illegal invocation');
      return this._zwValuesImpl.apply(this, arguments);
    };
    try { Object.defineProperty(aiFn, 'name', { value: '[Symbol.asyncIterator]', configurable: true }); } catch (_eAiN) {}
    try { Object.defineProperty(aiFn, 'length', { value: 0, configurable: true }); } catch (_eAiL) {}
    Object.defineProperty(rp, Symbol.asyncIterator, { value: aiFn, writable: true, enumerable: true, configurable: true });
    if (typeof RS.from === 'function') {
      try { Object.defineProperty(RS.from, 'name', { value: 'from', configurable: true }); } catch (_eFrN) {}
      try { Object.defineProperty(RS.from, 'length', { value: 1, configurable: true }); } catch (_eFrL) {}
    }
  }

  // ── ReadableStreamDefaultReader ──
  function ReadableStreamDefaultReader(stream) {
    if (!(this instanceof ReadableStreamDefaultReader)) {
      throw new TypeError("Failed to construct 'ReadableStreamDefaultReader': Please use the 'new' operator.");
    }
    if (!stream || stream._zwRsBrand !== true) {
      throw new TypeError("Failed to construct 'ReadableStreamDefaultReader': parameter 1 is not of type 'ReadableStream'.");
    }
    if (stream._locked) throw new TypeError("Failed to construct 'ReadableStreamDefaultReader': stream is locked.");
    return stream.getReader();
  }
  globalThis.ReadableStreamDefaultReader = ReadableStreamDefaultReader;
  _zwFinish(ReadableStreamDefaultReader, 'ReadableStreamDefaultReader', 1);
  (function () {
    var p = ReadableStreamDefaultReader.prototype;
    _zwGet(p, 'closed', function () {
      if (!this || !_zwHas(this, '_zwReaderClosed')) return Promise.reject(new TypeError('Illegal invocation'));
      return this._zwReaderClosed;
    });
    _zwOp(p, 'read', 0, function () {
      if (!this || typeof this._zwDefaultRead !== 'function') return Promise.reject(new TypeError('Illegal invocation'));
      return this._zwDefaultRead.apply(this, arguments);
    });
    _zwOp(p, 'cancel', 0, function () {
      if (!this || typeof this._zwReaderCancel !== 'function') return Promise.reject(new TypeError('Illegal invocation'));
      return this._zwReaderCancel.apply(this, arguments);
    });
    _zwOp(p, 'releaseLock', 0, function () {
      if (!this || typeof this._zwReaderRelease !== 'function') throw new TypeError('Illegal invocation');
      return this._zwReaderRelease.apply(this, arguments);
    });
  })();

  // ── ReadableStreamBYOBReader ──
  function ReadableStreamBYOBReader(stream) {
    if (!(this instanceof ReadableStreamBYOBReader)) {
      throw new TypeError("Failed to construct 'ReadableStreamBYOBReader': Please use the 'new' operator.");
    }
    if (!stream || stream._zwRsBrand !== true) {
      throw new TypeError("Failed to construct 'ReadableStreamBYOBReader': parameter 1 is not of type 'ReadableStream'.");
    }
    if (stream._zwIsByteStream !== true) {
      throw new TypeError("Failed to construct 'ReadableStreamBYOBReader': stream is not a byte stream.");
    }
    return stream.getReader({ mode: 'byob' });
  }
  globalThis.ReadableStreamBYOBReader = ReadableStreamBYOBReader;
  _zwFinish(ReadableStreamBYOBReader, 'ReadableStreamBYOBReader', 1);
  (function () {
    var p = ReadableStreamBYOBReader.prototype;
    _zwGet(p, 'closed', function () {
      if (!this || !_zwHas(this, '_zwReaderClosed')) return Promise.reject(new TypeError('Illegal invocation'));
      return this._zwReaderClosed;
    });
    _zwOp(p, 'read', 1, function (view) {
      if (!this || typeof this._zwByobRead !== 'function') return Promise.reject(new TypeError('Illegal invocation'));
      if (arguments.length < 1) return Promise.reject(new TypeError('1 argument required'));
      return this._zwByobRead(view, arguments[1]);
    });
    _zwOp(p, 'cancel', 0, function () {
      if (!this || typeof this._zwReaderCancel !== 'function') return Promise.reject(new TypeError('Illegal invocation'));
      return this._zwReaderCancel.apply(this, arguments);
    });
    _zwOp(p, 'releaseLock', 0, function () {
      if (!this || typeof this._zwReaderRelease !== 'function') throw new TypeError('Illegal invocation');
      return this._zwReaderRelease.apply(this, arguments);
    });
  })();

  // ── ReadableStreamDefaultController / ReadableByteStreamController ──
  function ReadableStreamDefaultController() { throw new TypeError('Illegal constructor'); }
  globalThis.ReadableStreamDefaultController = ReadableStreamDefaultController;
  _zwFinish(ReadableStreamDefaultController, 'ReadableStreamDefaultController', 0);
  (function () {
    var p = ReadableStreamDefaultController.prototype;
    _zwGet(p, 'desiredSize', function () {
      if (!this || typeof this._zwCtlDesiredSize !== 'function') throw new TypeError('Illegal invocation');
      return this._zwCtlDesiredSize.call(this);
    });
    _zwOp(p, 'enqueue', 0, function (chunk) {
      if (!this || typeof this._zwCtlEnqueue !== 'function') throw new TypeError('Illegal invocation');
      return this._zwCtlEnqueue(chunk);
    });
    _zwOp(p, 'close', 0, function () {
      if (!this || typeof this._zwCtlClose !== 'function') throw new TypeError('Illegal invocation');
      return this._zwCtlClose.call(this);
    });
    _zwOp(p, 'error', 0, function (e) {
      if (!this || typeof this._zwCtlError !== 'function') throw new TypeError('Illegal invocation');
      return this._zwCtlError(e);
    });
  })();

  function ReadableByteStreamController() { throw new TypeError('Illegal constructor'); }
  globalThis.ReadableByteStreamController = ReadableByteStreamController;
  _zwFinish(ReadableByteStreamController, 'ReadableByteStreamController', 0);
  (function () {
    var p = ReadableByteStreamController.prototype;
    _zwGet(p, 'byobRequest', function () {
      if (!this || typeof this._zwCtlByobRequest !== 'function') throw new TypeError('Illegal invocation');
      return this._zwCtlByobRequest.call(this);
    });
    _zwGet(p, 'desiredSize', function () {
      if (!this || typeof this._zwCtlDesiredSize !== 'function') throw new TypeError('Illegal invocation');
      return this._zwCtlDesiredSize.call(this);
    });
    _zwOp(p, 'enqueue', 1, function (chunk) {
      if (!this || typeof this._zwCtlEnqueue !== 'function') throw new TypeError('Illegal invocation');
      if (arguments.length < 1) throw new TypeError('1 argument required');
      return this._zwCtlEnqueue(chunk);
    });
    _zwOp(p, 'close', 0, function () {
      if (!this || typeof this._zwCtlClose !== 'function') throw new TypeError('Illegal invocation');
      return this._zwCtlClose.call(this);
    });
    _zwOp(p, 'error', 0, function (e) {
      if (!this || typeof this._zwCtlError !== 'function') throw new TypeError('Illegal invocation');
      return this._zwCtlError(e);
    });
  })();

  // ── ReadableStreamBYOBRequest ──
  function ReadableStreamBYOBRequest() { throw new TypeError('Illegal constructor'); }
  globalThis.ReadableStreamBYOBRequest = ReadableStreamBYOBRequest;
  _zwFinish(ReadableStreamBYOBRequest, 'ReadableStreamBYOBRequest', 0);
  (function () {
    var p = ReadableStreamBYOBRequest.prototype;
    _zwGet(p, 'view', function () {
      if (!this || typeof this._zwByobGetView !== 'function') throw new TypeError('Illegal invocation');
      return this._zwByobGetView.call(this);
    });
    _zwOp(p, 'respond', 1, function (bytesWritten) {
      if (!this || typeof this._zwByobRespond !== 'function') throw new TypeError('Illegal invocation');
      if (arguments.length < 1) throw new TypeError('1 argument required');
      return this._zwByobRespond.call(this, bytesWritten);
    });
    _zwOp(p, 'respondWithNewView', 1, function (view) {
      if (!this || typeof this._zwByobRespondWithNewView !== 'function') throw new TypeError('Illegal invocation');
      if (arguments.length < 1) throw new TypeError('1 argument required');
      return this._zwByobRespondWithNewView.call(this, view);
    });
  })();

  // ── WritableStream ──
  var WS = globalThis.WritableStream;
  if (typeof WS === 'function') {
    _zwFinish(WS, 'WritableStream', 0);
    var wp = WS.prototype;
    _zwGet(wp, 'locked', function () {
      if (!this || this._zwWsBrand !== true) throw new TypeError('Illegal invocation');
      return this._locked;
    });
    _zwOp(wp, 'abort', 0, function () {
      if (!this || this._zwWsBrand !== true || typeof this._zwAbortImpl !== 'function') {
        return Promise.reject(new TypeError('Illegal invocation'));
      }
      return this._zwAbortImpl.apply(this, arguments);
    });
    _zwOp(wp, 'close', 0, function () {
      if (!this || this._zwWsBrand !== true || typeof this._zwCloseImpl !== 'function') {
        return Promise.reject(new TypeError('Illegal invocation'));
      }
      return this._zwCloseImpl.apply(this, arguments);
    });
    _zwOp(wp, 'getWriter', 0, function () {
      if (!this || this._zwWsBrand !== true || typeof this._zwGetWriterImpl !== 'function') throw new TypeError('Illegal invocation');
      return this._zwGetWriterImpl.apply(this, arguments);
    });
  }

  // ── WritableStreamDefaultWriter ──
  function WritableStreamDefaultWriter(stream) {
    if (!(this instanceof WritableStreamDefaultWriter)) {
      throw new TypeError("Failed to construct 'WritableStreamDefaultWriter': Please use the 'new' operator.");
    }
    if (!stream || stream._zwWsBrand !== true) {
      throw new TypeError("Failed to construct 'WritableStreamDefaultWriter': parameter 1 is not of type 'WritableStream'.");
    }
    return stream.getWriter();
  }
  globalThis.WritableStreamDefaultWriter = WritableStreamDefaultWriter;
  _zwFinish(WritableStreamDefaultWriter, 'WritableStreamDefaultWriter', 1);
  (function () {
    var p = WritableStreamDefaultWriter.prototype;
    _zwGet(p, 'closed', function () {
      if (!this || !_zwHas(this, '_zwWriterImpl')) return Promise.reject(new TypeError('Illegal invocation'));
      return this._zwWriterImpl.closed;
    });
    _zwGet(p, 'desiredSize', function () {
      if (!this || !_zwHas(this, '_zwWriterImpl')) throw new TypeError('Illegal invocation');
      return this._zwWriterImpl.desiredSize;
    });
    _zwGet(p, 'ready', function () {
      if (!this || !_zwHas(this, '_zwWriterImpl')) return Promise.reject(new TypeError('Illegal invocation'));
      return this._zwWriterImpl.ready;
    });
    _zwOp(p, 'abort', 0, function () {
      if (!this || !_zwHas(this, '_zwWriterImpl')) return Promise.reject(new TypeError('Illegal invocation'));
      return this._zwWriterImpl.abort.apply(this._zwWriterImpl, arguments);
    });
    _zwOp(p, 'close', 0, function () {
      if (!this || !_zwHas(this, '_zwWriterImpl')) return Promise.reject(new TypeError('Illegal invocation'));
      return this._zwWriterImpl.close.apply(this._zwWriterImpl, arguments);
    });
    _zwOp(p, 'releaseLock', 0, function () {
      if (!this || !_zwHas(this, '_zwWriterImpl')) throw new TypeError('Illegal invocation');
      return this._zwWriterImpl.releaseLock.apply(this._zwWriterImpl, arguments);
    });
    _zwOp(p, 'write', 0, function () {
      if (!this || !_zwHas(this, '_zwWriterImpl')) return Promise.reject(new TypeError('Illegal invocation'));
      return this._zwWriterImpl.write.apply(this._zwWriterImpl, arguments);
    });
  })();

  // ── WritableStreamDefaultController ──
  function WritableStreamDefaultController() { throw new TypeError('Illegal constructor'); }
  globalThis.WritableStreamDefaultController = WritableStreamDefaultController;
  _zwFinish(WritableStreamDefaultController, 'WritableStreamDefaultController', 0);
  (function () {
    var p = WritableStreamDefaultController.prototype;
    _zwGet(p, 'signal', function () {
      if (!this || !_zwHas(this, '_zwWsCtlSignal')) throw new TypeError('Illegal invocation');
      return this._zwWsCtlSignal;
    });
    _zwOp(p, 'error', 0, function (e) {
      if (!this || typeof this._zwWsCtlError !== 'function') throw new TypeError('Illegal invocation');
      return this._zwWsCtlError(e);
    });
  })();

  // ── TransformStream / TransformStreamDefaultController ──
  var TS = globalThis.TransformStream;
  if (typeof TS === 'function') {
    _zwFinish(TS, 'TransformStream', 0);
    var tp = TS.prototype;
    var _tsGetReadable = function () {
      if (!this || this._zwTsBrand !== true) throw new TypeError('Illegal invocation');
      return this._zwReadable;
    };
    var _tsGetWritable = function () {
      if (!this || this._zwTsBrand !== true) throw new TypeError('Illegal invocation');
      return this._zwWritable;
    };
    try { Object.defineProperty(_tsGetReadable, 'name', { value: 'get readable', configurable: true }); } catch (_eTsn1) {}
    try { Object.defineProperty(_tsGetWritable, 'name', { value: 'get writable', configurable: true }); } catch (_eTsn2) {}
    Object.defineProperty(tp, 'readable', {
      get: _tsGetReadable,
      set: undefined,
      enumerable: true, configurable: true
    });
    Object.defineProperty(tp, 'writable', {
      get: _tsGetWritable,
      set: undefined,
      enumerable: true, configurable: true
    });
  }

  function TransformStreamDefaultController() { throw new TypeError('Illegal constructor'); }
  globalThis.TransformStreamDefaultController = TransformStreamDefaultController;
  _zwFinish(TransformStreamDefaultController, 'TransformStreamDefaultController', 0);
  (function () {
    var p = TransformStreamDefaultController.prototype;
    _zwGet(p, 'desiredSize', function () {
      if (!this || typeof this._zwTsCtlDesiredSize !== 'function') throw new TypeError('Illegal invocation');
      return this._zwTsCtlDesiredSize.call(this);
    });
    _zwOp(p, 'enqueue', 0, function (chunk) {
      if (!this || !_zwHas(this, '_zwTsCtlImpl')) throw new TypeError('Illegal invocation');
      return this._zwTsCtlImpl.enqueue(chunk);
    });
    _zwOp(p, 'error', 0, function (e) {
      if (!this || !_zwHas(this, '_zwTsCtlImpl')) throw new TypeError('Illegal invocation');
      return this._zwTsCtlImpl.error(e);
    });
    _zwOp(p, 'terminate', 0, function () {
      if (!this || !_zwHas(this, '_zwTsCtlImpl')) throw new TypeError('Illegal invocation');
      return this._zwTsCtlImpl.terminate();
    });
    _zwOp(p, 'close', 0, function () {
      if (!this || !_zwHas(this, '_zwTsCtlImpl')) throw new TypeError('Illegal invocation');
      return this._zwTsCtlImpl.close();
    });
  })();

  // ── CountQueuingStrategy / ByteLengthQueuingStrategy ──
  ['CountQueuingStrategy', 'ByteLengthQueuingStrategy'].forEach(function (nm) {
    var C = globalThis[nm];
    if (typeof C !== 'function') return;
    var p = C.prototype;
    _zwGet(p, 'highWaterMark', function () {
      if (!this || !_zwHas(this, '_zwHighWaterMark')) throw new TypeError('Illegal invocation');
      return this._zwHighWaterMark;
    });
    _zwGet(p, 'size', function () {
      if (!this || !_zwHas(this, '_zwSize')) throw new TypeError('Illegal invocation');
      return this._zwSize;
    });
  });
})();
