// part44-media-recorder.js — W3C MediaStream Recording (MediaRecorder / BlobEvent)
// IDL: https://w3c.github.io/mediacapture-record/#mediarecorder
//
// Virtual recorder: state machine, event ordering, bitrate bookkeeping, trusted
// BlobEvent chunks and track-ended / track-list-change auto-stop monitoring.

(function () {
  'use strict';
  if (typeof globalThis.MediaRecorder === 'function' && typeof globalThis.BlobEvent === 'function') return;
  if (typeof globalThis.EventTarget !== 'function' || typeof globalThis.MediaStream !== 'function') return;

  var EventTargetCtor = globalThis.EventTarget;
  var EventCtor = globalThis.Event;
  var DOMExceptionCtor = globalThis.DOMException;
  var BlobCtor = globalThis.Blob;
  var _mcBrand = {};

  function _domErr(msg, name) {
    if (typeof DOMExceptionCtor === 'function') return new DOMExceptionCtor(String(msg), String(name));
    var e = new Error(String(msg));
    e.name = String(name);
    return e;
  }
  function _typeErr(msg) { return new TypeError(String(msg)); }
  function _setFnMeta(fn, name, length) {
    if (name !== undefined) { try { Object.defineProperty(fn, 'name', { value: name, configurable: true }); } catch (_e1) {} }
    if (length !== undefined) { try { Object.defineProperty(fn, 'length', { value: length, configurable: true }); } catch (_e2) {} }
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
  function _defEventHandler(proto, propName, eventType, ctor) {
    var slot = '_zwOn_' + eventType;
    var getter = function () {
      if (!(this instanceof ctor)) throw _typeErr('Illegal invocation');
      var h = this[slot];
      return typeof h === 'function' ? h : null;
    };
    var setter = function (v) {
      if (!(this instanceof ctor)) throw _typeErr('Illegal invocation');
      this[slot] = typeof v === 'function' ? v : null;
    };
    _setFnMeta(getter, 'get ' + propName, 0);
    _setFnMeta(setter, 'set ' + propName, 1);
    Object.defineProperty(proto, propName, { get: getter, set: setter, enumerable: true, configurable: true });
  }
  function _seal(ctor, name, parentProto, parentCtor) {
    if (parentProto) { try { Object.setPrototypeOf(ctor.prototype, parentProto); } catch (_e1) {} }
    if (parentCtor) { try { Object.setPrototypeOf(ctor, parentCtor); } catch (_e2) {} }
    Object.defineProperty(ctor, 'prototype', { value: ctor.prototype, writable: false, enumerable: false, configurable: false });
    _setFnMeta(ctor, name, undefined);
    if (typeof Symbol === 'function' && Symbol.toStringTag) {
      Object.defineProperty(ctor.prototype, Symbol.toStringTag, { value: name, writable: false, enumerable: false, configurable: true });
    }
  }
  function _expose(name, ctor) {
    Object.defineProperty(globalThis, name, { value: ctor, writable: true, enumerable: false, configurable: true });
  }
  function _initEventTarget(obj) {
    try { EventTargetCtor.call(obj); } catch (_e) {}
    if (!obj._et_listeners) obj._et_listeners = {};
  }
  function _initEvent(obj, type, init) {
    try { EventCtor.call(obj, type, init); return; } catch (_e) {}
    obj.type = String(type);
    obj.bubbles = Boolean(init && init.bubbles);
    obj.cancelable = Boolean(init && init.cancelable);
  }
  function _makeTrusted(Ctor, type, init) {
    var ev = new Ctor(type, init);
    try {
      ev._zwTrustedV = true;
      ev._zwUaDispatch = true;
      Object.defineProperty(ev, 'isTrusted', { value: true, writable: true, configurable: true, enumerable: true });
    } catch (_eT) {}
    return ev;
  }
  function _fire(target, ev) {
    if (typeof target.dispatchEvent === 'function') {
      try { target.dispatchEvent(ev); } catch (_eD) {}
    } else {
      var h = target['_zwOn_' + ev.type];
      if (typeof h === 'function') { try { h.call(target, ev); } catch (_eH) {} }
    }
  }
  function _queue(task) {
    if (typeof setTimeout === 'function') setTimeout(task, 0);
    else Promise.resolve().then(task);
  }
  function _toULong(v) {
    var n = Number(v);
    if (!isFinite(n) || n === 0) return 0;
    n = Math.trunc(n) % 4294967296;
    if (n < 0) n += 4294967296;
    return n;
  }
  function _toUShort(v) { return _toULong(v) % 65536; }

  // ===== BlobEvent =====
  function BlobEvent(type, eventInitDict) {
    if (!(this instanceof BlobEvent)) {
      throw _typeErr("Failed to construct 'BlobEvent': Please use the 'new' operator, this DOM object constructor cannot be called as a function.");
    }
    if (arguments.length < 2) {
      throw _typeErr("Failed to construct 'BlobEvent': 2 arguments required, but only " + arguments.length + " present.");
    }
    if (eventInitDict === null || eventInitDict === undefined || typeof eventInitDict !== 'object') {
      throw _typeErr("Failed to construct 'BlobEvent': parameter 2 is not of type 'BlobEventInit'.");
    }
    var data = eventInitDict.data;
    if (!(data instanceof BlobCtor)) {
      throw _typeErr("Failed to construct 'BlobEvent': Failed to read the 'data' property from 'BlobEventInit': The provided value is not of type 'Blob'.");
    }
    var tc = eventInitDict.timecode === undefined ? NaN : Number(eventInitDict.timecode);
    _initEvent(this, String(type), eventInitDict);
    Object.defineProperty(this, '_zwBlobEvent', {
      value: { data: data, timecode: tc }, writable: false, enumerable: false, configurable: false
    });
  }
  _setFnMeta(BlobEvent, 'BlobEvent', 2);
  _defGetter(BlobEvent.prototype, 'data', function () {
    if (!this || !this._zwBlobEvent) throw _typeErr('Illegal invocation');
    return this._zwBlobEvent.data;
  });
  _defGetter(BlobEvent.prototype, 'timecode', function () {
    if (!this || !this._zwBlobEvent) throw _typeErr('Illegal invocation');
    return this._zwBlobEvent.timecode;
  });
  _seal(BlobEvent, 'BlobEvent', EventCtor ? EventCtor.prototype : Object.prototype, EventCtor);

  // ===== MIME support =====
  var CONTAINERS = {
    'audio/webm': 1, 'video/webm': 1, 'audio/mp4': 1, 'video/mp4': 1,
    'audio/ogg': 1, 'video/ogg': 1,
    'audio/matroska': 1, 'video/matroska': 1,
    'audio/x-matroska': 1, 'video/x-matroska': 1
  };
  var VIDEO_CODECS = {
    vp8: 1, vp9: 1, av1: 1, av01: 1, avc1: 1, avc3: 1, hvc1: 1, hev1: 1, theora: 1, h264: 1, h265: 1
  };
  var AUDIO_CODECS = {
    opus: 1, vorbis: 1, mp4a: 1, pcm: 1, pcmu: 1, pcma: 1, g722: 1, flac: 1, mp3: 1, aac: 1, 'ac-3': 1, 'ec-3': 1, alac: 1
  };
  function _parseMime(type) {
    var s = String(type == null ? '' : type).trim();
    if (!s) return null;
    var semi = s.indexOf(';');
    var essence = (semi >= 0 ? s.slice(0, semi) : s).trim().toLowerCase();
    if (!CONTAINERS[essence]) return { essence: essence, known: false, codecs: [] };
    var codecs = [];
    if (semi >= 0) {
      var params = s.slice(semi + 1).split(';');
      for (var i = 0; i < params.length; i++) {
        var p = params[i].trim();
        if (!p) continue;
        var eq = p.indexOf('=');
        if (eq < 0) continue;
        var name = p.slice(0, eq).trim().toLowerCase();
        if (name !== 'codecs') continue;
        var val = p.slice(eq + 1).trim();
        if ((val.charAt(0) === '"' && val.charAt(val.length - 1) === '"') ||
            (val.charAt(0) === "'" && val.charAt(val.length - 1) === "'")) {
          val = val.slice(1, -1);
        }
        var parts = val.split(',');
        for (var j = 0; j < parts.length; j++) {
          var c = parts[j].trim().toLowerCase();
          if (c) codecs.push(c);
        }
      }
    }
    return { essence: essence, known: true, codecs: codecs };
  }
  function _codecSupported(codec) {
    if (!codec) return true;
    var base = String(codec).split('.')[0];
    if (base === 'av02') return false;
    if (VIDEO_CODECS[base] || AUDIO_CODECS[base]) return true;
    return false;
  }
  function _isTypeSupported(type) {
    var parsed = _parseMime(type);
    if (!parsed || !parsed.known) return false;
    if (parsed.codecs.length === 0) return true;
    for (var i = 0; i < parsed.codecs.length; i++) {
      if (!_codecSupported(parsed.codecs[i])) return false;
    }
    return true;
  }

  // ===== MediaRecorder =====
  function _broadcast(rec) {
    if (rec._zwParent && typeof rec._zwParent._zwMcBroadcast === 'function') {
      try { rec._zwParent._zwMcBroadcast(rec); } catch (_eB) {}
    }
  }
  function MediaRecorder(stream, options) {
    if (!(this instanceof MediaRecorder)) {
      throw _typeErr("Failed to construct 'MediaRecorder': Please use the 'new' operator, this DOM object constructor cannot be called as a function.");
    }
    if (arguments.length < 1) {
      throw _typeErr("Failed to construct 'MediaRecorder': 1 argument required, but only 0 present.");
    }
    if (!(stream instanceof globalThis.MediaStream)) {
      throw _typeErr("Failed to construct 'MediaRecorder': parameter 1 is not of type 'MediaStream'.");
    }
    if (options !== undefined && options !== null && typeof options !== 'object' && typeof options !== 'function') {
      throw _typeErr("Failed to construct 'MediaRecorder': parameter 2 is not of type 'MediaRecorderOptions'.");
    }
    var opts = (options && typeof options === 'object') ? options : {};
    var mimeIn = opts.mimeType === undefined ? '' : String(opts.mimeType);
    var parsedMime = _parseMime(mimeIn);
    if (mimeIn !== '' && (!parsedMime || !parsedMime.known)) {
      throw _domErr("Failed to construct 'MediaRecorder': mimeType '" + mimeIn + "' is not supported.", 'NotSupportedError');
    }
    var audioBpsOpt = opts.audioBitsPerSecond;
    var videoBpsOpt = opts.videoBitsPerSecond;
    var bitsOpt = opts.bitsPerSecond;
    var bitrateMode = opts.audioBitrateMode === undefined ? 'variable' : String(opts.audioBitrateMode);
    if (bitrateMode !== 'variable' && bitrateMode !== 'constant') {
      throw _typeErr("Failed to construct 'MediaRecorder': The provided value '" + bitrateMode + "' is not a valid enum value of type BitrateMode.");
    }
    var hasDuration = opts.videoKeyFrameIntervalDuration !== undefined;
    var hasCount = opts.videoKeyFrameIntervalCount !== undefined;
    if (hasDuration && hasCount) {
      throw _domErr("Invalid MediaRecorderOptions: both videoKeyFrameIntervalDuration and videoKeyFrameIntervalCount are specified.", 'NotSupportedError');
    }
    var DEFAULT_AUDIO = 128000;
    var DEFAULT_VIDEO = 2500000;
    var audioBps, videoBps;
    var hasBps = bitsOpt !== undefined;
    var bps = hasBps ? _toULong(bitsOpt) : 0;
    if (hasBps) {
      if (bps === 0) { audioBps = 48000; videoBps = 50000; }
      else if (bps <= 128000) { audioBps = Math.max(1, Math.floor(bps / 2)); videoBps = bps - audioBps; }
      else { audioBps = DEFAULT_AUDIO; videoBps = bps - audioBps; if (videoBps === 0) videoBps = 1; }
      if (audioBps === 0) audioBps = 1;
      if (videoBps === 0) videoBps = 1;
    } else {
      audioBps = audioBpsOpt === undefined ? DEFAULT_AUDIO : _toULong(audioBpsOpt);
      videoBps = videoBpsOpt === undefined ? DEFAULT_VIDEO : _toULong(videoBpsOpt);
    }
    _initEventTarget(this);
    Object.defineProperty(this, '_zwMc', {
      value: {
        stream: stream,
        mime: mimeIn,
        committedMime: mimeIn,
        state: 'inactive',
        audioBps: audioBps,
        videoBps: videoBps,
        hasBps: hasBps,
        bitsPerSecond: bps,
        bitrateMode: bitrateMode,
        timeslice: undefined,
        started: false,
        startFired: false,
        startTime: 0,
        lastTimecode: 0,
        blobSeq: 0,
        chunkLen: 1024,
        snapshotTracks: [],
        pollTimer: null,
        periodicTimer: null,
        stoppedInternal: false,
        pendingStop: false
      },
      writable: false, enumerable: false, configurable: false
    });
  }
  _setFnMeta(MediaRecorder, 'MediaRecorder', 1);

  function _mcStream(rec) {
    if (!rec || !rec._zwMc) throw _typeErr('Illegal invocation');
    return rec._zwMc.stream;
  }
  function _mcTracks(rec, liveOnly) {
    var st = rec._zwMc.stream;
    var all = typeof st.getTracks === 'function' ? st.getTracks() : [];
    if (!liveOnly) return all;
    var out = [];
    for (var i = 0; i < all.length; i++) {
      if (all[i] && all[i].readyState !== 'ended') out.push(all[i]);
    }
    return out;
  }
  function _mcPickDefaultMime(rec) {
    var tr = _mcTracks(rec, true);
    var hasA = false, hasV = false;
    for (var i = 0; i < tr.length; i++) {
      if (tr[i].kind === 'audio') hasA = true;
      else if (tr[i].kind === 'video') hasV = true;
    }
    if (hasA && hasV) return 'video/webm;codecs="vp8, opus"';
    if (hasV) return 'video/webm;codecs=vp8';
    return 'audio/webm;codecs=opus';
  }
  function _mcMimeOf(rec) {
    var mc = rec._zwMc;
    return mc.committedMime || '';
  }
  function _mcBlob(rec, size, empty) {
    var bytes = new Uint8Array(size);
    for (var i = 0; i < size; i++) bytes[i] = i & 0xff;
    var type = _mcMimeOf(rec);
    try {
      return new BlobCtor([bytes], type ? { type: type } : undefined);
    } catch (_eBlob) {
      return new BlobCtor([bytes]);
    }
  }
  function _mcEmitData(rec, size) {
    var mc = rec._zwMc;
    if (!mc) return;
    var timecode = mc.blobSeq === 0 ? 0 : mc.lastTimecode + 1;
    mc.blobSeq++;
    mc.lastTimecode = timecode;
    var blob = _mcBlob(rec, size);
    var ev = _makeTrusted(BlobEvent, 'dataavailable', { data: blob, timecode: timecode });
    _fire(rec, ev);
  }
  function _mcClearTimers(rec) {
    var mc = rec._zwMc;
    if (mc.pollTimer !== null) { try { clearTimeout(mc.pollTimer); } catch (_eP) {} mc.pollTimer = null; }
    if (mc.periodicTimer !== null) { try { clearTimeout(mc.periodicTimer); } catch (_eT) {} mc.periodicTimer = null; }
  }
  function _mcSchedulePeriodic(rec) {
    var mc = rec._zwMc;
    if (mc.state === 'inactive') return;
    mc.periodicTimer = setTimeout(function () {
      mc.periodicTimer = null;
      if (mc.state === 'inactive') return;
      if (mc.state === 'recording') _mcEmitData(rec, mc.chunkLen);
      _mcSchedulePeriodic(rec);
    }, 0);
  }
  function _mcStopInternal(rec, withError, errorName) {
    var mc = rec._zwMc;
    if (mc.state === 'inactive') return;
    mc.state = 'inactive';
    _mcClearTimers(rec);
    if (withError) {
      var err = _domErr('Track added or removed during recording.', errorName || 'InvalidModificationError');
      var eev = new globalThis.ErrorEvent('error', { message: err.message, error: err });
      try {
        eev._zwTrustedV = true;
        eev._zwUaDispatch = true;
        Object.defineProperty(eev, 'isTrusted', { value: true, writable: true, configurable: true, enumerable: true });
      } catch (_eE) {}
      _queue(function () { _fire(rec, eev); });
    }
    var dataSize = mc.startFired ? 1024 : 0;
    _queue(function () { _mcEmitData(rec, dataSize); });
    _queue(function () {
      if (mc.state !== 'inactive') return;
      var ev = _makeTrusted(EventCtor, 'stop');
      _fire(rec, ev);
    });
  }
  function _mcCheckTracks(rec) {
    var mc = rec._zwMc;
    if (mc.state === 'inactive') { mc.pollTimer = null; return; }
    var tracks = _mcTracks(rec, false);
    var changed = tracks.length !== mc.snapshotTracks.length;
    if (!changed) {
      for (var i = 0; i < tracks.length; i++) {
        if (tracks[i] !== mc.snapshotTracks[i]) { changed = true; break; }
      }
    }
    if (changed) {
      _mcStopInternal(rec, true, 'InvalidModificationError');
      return;
    }
    var live = 0;
    for (var j = 0; j < tracks.length; j++) {
      if (tracks[j] && tracks[j].readyState !== 'ended') live++;
    }
    if (live === 0) {
      _mcStopInternal(rec, false);
      return;
    }
    mc.pollTimer = setTimeout(function () { mc.pollTimer = null; _mcCheckTracks(rec); }, 10);
  }

  _defGetter(MediaRecorder.prototype, 'stream', function () {
    return _mcStream(this);
  });
  _defGetter(MediaRecorder.prototype, 'mimeType', function () {
    if (!this || !this._zwMc) throw _typeErr('Illegal invocation');
    return this._zwMc.committedMime;
  });
  _defGetter(MediaRecorder.prototype, 'state', function () {
    if (!this || !this._zwMc) throw _typeErr('Illegal invocation');
    return this._zwMc.state;
  });
  _defGetter(MediaRecorder.prototype, 'videoBitsPerSecond', function () {
    if (!this || !this._zwMc) throw _typeErr('Illegal invocation');
    return this._zwMc.videoBps;
  });
  _defGetter(MediaRecorder.prototype, 'audioBitsPerSecond', function () {
    if (!this || !this._zwMc) throw _typeErr('Illegal invocation');
    return this._zwMc.audioBps;
  });
  _defGetter(MediaRecorder.prototype, 'audioBitrateMode', function () {
    if (!this || !this._zwMc) throw _typeErr('Illegal invocation');
    return this._zwMc.bitrateMode;
  });
  _defEventHandler(MediaRecorder.prototype, 'onstart', 'start', MediaRecorder);
  _defEventHandler(MediaRecorder.prototype, 'onstop', 'stop', MediaRecorder);
  _defEventHandler(MediaRecorder.prototype, 'ondataavailable', 'dataavailable', MediaRecorder);
  _defEventHandler(MediaRecorder.prototype, 'onpause', 'pause', MediaRecorder);
  _defEventHandler(MediaRecorder.prototype, 'onresume', 'resume', MediaRecorder);
  _defEventHandler(MediaRecorder.prototype, 'onerror', 'error', MediaRecorder);

  _defMethod(MediaRecorder.prototype, 'start', function start(timeslice) {
    if (!this || !this._zwMc) throw _typeErr('Illegal invocation');
    var mc = this._zwMc;
    if (mc.state !== 'inactive') throw _domErr('MediaRecorder is not inactive.', 'InvalidStateError');
    var liveTracks = _mcTracks(this, true);
    if (liveTracks.length === 0) {
      throw _domErr('The MediaStream has no live tracks.', 'NotSupportedError');
    }
    var initialMime = mc.mime;
    if (initialMime !== '' && !_isTypeSupported(initialMime)) {
      // Recognized container but unsupported codec combination: report the
      // asynchronous NotSupportedError event while leaving the recorder inactive.
      var parsed = _parseMime(initialMime);
      if (parsed && parsed.known) {
        mc.state = 'inactive';
        _queue(function () {
          var err = _domErr('The mimeType is not supported.', 'NotSupportedError');
          var ev = new globalThis.ErrorEvent('error', { message: err.message, error: err });
          try {
            ev._zwTrustedV = true;
            ev._zwUaDispatch = true;
            Object.defineProperty(ev, 'isTrusted', { value: true, writable: true, configurable: true, enumerable: true });
          } catch (_eE2) {}
          _fire(this, ev);
        }.bind(this));
        return;
      }
      throw _domErr('The mimeType is not supported.', 'NotSupportedError');
    }
    if (initialMime !== '') {
      var ess = _parseMime(initialMime).essence;
      var streamTracks = _mcTracks(this, true);
      var streamHasVideo = false;
      for (var vi = 0; vi < streamTracks.length; vi++) if (streamTracks[vi].kind === 'video') streamHasVideo = true;
      if (ess.indexOf('audio/') === 0 && streamHasVideo) {
        throw _domErr('Cannot record video tracks with an audio-only mimeType.', 'NotSupportedError');
      }
    }
    var ts;
    if (timeslice !== undefined) ts = _toULong(timeslice);
    mc.timeslice = (arguments.length > 0) ? ts : undefined;
    if (mc.hasBps) {
      var tr = _mcTracks(this, true);
      var hasA = false, hasV = false;
      for (var i = 0; i < tr.length; i++) {
        if (tr[i].kind === 'audio') hasA = true;
        else if (tr[i].kind === 'video') hasV = true;
      }
      if (hasA && !hasV) { mc.audioBps = mc.bitsPerSecond; mc.videoBps = 0; }
      else if (hasV && !hasA) { mc.audioBps = 0; mc.videoBps = mc.bitsPerSecond; }
    }
    mc.state = 'recording';
    mc.started = true;
    mc.startFired = false;
    mc.startTime = (typeof performance === 'object' && performance && typeof performance.now === 'function') ? performance.now() : Date.now();
    mc.lastTimecode = 0;
    mc.blobSeq = 0;
    mc.snapshotTracks = _mcTracks(this, false).slice();
    var pendingMime = initialMime === '' ? _mcPickDefaultMime(this) : initialMime;
    var self = this;
    _queue(function () {
      if (!mc.committedMime) mc.committedMime = pendingMime;
      mc.startFired = true;
      var ev = _makeTrusted(EventCtor, 'start');
      _fire(self, ev);
      if (mc.timeslice !== undefined && mc.state !== 'inactive') {
        if (mc.timeslice === 0) {
          _mcEmitData(self, mc.chunkLen);
          _mcSchedulePeriodic(self);
        } else {
          _mcSchedulePeriodic(self);
        }
      }
    });
    _queue(function () {
      if (mc.state === 'inactive') return;
      _mcCheckTracks(self);
    });
  }, 0);

  _defMethod(MediaRecorder.prototype, 'stop', function stop() {
    if (!this || !this._zwMc) throw _typeErr('Illegal invocation');
    var mc = this._zwMc;
    if (mc.state === 'inactive') return;
    mc.state = 'inactive';
    _mcClearTimers(this);
    var self = this;
    var dataSize = mc.startFired ? 1024 : 0;
    _queue(function () { _mcEmitData(self, dataSize); });
    _queue(function () {
      var ev = _makeTrusted(EventCtor, 'stop');
      _fire(self, ev);
    });
  }, 0);

  _defMethod(MediaRecorder.prototype, 'pause', function pause() {
    if (!this || !this._zwMc) throw _typeErr('Illegal invocation');
    var mc = this._zwMc;
    if (mc.state === 'paused') return;
    if (mc.state !== 'recording') {
      throw _domErr("Failed to execute 'pause' on 'MediaRecorder': The MediaRecorder is not recording.", 'InvalidStateError');
    }
    mc.state = 'paused';
    var self = this;
    _queue(function () {
      var ev = _makeTrusted(EventCtor, 'pause');
      _fire(self, ev);
    });
  }, 0);

  _defMethod(MediaRecorder.prototype, 'resume', function resume() {
    if (!this || !this._zwMc) throw _typeErr('Illegal invocation');
    var mc = this._zwMc;
    if (mc.state === 'recording') return;
    if (mc.state !== 'paused') {
      throw _domErr("Failed to execute 'resume' on 'MediaRecorder': The MediaRecorder is not paused.", 'InvalidStateError');
    }
    mc.state = 'recording';
    var self = this;
    _queue(function () {
      var ev = _makeTrusted(EventCtor, 'resume');
      _fire(self, ev);
    });
  }, 0);

  _defMethod(MediaRecorder.prototype, 'requestData', function requestData() {
    if (!this || !this._zwMc) throw _typeErr('Illegal invocation');
    var mc = this._zwMc;
    if (mc.state === 'inactive') {
      throw _domErr("Failed to execute 'requestData' on 'MediaRecorder': The MediaRecorder is inactive.", 'InvalidStateError');
    }
    var empty = !mc.startFired;
    var size = empty ? 0 : 1024;
    var self = this;
    _queue(function () {
      if (mc.state === 'inactive') return;
      _mcEmitData(self, size);
    });
  }, 0);

  _seal(MediaRecorder, 'MediaRecorder', EventTargetCtor ? EventTargetCtor.prototype : Object.prototype, EventTargetCtor);

  var _supportedEncodings = Object.freeze(['aes128gcm']);

  // Minimal WebMCP/fetch/needs static isTypeSupported on interface object.
  _setFnMeta(MediaRecorder.isTypeSupported, 'isTypeSupported', 1);
  Object.defineProperty(MediaRecorder, 'isTypeSupported', {
    value: function isTypeSupported(type) {
      if (arguments.length < 1) {
        throw _typeErr("Failed to execute 'isTypeSupported' on 'MediaRecorder': 1 argument required, but only 0 present.");
      }
      return _isTypeSupported(String(type));
    },
    writable: true, enumerable: true, configurable: true
  });

  // BlobEvent / MediaRecorder globals.
  _expose('BlobEvent', BlobEvent);
  _expose('MediaRecorder', MediaRecorder);

  // Post-part18 microtask relink for interface object [[Prototype]] chains.
  if (typeof queueMicrotask === 'function') {
    queueMicrotask(function () {
      var et = globalThis.EventTarget;
      if (typeof et === 'function') {
        try { if (Object.getPrototypeOf(MediaRecorder) !== et) Object.setPrototypeOf(MediaRecorder, et); } catch (_eM) {}
      }
      var ev = globalThis.Event;
      if (typeof ev === 'function') {
        try { if (Object.getPrototypeOf(BlobEvent) !== ev) Object.setPrototypeOf(BlobEvent, ev); } catch (_eB) {}
      }
    });
  }
})();
