// part35-webcodecs-core.js — W3C WebCodecs API core data types & helpers
// Spec: https://www.w3.org/TR/webcodecs/
//
// Provides:
//   - Shared WebIDL / buffer / transfer / DOMException helpers (__zwWebCodecsInternal)
//   - VideoColorSpace
//   - EncodedAudioChunk
//   - EncodedVideoChunk
//   - AudioData (all 8 PCM sample formats + format conversion + clone/close/transfer)

(function () {
  'use strict';
  if (globalThis.__zwWebCodecsInternal) return;

  function _domErr(msg, name) {
    if (typeof globalThis.DOMException === 'function') {
      return new globalThis.DOMException(String(msg || ''), String(name || 'Error'));
    }
    var e = new Error(String(msg || ''));
    e.name = String(name || 'Error');
    return e;
  }

  function _defineGetter(proto, name, fn) {
    try { Object.defineProperty(fn, 'name', { value: 'get ' + name, configurable: true }); } catch (_e) {}
    Object.defineProperty(proto, name, {
      get: fn,
      enumerable: true,
      configurable: true
    });
  }

  function _defineGlobal(name, ctor) {
    Object.defineProperty(globalThis, name, {
      value: ctor,
      writable: true,
      enumerable: false,
      configurable: true
    });
  }

  function _defineProp(proto, name, fn, lengthOverride) {
    if (typeof lengthOverride === 'number') {
      try {
        Object.defineProperty(fn, 'length', { value: lengthOverride, configurable: true });
      } catch (_e) {}
    }
    Object.defineProperty(proto, name, {
      value: fn,
      writable: true,
      enumerable: true,
      configurable: true
    });
  }

  function _sealInterface(ctor, name, parentProto, parentCtor) {
    if (parentProto) {
      Object.setPrototypeOf(ctor.prototype, parentProto);
    }
    if (parentCtor) {
      Object.setPrototypeOf(ctor, parentCtor);
    }
    Object.defineProperty(ctor, 'prototype', {
      value: ctor.prototype,
      writable: false,
      enumerable: false,
      configurable: false
    });
    if (typeof Symbol === 'function' && Symbol.toStringTag) {
      Object.defineProperty(ctor.prototype, Symbol.toStringTag, {
        value: name,
        writable: false,
        enumerable: false,
        configurable: true
      });
    }
  }

  // WebIDL [EnforceRange] unsigned long (0 .. 0xFFFFFFFF)
  function _enforceU32(val, label) {
    var n = Number(val);
    if (!Number.isFinite(n)) {
      throw new TypeError((label || 'Value') + ' must be finite');
    }
    var t = Math.trunc(n);
    if (t === 0) t = 0; // normalize -0
    if (t < 0 || t > 0xFFFFFFFF) {
      throw new TypeError((label || 'Value') + ' is out of unsigned long range');
    }
    return t;
  }

  // WebIDL [EnforceRange] long long (-2^53+1 .. 2^53-1 in JS double precision)
  function _enforceI64(val, label) {
    var n = Number(val);
    if (!Number.isFinite(n)) {
      throw new TypeError((label || 'Value') + ' must be finite');
    }
    var t = Math.trunc(n);
    if (t === 0) t = 0;
    if (t < -9007199254740991 || t > 9007199254740991) {
      throw new TypeError((label || 'Value') + ' is out of long long range');
    }
    return t;
  }

  // WebIDL [EnforceRange] unsigned long long (0 .. 2^53-1 in JS double precision)
  function _enforceU64(val, label) {
    var n = Number(val);
    if (!Number.isFinite(n)) {
      throw new TypeError((label || 'Value') + ' must be finite');
    }
    var t = Math.trunc(n);
    if (t === 0) t = 0;
    if (t < 0 || t > 9007199254740991) {
      throw new TypeError((label || 'Value') + ' is out of unsigned long long range');
    }
    return t;
  }

  function _isArrayBuffer(v) {
    if (!v || typeof v !== 'object') return false;
    if (v instanceof ArrayBuffer) return true;
    try {
      Object.getOwnPropertyDescriptor(ArrayBuffer.prototype, 'byteLength').get.call(v);
      return true;
    } catch (_e) {
      return false;
    }
  }

  function _isSharedArrayBuffer(v) {
    if (typeof SharedArrayBuffer !== 'function' || !v || typeof v !== 'object') return false;
    if (v instanceof SharedArrayBuffer) return true;
    try {
      Object.getOwnPropertyDescriptor(SharedArrayBuffer.prototype, 'byteLength').get.call(v);
      return true;
    } catch (_e) {
      return false;
    }
  }

  function _isDetachedBuffer(buf) {
    if (!buf || typeof buf !== 'object') return true;
    if (_isSharedArrayBuffer(buf)) return false;
    if (typeof buf.detached === 'boolean') return buf.detached;
    if (buf.__zwDetached) return true;
    try {
      // Zero-length slice check or byteLength
      if (buf.byteLength === 0) {
        try { new Uint8Array(buf); } catch (_e2) { return true; }
      }
      return false;
    } catch (_e) {
      return true;
    }
  }

  function _detachArrayBuffer(buf) {
    if (!_isArrayBuffer(buf)) return;
    if (_isDetachedBuffer(buf)) return;
    try {
      if (typeof buf.transfer === 'function') {
        buf.transfer();
        return;
      }
      if (typeof structuredClone === 'function') {
        structuredClone(buf, { transfer: [buf] });
        return;
      }
    } catch (_e) {}
    try { buf.__zwDetached = true; } catch (_e2) {}
  }

  // Extract { buffer, byteOffset, byteLength, view, isShared } from AllowSharedBufferSource.
  // Rejects non-BufferSource or detached buffers with TypeError.
  function _getBufferView(src, label, allowShared) {
    if (allowShared === undefined) allowShared = true;
    if (!src || typeof src !== 'object') {
      throw new TypeError((label || 'BufferSource') + ' is not a BufferSource');
    }
    if (_isArrayBuffer(src)) {
      if (_isDetachedBuffer(src)) {
        throw new TypeError((label || 'ArrayBuffer') + ' is detached');
      }
      return {
        buffer: src,
        byteOffset: 0,
        byteLength: src.byteLength,
        view: new Uint8Array(src, 0, src.byteLength),
        isShared: false
      };
    }
    if (_isSharedArrayBuffer(src)) {
      if (!allowShared) {
        throw new TypeError((label || 'BufferSource') + ' cannot be a SharedArrayBuffer');
      }
      return {
        buffer: src,
        byteOffset: 0,
        byteLength: src.byteLength,
        view: new Uint8Array(src, 0, src.byteLength),
        isShared: true
      };
    }
    if (ArrayBuffer.isView(src)) {
      var buf = src.buffer;
      var shared = _isSharedArrayBuffer(buf);
      if (shared && !allowShared) {
        throw new TypeError((label || 'BufferSource') + ' cannot be backed by SharedArrayBuffer');
      }
      if (!shared && _isDetachedBuffer(buf)) {
        throw new TypeError((label || 'ArrayBufferView') + ' is backed by a detached buffer');
      }
      return {
        buffer: buf,
        byteOffset: src.byteOffset,
        byteLength: src.byteLength,
        view: new Uint8Array(buf, src.byteOffset, src.byteLength),
        isShared: shared
      };
    }
    throw new TypeError((label || 'BufferSource') + ' is not an ArrayBuffer or ArrayBufferView');
  }

  // Validate WebCodecs `transfer` sequence<ArrayBuffer> per spec:
  // https://www.w3.org/TR/webcodecs/#validate-transfer-list
  function _validateTransferList(transfer) {
    if (transfer === undefined || transfer === null) return [];
    if (typeof transfer !== 'object' || typeof transfer[Symbol.iterator] !== 'function') {
      throw new TypeError('transfer must be an iterable sequence of ArrayBuffer');
    }
    var arr = Array.from(transfer);
    var seen = new Set();
    for (var i = 0; i < arr.length; i++) {
      var b = arr[i];
      if (!_isArrayBuffer(b)) {
        throw new TypeError('transfer list elements must be ArrayBuffer instances');
      }
      if (_isDetachedBuffer(b)) {
        throw _domErr('Cannot transfer a detached ArrayBuffer', 'DataCloneError');
      }
      if (seen.has(b)) {
        throw _domErr('Duplicate ArrayBuffer in transfer list', 'DataCloneError');
      }
      seen.add(b);
    }
    return arr;
  }

  // Copy bytes from buffer source, then detach all ArrayBuffers in `transferList`.
  function _acquireBytes(bufInfo, transferList) {
    var out = new Uint8Array(bufInfo.byteLength);
    out.set(bufInfo.view);
    for (var i = 0; i < transferList.length; i++) {
      _detachArrayBuffer(transferList[i]);
    }
    return out;
  }

  function _makeDOMRectReadOnly(x, y, w, h) {
    if (typeof globalThis.DOMRectReadOnly === 'function') {
      return new globalThis.DOMRectReadOnly(x, y, w, h);
    }
    return {
      x: x, y: y, width: w, height: h,
      top: y, left: x, right: x + w, bottom: y + h
    };
  }

  // ===== VideoColorSpace =====
  // https://www.w3.org/TR/webcodecs/#videocolorspace-interface
  var VALID_PRIMARIES = { bt709: 1, bt470bg: 1, smpte170m: 1, bt2020: 1, smpte432: 1 };
  var VALID_TRANSFER = { bt709: 1, smpte170m: 1, 'iec61966-2-1': 1, linear: 1, pq: 1, hlg: 1 };
  var VALID_MATRIX = { rgb: 1, bt709: 1, bt470bg: 1, smpte170m: 1, 'bt2020-ncl': 1 };

  function _validateColorSpaceInit(init) {
    if (init === undefined || init === null) {
      return { primaries: null, transfer: null, matrix: null, fullRange: null };
    }
    if (typeof init !== 'object') {
      throw new TypeError('VideoColorSpaceInit must be a dictionary');
    }
    var primaries = null;
    if (init.primaries !== undefined && init.primaries !== null) {
      var p = String(init.primaries);
      if (!VALID_PRIMARIES[p]) throw new TypeError("Invalid VideoColorPrimaries: '" + p + "'");
      primaries = p;
    }
    var transfer = null;
    if (init.transfer !== undefined && init.transfer !== null) {
      var t = String(init.transfer);
      if (!VALID_TRANSFER[t]) throw new TypeError("Invalid VideoTransferCharacteristics: '" + t + "'");
      transfer = t;
    }
    var matrix = null;
    if (init.matrix !== undefined && init.matrix !== null) {
      var m = String(init.matrix);
      if (!VALID_MATRIX[m]) throw new TypeError("Invalid VideoMatrixCoefficients: '" + m + "'");
      matrix = m;
    }
    var fullRange = null;
    if (init.fullRange !== undefined && init.fullRange !== null) {
      fullRange = Boolean(init.fullRange);
    }
    return { primaries: primaries, transfer: transfer, matrix: matrix, fullRange: fullRange };
  }

  function VideoColorSpace() {
    var init = arguments[0];
    if (!(this instanceof VideoColorSpace)) {
      throw new TypeError("Failed to construct 'VideoColorSpace': Please use the 'new' operator");
    }
    var parsed = _validateColorSpaceInit(init);
    this._primaries = parsed.primaries;
    this._transfer = parsed.transfer;
    this._matrix = parsed.matrix;
    this._fullRange = parsed.fullRange;
  }

  _defineGetter(VideoColorSpace.prototype, 'primaries', function primaries() {
    if (!(this instanceof VideoColorSpace)) throw new TypeError('Illegal invocation');
    return this._primaries;
  });
  _defineGetter(VideoColorSpace.prototype, 'transfer', function transfer() {
    if (!(this instanceof VideoColorSpace)) throw new TypeError('Illegal invocation');
    return this._transfer;
  });
  _defineGetter(VideoColorSpace.prototype, 'matrix', function matrix() {
    if (!(this instanceof VideoColorSpace)) throw new TypeError('Illegal invocation');
    return this._matrix;
  });
  _defineGetter(VideoColorSpace.prototype, 'fullRange', function fullRange() {
    if (!(this instanceof VideoColorSpace)) throw new TypeError('Illegal invocation');
    return this._fullRange;
  });
  _defineProp(VideoColorSpace.prototype, 'toJSON', function toJSON() {
    if (!(this instanceof VideoColorSpace)) throw new TypeError('Illegal invocation');
    return {
      primaries: this._primaries,
      transfer: this._transfer,
      matrix: this._matrix,
      fullRange: this._fullRange
    };
  }, 0);
  _sealInterface(VideoColorSpace, 'VideoColorSpace');

  // ===== EncodedAudioChunk & EncodedVideoChunk =====
  // https://www.w3.org/TR/webcodecs/#encodedaudiochunk-interface
  // https://www.w3.org/TR/webcodecs/#encodedvideochunk-interface
  function _initEncodedChunk(self, kind, init) {
    if (!init || typeof init !== 'object') {
      throw new TypeError("Failed to construct '" + kind + "': init dictionary is required");
    }
    if (init.type === undefined) {
      throw new TypeError("Failed to construct '" + kind + "': type is required");
    }
    var type = String(init.type);
    if (type !== 'key' && type !== 'delta') {
      throw new TypeError("Failed to construct '" + kind + "': invalid type '" + type + "'");
    }
    if (init.timestamp === undefined) {
      throw new TypeError("Failed to construct '" + kind + "': timestamp is required");
    }
    var ts = _enforceI64(init.timestamp, 'timestamp');
    var dur = null;
    if (init.duration !== undefined) {
      dur = _enforceU64(init.duration, 'duration');
    }
    if (init.data === undefined) {
      throw new TypeError("Failed to construct '" + kind + "': data is required");
    }
    var transferList = _validateTransferList(init.transfer);
    var bufInfo = _getBufferView(init.data, 'data', true);
    var bytes = _acquireBytes(bufInfo, transferList);
    self._type = type;
    self._timestamp = ts;
    self._duration = dur;
    self._data = bytes;
    self._internalMeta = init.__zwMeta || null;
  }

  function EncodedAudioChunk(init) {
    if (!(this instanceof EncodedAudioChunk)) {
      throw new TypeError("Failed to construct 'EncodedAudioChunk': Please use the 'new' operator");
    }
    if (arguments.length < 1) {
      throw new TypeError("Failed to construct 'EncodedAudioChunk': 1 argument required");
    }
    _initEncodedChunk(this, 'EncodedAudioChunk', init);
  }
  _defineGetter(EncodedAudioChunk.prototype, 'type', function type() {
    if (!(this instanceof EncodedAudioChunk)) throw new TypeError('Illegal invocation');
    return this._type;
  });
  _defineGetter(EncodedAudioChunk.prototype, 'timestamp', function timestamp() {
    if (!(this instanceof EncodedAudioChunk)) throw new TypeError('Illegal invocation');
    return this._timestamp;
  });
  _defineGetter(EncodedAudioChunk.prototype, 'duration', function duration() {
    if (!(this instanceof EncodedAudioChunk)) throw new TypeError('Illegal invocation');
    return this._duration;
  });
  _defineGetter(EncodedAudioChunk.prototype, 'byteLength', function byteLength() {
    if (!(this instanceof EncodedAudioChunk)) throw new TypeError('Illegal invocation');
    return this._data.byteLength;
  });
  _defineProp(EncodedAudioChunk.prototype, 'copyTo', function copyTo(destination) {
    if (!(this instanceof EncodedAudioChunk)) throw new TypeError('Illegal invocation');
    if (arguments.length < 1) throw new TypeError("Failed to execute 'copyTo': 1 argument required");
    var dest = _getBufferView(destination, 'destination', true);
    if (dest.byteLength < this._data.byteLength) {
      throw new TypeError('Destination buffer is too small');
    }
    dest.view.set(this._data, 0);
  }, 1);
  EncodedAudioChunk.prototype._zwWebCodecsClone = function () {
    var init = {
      type: this._type,
      timestamp: this._timestamp,
      data: new Uint8Array(this._data),
      __zwMeta: this._internalMeta
    };
    if (this._duration !== null) init.duration = this._duration;
    return new EncodedAudioChunk(init);
  };
  _sealInterface(EncodedAudioChunk, 'EncodedAudioChunk');

  function EncodedVideoChunk(init) {
    if (!(this instanceof EncodedVideoChunk)) {
      throw new TypeError("Failed to construct 'EncodedVideoChunk': Please use the 'new' operator");
    }
    if (arguments.length < 1) {
      throw new TypeError("Failed to construct 'EncodedVideoChunk': 1 argument required");
    }
    _initEncodedChunk(this, 'EncodedVideoChunk', init);
  }
  _defineGetter(EncodedVideoChunk.prototype, 'type', function type() {
    if (!(this instanceof EncodedVideoChunk)) throw new TypeError('Illegal invocation');
    return this._type;
  });
  _defineGetter(EncodedVideoChunk.prototype, 'timestamp', function timestamp() {
    if (!(this instanceof EncodedVideoChunk)) throw new TypeError('Illegal invocation');
    return this._timestamp;
  });
  _defineGetter(EncodedVideoChunk.prototype, 'duration', function duration() {
    if (!(this instanceof EncodedVideoChunk)) throw new TypeError('Illegal invocation');
    return this._duration;
  });
  _defineGetter(EncodedVideoChunk.prototype, 'byteLength', function byteLength() {
    if (!(this instanceof EncodedVideoChunk)) throw new TypeError('Illegal invocation');
    return this._data.byteLength;
  });
  _defineProp(EncodedVideoChunk.prototype, 'copyTo', function copyTo(destination) {
    if (!(this instanceof EncodedVideoChunk)) throw new TypeError('Illegal invocation');
    if (arguments.length < 1) throw new TypeError("Failed to execute 'copyTo': 1 argument required");
    var dest = _getBufferView(destination, 'destination', true);
    if (dest.byteLength < this._data.byteLength) {
      throw new TypeError('Destination buffer is too small');
    }
    dest.view.set(this._data, 0);
  }, 1);
  EncodedVideoChunk.prototype._zwWebCodecsClone = function () {
    var init = {
      type: this._type,
      timestamp: this._timestamp,
      data: new Uint8Array(this._data),
      __zwMeta: this._internalMeta
    };
    if (this._duration !== null) init.duration = this._duration;
    return new EncodedVideoChunk(init);
  };
  _sealInterface(EncodedVideoChunk, 'EncodedVideoChunk');

  // ===== AudioData =====
  // https://www.w3.org/TR/webcodecs/#audiodata-interface
  var AUDIO_FORMATS = {
    'u8':         { bps: 1, planar: false, kind: 'u8' },
    's16':        { bps: 2, planar: false, kind: 's16' },
    's32':        { bps: 4, planar: false, kind: 's32' },
    'f32':        { bps: 4, planar: false, kind: 'f32' },
    'u8-planar':  { bps: 1, planar: true,  kind: 'u8' },
    's16-planar': { bps: 2, planar: true,  kind: 's16' },
    's32-planar': { bps: 4, planar: true,  kind: 's32' },
    'f32-planar': { bps: 4, planar: true,  kind: 'f32' }
  };

  function _readSampleAsF32(dv, byteOffset, kind) {
    if (kind === 'f32') return dv.getFloat32(byteOffset, true);
    if (kind === 'u8') return (dv.getUint8(byteOffset) - 128) / 128;
    if (kind === 's16') return dv.getInt16(byteOffset, true) / 32768;
    // s32
    return dv.getInt32(byteOffset, true) / 2147483648;
  }

  function _writeSampleFromF32(dv, byteOffset, kind, f) {
    if (kind === 'f32') {
      dv.setFloat32(byteOffset, f, true);
      return;
    }
    if (Number.isNaN(f)) f = 0;
    if (f < -1) f = -1;
    else if (f > 1) f = 1;
    if (kind === 'u8') {
      var u = Math.floor(f * 128 + 128);
      if (u < 0) u = 0; else if (u > 255) u = 255;
      dv.setUint8(byteOffset, u);
    } else if (kind === 's16') {
      var s16 = f >= 1 ? 32767 : Math.trunc(f * 32768);
      if (s16 < -32768) s16 = -32768; else if (s16 > 32767) s16 = 32767;
      dv.setInt16(byteOffset, s16, true);
    } else {
      var s32 = f >= 1 ? 2147483647 : Math.trunc(f * 2147483648);
      if (s32 < -2147483648) s32 = -2147483648; else if (s32 > 2147483647) s32 = 2147483647;
      dv.setInt32(byteOffset, s32, true);
    }
  }

  function AudioData(init) {
    if (!(this instanceof AudioData)) {
      throw new TypeError("Failed to construct 'AudioData': Please use the 'new' operator");
    }
    if (arguments.length < 1 || !init || typeof init !== 'object') {
      throw new TypeError("Failed to construct 'AudioData': init dictionary is required");
    }
    if (init.format === undefined) throw new TypeError("AudioData: format is required");
    var fmt = String(init.format);
    var fmtInfo = AUDIO_FORMATS[fmt];
    if (!fmtInfo) throw new TypeError("AudioData: invalid format '" + fmt + "'");

    if (init.sampleRate === undefined) throw new TypeError("AudioData: sampleRate is required");
    var sr = Math.fround(Number(init.sampleRate));
    if (!Number.isFinite(sr) || sr <= 0) {
      throw new TypeError('AudioData: sampleRate must be a positive finite float');
    }
    if (init.numberOfFrames === undefined) throw new TypeError("AudioData: numberOfFrames is required");
    var nFrames = _enforceU32(init.numberOfFrames, 'numberOfFrames');
    if (nFrames === 0) throw new TypeError('AudioData: numberOfFrames must be > 0');

    if (init.numberOfChannels === undefined) throw new TypeError("AudioData: numberOfChannels is required");
    var nCh = _enforceU32(init.numberOfChannels, 'numberOfChannels');
    if (nCh === 0) throw new TypeError('AudioData: numberOfChannels must be > 0');

    if (init.timestamp === undefined) throw new TypeError("AudioData: timestamp is required");
    var ts = _enforceI64(init.timestamp, 'timestamp');

    if (init.data === undefined) throw new TypeError("AudioData: data is required");
    var transferList = _validateTransferList(init.transfer);
    var bufInfo = _getBufferView(init.data, 'data', true);

    var requiredBytes = nFrames * nCh * fmtInfo.bps;
    if (requiredBytes > 0x7FFFFFFF || !Number.isSafeInteger(requiredBytes)) {
      throw new TypeError('AudioData: total byte size overflows');
    }
    if (bufInfo.byteLength < requiredBytes) {
      throw new TypeError('AudioData: data byteLength (' + bufInfo.byteLength + ') < required (' + requiredBytes + ')');
    }

    var raw = _acquireBytes(bufInfo, transferList);
    this._format = fmt;
    this._sampleRate = sr;
    this._numberOfFrames = nFrames;
    this._numberOfChannels = nCh;
    this._timestamp = ts;
    this._duration = Math.trunc((nFrames / sr) * 1000000);
    this._data = raw.byteLength === requiredBytes ? raw : raw.slice(0, requiredBytes);
    this._closed = false;
  }

  _defineGetter(AudioData.prototype, 'format', function format() {
    if (!(this instanceof AudioData)) throw new TypeError('Illegal invocation');
    return this._closed ? null : this._format;
  });
  _defineGetter(AudioData.prototype, 'sampleRate', function sampleRate() {
    if (!(this instanceof AudioData)) throw new TypeError('Illegal invocation');
    return this._closed ? 0 : this._sampleRate;
  });
  _defineGetter(AudioData.prototype, 'numberOfFrames', function numberOfFrames() {
    if (!(this instanceof AudioData)) throw new TypeError('Illegal invocation');
    return this._closed ? 0 : this._numberOfFrames;
  });
  _defineGetter(AudioData.prototype, 'numberOfChannels', function numberOfChannels() {
    if (!(this instanceof AudioData)) throw new TypeError('Illegal invocation');
    return this._closed ? 0 : this._numberOfChannels;
  });
  _defineGetter(AudioData.prototype, 'duration', function duration() {
    if (!(this instanceof AudioData)) throw new TypeError('Illegal invocation');
    return this._closed ? 0 : this._duration;
  });
  _defineGetter(AudioData.prototype, 'timestamp', function timestamp() {
    if (!(this instanceof AudioData)) throw new TypeError('Illegal invocation');
    return this._timestamp;
  });

  function _computeAudioCopyParams(self, options) {
    if (self._closed) {
      throw _domErr('AudioData is closed', 'InvalidStateError');
    }
    if (!options || typeof options !== 'object') {
      throw new TypeError('AudioDataCopyToOptions is required');
    }
    if (options.planeIndex === undefined) {
      throw new TypeError('AudioDataCopyToOptions.planeIndex is required');
    }
    var planeIndex = _enforceU32(options.planeIndex, 'planeIndex');
    var frameOffset = options.frameOffset === undefined ? 0 : _enforceU32(options.frameOffset, 'frameOffset');
    var destFormat = options.format === undefined ? self._format : String(options.format);
    var destInfo = AUDIO_FORMATS[destFormat];
    if (!destInfo) {
      throw new TypeError("Invalid AudioSampleFormat: '" + destFormat + "'");
    }
    var isPlanarDest = destInfo.planar;
    if (isPlanarDest) {
      if (planeIndex >= self._numberOfChannels) {
        throw new RangeError('planeIndex out of bounds');
      }
    } else {
      if (planeIndex !== 0) {
        throw new RangeError('planeIndex must be 0 for interleaved format');
      }
    }
    if (frameOffset >= self._numberOfFrames) {
      throw new RangeError('frameOffset >= numberOfFrames');
    }
    var avail = self._numberOfFrames - frameOffset;
    var copyFrames = options.frameCount === undefined ? avail : _enforceU32(options.frameCount, 'frameCount');
    if (copyFrames > avail) {
      throw new RangeError('frameCount exceeds remaining frames');
    }
    var elemCount = isPlanarDest ? copyFrames : copyFrames * self._numberOfChannels;
    var byteSize = elemCount * destInfo.bps;
    if (byteSize > 0xFFFFFFFF) {
      throw new TypeError('allocationSize exceeds unsigned long maximum');
    }
    return {
      planeIndex: planeIndex,
      frameOffset: frameOffset,
      copyFrames: copyFrames,
      destFormat: destFormat,
      destInfo: destInfo,
      byteSize: byteSize
    };
  }

  _defineProp(AudioData.prototype, 'allocationSize', function allocationSize(options) {
    if (!(this instanceof AudioData)) throw new TypeError('Illegal invocation');
    if (arguments.length < 1) throw new TypeError("Failed to execute 'allocationSize': 1 argument required");
    return _computeAudioCopyParams(this, options).byteSize;
  }, 1);

  _defineProp(AudioData.prototype, 'copyTo', function copyTo(destination, options) {
    if (!(this instanceof AudioData)) throw new TypeError('Illegal invocation');
    if (arguments.length < 2) throw new TypeError("Failed to execute 'copyTo': 2 arguments required");
    var p = _computeAudioCopyParams(this, options);
    var dest = _getBufferView(destination, 'destination', true);
    if (dest.byteLength < p.byteSize) {
      throw new RangeError('Destination buffer is too small');
    }
    if (p.copyFrames === 0) return;

    var srcInfo = AUDIO_FORMATS[this._format];
    var dstInfo = p.destInfo;
    var nFrames = this._numberOfFrames;
    var nCh = this._numberOfChannels;

    // Fast path: identical format & layout
    if (this._format === p.destFormat) {
      if (srcInfo.planar) {
        var srcStart = (p.planeIndex * nFrames + p.frameOffset) * srcInfo.bps;
        dest.view.set(this._data.subarray(srcStart, srcStart + p.byteSize), 0);
      } else {
        var srcStartI = p.frameOffset * nCh * srcInfo.bps;
        dest.view.set(this._data.subarray(srcStartI, srcStartI + p.byteSize), 0);
      }
      return;
    }

    var srcDv = new DataView(this._data.buffer, this._data.byteOffset, this._data.byteLength);
    var dstDv = new DataView(dest.buffer, dest.byteOffset, dest.byteLength);
    var f, c, sOff, dOff, val;

    if (dstInfo.planar) {
      // Output single channel p.planeIndex
      c = p.planeIndex;
      for (f = 0; f < p.copyFrames; f++) {
        var sf = p.frameOffset + f;
        sOff = srcInfo.planar
          ? (c * nFrames + sf) * srcInfo.bps
          : (sf * nCh + c) * srcInfo.bps;
        dOff = f * dstInfo.bps;
        val = _readSampleAsF32(srcDv, sOff, srcInfo.kind);
        _writeSampleFromF32(dstDv, dOff, dstInfo.kind, val);
      }
    } else {
      // Output interleaved all channels
      for (f = 0; f < p.copyFrames; f++) {
        var sf2 = p.frameOffset + f;
        for (c = 0; c < nCh; c++) {
          sOff = srcInfo.planar
            ? (c * nFrames + sf2) * srcInfo.bps
            : (sf2 * nCh + c) * srcInfo.bps;
          dOff = (f * nCh + c) * dstInfo.bps;
          val = _readSampleAsF32(srcDv, sOff, srcInfo.kind);
          _writeSampleFromF32(dstDv, dOff, dstInfo.kind, val);
        }
      }
    }
  }, 2);

  _defineProp(AudioData.prototype, 'clone', function clone() {
    if (!(this instanceof AudioData)) throw new TypeError('Illegal invocation');
    if (this._closed) throw _domErr('Cannot clone a closed AudioData', 'InvalidStateError');
    return new AudioData({
      format: this._format,
      sampleRate: this._sampleRate,
      numberOfFrames: this._numberOfFrames,
      numberOfChannels: this._numberOfChannels,
      timestamp: this._timestamp,
      data: new Uint8Array(this._data)
    });
  }, 0);

  _defineProp(AudioData.prototype, 'close', function close() {
    if (!(this instanceof AudioData)) throw new TypeError('Illegal invocation');
    this._closed = true;
    this._data = new Uint8Array(0);
  }, 0);

  AudioData.prototype._zwWebCodecsClone = function (isTransfer) {
    if (this._closed) {
      throw _domErr('Cannot clone or transfer a closed AudioData', 'DataCloneError');
    }
    var copy = this.clone();
    if (isTransfer) this.close();
    return copy;
  };

  _sealInterface(AudioData, 'AudioData');

  // Export globals (non-enumerable per WebIDL) & internal helpers
  _defineGlobal('VideoColorSpace', VideoColorSpace);
  _defineGlobal('EncodedAudioChunk', EncodedAudioChunk);
  _defineGlobal('EncodedVideoChunk', EncodedVideoChunk);
  _defineGlobal('AudioData', AudioData);

  globalThis.__zwWebCodecsInternal = {
    domErr: _domErr,
    defineGetter: _defineGetter,
    defineGlobal: _defineGlobal,
    defineProp: _defineProp,
    sealInterface: _sealInterface,
    enforceU32: _enforceU32,
    enforceI64: _enforceI64,
    enforceU64: _enforceU64,
    isArrayBuffer: _isArrayBuffer,
    isSharedArrayBuffer: _isSharedArrayBuffer,
    isDetachedBuffer: _isDetachedBuffer,
    detachArrayBuffer: _detachArrayBuffer,
    getBufferView: _getBufferView,
    validateTransferList: _validateTransferList,
    acquireBytes: _acquireBytes,
    makeDOMRectReadOnly: _makeDOMRectReadOnly,
    validateColorSpaceInit: _validateColorSpaceInit,
    AUDIO_FORMATS: AUDIO_FORMATS
  };
})();
