// part54-webxr-anchors-light.js — WebXR Anchors + Light Estimation modules.
// Implements XRAnchor / XRFrame.createAnchor / trackedAnchors / anchor controller and
// XRLightProbe / XRLightEstimate / XRSession.requestLightProbe.
(function () {
  'use strict';
  if (globalThis.isSecureContext !== true) return;
  if (globalThis.__zwWebXrAnchorsLight) return;
  var X = globalThis.__zwWebXrInternal;
  var M = globalThis.__zwWebXrMath;
  if (!X || !M) return;
  var _domErr = X.domErr, _setMeta = M.setMeta, _defGetter = M.defGetter, _seal = M.seal, _expose = M.expose, _point = M.point;

  function _illegalCtor(name, parentProto, parentCtor) {
    var C = function () { throw new TypeError('Illegal constructor'); };
    _setMeta(C, name, 0);
    _seal(C, name, parentProto || Object.prototype, parentCtor || Function.prototype);
    _expose(name, C);
    return C;
  }

  // ===== Anchors =====
  var XRAnchor = _illegalCtor('XRAnchor');
  var XRAnchorSet = null;
  function _createAnchorSpace(anchor) {
    var sp = Object.create(globalThis.XRSpace.prototype);
    try { if (typeof globalThis.EventTarget === 'function') globalThis.EventTarget.call(sp); } catch (_eEt) {}
    if (!sp._et_listeners) sp._et_listeners = {};
    var slot = {
      anchor: anchor,
      getLocalFrom: function (_snap) {
        if (anchor._zwAnchor.deleted || anchor._zwAnchor.stopped || anchor._zwAnchor.paused) return null;
        return anchor._zwAnchor.localMatrix;
      }
    };
    Object.defineProperty(sp, '_zwAnchorSpace', { value: slot, writable: false, enumerable: false, configurable: false });
    Object.defineProperty(sp, '_zwBrandOk', { value: true, writable: true, enumerable: false, configurable: true });
    return sp;
  }
  function _createAnchor(session, localMatrix) {
    var o = Object.create(XRAnchor.prototype);
    var st = { session: session, localMatrix: localMatrix, deleted: false, paused: false, stopped: false, space: null };
    Object.defineProperty(o, '_zwAnchor', { value: st, writable: false, enumerable: false, configurable: false });
    st.space = _createAnchorSpace(o);
    return o;
  }
  _defGetter(XRAnchor.prototype, 'anchorSpace', function () {
    if (!this || !this._zwAnchor) throw new TypeError('Illegal invocation');
    if (this._zwAnchor.deleted) throw _domErr('Anchor has been deleted.', 'InvalidStateError');
    return this._zwAnchor.space;
  });
  XRAnchor.prototype.delete = function () {
    if (!this || !this._zwAnchor) throw new TypeError('Illegal invocation');
    var st = this._zwAnchor;
    if (st.deleted) return undefined;
    st.deleted = true;
    st.stopped = true;
    var sys = st.session && st.session._zwS;
    if (sys && sys.anchorsSet) sys.anchorsSet.delete(this);
    return undefined;
  };
  _setMeta(XRAnchor.prototype.delete, 'delete', 0);
  XRAnchor.prototype.requestPersistentHandle = function () {
    if (!this || !this._zwAnchor) return Promise.reject(new TypeError('Illegal invocation'));
    if (this._zwAnchor.deleted) return Promise.reject(_domErr('Anchor has been deleted.', 'InvalidStateError'));
    return Promise.resolve('persistent-' + Math.random().toString(36).slice(2));
  };
  _setMeta(XRAnchor.prototype.requestPersistentHandle, 'requestPersistentHandle', 0);
  var XRAnchorSet = _illegalCtor('XRAnchorSet');
  (function (proto) {
    function isSet(o) { try { Set.prototype.has.call(o, undefined); return true; } catch (_e) { return false; } }
    function entries() { if (!isSet(this)) throw new TypeError('Illegal invocation'); return Set.prototype.entries.call(this); }
    function forEach(cb, thisArg) { if (!isSet(this)) throw new TypeError('Illegal invocation'); return Set.prototype.forEach.call(this, cb, thisArg); }
    function has(v) { if (!isSet(this)) throw new TypeError('Illegal invocation'); return Set.prototype.has.call(this, v); }
    function keys() { if (!isSet(this)) throw new TypeError('Illegal invocation'); return Set.prototype.keys.call(this); }
    function values() { if (!isSet(this)) throw new TypeError('Illegal invocation'); return Set.prototype.values.call(this); }
    _setMeta(entries, 'entries', 0); _setMeta(forEach, 'forEach', 1); _setMeta(has, 'has', 1);
    _setMeta(keys, 'keys', 0); _setMeta(values, 'values', 0);
    Object.defineProperty(proto, 'entries', { value: entries, writable: true, enumerable: true, configurable: true });
    Object.defineProperty(proto, 'forEach', { value: forEach, writable: true, enumerable: true, configurable: true });
    Object.defineProperty(proto, 'has', { value: has, writable: true, enumerable: true, configurable: true });
    Object.defineProperty(proto, 'keys', { value: keys, writable: true, enumerable: true, configurable: true });
    Object.defineProperty(proto, 'values', { value: values, writable: true, enumerable: true, configurable: true });
    Object.defineProperty(proto, Symbol.iterator, { value: values, writable: true, enumerable: false, configurable: true });
    _defGetter(proto, 'size', function () { if (!isSet(this)) throw new TypeError('Illegal invocation'); return Object.getOwnPropertyDescriptor(Set.prototype, 'size').get.call(this); });
    ['add', 'delete', 'clear'].forEach(function (k) {
      function impl(v) {
        if (!isSet(this)) throw new TypeError('Illegal invocation');
        if (k === 'add') return Set.prototype.add.call(this, v);
        if (k === 'delete') return Set.prototype.delete.call(this, v);
        return Set.prototype.clear.call(this);
      }
      _setMeta(impl, k, k === 'clear' ? 0 : 1);
      Object.defineProperty(proto, k, { value: impl, writable: true, enumerable: false, configurable: true });
    });
  })(XRAnchorSet.prototype);

  function _getTrackedAnchors(session) {
    var st = session._zwS;
    if (!st.anchorsSet) {
      st.anchorsSet = new Set();
      try { Object.setPrototypeOf(st.anchorsSet, XRAnchorSet.prototype); } catch (_eAs) {}
    }
    return st.anchorsSet;
  }
  _defGetter(globalThis.XRFrame.prototype, 'trackedAnchors', function () {
    if (!this || !this._zwFrame) throw new TypeError('Illegal invocation');
    return _getTrackedAnchors(this._zwFrame.session);
  });
  globalThis.XRFrame.prototype.createAnchor = function (pose, space) {
    if (!this || !this._zwFrame) return Promise.reject(new TypeError('Illegal invocation'));
    var sess = this._zwFrame.session, st = sess._zwS;
    try {
      if (!pose || !(pose instanceof globalThis.XRRigidTransform)) throw new TypeError("Failed to execute 'createAnchor': pose is not an XRRigidTransform.");
      if (!space || !(space instanceof globalThis.XRSpace)) throw new TypeError("Failed to execute 'createAnchor': space is not an XRSpace.");
      if (!this._zwFrame.active) throw _domErr('XRFrame is not active.', 'InvalidStateError');
      if (st.ended) throw _domErr('Session has ended.', 'InvalidStateError');
      if (st.enabledFeatures.indexOf('anchors') < 0) throw _domErr('anchors feature is not enabled.', 'NotSupportedError');
    } catch (e) {
      return Promise.reject(e);
    }
    var snap = this._zwFrame.snap;
    var baseLocal = X.spaceLocalFrom(space, snap);
    if (!baseLocal) return Promise.reject(_domErr('Anchor space is not localizable.', 'InvalidStateError'));
    var localMat = M.mul(baseLocal, pose._zwRt.matrix);
    var device = st.device;
    var controller = {
      _zwAnchors: [], _zwPaused: false, _zwStopped: false,
      setAnchorOrigin: function (transform) {
        var m = M.matFromConfig(transform);
        for (var i = 0; i < this._zwAnchors.length; i++) this._zwAnchors[i]._zwAnchor.localMatrix = m.slice();
      },
      pauseTracking: function () { this._zwPaused = true; for (var i = 0; i < this._zwAnchors.length; i++) this._zwAnchors[i]._zwAnchor.paused = true; },
      resumeTracking: function () {
        this._zwPaused = false;
        for (var i = 0; i < this._zwAnchors.length; i++) {
          var a = this._zwAnchors[i]._zwAnchor;
          if (!a.deleted && !a.stopped) { a.paused = false; _getTrackedAnchors(sess).add(this._zwAnchors[i]); }
        }
      },
      stopTracking: function () {
        this._zwStopped = true;
        for (var i = 0; i < this._zwAnchors.length; i++) {
          var a = this._zwAnchors[i]._zwAnchor;
          a.stopped = true; _getTrackedAnchors(sess).delete(this._zwAnchors[i]);
        }
      }
    };
    var params = { pose: pose, space: space };
    var result;
    try {
      if (typeof device.anchorCreationCallback === 'function') result = device.anchorCreationCallback(params, controller);
      else result = true;
    } catch (e) { return Promise.reject(e); }
    return Promise.resolve(result).then(function (ok) {
      if (!ok) throw _domErr('Anchor creation failed.', 'NotSupportedError');
      if (st.ended) throw _domErr('Session has ended.', 'InvalidStateError');
      var anchor = _createAnchor(sess, localMat);
      controller._zwAnchors.push(anchor);
      if (controller._zwPaused) anchor._zwAnchor.paused = true;
      if (controller._zwStopped) anchor._zwAnchor.stopped = true;
      if (!anchor._zwAnchor.stopped) _getTrackedAnchors(sess).add(anchor);
      return anchor;
    });
  };
  _setMeta(globalThis.XRFrame.prototype.createAnchor, 'createAnchor', 2);

  _defGetter(globalThis.XRSession.prototype, 'persistentAnchors', function () {
    if (!this || !this._zwS) throw new TypeError('Illegal invocation');
    return Object.freeze([]);
  });
  globalThis.XRSession.prototype.restorePersistentAnchor = function (uuid) {
    if (!this || !this._zwS) return Promise.reject(new TypeError('Illegal invocation'));
    return Promise.reject(_domErr('Persistent anchors are not supported.', 'NotSupportedError'));
  };
  _setMeta(globalThis.XRSession.prototype.restorePersistentAnchor, 'restorePersistentAnchor', 1);
  globalThis.XRSession.prototype.deletePersistentAnchor = function (uuid) {
    if (!this || !this._zwS) return Promise.reject(new TypeError('Illegal invocation'));
    return Promise.resolve(undefined);
  };
  _setMeta(globalThis.XRSession.prototype.deletePersistentAnchor, 'deletePersistentAnchor', 1);
  if (globalThis.XRHitTestResult && globalThis.XRHitTestResult.prototype) {
    globalThis.XRHitTestResult.prototype.createAnchor = function () {
      if (!this || !this._zwHitRes) return Promise.reject(new TypeError('Illegal invocation'));
      return Promise.reject(_domErr('Anchor creation from hit test result requires anchors feature.', 'NotSupportedError'));
    };
    _setMeta(globalThis.XRHitTestResult.prototype.createAnchor, 'createAnchor', 0);
  }

  // ===== Light Estimation =====
  var XRLightProbe = _illegalCtor('XRLightProbe', (globalThis.EventTarget && globalThis.EventTarget.prototype) || Object.prototype, globalThis.EventTarget || null);
  var XRLightEstimate = _illegalCtor('XRLightEstimate');
  function _createLightProbe(session) {
    var o = Object.create(XRLightProbe.prototype);
    try { if (typeof globalThis.EventTarget === 'function') globalThis.EventTarget.call(o); } catch (_eLpEt) {}
    if (!o._et_listeners) o._et_listeners = {};
    var sp = Object.create(globalThis.XRSpace.prototype);
    try { if (typeof globalThis.EventTarget === 'function') globalThis.EventTarget.call(sp); } catch (_eEt2) {}
    if (!sp._et_listeners) sp._et_listeners = {};
    Object.defineProperty(o, '_zwLightProbe', { value: { session: session, probeSpace: sp }, writable: false, enumerable: false, configurable: false });
    return o;
  }
  _defGetter(XRLightProbe.prototype, 'probeSpace', function () {
    if (!this || !this._zwLightProbe) throw new TypeError('Illegal invocation');
    return this._zwLightProbe.probeSpace;
  });
  Object.defineProperty(XRLightProbe.prototype, 'onreflectionchange', {
    get: _setMeta(function () { if (!this || !this._zwLightProbe) throw new TypeError('Illegal invocation'); return this._zwOn_reflectionchange || null; }, 'get onreflectionchange', 0),
    set: _setMeta(function (v) { if (!this || !this._zwLightProbe) throw new TypeError('Illegal invocation'); this._zwOn_reflectionchange = typeof v === 'function' ? v : null; }, 'set onreflectionchange', 1),
    enumerable: true, configurable: true
  });
  globalThis.XRSession.prototype.requestLightProbe = function (options) {
    if (!this || !this._zwS) return Promise.reject(new TypeError('Illegal invocation'));
    var st = this._zwS;
    if (st.ended) return Promise.reject(_domErr('Session has ended.', 'InvalidStateError'));
    if (st.enabledFeatures.indexOf('light-estimation') < 0) return Promise.reject(_domErr('light-estimation feature is not enabled.', 'NotSupportedError'));
    var init = (options && typeof options === 'object') ? options : {};
    if (init.reflectionFormat !== undefined && init.reflectionFormat !== null) {
      var fmt = String(init.reflectionFormat);
      if (['rgba16f', 'rgba8', 'srgba8'].indexOf(fmt) < 0) return Promise.reject(new TypeError('Unsupported reflectionFormat.'));
    }
    return Promise.resolve(_createLightProbe(this));
  };
  _setMeta(globalThis.XRSession.prototype.requestLightProbe, 'requestLightProbe', 0);
  globalThis.XRFrame.prototype.getLightEstimate = function (probe) {
    if (!this || !this._zwFrame) throw new TypeError('Illegal invocation');
    if (!probe || !(probe instanceof XRLightProbe)) throw new TypeError("Failed to execute 'getLightEstimate': argument is not an XRLightProbe.");
    var fst = this._zwFrame;
    if (!fst.active) throw _domErr('XRFrame is not active.', 'InvalidStateError');
    if (!probe._zwLightProbe || probe._zwLightProbe.session !== fst.session) throw _domErr('Light probe belongs to a different session.', 'InvalidStateError');
    var le = fst.snap.lightEstimate;
    if (!le) return null;
    var o = Object.create(XRLightEstimate.prototype);
    var coeffs = new Float32Array(le.sphericalHarmonicsCoefficients || []);
    var dir = le.primaryLightDirection || { x: 0, y: 1, z: 0, w: 0 };
    var inten = le.primaryLightIntensity || { x: 0, y: 0, z: 0, w: 1 };
    var slot = {
      sphericalHarmonicsCoefficients: coeffs,
      primaryLightDirection: _point(Number(dir.x) || 0, Number(dir.y) || 0, Number(dir.z) || 0, dir.w === undefined ? 0 : Number(dir.w) || 0),
      primaryLightIntensity: _point(Number(inten.x) || 0, Number(inten.y) || 0, Number(inten.z) || 0, inten.w === undefined ? 1 : Number(inten.w) || 0)
    };
    Object.defineProperty(o, '_zwLightEst', { value: slot, writable: false, enumerable: false, configurable: false });
    return o;
  };
  _setMeta(globalThis.XRFrame.prototype.getLightEstimate, 'getLightEstimate', 1);
  _defGetter(XRLightEstimate.prototype, 'sphericalHarmonicsCoefficients', function () {
    if (!this || !this._zwLightEst) throw new TypeError('Illegal invocation');
    return this._zwLightEst.sphericalHarmonicsCoefficients;
  });
  _defGetter(XRLightEstimate.prototype, 'primaryLightDirection', function () {
    if (!this || !this._zwLightEst) throw new TypeError('Illegal invocation');
    return this._zwLightEst.primaryLightDirection;
  });
  _defGetter(XRLightEstimate.prototype, 'primaryLightIntensity', function () {
    if (!this || !this._zwLightEst) throw new TypeError('Illegal invocation');
    return this._zwLightEst.primaryLightIntensity;
  });

  globalThis.__zwWebXrAnchorsLight = { XRAnchor: XRAnchor, XRLightProbe: XRLightProbe, XRLightEstimate: XRLightEstimate };
})();
