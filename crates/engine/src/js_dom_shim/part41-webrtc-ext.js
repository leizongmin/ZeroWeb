// part41-webrtc-ext.js — W3C WebRTC Encoded Transform + WebRTC Identity + post-part18 WebIDL prototype relink
// Spec: https://w3c.github.io/webrtc-encoded-transform/ ; https://w3c.github.io/webrtc-identity/

(function () {
  'use strict';
  var WR = globalThis.__zwWebRtcInternal;
  if (!WR || globalThis.RTCEncodedVideoFrame) return;

  var EventTargetCtor = globalThis.EventTarget;
  var EventCtor = globalThis.Event;

  // ===== WebRTC Encoded Transform =====
  var VALID_SFRAME_CIPHERS = {
    AES_128_CTR_HMAC_SHA256_80: 1, AES_128_CTR_HMAC_SHA256_64: 1, AES_128_CTR_HMAC_SHA256_32: 1,
    AES_128_GCM_SHA256_128: 1, AES_256_GCM_SHA512_128: 1,
    AES_256_CTR_HMAC_SHA512_80: 1, AES_256_CTR_HMAC_SHA512_64: 1, AES_256_CTR_HMAC_SHA512_32: 1
  };

  function _validateSFrameOptions(opts, name) {
    if (!opts || typeof opts !== 'object' || opts.cipherSuite === undefined) {
      throw new TypeError("Failed to construct '" + name + "': cipherSuite is required");
    }
    var cs = String(opts.cipherSuite);
    if (!VALID_SFRAME_CIPHERS[cs]) {
      throw new TypeError("Failed to construct '" + name + "': invalid cipherSuite '" + cs + "'");
    }
    return cs;
  }

  var _frameToken = {};

  function RTCEncodedVideoFrame(originalFrame) {
    var options = arguments[1] || {};
    if (!(this instanceof RTCEncodedVideoFrame)) {
      throw new TypeError("Failed to construct 'RTCEncodedVideoFrame': Please use the 'new' operator");
    }
    if (originalFrame === _frameToken) {
      var init = arguments[1] || {};
      this._type = init.type || 'key';
      this._data = init.data instanceof ArrayBuffer ? init.data : new Uint8Array([0x00, 0x00, 0x01, 0x65, 0x88, 0x84, 0x21, 0xA0]).buffer;
      this._metadata = WR.clonePlain(init.metadata || {
        frameId: 1,
        dependencies: [],
        width: 640,
        height: 480,
        spatialIndex: 0,
        temporalIndex: 0,
        synchronizationSource: 100001,
        payloadType: 96,
        contributingSources: [],
        rtpTimestamp: 90000,
        mimeType: 'video/VP8'
      });
      return;
    }
    if (arguments.length < 1 || !(originalFrame instanceof RTCEncodedVideoFrame)) {
      throw new TypeError("Failed to construct 'RTCEncodedVideoFrame': originalFrame must be an RTCEncodedVideoFrame");
    }
    this._type = originalFrame._type;
    this._data = originalFrame._data.slice(0);
    this._metadata = WR.clonePlain(originalFrame._metadata);
    if (options && typeof options === 'object' && options.metadata && typeof options.metadata === 'object') {
      var m = options.metadata;
      if (m.rtpTimestamp !== undefined && (!Number.isFinite(Number(m.rtpTimestamp)) || Number(m.rtpTimestamp) < 0)) {
        throw new TypeError('Invalid rtpTimestamp');
      }
      Object.assign(this._metadata, WR.clonePlain(m));
    }
  }
  WR.defineGetter(RTCEncodedVideoFrame.prototype, 'type', function () {
    if (!(this instanceof RTCEncodedVideoFrame)) throw new TypeError('Illegal invocation');
    return this._type;
  });
  WR.defineAccessor(
    RTCEncodedVideoFrame.prototype,
    'data',
    function () {
      if (!(this instanceof RTCEncodedVideoFrame)) throw new TypeError('Illegal invocation');
      return this._data;
    },
    function (v) {
      if (!(this instanceof RTCEncodedVideoFrame)) throw new TypeError('Illegal invocation');
      if (!(v instanceof ArrayBuffer)) throw new TypeError('data must be an ArrayBuffer');
      this._data = v;
    }
  );
  WR.defineMethod(RTCEncodedVideoFrame.prototype, 'getMetadata', function getMetadata() {
    if (!(this instanceof RTCEncodedVideoFrame)) throw new TypeError('Illegal invocation');
    return WR.clonePlain(this._metadata);
  }, 0);
  RTCEncodedVideoFrame.prototype._zwWebCodecsClone = function () {
    var clone = new RTCEncodedVideoFrame(this);
    clone._data = this._data;
    return clone;
  };
  WR.sealInterface(RTCEncodedVideoFrame, 'RTCEncodedVideoFrame');

  function RTCEncodedAudioFrame(originalFrame) {
    var options = arguments[1] || {};
    if (!(this instanceof RTCEncodedAudioFrame)) {
      throw new TypeError("Failed to construct 'RTCEncodedAudioFrame': Please use the 'new' operator");
    }
    if (originalFrame === _frameToken) {
      var init = arguments[1] || {};
      this._data = init.data instanceof ArrayBuffer ? init.data : new Uint8Array([0xF8, 0xFF, 0xFE, 0x00, 0x01, 0x02, 0x03, 0x04]).buffer;
      this._metadata = WR.clonePlain(init.metadata || {
        synchronizationSource: 100002,
        payloadType: 111,
        contributingSources: [],
        rtpTimestamp: 48000,
        sequenceNumber: 1,
        mimeType: 'audio/opus'
      });
      return;
    }
    if (arguments.length < 1 || !(originalFrame instanceof RTCEncodedAudioFrame)) {
      throw new TypeError("Failed to construct 'RTCEncodedAudioFrame': originalFrame must be an RTCEncodedAudioFrame");
    }
    this._data = originalFrame._data.slice(0);
    this._metadata = WR.clonePlain(originalFrame._metadata);
    if (options && typeof options === 'object' && options.metadata && typeof options.metadata === 'object') {
      Object.assign(this._metadata, WR.clonePlain(options.metadata));
    }
  }
  WR.defineAccessor(
    RTCEncodedAudioFrame.prototype,
    'data',
    function () {
      if (!(this instanceof RTCEncodedAudioFrame)) throw new TypeError('Illegal invocation');
      return this._data;
    },
    function (v) {
      if (!(this instanceof RTCEncodedAudioFrame)) throw new TypeError('Illegal invocation');
      if (!(v instanceof ArrayBuffer)) throw new TypeError('data must be an ArrayBuffer');
      this._data = v;
    }
  );
  WR.defineMethod(RTCEncodedAudioFrame.prototype, 'getMetadata', function getMetadata() {
    if (!(this instanceof RTCEncodedAudioFrame)) throw new TypeError('Illegal invocation');
    return WR.clonePlain(this._metadata);
  }, 0);
  RTCEncodedAudioFrame.prototype._zwWebCodecsClone = function () {
    var clone = new RTCEncodedAudioFrame(this);
    clone._data = this._data;
    return clone;
  };
  WR.sealInterface(RTCEncodedAudioFrame, 'RTCEncodedAudioFrame');

  function RTCRtpSFrameEncryptor(options) {
    if (!(this instanceof RTCRtpSFrameEncryptor)) {
      throw new TypeError("Failed to construct 'RTCRtpSFrameEncryptor': Please use the 'new' operator");
    }
    this._cipherSuite = _validateSFrameOptions(options, 'RTCRtpSFrameEncryptor');
    this._type = (options.type === undefined) ? 'per-frame' : String(options.type);
    if (this._type !== 'per-frame' && this._type !== 'per-packet') {
      throw new TypeError("Invalid SFrameType: '" + this._type + "'");
    }
    this._key = null;
    this._keyId = null;
  }
  WR.defineMethod(RTCRtpSFrameEncryptor.prototype, 'setEncryptionKey', function setEncryptionKey(key, keyId) {
    if (!(this instanceof RTCRtpSFrameEncryptor)) return Promise.reject(new TypeError('Illegal invocation'));
    if (arguments.length < 2) return Promise.reject(new TypeError('setEncryptionKey: 2 arguments required'));
    this._key = key;
    this._keyId = keyId;
    return Promise.resolve(undefined);
  }, 2);
  WR.sealInterface(RTCRtpSFrameEncryptor, 'RTCRtpSFrameEncryptor');

  function RTCRtpSFrameDecryptor(options) {
    if (!(this instanceof RTCRtpSFrameDecryptor)) {
      throw new TypeError("Failed to construct 'RTCRtpSFrameDecryptor': Please use the 'new' operator");
    }
    WR.initEventTarget(this);
    this._cipherSuite = _validateSFrameOptions(options, 'RTCRtpSFrameDecryptor');
    this._keys = new Map();
  }
  WR.defineEventHandler(RTCRtpSFrameDecryptor.prototype, RTCRtpSFrameDecryptor, 'error');
  WR.defineMethod(RTCRtpSFrameDecryptor.prototype, 'addDecryptionKey', function addDecryptionKey(key, keyId) {
    if (!(this instanceof RTCRtpSFrameDecryptor)) return Promise.reject(new TypeError('Illegal invocation'));
    if (arguments.length < 2) return Promise.reject(new TypeError('addDecryptionKey: 2 arguments required'));
    this._keys.set(String(keyId), key);
    return Promise.resolve(undefined);
  }, 2);
  WR.defineMethod(RTCRtpSFrameDecryptor.prototype, 'removeDecryptionKey', function removeDecryptionKey(keyId) {
    if (!(this instanceof RTCRtpSFrameDecryptor)) return Promise.reject(new TypeError('Illegal invocation'));
    if (arguments.length < 1) return Promise.reject(new TypeError('removeDecryptionKey: 1 argument required'));
    this._keys.delete(String(keyId));
    return Promise.resolve(undefined);
  }, 1);
  WR.sealInterface(RTCRtpSFrameDecryptor, 'RTCRtpSFrameDecryptor',
    EventTargetCtor ? EventTargetCtor.prototype : Object.prototype, EventTargetCtor);

  function SFrameEncryptorStream(options) {
    if (!(this instanceof SFrameEncryptorStream)) {
      throw new TypeError("Failed to construct 'SFrameEncryptorStream': Please use the 'new' operator");
    }
    this._cipherSuite = _validateSFrameOptions(options, 'SFrameEncryptorStream');
    var self = this;
    var ts = typeof globalThis.TransformStream === 'function' ? new globalThis.TransformStream({
      transform: function (chunk, controller) {
        controller.enqueue(chunk);
      }
    }) : null;
    this._readable = ts ? ts.readable : null;
    this._writable = ts ? ts.writable : null;
  }
  WR.defineGetter(SFrameEncryptorStream.prototype, 'readable', function () {
    if (!(this instanceof SFrameEncryptorStream)) throw new TypeError('Illegal invocation');
    return this._readable;
  });
  WR.defineGetter(SFrameEncryptorStream.prototype, 'writable', function () {
    if (!(this instanceof SFrameEncryptorStream)) throw new TypeError('Illegal invocation');
    return this._writable;
  });
  WR.defineMethod(SFrameEncryptorStream.prototype, 'setEncryptionKey', function setEncryptionKey(key, keyId) {
    if (!(this instanceof SFrameEncryptorStream)) return Promise.reject(new TypeError('Illegal invocation'));
    if (arguments.length < 2) return Promise.reject(new TypeError('setEncryptionKey: 2 arguments required'));
    this._key = key;
    this._keyId = keyId;
    return Promise.resolve(undefined);
  }, 2);
  WR.sealInterface(SFrameEncryptorStream, 'SFrameEncryptorStream');

  function SFrameDecryptorStream(options) {
    if (!(this instanceof SFrameDecryptorStream)) {
      throw new TypeError("Failed to construct 'SFrameDecryptorStream': Please use the 'new' operator");
    }
    WR.initEventTarget(this);
    this._cipherSuite = _validateSFrameOptions(options, 'SFrameDecryptorStream');
    var ts = typeof globalThis.TransformStream === 'function' ? new globalThis.TransformStream({
      transform: function (chunk, controller) {
        controller.enqueue(chunk);
      }
    }) : null;
    this._readable = ts ? ts.readable : null;
    this._writable = ts ? ts.writable : null;
    this._keys = new Map();
  }
  WR.defineGetter(SFrameDecryptorStream.prototype, 'readable', function () {
    if (!(this instanceof SFrameDecryptorStream)) throw new TypeError('Illegal invocation');
    return this._readable;
  });
  WR.defineGetter(SFrameDecryptorStream.prototype, 'writable', function () {
    if (!(this instanceof SFrameDecryptorStream)) throw new TypeError('Illegal invocation');
    return this._writable;
  });
  WR.defineEventHandler(SFrameDecryptorStream.prototype, SFrameDecryptorStream, 'error');
  WR.defineMethod(SFrameDecryptorStream.prototype, 'addDecryptionKey', function addDecryptionKey(key, keyId) {
    if (!(this instanceof SFrameDecryptorStream)) return Promise.reject(new TypeError('Illegal invocation'));
    if (arguments.length < 2) return Promise.reject(new TypeError('addDecryptionKey: 2 arguments required'));
    this._keys.set(String(keyId), key);
    return Promise.resolve(undefined);
  }, 2);
  WR.defineMethod(SFrameDecryptorStream.prototype, 'removeDecryptionKey', function removeDecryptionKey(keyId) {
    if (!(this instanceof SFrameDecryptorStream)) return Promise.reject(new TypeError('Illegal invocation'));
    if (arguments.length < 1) return Promise.reject(new TypeError('removeDecryptionKey: 1 argument required'));
    this._keys.delete(String(keyId));
    return Promise.resolve(undefined);
  }, 1);
  WR.sealInterface(SFrameDecryptorStream, 'SFrameDecryptorStream',
    EventTargetCtor ? EventTargetCtor.prototype : Object.prototype, EventTargetCtor);

  var VALID_SFRAME_ERR_TYPES = { authentication: 1, keyID: 1, syntax: 1 };
  function SFrameTransformErrorEvent(type, init) {
    if (!(this instanceof SFrameTransformErrorEvent)) {
      throw new TypeError("Failed to construct 'SFrameTransformErrorEvent': Please use the 'new' operator");
    }
    if (arguments.length < 2 || !init || typeof init !== 'object' ||
        init.errorType === undefined || init.frame === undefined) {
      throw new TypeError("SFrameTransformErrorEvent: errorType and frame are required");
    }
    var et = String(init.errorType);
    if (!VALID_SFRAME_ERR_TYPES[et]) throw new TypeError("Invalid errorType: '" + et + "'");
    WR.initEvent(this, String(type), init);
    this._errorType = et;
    this._frame = init.frame;
    this._keyID = init.keyID !== undefined ? init.keyID : null;
  }
  WR.defineGetter(SFrameTransformErrorEvent.prototype, 'errorType', function () {
    if (!(this instanceof SFrameTransformErrorEvent)) throw new TypeError('Illegal invocation');
    return this._errorType;
  });
  WR.defineGetter(SFrameTransformErrorEvent.prototype, 'keyID', function () {
    if (!(this instanceof SFrameTransformErrorEvent)) throw new TypeError('Illegal invocation');
    return this._keyID;
  });
  WR.defineGetter(SFrameTransformErrorEvent.prototype, 'frame', function () {
    if (!(this instanceof SFrameTransformErrorEvent)) throw new TypeError('Illegal invocation');
    return this._frame;
  });
  WR.sealInterface(SFrameTransformErrorEvent, 'SFrameTransformErrorEvent',
    EventCtor ? EventCtor.prototype : Object.prototype, EventCtor);

  // ===== RTCRtpScriptTransformer & RTCTransformEvent (Worker-side) =====
  var _transformerToken = {};
  function RTCRtpScriptTransformer() {
    if (arguments[0] !== _transformerToken) {
      throw new TypeError("Failed to construct 'RTCRtpScriptTransformer': Illegal constructor");
    }
    WR.initEventTarget(this);
    var opts = arguments[1] || {};
    this._ownerTransform = opts.owner || null;
    this._options = opts.options;
    this._readableController = null;
    var self = this;
    this._readable = typeof globalThis.ReadableStream === 'function'
      ? new globalThis.ReadableStream({
          start: function (controller) { self._readableController = controller; }
        })
      : null;
    this._writableErrored = false;
    this._writable = typeof globalThis.WritableStream === 'function'
      ? new globalThis.WritableStream({
          write: function (chunk) {
            if (self._writableErrored) {
              return Promise.reject(new TypeError('Writable stream is errored'));
            }
            if (!(chunk instanceof RTCEncodedVideoFrame) && !(chunk instanceof RTCEncodedAudioFrame)) {
              self._writableErrored = true;
              return Promise.reject(new TypeError('Chunk must be RTCEncodedVideoFrame or RTCEncodedAudioFrame'));
            }
            if (self._ownerTransform && typeof self._ownerTransform._onWrittenChunk === 'function') {
              self._ownerTransform._onWrittenChunk(chunk);
            }
          }
        })
      : null;
  }
  WR.defineGetter(RTCRtpScriptTransformer.prototype, 'readable', function () {
    if (!(this instanceof RTCRtpScriptTransformer)) throw new TypeError('Illegal invocation');
    return this._readable;
  });
  WR.defineGetter(RTCRtpScriptTransformer.prototype, 'writable', function () {
    if (!(this instanceof RTCRtpScriptTransformer)) throw new TypeError('Illegal invocation');
    return this._writable;
  });
  WR.defineGetter(RTCRtpScriptTransformer.prototype, 'options', function () {
    if (!(this instanceof RTCRtpScriptTransformer)) throw new TypeError('Illegal invocation');
    return this._options;
  });
  WR.defineMethod(RTCRtpScriptTransformer.prototype, 'generateKeyFrame', function generateKeyFrame(rid) {
    if (!(this instanceof RTCRtpScriptTransformer)) return Promise.reject(new TypeError('Illegal invocation'));
    var owner = this._ownerTransform;
    if (!owner || !owner._sender) {
      return Promise.reject(WR.domErr('generateKeyFrame only valid on video sender transform', 'InvalidStateError'));
    }
    if (owner._sender._kind !== 'video') {
      return Promise.reject(WR.domErr('generateKeyFrame not supported for audio', 'InvalidStateError'));
    }
    var ts = ((Date.now() * 90) >>> 0);
    owner._enqueueSyntheticFrame('video', 'key', ts);
    return Promise.resolve(ts);
  }, 0);
  WR.defineMethod(RTCRtpScriptTransformer.prototype, 'sendKeyFrameRequest', function sendKeyFrameRequest() {
    if (!(this instanceof RTCRtpScriptTransformer)) return Promise.reject(new TypeError('Illegal invocation'));
    var owner = this._ownerTransform;
    if (!owner || !owner._receiver) {
      return Promise.reject(WR.domErr('sendKeyFrameRequest only valid on video receiver transform', 'InvalidStateError'));
    }
    if (owner._receiver._kind !== 'video') {
      return Promise.reject(WR.domErr('sendKeyFrameRequest not supported for audio', 'InvalidStateError'));
    }
    return Promise.resolve(undefined);
  }, 0);
  WR.sealInterface(RTCRtpScriptTransformer, 'RTCRtpScriptTransformer',
    EventTargetCtor ? EventTargetCtor.prototype : Object.prototype, EventTargetCtor);

  function RTCTransformEvent(type, init) {
    if (!(this instanceof RTCTransformEvent)) {
      throw new TypeError("Failed to construct 'RTCTransformEvent': Please use the 'new' operator");
    }
    WR.initEvent(this, String(type || 'rtctransform'), init || {});
    this._transformer = (init && init.transformer) || null;
  }
  WR.defineGetter(RTCTransformEvent.prototype, 'transformer', function () {
    if (!(this instanceof RTCTransformEvent)) throw new TypeError('Illegal invocation');
    return this._transformer;
  });
  WR.sealInterface(RTCTransformEvent, 'RTCTransformEvent',
    EventCtor ? EventCtor.prototype : Object.prototype, EventCtor);

  function RTCRtpScriptTransform(worker) {
    if (!(this instanceof RTCRtpScriptTransform)) {
      throw new TypeError("Failed to construct 'RTCRtpScriptTransform': Please use the 'new' operator");
    }
    if (arguments.length < 1 || !worker || typeof worker !== 'object') {
      throw new TypeError("RTCRtpScriptTransform: worker is required");
    }
    this._worker = worker;
    this._options = arguments.length > 1 ? arguments[1] : undefined;
    var transfer = arguments.length > 2 ? arguments[2] : undefined;
    if (this._options !== undefined && typeof globalThis.structuredClone === 'function') {
      try {
        var clonedOpts = transfer ? globalThis.structuredClone(this._options, { transfer: transfer }) : globalThis.structuredClone(this._options);
        this._options = clonedOpts;
      } catch (_eCloneOpt) {}
    }
    this._sender = null;
    this._receiver = null;
    this._pumped = false;
    this._frameSeq = 1;
    this._emittedFrames = new Set();
    this._writtenFrames = new Set();
    this._transformer = new RTCRtpScriptTransformer(_transformerToken, {
      owner: this,
      options: this._options
    });
    // Queue RTCTransformEvent on the worker global context (dispatch ONCE, avoiding double onrtctransform)
    var self = this;
    setTimeout(function () {
      var wctx = worker._zwWorkerCtx;
      if (!wctx) return;
      var ev = new RTCTransformEvent('rtctransform', { transformer: self._transformer });
      if (typeof wctx.onrtctransform === 'function') {
        try { wctx.onrtctransform.call(wctx, ev); } catch (_eOrt) {}
      } else if (typeof wctx.dispatchEvent === 'function') {
        try { wctx.dispatchEvent(ev); } catch (_eDrt) {}
      }
    }, 0);
  }
  RTCRtpScriptTransform.prototype._enqueueSyntheticFrame = function (kind, frameType, rtpTs) {
    var ctrl = this._transformer && this._transformer._readableController;
    if (!ctrl) return;
    var seq = this._frameSeq++;
    var ts = rtpTs !== undefined ? rtpTs : ((seq * 3000) >>> 0);
    var frame;
    if (kind === 'audio') {
      frame = new RTCEncodedAudioFrame(_frameToken, {
        data: new Uint8Array([0xF8, 0xFF, 0xFE, seq & 0xFF, 1, 2, 3, 4]).buffer,
        metadata: {
          synchronizationSource: (this._sender && this._sender._ssrc) || (this._receiver && this._receiver._ssrc) || 100002,
          payloadType: 111,
          contributingSources: [],
          rtpTimestamp: ts,
          sequenceNumber: seq,
          mimeType: 'audio/opus'
        }
      });
    } else {
      frame = new RTCEncodedVideoFrame(_frameToken, {
        type: frameType || (seq === 1 ? 'key' : 'delta'),
        data: new Uint8Array([0x00, 0x00, 0x01, seq === 1 ? 0x65 : 0x41, seq & 0xFF, 0x88, 0x84, 0x21]).buffer,
        metadata: {
          frameId: seq,
          dependencies: seq === 1 ? [] : [seq - 1],
          width: 640,
          height: 480,
          spatialIndex: 0,
          temporalIndex: 0,
          synchronizationSource: (this._sender && this._sender._ssrc) || (this._receiver && this._receiver._ssrc) || 100001,
          payloadType: 96,
          contributingSources: [],
          rtpTimestamp: ts,
          mimeType: 'video/VP8'
        }
      });
    }
    this._emittedFrames.add(frame);
    try { ctrl.enqueue(frame); } catch (_eEnq) {}
  };
  RTCRtpScriptTransform.prototype._onWrittenChunk = function (chunk) {
    // Enforce write rules: only accept frames originating from this transform's readable, never twice
    if (this._emittedFrames.size > 0 && !this._emittedFrames.has(chunk)) return;
    if (this._writtenFrames.has(chunk)) return;
    this._writtenFrames.add(chunk);
    // Forward written frames from sender transform to peer's receiver transform
    if (!this._sender || !this._sender._pc || !this._sender._pc._peerPc) return;
    var peer = this._sender._pc._peerPc;
    var kind = this._sender._kind;
    for (var i = 0; i < peer._transceivers.length; i++) {
      var tr = peer._transceivers[i];
      if (!tr._stopped && tr._kind === kind && tr._receiver && tr._receiver._transform) {
        var rT = tr._receiver._transform;
        var ctrl = rT._transformer && rT._transformer._readableController;
        if (ctrl && (chunk instanceof RTCEncodedVideoFrame || chunk instanceof RTCEncodedAudioFrame)) {
          var cloned = chunk instanceof RTCEncodedVideoFrame
            ? new RTCEncodedVideoFrame(chunk)
            : new RTCEncodedAudioFrame(chunk);
          try { ctrl.enqueue(cloned); } catch (_eFwd) {}
        }
      }
    }
  };
  RTCRtpScriptTransform.prototype._attachSender = function (sender) {
    this._sender = sender;
    if (sender._pc && sender._pc._connectionState === 'connected') {
      this._kickPump(sender._kind);
    }
  };
  RTCRtpScriptTransform.prototype._attachReceiver = function (receiver) {
    this._receiver = receiver;
  };
  RTCRtpScriptTransform.prototype._kickPump = function (kind) {
    if (this._pumped) return;
    this._pumped = true;
    var self = this;
    setTimeout(function () {
      self._enqueueSyntheticFrame(kind, 'key');
      setTimeout(function () {
        self._enqueueSyntheticFrame(kind, 'delta');
      }, 10);
    }, 5);
  };
  WR.sealInterface(RTCRtpScriptTransform, 'RTCRtpScriptTransform');

  WR.kickTransformsForPc = function (pc) {
    if (!pc || !Array.isArray(pc._transceivers)) return;
    for (var i = 0; i < pc._transceivers.length; i++) {
      var tr = pc._transceivers[i];
      if (tr._stopped) continue;
      if (tr._sender && tr._sender._track && tr._sender._transform && typeof tr._sender._transform._kickPump === 'function') {
        tr._sender._transform._kickPump(tr._kind);
      }
    }
  };

  function KeyFrameRequestEvent(type) {
    if (!(this instanceof KeyFrameRequestEvent)) {
      throw new TypeError("Failed to construct 'KeyFrameRequestEvent': Please use the 'new' operator");
    }
    if (arguments.length < 1) throw new TypeError('KeyFrameRequestEvent: 1 argument required');
    WR.initEvent(this, String(type), {});
    this._rid = arguments[1] !== undefined && arguments[1] !== null ? String(arguments[1]) : null;
  }
  WR.defineGetter(KeyFrameRequestEvent.prototype, 'rid', function () {
    if (!(this instanceof KeyFrameRequestEvent)) throw new TypeError('Illegal invocation');
    return this._rid;
  });
  WR.sealInterface(KeyFrameRequestEvent, 'KeyFrameRequestEvent',
    EventCtor ? EventCtor.prototype : Object.prototype, EventCtor);

  // ===== WebRTC Identity (https://w3c.github.io/webrtc-identity/) =====
  function RTCIdentityAssertion(idp, name) {
    if (!(this instanceof RTCIdentityAssertion)) {
      throw new TypeError("Failed to construct 'RTCIdentityAssertion': Please use the 'new' operator");
    }
    if (arguments.length < 2) {
      throw new TypeError("Failed to construct 'RTCIdentityAssertion': 2 arguments required");
    }
    this._idp = String(idp);
    this._name = String(name);
  }
  WR.defineAccessor(
    RTCIdentityAssertion.prototype,
    'idp',
    function () {
      if (!(this instanceof RTCIdentityAssertion)) throw new TypeError('Illegal invocation');
      return this._idp;
    },
    function (v) {
      if (!(this instanceof RTCIdentityAssertion)) throw new TypeError('Illegal invocation');
      this._idp = String(v);
    }
  );
  WR.defineAccessor(
    RTCIdentityAssertion.prototype,
    'name',
    function () {
      if (!(this instanceof RTCIdentityAssertion)) throw new TypeError('Illegal invocation');
      return this._name;
    },
    function (v) {
      if (!(this instanceof RTCIdentityAssertion)) throw new TypeError('Illegal invocation');
      this._name = String(v);
    }
  );
  WR.sealInterface(RTCIdentityAssertion, 'RTCIdentityAssertion');

  if (typeof globalThis.RTCPeerConnection === 'function') {
    var PCProto = globalThis.RTCPeerConnection.prototype;
    WR.defineGetter(PCProto, 'peerIdentity', function () {
      if (!(this instanceof globalThis.RTCPeerConnection)) return Promise.reject(new TypeError('Illegal invocation'));
      if (!this._peerIdentityPromise) {
        this._peerIdentityPromise = new Promise(function () {});
      }
      return this._peerIdentityPromise;
    });
    WR.defineGetter(PCProto, 'idpLoginUrl', function () {
      if (!(this instanceof globalThis.RTCPeerConnection)) throw new TypeError('Illegal invocation');
      return this._idpLoginUrl !== undefined ? this._idpLoginUrl : null;
    });
    WR.defineGetter(PCProto, 'idpErrorInfo', function () {
      if (!(this instanceof globalThis.RTCPeerConnection)) throw new TypeError('Illegal invocation');
      return this._idpErrorInfo !== undefined ? this._idpErrorInfo : null;
    });
    WR.defineMethod(PCProto, 'setIdentityProvider', function setIdentityProvider(provider) {
      if (!(this instanceof globalThis.RTCPeerConnection)) throw new TypeError('Illegal invocation');
      if (arguments.length < 1) throw new TypeError('setIdentityProvider: 1 argument required');
      var opts = arguments[1] || {};
      this._idpConfig = {
        domain: String(provider),
        protocol: opts.protocol !== undefined ? String(opts.protocol) : 'default',
        usernameHint: opts.usernameHint !== undefined ? String(opts.usernameHint) : undefined,
        peerIdentity: opts.peerIdentity !== undefined ? String(opts.peerIdentity) : undefined
      };
    }, 1);
    WR.defineMethod(PCProto, 'getIdentityAssertion', function getIdentityAssertion() {
      if (!(this instanceof globalThis.RTCPeerConnection)) return Promise.reject(new TypeError('Illegal invocation'));
      if (!this._idpConfig) {
        return Promise.reject(WR.domErr('No identity provider set', 'InvalidStateError'));
      }
      return Promise.resolve(JSON.stringify({ idp: this._idpConfig, assertion: 'zw-assertion' }));
    }, 0);
  }

  WR.defineGlobal('RTCPeerConnection', globalThis.RTCPeerConnection);
  WR.defineGlobal('RTCEncodedVideoFrame', RTCEncodedVideoFrame);
  WR.defineGlobal('RTCEncodedAudioFrame', RTCEncodedAudioFrame);
  WR.defineGlobal('RTCRtpSFrameEncryptor', RTCRtpSFrameEncryptor);
  WR.defineGlobal('RTCRtpSFrameDecryptor', RTCRtpSFrameDecryptor);
  WR.defineGlobal('SFrameEncryptorStream', SFrameEncryptorStream);
  WR.defineGlobal('SFrameDecryptorStream', SFrameDecryptorStream);
  WR.defineGlobal('SFrameTransformErrorEvent', SFrameTransformErrorEvent);
  WR.defineGlobal('RTCRtpScriptTransform', RTCRtpScriptTransform);
  WR.defineGlobal('RTCIdentityAssertion', RTCIdentityAssertion);

  // [Exposed=DedicatedWorker] interfaces: NOT on window, mirrored into Worker wctx by part05.js
  WR.workerOnlyInterfaces = {
    RTCRtpScriptTransformer: RTCRtpScriptTransformer,
    RTCTransformEvent: RTCTransformEvent,
    KeyFrameRequestEvent: KeyFrameRequestEvent
  };

  // Post-part18 microtask relink: part18-exclude-idl.js wraps globalThis.EventTarget / Event / DOMException
  // in a queueMicrotask callback; our microtask runs right after in FIFO order and aligns [[Prototype]] chains.
  if (typeof queueMicrotask === 'function') {
    queueMicrotask(function () {
      var et = globalThis.EventTarget;
      if (typeof et === 'function') {
        ['MediaStream', 'MediaStreamTrack', 'MediaDevices',
         'RTCPeerConnection', 'RTCIceTransport', 'RTCDtlsTransport',
         'RTCSctpTransport', 'RTCDataChannel', 'RTCDTMFSender',
         'RTCRtpSFrameDecryptor', 'SFrameDecryptorStream', 'RTCRtpScriptTransformer'].forEach(function (nm) {
          var c = globalThis[nm];
          if (typeof c === 'function' && Object.getPrototypeOf(c) !== et) {
            try { Object.setPrototypeOf(c, et); } catch (_e1) {}
          }
        });
      }
      var ev = globalThis.Event;
      if (typeof ev === 'function') {
        ['MediaStreamTrackEvent', 'DeviceChangeEvent',
         'RTCPeerConnectionIceEvent', 'RTCPeerConnectionIceErrorEvent',
         'RTCTrackEvent', 'RTCDataChannelEvent', 'RTCDTMFToneChangeEvent',
         'RTCErrorEvent', 'SFrameTransformErrorEvent', 'KeyFrameRequestEvent',
         'RTCTransformEvent'].forEach(function (nm) {
          var c = globalThis[nm];
          if (typeof c === 'function' && Object.getPrototypeOf(c) !== ev) {
            try { Object.setPrototypeOf(c, ev); } catch (_e2) {}
          }
        });
      }
      var de = globalThis.DOMException;
      if (typeof de === 'function') {
        ['OverconstrainedError', 'RTCError'].forEach(function (nm) {
          var c = globalThis[nm];
          if (typeof c === 'function' && Object.getPrototypeOf(c) !== de) {
            try { Object.setPrototypeOf(c, de); } catch (_e3) {}
          }
        });
      }
    });
  }
})();
