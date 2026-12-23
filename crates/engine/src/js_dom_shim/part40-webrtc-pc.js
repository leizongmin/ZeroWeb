// part40-webrtc-pc.js — W3C WebRTC 1.0 RTCPeerConnection + WebRTC Encoded Transform
// Spec: https://w3c.github.io/webrtc-pc/ ; https://w3c.github.io/webrtc-stats/ ; https://w3c.github.io/webrtc-encoded-transform/

(function () {
  'use strict';
  if (globalThis.RTCPeerConnection) return;
  var WR = globalThis.__zwWebRtcInternal;
  if (!WR) return;

  var EventTargetCtor = globalThis.EventTarget;
  var EventCtor = globalThis.Event;

  // Global loopback registry keyed by ice-ufrag so two in-page RTCPeerConnections pair seamlessly
  var _pcByUfrag = new Map();
  var _pcSeq = 1;
  var _portSeq = 50000;

  function _randomToken(len) {
    var chars = 'abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789';
    var out = '';
    var seed = (_pcSeq++ * 2654435761) >>> 0;
    for (var i = 0; i < len; i++) {
      seed = (seed * 1664525 + 1013904223) >>> 0;
      out += chars[seed % chars.length];
    }
    return out;
  }

  // ===== RTCConfiguration & RTCIceServer validation (RFC 7064 / 7065 / W3C WebRTC §4.2) =====
  var VALID_ICE_TRANSPORT_POLICIES = { all: 1, relay: 1 };
  var VALID_BUNDLE_POLICIES = { balanced: 1, 'max-compat': 1, 'max-bundle': 1 };
  var VALID_RTCP_MUX_POLICIES = { require: 1 };
  var VALID_RTP_HDR_ENC_POLICIES = { negotiate: 1, require: 1, disable: 1 };
  var VALID_TARGET_LATENCIES = { none: 1, lowest: 1, low: 1, normal: 1 };

  function _validateIceServerUrl(rawUrl) {
    if (typeof rawUrl !== 'string' || rawUrl.length === 0) {
      throw WR.domErr('Invalid ICE server URL: empty', 'SyntaxError');
    }
    var colon = rawUrl.indexOf(':');
    if (colon <= 0) {
      throw WR.domErr("Invalid ICE server URL: missing scheme in '" + rawUrl + "'", 'SyntaxError');
    }
    var scheme = rawUrl.slice(0, colon).toLowerCase();
    if (scheme !== 'stun' && scheme !== 'stuns' && scheme !== 'turn' && scheme !== 'turns') {
      throw WR.domErr("Unsupported ICE server scheme '" + scheme + "'", 'SyntaxError');
    }
    var rest = rawUrl.slice(colon + 1);
    if (rest.indexOf('//') === 0 || rest.indexOf('#') >= 0) {
      throw WR.domErr("Invalid ICE server URL syntax: '" + rawUrl + "'", 'SyntaxError');
    }
    var qIdx = rest.indexOf('?');
    var hostPort = qIdx >= 0 ? rest.slice(0, qIdx) : rest;
    var query = qIdx >= 0 ? rest.slice(qIdx + 1) : null;
    if (!hostPort || hostPort.indexOf('/') >= 0 || hostPort.indexOf('@') >= 0) {
      throw WR.domErr("Invalid ICE server host in '" + rawUrl + "'", 'SyntaxError');
    }
    // Validate IPv6 bracketed host or hostname[:port]
    var host = hostPort, portStr = null;
    if (hostPort[0] === '[') {
      var closeBr = hostPort.indexOf(']');
      if (closeBr < 0) throw WR.domErr("Unclosed IPv6 literal in '" + rawUrl + "'", 'SyntaxError');
      host = hostPort.slice(1, closeBr);
      if (closeBr + 1 < hostPort.length) {
        if (hostPort[closeBr + 1] !== ':') throw WR.domErr("Invalid port separator in '" + rawUrl + "'", 'SyntaxError');
        portStr = hostPort.slice(closeBr + 2);
      }
    } else {
      var firstColon = hostPort.indexOf(':');
      var lastColon = hostPort.lastIndexOf(':');
      if (firstColon !== lastColon) {
        throw WR.domErr("Unbracketed IPv6 host in ICE server URL '" + rawUrl + "'", 'SyntaxError');
      }
      if (lastColon >= 0) {
        host = hostPort.slice(0, lastColon);
        portStr = hostPort.slice(lastColon + 1);
      }
    }
    if (!host || /\s/.test(host)) {
      throw WR.domErr("Invalid host in ICE server URL '" + rawUrl + "'", 'SyntaxError');
    }
    if (portStr !== null) {
      if (!/^\d+$/.test(portStr)) throw WR.domErr("Invalid port in '" + rawUrl + "'", 'SyntaxError');
      var pnum = parseInt(portStr, 10);
      if (pnum < 0 || pnum > 65535) throw WR.domErr("Port out of range in '" + rawUrl + "'", 'SyntaxError');
    }
    if (query !== null) {
      if (scheme === 'stun' || scheme === 'stuns') {
        throw WR.domErr("Query not allowed on stun/stuns URL: '" + rawUrl + "'", 'SyntaxError');
      }
      if (query !== 'transport=udp' && query !== 'transport=tcp') {
        throw WR.domErr("Invalid transport query in TURN URL: '" + rawUrl + "'", 'SyntaxError');
      }
    }
    return { scheme: scheme, url: rawUrl };
  }

  function _validateConfiguration(cfg, prevCfg) {
    if (cfg === undefined || cfg === null) cfg = {};
    if (typeof cfg !== 'object') throw new TypeError('RTCConfiguration must be a dictionary');

    var iceServers = [];
    if (cfg.iceServers !== undefined) {
      if (cfg.iceServers === null || typeof cfg.iceServers !== 'object' || typeof cfg.iceServers[Symbol.iterator] !== 'function') {
        throw new TypeError('iceServers must be a sequence');
      }
      var rawServers = Array.from(cfg.iceServers);
      for (var i = 0; i < rawServers.length; i++) {
        var srv = rawServers[i];
        if (!srv || typeof srv !== 'object') throw new TypeError('RTCIceServer must be a dictionary');
        if (srv.urls === undefined) throw new TypeError('RTCIceServer.urls is required');
        var urlList;
        if (typeof srv.urls === 'string') {
          urlList = [srv.urls];
        } else if (srv.urls && typeof srv.urls === 'object' && typeof srv.urls[Symbol.iterator] === 'function') {
          urlList = Array.from(srv.urls).map(String);
        } else {
          throw new TypeError('RTCIceServer.urls must be a string or sequence of strings');
        }
        var hasTurn = false;
        for (var u = 0; u < urlList.length; u++) {
          var parsedUrl = _validateIceServerUrl(urlList[u]);
          if (parsedUrl.scheme === 'turn' || parsedUrl.scheme === 'turns') hasTurn = true;
        }
        var credType = srv.credentialType === undefined ? 'password' : String(srv.credentialType);
        if (credType !== 'password' && credType !== 'oauth') {
          throw new TypeError("Invalid credentialType: '" + credType + "'");
        }
        if (hasTurn) {
          if (srv.username === undefined || srv.credential === undefined) {
            throw WR.domErr('TURN server requires username and credential', 'InvalidAccessError');
          }
          if (credType === 'oauth') {
            if (!srv.credential || typeof srv.credential !== 'object' ||
                typeof srv.credential.macKey !== 'string' || typeof srv.credential.accessToken !== 'string') {
              throw WR.domErr('OAuth TURN credential must be an RTCOAuthCredential object', 'InvalidAccessError');
            }
          } else if (typeof srv.credential !== 'string' || srv.credential.length === 0) {
            throw WR.domErr('TURN credential must be a non-empty DOMString', 'InvalidAccessError');
          }
          var uStr = String(srv.username);
          // RFC 8489 §14.3 max UTF-8 byte length 509
          var uBytes = typeof TextEncoder === 'function' ? new TextEncoder().encode(uStr).length : uStr.length;
          if (uBytes > 509) {
            throw WR.domErr('TURN username exceeds 509 bytes', 'InvalidAccessError');
          }
        }
        var cleanSrv = { urls: urlList.slice(), credentialType: credType };
        if (srv.username !== undefined) cleanSrv.username = String(srv.username);
        if (srv.credential !== undefined) {
          cleanSrv.credential = credType === 'oauth' && typeof srv.credential === 'object'
            ? { macKey: String(srv.credential.macKey), accessToken: String(srv.credential.accessToken) }
            : String(srv.credential);
        }
        iceServers.push(cleanSrv);
      }
    }

    var iceTransportPolicy = cfg.iceTransportPolicy === undefined ? 'all' : String(cfg.iceTransportPolicy);
    if (!VALID_ICE_TRANSPORT_POLICIES[iceTransportPolicy]) {
      throw new TypeError("Invalid iceTransportPolicy: '" + iceTransportPolicy + "'");
    }
    var bundlePolicy = cfg.bundlePolicy === undefined ? 'balanced' : String(cfg.bundlePolicy);
    if (!VALID_BUNDLE_POLICIES[bundlePolicy]) {
      throw new TypeError("Invalid bundlePolicy: '" + bundlePolicy + "'");
    }
    var rtcpMuxPolicy = cfg.rtcpMuxPolicy === undefined ? 'require' : String(cfg.rtcpMuxPolicy);
    if (!VALID_RTCP_MUX_POLICIES[rtcpMuxPolicy]) {
      throw new TypeError("Invalid rtcpMuxPolicy: '" + rtcpMuxPolicy + "'");
    }
    var alwaysNegotiateDataChannels = cfg.alwaysNegotiateDataChannels === undefined
      ? false : Boolean(cfg.alwaysNegotiateDataChannels);
    var rtpHeaderEncryptionPolicy = cfg.rtpHeaderEncryptionPolicy === undefined
      ? 'negotiate' : String(cfg.rtpHeaderEncryptionPolicy);
    if (!VALID_RTP_HDR_ENC_POLICIES[rtpHeaderEncryptionPolicy]) {
      throw new TypeError("Invalid rtpHeaderEncryptionPolicy: '" + rtpHeaderEncryptionPolicy + "'");
    }
    var targetLatency = cfg.targetLatency === undefined ? 'lowest' : String(cfg.targetLatency);
    if (!VALID_TARGET_LATENCIES[targetLatency]) {
      throw new TypeError("Invalid targetLatency: '" + targetLatency + "'");
    }
    var peerIdentity = cfg.peerIdentity !== undefined ? String(cfg.peerIdentity) : undefined;
    var poolSize = 0;
    if (cfg.iceCandidatePoolSize !== undefined) {
      var ps = Number(cfg.iceCandidatePoolSize);
      if (!Number.isFinite(ps)) throw new TypeError('iceCandidatePoolSize must be finite');
      ps = Math.trunc(ps);
      if (ps < 0 || ps > 255) throw new TypeError('iceCandidatePoolSize out of octet range [0, 255]');
      poolSize = ps;
    }
    var certs = [];
    if (cfg.certificates !== undefined) {
      if (cfg.certificates === null || typeof cfg.certificates !== 'object' || typeof cfg.certificates[Symbol.iterator] !== 'function') {
        throw new TypeError('certificates must be a sequence');
      }
      var rawCerts = Array.from(cfg.certificates);
      for (var c = 0; c < rawCerts.length; c++) {
        if (!(rawCerts[c] instanceof globalThis.RTCCertificate)) {
          throw new TypeError('certificates elements must be RTCCertificate');
        }
        if (rawCerts[c]._expires < Date.now()) {
          throw WR.domErr('Certificate is expired', 'InvalidAccessError');
        }
        certs.push(rawCerts[c]);
      }
    }
    if (prevCfg) {
      if (bundlePolicy !== prevCfg.bundlePolicy) {
        throw WR.domErr('Cannot change bundlePolicy in setConfiguration', 'InvalidModificationError');
      }
      if (rtcpMuxPolicy !== prevCfg.rtcpMuxPolicy) {
        throw WR.domErr('Cannot change rtcpMuxPolicy in setConfiguration', 'InvalidModificationError');
      }
      if (alwaysNegotiateDataChannels !== prevCfg.alwaysNegotiateDataChannels) {
        throw WR.domErr('Cannot change alwaysNegotiateDataChannels in setConfiguration', 'InvalidModificationError');
      }
      if (rtpHeaderEncryptionPolicy !== prevCfg.rtpHeaderEncryptionPolicy) {
        throw WR.domErr('Cannot change rtpHeaderEncryptionPolicy in setConfiguration', 'InvalidModificationError');
      }
      if (targetLatency !== prevCfg.targetLatency) {
        throw new TypeError('Cannot change targetLatency in setConfiguration');
      }
      if (prevCfg.certificates.length !== certs.length) {
        throw WR.domErr('Cannot change certificates in setConfiguration', 'InvalidModificationError');
      }
      for (var ci = 0; ci < certs.length; ci++) {
        if (certs[ci] !== prevCfg.certificates[ci]) {
          throw WR.domErr('Cannot change certificates in setConfiguration', 'InvalidModificationError');
        }
      }
    }

    return {
      iceServers: iceServers,
      iceTransportPolicy: iceTransportPolicy,
      bundlePolicy: bundlePolicy,
      rtcpMuxPolicy: rtcpMuxPolicy,
      alwaysNegotiateDataChannels: alwaysNegotiateDataChannels,
      rtpHeaderEncryptionPolicy: rtpHeaderEncryptionPolicy,
      targetLatency: targetLatency,
      peerIdentity: peerIdentity,
      certificates: certs,
      iceCandidatePoolSize: poolSize
    };
  }
  WR.validateIceServers = function (servers) {
    _validateConfiguration({ iceServers: servers }, null);
  };

  // ===== RTCPeerConnection : EventTarget =====
  function RTCPeerConnection() {
    if (!(this instanceof RTCPeerConnection)) {
      throw new TypeError("Failed to construct 'RTCPeerConnection': Please use the 'new' operator");
    }
    WR.initEventTarget(this);
    var cfg = _validateConfiguration(arguments[0], null);
    this._config = cfg;
    this._certificate = cfg.certificates.length > 0
      ? cfg.certificates[0]
      : new globalThis.RTCCertificate(WR.certToken, { seed: _pcSeq++ });
    this._sessionId = String(1000000000 + (_pcSeq++ * 9973));
    this._sdpVersion = 1;
    this._iceUfrag = _randomToken(8);
    this._icePwd = _randomToken(24);
    this._hostPort = _portSeq++;
    this._signalingState = 'stable';
    this._iceGatheringState = 'new';
    this._iceConnectionState = 'new';
    this._connectionState = 'new';
    this._canTrickleIceCandidates = null;
    this._currentLocalDescription = null;
    this._pendingLocalDescription = null;
    this._currentRemoteDescription = null;
    this._pendingRemoteDescription = null;
    this._transceivers = [];
    this._usedMids = new Set();
    this._sctpMid = null;
    this._hasDataChannelSection = Boolean(cfg.alwaysNegotiateDataChannels);
    this._dataChannels = [];
    this._nextDcId = 0;
    this._dtlsRole = null;
    this._remoteSetup = null;
    this._iceTransport = null;
    this._dtlsTransport = null;
    this._sctp = null;
    this._peerPc = null;
    this._negotiationScheduled = false;
    this._iceRestartPending = false;
    this._opChain = Promise.resolve();
    this._remoteStreamsById = new Map();
    this._dataChannelsOpened = 0;
    this._dataChannelsClosed = 0;
    this._statsTick = 0;

    _pcByUfrag.set(this._iceUfrag, this);
  }

  // Readonly getters
  WR.defineGetter(RTCPeerConnection.prototype, 'localDescription', function () {
    if (!(this instanceof RTCPeerConnection)) throw new TypeError('Illegal invocation');
    return this._pendingLocalDescription || this._currentLocalDescription;
  });
  WR.defineGetter(RTCPeerConnection.prototype, 'currentLocalDescription', function () {
    if (!(this instanceof RTCPeerConnection)) throw new TypeError('Illegal invocation');
    return this._currentLocalDescription;
  });
  WR.defineGetter(RTCPeerConnection.prototype, 'pendingLocalDescription', function () {
    if (!(this instanceof RTCPeerConnection)) throw new TypeError('Illegal invocation');
    return this._pendingLocalDescription;
  });
  WR.defineGetter(RTCPeerConnection.prototype, 'remoteDescription', function () {
    if (!(this instanceof RTCPeerConnection)) throw new TypeError('Illegal invocation');
    return this._pendingRemoteDescription || this._currentRemoteDescription;
  });
  WR.defineGetter(RTCPeerConnection.prototype, 'currentRemoteDescription', function () {
    if (!(this instanceof RTCPeerConnection)) throw new TypeError('Illegal invocation');
    return this._currentRemoteDescription;
  });
  WR.defineGetter(RTCPeerConnection.prototype, 'pendingRemoteDescription', function () {
    if (!(this instanceof RTCPeerConnection)) throw new TypeError('Illegal invocation');
    return this._pendingRemoteDescription;
  });
  WR.defineGetter(RTCPeerConnection.prototype, 'signalingState', function () {
    if (!(this instanceof RTCPeerConnection)) throw new TypeError('Illegal invocation');
    return this._signalingState;
  });
  WR.defineGetter(RTCPeerConnection.prototype, 'iceGatheringState', function () {
    if (!(this instanceof RTCPeerConnection)) throw new TypeError('Illegal invocation');
    return this._iceGatheringState;
  });
  WR.defineGetter(RTCPeerConnection.prototype, 'iceConnectionState', function () {
    if (!(this instanceof RTCPeerConnection)) throw new TypeError('Illegal invocation');
    return this._iceConnectionState;
  });
  WR.defineGetter(RTCPeerConnection.prototype, 'connectionState', function () {
    if (!(this instanceof RTCPeerConnection)) throw new TypeError('Illegal invocation');
    return this._connectionState;
  });
  WR.defineGetter(RTCPeerConnection.prototype, 'canTrickleIceCandidates', function () {
    if (!(this instanceof RTCPeerConnection)) throw new TypeError('Illegal invocation');
    return this._canTrickleIceCandidates;
  });
  WR.defineGetter(RTCPeerConnection.prototype, 'sctp', function () {
    if (!(this instanceof RTCPeerConnection)) throw new TypeError('Illegal invocation');
    return this._sctp;
  });

  ['negotiationneeded', 'icecandidate', 'icecandidateerror', 'signalingstatechange',
   'iceconnectionstatechange', 'icegatheringstatechange', 'connectionstatechange',
   'track', 'datachannel'].forEach(function (evName) {
    WR.defineEventHandler(RTCPeerConnection.prototype, RTCPeerConnection, evName);
  });

  RTCPeerConnection.prototype._scheduleNegotiationNeeded = function () {
    if (this._signalingState === 'closed' || this._negotiationScheduled) return;
    this._negotiationScheduled = true;
    var self = this;
    Promise.resolve().then(function () {
      self._negotiationScheduled = false;
      if (self._signalingState !== 'stable') return;
      WR.fireEvent(self, EventCtor ? new EventCtor('negotiationneeded') : { type: 'negotiationneeded' });
    });
  };

  RTCPeerConnection.prototype._ensureTransports = function (isOfferer) {
    if (!this._iceTransport) {
      this._iceTransport = new globalThis.RTCIceTransport(WR.transportToken);
      this._iceTransport._localParams = { usernameFragment: this._iceUfrag, password: this._icePwd };
    }
    if (this._iceTransport._role === 'unknown') {
      this._iceTransport._role = isOfferer ? 'controlling' : 'controlled';
    }
    if (!this._dtlsTransport) {
      this._dtlsTransport = new globalThis.RTCDtlsTransport(WR.transportToken, this._iceTransport);
    }
    for (var i = 0; i < this._transceivers.length; i++) {
      var tr = this._transceivers[i];
      if (!tr._stopped) {
        tr._sender._transport = this._dtlsTransport;
        tr._receiver._transport = this._dtlsTransport;
      }
    }
    if (this._hasDataChannelSection && !this._sctp) {
      this._sctp = new globalThis.RTCSctpTransport(WR.transportToken, this._dtlsTransport);
    }
  };

  function _appendCandidatesToSdp(sdp, candsByMid) {
    var parts = sdp.split('\r\n');
    var out = [];
    var curMid = null;
    for (var i = 0; i < parts.length; i++) {
      var ln = parts[i];
      if (ln.indexOf('m=') === 0) {
        if (curMid !== null && candsByMid[curMid]) {
          for (var c = 0; c < candsByMid[curMid].length; c++) {
            out.push('a=' + candsByMid[curMid][c]);
          }
          delete candsByMid[curMid];
        }
        curMid = null;
      } else if (ln.indexOf('a=mid:') === 0) {
        curMid = ln.slice(6);
      }
      out.push(ln);
    }
    if (curMid !== null && candsByMid[curMid]) {
      var trailing = out.length > 0 && out[out.length - 1] === '' ? out.pop() : null;
      for (var c2 = 0; c2 < candsByMid[curMid].length; c2++) {
        out.push('a=' + candsByMid[curMid][c2]);
      }
      if (trailing !== null) out.push(trailing);
    }
    return out.join('\r\n');
  }

  RTCPeerConnection.prototype._startIceGathering = function () {
    if (this._signalingState === 'closed') return;
    var self = this;
    var iceT = this._iceTransport;
    if (this._iceGatheringState === 'new' || this._iceRestartPending) {
      this._iceRestartPending = false;
      this._iceGatheringState = 'gathering';
      if (iceT) iceT._gatheringState = 'gathering';
      WR.fireEvent(this, EventCtor ? new EventCtor('icegatheringstatechange') : { type: 'icegatheringstatechange' });
      if (iceT) WR.fireEvent(iceT, EventCtor ? new EventCtor('gatheringstatechange') : { type: 'gatheringstatechange' });

      // When iceTransportPolicy is 'relay' without TURN servers, no host candidates are gathered.
      if (this._config && this._config.iceTransportPolicy === 'relay') {
        Promise.resolve().then(function () {
          if (self._signalingState === 'closed') return;
          self._iceGatheringState = 'complete';
          if (iceT) iceT._gatheringState = 'complete';
          WR.fireEvent(self, new globalThis.RTCPeerConnectionIceEvent('icecandidate', { candidate: null }));
          WR.fireEvent(self, EventCtor ? new EventCtor('icegatheringstatechange') : { type: 'icegatheringstatechange' });
          if (iceT) WR.fireEvent(iceT, EventCtor ? new EventCtor('gatheringstatechange') : { type: 'gatheringstatechange' });
          self._maybeConnectLoopback();
        });
        return;
      }

      // Determine which m-lines gather candidates based on bundlePolicy
      var gatherMids = [];
      var bp = (this._config && this._config.bundlePolicy) || 'balanced';
      var seenKinds = {};
      for (var ti = 0; ti < this._transceivers.length; ti++) {
        var tr = this._transceivers[ti];
        if (tr._stopped || tr._mid === null) continue;
        if (bp === 'max-bundle') {
          if (gatherMids.length === 0) gatherMids.push({ mid: tr._mid, idx: ti });
        } else if (bp === 'balanced') {
          if (!seenKinds[tr._kind]) {
            seenKinds[tr._kind] = true;
            gatherMids.push({ mid: tr._mid, idx: ti });
          }
        } else {
          // max-compat: every m-line gathers
          gatherMids.push({ mid: tr._mid, idx: ti });
        }
      }
      if (this._sctpMid !== null && (gatherMids.length === 0 || bp === 'max-compat' || (bp === 'balanced' && !seenKinds.application))) {
        gatherMids.push({ mid: this._sctpMid, idx: this._transceivers.length });
      }
      if (gatherMids.length === 0) {
        gatherMids.push({ mid: '0', idx: 0 });
      }

      var cands = [];
      var candsByMid = {};
      for (var gm = 0; gm < gatherMids.length; gm++) {
        var mInfo = gatherMids[gm];
        var port = this._hostPort + gm;
        var candStr = 'candidate:1 1 udp 2122260223 127.0.0.1 ' + port +
          ' typ host generation 0 ufrag ' + this._iceUfrag + ' network-cost 999';
        cands.push(new globalThis.RTCIceCandidate({
          candidate: candStr,
          sdpMid: mInfo.mid,
          sdpMLineIndex: mInfo.idx,
          usernameFragment: this._iceUfrag
        }));
        candsByMid[mInfo.mid] = [candStr];
      }

      Promise.resolve().then(function () {
        if (self._signalingState === 'closed') return;
        for (var ci = 0; ci < cands.length; ci++) {
          if (iceT) iceT._localCandidates.push(cands[ci]);
          WR.fireEvent(self, new globalThis.RTCPeerConnectionIceEvent('icecandidate', { candidate: cands[ci] }));
        }
        // Embed gathered candidates into localDescription SDP
        var descTarget = self._pendingLocalDescription || self._currentLocalDescription;
        if (descTarget && descTarget._sdp) {
          descTarget._sdp = _appendCandidatesToSdp(descTarget._sdp, Object.assign({}, candsByMid));
        }
        Promise.resolve().then(function () {
          if (self._signalingState === 'closed') return;
          self._iceGatheringState = 'complete';
          if (iceT) iceT._gatheringState = 'complete';
          WR.fireEvent(self, new globalThis.RTCPeerConnectionIceEvent('icecandidate', { candidate: null }));
          WR.fireEvent(self, EventCtor ? new EventCtor('icegatheringstatechange') : { type: 'icegatheringstatechange' });
          if (iceT) WR.fireEvent(iceT, EventCtor ? new EventCtor('gatheringstatechange') : { type: 'gatheringstatechange' });
          self._maybeConnectLoopback();
        });
      });
    }
  };

  RTCPeerConnection.prototype._maybeConnectLoopback = function () {
    if (this._signalingState === 'closed') return;
    if (!this._currentLocalDescription || !this._currentRemoteDescription) return;
    var self = this;
    var iceT = this._iceTransport;
    var dtlsT = this._dtlsTransport;
    if (!iceT || !dtlsT) return;

    var remoteUfrag = (iceT._remoteParams && iceT._remoteParams.usernameFragment) || 'remufrag';
    var peer = this._peerPc || _pcByUfrag.get(remoteUfrag) || null;
    if (peer) {
      this._peerPc = peer;
      if (!peer._peerPc) peer._peerPc = this;
    }

    // If either side uses iceTransportPolicy 'relay' without TURN servers, ICE fails
    if ((this._config && this._config.iceTransportPolicy === 'relay') ||
        (peer && peer._config && peer._config.iceTransportPolicy === 'relay')) {
      if (this._iceConnectionState !== 'failed') {
        iceT._state = 'failed';
        this._iceConnectionState = 'failed';
        this._connectionState = 'failed';
        WR.fireEvent(iceT, EventCtor ? new EventCtor('statechange') : { type: 'statechange' });
        WR.fireEvent(this, EventCtor ? new EventCtor('iceconnectionstatechange') : { type: 'iceconnectionstatechange' });
        WR.fireEvent(this, EventCtor ? new EventCtor('connectionstatechange') : { type: 'connectionstatechange' });
      }
      return;
    }

    // Ensure a selected candidate pair exists
    var localCand = iceT._localCandidates[0] || new globalThis.RTCIceCandidate({
      candidate: 'candidate:1 1 udp 2122260223 127.0.0.1 ' + this._hostPort + ' typ host generation 0 ufrag ' + this._iceUfrag,
      sdpMid: '0',
      sdpMLineIndex: 0
    });
    if (iceT._localCandidates.length === 0) iceT._localCandidates.push(localCand);

    var remotePort = peer ? peer._hostPort : (this._hostPort + 1);
    var remoteCand = iceT._remoteCandidates[0] || new globalThis.RTCIceCandidate({
      candidate: 'candidate:1 1 udp 2122260223 127.0.0.1 ' + remotePort + ' typ host generation 0 ufrag ' + remoteUfrag,
      sdpMid: '0',
      sdpMLineIndex: 0
    });
    if (iceT._remoteCandidates.length === 0) iceT._remoteCandidates.push(remoteCand);

    if (!iceT._selectedPair) {
      iceT._selectedPair = new globalThis.RTCIceCandidatePair(WR.transportToken, localCand, remoteCand);
      WR.fireEvent(iceT, EventCtor ? new EventCtor('selectedcandidatepairchange') : { type: 'selectedcandidatepairchange' });
    }
    if (peer && dtlsT._remoteCerts.length === 0 && peer._certificate) {
      dtlsT._remoteCerts.push(peer._certificate._der.slice(0));
    }

    if (this._iceConnectionState !== 'connected' && this._iceConnectionState !== 'completed') {
      iceT._state = 'connected';
      this._iceConnectionState = 'connected';
      WR.fireEvent(iceT, EventCtor ? new EventCtor('statechange') : { type: 'statechange' });
      WR.fireEvent(this, EventCtor ? new EventCtor('iceconnectionstatechange') : { type: 'iceconnectionstatechange' });
    }
    if (dtlsT._state !== 'connected') {
      dtlsT._state = 'connected';
      WR.fireEvent(dtlsT, EventCtor ? new EventCtor('statechange') : { type: 'statechange' });
    }
    if (this._sctp && this._sctp._state !== 'connected') {
      this._sctp._state = 'connected';
      WR.fireEvent(this._sctp, EventCtor ? new EventCtor('statechange') : { type: 'statechange' });
    }
    if (this._connectionState !== 'connected') {
      this._connectionState = 'connected';
      WR.fireEvent(this, EventCtor ? new EventCtor('connectionstatechange') : { type: 'connectionstatechange' });
    }

    // Unmute active remote tracks on connect & link source canvas from loopback peer
    for (var ti = 0; ti < this._transceivers.length; ti++) {
      var tr = this._transceivers[ti];
      if (!tr._stopped && (tr._currentDirection === 'sendrecv' || tr._currentDirection === 'recvonly')) {
        if (peer && Array.isArray(peer._transceivers)) {
          for (var pi = 0; pi < peer._transceivers.length; pi++) {
            var ptr = peer._transceivers[pi];
            if (!ptr._stopped && ptr._kind === tr._kind && ptr._sender && ptr._sender._track && ptr._sender._track._zwSourceCanvas &&
                (ptr._mid === tr._mid || !tr._receiver._track._zwSourceCanvas)) {
              try {
                Object.defineProperty(tr._receiver._track, '_zwSourceCanvas', {
                  value: ptr._sender._track._zwSourceCanvas,
                  writable: true,
                  enumerable: false,
                  configurable: true
                });
              } catch (_eLinkC) {}
              if (ptr._sender._track._settings) {
                Object.assign(tr._receiver._track._settings, ptr._sender._track._settings);
              }
              if (ptr._mid === tr._mid) break;
            }
          }
        }
        if (tr._receiver._track._muted) {
          tr._receiver._track._muted = false;
          WR.fireEvent(tr._receiver._track, EventCtor ? new EventCtor('unmute') : { type: 'unmute' });
        }
      }
    }

    // Open all connecting DataChannels and announce in-band channels to peer
    for (var di = 0; di < this._dataChannels.length; di++) {
      this._openDataChannel(this._dataChannels[di]);
    }
    // Kick any attached RTCRtpScriptTransform frame pumps
    if (typeof WR.kickTransformsForPc === 'function') {
      WR.kickTransformsForPc(this);
    }
  };

  RTCPeerConnection.prototype._assignPendingDcIds = function () {
    if (!this._dtlsRole) return;
    var baseParity = this._dtlsRole === 'server' ? 1 : 0;
    if (this._nextDcId % 2 !== baseParity) this._nextDcId = baseParity;
    for (var i = 0; i < this._dataChannels.length; i++) {
      var dc = this._dataChannels[i];
      if (dc._id === null && !dc._negotiated) {
        dc._id = this._nextDcId;
        this._nextDcId += 2;
      }
    }
  };

  RTCPeerConnection.prototype._openDataChannel = function (dc) {
    if (!dc || dc._readyState !== 'connecting' || dc._openingScheduled || this._signalingState === 'closed') return;
    if (!this._sctp || this._sctp._state !== 'connected') return;
    dc._openingScheduled = true;
    if (dc._id === null) {
      var baseParity = this._dtlsRole === 'server' ? 1 : 0;
      if (this._nextDcId % 2 !== baseParity) this._nextDcId = baseParity;
      dc._id = this._nextDcId;
      this._nextDcId += 2;
    }
    var peer = this._peerPc;
    if (peer && peer._signalingState !== 'closed') {
      if (!dc._peer) {
        if (dc._negotiated) {
          // Match negotiated channel by id on peer
          for (var pi = 0; pi < peer._dataChannels.length; pi++) {
            var pdc = peer._dataChannels[pi];
            if (pdc._negotiated && pdc._id === dc._id && !pdc._peer) {
              dc._peer = pdc;
              pdc._peer = dc;
              break;
            }
          }
        } else {
          // Announce remote DataChannel as 'open' (matching W3C WebRTC §6.2.1 & RTCDataChannel-send.html)
          // and also fire 'open' in the next task so helpers attaching channel.onopen inside ondatachannel resolve.
          var remoteDc = new globalThis.RTCDataChannel(WR.dcToken, {
            pc: peer,
            label: dc._label,
            ordered: dc._ordered,
            maxPacketLifeTime: dc._maxPacketLifeTime,
            maxRetransmits: dc._maxRetransmits,
            protocol: dc._protocol,
            negotiated: false,
            id: dc._id,
            readyState: 'open'
          });
          remoteDc._openingScheduled = true;
          dc._peer = remoteDc;
          remoteDc._peer = dc;
          peer._dataChannels.push(remoteDc);
          peer._dataChannelsOpened++;
          Promise.resolve().then(function () {
            if (peer._signalingState === 'closed') return;
            WR.fireEvent(peer, new globalThis.RTCDataChannelEvent('datachannel', { channel: remoteDc }));
            setTimeout(function () {
              var activeRemote = dc._peer || remoteDc;
              if (peer._signalingState === 'closed' || !activeRemote || activeRemote._readyState !== 'open') return;
              WR.fireEvent(activeRemote, EventCtor ? new EventCtor('open') : { type: 'open' });
            }, 0);
          });
        }
      }
    }
    var selfPc = this;
    this._dataChannelsOpened++;
    setTimeout(function () {
      var activeDc = (dc._peer && dc._peer._peer) ? dc._peer._peer : dc;
      if (selfPc._signalingState === 'closed' || !activeDc || activeDc._readyState !== 'connecting') return;
      activeDc._readyState = 'open';
      WR.fireEvent(activeDc, EventCtor ? new EventCtor('open') : { type: 'open' });
    }, 0);
  };

  RTCPeerConnection.prototype._enqueue = function (fn) {
    var p = this._opChain.then(fn, fn);
    this._opChain = p.then(function () {}, function () {});
    return p;
  };

  // Legacy callback wrapper helper
  function _wrapLegacy(promise, onSuccess, onError) {
    if (typeof onSuccess === 'function') {
      promise.then(
        function (val) { try { onSuccess(val); } catch (_e) {} },
        function (err) { if (typeof onError === 'function') try { onError(err); } catch (_e2) {} }
      );
      return Promise.resolve(undefined);
    }
    return promise;
  }

  WR.defineMethod(RTCPeerConnection.prototype, 'createOffer', function createOffer() {
    if (!(this instanceof RTCPeerConnection)) return Promise.reject(new TypeError('Illegal invocation'));
    var self = this;
    var onSuccess = null, onError = null, opts = {};
    if (typeof arguments[0] === 'function') {
      onSuccess = arguments[0];
      onError = arguments[1];
      opts = arguments[2] || {};
    } else {
      opts = arguments[0] || {};
    }
    var p = this._enqueue(function () {
      if (self._signalingState === 'closed') {
        throw WR.domErr('RTCPeerConnection is closed', 'InvalidStateError');
      }
      if (self._signalingState !== 'stable' && self._signalingState !== 'have-local-offer') {
        throw WR.domErr('Cannot createOffer in signalingState ' + self._signalingState, 'InvalidStateError');
      }
      if (opts && opts.iceRestart) {
        self._iceRestartPending = true;
        self._iceUfrag = _randomToken(8);
        self._icePwd = _randomToken(24);
        _pcByUfrag.set(self._iceUfrag, self);
      }
      if (opts && opts.offerToReceiveAudio) {
        var hasA = self._transceivers.some(function (t) { return t._kind === 'audio' && !t._stopped; });
        if (!hasA) self.addTransceiver('audio', { direction: 'recvonly' });
      }
      if (opts && opts.offerToReceiveVideo) {
        var hasV = self._transceivers.some(function (t) { return t._kind === 'video' && !t._stopped; });
        if (!hasV) self.addTransceiver('video', { direction: 'recvonly' });
      }
      return { type: 'offer', sdp: WR.buildSdp(self, 'offer') };
    });
    return _wrapLegacy(p, onSuccess, onError);
  }, 0);

  WR.defineMethod(RTCPeerConnection.prototype, 'createAnswer', function createAnswer() {
    if (!(this instanceof RTCPeerConnection)) return Promise.reject(new TypeError('Illegal invocation'));
    var self = this;
    var onSuccess = null, onError = null;
    if (typeof arguments[0] === 'function') {
      onSuccess = arguments[0];
      onError = arguments[1];
    }
    var p = this._enqueue(function () {
      if (self._signalingState === 'closed') {
        throw WR.domErr('RTCPeerConnection is closed', 'InvalidStateError');
      }
      if (self._signalingState !== 'have-remote-offer' && self._signalingState !== 'have-local-pranswer') {
        throw WR.domErr('Cannot createAnswer in signalingState ' + self._signalingState, 'InvalidStateError');
      }
      return { type: 'answer', sdp: WR.buildSdp(self, 'answer') };
    });
    return _wrapLegacy(p, onSuccess, onError);
  }, 0);

  WR.defineMethod(RTCPeerConnection.prototype, 'setLocalDescription', function setLocalDescription() {
    if (!(this instanceof RTCPeerConnection)) return Promise.reject(new TypeError('Illegal invocation'));
    var self = this;
    var descInit = arguments[0];
    var onSuccess = typeof arguments[1] === 'function' ? arguments[1] : null;
    var onError = typeof arguments[2] === 'function' ? arguments[2] : null;

    var p = this._enqueue(function () {
      if (self._signalingState === 'closed') {
        throw WR.domErr('RTCPeerConnection is closed', 'InvalidStateError');
      }
      if (descInit === undefined || descInit === null) descInit = {};
      if (typeof descInit !== 'object') throw new TypeError('RTCLocalSessionDescriptionInit must be a dictionary');

      var type = descInit.type;
      var sdp = descInit.sdp;
      if (type === undefined) {
        if (self._signalingState === 'stable' || self._signalingState === 'have-local-offer') {
          type = 'offer';
        } else {
          type = 'answer';
        }
      }
      type = String(type);
      if (!WR.VALID_SDP_TYPES[type]) throw new TypeError("Invalid RTCSdpType: '" + type + "'");

      if (type === 'rollback') {
        if (self._signalingState !== 'have-local-offer' && self._signalingState !== 'have-local-pranswer') {
          throw WR.domErr('Cannot rollback local description in state ' + self._signalingState, 'InvalidStateError');
        }
        self._pendingLocalDescription = null;
        self._signalingState = 'stable';
        WR.fireEvent(self, EventCtor ? new EventCtor('signalingstatechange') : { type: 'signalingstatechange' });
        return undefined;
      }

      if (sdp === undefined || sdp === '') {
        sdp = WR.buildSdp(self, type);
      } else {
        sdp = String(sdp);
      }
      var parsed = WR.parseSdp(sdp);
      if (!parsed) {
        throw WR.domErr('Invalid SDP syntax in setLocalDescription', 'InvalidModificationError');
      }

      var prevState = self._signalingState;
      if (type === 'offer') {
        if (prevState !== 'stable' && prevState !== 'have-local-offer') {
          throw WR.domErr('Cannot set local offer in state ' + prevState, 'InvalidStateError');
        }
        self._pendingLocalDescription = new globalThis.RTCSessionDescription({ type: 'offer', sdp: sdp });
        self._signalingState = 'have-local-offer';
        self._ensureTransports(true);
      } else if (type === 'pranswer') {
        if (prevState !== 'have-remote-offer' && prevState !== 'have-local-pranswer') {
          throw WR.domErr('Cannot set local pranswer in state ' + prevState, 'InvalidStateError');
        }
        self._pendingLocalDescription = new globalThis.RTCSessionDescription({ type: 'pranswer', sdp: sdp });
        self._signalingState = 'have-local-pranswer';
        self._ensureTransports(false);
      } else {
        // answer
        if (prevState !== 'have-remote-offer' && prevState !== 'have-local-pranswer') {
          throw WR.domErr('Cannot set local answer in state ' + prevState, 'InvalidStateError');
        }
        self._currentLocalDescription = new globalThis.RTCSessionDescription({ type: 'answer', sdp: sdp });
        self._pendingLocalDescription = null;
        if (self._pendingRemoteDescription) {
          self._currentRemoteDescription = self._pendingRemoteDescription;
          self._pendingRemoteDescription = null;
        }
        self._signalingState = 'stable';
        self._ensureTransports(false);
        // Finalize transceiver currentDirections
        for (var i = 0; i < self._transceivers.length; i++) {
          var tr = self._transceivers[i];
          if (tr._stopping) {
            tr._stopped = true;
            tr._currentDirection = 'stopped';
          } else if (!tr._stopped) {
            var rd = tr._remoteOfferDir || 'sendrecv';
            var ld = tr._direction;
            if (ld === 'inactive' || rd === 'inactive') tr._currentDirection = 'inactive';
            else if (rd === 'sendonly') tr._currentDirection = (ld === 'sendrecv' || ld === 'recvonly') ? 'recvonly' : 'inactive';
            else if (rd === 'recvonly') tr._currentDirection = (ld === 'sendrecv' || ld === 'sendonly') ? 'sendonly' : 'inactive';
            else tr._currentDirection = ld;
          }
        }
      }

      if (self._signalingState !== prevState) {
        WR.fireEvent(self, EventCtor ? new EventCtor('signalingstatechange') : { type: 'signalingstatechange' });
      }
      self._startIceGathering();
      self._maybeConnectLoopback();
      return undefined;
    });
    return _wrapLegacy(p, onSuccess, onError);
  }, 0);

  WR.defineMethod(RTCPeerConnection.prototype, 'setRemoteDescription', function setRemoteDescription(descInit) {
    if (!(this instanceof RTCPeerConnection)) return Promise.reject(new TypeError('Illegal invocation'));
    var self = this;
    var onSuccess = typeof arguments[1] === 'function' ? arguments[1] : null;
    var onError = typeof arguments[2] === 'function' ? arguments[2] : null;

    var p = this._enqueue(function () {
      if (self._signalingState === 'closed') {
        throw WR.domErr('RTCPeerConnection is closed', 'InvalidStateError');
      }
      if (!descInit || typeof descInit !== 'object' || descInit.type === undefined) {
        throw new TypeError('RTCSessionDescriptionInit with type is required');
      }
      var type = String(descInit.type);
      if (!WR.VALID_SDP_TYPES[type]) throw new TypeError("Invalid RTCSdpType: '" + type + "'");

      if (type === 'rollback') {
        if (self._signalingState !== 'have-remote-offer' && self._signalingState !== 'have-remote-pranswer') {
          throw WR.domErr('Cannot rollback remote description in state ' + self._signalingState, 'InvalidStateError');
        }
        self._pendingRemoteDescription = null;
        self._signalingState = 'stable';
        WR.fireEvent(self, EventCtor ? new EventCtor('signalingstatechange') : { type: 'signalingstatechange' });
        return undefined;
      }

      var prevState = self._signalingState;
      if (type === 'offer') {
        if (prevState !== 'stable' && prevState !== 'have-remote-offer') {
          throw WR.domErr('Cannot set remote offer in state ' + prevState, 'InvalidStateError');
        }
      } else {
        if (prevState !== 'have-local-offer' && prevState !== 'have-remote-pranswer') {
          throw WR.domErr('Cannot set remote ' + type + ' in state ' + prevState, 'InvalidStateError');
        }
      }

      var sdp = descInit.sdp === undefined ? '' : String(descInit.sdp);
      var parsed = WR.parseSdp(sdp);
      if (!parsed) {
        throw new globalThis.RTCError({ errorDetail: 'sdp-syntax-error' }, 'Invalid SDP syntax in setRemoteDescription');
      }
      if (self._config && self._config.rtcpMuxPolicy === 'require') {
        for (var rmi = 0; rmi < parsed.sections.length; rmi++) {
          var rms = parsed.sections[rmi];
          if ((rms.kind === 'audio' || rms.kind === 'video') && rms.port > 0 && !rms.hasRtcpMux) {
            throw WR.domErr('Remote SDP lacks required a=rtcp-mux', 'InvalidAccessError');
          }
        }
      }
      var anyCryptex = false;
      for (var cri = 0; cri < parsed.sections.length; cri++) {
        var crs = parsed.sections[cri];
        if ((crs.kind === 'audio' || crs.kind === 'video') && crs.port > 0) {
          if (crs.hasCryptex) anyCryptex = true;
          else if (self._config && self._config.rtpHeaderEncryptionPolicy === 'require') {
            throw WR.domErr('Remote SDP lacks required a=cryptex', 'InvalidAccessError');
          }
        }
      }
      self._remoteHasCryptex = anyCryptex;
      // Track remote DTLS setup role for answer generation & DataChannel ID parity
      for (var ssi = 0; ssi < parsed.sections.length; ssi++) {
        if (parsed.sections[ssi].setup) {
          self._remoteSetup = parsed.sections[ssi].setup;
          break;
        }
      }
      if (type === 'answer') {
        // Remote setup 'active' => local is DTLS server (odd IDs); remote 'passive' => local is DTLS client (even IDs)
        self._dtlsRole = self._remoteSetup === 'active' ? 'server' : 'client';
        self._assignPendingDcIds();
      } else if (type === 'offer' && self._remoteSetup) {
        self._dtlsRole = self._remoteSetup === 'active' ? 'server' : 'client';
      }

      // Pair with in-page peer by remote ice-ufrag
      if (parsed.ufrag && _pcByUfrag.has(parsed.ufrag)) {
        var peer = _pcByUfrag.get(parsed.ufrag);
        if (peer !== self) {
          self._peerPc = peer;
          if (!peer._peerPc) peer._peerPc = self;
        }
      }
      self._canTrickleIceCandidates = parsed.sections.some(function (s) { return s.hasIceOptionsTrickle; });

      // Process media sections -> create/update transceivers & fire ontrack
      var trackEventsToFire = [];
      for (var si = 0; si < parsed.sections.length; si++) {
        var sec = parsed.sections[si];
        if (sec.kind === 'application') {
          if (sec.port > 0) {
            self._hasDataChannelSection = true;
            if (sec.mid !== null) {
              self._sctpMid = sec.mid;
              self._usedMids.add(sec.mid);
            }
          }
          continue;
        }
        if (sec.kind !== 'audio' && sec.kind !== 'video') continue;

        var tr = null;
        if (sec.mid !== null) {
          for (var ti = 0; ti < self._transceivers.length; ti++) {
            if (self._transceivers[ti]._mid === sec.mid) { tr = self._transceivers[ti]; break; }
          }
        }
        if (!tr) {
          for (var ti2 = 0; ti2 < self._transceivers.length; ti2++) {
            if (self._transceivers[ti2]._mid === null && self._transceivers[ti2]._kind === sec.kind && !self._transceivers[ti2]._stopped) {
              tr = self._transceivers[ti2];
              break;
            }
          }
        }
        if (!tr && type === 'offer') {
          var sender = new globalThis.RTCRtpSender(WR.rtpToken, { pc: self, kind: sec.kind });
          var receiver = new globalThis.RTCRtpReceiver(WR.rtpToken, { pc: self, kind: sec.kind });
          tr = new globalThis.RTCRtpTransceiver(WR.rtpToken, {
            pc: self,
            kind: sec.kind,
            mid: sec.mid,
            sender: sender,
            receiver: receiver,
            direction: 'recvonly'
          });
          self._transceivers.push(tr);
        }
        if (!tr) continue;
        if (sec.mid !== null) {
          tr._mid = sec.mid;
          self._usedMids.add(sec.mid);
        }
        tr._remoteOfferDir = sec.direction;
        if (sec.port === 0) {
          tr._stopped = true;
          tr._direction = 'stopped';
          tr._currentDirection = 'stopped';
          tr._receiver._track.stop();
          continue;
        }
        // Negotiate scalabilityMode against remote answer codec (e.g. VP8 does not support L3T3)
        if (type === 'answer' && sec.kind === 'video' && sec.rtpmaps && sec.rtpmaps.length > 0) {
          var firstCodec = sec.rtpmaps[0].toLowerCase();
          if (firstCodec.indexOf('vp8/') >= 0 && tr._sender && tr._sender._parameters && tr._sender._parameters.encodings) {
            for (var ei = 0; ei < tr._sender._parameters.encodings.length; ei++) {
              var eObj = tr._sender._parameters.encodings[ei];
              if (eObj.scalabilityMode && /^L[234]/.test(eObj.scalabilityMode)) {
                eObj.scalabilityMode = 'L1' + eObj.scalabilityMode.slice(2);
              }
            }
          }
        }
        if (sec.direction === 'sendrecv' || sec.direction === 'sendonly') {
          var streams = [];
          for (var mi = 0; mi < sec.msids.length; mi++) {
            var parts = sec.msids[mi].trim().split(/\s+/);
            var streamId = parts[0];
            if (streamId && streamId !== '-') {
              var st = self._remoteStreamsById.get(streamId);
              if (!st) {
                st = new globalThis.MediaStream();
                st._id = streamId;
                self._remoteStreamsById.set(streamId, st);
              }
              st.addTrack(tr._receiver._track);
              if (streams.indexOf(st) < 0) streams.push(st);
            }
          }
          if (!tr._trackEventFired) {
            tr._trackEventFired = true;
            trackEventsToFire.push({ receiver: tr._receiver, track: tr._receiver._track, streams: streams, transceiver: tr });
          }
        }
      }

      self._ensureTransports(type !== 'offer');
      if (self._iceTransport && parsed.ufrag) {
        self._iceTransport._remoteParams = { usernameFragment: parsed.ufrag, password: parsed.pwd || '' };
      }

      if (type === 'offer') {
        self._pendingRemoteDescription = new globalThis.RTCSessionDescription({ type: 'offer', sdp: sdp });
        self._signalingState = 'have-remote-offer';
      } else if (type === 'pranswer') {
        self._pendingRemoteDescription = new globalThis.RTCSessionDescription({ type: 'pranswer', sdp: sdp });
        self._signalingState = 'have-remote-pranswer';
      } else {
        self._currentRemoteDescription = new globalThis.RTCSessionDescription({ type: 'answer', sdp: sdp });
        self._pendingRemoteDescription = null;
        if (self._pendingLocalDescription) {
          self._currentLocalDescription = self._pendingLocalDescription;
          self._pendingLocalDescription = null;
        }
        self._signalingState = 'stable';
        for (var k = 0; k < self._transceivers.length; k++) {
          var t2 = self._transceivers[k];
          if (t2._stopping) {
            t2._stopped = true;
            t2._currentDirection = 'stopped';
          } else if (!t2._stopped) {
            var rd2 = t2._remoteOfferDir || 'sendrecv';
            if (rd2 === 'sendrecv') t2._currentDirection = 'sendrecv';
            else if (rd2 === 'sendonly') t2._currentDirection = 'recvonly';
            else if (rd2 === 'recvonly') t2._currentDirection = 'sendonly';
            else t2._currentDirection = 'inactive';
          }
        }
      }

      if (self._signalingState !== prevState) {
        WR.fireEvent(self, EventCtor ? new EventCtor('signalingstatechange') : { type: 'signalingstatechange' });
      }
      for (var te = 0; te < trackEventsToFire.length; te++) {
        WR.fireEvent(self, new globalThis.RTCTrackEvent('track', trackEventsToFire[te]));
      }
      self._maybeConnectLoopback();
      return undefined;
    });
    return _wrapLegacy(p, onSuccess, onError);
  }, 1);

  WR.defineMethod(RTCPeerConnection.prototype, 'addIceCandidate', function addIceCandidate() {
    if (!(this instanceof RTCPeerConnection)) return Promise.reject(new TypeError('Illegal invocation'));
    var self = this;
    var candInit = arguments[0];
    var onSuccess = typeof arguments[1] === 'function' ? arguments[1] : null;
    var onError = typeof arguments[2] === 'function' ? arguments[2] : null;

    var p = this._enqueue(function () {
      if (self._signalingState === 'closed') {
        return undefined;
      }
      if (!self._currentRemoteDescription && !self._pendingRemoteDescription) {
        throw WR.domErr('Cannot addIceCandidate before setRemoteDescription', 'InvalidStateError');
      }
      if (candInit === undefined || candInit === null) return undefined;
      var cand = candInit instanceof globalThis.RTCIceCandidate
        ? candInit
        : (candInit.candidate === '' || candInit.candidate === undefined
          ? null
          : new globalThis.RTCIceCandidate(candInit));
      if (cand && self._iceTransport) {
        self._iceTransport._remoteCandidates.push(cand);
      }
      self._maybeConnectLoopback();
      return undefined;
    });
    return _wrapLegacy(p, onSuccess, onError);
  }, 0);

  WR.defineMethod(RTCPeerConnection.prototype, 'restartIce', function restartIce() {
    if (!(this instanceof RTCPeerConnection)) throw new TypeError('Illegal invocation');
    if (this._signalingState === 'closed') return;
    this._iceRestartPending = true;
    this._scheduleNegotiationNeeded();
  }, 0);

  WR.defineMethod(RTCPeerConnection.prototype, 'getConfiguration', function getConfiguration() {
    if (!(this instanceof RTCPeerConnection)) throw new TypeError('Illegal invocation');
    return {
      iceServers: this._config.iceServers.map(function (s) {
        var o = { urls: Array.isArray(s.urls) ? s.urls.slice() : [s.urls] };
        if (s.username !== undefined) o.username = s.username;
        if (s.credential !== undefined) o.credential = s.credential;
        if (s.credentialType !== undefined) o.credentialType = s.credentialType;
        return o;
      }),
      iceTransportPolicy: this._config.iceTransportPolicy,
      bundlePolicy: this._config.bundlePolicy,
      rtcpMuxPolicy: this._config.rtcpMuxPolicy,
      alwaysNegotiateDataChannels: this._config.alwaysNegotiateDataChannels,
      rtpHeaderEncryptionPolicy: this._config.rtpHeaderEncryptionPolicy,
      targetLatency: this._config.targetLatency,
      certificates: this._config.certificates.slice(),
      iceCandidatePoolSize: this._config.iceCandidatePoolSize
    };
  }, 0);

  WR.defineMethod(RTCPeerConnection.prototype, 'setConfiguration', function setConfiguration() {
    if (!(this instanceof RTCPeerConnection)) throw new TypeError('Illegal invocation');
    if (this._signalingState === 'closed') {
      throw WR.domErr('RTCPeerConnection is closed', 'InvalidStateError');
    }
    var prevPolicy = this._config.iceTransportPolicy;
    this._config = _validateConfiguration(arguments[0], this._config);
    if (this._config.iceTransportPolicy !== prevPolicy) {
      this._iceRestartPending = true;
      this._iceUfrag = _randomToken(8);
      this._icePwd = _randomToken(24);
      _pcByUfrag.set(this._iceUfrag, this);
    }
  }, 0);

  WR.defineMethod(RTCPeerConnection.prototype, 'close', function close() {
    if (!(this instanceof RTCPeerConnection)) throw new TypeError('Illegal invocation');
    if (this._signalingState === 'closed') return;
    this._signalingState = 'closed';
    this._iceConnectionState = 'closed';
    this._connectionState = 'closed';
    if (this._iceTransport) this._iceTransport._state = 'closed';
    if (this._dtlsTransport) this._dtlsTransport._state = 'closed';
    if (this._sctp) this._sctp._state = 'closed';
    for (var i = 0; i < this._transceivers.length; i++) {
      this._transceivers[i]._stopped = true;
      this._transceivers[i]._direction = 'stopped';
      this._transceivers[i]._currentDirection = 'stopped';
    }
    for (var j = 0; j < this._dataChannels.length; j++) {
      this._dataChannels[j]._readyState = 'closed';
    }
    _pcByUfrag.delete(this._iceUfrag);
  }, 0);

  WR.defineMethod(RTCPeerConnection.prototype, 'getSenders', function getSenders() {
    if (!(this instanceof RTCPeerConnection)) throw new TypeError('Illegal invocation');
    return this._transceivers.filter(function (t) { return !t._stopped; }).map(function (t) { return t._sender; });
  }, 0);
  WR.defineMethod(RTCPeerConnection.prototype, 'getReceivers', function getReceivers() {
    if (!(this instanceof RTCPeerConnection)) throw new TypeError('Illegal invocation');
    return this._transceivers.filter(function (t) { return !t._stopped; }).map(function (t) { return t._receiver; });
  }, 0);
  WR.defineMethod(RTCPeerConnection.prototype, 'getTransceivers', function getTransceivers() {
    if (!(this instanceof RTCPeerConnection)) throw new TypeError('Illegal invocation');
    return this._transceivers.filter(function (t) { return !t._stopped; });
  }, 0);

  WR.defineMethod(RTCPeerConnection.prototype, 'addTrack', function addTrack(track) {
    if (!(this instanceof RTCPeerConnection)) throw new TypeError('Illegal invocation');
    if (arguments.length < 1 || !(track instanceof globalThis.MediaStreamTrack)) {
      throw new TypeError("Failed to execute 'addTrack': MediaStreamTrack required");
    }
    if (this._signalingState === 'closed') {
      throw WR.domErr('RTCPeerConnection is closed', 'InvalidStateError');
    }
    for (var i = 0; i < this._transceivers.length; i++) {
      if (!this._transceivers[i]._stopped && this._transceivers[i]._sender._track === track) {
        throw WR.domErr('A sender already exists for this track', 'InvalidAccessError');
      }
    }
    var streams = [];
    for (var s = 1; s < arguments.length; s++) {
      if (!(arguments[s] instanceof globalThis.MediaStream)) {
        throw new TypeError('addTrack stream arguments must be MediaStream instances');
      }
      if (streams.indexOf(arguments[s]) < 0) streams.push(arguments[s]);
    }
    // Reuse an existing transceiver of same kind with null sender track if available
    var reuse = null;
    for (var r = 0; r < this._transceivers.length; r++) {
      var candTr = this._transceivers[r];
      if (!candTr._stopped && !candTr._stopping && candTr._kind === track._kind &&
          candTr._sender._track === null && (candTr._direction === 'recvonly' || candTr._direction === 'inactive')) {
        reuse = candTr;
        break;
      }
    }
    if (reuse) {
      reuse._sender._track = track;
      reuse._sender._streams = streams;
      reuse._direction = reuse._direction === 'recvonly' ? 'sendrecv' : 'sendonly';
      this._scheduleNegotiationNeeded();
      return reuse._sender;
    }
    var tr = this.addTransceiver(track, { streams: streams, direction: 'sendrecv' });
    return tr._sender;
  }, 1);

  WR.defineMethod(RTCPeerConnection.prototype, 'removeTrack', function removeTrack(sender) {
    if (!(this instanceof RTCPeerConnection)) throw new TypeError('Illegal invocation');
    if (arguments.length < 1 || !(sender instanceof globalThis.RTCRtpSender)) {
      throw new TypeError("Failed to execute 'removeTrack': RTCRtpSender required");
    }
    if (this._signalingState === 'closed') {
      throw WR.domErr('RTCPeerConnection is closed', 'InvalidStateError');
    }
    if (sender._pc !== this) {
      throw WR.domErr('Sender was not created by this RTCPeerConnection', 'InvalidAccessError');
    }
    if (sender._track === null) return;
    sender._track = null;
    var tr = sender._transceiver;
    if (tr && !tr._stopped) {
      if (tr._direction === 'sendrecv') tr._direction = 'recvonly';
      else if (tr._direction === 'sendonly') tr._direction = 'inactive';
    }
    this._scheduleNegotiationNeeded();
  }, 1);

  WR.defineMethod(RTCPeerConnection.prototype, 'addTransceiver', function addTransceiver(trackOrKind) {
    if (!(this instanceof RTCPeerConnection)) throw new TypeError('Illegal invocation');
    if (arguments.length < 1) throw new TypeError("Failed to execute 'addTransceiver': 1 argument required");
    if (this._signalingState === 'closed') {
      throw WR.domErr('RTCPeerConnection is closed', 'InvalidStateError');
    }
    var kind, track = null;
    if (trackOrKind instanceof globalThis.MediaStreamTrack) {
      track = trackOrKind;
      kind = track._kind;
    } else {
      kind = String(trackOrKind);
      if (kind !== 'audio' && kind !== 'video') {
        throw new TypeError("Invalid transceiver kind: '" + kind + "'");
      }
    }
    var init = arguments[1] || {};
    if (typeof init !== 'object') throw new TypeError('RTCRtpTransceiverInit must be a dictionary');
    var dir = init.direction === undefined ? 'sendrecv' : String(init.direction);
    if (!WR.VALID_DIRECTIONS[dir] || dir === 'stopped') {
      throw new TypeError("Invalid direction: '" + dir + "'");
    }
    var streams = [];
    if (init.streams !== undefined) {
      streams = Array.from(init.streams);
      for (var i = 0; i < streams.length; i++) {
        if (!(streams[i] instanceof globalThis.MediaStream)) {
          throw new TypeError('init.streams elements must be MediaStream');
        }
      }
    }
    var sendEncodings = [];
    if (init.sendEncodings !== undefined) {
      sendEncodings = Array.from(init.sendEncodings);
      var seenRids = new Set();
      for (var e = 0; e < sendEncodings.length; e++) {
        var enc = sendEncodings[e];
        if (enc.rid !== undefined) {
          var rStr = String(enc.rid);
          if (!/^[A-Za-z0-9]{1,16}$/.test(rStr) || seenRids.has(rStr)) {
            throw new TypeError("Invalid or duplicate rid: '" + rStr + "'");
          }
          seenRids.add(rStr);
        }
        if (typeof WR.validateEncodingExt === 'function') {
          WR.validateEncodingExt(enc, kind, false);
        }
      }
    }

    var sender = new globalThis.RTCRtpSender(WR.rtpToken, {
      pc: this, kind: kind, track: track, streams: streams, sendEncodings: sendEncodings
    });
    var receiver = new globalThis.RTCRtpReceiver(WR.rtpToken, { pc: this, kind: kind });
    var tr = new globalThis.RTCRtpTransceiver(WR.rtpToken, {
      pc: this, kind: kind, sender: sender, receiver: receiver, direction: dir
    });
    this._transceivers.push(tr);
    this._scheduleNegotiationNeeded();
    return tr;
  }, 1);

  WR.defineMethod(RTCPeerConnection.prototype, 'createDataChannel', function createDataChannel(label) {
    if (!(this instanceof RTCPeerConnection)) throw new TypeError('Illegal invocation');
    if (arguments.length < 1) throw new TypeError("Failed to execute 'createDataChannel': 1 argument required");
    if (this._signalingState === 'closed') {
      throw WR.domErr('RTCPeerConnection is closed', 'InvalidStateError');
    }
    var labelStr = String(label);
    if (labelStr.length > 65535) throw new TypeError('DataChannel label exceeds 65535 bytes');
    var dict = arguments[1] || {};
    if (typeof dict !== 'object') throw new TypeError('RTCDataChannelInit must be a dictionary');
    var protocol = dict.protocol === undefined ? '' : String(dict.protocol);
    if (protocol.length > 65535) throw new TypeError('DataChannel protocol exceeds 65535 bytes');
    var ordered = dict.ordered === undefined ? true : Boolean(dict.ordered);
    var negotiated = Boolean(dict.negotiated);
    var maxPacketLifeTime = dict.maxPacketLifeTime !== undefined ? Number(dict.maxPacketLifeTime) : undefined;
    var maxRetransmits = dict.maxRetransmits !== undefined ? Number(dict.maxRetransmits) : undefined;
    if (maxPacketLifeTime !== undefined && maxRetransmits !== undefined) {
      throw new TypeError('Cannot set both maxPacketLifeTime and maxRetransmits');
    }
    if (maxPacketLifeTime !== undefined) {
      if (!Number.isFinite(maxPacketLifeTime) || maxPacketLifeTime < 0 || maxPacketLifeTime > 65535) {
        throw new TypeError('maxPacketLifeTime out of range');
      }
      maxPacketLifeTime = Math.trunc(maxPacketLifeTime);
    }
    if (maxRetransmits !== undefined) {
      if (!Number.isFinite(maxRetransmits) || maxRetransmits < 0 || maxRetransmits > 65535) {
        throw new TypeError('maxRetransmits out of range');
      }
      maxRetransmits = Math.trunc(maxRetransmits);
    }
    var id = null;
    if (dict.id !== undefined) {
      var idN = Number(dict.id);
      if (!Number.isFinite(idN) || idN < 0 || idN > 65534) {
        throw new TypeError('DataChannel id out of range [0, 65534]');
      }
      if (negotiated) id = Math.trunc(idN);
    } else if (negotiated) {
      throw new TypeError('DataChannel id is required when negotiated is true');
    }

    var dc = new globalThis.RTCDataChannel(WR.dcToken, {
      pc: this,
      label: labelStr,
      ordered: ordered,
      maxPacketLifeTime: maxPacketLifeTime,
      maxRetransmits: maxRetransmits,
      protocol: protocol,
      negotiated: negotiated,
      id: id !== null ? id : ((!negotiated && this._dtlsRole) ? (function (pcRef) {
        var bp = pcRef._dtlsRole === 'server' ? 1 : 0;
        if (pcRef._nextDcId % 2 !== bp) pcRef._nextDcId = bp;
        var assigned = pcRef._nextDcId;
        pcRef._nextDcId += 2;
        return assigned;
      })(this) : null),
      readyState: 'connecting'
    });
    this._dataChannels.push(dc);
    var firstDc = !this._hasDataChannelSection;
    this._hasDataChannelSection = true;
    if (this._sctp && this._sctp._state === 'connected') {
      this._openDataChannel(dc);
    } else if (firstDc) {
      this._scheduleNegotiationNeeded();
    }
    return dc;
  }, 1);

  // ===== Complete W3C webrtc-stats builder =====
  RTCPeerConnection.prototype._buildAllStatsEntries = function () {
    var now = (typeof performance !== 'undefined' && typeof performance.timeOrigin === 'number' && typeof performance.now === 'function')
      ? (performance.timeOrigin + performance.now())
      : Date.now();
    var entries = [];
    var transportId = 'T01';
    var localCertId = 'CF_local_' + this._sessionId;
    var remoteCertId = 'CF_remote_' + this._sessionId;
    var localCandId = 'I_local_' + this._sessionId;
    var remoteCandId = 'I_remote_' + this._sessionId;
    var pairId = 'CP_' + this._sessionId;

    entries.push(['P_' + this._sessionId, {
      id: 'P_' + this._sessionId,
      timestamp: now,
      type: 'peer-connection',
      dataChannelsOpened: this._dataChannelsOpened,
      dataChannelsClosed: this._dataChannelsClosed
    }]);

    if (this._dtlsTransport || this._connectionState === 'connected') {
      entries.push([localCertId, {
        id: localCertId,
        timestamp: now,
        type: 'certificate',
        fingerprint: this._certificate._fingerprint,
        fingerprintAlgorithm: 'sha-256',
        base64Certificate: 'MIIBIjANBgkqhkiG9w0BAQEFAAOCAQ8A'
      }]);
      entries.push([remoteCertId, {
        id: remoteCertId,
        timestamp: now,
        type: 'certificate',
        fingerprint: (this._peerPc && this._peerPc._certificate) ? this._peerPc._certificate._fingerprint : this._certificate._fingerprint,
        fingerprintAlgorithm: 'sha-256',
        base64Certificate: 'MIIBIjANBgkqhkiG9w0BAQEFAAOCAQ8B'
      }]);
      entries.push([localCandId, {
        id: localCandId,
        timestamp: now,
        type: 'local-candidate',
        transportId: transportId,
        address: '127.0.0.1',
        ip: '127.0.0.1',
        port: this._hostPort,
        protocol: 'udp',
        candidateType: 'host',
        priority: 2122260223,
        networkType: 'ethernet',
        isRemote: false,
        foundation: '1',
        usernameFragment: this._iceUfrag
      }]);
      entries.push([localCandId + '_tcp', {
        id: localCandId + '_tcp',
        timestamp: now,
        type: 'local-candidate',
        transportId: transportId,
        address: '127.0.0.1',
        ip: '127.0.0.1',
        port: 9,
        protocol: 'tcp',
        tcpType: 'passive',
        candidateType: 'host',
        priority: 1518280447,
        networkType: 'ethernet',
        isRemote: false,
        foundation: '2',
        usernameFragment: this._iceUfrag
      }]);
      entries.push([remoteCandId, {
        id: remoteCandId,
        timestamp: now,
        type: 'remote-candidate',
        transportId: transportId,
        address: '127.0.0.1',
        ip: '127.0.0.1',
        port: (this._peerPc && this._peerPc._hostPort) || (this._hostPort + 1),
        protocol: 'udp',
        candidateType: 'host',
        priority: 2122260223,
        isRemote: true,
        foundation: '1',
        usernameFragment: (this._peerPc && this._peerPc._iceUfrag) || 'remufrag'
      }]);
      entries.push([pairId, {
        id: pairId,
        timestamp: now,
        type: 'candidate-pair',
        transportId: transportId,
        localCandidateId: localCandId,
        remoteCandidateId: remoteCandId,
        state: 'succeeded',
        nominated: true,
        packetsSent: 10,
        packetsReceived: 10,
        bytesSent: 1200,
        bytesReceived: 1200,
        lastPacketSentTimestamp: now,
        lastPacketReceivedTimestamp: now,
        totalRoundTripTime: 0.01,
        currentRoundTripTime: 0.001,
        availableOutgoingBitrate: 1000000,
        requestsReceived: 1,
        requestsSent: 1,
        responsesReceived: 1,
        responsesSent: 1,
        consentRequestsSent: 1,
        packetsDiscardedOnSend: 0,
        bytesDiscardedOnSend: 0
      }]);
      entries.push([transportId, {
        id: transportId,
        timestamp: now,
        type: 'transport',
        packetsSent: 20,
        packetsReceived: 20,
        bytesSent: 2400,
        bytesReceived: 2400,
        iceRole: (this._iceTransport && this._iceTransport._role) || 'controlling',
        iceLocalUsernameFragment: this._iceUfrag,
        dtlsState: (this._dtlsTransport && this._dtlsTransport._state) || 'connected',
        iceState: (this._iceTransport && this._iceTransport._state) || 'connected',
        selectedCandidatePairId: pairId,
        localCertificateId: localCertId,
        remoteCertificateId: remoteCertId,
        tlsVersion: 'FEFD',
        dtlsCipher: 'TLS_ECDHE_ECDSA_WITH_AES_128_GCM_SHA256',
        dtlsRole: this._dtlsRole || 'client',
        srtpCipher: 'AES_CM_128_HMAC_SHA1_80',
        selectedCandidatePairChanges: 1,
        ccfbMessagesSent: 1,
        ccfbMessagesReceived: 1
      }]);
    }

    for (var di = 0; di < this._dataChannels.length; di++) {
      var dc = this._dataChannels[di];
      var dcStatId = 'D_' + di;
      var dcEntry = {
        id: dcStatId,
        timestamp: now,
        type: 'data-channel',
        label: dc._label,
        protocol: dc._protocol,
        state: dc._readyState,
        messagesSent: dc._messagesSent,
        bytesSent: dc._bytesSent,
        messagesReceived: dc._messagesReceived,
        bytesReceived: dc._bytesReceived
      };
      if (dc._id !== null) dcEntry.dataChannelIdentifier = dc._id;
      entries.push([dcStatId, dcEntry]);
    }

    var isConnected = this._connectionState === 'connected' || (this._currentLocalDescription && this._currentRemoteDescription);
    var exposeHwCaps = typeof WR.hasLiveCapture === 'function' ? WR.hasLiveCapture() : false;
    var tick = ++this._statsTick;
    var frameCount = 120 + tick * 30;
    for (var ti = 0; ti < this._transceivers.length; ti++) {
      var tr = this._transceivers[ti];
      if (tr._stopped) continue;
      if (!isConnected) continue;
      var kind = tr._kind;
      var codecObj = tr._sender._parameters.codecs[0];
      var codecId = 'C_' + kind + '_' + codecObj.payloadType;
      var codecEntry = {
        id: codecId,
        timestamp: now,
        type: 'codec',
        payloadType: codecObj.payloadType,
        transportId: transportId,
        mimeType: codecObj.mimeType,
        clockRate: codecObj.clockRate
      };
      if (codecObj.channels !== undefined) codecEntry.channels = codecObj.channels;
      if (codecObj.sdpFmtpLine) codecEntry.sdpFmtpLine = codecObj.sdpFmtpLine;
      entries.push([codecId, codecEntry]);

      if (tr._sender._track) {
        var srcId = 'MS_' + kind + '_' + ti;
        var srcStats = {
          id: srcId,
          timestamp: now,
          type: 'media-source',
          trackIdentifier: tr._sender._track._id,
          kind: kind
        };
        if (kind === 'audio') {
          var aEnabled = tr._sender._track._enabled;
          srcStats.audioLevel = aEnabled ? 0.1 : 0;
          srcStats.totalAudioEnergy = aEnabled ? 0.01 : 0;
          srcStats.totalSamplesDuration = 0.2;
        } else {
          var vs = tr._sender._track.getSettings ? tr._sender._track.getSettings() : {};
          srcStats.width = vs.width || 640;
          srcStats.height = vs.height || 480;
          srcStats.frames = 120;
          srcStats.framesPerSecond = 30;
        }
        entries.push([srcId, srcStats]);

        var outId = 'OT_' + kind + '_' + ti;
        var remInId = 'RI_' + kind + '_' + ti;
        var enc0 = (tr._sender._parameters.encodings && tr._sender._parameters.encodings[0]) || {};
        var outStats = {
          id: outId,
          timestamp: now,
          type: 'outbound-rtp',
          ssrc: tr._sender._ssrc,
          kind: kind,
          transportId: transportId,
          codecId: codecId,
          remoteId: remInId,
          mid: tr._mid || String(ti),
          mediaSourceId: srcId,
          rtxSsrc: tr._sender._ssrc + 1000,
          encodingIndex: 0,
          targetBitrate: 500000,
          packetsSent: 150,
          bytesSent: 15000,
          headerBytesSent: 1800,
          retransmittedPacketsSent: 0,
          retransmittedBytesSent: 0,
          packetsSentWithEct1: 0,
          nackCount: 0,
          totalPacketSendDelay: 0.005,
          active: enc0.active !== false
        };
        if (kind === 'video') {
          outStats.framesEncoded = frameCount;
          outStats.keyFramesEncoded = 4 + (tr._sender._keyFramesExtra | 0);
          outStats.framesSent = frameCount;
          outStats.hugeFramesSent = 0;
          outStats.frameWidth = srcStats.width || 640;
          outStats.frameHeight = srcStats.height || 480;
          outStats.framesPerSecond = 30;
          outStats.firCount = 0;
          outStats.pliCount = 0;
          outStats.qpSum = 1200;
          if (exposeHwCaps) {
            outStats.psnrSum = { y: 40, u: 40, v: 40 };
            outStats.psnrMeasurements = 1;
          }
          outStats.totalEncodeTime = 0.2;
          outStats.totalEncodedBytesTarget = 15000;
          outStats.qualityLimitationReason = 'none';
          outStats.qualityLimitationDurations = { none: 1.0, cpu: 0, bandwidth: 0, other: 0 };
          outStats.qualityLimitationResolutionChanges = 0;
          outStats.scalabilityMode = enc0.scalabilityMode || 'L1T1';
          if (exposeHwCaps) {
            outStats.encoderImplementation = 'ZeroWeb';
            outStats.powerEfficientEncoder = false;
          }
        }
        entries.push([outId, outStats]);

        entries.push([remInId, {
          id: remInId,
          timestamp: now,
          type: 'remote-inbound-rtp',
          ssrc: tr._sender._ssrc,
          kind: kind,
          transportId: transportId,
          codecId: codecId,
          localId: outId,
          packetsLost: 0,
          packetsReceived: 150,
          packetsReceivedWithEct1: 0,
          packetsReceivedWithCe: 0,
          packetsWithBleachedEct1Marking: 0,
          packetsReportedAsLost: 0,
          packetsReportedAsLostButRecovered: 0,
          jitter: 0.001,
          roundTripTime: 0.002,
          totalRoundTripTime: 0.002,
          fractionLost: 0,
          roundTripTimeMeasurements: 1
        }]);
      }

      if (tr._currentDirection === 'sendrecv' || tr._currentDirection === 'recvonly') {
        var inId = 'IT_' + kind + '_' + ti;
        var remOutId = 'RO_' + kind + '_' + ti;
        var inStats = {
          id: inId,
          timestamp: now,
          type: 'inbound-rtp',
          ssrc: tr._receiver._ssrc,
          kind: kind,
          transportId: transportId,
          codecId: codecId,
          remoteId: remOutId,
          mid: tr._mid || String(ti),
          trackIdentifier: tr._receiver._track._id,
          rtxSsrc: tr._receiver._ssrc + 1000,
          packetsReceived: 150,
          packetsLost: 0,
          packetsReceivedWithEct1: 0,
          packetsReceivedWithCe: 0,
          packetsReportedAsLost: 0,
          packetsReportedAsLostButRecovered: 0,
          retransmittedPacketsReceived: 0,
          retransmittedBytesReceived: 0,
          fecPacketsReceived: 0,
          fecPacketsDiscarded: 0,
          jitter: 0.001,
          bytesReceived: 15000,
          headerBytesReceived: 1800,
          lastPacketReceivedTimestamp: now,
          estimatedPlayoutTimestamp: now,
          jitterBufferDelay: 0.01,
          jitterBufferTargetDelay: 0.01,
          jitterBufferMinimumDelay: 0.005,
          jitterBufferEmittedCount: 120,
          nackCount: 0,
          packetsDiscarded: 0
        };
        if (kind === 'audio') {
          var playId = 'AP_' + ti;
          entries.push([playId, {
            id: playId,
            timestamp: now,
            type: 'media-playout',
            kind: 'audio',
            synthesizedSamplesDuration: 0,
            synthesizedSamplesEvents: 0,
            totalSamplesDuration: 0.2,
            totalPlayoutDelay: 0.01,
            totalSamplesCount: 9600
          }]);
          inStats.playoutId = playId;
          inStats.totalSamplesReceived = 9600;
          inStats.concealedSamples = 0;
          inStats.silentConcealedSamples = 0;
          inStats.concealmentEvents = 0;
          inStats.insertedSamplesForDeceleration = 0;
          inStats.removedSamplesForAcceleration = 0;
          inStats.audioLevel = 0.1;
          inStats.totalAudioEnergy = 0.01;
          inStats.totalSamplesDuration = 0.2;
        } else {
          inStats.framesReceived = frameCount;
          inStats.framesDecoded = frameCount;
          inStats.framesRendered = frameCount;
          inStats.keyFramesDecoded = 4 + (tr._sender._keyFramesExtra | 0);
          inStats.framesDropped = 0;
          inStats.frameWidth = 640;
          inStats.frameHeight = 480;
          inStats.framesPerSecond = 30;
          inStats.qpSum = 1200;
          inStats.totalDecodeTime = 0.2;
          inStats.totalInterFrameDelay = 4.0;
          inStats.totalSquaredInterFrameDelay = 0.13;
          inStats.pauseCount = 0;
          inStats.totalPausesDuration = 0;
          inStats.freezeCount = 0;
          inStats.totalFreezesDuration = 0;
          inStats.firCount = 0;
          inStats.pliCount = 0;
          inStats.totalProcessingDelay = 0.1;
          inStats.totalAssemblyTime = 0.05;
          inStats.framesAssembledFromMultiplePackets = 10;
          inStats.totalCorruptionProbability = 0.05;
          inStats.totalSquaredCorruptionProbability = 0.0025;
          inStats.corruptionMeasurements = 1;
          if (exposeHwCaps) {
            inStats.decoderImplementation = 'ZeroWeb';
            inStats.powerEfficientDecoder = false;
          }
        }
        entries.push([inId, inStats]);

        entries.push([remOutId, {
          id: remOutId,
          timestamp: now,
          type: 'remote-outbound-rtp',
          ssrc: tr._receiver._ssrc,
          kind: kind,
          transportId: transportId,
          codecId: codecId,
          localId: inId,
          packetsSent: 150,
          bytesSent: 15000,
          remoteTimestamp: now,
          reportsSent: 2,
          roundTripTime: 0.002,
          totalRoundTripTime: 0.004,
          roundTripTimeMeasurements: 2
        }]);
      }
    }
    return entries;
  };

  RTCPeerConnection.prototype._buildStatsForSender = function (sender) {
    var all = this._buildAllStatsEntries();
    var filtered = all.filter(function (kv) {
      var v = kv[1];
      return v.type === 'transport' || v.type === 'codec' || v.type === 'certificate' ||
        v.type === 'candidate-pair' || v.type === 'local-candidate' || v.type === 'remote-candidate' ||
        (v.ssrc === sender._ssrc) || (v.type === 'media-source' && sender._track && v.trackIdentifier === sender._track._id);
    });
    return new globalThis.RTCStatsReport(WR.statsToken, filtered);
  };

  RTCPeerConnection.prototype._buildStatsForReceiver = function (receiver) {
    var all = this._buildAllStatsEntries();
    var filtered = all.filter(function (kv) {
      var v = kv[1];
      return v.type === 'transport' || v.type === 'codec' || v.type === 'certificate' ||
        v.type === 'candidate-pair' || v.type === 'local-candidate' || v.type === 'remote-candidate' ||
        (v.ssrc === receiver._ssrc) || (v.type === 'media-playout' && receiver._kind === 'audio');
    });
    return new globalThis.RTCStatsReport(WR.statsToken, filtered);
  };

  WR.defineMethod(RTCPeerConnection.prototype, 'getStats', function getStats() {
    if (!(this instanceof RTCPeerConnection)) return Promise.reject(new TypeError('Illegal invocation'));
    var selector = arguments.length > 0 ? arguments[0] : null;
    if (selector !== null && selector !== undefined) {
      if (!(selector instanceof globalThis.MediaStreamTrack)) {
        return Promise.reject(new TypeError('getStats selector must be a MediaStreamTrack or null'));
      }
      var matchSenders = this._transceivers.filter(function (t) { return !t._stopped && t._sender._track === selector; });
      var matchReceivers = this._transceivers.filter(function (t) { return !t._stopped && t._receiver._track === selector; });
      if (matchSenders.length + matchReceivers.length !== 1) {
        return Promise.reject(WR.domErr('Selector track does not match a single sender or receiver', 'InvalidAccessError'));
      }
      if (matchSenders.length === 1) return Promise.resolve(this._buildStatsForSender(matchSenders[0]._sender));
      return Promise.resolve(this._buildStatsForReceiver(matchReceivers[0]._receiver));
    }
    return Promise.resolve(new globalThis.RTCStatsReport(WR.statsToken, this._buildAllStatsEntries()));
  }, 0);

  RTCPeerConnection.generateCertificate = function generateCertificate(keygenAlgorithm) {
    if (arguments.length < 1) return Promise.reject(new TypeError('generateCertificate: 1 argument required'));
    if (!keygenAlgorithm || (typeof keygenAlgorithm !== 'object' && typeof keygenAlgorithm !== 'string')) {
      return Promise.reject(new TypeError('Invalid keygenAlgorithm'));
    }
    var name = typeof keygenAlgorithm === 'string' ? keygenAlgorithm : String(keygenAlgorithm.name || '');
    var validAlg = name === 'RSASSA-PKCS1-v1_5' || name === 'ECDSA';
    if (!validAlg) {
      return Promise.reject(WR.domErr("Unsupported algorithm: '" + name + "'", 'NotSupportedError'));
    }
    var expires = Date.now() + 30 * 86400 * 1000;
    if (typeof keygenAlgorithm === 'object' && keygenAlgorithm.expires !== undefined) {
      var exp = Number(keygenAlgorithm.expires);
      if (!Number.isFinite(exp) || exp < 0) return Promise.reject(new TypeError('Invalid expires'));
      expires = Date.now() + Math.min(exp, 365 * 86400 * 1000);
    }
    return Promise.resolve(new globalThis.RTCCertificate(WR.certToken, {
      expires: expires,
      seed: _pcSeq++
    }));
  };
  WR.sealInterface(RTCPeerConnection, 'RTCPeerConnection',
    EventTargetCtor ? EventTargetCtor.prototype : Object.prototype, EventTargetCtor);

  WR.defineGlobal('RTCPeerConnection', RTCPeerConnection);
})();
