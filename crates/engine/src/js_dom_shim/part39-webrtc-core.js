// part39-webrtc-core.js — W3C WebRTC 1.0 core interfaces, transports, RTP, DataChannel, DTMF, Stats & SDP
// Spec: https://w3c.github.io/webrtc-pc/

(function () {
  'use strict';
  if (globalThis.RTCSessionDescription) return;
  var WR = globalThis.__zwWebRtcInternal;
  if (!WR) return;

  var EventTargetCtor = globalThis.EventTarget;
  var EventCtor = globalThis.Event;
  var DOMExceptionCtor = globalThis.DOMException;
  var MessageEventCtor = globalThis.MessageEvent;

  // ===== RTCSessionDescription =====
  var VALID_SDP_TYPES = { offer: 1, pranswer: 1, answer: 1, rollback: 1 };
  function RTCSessionDescription(init) {
    if (!(this instanceof RTCSessionDescription)) {
      throw new TypeError("Failed to construct 'RTCSessionDescription': Please use the 'new' operator");
    }
    if (arguments.length < 1 || !init || typeof init !== 'object') {
      throw new TypeError("Failed to construct 'RTCSessionDescription': descriptionInitDict is required");
    }
    if (init.type === undefined) throw new TypeError("RTCSessionDescription: type is required");
    var t = String(init.type);
    if (!VALID_SDP_TYPES[t]) throw new TypeError("RTCSessionDescription: invalid type '" + t + "'");
    this._type = t;
    this._sdp = init.sdp === undefined ? '' : String(init.sdp);
  }
  WR.defineGetter(RTCSessionDescription.prototype, 'type', function () {
    if (!(this instanceof RTCSessionDescription)) throw new TypeError('Illegal invocation');
    return this._type;
  });
  WR.defineGetter(RTCSessionDescription.prototype, 'sdp', function () {
    if (!(this instanceof RTCSessionDescription)) throw new TypeError('Illegal invocation');
    return this._sdp;
  });
  WR.defineMethod(RTCSessionDescription.prototype, 'toJSON', function toJSON() {
    if (!(this instanceof RTCSessionDescription)) throw new TypeError('Illegal invocation');
    return { type: this._type, sdp: this._sdp };
  }, 0);
  WR.sealInterface(RTCSessionDescription, 'RTCSessionDescription');

  // ===== RTCIceCandidate (with full RFC 5245 candidate attribute parser) =====
  function _parseCandidateString(cand) {
    var out = {
      foundation: null,
      component: null,
      protocol: null,
      priority: null,
      address: null,
      port: null,
      type: null,
      tcpType: null,
      relatedAddress: null,
      relatedPort: null,
      usernameFragment: null
    };
    if (!cand) return out;
    var s = String(cand).trim();
    if (s.indexOf('a=') === 0) s = s.slice(2);
    if (s.indexOf('candidate:') === 0) s = s.slice(10);
    var tok = s.split(/\s+/).filter(Boolean);
    if (tok.length < 8) return out;
    if (!/^[A-Za-z0-9+/]{1,32}$/.test(tok[0])) return out;
    if (!/^\d+$/.test(tok[1])) return out;
    var compNum = parseInt(tok[1], 10);
    if (compNum < 1 || compNum > 256) return out;
    var proto = tok[2].toLowerCase();
    if (proto !== 'udp' && proto !== 'tcp') return out;
    if (!/^\d+$/.test(tok[3])) return out;
    var prio = parseInt(tok[3], 10);
    if (!Number.isFinite(prio) || prio < 0 || prio > 4294967295) return out;
    var addr = tok[4];
    if (!addr || /\s/.test(addr)) return out;
    if (!/^\d+$/.test(tok[5])) return out;
    var port = parseInt(tok[5], 10);
    if (!Number.isFinite(port) || port < 0 || port > 65535) return out;
    if (tok[6] !== 'typ') return out;
    var ct = tok[7].toLowerCase();
    if (ct !== 'host' && ct !== 'srflx' && ct !== 'prflx' && ct !== 'relay') return out;

    var raddr = null, rport = null, tcpType = null, ufrag = null;
    for (var i = 8; i + 1 < tok.length; i += 2) {
      var k = tok[i];
      var v = tok[i + 1];
      if (k === 'raddr') raddr = v;
      else if (k === 'rport') {
        if (!/^\d+$/.test(v)) return out;
        var rp = parseInt(v, 10);
        if (!Number.isFinite(rp) || rp < 0 || rp > 65535) return out;
        rport = rp;
      } else if (k === 'tcptype') {
        var tt = v.toLowerCase();
        if (tt === 'active' || tt === 'passive' || tt === 'so') tcpType = tt;
        else return out;
      } else if (k === 'ufrag') {
        ufrag = v;
      }
    }
    if ((ct === 'srflx' || ct === 'prflx' || ct === 'relay') && (raddr === null || rport === null)) {
      return out;
    }
    if (proto === 'tcp' && tcpType === null) return out;
    out.foundation = tok[0];
    out.component = compNum === 1 ? 'rtp' : (compNum === 2 ? 'rtcp' : null);
    out.protocol = proto;
    out.priority = prio >>> 0;
    out.address = addr;
    out.port = port;
    out.type = ct;
    out.relatedAddress = raddr;
    out.relatedPort = rport;
    out.tcpType = tcpType;
    out.usernameFragment = ufrag;
    return out;
  }

  function RTCIceCandidate() {
    var init = arguments[0];
    if (!(this instanceof RTCIceCandidate)) {
      throw new TypeError("Failed to construct 'RTCIceCandidate': Please use the 'new' operator");
    }
    if (init === undefined || init === null) init = {};
    if (typeof init !== 'object') {
      throw new TypeError("Failed to construct 'RTCIceCandidate': candidateInitDict must be a dictionary");
    }
    var sdpMid = (init.sdpMid === undefined || init.sdpMid === null) ? null : String(init.sdpMid);
    var sdpMLineIndex = (init.sdpMLineIndex === undefined || init.sdpMLineIndex === null)
      ? null : ((Number(init.sdpMLineIndex) >>> 0) & 0xFFFF);
    if (sdpMid === null && sdpMLineIndex === null) {
      throw new TypeError("Failed to construct 'RTCIceCandidate': sdpMid and sdpMLineIndex cannot both be null");
    }
    var candStr = init.candidate === undefined ? '' : String(init.candidate);
    var parsed = _parseCandidateString(candStr);
    this._candidate = candStr;
    this._sdpMid = sdpMid;
    this._sdpMLineIndex = sdpMLineIndex;
    this._foundation = parsed.foundation;
    this._component = parsed.component;
    this._priority = parsed.priority;
    this._address = parsed.address;
    this._protocol = parsed.protocol;
    this._port = parsed.port;
    this._type = parsed.type;
    this._tcpType = parsed.tcpType;
    this._relatedAddress = parsed.relatedAddress;
    this._relatedPort = parsed.relatedPort;
    this._usernameFragment = (init.usernameFragment !== undefined && init.usernameFragment !== null)
      ? String(init.usernameFragment) : null;
    this._relayProtocol = (init.relayProtocol !== undefined && init.relayProtocol !== null)
      ? String(init.relayProtocol) : null;
    this._url = (init.url !== undefined && init.url !== null) ? String(init.url) : null;
  }
  ['candidate', 'sdpMid', 'sdpMLineIndex', 'foundation', 'component', 'priority',
   'address', 'protocol', 'port', 'type', 'tcpType', 'relatedAddress', 'relatedPort',
   'usernameFragment', 'relayProtocol', 'url'].forEach(function (prop) {
    var slot = '_' + prop;
    WR.defineGetter(RTCIceCandidate.prototype, prop, function () {
      if (!(this instanceof RTCIceCandidate)) throw new TypeError('Illegal invocation');
      return this[slot];
    });
  });
  WR.defineMethod(RTCIceCandidate.prototype, 'toJSON', function toJSON() {
    if (!(this instanceof RTCIceCandidate)) throw new TypeError('Illegal invocation');
    return {
      candidate: this._candidate,
      sdpMid: this._sdpMid,
      sdpMLineIndex: this._sdpMLineIndex,
      usernameFragment: this._usernameFragment
    };
  }, 0);
  WR.sealInterface(RTCIceCandidate, 'RTCIceCandidate');

  // ===== Events: RTCPeerConnectionIceEvent, RTCPeerConnectionIceErrorEvent, RTCTrackEvent, RTCDataChannelEvent, RTCDTMFToneChangeEvent, RTCError, RTCErrorEvent =====
  function RTCPeerConnectionIceEvent(type) {
    var init = arguments[1] || {};
    if (!(this instanceof RTCPeerConnectionIceEvent)) {
      throw new TypeError("Failed to construct 'RTCPeerConnectionIceEvent': Please use the 'new' operator");
    }
    if (arguments.length < 1) throw new TypeError("RTCPeerConnectionIceEvent: 1 argument required");
    WR.initEvent(this, String(type), init);
    this._candidate = (init && init.candidate instanceof RTCIceCandidate) ? init.candidate : null;
    this._url = (init && init.url !== undefined && init.url !== null) ? String(init.url) : null;
  }
  WR.defineGetter(RTCPeerConnectionIceEvent.prototype, 'candidate', function () {
    if (!(this instanceof RTCPeerConnectionIceEvent)) throw new TypeError('Illegal invocation');
    return this._candidate;
  });
  WR.defineGetter(RTCPeerConnectionIceEvent.prototype, 'url', function () {
    if (!(this instanceof RTCPeerConnectionIceEvent)) throw new TypeError('Illegal invocation');
    return this._url;
  });
  WR.sealInterface(RTCPeerConnectionIceEvent, 'RTCPeerConnectionIceEvent',
    EventCtor ? EventCtor.prototype : Object.prototype, EventCtor);

  function RTCPeerConnectionIceErrorEvent(type, init) {
    if (!(this instanceof RTCPeerConnectionIceErrorEvent)) {
      throw new TypeError("Failed to construct 'RTCPeerConnectionIceErrorEvent': Please use the 'new' operator");
    }
    if (arguments.length < 2 || !init || typeof init !== 'object' || init.errorCode === undefined) {
      throw new TypeError("RTCPeerConnectionIceErrorEvent: errorCode is required");
    }
    WR.initEvent(this, String(type), init);
    this._address = (init.address !== undefined && init.address !== null) ? String(init.address) : null;
    this._port = (init.port !== undefined && init.port !== null) ? ((Number(init.port) >>> 0) & 0xFFFF) : null;
    this._url = init.url === undefined ? '' : String(init.url);
    this._errorCode = (Number(init.errorCode) >>> 0) & 0xFFFF;
    this._errorText = init.errorText === undefined ? '' : String(init.errorText);
  }
  ['address', 'port', 'url', 'errorCode', 'errorText'].forEach(function (prop) {
    var slot = '_' + prop;
    WR.defineGetter(RTCPeerConnectionIceErrorEvent.prototype, prop, function () {
      if (!(this instanceof RTCPeerConnectionIceErrorEvent)) throw new TypeError('Illegal invocation');
      return this[slot];
    });
  });
  WR.sealInterface(RTCPeerConnectionIceErrorEvent, 'RTCPeerConnectionIceErrorEvent',
    EventCtor ? EventCtor.prototype : Object.prototype, EventCtor);

  var VALID_ERROR_DETAILS = {
    'data-channel-failure': 1, 'dtls-failure': 1, 'fingerprint-failure': 1,
    'sctp-failure': 1, 'sdp-syntax-error': 1,
    'hardware-encoder-not-available': 1, 'hardware-encoder-error': 1
  };
  function RTCError(init) {
    var message = arguments.length > 1 && arguments[1] !== undefined ? String(arguments[1]) : '';
    if (!(this instanceof RTCError)) {
      throw new TypeError("Failed to construct 'RTCError': Please use the 'new' operator");
    }
    if (arguments.length < 1 || !init || typeof init !== 'object' || init.errorDetail === undefined) {
      throw new TypeError("RTCError: errorDetail is required");
    }
    var detail = String(init.errorDetail);
    if (!VALID_ERROR_DETAILS[detail]) {
      throw new TypeError("RTCError: invalid errorDetail '" + detail + "'");
    }
    var obj = this;
    if (DOMExceptionCtor) {
      try {
        obj = new DOMExceptionCtor(message, 'OperationError');
        Object.setPrototypeOf(obj, RTCError.prototype);
      } catch (_e) {
        obj = this;
        obj.name = 'OperationError';
        obj.message = message;
      }
    } else {
      obj.name = 'OperationError';
      obj.message = message;
    }
    obj._errorDetail = detail;
    obj._sdpLineNumber = init.sdpLineNumber !== undefined ? (init.sdpLineNumber | 0) : null;
    obj._sctpCauseCode = init.sctpCauseCode !== undefined ? (init.sctpCauseCode | 0) : null;
    obj._receivedAlert = init.receivedAlert !== undefined ? (init.receivedAlert >>> 0) : null;
    obj._sentAlert = init.sentAlert !== undefined ? (init.sentAlert >>> 0) : null;
    obj._httpRequestStatusCode = init.httpRequestStatusCode !== undefined ? (init.httpRequestStatusCode | 0) : null;
    return obj;
  }
  ['errorDetail', 'sdpLineNumber', 'sctpCauseCode', 'receivedAlert', 'sentAlert', 'httpRequestStatusCode'].forEach(function (prop) {
    var slot = '_' + prop;
    WR.defineGetter(RTCError.prototype, prop, function () {
      if (!(this instanceof RTCError)) throw new TypeError('Illegal invocation');
      return this[slot];
    });
  });
  WR.sealInterface(RTCError, 'RTCError',
    DOMExceptionCtor ? DOMExceptionCtor.prototype : Error.prototype,
    DOMExceptionCtor || Error);

  function RTCErrorEvent(type, init) {
    if (!(this instanceof RTCErrorEvent)) {
      throw new TypeError("Failed to construct 'RTCErrorEvent': Please use the 'new' operator");
    }
    if (arguments.length < 2 || !init || typeof init !== 'object' || !(init.error instanceof RTCError)) {
      throw new TypeError("RTCErrorEvent: error (RTCError) is required");
    }
    WR.initEvent(this, String(type), init);
    this._error = init.error;
  }
  WR.defineGetter(RTCErrorEvent.prototype, 'error', function () {
    if (!(this instanceof RTCErrorEvent)) throw new TypeError('Illegal invocation');
    return this._error;
  });
  WR.sealInterface(RTCErrorEvent, 'RTCErrorEvent',
    EventCtor ? EventCtor.prototype : Object.prototype, EventCtor);

  function RTCDTMFToneChangeEvent(type) {
    var init = arguments[1] || {};
    if (!(this instanceof RTCDTMFToneChangeEvent)) {
      throw new TypeError("Failed to construct 'RTCDTMFToneChangeEvent': Please use the 'new' operator");
    }
    if (arguments.length < 1) throw new TypeError("RTCDTMFToneChangeEvent: 1 argument required");
    WR.initEvent(this, String(type), init);
    this._tone = (init && init.tone !== undefined) ? String(init.tone) : '';
  }
  WR.defineGetter(RTCDTMFToneChangeEvent.prototype, 'tone', function () {
    if (!(this instanceof RTCDTMFToneChangeEvent)) throw new TypeError('Illegal invocation');
    return this._tone;
  });
  WR.sealInterface(RTCDTMFToneChangeEvent, 'RTCDTMFToneChangeEvent',
    EventCtor ? EventCtor.prototype : Object.prototype, EventCtor);

  // ===== RTCCertificate =====
  var _certToken = {};
  function _makeFingerprintHex(seed) {
    var parts = [];
    for (var i = 0; i < 32; i++) {
      var b = ((seed * 37 + i * 73 + 19) & 0xFF);
      parts.push((b < 16 ? '0' : '') + b.toString(16).toUpperCase());
    }
    return parts.join(':');
  }
  function RTCCertificate() {
    if (arguments[0] !== _certToken) {
      throw new TypeError("Failed to construct 'RTCCertificate': Illegal constructor");
    }
    var opts = arguments[1] || {};
    this._expires = opts.expires !== undefined ? opts.expires : (Date.now() + 30 * 86400 * 1000);
    this._fingerprint = opts.fingerprint || _makeFingerprintHex(opts.seed || 1);
    this._der = opts.der || new Uint8Array([0x30, 0x82, 0x01, 0x22, 0x30, 0x0D, 0x06, 0x09]).buffer;
  }
  WR.defineGetter(RTCCertificate.prototype, 'expires', function () {
    if (!(this instanceof RTCCertificate)) throw new TypeError('Illegal invocation');
    return this._expires;
  });
  WR.defineMethod(RTCCertificate.prototype, 'getFingerprints', function getFingerprints() {
    if (!(this instanceof RTCCertificate)) throw new TypeError('Illegal invocation');
    return [{ algorithm: 'sha-256', value: this._fingerprint }];
  }, 0);
  RTCCertificate.prototype._zwWebCodecsClone = function () {
    return new RTCCertificate(_certToken, {
      expires: this._expires,
      fingerprint: this._fingerprint,
      der: this._der.slice(0)
    });
  };
  WR.sealInterface(RTCCertificate, 'RTCCertificate');

  // ===== RTCIceCandidatePair / RTCIceTransport / RTCDtlsTransport / RTCSctpTransport =====
  var _transportToken = {};
  function RTCIceCandidatePair() {
    if (arguments[0] !== _transportToken) {
      throw new TypeError("Failed to construct 'RTCIceCandidatePair': Illegal constructor");
    }
    Object.defineProperty(this, '_local', { value: arguments[1], writable: true, enumerable: false, configurable: true });
    Object.defineProperty(this, '_remote', { value: arguments[2], writable: true, enumerable: false, configurable: true });
  }
  WR.defineGetter(RTCIceCandidatePair.prototype, 'local', function () {
    if (!(this instanceof RTCIceCandidatePair)) throw new TypeError('Illegal invocation');
    return this._local;
  });
  WR.defineGetter(RTCIceCandidatePair.prototype, 'remote', function () {
    if (!(this instanceof RTCIceCandidatePair)) throw new TypeError('Illegal invocation');
    return this._remote;
  });
  WR.sealInterface(RTCIceCandidatePair, 'RTCIceCandidatePair');

  var _iceTransportSeq = 1;
  function RTCIceTransport() {
    if (!(this instanceof RTCIceTransport)) {
      throw new TypeError("Failed to construct 'RTCIceTransport': Please use the 'new' operator");
    }
    var fromPc = arguments[0] === _transportToken;
    WR.initEventTarget(this);
    this._role = fromPc ? 'unknown' : null;
    this._component = 'rtp';
    this._state = 'new';
    this._gatheringState = 'new';
    this._localCandidates = [];
    this._remoteCandidates = [];
    this._selectedPair = null;
    var id = _iceTransportSeq++;
    this._localParams = fromPc ? null : {
      usernameFragment: 'iceu' + id,
      password: 'icepassword00000000000' + id
    };
    this._remoteParams = null;
  }
  WR.defineGetter(RTCIceTransport.prototype, 'role', function () {
    if (!(this instanceof RTCIceTransport)) throw new TypeError('Illegal invocation');
    return this._role;
  });
  WR.defineGetter(RTCIceTransport.prototype, 'component', function () {
    if (!(this instanceof RTCIceTransport)) throw new TypeError('Illegal invocation');
    return this._component;
  });
  WR.defineGetter(RTCIceTransport.prototype, 'state', function () {
    if (!(this instanceof RTCIceTransport)) throw new TypeError('Illegal invocation');
    return this._state;
  });
  WR.defineGetter(RTCIceTransport.prototype, 'gatheringState', function () {
    if (!(this instanceof RTCIceTransport)) throw new TypeError('Illegal invocation');
    return this._gatheringState;
  });
  WR.defineMethod(RTCIceTransport.prototype, 'getLocalCandidates', function getLocalCandidates() {
    if (!(this instanceof RTCIceTransport)) throw new TypeError('Illegal invocation');
    return this._localCandidates.slice();
  }, 0);
  WR.defineMethod(RTCIceTransport.prototype, 'getRemoteCandidates', function getRemoteCandidates() {
    if (!(this instanceof RTCIceTransport)) throw new TypeError('Illegal invocation');
    return this._remoteCandidates.slice();
  }, 0);
  WR.defineMethod(RTCIceTransport.prototype, 'getSelectedCandidatePair', function getSelectedCandidatePair() {
    if (!(this instanceof RTCIceTransport)) throw new TypeError('Illegal invocation');
    if (this._state === 'new' || this._state === 'closed') return null;
    return this._selectedPair;
  }, 0);
  WR.defineMethod(RTCIceTransport.prototype, 'getLocalParameters', function getLocalParameters() {
    if (!(this instanceof RTCIceTransport)) throw new TypeError('Illegal invocation');
    return this._localParams ? Object.assign({}, this._localParams) : null;
  }, 0);
  WR.defineMethod(RTCIceTransport.prototype, 'getRemoteParameters', function getRemoteParameters() {
    if (!(this instanceof RTCIceTransport)) throw new TypeError('Illegal invocation');
    return this._remoteParams ? Object.assign({}, this._remoteParams) : null;
  }, 0);
  // W3C webrtc-ice extensions: gather(), start(), stop(), addRemoteCandidate()
  WR.defineMethod(RTCIceTransport.prototype, 'gather', function gather(options) {
    if (!(this instanceof RTCIceTransport)) throw new TypeError('Illegal invocation');
    if (this._state === 'closed' || this._gatheringState !== 'new') {
      throw WR.domErr('Cannot gather on closed or already-gathering RTCIceTransport', 'InvalidStateError');
    }
    options = options === undefined ? {} : options;
    if (options === null || typeof options !== 'object') throw new TypeError('RTCIceGatherOptions must be a dictionary');
    if (options.gatherPolicy !== undefined && options.gatherPolicy !== 'all' && options.gatherPolicy !== 'relay') {
      throw new TypeError("Invalid gatherPolicy: '" + options.gatherPolicy + "'");
    }
    if (options.iceServers !== undefined) {
      if (options.iceServers === null || typeof options.iceServers !== 'object' || typeof options.iceServers[Symbol.iterator] !== 'function') {
        throw new TypeError('iceServers must be a sequence');
      }
      if (typeof WR.validateIceServers === 'function') {
        WR.validateIceServers(options.iceServers);
      }
    }
    this._gatheringState = 'gathering';
    var self = this;
    setTimeout(function () {
      if (self._state === 'closed') return;
      if (options.gatherPolicy !== 'relay') {
        var ufrag = (self._localParams && self._localParams.usernameFragment) || 'iceu1';
        var cand = new RTCIceCandidate({
          candidate: 'candidate:1 1 udp 2122260223 127.0.0.1 54321 typ host generation 0 ufrag ' + ufrag,
          sdpMid: '0',
          sdpMLineIndex: 0,
          usernameFragment: ufrag
        });
        self._localCandidates.push(cand);
        WR.fireEvent(self, new RTCPeerConnectionIceEvent('icecandidate', { candidate: cand }));
      }
      setTimeout(function () {
        if (self._state === 'closed') return;
        WR.fireEvent(self, new RTCPeerConnectionIceEvent('icecandidate', { candidate: null }));
        self._gatheringState = 'complete';
        WR.fireEvent(self, EventCtor ? new EventCtor('gatheringstatechange') : { type: 'gatheringstatechange' });
      }, 0);
    }, 0);
  }, 0);
  WR.defineMethod(RTCIceTransport.prototype, 'start', function start(remoteParameters, role) {
    if (!(this instanceof RTCIceTransport)) throw new TypeError('Illegal invocation');
    if (this._state === 'closed') throw WR.domErr('RTCIceTransport is closed', 'InvalidStateError');
    if (!remoteParameters || typeof remoteParameters !== 'object' ||
        typeof remoteParameters.usernameFragment !== 'string' || typeof remoteParameters.password !== 'string') {
      throw new TypeError('start requires valid RTCIceParameters');
    }
    if (!/^[A-Za-z0-9+/]{4,256}$/.test(remoteParameters.usernameFragment)) {
      throw WR.domErr('Invalid ICE usernameFragment syntax', 'SyntaxError');
    }
    if (!/^[A-Za-z0-9+/]{22,256}$/.test(remoteParameters.password)) {
      throw WR.domErr('Invalid ICE password syntax', 'SyntaxError');
    }
    var r = role === undefined ? 'controlled' : String(role);
    if (r !== 'controlling' && r !== 'controlled') throw new TypeError("Invalid RTCIceRole: '" + r + "'");
    if (this._role !== null && this._role !== 'unknown' && this._role !== r) {
      throw WR.domErr('Cannot change RTCIceTransport role', 'InvalidStateError');
    }
    var changed = this._remoteParams !== null &&
      (this._remoteParams.usernameFragment !== remoteParameters.usernameFragment ||
       this._remoteParams.password !== remoteParameters.password);
    this._role = r;
    this._remoteParams = { usernameFragment: remoteParameters.usernameFragment, password: remoteParameters.password };
    if (changed) {
      this._remoteCandidates = [];
      this._selectedPair = null;
      this._state = 'new';
      return;
    }
    if (this._state === 'new' && this._remoteCandidates.length > 0) {
      this._state = 'checking';
      WR.fireEvent(this, EventCtor ? new EventCtor('statechange') : { type: 'statechange' });
    }
    var self = this;
    setTimeout(function () {
      if (self._state === 'closed') return;
      if (self._localCandidates.length > 0 && self._remoteCandidates.length > 0) {
        self._selectedPair = new RTCIceCandidatePair(_transportToken, self._localCandidates[0], self._remoteCandidates[0]);
        if (self._state !== 'connected') {
          self._state = 'connected';
          WR.fireEvent(self, EventCtor ? new EventCtor('selectedcandidatepairchange') : { type: 'selectedcandidatepairchange' });
          WR.fireEvent(self, EventCtor ? new EventCtor('statechange') : { type: 'statechange' });
        }
      }
    }, 0);
  }, 0);
  WR.defineMethod(RTCIceTransport.prototype, 'stop', function stop() {
    if (!(this instanceof RTCIceTransport)) throw new TypeError('Illegal invocation');
    if (this._state === 'closed') return;
    this._state = 'closed';
    this._selectedPair = null;
  }, 0);
  WR.defineMethod(RTCIceTransport.prototype, 'addRemoteCandidate', function addRemoteCandidate(candInit) {
    if (!(this instanceof RTCIceTransport)) throw new TypeError('Illegal invocation');
    if (this._state === 'closed') throw WR.domErr('RTCIceTransport is closed', 'InvalidStateError');
    if (!candInit) return;
    var cand = candInit instanceof RTCIceCandidate ? candInit : new RTCIceCandidate({
      candidate: candInit.candidate || '',
      sdpMid: '0',
      sdpMLineIndex: 0
    });
    if (cand._candidate && cand._foundation === null) {
      throw WR.domErr('Invalid remote ICE candidate', 'OperationError');
    }
    if (cand._candidate) {
      this._remoteCandidates.push(cand);
      if (this._remoteParams !== null && this._state === 'new') {
        this._state = 'checking';
        WR.fireEvent(this, EventCtor ? new EventCtor('statechange') : { type: 'statechange' });
      }
      if (this._state === 'checking' && this._localCandidates.length > 0) {
        var self = this;
        setTimeout(function () {
          if (self._state === 'closed' || self._state === 'connected') return;
          self._selectedPair = new RTCIceCandidatePair(_transportToken, self._localCandidates[0], cand);
          self._state = 'connected';
          WR.fireEvent(self, EventCtor ? new EventCtor('selectedcandidatepairchange') : { type: 'selectedcandidatepairchange' });
          WR.fireEvent(self, EventCtor ? new EventCtor('statechange') : { type: 'statechange' });
        }, 0);
      }
    }
  }, 0);
  WR.defineEventHandler(RTCIceTransport.prototype, RTCIceTransport, 'statechange');
  WR.defineEventHandler(RTCIceTransport.prototype, RTCIceTransport, 'gatheringstatechange');
  WR.defineEventHandler(RTCIceTransport.prototype, RTCIceTransport, 'selectedcandidatepairchange');
  WR.defineEventHandler(RTCIceTransport.prototype, RTCIceTransport, 'icecandidate');
  WR.defineEventHandler(RTCIceTransport.prototype, RTCIceTransport, 'icecandidateerror');
  WR.sealInterface(RTCIceTransport, 'RTCIceTransport',
    EventTargetCtor ? EventTargetCtor.prototype : Object.prototype, EventTargetCtor);

  function RTCDtlsTransport() {
    if (arguments[0] !== _transportToken) {
      throw new TypeError("Failed to construct 'RTCDtlsTransport': Illegal constructor");
    }
    WR.initEventTarget(this);
    this._iceTransport = arguments[1] || new RTCIceTransport(_transportToken);
    this._state = 'new';
    this._remoteCerts = [];
  }
  WR.defineGetter(RTCDtlsTransport.prototype, 'iceTransport', function () {
    if (!(this instanceof RTCDtlsTransport)) throw new TypeError('Illegal invocation');
    return this._iceTransport;
  });
  WR.defineGetter(RTCDtlsTransport.prototype, 'state', function () {
    if (!(this instanceof RTCDtlsTransport)) throw new TypeError('Illegal invocation');
    return this._state;
  });
  WR.defineMethod(RTCDtlsTransport.prototype, 'getRemoteCertificates', function getRemoteCertificates() {
    if (!(this instanceof RTCDtlsTransport)) throw new TypeError('Illegal invocation');
    return this._remoteCerts.map(function (b) { return b.slice(0); });
  }, 0);
  WR.defineEventHandler(RTCDtlsTransport.prototype, RTCDtlsTransport, 'statechange');
  WR.defineEventHandler(RTCDtlsTransport.prototype, RTCDtlsTransport, 'error');
  WR.sealInterface(RTCDtlsTransport, 'RTCDtlsTransport',
    EventTargetCtor ? EventTargetCtor.prototype : Object.prototype, EventTargetCtor);

  function RTCSctpTransport() {
    if (arguments[0] !== _transportToken) {
      throw new TypeError("Failed to construct 'RTCSctpTransport': Illegal constructor");
    }
    WR.initEventTarget(this);
    this._transport = arguments[1];
    this._state = 'connecting';
    this._maxMessageSize = 262144;
    this._maxChannels = 65535;
  }
  WR.defineGetter(RTCSctpTransport.prototype, 'transport', function () {
    if (!(this instanceof RTCSctpTransport)) throw new TypeError('Illegal invocation');
    return this._transport;
  });
  WR.defineGetter(RTCSctpTransport.prototype, 'state', function () {
    if (!(this instanceof RTCSctpTransport)) throw new TypeError('Illegal invocation');
    return this._state;
  });
  WR.defineGetter(RTCSctpTransport.prototype, 'maxMessageSize', function () {
    if (!(this instanceof RTCSctpTransport)) throw new TypeError('Illegal invocation');
    return this._maxMessageSize;
  });
  WR.defineGetter(RTCSctpTransport.prototype, 'maxChannels', function () {
    if (!(this instanceof RTCSctpTransport)) throw new TypeError('Illegal invocation');
    return this._maxChannels;
  });
  WR.defineEventHandler(RTCSctpTransport.prototype, RTCSctpTransport, 'statechange');
  WR.sealInterface(RTCSctpTransport, 'RTCSctpTransport',
    EventTargetCtor ? EventTargetCtor.prototype : Object.prototype, EventTargetCtor);

  // ===== RTCDataChannel & RTCDataChannelEvent =====
  var _dcToken = {};
  function RTCDataChannel() {
    if (arguments[0] !== _dcToken) {
      throw new TypeError("Failed to construct 'RTCDataChannel': Illegal constructor");
    }
    WR.initEventTarget(this);
    var opts = arguments[1] || {};
    this._pc = opts.pc || null;
    this._label = String(opts.label || '');
    this._ordered = opts.ordered !== undefined ? Boolean(opts.ordered) : true;
    this._maxPacketLifeTime = opts.maxPacketLifeTime !== undefined ? opts.maxPacketLifeTime : null;
    this._maxRetransmits = opts.maxRetransmits !== undefined ? opts.maxRetransmits : null;
    this._protocol = opts.protocol !== undefined ? String(opts.protocol) : '';
    this._negotiated = Boolean(opts.negotiated);
    this._id = opts.id !== undefined ? opts.id : null;
    this._readyState = opts.readyState || 'connecting';
    this._bufferedAmount = 0;
    this._bufferedAmountLowThreshold = 0;
    this._binaryType = 'arraybuffer';
    this._peer = null;
    this._messagesSent = 0;
    this._bytesSent = 0;
    this._messagesReceived = 0;
    this._bytesReceived = 0;
  }
  ['label', 'ordered', 'maxPacketLifeTime', 'maxRetransmits', 'protocol', 'negotiated', 'id', 'readyState', 'bufferedAmount'].forEach(function (prop) {
    var slot = '_' + prop;
    WR.defineGetter(RTCDataChannel.prototype, prop, function () {
      if (!(this instanceof RTCDataChannel)) throw new TypeError('Illegal invocation');
      return this[slot];
    });
  });
  WR.defineAccessor(
    RTCDataChannel.prototype,
    'bufferedAmountLowThreshold',
    function () {
      if (!(this instanceof RTCDataChannel)) throw new TypeError('Illegal invocation');
      return this._bufferedAmountLowThreshold;
    },
    function (v) {
      if (!(this instanceof RTCDataChannel)) throw new TypeError('Illegal invocation');
      var n = Number(v);
      if (!Number.isFinite(n) || n < 0 || n > 0xFFFFFFFF) throw new TypeError('bufferedAmountLowThreshold out of range');
      this._bufferedAmountLowThreshold = Math.trunc(n) >>> 0;
    }
  );
  WR.defineAccessor(
    RTCDataChannel.prototype,
    'binaryType',
    function () {
      if (!(this instanceof RTCDataChannel)) throw new TypeError('Illegal invocation');
      return this._binaryType;
    },
    function (v) {
      if (!(this instanceof RTCDataChannel)) throw new TypeError('Illegal invocation');
      var s = String(v);
      if (s !== 'blob' && s !== 'arraybuffer') {
        throw WR.domErr("Invalid binaryType: '" + s + "'", 'SyntaxError');
      }
      this._binaryType = s;
    }
  );
  WR.defineEventHandler(RTCDataChannel.prototype, RTCDataChannel, 'open');
  WR.defineEventHandler(RTCDataChannel.prototype, RTCDataChannel, 'bufferedamountlow');
  WR.defineEventHandler(RTCDataChannel.prototype, RTCDataChannel, 'error');
  WR.defineEventHandler(RTCDataChannel.prototype, RTCDataChannel, 'closing');
  WR.defineEventHandler(RTCDataChannel.prototype, RTCDataChannel, 'close');
  WR.defineEventHandler(RTCDataChannel.prototype, RTCDataChannel, 'message');

  WR.defineMethod(RTCDataChannel.prototype, 'close', function close() {
    if (!(this instanceof RTCDataChannel)) throw new TypeError('Illegal invocation');
    if (this._readyState === 'closed' || this._readyState === 'closing') return;
    this._readyState = 'closing';
    var self = this;
    var peer = this._peer;
    Promise.resolve().then(function () {
      if (self._readyState !== 'closed') {
        self._readyState = 'closed';
        WR.fireEvent(self, EventCtor ? new EventCtor('close') : { type: 'close' });
      }
      if (peer && peer._readyState !== 'closed') {
        if (peer._readyState === 'open') {
          peer._readyState = 'closing';
          WR.fireEvent(peer, EventCtor ? new EventCtor('closing') : { type: 'closing' });
        }
        peer._readyState = 'closed';
        WR.fireEvent(peer, EventCtor ? new EventCtor('close') : { type: 'close' });
      }
    });
  }, 0);

  WR.defineMethod(RTCDataChannel.prototype, 'send', function send(data) {
    if (!(this instanceof RTCDataChannel)) throw new TypeError('Illegal invocation');
    if (arguments.length < 1) throw new TypeError("Failed to execute 'send': 1 argument required");
    if (this._readyState !== 'open') {
      throw WR.domErr("RTCDataChannel.readyState is not 'open'", 'InvalidStateError');
    }
    var payload, isBinary = false, byteLen = 0;
    if (typeof data === 'string') {
      payload = data;
      byteLen = typeof TextEncoder === 'function' ? new TextEncoder().encode(data).length : data.length;
    } else if (data instanceof ArrayBuffer) {
      isBinary = true;
      byteLen = data.byteLength;
      payload = data.slice(0);
    } else if (ArrayBuffer.isView(data)) {
      isBinary = true;
      byteLen = data.byteLength;
      payload = data.buffer.slice(data.byteOffset, data.byteOffset + data.byteLength);
    } else if (typeof globalThis.Blob === 'function' && data instanceof globalThis.Blob) {
      isBinary = true;
      byteLen = data.size;
      payload = data;
    } else {
      payload = String(data);
      byteLen = payload.length;
    }

    var maxMsg = (this._pc && this._pc._sctp && this._pc._sctp._maxMessageSize) || 262144;
    if (byteLen > maxMsg) {
      throw new TypeError('Message size (' + byteLen + ') exceeds maxMessageSize (' + maxMsg + ')');
    }
    this._messagesSent++;
    this._bytesSent += byteLen;
    var prevBuffered = this._bufferedAmount;
    this._bufferedAmount += byteLen;
    var self = this;
    var peer = this._peer;

    function _deliver(ab) {
      setTimeout(function () {
        self._bufferedAmount = Math.max(0, self._bufferedAmount - byteLen);
        if (prevBuffered + byteLen > self._bufferedAmountLowThreshold &&
            self._bufferedAmount <= self._bufferedAmountLowThreshold) {
          WR.fireEvent(self, EventCtor ? new EventCtor('bufferedamountlow') : { type: 'bufferedamountlow' });
        }
        var targetPeer = self._peer || peer;
        if (!targetPeer || targetPeer._readyState === 'closed' || targetPeer._readyState === 'closing') return;
        targetPeer._messagesReceived++;
        targetPeer._bytesReceived += byteLen;
        var outData = ab;
        if (isBinary) {
          if (targetPeer._binaryType === 'blob' && typeof globalThis.Blob === 'function') {
            outData = new globalThis.Blob([ab]);
          } else {
            outData = ab instanceof ArrayBuffer ? ab : ab.buffer;
          }
        }
        var ev = MessageEventCtor
          ? new MessageEventCtor('message', { data: outData })
          : { type: 'message', data: outData };
        WR.fireEvent(targetPeer, ev);
      }, 0);
    }

    if (isBinary && typeof globalThis.Blob === 'function' && payload instanceof globalThis.Blob) {
      if (typeof payload.arrayBuffer === 'function') {
        payload.arrayBuffer().then(_deliver);
      } else {
        _deliver(new ArrayBuffer(0));
      }
    } else {
      _deliver(payload);
    }
  }, 1);
  // Transferable support for Worker postMessage(dc, [dc]) (W3C WebRTC §6.2)
  RTCDataChannel.prototype._zwWebCodecsClone = function () {
    var clone = new RTCDataChannel(_dcToken, {
      pc: this._pc,
      label: this._label,
      ordered: this._ordered,
      maxPacketLifeTime: this._maxPacketLifeTime,
      maxRetransmits: this._maxRetransmits,
      protocol: this._protocol,
      negotiated: this._negotiated,
      id: this._id,
      readyState: this._readyState
    });
    clone._binaryType = this._binaryType;
    clone._bufferedAmount = this._bufferedAmount;
    clone._bufferedAmountLowThreshold = this._bufferedAmountLowThreshold;
    clone._messagesSent = this._messagesSent;
    clone._bytesSent = this._bytesSent;
    clone._messagesReceived = this._messagesReceived;
    clone._bytesReceived = this._bytesReceived;
    clone._peer = this._peer;
    if (this._peer) this._peer._peer = clone;
    if (this._pc && Array.isArray(this._pc._dataChannels)) {
      var idx = this._pc._dataChannels.indexOf(this);
      if (idx >= 0) this._pc._dataChannels[idx] = clone;
    }
    return clone;
  };
  WR.sealInterface(RTCDataChannel, 'RTCDataChannel',
    EventTargetCtor ? EventTargetCtor.prototype : Object.prototype, EventTargetCtor);

  function RTCDataChannelEvent(type, init) {
    if (!(this instanceof RTCDataChannelEvent)) {
      throw new TypeError("Failed to construct 'RTCDataChannelEvent': Please use the 'new' operator");
    }
    if (arguments.length < 2 || !init || typeof init !== 'object' || !(init.channel instanceof RTCDataChannel)) {
      throw new TypeError("RTCDataChannelEvent: channel is required");
    }
    WR.initEvent(this, String(type), init);
    this._channel = init.channel;
  }
  WR.defineGetter(RTCDataChannelEvent.prototype, 'channel', function () {
    if (!(this instanceof RTCDataChannelEvent)) throw new TypeError('Illegal invocation');
    return this._channel;
  });
  WR.sealInterface(RTCDataChannelEvent, 'RTCDataChannelEvent',
    EventCtor ? EventCtor.prototype : Object.prototype, EventCtor);

  // ===== RTCDTMFSender =====
  var _dtmfToken = {};
  function RTCDTMFSender() {
    if (arguments[0] !== _dtmfToken) {
      throw new TypeError("Failed to construct 'RTCDTMFSender': Illegal constructor");
    }
    WR.initEventTarget(this);
    this._sender = arguments[1];
    this._toneBuffer = '';
    this._timer = null;
  }
  WR.defineGetter(RTCDTMFSender.prototype, 'canInsertDTMF', function () {
    if (!(this instanceof RTCDTMFSender)) throw new TypeError('Illegal invocation');
    var s = this._sender;
    if (!s || !s._track || s._track._kind !== 'audio') return false;
    var tr = s._transceiver;
    if (!tr || !tr._pc || tr._pc._signalingState === 'closed') return false;
    var cd = tr._currentDirection;
    return cd === 'sendrecv' || cd === 'sendonly';
  });
  WR.defineGetter(RTCDTMFSender.prototype, 'toneBuffer', function () {
    if (!(this instanceof RTCDTMFSender)) throw new TypeError('Illegal invocation');
    return this._toneBuffer;
  });
  WR.defineEventHandler(RTCDTMFSender.prototype, RTCDTMFSender, 'tonechange');
  WR.defineMethod(RTCDTMFSender.prototype, 'insertDTMF', function insertDTMF(tones) {
    if (!(this instanceof RTCDTMFSender)) throw new TypeError('Illegal invocation');
    if (arguments.length < 1) throw new TypeError("insertDTMF: 1 argument required");
    if (!this.canInsertDTMF) {
      throw WR.domErr('canInsertDTMF is false', 'InvalidStateError');
    }
    var raw = String(tones).toUpperCase();
    if (!/^[0-9A-D#*,]*$/.test(raw)) {
      throw WR.domErr('Invalid DTMF characters', 'InvalidCharacterError');
    }
    var dur = arguments[1] === undefined ? 100 : (Number(arguments[1]) >>> 0);
    var gap = arguments[2] === undefined ? 70 : (Number(arguments[2]) >>> 0);
    if (dur < 40) dur = 40; else if (dur > 6000) dur = 6000;
    if (gap < 30) gap = 30;
    this._toneBuffer = raw;
    if (this._timer) { clearTimeout(this._timer); this._timer = null; }
    if (raw.length === 0) return;
    var self = this;
    function step() {
      if (!self.canInsertDTMF || self._toneBuffer.length === 0) {
        self._toneBuffer = '';
        self._timer = null;
        return;
      }
      var ch = self._toneBuffer[0];
      self._toneBuffer = self._toneBuffer.slice(1);
      if (ch === ',') {
        self._timer = setTimeout(step, 50);
        return;
      }
      WR.fireEvent(self, new RTCDTMFToneChangeEvent('tonechange', { tone: ch }));
      if (self._toneBuffer.length === 0) {
        self._timer = setTimeout(function () {
          self._timer = null;
          WR.fireEvent(self, new RTCDTMFToneChangeEvent('tonechange', { tone: '' }));
        }, Math.min(dur + gap, 20));
      } else {
        self._timer = setTimeout(step, Math.min(dur + gap, 20));
      }
    }
    self._timer = setTimeout(step, 0);
  }, 1);
  WR.sealInterface(RTCDTMFSender, 'RTCDTMFSender',
    EventTargetCtor ? EventTargetCtor.prototype : Object.prototype, EventTargetCtor);

  // ===== RTCStatsReport (WebIDL readonly maplike<DOMString, object>) =====
  var _statsToken = {};
  function RTCStatsReport() {
    if (arguments[0] !== _statsToken) {
      throw new TypeError("Failed to construct 'RTCStatsReport': Illegal constructor");
    }
    this._map = new Map(arguments[1] || []);
  }
  WR.defineGetter(RTCStatsReport.prototype, 'size', function () {
    if (!(this instanceof RTCStatsReport)) throw new TypeError('Illegal invocation');
    return this._map.size;
  });
  WR.defineMethod(RTCStatsReport.prototype, 'entries', function entries() {
    if (!(this instanceof RTCStatsReport)) throw new TypeError('Illegal invocation');
    return this._map.entries();
  }, 0);
  WR.defineMethod(RTCStatsReport.prototype, 'keys', function keys() {
    if (!(this instanceof RTCStatsReport)) throw new TypeError('Illegal invocation');
    return this._map.keys();
  }, 0);
  WR.defineMethod(RTCStatsReport.prototype, 'values', function values() {
    if (!(this instanceof RTCStatsReport)) throw new TypeError('Illegal invocation');
    return this._map.values();
  }, 0);
  WR.defineMethod(RTCStatsReport.prototype, 'get', function get(key) {
    if (!(this instanceof RTCStatsReport)) throw new TypeError('Illegal invocation');
    return this._map.get(String(key));
  }, 1);
  WR.defineMethod(RTCStatsReport.prototype, 'has', function has(key) {
    if (!(this instanceof RTCStatsReport)) throw new TypeError('Illegal invocation');
    return this._map.has(String(key));
  }, 1);
  WR.defineMethod(RTCStatsReport.prototype, 'forEach', function forEach(cb, thisArg) {
    if (!(this instanceof RTCStatsReport)) throw new TypeError('Illegal invocation');
    var self = this;
    this._map.forEach(function (v, k) { cb.call(thisArg, v, k, self); });
  }, 1);
  if (typeof Symbol === 'function' && Symbol.iterator) {
    Object.defineProperty(RTCStatsReport.prototype, Symbol.iterator, {
      value: RTCStatsReport.prototype.entries,
      writable: true,
      enumerable: false,
      configurable: true
    });
  }
  WR.sealInterface(RTCStatsReport, 'RTCStatsReport');

  // ===== Default RTP Capabilities =====
  var AUDIO_CODECS = [
    { mimeType: 'audio/opus', clockRate: 48000, channels: 2, sdpFmtpLine: 'minptime=10;useinbandfec=1', payloadType: 111 },
    { mimeType: 'audio/PCMU', clockRate: 8000, channels: 1, payloadType: 0 },
    { mimeType: 'audio/PCMA', clockRate: 8000, channels: 1, payloadType: 8 },
    { mimeType: 'audio/G722', clockRate: 8000, channels: 1, payloadType: 9 },
    { mimeType: 'audio/CN', clockRate: 48000, channels: 1, payloadType: 106 },
    { mimeType: 'audio/telephone-event', clockRate: 48000, channels: 1, payloadType: 110 },
    { mimeType: 'audio/telephone-event', clockRate: 8000, channels: 1, payloadType: 126 }
  ];
  var VIDEO_CODECS = [
    { mimeType: 'video/VP8', clockRate: 90000, payloadType: 96 },
    { mimeType: 'video/VP9', clockRate: 90000, sdpFmtpLine: 'profile-id=0', payloadType: 98 },
    { mimeType: 'video/H264', clockRate: 90000, sdpFmtpLine: 'level-asymmetry-allowed=1;packetization-mode=1;profile-level-id=42e01f', payloadType: 102 },
    { mimeType: 'video/AV1', clockRate: 90000, payloadType: 45 },
    { mimeType: 'video/rtx', clockRate: 90000, sdpFmtpLine: 'apt=96', payloadType: 97 },
    { mimeType: 'video/red', clockRate: 90000, payloadType: 114 },
    { mimeType: 'video/ulpfec', clockRate: 90000, payloadType: 116 }
  ];
  var AUDIO_EXTS = [
    { uri: 'urn:ietf:params:rtp-hdrext:ssrc-audio-level', id: 1, encrypted: false },
    { uri: 'urn:ietf:params:rtp-hdrext:sdes:mid', id: 4, encrypted: false }
  ];
  var VIDEO_EXTS = [
    { uri: 'urn:ietf:params:rtp-hdrext:toffset', id: 2, encrypted: false },
    { uri: 'http://www.webrtc.org/experiments/rtp-hdrext/abs-send-time', id: 3, encrypted: false },
    { uri: 'urn:ietf:params:rtp-hdrext:sdes:mid', id: 4, encrypted: false },
    { uri: 'urn:3gpp:video-orientation', id: 5, encrypted: false }
  ];

  function _getCapabilities(kind) {
    var k = String(kind);
    if (k === 'audio') {
      return {
        codecs: AUDIO_CODECS.map(function (c) {
          var o = { mimeType: c.mimeType, clockRate: c.clockRate, channels: c.channels };
          if (c.sdpFmtpLine) o.sdpFmtpLine = c.sdpFmtpLine;
          return o;
        }),
        headerExtensions: AUDIO_EXTS.map(function (e) { return { uri: e.uri }; })
      };
    }
    if (k === 'video') {
      return {
        codecs: VIDEO_CODECS.map(function (c) {
          var o = { mimeType: c.mimeType, clockRate: c.clockRate };
          if (c.sdpFmtpLine) o.sdpFmtpLine = c.sdpFmtpLine;
          return o;
        }),
        headerExtensions: VIDEO_EXTS.map(function (e) { return { uri: e.uri }; })
      };
    }
    return null;
  }

  // ===== RTCRtpSender, RTCRtpReceiver, RTCRtpTransceiver, RTCTrackEvent =====
  var _rtpToken = {};
  var _txIdSeq = 1;
  var _ssrcSeq = 100000;

  var VALID_SCALABILITY_RE = /^(L[1-4]T[1-3](h|_KEY|_KEY_SHIFT)?|S[2-3]T[1-3]h?)$/;
  var VALID_ENCODING_COMPLEXITY = { low: 1, normal: 1, high: 1, 'very-high': 1, maximum: 1 };

  function _validateEncodingExt(e, kind, isSetParams) {
    if (e.scalabilityMode !== undefined) {
      var sm = String(e.scalabilityMode);
      if (!VALID_SCALABILITY_RE.test(sm)) {
        throw WR.domErr("Unsupported scalabilityMode: '" + sm + "'", 'OperationError');
      }
    }
    if (e.encodingComplexity !== undefined) {
      var ec = String(e.encodingComplexity);
      if (!VALID_ENCODING_COMPLEXITY[ec]) {
        throw new TypeError("Invalid encodingComplexity: '" + ec + "'");
      }
    }
    if (e.scaleResolutionDownTo !== undefined) {
      var sr = e.scaleResolutionDownTo;
      if (!sr || typeof sr !== 'object' ||
          !(Number(sr.maxWidth) > 0) || !(Number(sr.maxHeight) > 0) ||
          !Number.isFinite(Number(sr.maxWidth)) || !Number.isFinite(Number(sr.maxHeight))) {
        throw new RangeError('Invalid scaleResolutionDownTo dimensions');
      }
      if (e.scaleResolutionDownBy !== undefined) {
        throw WR.domErr('Cannot specify both scaleResolutionDownTo and scaleResolutionDownBy', 'OperationError');
      }
    }
    if (e.scaleResolutionDownBy !== undefined && Number(e.scaleResolutionDownBy) < 1.0) {
      throw new RangeError('scaleResolutionDownBy must be >= 1.0');
    }
    if (e.maxFramerate !== undefined && Number(e.maxFramerate) < 0) {
      throw new RangeError('maxFramerate must be >= 0');
    }
  }

  function _defaultSendEncodings(list, kind) {
    if (!Array.isArray(list) || list.length === 0) {
      var base = { active: true };
      if (kind === 'audio') base.adaptivePtime = false;
      return [base];
    }
    return list.map(function (e) {
      var o = { active: e.active !== undefined ? Boolean(e.active) : true };
      if (e.rid !== undefined) o.rid = String(e.rid);
      if (e.maxBitrate !== undefined) o.maxBitrate = Number(e.maxBitrate) >>> 0;
      if (e.maxFramerate !== undefined) o.maxFramerate = Number(e.maxFramerate);
      if (e.scaleResolutionDownBy !== undefined) o.scaleResolutionDownBy = Number(e.scaleResolutionDownBy);
      if (e.scaleResolutionDownTo !== undefined) {
        o.scaleResolutionDownTo = {
          maxWidth: Math.trunc(Number(e.scaleResolutionDownTo.maxWidth)),
          maxHeight: Math.trunc(Number(e.scaleResolutionDownTo.maxHeight))
        };
      }
      if (e.scalabilityMode !== undefined) o.scalabilityMode = String(e.scalabilityMode);
      if (e.encodingComplexity !== undefined && kind === 'video') o.encodingComplexity = String(e.encodingComplexity);
      if (e.adaptivePtime !== undefined) o.adaptivePtime = Boolean(e.adaptivePtime);
      else if (kind === 'audio') o.adaptivePtime = false;
      if (e.priority !== undefined) o.priority = String(e.priority);
      if (e.networkPriority !== undefined) o.networkPriority = String(e.networkPriority);
      return o;
    });
  }

  function RTCRtpSender() {
    if (arguments[0] !== _rtpToken) {
      throw new TypeError("Failed to construct 'RTCRtpSender': Illegal constructor");
    }
    var opts = arguments[1] || {};
    this._pc = opts.pc || null;
    this._kind = opts.kind === 'video' ? 'video' : 'audio';
    this._track = opts.track || null;
    this._streams = opts.streams ? opts.streams.slice() : [];
    this._transceiver = null;
    this._transport = null;
    this._ssrc = _ssrcSeq++;
    this._cname = 'zw-cname-' + this._ssrc;
    this._dtmf = this._kind === 'audio' ? new RTCDTMFSender(_dtmfToken, this) : null;
    this._transform = null;
    this._transactionId = null;
    this._parameters = {
      transactionId: '',
      encodings: _defaultSendEncodings(opts.sendEncodings, this._kind),
      headerExtensions: (this._kind === 'audio' ? AUDIO_EXTS : VIDEO_EXTS).map(function (e) { return Object.assign({}, e); }),
      rtcp: { cname: this._cname, reducedSize: true },
      codecs: (this._kind === 'audio' ? AUDIO_CODECS : VIDEO_CODECS).map(function (c) { return Object.assign({}, c); })
    };
  }
  WR.defineGetter(RTCRtpSender.prototype, 'track', function () {
    if (!(this instanceof RTCRtpSender)) throw new TypeError('Illegal invocation');
    return this._track;
  });
  WR.defineGetter(RTCRtpSender.prototype, 'transport', function () {
    if (!(this instanceof RTCRtpSender)) throw new TypeError('Illegal invocation');
    return this._transport;
  });
  WR.defineGetter(RTCRtpSender.prototype, 'dtmf', function () {
    if (!(this instanceof RTCRtpSender)) throw new TypeError('Illegal invocation');
    return this._dtmf;
  });
  WR.defineAccessor(
    RTCRtpSender.prototype,
    'transform',
    function () {
      if (!(this instanceof RTCRtpSender)) throw new TypeError('Illegal invocation');
      return this._transform;
    },
    function (v) {
      if (!(this instanceof RTCRtpSender)) throw new TypeError('Illegal invocation');
      this._transform = v === undefined ? null : v;
      if (this._transform && typeof this._transform._attachSender === 'function') {
        this._transform._attachSender(this);
      }
    }
  );
  RTCRtpSender.getCapabilities = function getCapabilities(kind) {
    if (arguments.length < 1) throw new TypeError('getCapabilities: 1 argument required');
    return _getCapabilities(kind);
  };
  WR.defineMethod(RTCRtpSender.prototype, 'getParameters', function getParameters() {
    if (!(this instanceof RTCRtpSender)) throw new TypeError('Illegal invocation');
    var txId = 'tx-' + (_txIdSeq++);
    this._transactionId = txId;
    var p = WR.clonePlain(this._parameters);
    p.transactionId = txId;
    return p;
  }, 0);
  WR.defineMethod(RTCRtpSender.prototype, 'setParameters', function setParameters(params) {
    if (!(this instanceof RTCRtpSender)) return Promise.reject(new TypeError('Illegal invocation'));
    if (arguments.length < 1 || !params || typeof params !== 'object') {
      return Promise.reject(new TypeError('setParameters: parameters required'));
    }
    if (!this._transactionId || params.transactionId !== this._transactionId) {
      return Promise.reject(WR.domErr('Invalid or stale transactionId', 'InvalidModificationError'));
    }
    if (!Array.isArray(params.encodings) || params.encodings.length !== this._parameters.encodings.length) {
      return Promise.reject(WR.domErr('Cannot change encodings length', 'InvalidModificationError'));
    }
    for (var i = 0; i < params.encodings.length; i++) {
      var enc = params.encodings[i];
      try {
        _validateEncodingExt(enc, this._kind, true);
      } catch (err) {
        return Promise.reject(err);
      }
      if (enc.rid !== this._parameters.encodings[i].rid) {
        return Promise.reject(WR.domErr('Cannot modify rid in setParameters', 'InvalidModificationError'));
      }
    }
    var setOpts = arguments[1];
    if (setOpts !== undefined && setOpts !== null) {
      if (typeof setOpts !== 'object') {
        return Promise.reject(new TypeError('setParameters options must be a dictionary'));
      }
      if (setOpts.encodingOptions !== undefined) {
        var eOpts = Array.from(setOpts.encodingOptions);
        if (this._kind === 'video' && eOpts.length > 0) {
          if (eOpts.length !== params.encodings.length) {
            return Promise.reject(WR.domErr('encodingOptions length mismatch', 'InvalidModificationError'));
          }
          for (var ei = 0; ei < eOpts.length; ei++) {
            if (eOpts[ei] && eOpts[ei].keyFrame) {
              this._keyFrameRequested = true;
              this._keyFramesExtra = (this._keyFramesExtra | 0) + 1;
            }
          }
        }
      }
    }
    this._transactionId = null;
    this._parameters.encodings = _defaultSendEncodings(params.encodings, this._kind);
    return Promise.resolve(undefined);
  }, 1);
  WR.defineMethod(RTCRtpSender.prototype, 'replaceTrack', function replaceTrack(withTrack) {
    if (!(this instanceof RTCRtpSender)) return Promise.reject(new TypeError('Illegal invocation'));
    if (arguments.length < 1) return Promise.reject(new TypeError('replaceTrack: 1 argument required'));
    if (this._pc && this._pc._signalingState === 'closed') {
      return Promise.reject(WR.domErr('RTCPeerConnection is closed', 'InvalidStateError'));
    }
    if (this._transceiver && this._transceiver._stopped) {
      return Promise.reject(WR.domErr('Transceiver is stopped', 'InvalidStateError'));
    }
    if (withTrack !== null) {
      if (!(withTrack instanceof globalThis.MediaStreamTrack)) {
        return Promise.reject(new TypeError('withTrack must be a MediaStreamTrack or null'));
      }
      if (withTrack._kind !== this._kind) {
        return Promise.reject(new TypeError('Track kind mismatch'));
      }
    }
    this._track = withTrack;
    return Promise.resolve(undefined);
  }, 1);
  WR.defineMethod(RTCRtpSender.prototype, 'setStreams', function setStreams() {
    if (!(this instanceof RTCRtpSender)) throw new TypeError('Illegal invocation');
    if (this._pc && this._pc._signalingState === 'closed') {
      throw WR.domErr('RTCPeerConnection is closed', 'InvalidStateError');
    }
    var list = [];
    for (var i = 0; i < arguments.length; i++) {
      if (!(arguments[i] instanceof globalThis.MediaStream)) {
        throw new TypeError('setStreams arguments must be MediaStream instances');
      }
      if (list.indexOf(arguments[i]) < 0) list.push(arguments[i]);
    }
    this._streams = list;
  }, 0);
  WR.defineMethod(RTCRtpSender.prototype, 'getStats', function getStats() {
    if (!(this instanceof RTCRtpSender)) return Promise.reject(new TypeError('Illegal invocation'));
    if (this._pc && typeof this._pc._buildStatsForSender === 'function') {
      return Promise.resolve(this._pc._buildStatsForSender(this));
    }
    return Promise.resolve(new RTCStatsReport(_statsToken, []));
  }, 0);
  WR.sealInterface(RTCRtpSender, 'RTCRtpSender');

  function RTCRtpReceiver() {
    if (arguments[0] !== _rtpToken) {
      throw new TypeError("Failed to construct 'RTCRtpReceiver': Illegal constructor");
    }
    var opts = arguments[1] || {};
    this._pc = opts.pc || null;
    this._kind = opts.kind === 'video' ? 'video' : 'audio';
    this._track = opts.track || WR.createTrack({ kind: this._kind, muted: true, label: 'Remote ' + this._kind });
    this._transceiver = null;
    this._transport = null;
    this._ssrc = _ssrcSeq++;
    this._jitterBufferTarget = null;
    this._transform = null;
    this._parameters = {
      headerExtensions: (this._kind === 'audio' ? AUDIO_EXTS : VIDEO_EXTS).map(function (e) { return Object.assign({}, e); }),
      rtcp: { cname: 'zw-remote-' + this._ssrc, reducedSize: true },
      codecs: (this._kind === 'audio' ? AUDIO_CODECS : VIDEO_CODECS).map(function (c) { return Object.assign({}, c); })
    };
  }
  WR.defineGetter(RTCRtpReceiver.prototype, 'track', function () {
    if (!(this instanceof RTCRtpReceiver)) throw new TypeError('Illegal invocation');
    return this._track;
  });
  WR.defineGetter(RTCRtpReceiver.prototype, 'transport', function () {
    if (!(this instanceof RTCRtpReceiver)) throw new TypeError('Illegal invocation');
    return this._transport;
  });
  WR.defineAccessor(
    RTCRtpReceiver.prototype,
    'jitterBufferTarget',
    function () {
      if (!(this instanceof RTCRtpReceiver)) throw new TypeError('Illegal invocation');
      return this._jitterBufferTarget;
    },
    function (v) {
      if (!(this instanceof RTCRtpReceiver)) throw new TypeError('Illegal invocation');
      if (v === null || v === undefined) { this._jitterBufferTarget = null; return; }
      var n = Number(v);
      if (!Number.isFinite(n) || n < 0 || n > 4000) throw new RangeError('jitterBufferTarget out of range [0, 4000]');
      this._jitterBufferTarget = n;
    }
  );
  WR.defineAccessor(
    RTCRtpReceiver.prototype,
    'transform',
    function () {
      if (!(this instanceof RTCRtpReceiver)) throw new TypeError('Illegal invocation');
      return this._transform;
    },
    function (v) {
      if (!(this instanceof RTCRtpReceiver)) throw new TypeError('Illegal invocation');
      this._transform = v === undefined ? null : v;
      if (this._transform && typeof this._transform._attachReceiver === 'function') {
        this._transform._attachReceiver(this);
      }
    }
  );
  RTCRtpReceiver.getCapabilities = function getCapabilities(kind) {
    if (arguments.length < 1) throw new TypeError('getCapabilities: 1 argument required');
    return _getCapabilities(kind);
  };
  WR.defineMethod(RTCRtpReceiver.prototype, 'getParameters', function getParameters() {
    if (!(this instanceof RTCRtpReceiver)) throw new TypeError('Illegal invocation');
    return WR.clonePlain(this._parameters);
  }, 0);
  WR.defineMethod(RTCRtpReceiver.prototype, 'getContributingSources', function getContributingSources() {
    if (!(this instanceof RTCRtpReceiver)) throw new TypeError('Illegal invocation');
    return [];
  }, 0);
  WR.defineMethod(RTCRtpReceiver.prototype, 'getSynchronizationSources', function getSynchronizationSources() {
    if (!(this instanceof RTCRtpReceiver)) throw new TypeError('Illegal invocation');
    if (this._pc && this._pc._connectionState === 'connected') {
      return [{
        timestamp: Date.now(),
        source: this._ssrc,
        rtpTimestamp: ((Date.now() * 90) >>> 0)
      }];
    }
    return [];
  }, 0);
  WR.defineMethod(RTCRtpReceiver.prototype, 'getStats', function getStats() {
    if (!(this instanceof RTCRtpReceiver)) return Promise.reject(new TypeError('Illegal invocation'));
    if (this._pc && typeof this._pc._buildStatsForReceiver === 'function') {
      return Promise.resolve(this._pc._buildStatsForReceiver(this));
    }
    return Promise.resolve(new RTCStatsReport(_statsToken, []));
  }, 0);
  WR.sealInterface(RTCRtpReceiver, 'RTCRtpReceiver');

  var VALID_DIRECTIONS = { sendrecv: 1, sendonly: 1, recvonly: 1, inactive: 1, stopped: 1 };
  function RTCRtpTransceiver() {
    if (arguments[0] !== _rtpToken) {
      throw new TypeError("Failed to construct 'RTCRtpTransceiver': Illegal constructor");
    }
    var opts = arguments[1] || {};
    this._pc = opts.pc || null;
    this._kind = opts.kind === 'video' ? 'video' : 'audio';
    this._mid = opts.mid !== undefined ? opts.mid : null;
    this._sender = opts.sender;
    this._receiver = opts.receiver;
    this._sender._transceiver = this;
    this._receiver._transceiver = this;
    this._direction = opts.direction || 'sendrecv';
    this._currentDirection = null;
    this._stopped = false;
    this._stopping = false;
    this._codecPreferences = null;
    this._headerExtensionsToNegotiate = (this._kind === 'audio' ? AUDIO_EXTS : VIDEO_EXTS).map(function (e) {
      return { uri: e.uri, direction: 'sendrecv' };
    });
    this._negotiatedHeaderExtensions = [];
  }
  WR.defineGetter(RTCRtpTransceiver.prototype, 'mid', function () {
    if (!(this instanceof RTCRtpTransceiver)) throw new TypeError('Illegal invocation');
    return this._mid;
  });
  WR.defineGetter(RTCRtpTransceiver.prototype, 'sender', function () {
    if (!(this instanceof RTCRtpTransceiver)) throw new TypeError('Illegal invocation');
    return this._sender;
  });
  WR.defineGetter(RTCRtpTransceiver.prototype, 'receiver', function () {
    if (!(this instanceof RTCRtpTransceiver)) throw new TypeError('Illegal invocation');
    return this._receiver;
  });
  WR.defineAccessor(
    RTCRtpTransceiver.prototype,
    'direction',
    function () {
      if (!(this instanceof RTCRtpTransceiver)) throw new TypeError('Illegal invocation');
      return this._direction;
    },
    function (v) {
      if (!(this instanceof RTCRtpTransceiver)) throw new TypeError('Illegal invocation');
      var s = String(v);
      if (!VALID_DIRECTIONS[s]) throw new TypeError("Invalid RTCRtpTransceiverDirection: '" + s + "'");
      if (this._pc && this._pc._signalingState === 'closed') {
        throw WR.domErr('RTCPeerConnection is closed', 'InvalidStateError');
      }
      if (this._stopped || this._stopping) {
        throw WR.domErr('Transceiver is stopped', 'InvalidStateError');
      }
      if (s === 'stopped') {
        throw new TypeError("Cannot set direction to 'stopped'; use stop()");
      }
      if (this._direction !== s) {
        this._direction = s;
        if (this._pc && typeof this._pc._scheduleNegotiationNeeded === 'function') {
          this._pc._scheduleNegotiationNeeded();
        }
      }
    }
  );
  WR.defineGetter(RTCRtpTransceiver.prototype, 'currentDirection', function () {
    if (!(this instanceof RTCRtpTransceiver)) throw new TypeError('Illegal invocation');
    return this._currentDirection;
  });
  WR.defineMethod(RTCRtpTransceiver.prototype, 'stop', function stop() {
    if (!(this instanceof RTCRtpTransceiver)) throw new TypeError('Illegal invocation');
    if (this._pc && this._pc._signalingState === 'closed') {
      throw WR.domErr('RTCPeerConnection is closed', 'InvalidStateError');
    }
    if (this._stopped || this._stopping) return;
    this._stopping = true;
    this._direction = 'stopped';
    this._sender._track = null;
    this._receiver._track.stop();
    if (this._mid === null) {
      this._stopped = true;
      this._currentDirection = 'stopped';
    } else if (this._pc && typeof this._pc._scheduleNegotiationNeeded === 'function') {
      this._pc._scheduleNegotiationNeeded();
    }
  }, 0);
  WR.defineMethod(RTCRtpTransceiver.prototype, 'setCodecPreferences', function setCodecPreferences(codecs) {
    if (!(this instanceof RTCRtpTransceiver)) throw new TypeError('Illegal invocation');
    if (arguments.length < 1) throw new TypeError('setCodecPreferences: 1 argument required');
    var arr = Array.from(codecs);
    if (arr.length === 0) {
      this._codecPreferences = null;
      return;
    }
    var caps = _getCapabilities(this._kind).codecs;
    var filtered = [];
    for (var i = 0; i < arr.length; i++) {
      var c = arr[i];
      if (!c || typeof c !== 'object' || !c.mimeType || !c.clockRate) {
        throw new TypeError('Invalid RTCRtpCodec entry');
      }
      var match = null;
      for (var j = 0; j < caps.length; j++) {
        if (caps[j].mimeType.toLowerCase() === String(c.mimeType).toLowerCase() &&
            caps[j].clockRate === Number(c.clockRate)) {
          match = Object.assign({}, c);
          break;
        }
      }
      if (!match) {
        throw WR.domErr("Unsupported codec in setCodecPreferences: '" + c.mimeType + "'", 'InvalidModificationError');
      }
      filtered.push(match);
    }
    this._codecPreferences = filtered;
  }, 1);
  // W3C webrtc-extensions header extension control
  var VALID_HDR_EXT_DIRS = { sendrecv: 1, sendonly: 1, recvonly: 1, inactive: 1, stopped: 1 };
  WR.defineMethod(RTCRtpTransceiver.prototype, 'getHeaderExtensionsToNegotiate', function getHeaderExtensionsToNegotiate() {
    if (!(this instanceof RTCRtpTransceiver)) throw new TypeError('Illegal invocation');
    return this._headerExtensionsToNegotiate.map(function (e) { return { uri: e.uri, direction: e.direction }; });
  }, 0);
  WR.defineMethod(RTCRtpTransceiver.prototype, 'setHeaderExtensionsToNegotiate', function setHeaderExtensionsToNegotiate(exts) {
    if (!(this instanceof RTCRtpTransceiver)) throw new TypeError('Illegal invocation');
    var arr = Array.from(exts);
    if (arr.length !== this._headerExtensionsToNegotiate.length) {
      throw WR.domErr('Header extensions length mismatch', 'InvalidModificationError');
    }
    var next = [];
    for (var i = 0; i < arr.length; i++) {
      var item = arr[i];
      if (!item || typeof item !== 'object') throw new TypeError('Invalid RTCRtpHeaderExtensionCapability');
      var dir = item.direction === undefined ? 'sendrecv' : String(item.direction);
      if (!VALID_HDR_EXT_DIRS[dir]) throw new TypeError("Invalid direction: '" + dir + "'");
      if (String(item.uri) !== this._headerExtensionsToNegotiate[i].uri) {
        throw WR.domErr('Cannot modify header extension URI order or set', 'InvalidModificationError');
      }
      if (item.uri === 'urn:ietf:params:rtp-hdrext:sdes:mid' && dir !== 'sendrecv') {
        throw WR.domErr('MID header extension is mandatory', 'InvalidModificationError');
      }
      next.push({ uri: item.uri, direction: dir });
    }
    this._headerExtensionsToNegotiate = next;
  }, 1);
  WR.defineMethod(RTCRtpTransceiver.prototype, 'getNegotiatedHeaderExtensions', function getNegotiatedHeaderExtensions() {
    if (!(this instanceof RTCRtpTransceiver)) throw new TypeError('Illegal invocation');
    return this._negotiatedHeaderExtensions.map(function (e) { return { uri: e.uri, direction: e.direction }; });
  }, 0);
  WR.sealInterface(RTCRtpTransceiver, 'RTCRtpTransceiver');

  function RTCTrackEvent(type, init) {
    if (!(this instanceof RTCTrackEvent)) {
      throw new TypeError("Failed to construct 'RTCTrackEvent': Please use the 'new' operator");
    }
    if (arguments.length < 2 || !init || typeof init !== 'object' ||
        !(init.receiver instanceof RTCRtpReceiver) ||
        !(init.track instanceof globalThis.MediaStreamTrack) ||
        !(init.transceiver instanceof RTCRtpTransceiver)) {
      throw new TypeError("RTCTrackEvent: receiver, track, and transceiver are required");
    }
    WR.initEvent(this, String(type), init);
    this._receiver = init.receiver;
    this._track = init.track;
    this._streams = Object.freeze(Array.isArray(init.streams) ? init.streams.slice() : []);
    this._transceiver = init.transceiver;
  }
  WR.defineGetter(RTCTrackEvent.prototype, 'receiver', function () {
    if (!(this instanceof RTCTrackEvent)) throw new TypeError('Illegal invocation');
    return this._receiver;
  });
  WR.defineGetter(RTCTrackEvent.prototype, 'track', function () {
    if (!(this instanceof RTCTrackEvent)) throw new TypeError('Illegal invocation');
    return this._track;
  });
  WR.defineGetter(RTCTrackEvent.prototype, 'streams', function () {
    if (!(this instanceof RTCTrackEvent)) throw new TypeError('Illegal invocation');
    return this._streams;
  });
  WR.defineGetter(RTCTrackEvent.prototype, 'transceiver', function () {
    if (!(this instanceof RTCTrackEvent)) throw new TypeError('Illegal invocation');
    return this._transceiver;
  });
  WR.sealInterface(RTCTrackEvent, 'RTCTrackEvent',
    EventCtor ? EventCtor.prototype : Object.prototype, EventCtor);

  // ===== SDP Builder & Parser (RFC 4566 / RFC 8829 JSEP) =====
  function _buildSdp(pc, type) {
    var lines = [];
    lines.push('v=0');
    lines.push('o=- ' + pc._sessionId + ' ' + (++pc._sdpVersion) + ' IN IP4 127.0.0.1');
    lines.push('s=-');
    lines.push('t=0 0');

    var sections = [];
    var nextMid = 0;
    var alwaysDc = Boolean(pc._config && pc._config.alwaysNegotiateDataChannels);
    if (alwaysDc) {
      if (pc._sctpMid === null) {
        while (pc._usedMids.has(String(nextMid))) nextMid++;
        pc._sctpMid = String(nextMid++);
        pc._usedMids.add(pc._sctpMid);
      }
      sections.push({ kind: 'application', mid: pc._sctpMid, transceiver: null });
    }
    for (var ti = 0; ti < pc._transceivers.length; ti++) {
      var tr = pc._transceivers[ti];
      if (tr._mid === null) {
        while (pc._usedMids.has(String(nextMid))) nextMid++;
        tr._mid = String(nextMid++);
        pc._usedMids.add(tr._mid);
      }
      sections.push({ kind: tr._kind, mid: tr._mid, transceiver: tr });
    }
    if (!alwaysDc && pc._hasDataChannelSection) {
      if (pc._sctpMid === null) {
        while (pc._usedMids.has(String(nextMid))) nextMid++;
        pc._sctpMid = String(nextMid++);
        pc._usedMids.add(pc._sctpMid);
      }
      sections.push({ kind: 'application', mid: pc._sctpMid, transceiver: null });
    }

    if (sections.length > 0) {
      var mids = sections.filter(function (s) { return !s.transceiver || !s.transceiver._stopped; }).map(function (s) { return s.mid; });
      if (mids.length > 0) lines.push('a=group:BUNDLE ' + mids.join(' '));
    }
    lines.push('a=extmap-allow-mixed');
    lines.push('a=msid-semantic: WMS *');

    var setupVal = 'actpass';
    if (type !== 'offer') {
      setupVal = pc._remoteSetup === 'active' ? 'passive' : 'active';
    }
    var fp = pc._certificate._fingerprint;

    for (var si = 0; si < sections.length; si++) {
      var sec = sections[si];
      if (sec.kind === 'application') {
        lines.push('m=application 9 UDP/DTLS/SCTP webrtc-datachannel');
        lines.push('c=IN IP4 0.0.0.0');
        lines.push('a=ice-ufrag:' + pc._iceUfrag);
        lines.push('a=ice-pwd:' + pc._icePwd);
        lines.push('a=ice-options:trickle');
        lines.push('a=fingerprint:sha-256 ' + fp);
        lines.push('a=setup:' + setupVal);
        lines.push('a=mid:' + sec.mid);
        lines.push('a=sctp-port:5000');
        lines.push('a=max-message-size:262144');
        continue;
      }
      var t = sec.transceiver;
      var codecs = (t._codecPreferences && t._codecPreferences.length > 0)
        ? t._codecPreferences.map(function (c, idx) {
            return Object.assign({ payloadType: c.payloadType || (96 + idx * 2) }, c);
          })
        : t._sender._parameters.codecs;
      var pts = codecs.map(function (c) { return c.payloadType; }).join(' ');
      var port = (t._stopped || t._stopping) ? 0 : 9;
      lines.push('m=' + sec.kind + ' ' + port + ' UDP/TLS/RTP/SAVPF ' + pts);
      lines.push('c=IN IP4 0.0.0.0');
      lines.push('a=rtcp:9 IN IP4 0.0.0.0');
      lines.push('a=ice-ufrag:' + pc._iceUfrag);
      lines.push('a=ice-pwd:' + pc._icePwd);
      lines.push('a=ice-options:trickle');
      lines.push('a=fingerprint:sha-256 ' + fp);
      lines.push('a=setup:' + setupVal);
      lines.push('a=mid:' + sec.mid);

      var dir = (t._stopped || t._stopping) ? 'inactive' : t._direction;
      if (type === 'answer' && t._remoteOfferDir) {
        var rd = t._remoteOfferDir;
        if (rd === 'inactive' || dir === 'inactive') dir = 'inactive';
        else if (rd === 'sendonly') dir = (dir === 'sendrecv' || dir === 'recvonly') ? 'recvonly' : 'inactive';
        else if (rd === 'recvonly') dir = (dir === 'sendrecv' || dir === 'sendonly') ? 'sendonly' : 'inactive';
      }
      lines.push('a=' + dir);
      lines.push('a=rtcp-mux');
      var hdrEncPolicy = (pc._config && pc._config.rtpHeaderEncryptionPolicy) || 'negotiate';
      if (hdrEncPolicy === 'require' || (hdrEncPolicy === 'negotiate' && (type === 'offer' || pc._remoteHasCryptex))) {
        lines.push('a=cryptex');
      }

      for (var ci = 0; ci < codecs.length; ci++) {
        var cc = codecs[ci];
        var cname = cc.mimeType.split('/')[1];
        var rtpmap = 'a=rtpmap:' + cc.payloadType + ' ' + cname + '/' + cc.clockRate + (cc.channels && cc.channels > 1 ? '/' + cc.channels : '');
        lines.push(rtpmap);
        if (cc.sdpFmtpLine) lines.push('a=fmtp:' + cc.payloadType + ' ' + cc.sdpFmtpLine);
      }
      if ((dir === 'sendrecv' || dir === 'sendonly') && t._sender._track) {
        var trkId = t._sender._track._id;
        var sIds = t._sender._streams.length > 0
          ? t._sender._streams.map(function (st) { return st._id; })
          : ['-'];
        for (var smi = 0; smi < sIds.length; smi++) {
          lines.push('a=msid:' + sIds[smi] + ' ' + trkId);
        }
        lines.push('a=ssrc:' + t._sender._ssrc + ' cname:' + t._sender._cname);
        lines.push('a=ssrc:' + t._sender._ssrc + ' msid:' + sIds[0] + ' ' + trkId);
      }
    }
    return lines.join('\r\n') + '\r\n';
  }

  function _parseSdp(sdp) {
    if (typeof sdp !== 'string' || sdp.trim().length === 0) return null;
    var rawLines = sdp.replace(/\r\n/g, '\n').split('\n').filter(function (l) { return l.length > 0; });
    var hasV = false, hasO = false, hasS = false;
    var sessionUfrag = null, sessionPwd = null, sessionFp = null;
    var sections = [];
    var cur = null;

    for (var i = 0; i < rawLines.length; i++) {
      var line = rawLines[i];
      if (line.length < 2 || line[1] !== '=') return null;
      var k = line[0];
      var val = line.slice(2);
      if (k === 'v') { if (val !== '0') return null; hasV = true; }
      else if (k === 'o') { hasO = true; }
      else if (k === 's') { hasS = true; }
      else if (k === 'm') {
        var mp = val.split(' ');
        if (mp.length < 4) return null;
        cur = {
          kind: mp[0],
          port: parseInt(mp[1], 10),
          proto: mp[2],
          mid: null,
          direction: 'sendrecv',
          ufrag: sessionUfrag,
          pwd: sessionPwd,
          fingerprint: sessionFp,
          setup: null,
          hasRtcpMux: false,
          hasCryptex: false,
          rtpmaps: [],
          msids: [],
          ssrcs: [],
          hasIceOptionsTrickle: false
        };
        sections.push(cur);
      } else if (k === 'a') {
        if (val.indexOf('ice-ufrag:') === 0) {
          var uf = val.slice(10);
          if (cur) cur.ufrag = uf; else sessionUfrag = uf;
        } else if (val.indexOf('ice-pwd:') === 0) {
          var pw = val.slice(8);
          if (cur) cur.pwd = pw; else sessionPwd = pw;
        } else if (val.indexOf('fingerprint:') === 0) {
          var fp = val.slice(12);
          if (cur) cur.fingerprint = fp; else sessionFp = fp;
        } else if (cur) {
          if (val.indexOf('mid:') === 0) cur.mid = val.slice(4);
          else if (val === 'sendrecv' || val === 'sendonly' || val === 'recvonly' || val === 'inactive') cur.direction = val;
          else if (val === 'rtcp-mux') cur.hasRtcpMux = true;
          else if (val === 'cryptex') cur.hasCryptex = true;
          else if (val.indexOf('setup:') === 0) cur.setup = val.slice(6).trim();
          else if (val.indexOf('rtpmap:') === 0) cur.rtpmaps.push(val.slice(7).trim());
          else if (val.indexOf('msid:') === 0) cur.msids.push(val.slice(5));
          else if (val.indexOf('ssrc:') === 0) {
            var sp = parseInt(val.slice(5), 10);
            if (Number.isFinite(sp) && cur.ssrcs.indexOf(sp) < 0) cur.ssrcs.push(sp);
          } else if (val.indexOf('ice-options:') === 0 && val.indexOf('trickle') >= 0) {
            cur.hasIceOptionsTrickle = true;
          }
        }
      }
    }
    if (!hasV || !hasO || !hasS) return null;
    return {
      ufrag: (sections[0] && sections[0].ufrag) || sessionUfrag,
      pwd: (sections[0] && sections[0].pwd) || sessionPwd,
      fingerprint: (sections[0] && sections[0].fingerprint) || sessionFp,
      sections: sections
    };
  }

  // Export globals
  WR.defineGlobal('RTCSessionDescription', RTCSessionDescription);
  WR.defineGlobal('RTCIceCandidate', RTCIceCandidate);
  WR.defineGlobal('RTCPeerConnectionIceEvent', RTCPeerConnectionIceEvent);
  WR.defineGlobal('RTCPeerConnectionIceErrorEvent', RTCPeerConnectionIceErrorEvent);
  WR.defineGlobal('RTCError', RTCError);
  WR.defineGlobal('RTCErrorEvent', RTCErrorEvent);
  WR.defineGlobal('RTCDTMFToneChangeEvent', RTCDTMFToneChangeEvent);
  WR.defineGlobal('RTCCertificate', RTCCertificate);
  WR.defineGlobal('RTCIceCandidatePair', RTCIceCandidatePair);
  WR.defineGlobal('RTCIceTransport', RTCIceTransport);
  WR.defineGlobal('RTCDtlsTransport', RTCDtlsTransport);
  WR.defineGlobal('RTCSctpTransport', RTCSctpTransport);
  WR.defineGlobal('RTCDataChannel', RTCDataChannel);
  WR.defineGlobal('RTCDataChannelEvent', RTCDataChannelEvent);
  WR.defineGlobal('RTCDTMFSender', RTCDTMFSender);
  WR.defineGlobal('RTCStatsReport', RTCStatsReport);
  WR.defineGlobal('RTCRtpSender', RTCRtpSender);
  WR.defineGlobal('RTCRtpReceiver', RTCRtpReceiver);
  WR.defineGlobal('RTCRtpTransceiver', RTCRtpTransceiver);
  WR.defineGlobal('RTCTrackEvent', RTCTrackEvent);

  // Share tokens & builders with part40-webrtc-pc.js
  WR.certToken = _certToken;
  WR.transportToken = _transportToken;
  WR.dcToken = _dcToken;
  WR.statsToken = _statsToken;
  WR.rtpToken = _rtpToken;
  WR.buildSdp = _buildSdp;
  WR.parseSdp = _parseSdp;
  WR.makeFingerprintHex = _makeFingerprintHex;
  WR.VALID_SDP_TYPES = VALID_SDP_TYPES;
  WR.VALID_DIRECTIONS = VALID_DIRECTIONS;
  WR.validateEncodingExt = _validateEncodingExt;
})();
