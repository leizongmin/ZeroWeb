// part38-mediastream.js — W3C Media Capture and Streams API (MediaStream / MediaStreamTrack / MediaDevices)
// Spec: https://w3c.github.io/mediacapture-main/
// Also provides shared WebIDL helpers (__zwWebRtcInternal) consumed by part39-webrtc-core.js & part40-webrtc-pc.js.

(function () {
  'use strict';
  if (globalThis.__zwWebRtcInternal) return;

  var EventTargetCtor = globalThis.EventTarget;
  var EventCtor = globalThis.Event;
  var DOMExceptionCtor = globalThis.DOMException;

  var _uidSeq = 1;
  function _uuid() {
    var n = _uidSeq++;
    var hex = (0x10000000 + ((n * 2654435761) >>> 0)).toString(16).slice(-8);
    var hex2 = (0x1000 + (n & 0xFFF)).toString(16).slice(-4);
    var hex3 = (0x4000 + ((n * 17) & 0x0FFF)).toString(16).slice(-4);
    var hex4 = (0x8000 + ((n * 31) & 0x3FFF)).toString(16).slice(-4);
    var hex5 = (0x100000000000 + ((n * 1099511628211) % 0x100000000000)).toString(16).slice(-12);
    return hex + '-' + hex2 + '-' + hex3 + '-' + hex4 + '-' + hex5;
  }

  function _domErr(msg, name) {
    if (typeof DOMExceptionCtor === 'function') {
      return new DOMExceptionCtor(String(msg || ''), String(name || 'Error'));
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

  function _defineAccessor(proto, name, getter, setter) {
    if (getter) {
      try { Object.defineProperty(getter, 'name', { value: 'get ' + name, configurable: true }); } catch (_e1) {}
    }
    if (setter) {
      try { Object.defineProperty(setter, 'name', { value: 'set ' + name, configurable: true }); } catch (_e2) {}
    }
    Object.defineProperty(proto, name, {
      get: getter,
      set: setter,
      enumerable: true,
      configurable: true
    });
  }

  function _defineMethod(proto, name, fn, len) {
    if (typeof len === 'number') {
      try { Object.defineProperty(fn, 'length', { value: len, configurable: true }); } catch (_e) {}
    }
    Object.defineProperty(proto, name, {
      value: fn,
      writable: true,
      enumerable: true,
      configurable: true
    });
  }

  function _defineEventHandler(proto, ctor, name) {
    var slot = '_on_' + name;
    _defineAccessor(
      proto,
      'on' + name,
      function () {
        if (!(this instanceof ctor)) throw new TypeError('Illegal invocation');
        return this[slot] || null;
      },
      function (v) {
        if (!(this instanceof ctor)) throw new TypeError('Illegal invocation');
        this[slot] = (typeof v === 'function') ? v : null;
      }
    );
  }

  function _fireEvent(target, ev) {
    if (!target || !ev) return;
    var handler = target['_on_' + ev.type];
    if (typeof handler === 'function') {
      try { handler.call(target, ev); } catch (_e1) {}
    }
    if (typeof target.dispatchEvent === 'function') {
      try { target.dispatchEvent(ev); } catch (_e2) {}
    }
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

  function _defineGlobal(name, ctor) {
    Object.defineProperty(globalThis, name, {
      value: ctor,
      writable: true,
      enumerable: false,
      configurable: true
    });
  }

  function _initEventTarget(self) {
    if (EventTargetCtor) {
      try { EventTargetCtor.call(self); } catch (_e) {}
    }
  }

  function _initEvent(self, type, init) {
    if (EventCtor) {
      try { EventCtor.call(self, type, init); return; } catch (_e) {}
    }
    self.type = String(type);
    self.bubbles = Boolean(init && init.bubbles);
    self.cancelable = Boolean(init && init.cancelable);
  }

  // ===== OverconstrainedError : DOMException =====
  // https://w3c.github.io/mediacapture-main/#overconstrainederror-interface
  function OverconstrainedError(constraint) {
    var message = arguments.length > 1 && arguments[1] !== undefined ? String(arguments[1]) : '';
    if (!(this instanceof OverconstrainedError)) {
      throw new TypeError("Failed to construct 'OverconstrainedError': Please use the 'new' operator");
    }
    if (arguments.length < 1) {
      throw new TypeError("Failed to construct 'OverconstrainedError': 1 argument required");
    }
    var cStr = String(constraint);
    if (DOMExceptionCtor) {
      try {
        var de = new DOMExceptionCtor(message, 'OverconstrainedError');
        Object.setPrototypeOf(de, OverconstrainedError.prototype);
        de._constraint = cStr;
        return de;
      } catch (_e) {}
    }
    this.name = 'OverconstrainedError';
    this.message = message;
    this._constraint = cStr;
  }
  _defineGetter(OverconstrainedError.prototype, 'constraint', function () {
    if (!(this instanceof OverconstrainedError)) throw new TypeError('Illegal invocation');
    return this._constraint;
  });
  _sealInterface(OverconstrainedError, 'OverconstrainedError',
    DOMExceptionCtor ? DOMExceptionCtor.prototype : Error.prototype,
    DOMExceptionCtor || Error);

  // ===== Default Capabilities & Settings for virtual audio/video tracks =====
  var DEFAULT_AUDIO_DEVICE_ID = 'zw-default-audio-input-0001';
  var DEFAULT_VIDEO_DEVICE_ID = 'zw-default-video-input-0001';
  var DEFAULT_AUDIO_OUT_ID = 'zw-default-audio-output-0001';
  var DEFAULT_GROUP_ID = 'zw-default-group-0001';
  var _liveCaptureTracks = new Set();
  var _hasAudioCaptured = false;
  var _hasVideoCaptured = false;

  function _defaultCapabilities(kind, deviceId, groupId) {
    if (kind === 'audio') {
      return {
        autoGainControl: [true, false],
        channelCount: { min: 1, max: 2 },
        deviceId: deviceId || DEFAULT_AUDIO_DEVICE_ID,
        echoCancellation: [true, false, 'all', 'remote-only'],
        groupId: groupId || DEFAULT_GROUP_ID,
        latency: { min: 0.005, max: 0.1 },
        noiseSuppression: [true, false],
        sampleRate: { min: 8000, max: 48000 },
        sampleSize: { min: 8, max: 32 },
        voiceIsolation: [true, false]
      };
    }
    return {
      aspectRatio: { min: 1 / 2160, max: 3840 },
      deviceId: deviceId || DEFAULT_VIDEO_DEVICE_ID,
      facingMode: ['user'],
      frameRate: { min: 0.001, max: 60 },
      groupId: groupId || DEFAULT_GROUP_ID,
      height: { min: 1, max: 2160 },
      resizeMode: ['none', 'crop-and-scale'],
      width: { min: 1, max: 3840 }
    };
  }

  function _defaultSettings(kind, deviceId, groupId) {
    if (kind === 'audio') {
      return {
        autoGainControl: true,
        channelCount: 1,
        deviceId: deviceId || DEFAULT_AUDIO_DEVICE_ID,
        echoCancellation: true,
        groupId: groupId || DEFAULT_GROUP_ID,
        latency: 0.01,
        noiseSuppression: true,
        sampleRate: 48000,
        sampleSize: 16,
        voiceIsolation: false
      };
    }
    return {
      aspectRatio: 640 / 480,
      deviceId: deviceId || DEFAULT_VIDEO_DEVICE_ID,
      facingMode: 'user',
      frameRate: 30,
      groupId: groupId || DEFAULT_GROUP_ID,
      height: 480,
      resizeMode: 'none',
      width: 640
    };
  }

  function _clonePlain(obj) {
    if (!obj || typeof obj !== 'object') return {};
    try { return JSON.parse(JSON.stringify(obj)); } catch (_e) { return Object.assign({}, obj); }
  }

  function _checkConstraintSet(kind, caps, set, settingsOut) {
    if (!set || typeof set !== 'object') return null;
    var numKeys = kind === 'audio'
      ? ['sampleRate', 'sampleSize', 'channelCount', 'latency']
      : ['width', 'height', 'aspectRatio', 'frameRate'];
    for (var i = 0; i < numKeys.length; i++) {
      var k = numKeys[i];
      if (set[k] === undefined) continue;
      var c = set[k];
      var cap = caps[k];
      if (!cap) continue;
      if (typeof c === 'number') {
        if (!Number.isFinite(c) || c < 0) return k;
        settingsOut[k] = Math.max(cap.min, Math.min(cap.max, c));
      } else if (c && typeof c === 'object') {
        var minV = c.min !== undefined ? Number(c.min) : -Infinity;
        var maxV = c.max !== undefined ? Number(c.max) : Infinity;
        if (minV > maxV) return k;
        if (c.exact !== undefined) {
          var ex = Number(c.exact);
          if (!Number.isFinite(ex) || ex < cap.min || ex > cap.max || ex < minV || ex > maxV) return k;
          settingsOut[k] = ex;
        } else {
          if (minV > cap.max || maxV < cap.min) return k;
          if (c.ideal !== undefined) {
            var idv = Number(c.ideal);
            settingsOut[k] = Math.max(Math.max(cap.min, minV), Math.min(Math.min(cap.max, maxV), idv));
          } else {
            settingsOut[k] = Math.max(Math.max(cap.min, minV), Math.min(Math.min(cap.max, maxV), settingsOut[k]));
          }
        }
      }
    }
    var strKeys = kind === 'audio' ? ['deviceId', 'groupId'] : ['deviceId', 'groupId', 'facingMode', 'resizeMode'];
    for (var j = 0; j < strKeys.length; j++) {
      var sk = strKeys[j];
      if (set[sk] === undefined) continue;
      var sc = set[sk];
      var capS = caps[sk];
      if (sc && typeof sc === 'object' && !Array.isArray(sc) && sc.exact !== undefined) {
        var exList = Array.isArray(sc.exact) ? sc.exact.map(String) : [String(sc.exact)];
        var allowed = Array.isArray(capS) ? capS : [String(capS)];
        var matched = null;
        for (var e = 0; e < exList.length; e++) {
          if (allowed.indexOf(exList[e]) >= 0) { matched = exList[e]; break; }
        }
        if (matched === null) return sk;
        settingsOut[sk] = matched;
      } else if (sc && typeof sc === 'object' && !Array.isArray(sc) && sc.ideal !== undefined) {
        var idList = Array.isArray(sc.ideal) ? sc.ideal.map(String) : [String(sc.ideal)];
        var allowedI = Array.isArray(capS) ? capS : [String(capS)];
        for (var e2 = 0; e2 < idList.length; e2++) {
          if (allowedI.indexOf(idList[e2]) >= 0) { settingsOut[sk] = idList[e2]; break; }
        }
      } else if (typeof sc === 'string') {
        var allowedS = Array.isArray(capS) ? capS : [String(capS)];
        if (allowedS.indexOf(sc) >= 0) settingsOut[sk] = sc;
      }
    }
    var boolKeys = kind === 'audio' ? ['echoCancellation', 'autoGainControl', 'noiseSuppression', 'voiceIsolation'] : [];
    for (var b = 0; b < boolKeys.length; b++) {
      var bk = boolKeys[b];
      if (set[bk] === undefined) continue;
      var bc = set[bk];
      if (bk === 'echoCancellation') {
        var ecVal = (bc && typeof bc === 'object') ? (bc.exact !== undefined ? bc.exact : bc.ideal) : bc;
        if (ecVal === 'all' || ecVal === 'remote-only') {
          settingsOut[bk] = ecVal;
        } else if (ecVal !== undefined) {
          settingsOut[bk] = Boolean(ecVal);
        }
      } else if (typeof bc === 'boolean') {
        settingsOut[bk] = bc;
      } else if (bc && typeof bc === 'object') {
        if (bc.exact !== undefined) settingsOut[bk] = Boolean(bc.exact);
        else if (bc.ideal !== undefined) settingsOut[bk] = Boolean(bc.ideal);
      }
    }
    if (kind === 'video' && settingsOut.width && settingsOut.height) {
      settingsOut.aspectRatio = settingsOut.width / settingsOut.height;
    }
    return null;
  }

  // ===== MediaStreamTrack : EventTarget =====
  // https://w3c.github.io/mediacapture-main/#mediastreamtrack
  var _trackToken = {};
  function MediaStreamTrack() {
    if (arguments[0] !== _trackToken) {
      throw new TypeError("Failed to construct 'MediaStreamTrack': Illegal constructor");
    }
    _initEventTarget(this);
    var opts = arguments[1] || {};
    this._kind = opts.kind === 'video' ? 'video' : 'audio';
    this._id = opts.id || _uuid();
    this._label = opts.label || (this._kind === 'video' ? 'ZeroWeb Virtual Camera' : 'ZeroWeb Virtual Microphone');
    this._enabled = opts.enabled !== undefined ? Boolean(opts.enabled) : true;
    this._muted = opts.muted !== undefined ? Boolean(opts.muted) : false;
    this._readyState = opts.readyState === 'ended' ? 'ended' : 'live';
    this._deviceId = opts.deviceId || (this._kind === 'video' ? DEFAULT_VIDEO_DEVICE_ID : DEFAULT_AUDIO_DEVICE_ID);
    this._groupId = opts.groupId || DEFAULT_GROUP_ID;
    this._capabilities = _defaultCapabilities(this._kind, this._deviceId, this._groupId);
    this._settings = opts.settings ? Object.assign(_defaultSettings(this._kind, this._deviceId, this._groupId), opts.settings)
      : _defaultSettings(this._kind, this._deviceId, this._groupId);
    this._constraints = opts.constraints ? _clonePlain(opts.constraints) : {};
    this._contentHint = '';
  }

  _defineGetter(MediaStreamTrack.prototype, 'kind', function () {
    if (!(this instanceof MediaStreamTrack)) throw new TypeError('Illegal invocation');
    return this._kind;
  });
  _defineGetter(MediaStreamTrack.prototype, 'id', function () {
    if (!(this instanceof MediaStreamTrack)) throw new TypeError('Illegal invocation');
    return this._id;
  });
  _defineGetter(MediaStreamTrack.prototype, 'label', function () {
    if (!(this instanceof MediaStreamTrack)) throw new TypeError('Illegal invocation');
    return this._label;
  });
  _defineAccessor(
    MediaStreamTrack.prototype,
    'enabled',
    function () {
      if (!(this instanceof MediaStreamTrack)) throw new TypeError('Illegal invocation');
      return this._enabled;
    },
    function (v) {
      if (!(this instanceof MediaStreamTrack)) throw new TypeError('Illegal invocation');
      this._enabled = Boolean(v);
    }
  );
  _defineGetter(MediaStreamTrack.prototype, 'muted', function () {
    if (!(this instanceof MediaStreamTrack)) throw new TypeError('Illegal invocation');
    return this._muted;
  });
  _defineGetter(MediaStreamTrack.prototype, 'readyState', function () {
    if (!(this instanceof MediaStreamTrack)) throw new TypeError('Illegal invocation');
    return this._readyState;
  });
  // https://w3c.github.io/mst-content-hint/
  _defineAccessor(
    MediaStreamTrack.prototype,
    'contentHint',
    function () {
      if (!(this instanceof MediaStreamTrack)) throw new TypeError('Illegal invocation');
      return this._contentHint;
    },
    function (v) {
      if (!(this instanceof MediaStreamTrack)) throw new TypeError('Illegal invocation');
      var s = String(v);
      var valid = this._kind === 'audio'
        ? (s === '' || s === 'speech' || s === 'speech-recognition' || s === 'music')
        : (s === '' || s === 'motion' || s === 'detail' || s === 'text');
      if (valid) this._contentHint = s;
    }
  );
  _defineEventHandler(MediaStreamTrack.prototype, MediaStreamTrack, 'mute');
  _defineEventHandler(MediaStreamTrack.prototype, MediaStreamTrack, 'unmute');
  _defineEventHandler(MediaStreamTrack.prototype, MediaStreamTrack, 'ended');
  _defineGetter(MediaStreamTrack.prototype, 'isolated', function () {
    if (!(this instanceof MediaStreamTrack)) throw new TypeError('Illegal invocation');
    return false;
  });
  _defineEventHandler(MediaStreamTrack.prototype, MediaStreamTrack, 'isolationchange');

  _defineMethod(MediaStreamTrack.prototype, 'clone', function clone() {
    if (!(this instanceof MediaStreamTrack)) throw new TypeError('Illegal invocation');
    var copy = new MediaStreamTrack(_trackToken, {
      kind: this._kind,
      label: this._label,
      enabled: this._enabled,
      muted: this._muted,
      readyState: this._readyState,
      deviceId: this._deviceId,
      groupId: this._groupId,
      settings: _clonePlain(this._settings),
      constraints: _clonePlain(this._constraints)
    });
    copy._contentHint = this._contentHint;
    return copy;
  }, 0);

  _defineMethod(MediaStreamTrack.prototype, 'stop', function stop() {
    if (!(this instanceof MediaStreamTrack)) throw new TypeError('Illegal invocation');
    this._readyState = 'ended';
    _liveCaptureTracks.delete(this);
  }, 0);

  _defineMethod(MediaStreamTrack.prototype, 'getCapabilities', function getCapabilities() {
    if (!(this instanceof MediaStreamTrack)) throw new TypeError('Illegal invocation');
    return _clonePlain(this._capabilities);
  }, 0);

  _defineMethod(MediaStreamTrack.prototype, 'getConstraints', function getConstraints() {
    if (!(this instanceof MediaStreamTrack)) throw new TypeError('Illegal invocation');
    return _clonePlain(this._constraints);
  }, 0);

  _defineMethod(MediaStreamTrack.prototype, 'getSettings', function getSettings() {
    if (!(this instanceof MediaStreamTrack)) throw new TypeError('Illegal invocation');
    return _clonePlain(this._settings);
  }, 0);

  _defineMethod(MediaStreamTrack.prototype, 'applyConstraints', function applyConstraints(constraints) {
    if (!(this instanceof MediaStreamTrack)) return Promise.reject(new TypeError('Illegal invocation'));
    if (constraints === undefined || constraints === null) {
      this._constraints = {};
      return Promise.resolve(undefined);
    }
    if (typeof constraints !== 'object') {
      return Promise.reject(new TypeError('MediaTrackConstraints must be a dictionary'));
    }
    var nextSettings = _clonePlain(this._settings);
    var bad = _checkConstraintSet(this._kind, this._capabilities, constraints, nextSettings);
    if (bad !== null) {
      return Promise.reject(new OverconstrainedError(bad, 'Constraint ' + bad + ' could not be satisfied'));
    }
    if (Array.isArray(constraints.advanced)) {
      for (var i = 0; i < constraints.advanced.length; i++) {
        var trial = _clonePlain(nextSettings);
        if (_checkConstraintSet(this._kind, this._capabilities, constraints.advanced[i], trial) === null) {
          nextSettings = trial;
        }
      }
    }
    this._settings = nextSettings;
    this._constraints = _clonePlain(constraints);
    return Promise.resolve(undefined);
  }, 0);

  _sealInterface(MediaStreamTrack, 'MediaStreamTrack',
    EventTargetCtor ? EventTargetCtor.prototype : Object.prototype,
    EventTargetCtor);

  function _createTrack(opts) {
    return new MediaStreamTrack(_trackToken, opts);
  }

  // ===== MediaStreamTrackEvent : Event =====
  function MediaStreamTrackEvent(type, init) {
    if (!(this instanceof MediaStreamTrackEvent)) {
      throw new TypeError("Failed to construct 'MediaStreamTrackEvent': Please use the 'new' operator");
    }
    if (arguments.length < 2 || !init || typeof init !== 'object' || !(init.track instanceof MediaStreamTrack)) {
      throw new TypeError("Failed to construct 'MediaStreamTrackEvent': track is required");
    }
    _initEvent(this, String(type), init);
    this._track = init.track;
  }
  _defineGetter(MediaStreamTrackEvent.prototype, 'track', function () {
    if (!(this instanceof MediaStreamTrackEvent)) throw new TypeError('Illegal invocation');
    return this._track;
  });
  _sealInterface(MediaStreamTrackEvent, 'MediaStreamTrackEvent',
    EventCtor ? EventCtor.prototype : Object.prototype,
    EventCtor);

  // ===== MediaStream : EventTarget =====
  // https://w3c.github.io/mediacapture-main/#mediastream
  function MediaStream() {
    if (!(this instanceof MediaStream)) {
      throw new TypeError("Failed to construct 'MediaStream': Please use the 'new' operator");
    }
    _initEventTarget(this);
    this._id = _uuid();
    this._tracks = [];
    this._zwIsMediaStream = true;
    if (arguments.length > 0 && arguments[0] !== undefined) {
      var arg = arguments[0];
      if (arg instanceof MediaStream) {
        for (var i = 0; i < arg._tracks.length; i++) {
          this._tracks.push(arg._tracks[i]);
        }
      } else if (arg && typeof arg === 'object' && typeof arg[Symbol.iterator] === 'function') {
        var arr = Array.from(arg);
        for (var j = 0; j < arr.length; j++) {
          if (!(arr[j] instanceof MediaStreamTrack)) {
            throw new TypeError('MediaStream constructor sequence must contain MediaStreamTrack instances');
          }
          if (this._tracks.indexOf(arr[j]) < 0) this._tracks.push(arr[j]);
        }
      } else {
        throw new TypeError('MediaStream constructor argument must be a MediaStream or sequence of MediaStreamTrack');
      }
    }
  }

  _defineGetter(MediaStream.prototype, 'id', function () {
    if (!(this instanceof MediaStream)) throw new TypeError('Illegal invocation');
    return this._id;
  });
  _defineGetter(MediaStream.prototype, 'active', function () {
    if (!(this instanceof MediaStream)) throw new TypeError('Illegal invocation');
    for (var i = 0; i < this._tracks.length; i++) {
      if (this._tracks[i]._readyState === 'live') return true;
    }
    return false;
  });
  _defineEventHandler(MediaStream.prototype, MediaStream, 'addtrack');
  _defineEventHandler(MediaStream.prototype, MediaStream, 'removetrack');

  _defineMethod(MediaStream.prototype, 'getTracks', function getTracks() {
    if (!(this instanceof MediaStream)) throw new TypeError('Illegal invocation');
    return this._tracks.slice();
  }, 0);
  _defineMethod(MediaStream.prototype, 'getAudioTracks', function getAudioTracks() {
    if (!(this instanceof MediaStream)) throw new TypeError('Illegal invocation');
    return this._tracks.filter(function (t) { return t._kind === 'audio'; });
  }, 0);
  _defineMethod(MediaStream.prototype, 'getVideoTracks', function getVideoTracks() {
    if (!(this instanceof MediaStream)) throw new TypeError('Illegal invocation');
    return this._tracks.filter(function (t) { return t._kind === 'video'; });
  }, 0);
  _defineMethod(MediaStream.prototype, 'getTrackById', function getTrackById(trackId) {
    if (!(this instanceof MediaStream)) throw new TypeError('Illegal invocation');
    if (arguments.length < 1) throw new TypeError("Failed to execute 'getTrackById': 1 argument required");
    var id = String(trackId);
    for (var i = 0; i < this._tracks.length; i++) {
      if (this._tracks[i]._id === id) return this._tracks[i];
    }
    return null;
  }, 1);
  _defineMethod(MediaStream.prototype, 'addTrack', function addTrack(track) {
    if (!(this instanceof MediaStream)) throw new TypeError('Illegal invocation');
    if (arguments.length < 1 || !(track instanceof MediaStreamTrack)) {
      throw new TypeError("Failed to execute 'addTrack': MediaStreamTrack required");
    }
    if (this._tracks.indexOf(track) < 0) {
      this._tracks.push(track);
    }
  }, 1);
  _defineMethod(MediaStream.prototype, 'removeTrack', function removeTrack(track) {
    if (!(this instanceof MediaStream)) throw new TypeError('Illegal invocation');
    if (arguments.length < 1 || !(track instanceof MediaStreamTrack)) {
      throw new TypeError("Failed to execute 'removeTrack': MediaStreamTrack required");
    }
    var idx = this._tracks.indexOf(track);
    if (idx >= 0) this._tracks.splice(idx, 1);
  }, 1);
  _defineMethod(MediaStream.prototype, 'clone', function clone() {
    if (!(this instanceof MediaStream)) throw new TypeError('Illegal invocation');
    var clonedTracks = this._tracks.map(function (t) { return t.clone(); });
    return new MediaStream(clonedTracks);
  }, 0);

  _sealInterface(MediaStream, 'MediaStream',
    EventTargetCtor ? EventTargetCtor.prototype : Object.prototype,
    EventTargetCtor);

  // ===== MediaDeviceInfo & InputDeviceInfo =====
  var _devToken = {};
  function MediaDeviceInfo() {
    if (arguments[0] !== _devToken) {
      throw new TypeError("Failed to construct 'MediaDeviceInfo': Illegal constructor");
    }
    var opts = arguments[1] || {};
    this._deviceId = String(opts.deviceId || '');
    this._kind = String(opts.kind || 'audioinput');
    this._label = String(opts.label || '');
    this._groupId = String(opts.groupId || '');
  }
  _defineGetter(MediaDeviceInfo.prototype, 'deviceId', function () {
    if (!(this instanceof MediaDeviceInfo)) throw new TypeError('Illegal invocation');
    return this._deviceId;
  });
  _defineGetter(MediaDeviceInfo.prototype, 'kind', function () {
    if (!(this instanceof MediaDeviceInfo)) throw new TypeError('Illegal invocation');
    return this._kind;
  });
  _defineGetter(MediaDeviceInfo.prototype, 'label', function () {
    if (!(this instanceof MediaDeviceInfo)) throw new TypeError('Illegal invocation');
    return this._label;
  });
  _defineGetter(MediaDeviceInfo.prototype, 'groupId', function () {
    if (!(this instanceof MediaDeviceInfo)) throw new TypeError('Illegal invocation');
    return this._groupId;
  });
  _defineMethod(MediaDeviceInfo.prototype, 'toJSON', function toJSON() {
    if (!(this instanceof MediaDeviceInfo)) throw new TypeError('Illegal invocation');
    return {
      deviceId: this._deviceId,
      kind: this._kind,
      label: this._label,
      groupId: this._groupId
    };
  }, 0);
  _sealInterface(MediaDeviceInfo, 'MediaDeviceInfo');

  function InputDeviceInfo() {
    if (arguments[0] !== _devToken) {
      throw new TypeError("Failed to construct 'InputDeviceInfo': Illegal constructor");
    }
    MediaDeviceInfo.call(this, _devToken, arguments[1]);
  }
  _defineMethod(InputDeviceInfo.prototype, 'getCapabilities', function getCapabilities() {
    if (!(this instanceof InputDeviceInfo)) throw new TypeError('Illegal invocation');
    return _defaultCapabilities(this._kind === 'videoinput' ? 'video' : 'audio', this._deviceId, this._groupId);
  }, 0);
  _sealInterface(InputDeviceInfo, 'InputDeviceInfo', MediaDeviceInfo.prototype, MediaDeviceInfo);

  // ===== DeviceChangeEvent : Event =====
  function DeviceChangeEvent(type) {
    var init = arguments[1] || {};
    if (!(this instanceof DeviceChangeEvent)) {
      throw new TypeError("Failed to construct 'DeviceChangeEvent': Please use the 'new' operator");
    }
    if (arguments.length < 1) {
      throw new TypeError("Failed to construct 'DeviceChangeEvent': 1 argument required");
    }
    _initEvent(this, String(type), init);
    var devs = (init && Array.isArray(init.devices)) ? init.devices.slice() : [];
    this._devices = Object.freeze(devs);
    this._userInsertedDevices = Object.freeze([]);
  }
  _defineGetter(DeviceChangeEvent.prototype, 'devices', function () {
    if (!(this instanceof DeviceChangeEvent)) throw new TypeError('Illegal invocation');
    return this._devices;
  });
  _defineGetter(DeviceChangeEvent.prototype, 'userInsertedDevices', function () {
    if (!(this instanceof DeviceChangeEvent)) throw new TypeError('Illegal invocation');
    return this._userInsertedDevices;
  });
  _sealInterface(DeviceChangeEvent, 'DeviceChangeEvent',
    EventCtor ? EventCtor.prototype : Object.prototype,
    EventCtor);

  // ===== MediaDevices : EventTarget =====
  var _mediaDevicesToken = {};
  function MediaDevices() {
    if (arguments[0] !== _mediaDevicesToken) {
      throw new TypeError("Failed to construct 'MediaDevices': Illegal constructor");
    }
    _initEventTarget(this);
  }
  _defineEventHandler(MediaDevices.prototype, MediaDevices, 'devicechange');

  _defineMethod(MediaDevices.prototype, 'enumerateDevices', function enumerateDevices() {
    if (!(this instanceof MediaDevices)) return Promise.reject(new TypeError('Illegal invocation'));
    var out = [
      new InputDeviceInfo(_devToken, {
        deviceId: _hasAudioCaptured ? DEFAULT_AUDIO_DEVICE_ID : '',
        kind: 'audioinput',
        label: _hasAudioCaptured ? 'ZeroWeb Virtual Microphone' : '',
        groupId: _hasAudioCaptured ? DEFAULT_GROUP_ID : ''
      }),
      new InputDeviceInfo(_devToken, {
        deviceId: _hasVideoCaptured ? DEFAULT_VIDEO_DEVICE_ID : '',
        kind: 'videoinput',
        label: _hasVideoCaptured ? 'ZeroWeb Virtual Camera' : '',
        groupId: _hasVideoCaptured ? DEFAULT_GROUP_ID : ''
      })
    ];
    if (_hasAudioCaptured || _hasVideoCaptured) {
      out.push(new MediaDeviceInfo(_devToken, {
        deviceId: _hasAudioCaptured ? DEFAULT_AUDIO_OUT_ID : '',
        kind: 'audiooutput',
        label: _hasAudioCaptured ? 'ZeroWeb Virtual Speaker' : '',
        groupId: _hasAudioCaptured ? DEFAULT_GROUP_ID : ''
      }));
    }
    return Promise.resolve(out);
  }, 0);

  _defineMethod(MediaDevices.prototype, 'getSupportedConstraints', function getSupportedConstraints() {
    if (!(this instanceof MediaDevices)) throw new TypeError('Illegal invocation');
    return {
      width: true,
      height: true,
      aspectRatio: true,
      frameRate: true,
      facingMode: true,
      resizeMode: true,
      sampleRate: true,
      sampleSize: true,
      echoCancellation: true,
      autoGainControl: true,
      noiseSuppression: true,
      voiceIsolation: true,
      latency: true,
      channelCount: true,
      deviceId: true,
      groupId: true,
      backgroundBlur: false
    };
  }, 0);

  _defineMethod(MediaDevices.prototype, 'getUserMedia', function getUserMedia(constraints) {
    if (!(this instanceof MediaDevices)) return Promise.reject(new TypeError('Illegal invocation'));
    constraints = (constraints === undefined || constraints === null) ? {} : constraints;
    if (typeof constraints !== 'object') {
      return Promise.reject(new TypeError('MediaStreamConstraints must be a dictionary'));
    }
    var reqAudio = constraints.audio;
    var reqVideo = constraints.video;
    if (!reqAudio && !reqVideo) {
      return Promise.reject(new TypeError('At least one of audio and video must be requested'));
    }
    var tracks = [];
    if (reqAudio) {
      var aCaps = _defaultCapabilities('audio', DEFAULT_AUDIO_DEVICE_ID, DEFAULT_GROUP_ID);
      var aSettings = _defaultSettings('audio', DEFAULT_AUDIO_DEVICE_ID, DEFAULT_GROUP_ID);
      if (typeof reqAudio === 'object') {
        var badA = _checkConstraintSet('audio', aCaps, reqAudio, aSettings);
        if (badA !== null) {
          return Promise.reject(new OverconstrainedError(badA, 'Audio constraint ' + badA + ' could not be satisfied'));
        }
      }
      var at = _createTrack({
        kind: 'audio',
        settings: aSettings,
        constraints: typeof reqAudio === 'object' ? reqAudio : {}
      });
      tracks.push(at);
    }
    if (reqVideo) {
      var vCaps = _defaultCapabilities('video', DEFAULT_VIDEO_DEVICE_ID, DEFAULT_GROUP_ID);
      var vSettings = _defaultSettings('video', DEFAULT_VIDEO_DEVICE_ID, DEFAULT_GROUP_ID);
      if (typeof reqVideo === 'object') {
        var badV = _checkConstraintSet('video', vCaps, reqVideo, vSettings);
        if (badV !== null) {
          return Promise.reject(new OverconstrainedError(badV, 'Video constraint ' + badV + ' could not be satisfied'));
        }
      }
      var vt = _createTrack({
        kind: 'video',
        settings: vSettings,
        constraints: typeof reqVideo === 'object' ? reqVideo : {}
      });
      tracks.push(vt);
    }
    if (reqAudio) _hasAudioCaptured = true;
    if (reqVideo) _hasVideoCaptured = true;
    for (var ti = 0; ti < tracks.length; ti++) {
      _liveCaptureTracks.add(tracks[ti]);
    }
    return Promise.resolve(new MediaStream(tracks));
  }, 0);

  _defineMethod(MediaDevices.prototype, 'getDisplayMedia', function getDisplayMedia(constraints) {
    if (!(this instanceof MediaDevices)) return Promise.reject(new TypeError('Illegal invocation'));
    constraints = (constraints === undefined || constraints === null) ? {} : constraints;
    var vt = _createTrack({
      kind: 'video',
      label: 'ZeroWeb Virtual Screen',
      settings: { width: 1280, height: 720, aspectRatio: 1280 / 720, frameRate: 30, displaySurface: 'browser' }
    });
    var tracks = [vt];
    if (constraints && constraints.audio) {
      tracks.push(_createTrack({ kind: 'audio', label: 'ZeroWeb Display Audio' }));
      _hasAudioCaptured = true;
    }
    _hasVideoCaptured = true;
    for (var ti = 0; ti < tracks.length; ti++) _liveCaptureTracks.add(tracks[ti]);
    return Promise.resolve(new MediaStream(tracks));
  }, 0);

  _sealInterface(MediaDevices, 'MediaDevices',
    EventTargetCtor ? EventTargetCtor.prototype : Object.prototype,
    EventTargetCtor);

  var _mediaDevicesInstance = new MediaDevices(_mediaDevicesToken);

  // Mount [SameObject, SecureContext] Navigator.prototype.mediaDevices
  if (typeof globalThis.Navigator === 'function' && globalThis.Navigator.prototype) {
    _defineGetter(globalThis.Navigator.prototype, 'mediaDevices', function () {
      if (!(this instanceof globalThis.Navigator)) throw new TypeError('Illegal invocation');
      return _mediaDevicesInstance;
    });
  }
  if (globalThis.navigator && !('mediaDevices' in globalThis.navigator)) {
    try {
      Object.defineProperty(globalThis.navigator, 'mediaDevices', {
        get: function () { return _mediaDevicesInstance; },
        enumerable: true,
        configurable: true
      });
    } catch (_eNav) {}
  }

  // HTMLCanvasElement.prototype.captureStream helper (used by WebRTC WPT getNoiseStream)
  if (typeof globalThis.HTMLCanvasElement === 'function' && globalThis.HTMLCanvasElement.prototype &&
      typeof globalThis.HTMLCanvasElement.prototype.captureStream !== 'function') {
    _defineMethod(globalThis.HTMLCanvasElement.prototype, 'captureStream', function captureStream() {
      var w = (this.width | 0) || 300;
      var h = (this.height | 0) || 150;
      var vt = _createTrack({ kind: 'video', label: 'Canvas Video', settings: { width: w, height: h, aspectRatio: w / h } });
      return new MediaStream([vt]);
    }, 0);
  }

  // WebAudio AudioContext.prototype.createMediaStreamDestination helper (used by getNoiseStream)
  if (typeof globalThis.AudioContext === 'function' && globalThis.AudioContext.prototype &&
      typeof globalThis.AudioContext.prototype.createMediaStreamDestination !== 'function') {
    _defineMethod(globalThis.AudioContext.prototype, 'createMediaStreamDestination', function createMediaStreamDestination() {
      var at = _createTrack({ kind: 'audio', label: 'WebAudio Stream' });
      var stream = new MediaStream([at]);
      return {
        stream: stream,
        context: this,
        numberOfInputs: 1,
        numberOfOutputs: 0,
        connect: function () {},
        disconnect: function () {}
      };
    }, 0);
  }

  // Export globals (overriding minimal part03 placeholder if present)
  _defineGlobal('OverconstrainedError', OverconstrainedError);
  _defineGlobal('MediaStreamTrack', MediaStreamTrack);
  _defineGlobal('MediaStreamTrackEvent', MediaStreamTrackEvent);
  _defineGlobal('MediaStream', MediaStream);
  _defineGlobal('MediaDeviceInfo', MediaDeviceInfo);
  _defineGlobal('InputDeviceInfo', InputDeviceInfo);
  _defineGlobal('DeviceChangeEvent', DeviceChangeEvent);
  _defineGlobal('MediaDevices', MediaDevices);

  globalThis.__zwWebRtcInternal = {
    uuid: _uuid,
    domErr: _domErr,
    defineGetter: _defineGetter,
    defineAccessor: _defineAccessor,
    defineMethod: _defineMethod,
    defineEventHandler: _defineEventHandler,
    fireEvent: _fireEvent,
    sealInterface: _sealInterface,
    defineGlobal: _defineGlobal,
    initEventTarget: _initEventTarget,
    initEvent: _initEvent,
    createTrack: _createTrack,
    clonePlain: _clonePlain,
    hasLiveCapture: function () { return _liveCaptureTracks.size > 0; }
  };
})();
