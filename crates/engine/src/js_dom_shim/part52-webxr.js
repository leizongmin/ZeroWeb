// part52-webxr.js — W3C WebXR Device API core surface + WebXR Testing API fake device.
// Implements navigator.xr, XRSession lifecycle/frames/reference spaces, XRInputSource,
// XRWebGLLayer, events, and the navigator.xr.test virtual device controller.
(function () {
  'use strict';
  if (globalThis.isSecureContext !== true) return;
  if (globalThis.__zwWebXrInternal) return;
  var M = globalThis.__zwWebXrMath;
  if (!M) return;
  var _domErr = M.domErr, _setMeta = M.setMeta, _defGetter = M.defGetter, _seal = M.seal, _expose = M.expose, _point = M.point;
  var _mul = M.mul, _inv = M.inverseRigid, _matCfg = M.matFromConfig, _transpose = M.transpose;
  var _f32 = M.f32;
  var _ident = [1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1];
  var EventTargetCtor = globalThis.EventTarget;
  var EventCtor = globalThis.Event;
  var EventTargetProto = (typeof EventTargetCtor === 'function' && EventTargetCtor.prototype) || Object.prototype;

  function _initET(obj) {
    if (typeof EventTargetCtor === 'function') { try { EventTargetCtor.call(obj); } catch (_e) {} }
    if (!obj._et_listeners) obj._et_listeners = {};
  }
  function _initEvent(target, type, init) {
    if (typeof EventCtor === 'function') { try { EventCtor.call(target, type, init); return; } catch (_e) {} }
    target.type = String(type);
    target.bubbles = Boolean(init && init.bubbles);
    target.cancelable = Boolean(init && init.cancelable);
  }
  function _defHandler(proto, prop, type) {
    var slot = '_zwOn_' + type;
    var getter = function () {
      if (!this || !this._zwBrandOk) throw new TypeError('Illegal invocation');
      var h = this[slot]; return typeof h === 'function' ? h : null;
    };
    var setter = function (v) {
      if (!this || !this._zwBrandOk) throw new TypeError('Illegal invocation');
      this[slot] = typeof v === 'function' ? v : null;
    };
    _setMeta(getter, 'get ' + prop, 0); _setMeta(setter, 'set ' + prop, 1);
    Object.defineProperty(proto, prop, { get: getter, set: setter, enumerable: true, configurable: true });
  }
  function _fire(target, type, ev) {
    var h = target['_zwOn_' + type];
    if (typeof h === 'function') { try { h.call(target, ev); } catch (_e) {} }
    if (typeof target.dispatchEvent === 'function') { try { target.dispatchEvent(ev); } catch (_e2) {} }
  }
  function _illegal(desc) { return new TypeError('Illegal constructor'); }
  function _enumValue(v, allowed, label) {
    var s = String(v);
    if (!allowed[s]) throw new TypeError("Failed to execute '" + label + "': The provided value '" + s + "' is not a valid enum value.");
    return s;
  }
  function _isEl(v, Ctor) { return !!(Ctor && typeof Ctor === 'function' && v instanceof Ctor); }
  function _cloneMatrix(m) { return m ? Array.prototype.slice.call(m) : null; }

  // ===== Event interfaces =====
  function XRSessionEvent(type, init) {
    if (!(this instanceof XRSessionEvent)) throw new TypeError("Failed to construct 'XRSessionEvent': Please use the 'new' operator.");
    if (arguments.length < 2 || !init || typeof init !== 'object') throw new TypeError("Failed to construct 'XRSessionEvent': parameter 2 is not of type 'XRSessionEventInit'.");
    var s = init.session;
    if (!s || !s._zwS) throw new TypeError("Failed to construct 'XRSessionEvent': The provided value is not of type 'XRSession'.");
    _initEvent(this, String(type), init);
    Object.defineProperty(this, '_zwEvtSession', { value: s, writable: false, enumerable: false, configurable: false });
    Object.defineProperty(this, '_zwBrandOk', { value: true, writable: false, enumerable: false, configurable: false });
  }
  _setMeta(XRSessionEvent, 'XRSessionEvent', 2);
  _defGetter(XRSessionEvent.prototype, 'session', function () {
    if (!this || !this._zwEvtSession) throw new TypeError('Illegal invocation');
    return this._zwEvtSession;
  });
  _seal(XRSessionEvent, 'XRSessionEvent', EventCtor ? EventCtor.prototype : Object.prototype, EventCtor);

  function XRInputSourceEvent(type, init) {
    if (!(this instanceof XRInputSourceEvent)) throw new TypeError("Failed to construct 'XRInputSourceEvent': Please use the 'new' operator.");
    if (arguments.length < 2 || !init || typeof init !== 'object') throw new TypeError("Failed to construct 'XRInputSourceEvent': parameter 2 is not of type 'XRInputSourceEventInit'.");
    if (!init.frame || !init.frame._zwFrame) throw new TypeError("Failed to construct 'XRInputSourceEvent': frame is not an XRFrame.");
    if (!init.inputSource || !init.inputSource._zwInput) throw new TypeError("Failed to construct 'XRInputSourceEvent': inputSource is not an XRInputSource.");
    _initEvent(this, String(type), init);
    Object.defineProperty(this, '_zwEvtFrame', { value: init.frame, writable: false, enumerable: false, configurable: false });
    Object.defineProperty(this, '_zwEvtInput', { value: init.inputSource, writable: false, enumerable: false, configurable: false });
    Object.defineProperty(this, '_zwBrandOk', { value: true, writable: false, enumerable: false, configurable: false });
  }
  _setMeta(XRInputSourceEvent, 'XRInputSourceEvent', 2);
  _defGetter(XRInputSourceEvent.prototype, 'frame', function () { if (!this || !this._zwEvtFrame) throw new TypeError('Illegal invocation'); return this._zwEvtFrame; });
  _defGetter(XRInputSourceEvent.prototype, 'inputSource', function () { if (!this || !this._zwEvtInput) throw new TypeError('Illegal invocation'); return this._zwEvtInput; });
  _seal(XRInputSourceEvent, 'XRInputSourceEvent', EventCtor ? EventCtor.prototype : Object.prototype, EventCtor);

  function _freezeSourceList(v) {
    if (v === undefined || v === null) return Object.freeze([]);
    var arr = Array.isArray(v) ? v.slice() : Array.prototype.slice.call(v);
    return Object.freeze(arr);
  }
  function XRInputSourcesChangeEvent(type, init) {
    if (!(this instanceof XRInputSourcesChangeEvent)) throw new TypeError("Failed to construct 'XRInputSourcesChangeEvent': Please use the 'new' operator.");
    if (arguments.length < 2 || !init || typeof init !== 'object') throw new TypeError("Failed to construct 'XRInputSourcesChangeEvent': parameter 2 is not of type 'XRInputSourcesChangeEventInit'.");
    if (!init.session || !init.session._zwS) throw new TypeError("Failed to construct 'XRInputSourcesChangeEvent': session is not an XRSession.");
    _initEvent(this, String(type), init);
    Object.defineProperty(this, '_zwEvtSession', { value: init.session, writable: false, enumerable: false, configurable: false });
    Object.defineProperty(this, '_zwEvtAdded', { value: _freezeSourceList(init.added), writable: false, enumerable: false, configurable: false });
    Object.defineProperty(this, '_zwEvtRemoved', { value: _freezeSourceList(init.removed), writable: false, enumerable: false, configurable: false });
    Object.defineProperty(this, '_zwBrandOk', { value: true, writable: false, enumerable: false, configurable: false });
  }
  _setMeta(XRInputSourcesChangeEvent, 'XRInputSourcesChangeEvent', 2);
  _defGetter(XRInputSourcesChangeEvent.prototype, 'session', function () { if (!this || !this._zwEvtSession) throw new TypeError('Illegal invocation'); return this._zwEvtSession; });
  _defGetter(XRInputSourcesChangeEvent.prototype, 'added', function () { if (!this || !this._zwEvtAdded) throw new TypeError('Illegal invocation'); return this._zwEvtAdded; });
  _defGetter(XRInputSourcesChangeEvent.prototype, 'removed', function () { if (!this || !this._zwEvtRemoved) throw new TypeError('Illegal invocation'); return this._zwEvtRemoved; });
  _seal(XRInputSourcesChangeEvent, 'XRInputSourcesChangeEvent', EventCtor ? EventCtor.prototype : Object.prototype, EventCtor);

  function XRReferenceSpaceEvent(type, init) {
    if (!(this instanceof XRReferenceSpaceEvent)) throw new TypeError("Failed to construct 'XRReferenceSpaceEvent': Please use the 'new' operator.");
    if (arguments.length < 2 || !init || typeof init !== 'object') throw new TypeError("Failed to construct 'XRReferenceSpaceEvent': parameter 2 is not of type 'XRReferenceSpaceEventInit'.");
    if (!init.referenceSpace || !init.referenceSpace._zwRef) throw new TypeError("Failed to construct 'XRReferenceSpaceEvent': referenceSpace is not an XRReferenceSpace.");
    var tr = init.transform === undefined ? null : init.transform;
    if (tr !== null && !(tr && tr._zwRt)) throw new TypeError("Failed to construct 'XRReferenceSpaceEvent': transform is not an XRRigidTransform.");
    _initEvent(this, String(type), init);
    Object.defineProperty(this, '_zwEvtRef', { value: init.referenceSpace, writable: false, enumerable: false, configurable: false });
    Object.defineProperty(this, '_zwEvtTr', { value: tr, writable: false, enumerable: false, configurable: false });
    Object.defineProperty(this, '_zwBrandOk', { value: true, writable: false, enumerable: false, configurable: false });
  }
  _setMeta(XRReferenceSpaceEvent, 'XRReferenceSpaceEvent', 2);
  _defGetter(XRReferenceSpaceEvent.prototype, 'referenceSpace', function () { if (!this || !this._zwEvtRef) throw new TypeError('Illegal invocation'); return this._zwEvtRef; });
  _defGetter(XRReferenceSpaceEvent.prototype, 'transform', function () { if (!this || !this._zwEvtRef) throw new TypeError('Illegal invocation'); return this._zwEvtTr; });
  _seal(XRReferenceSpaceEvent, 'XRReferenceSpaceEvent', EventCtor ? EventCtor.prototype : Object.prototype, EventCtor);

  function XRVisibilityMaskChangeEvent(type, init) {
    if (!(this instanceof XRVisibilityMaskChangeEvent)) throw new TypeError("Failed to construct 'XRVisibilityMaskChangeEvent': Please use the 'new' operator.");
    if (arguments.length < 2 || !init || typeof init !== 'object') throw new TypeError("Failed to construct 'XRVisibilityMaskChangeEvent': parameter 2 is not of type 'XRVisibilityMaskChangeEventInit'.");
    if (!init.session || !init.session._zwS) throw new TypeError("Failed to construct 'XRVisibilityMaskChangeEvent': session is not an XRSession.");
    _initEvent(this, String(type), init);
    Object.defineProperty(this, '_zwEvtSession', { value: init.session, writable: false, enumerable: false, configurable: false });
    Object.defineProperty(this, '_zwEvtEye', { value: _enumValue(init.eye, { none: 1, left: 1, right: 1 }, 'XRVisibilityMaskChangeEvent'), writable: false, enumerable: false, configurable: false });
    Object.defineProperty(this, '_zwEvtIndex', { value: Number(init.index) >>> 0, writable: false, enumerable: false, configurable: false });
    Object.defineProperty(this, '_zwEvtVerts', { value: new Float32Array(init.vertices || []), writable: false, enumerable: false, configurable: false });
    Object.defineProperty(this, '_zwEvtIdx', { value: new Uint32Array(init.indices || []), writable: false, enumerable: false, configurable: false });
    Object.defineProperty(this, '_zwBrandOk', { value: true, writable: false, enumerable: false, configurable: false });
  }
  _setMeta(XRVisibilityMaskChangeEvent, 'XRVisibilityMaskChangeEvent', 2);
  _defGetter(XRVisibilityMaskChangeEvent.prototype, 'session', function () { if (!this || !this._zwEvtSession) throw new TypeError('Illegal invocation'); return this._zwEvtSession; });
  _defGetter(XRVisibilityMaskChangeEvent.prototype, 'eye', function () { if (!this || !this._zwEvtSession) throw new TypeError('Illegal invocation'); return this._zwEvtEye; });
  _defGetter(XRVisibilityMaskChangeEvent.prototype, 'index', function () { if (!this || !this._zwEvtSession) throw new TypeError('Illegal invocation'); return this._zwEvtIndex; });
  _defGetter(XRVisibilityMaskChangeEvent.prototype, 'vertices', function () { if (!this || !this._zwEvtSession) throw new TypeError('Illegal invocation'); return this._zwEvtVerts; });
  _defGetter(XRVisibilityMaskChangeEvent.prototype, 'indices', function () { if (!this || !this._zwEvtSession) throw new TypeError('Illegal invocation'); return this._zwEvtIdx; });
  _seal(XRVisibilityMaskChangeEvent, 'XRVisibilityMaskChangeEvent', EventCtor ? EventCtor.prototype : Object.prototype, EventCtor);

  // ===== XRFrame / spaces / poses / views =====
  function XRFrame() { throw _illegal(); }
  _setMeta(XRFrame, 'XRFrame', 0);
  _seal(XRFrame, 'XRFrame', Object.prototype, Function.prototype);
  function _createFrame(session, time, snap, animationFrame) {
    var f = Object.create(XRFrame.prototype);
    var st = { session: session, time: time, snap: snap, active: true, animationFrame: !!animationFrame };
    Object.defineProperty(f, '_zwFrame', { value: st, writable: false, enumerable: false, configurable: false });
    return f;
  }
  function _requireFrameActive(frame, needAnimation) {
    if (!frame || !frame._zwFrame) throw new TypeError('Illegal invocation');
    if (!frame._zwFrame.active || (needAnimation && !frame._zwFrame.animationFrame)) {
      throw _domErr('XRFrame is not active.', 'InvalidStateError');
    }
  }
  _defGetter(XRFrame.prototype, 'session', function () {
    if (!this || !this._zwFrame) throw new TypeError('Illegal invocation');
    return this._zwFrame.session;
  });
  _defGetter(XRFrame.prototype, 'predictedDisplayTime', function () {
    if (!this || !this._zwFrame) throw new TypeError('Illegal invocation');
    return this._zwFrame.time;
  });

  function XRSpace() { throw _illegal(); }
  _setMeta(XRSpace, 'XRSpace', 0);
  _seal(XRSpace, 'XRSpace', EventTargetProto, EventTargetCtor);

  function XRReferenceSpace() { throw _illegal(); }
  _setMeta(XRReferenceSpace, 'XRReferenceSpace', 0);
  _seal(XRReferenceSpace, 'XRReferenceSpace', XRSpace.prototype, XRSpace);
  function XRBoundedReferenceSpace() { throw _illegal(); }
  _setMeta(XRBoundedReferenceSpace, 'XRBoundedReferenceSpace', 0);
  _seal(XRBoundedReferenceSpace, 'XRBoundedReferenceSpace', XRReferenceSpace.prototype, XRReferenceSpace);

  function _createRefSpace(session, type, isOffset, parent, offset) {
    var bounded = type === 'bounded-floor';
    var obj = Object.create((bounded ? XRBoundedReferenceSpace : XRReferenceSpace).prototype);
    _initET(obj);
    var st = { session: session, type: type || null, offset: !!isOffset, parent: parent || null, offsetMat: offset || null, boundsCache: null };
    Object.defineProperty(obj, '_zwRef', { value: st, writable: false, enumerable: false, configurable: false });
    Object.defineProperty(obj, '_zwBrandOk', { value: true, writable: true, enumerable: false, configurable: true });
    return obj;
  }
  XRReferenceSpace.prototype.getOffsetReferenceSpace = function (originOffset) {
    if (!this || !this._zwRef) throw new TypeError('Illegal invocation');
    if (!originOffset || !originOffset._zwRt) throw new TypeError("Failed to execute 'getOffsetReferenceSpace': argument is not an XRRigidTransform.");
    var ref = this._zwRef;
    var isBounded = this instanceof XRBoundedReferenceSpace;
    var obj = Object.create((isBounded ? XRBoundedReferenceSpace : XRReferenceSpace).prototype);
    _initET(obj);
    var st = { session: ref.session, type: isBounded ? 'bounded-floor' : null, offset: true, parent: this, offsetMat: _cloneMatrix(originOffset._zwRt.matrix), boundsCache: null };
    Object.defineProperty(obj, '_zwRef', { value: st, writable: false, enumerable: false, configurable: false });
    Object.defineProperty(obj, '_zwBrandOk', { value: true, writable: true, enumerable: false, configurable: true });
    return obj;
  };
  _setMeta(XRReferenceSpace.prototype.getOffsetReferenceSpace, 'getOffsetReferenceSpace', 1);
  _defHandler(XRReferenceSpace.prototype, 'onreset', 'reset');
  _defGetter(XRBoundedReferenceSpace.prototype, 'boundsGeometry', function () {
    if (!this || !this._zwRef) throw new TypeError('Illegal invocation');
    var ref = this._zwRef, sess = ref.session, snap = sess._zwS.lastSnap;
    var bounds = snap && snap.bounds;
    if (!bounds) bounds = [];
    var cur = this._zwRef.boundsCache;
    if (cur && cur.src === bounds) return cur.out;
    // Compose offset transforms from this space up to the root bounded space.
    var offsets = [], rr = ref, guard = 0;
    while (rr && rr.offset && guard++ < 64) { offsets.push(rr.offsetMat || _ident); rr = rr.parent ? rr.parent._zwRef : null; }
    var pts = [];
    for (var i = 0; i < bounds.length; i++) {
      var b = bounds[i];
      var p = [Number(b.x) || 0, 0, Number(b.z) || 0, 1];
      for (var oi = offsets.length - 1; oi >= 0; oi--) {
        var im = _inv(offsets[oi]);
        var q = [im[0] * p[0] + im[4] * p[1] + im[8] * p[2] + im[12], im[1] * p[0] + im[5] * p[1] + im[9] * p[2] + im[13], im[2] * p[0] + im[6] * p[1] + im[10] * p[2] + im[14], 1];
        p = q;
      }
      pts.push(_point(p[0], p[1], p[2], 1));
    }
    var out = Object.freeze(pts);
    this._zwRef.boundsCache = { src: bounds, out: out };
    return out;
  });

  function XRView() { throw _illegal(); }
  _setMeta(XRView, 'XRView', 0);
  _seal(XRView, 'XRView', Object.prototype, Function.prototype);
  function _projectionFromFov(cfg, session) {
    var fov = cfg.fieldOfView;
    if (!fov) return _f32(cfg.projectionMatrix || _ident);
    var rad = Math.PI / 180;
    var l = -Math.tan((Number(fov.leftDegrees) || 0) * rad);
    var r = Math.tan((Number(fov.rightDegrees) || 0) * rad);
    var b = -Math.tan((Number(fov.downDegrees) || 0) * rad);
    var t = Math.tan((Number(fov.upDegrees) || 0) * rad);
    var rs = session && session._zwS && session._zwS.renderState ? session._zwS.renderState._zwRS : null;
    var near = rs && isFinite(rs.depthNear) ? rs.depthNear : 0.1;
    var far = rs && isFinite(rs.depthFar) ? rs.depthFar : 1000;
    var m0 = 2 / (r - l), m5 = 2 / (t - b);
    var m8 = (r + l) / (r - l), m9 = (t + b) / (t - b);
    var m10 = -(far + near) / (far - near);
    var m14 = (-2 * far * near) / (far - near);
    return _f32([m0, 0, 0, 0, 0, m5, 0, 0, m8, m9, m10, -1, 0, 0, m14, 0]);
  }
  function _createView(cfg, index, baseFromViewer, session) {
    var obj = Object.create(XRView.prototype);
    var eye = cfg.eye || 'none';
    var proj = cfg.fieldOfView ? _projectionFromFov(cfg, session) : _f32(cfg.projectionMatrix || _ident);
    var offMat = cfg.viewOffset ? _matCfg(cfg.viewOffset) : _ident;
    var viewMat = _mul(baseFromViewer, offMat);
    var transform = M.transformFromMatrix(viewMat);
    var cam = null;
    if (session && session._zwS && session._zwS.enabledFeatures.indexOf('camera-access') >= 0 && cfg.cameraImageInit) {
      cam = Object.create(globalThis.XRCamera ? globalThis.XRCamera.prototype : Object.prototype);
      Object.defineProperty(cam, '_zwCamera', { value: { width: cfg.cameraImageInit.width, height: cfg.cameraImageInit.height }, writable: false, enumerable: false, configurable: false });
    }
    var st = {
      eye: eye, index: index, projectionMatrix: proj, transform: transform,
      recommendedViewportScale: (typeof cfg.recommendedViewportScale === 'number') ? cfg.recommendedViewportScale : 0.5,
      isFirstPersonObserver: !!cfg.isFirstPersonObserver, requestedScale: undefined,
      viewportCache: null, session: session, camera: cam
    };
    Object.defineProperty(obj, '_zwView', { value: st, writable: false, enumerable: false, configurable: false });
    return obj;
  }
  _defGetter(XRView.prototype, 'eye', function () { if (!this || !this._zwView) throw new TypeError('Illegal invocation'); return this._zwView.eye; });
  _defGetter(XRView.prototype, 'index', function () { if (!this || !this._zwView) throw new TypeError('Illegal invocation'); return this._zwView.index; });
  _defGetter(XRView.prototype, 'recommendedViewportScale', function () { if (!this || !this._zwView) throw new TypeError('Illegal invocation'); return this._zwView.recommendedViewportScale; });
  _defGetter(XRView.prototype, 'isFirstPersonObserver', function () { if (!this || !this._zwView) throw new TypeError('Illegal invocation'); return this._zwView.isFirstPersonObserver; });
  _defGetter(XRView.prototype, 'projectionMatrix', function () { if (!this || !this._zwView) throw new TypeError('Illegal invocation'); return this._zwView.projectionMatrix; });
  _defGetter(XRView.prototype, 'transform', function () { if (!this || !this._zwView) throw new TypeError('Illegal invocation'); return this._zwView.transform; });
  _defGetter(XRView.prototype, 'camera', function () { if (!this || !this._zwView) throw new TypeError('Illegal invocation'); return this._zwView.camera || null; });
  XRView.prototype.requestViewportScale = function (scale) {
    if (!this || !this._zwView) throw new TypeError('Illegal invocation');
    var sv = this._zwView;
    if (scale === null || scale === undefined) {
      sv.requestedScale = null;
      if (sv.session && sv.session._zwS) sv.session._zwS.viewScale = 1.0;
      return;
    }
    var n = Number(scale);
    if (!isFinite(n) || n <= 0) return;
    sv.requestedScale = n;
    if (sv.session && sv.session._zwS) sv.session._zwS.viewScale = Math.max(1e-6, n);
  };
  _setMeta(XRView.prototype.requestViewportScale, 'requestViewportScale', 1);

  function XRViewport() { throw _illegal(); }
  _setMeta(XRViewport, 'XRViewport', 0);
  _seal(XRViewport, 'XRViewport', Object.prototype, Function.prototype);
  function _createViewport(x, y, width, height) {
    var o = Object.create(XRViewport.prototype);
    Object.defineProperty(o, '_zwVp', { value: { x: x, y: y, width: width, height: height }, writable: false, enumerable: false, configurable: false });
    return o;
  }
  _defGetter(XRViewport.prototype, 'x', function () { if (!this || !this._zwVp) throw new TypeError('Illegal invocation'); return this._zwVp.x; });
  _defGetter(XRViewport.prototype, 'y', function () { if (!this || !this._zwVp) throw new TypeError('Illegal invocation'); return this._zwVp.y; });
  _defGetter(XRViewport.prototype, 'width', function () { if (!this || !this._zwVp) throw new TypeError('Illegal invocation'); return this._zwVp.width; });
  _defGetter(XRViewport.prototype, 'height', function () { if (!this || !this._zwVp) throw new TypeError('Illegal invocation'); return this._zwVp.height; });

  function XRPose() { throw _illegal(); }
  _setMeta(XRPose, 'XRPose', 0);
  _seal(XRPose, 'XRPose', Object.prototype, Function.prototype);
  function XRViewerPose() { throw _illegal(); }
  _setMeta(XRViewerPose, 'XRViewerPose', 0);
  _seal(XRViewerPose, 'XRViewerPose', XRPose.prototype, XRPose);
  function _createPose(transformMat, emulated, linVel, angVel, viewerPose) {
    var proto = viewerPose ? XRViewerPose.prototype : XRPose.prototype;
    var o = Object.create(proto);
    var transform = M.transformFromMatrix(transformMat);
    var lv = linVel ? _point(linVel[0], linVel[1], linVel[2], 0) : null;
    var av = angVel ? _point(angVel[0], angVel[1], angVel[2], 0) : null;
    Object.defineProperty(o, '_zwPose', { value: { transform: transform, emulated: !!emulated, linearVelocity: lv, angularVelocity: av, views: null, _viewer: !!viewerPose }, writable: false, enumerable: false, configurable: false });
    return o;
  }
  _defGetter(XRPose.prototype, 'transform', function () { if (!this || !this._zwPose) throw new TypeError('Illegal invocation'); return this._zwPose.transform; });
  _defGetter(XRPose.prototype, 'linearVelocity', function () { if (!this || !this._zwPose) throw new TypeError('Illegal invocation'); return this._zwPose.linearVelocity; });
  _defGetter(XRPose.prototype, 'angularVelocity', function () { if (!this || !this._zwPose) throw new TypeError('Illegal invocation'); return this._zwPose.angularVelocity; });
  _defGetter(XRPose.prototype, 'emulatedPosition', function () { if (!this || !this._zwPose) throw new TypeError('Illegal invocation'); return this._zwPose.emulated; });
  _defGetter(XRViewerPose.prototype, 'views', function () { if (!this || !this._zwPose) throw new TypeError('Illegal invocation'); return this._zwPose.views; });

  // ===== XRInputSource / XRInputSourceArray =====
  function XRInputSource() { throw _illegal(); }
  _setMeta(XRInputSource, 'XRInputSource', 0);
  _seal(XRInputSource, 'XRInputSource', Object.prototype, Function.prototype);
  function XRInputSourceArray() { throw _illegal(); }
  _setMeta(XRInputSourceArray, 'XRInputSourceArray', 0);
  _seal(XRInputSourceArray, 'XRInputSourceArray', Object.prototype, Function.prototype);
  function _createInputSourceArray() {
    var target = Object.create(XRInputSourceArray.prototype);
    var items = [];
    Object.defineProperty(target, '_zwArr', { value: { items: items }, writable: false, enumerable: false, configurable: false });
    return target;
  }
  function _updateInputArray(arr, list) {
    var st = arr._zwArr;
    for (var i = 0; i < st.items.length; i++) { try { delete arr[i]; } catch (_e) {} }
    st.items = list.slice();
    for (var j = 0; j < st.items.length; j++) {
      Object.defineProperty(arr, String(j), { value: st.items[j], writable: false, enumerable: true, configurable: true });
    }
  }
  _defGetter(XRInputSourceArray.prototype, 'length', function () { if (!this || !this._zwArr) throw new TypeError('Illegal invocation'); return this._zwArr.items.length; });
  Object.defineProperty(XRInputSourceArray.prototype, Symbol.iterator, { value: Array.prototype[Symbol.iterator], writable: true, enumerable: false, configurable: true });
  XRInputSourceArray.prototype.entries = Array.prototype.entries;
  XRInputSourceArray.prototype.keys = Array.prototype.keys;
  XRInputSourceArray.prototype.values = Array.prototype.values;
  XRInputSourceArray.prototype.forEach = Array.prototype.forEach;
  try {
    Object.defineProperty(XRInputSourceArray.prototype, Symbol.toStringTag, { value: 'XRInputSourceArray', configurable: true });
    var _arrProxy = null;
  } catch (_eArrTag) {}
  var _inputBrand = {};
  function _gamepadIndexFor(type) {
    if (type === 'trigger') return 0;
    if (type === 'grip') return 1;
    if (type === 'touchpad') return 2;
    if (type === 'thumbstick') return 3;
    if (type === 'thumbrest') return 4;
    return -1;
  }
  function _applyGamepadState(gp, ctrl) {
    if (!gp || !ctrl) return;
    gp.connected = true;
    var bs = ctrl.buttonState || {};
    for (var t in bs) {
      var idx = _gamepadIndexFor(t);
      if (idx < 0 || idx >= gp.buttons.length) continue;
      var b = gp.buttons[idx], st = bs[t];
      b.pressed = !!st.pressed;
      b.touched = !!st.touched;
      b.value = (st.value !== undefined && st.value !== null) ? Number(st.value) : (b.pressed ? 1 : 0);
      if (st.xValue !== undefined || st.yValue !== undefined) {
        gp.axes[0] = Number(st.xValue) || 0;
        gp.axes[1] = Number(st.yValue) || 0;
      }
    }
    gp.timestamp = (typeof performance !== 'undefined' && performance.now) ? performance.now() : Date.now();
  }
  function _makeGamepad(ctrl) {
    if (!ctrl || !ctrl.supportedButtons || !ctrl.supportedButtons.length) return null;
    var buttons = [
      { pressed: false, touched: false, value: 0 },
      { pressed: false, touched: false, value: 0 },
      { pressed: false, touched: false, value: 0 }
    ];
    var gp = {
      id: '', index: -1, connected: true, mapping: 'xr-standard',
      timestamp: (typeof performance !== 'undefined' && performance.now) ? performance.now() : 0,
      axes: [0, 0], buttons: buttons, vibrationActuator: null
    };
    _applyGamepadState(gp, ctrl);
    return gp;
  }
  function _createInputSource(ctrl) {
    var o = Object.create(XRInputSource.prototype);
    var targetSpace = _createInputSpace(ctrl, 'targetRay');
    var gripSpace = ctrl.gripOrigin ? _createInputSpace(ctrl, 'grip') : null;
    var profiles = Object.freeze(ctrl.profiles ? ctrl.profiles.slice() : []);
    var st = {
      ctrl: ctrl, handedness: ctrl.handedness, targetRayMode: ctrl.targetRayMode,
      targetRaySpace: targetSpace, gripSpace: gripSpace, profiles: profiles, skipRendering: !!ctrl.skipRendering,
      gamepad: _makeGamepad(ctrl)
    };
    Object.defineProperty(o, '_zwInput', { value: st, writable: false, enumerable: false, configurable: false });
    return o;
  }
  function _createInputSpace(ctrl, kind) {
    var o = Object.create(XRSpace.prototype);
    _initET(o);
    var st = { session: ctrl._zwSess, input: ctrl, kind: kind };
    Object.defineProperty(o, '_zwSpace', { value: st, writable: false, enumerable: false, configurable: false });
    Object.defineProperty(o, '_zwBrandOk', { value: true, writable: true, enumerable: false, configurable: true });
    return o;
  }
  _defGetter(XRInputSource.prototype, 'handedness', function () { if (!this || !this._zwInput) throw new TypeError('Illegal invocation'); return this._zwInput.handedness; });
  _defGetter(XRInputSource.prototype, 'targetRayMode', function () { if (!this || !this._zwInput) throw new TypeError('Illegal invocation'); return this._zwInput.targetRayMode; });
  _defGetter(XRInputSource.prototype, 'targetRaySpace', function () { if (!this || !this._zwInput) throw new TypeError('Illegal invocation'); return this._zwInput.targetRaySpace; });
  _defGetter(XRInputSource.prototype, 'gripSpace', function () { if (!this || !this._zwInput) throw new TypeError('Illegal invocation'); return this._zwInput.gripSpace; });
  _defGetter(XRInputSource.prototype, 'profiles', function () { if (!this || !this._zwInput) throw new TypeError('Illegal invocation'); return this._zwInput.profiles; });
  _defGetter(XRInputSource.prototype, 'skipRendering', function () { if (!this || !this._zwInput) throw new TypeError('Illegal invocation'); return this._zwInput.skipRendering; });
  _defGetter(XRInputSource.prototype, 'gamepad', function () { if (!this || !this._zwInput) throw new TypeError('Illegal invocation'); return this._zwInput.gamepad || null; });

  // ===== XRLayer / XRWebGLLayer =====
  function XRLayer() { throw _illegal(); }
  _setMeta(XRLayer, 'XRLayer', 0);
  _seal(XRLayer, 'XRLayer', EventTargetProto, EventTargetCtor);
  function XRWebGLLayer() { throw _illegal(); }
  // Real constructor is installed as function below; keep function declaration semantics.
  function _glCtxLost(gl) {
    try { if (typeof gl.isContextLost === 'function' && gl.isContextLost()) return true; } catch (_e) {}
    return !!(gl && gl._zwContextLost);
  }
  function XRWebGLLayerCtor(session, context, layerInit) {
    if (!(this instanceof XRWebGLLayerCtor)) throw new TypeError("Failed to construct 'XRWebGLLayer': Please use the 'new' operator.");
    if (arguments.length < 2) throw new TypeError("Failed to construct 'XRWebGLLayer': 2 arguments required.");
    if (!session || !session._zwS) throw new TypeError("Failed to construct 'XRWebGLLayer': session is not an XRSession.");
    if (session._zwS.ended) throw _domErr('Cannot create XRWebGLLayer with an ended session.', 'InvalidStateError');
    if (!context || typeof context !== 'object' || typeof context.createFramebuffer !== 'function') throw new TypeError("Failed to construct 'XRWebGLLayer': context is not an XRWebGLRenderingContext.");
    if (_glCtxLost(context)) throw _domErr('Cannot create XRWebGLLayer with a lost context.', 'InvalidStateError');
    if (session._zwS.mode !== 'inline' && !context._zwXRCompatible) throw _domErr('Context is not XR compatible.', 'InvalidStateError');
    var init = (layerInit && typeof layerInit === 'object') ? layerInit : {};
    var factor = init.framebufferScaleFactor;
    if (factor === undefined || factor === null) factor = 1.0;
    factor = Number(factor);
    if (!isFinite(factor) || factor < 0) throw new TypeError("Failed to construct 'XRWebGLLayer': invalid framebufferScaleFactor.");
    var nativeScale = 1.0 / ((session._zwS.device && session._zwS.device.controller && session._zwS.device.controller.defaultFramebufferScale_) || 1.0);
    if (!(nativeScale > 0) || !isFinite(nativeScale)) nativeScale = 1.0;
    var effScale = Math.min(Math.max(factor, 0.01), nativeScale);
    var baseW = Number(context.drawingBufferWidth) || (context.canvas && Number(context.canvas.width)) || 300;
    var baseH = Number(context.drawingBufferHeight) || (context.canvas && Number(context.canvas.height)) || 150;
    if (!(baseW > 0)) baseW = 300;
    if (!(baseH > 0)) baseH = 150;
    var fbW = Math.max(1, Math.floor(baseW * effScale));
    var fbH = Math.max(1, Math.floor(baseH * effScale));
    var fb = null;
    if (session._zwS.mode !== 'inline') {
      try { fb = context.createFramebuffer(); } catch (_eFb) {}
      if (!fb) fb = { _zwXrFramebuffer: true };
      try {
        fb._zwXrFramebuffer = true;
        fb._zwXrSession = session;
      } catch (_eFbMark) {}
    }
    _initET(this);
    var st = {
      session: session, context: context, antialias: init.antialias === undefined ? true : !!init.antialias,
      ignoreDepthValues: !!init.ignoreDepthValues, fixedFoveation: null,
      framebuffer: fb, framebufferWidth: fbW, framebufferHeight: fbH,
      viewports: Object.create(null)
    };
    Object.defineProperty(this, '_zwLayer', { value: st, writable: false, enumerable: false, configurable: false });
    Object.defineProperty(this, '_zwBrandOk', { value: true, writable: false, enumerable: false, configurable: false });
  }
  _setMeta(XRWebGLLayerCtor, 'XRWebGLLayer', 2);
  XRWebGLLayerCtor.prototype = Object.create(XRLayer.prototype);
  _seal(XRWebGLLayerCtor, 'XRWebGLLayer', XRLayer.prototype, XRLayer);
  Object.defineProperty(XRWebGLLayerCtor, 'getNativeFramebufferScaleFactor', {
    value: function (session) {
      if (!session || !session._zwS) throw new TypeError("Failed to execute 'getNativeFramebufferScaleFactor': argument is not an XRSession.");
      var d = session._zwS.device;
      var s = (d && d.controller && d.controller.defaultFramebufferScale_) || 1.0;
      return 1.0 / s;
    }, writable: true, enumerable: true, configurable: true
  });
  _setMeta(XRWebGLLayerCtor.getNativeFramebufferScaleFactor, 'getNativeFramebufferScaleFactor', 1);
  _defGetter(XRWebGLLayerCtor.prototype, 'antialias', function () { if (!this || !this._zwLayer) throw new TypeError('Illegal invocation'); return this._zwLayer.antialias; });
  _defGetter(XRWebGLLayerCtor.prototype, 'ignoreDepthValues', function () { if (!this || !this._zwLayer) throw new TypeError('Illegal invocation'); return this._zwLayer.ignoreDepthValues; });
  _defGetter(XRWebGLLayerCtor.prototype, 'framebuffer', function () { if (!this || !this._zwLayer) throw new TypeError('Illegal invocation'); return this._zwLayer.framebuffer; });
  _defGetter(XRWebGLLayerCtor.prototype, 'framebufferWidth', function () { if (!this || !this._zwLayer) throw new TypeError('Illegal invocation'); return this._zwLayer.framebufferWidth; });
  _defGetter(XRWebGLLayerCtor.prototype, 'framebufferHeight', function () { if (!this || !this._zwLayer) throw new TypeError('Illegal invocation'); return this._zwLayer.framebufferHeight; });
  _defGetter(XRWebGLLayerCtor.prototype, 'fixedFoveation', function () { if (!this || !this._zwLayer) throw new TypeError('Illegal invocation'); return this._zwLayer.fixedFoveation; });
  Object.defineProperty(XRWebGLLayerCtor.prototype, 'fixedFoveation', {
    get: Object.getOwnPropertyDescriptor(XRWebGLLayerCtor.prototype, 'fixedFoveation').get,
    set: _setMeta(function (v) {
      if (!this || !this._zwLayer) throw new TypeError('Illegal invocation');
      if (v === null || v === undefined) { this._zwLayer.fixedFoveation = null; return; }
      var n = Number(v);
      if (!isFinite(n)) { this._zwLayer.fixedFoveation = null; return; }
      this._zwLayer.fixedFoveation = Math.min(1, Math.max(0, n));
    }, 'set fixedFoveation', 1), enumerable: true, configurable: true
  });
  XRWebGLLayerCtor.prototype.getViewport = function (view) {
    if (!this || !this._zwLayer) throw new TypeError('Illegal invocation');
    if (arguments.length < 1) throw new TypeError("Failed to execute 'getViewport': 1 argument required.");
    if (!view || !view._zwView) return null;
    var st = this._zwLayer, vst = view._zwView;
    if (vst.viewportCache && vst.viewportCache.layer === this) return vst.viewportCache.vp;
    var conn = Number(vst.connCount) || 2;
    var baseW = Math.max(1, Math.floor(st.framebufferWidth / Math.max(1, conn)));
    var baseX = vst.index * baseW;
    if (baseX + baseW > st.framebufferWidth) baseW = Math.max(1, st.framebufferWidth - baseX);
    var scale = (vst.session && vst.session._zwS && isFinite(vst.session._zwS.viewScale)) ? vst.session._zwS.viewScale : 1.0;
    var w = Math.max(1, Math.floor(baseW * scale));
    var h = Math.max(1, Math.floor(st.framebufferHeight * scale));
    if (w > baseW) w = baseW;
    if (h > st.framebufferHeight) h = st.framebufferHeight;
    var x = baseX;
    var y = 0;
    var vp = _createViewport(x, y, w, h);
    vst.viewportCache = { layer: this, vp: vp };
    return vp;
  };
  _setMeta(XRWebGLLayerCtor.prototype.getViewport, 'getViewport', 1);

  // WebGL makeXRCompatible
  function _patchGL(proto) {
    if (!proto || !Object.prototype.hasOwnProperty.call(proto, 'makeXRCompatible')) {
      if (proto) {
        try {
          Object.defineProperty(proto, 'makeXRCompatible', {
            value: function makeXRCompatible() {
              if (!this) return Promise.reject(new TypeError('Illegal invocation'));
              if (globalThis.__zwXrSpatialTrackingDisabled === true) return Promise.reject(_domErr('xr-spatial-tracking permissions policy is required.', 'SecurityError'));
              if (_glCtxLost(this)) return Promise.reject(_domErr('WebGL context is lost.', 'InvalidStateError'));
              var anyDev = false;
              try {
                var sys = _windowSystem && _windowSystem._zwSystem;
                if (sys) for (var di = 0; di < sys.devices.length; di++) if (sys.devices[di].connected) { anyDev = true; break; }
              } catch (_eMxDev) {}
              if (!anyDev) return Promise.reject(_domErr('No XR device available.', 'InvalidStateError'));
              Object.defineProperty(this, '_zwXRCompatible', { value: true, writable: true, enumerable: false, configurable: true });
              try { if (this._zwGlState && this._zwGlState._attrs) this._zwGlState._attrs.xrCompatible = true; } catch (_eMxAttr) {}
              return Promise.resolve();
            }, writable: true, enumerable: true, configurable: true
          });
        } catch (_eGL) {}
      }
    }
  }
  _patchGL(globalThis.WebGLRenderingContext && globalThis.WebGLRenderingContext.prototype);
  _patchGL(globalThis.WebGL2RenderingContext && globalThis.WebGL2RenderingContext.prototype);

  // ===== XRRenderState / XRSession =====
  function XRRenderState() { throw _illegal(); }
  _setMeta(XRRenderState, 'XRRenderState', 0);
  _seal(XRRenderState, 'XRRenderState', Object.prototype, Function.prototype);
  function _createRenderState(mode) {
    var o = Object.create(XRRenderState.prototype);
    var st = {
      depthNear: 0.1, depthFar: 1000, inlineVerticalFieldOfView: mode === 'inline' ? Math.PI / 2 : null,
      baseLayer: null, passthroughFullyObscured: null, layers: null
    };
    Object.defineProperty(o, '_zwRS', { value: st, writable: false, enumerable: false, configurable: false });
    return o;
  }
  _defGetter(XRRenderState.prototype, 'depthNear', function () { if (!this || !this._zwRS) throw new TypeError('Illegal invocation'); return this._zwRS.depthNear; });
  _defGetter(XRRenderState.prototype, 'depthFar', function () { if (!this || !this._zwRS) throw new TypeError('Illegal invocation'); return this._zwRS.depthFar; });
  _defGetter(XRRenderState.prototype, 'inlineVerticalFieldOfView', function () { if (!this || !this._zwRS) throw new TypeError('Illegal invocation'); return this._zwRS.inlineVerticalFieldOfView; });
  _defGetter(XRRenderState.prototype, 'baseLayer', function () { if (!this || !this._zwRS) throw new TypeError('Illegal invocation'); return this._zwRS.baseLayer; });
  _defGetter(XRRenderState.prototype, 'passthroughFullyObscured', function () { if (!this || !this._zwRS) throw new TypeError('Illegal invocation'); return this._zwRS.passthroughFullyObscured; });
  _defGetter(XRRenderState.prototype, 'layers', function () { if (!this || !this._zwRS) throw new TypeError('Illegal invocation'); return this._zwRS.layers; });

  function XRSession() { throw _illegal(); }
  _setMeta(XRSession, 'XRSession', 0);
  _seal(XRSession, 'XRSession', EventTargetProto, EventTargetCtor);

  function _sessionSetVisibility(sess, state) {
    if (sess._zwS.ended) return;
    if (sess._zwS.visibilityState === state) return;
    sess._zwS.visibilityState = state;
    if (state === 'hidden') {
      if (sess._zwS.timer != null) { try { clearTimeout(sess._zwS.timer); } catch (_e) {} sess._zwS.timer = null; }
    } else {
      _scheduleSessionFrame(sess);
    }
    var ev = new XRSessionEvent('visibilitychange', { session: sess });
    _fire(sess, 'visibilitychange', ev);
  }
  function _endSession(sess) {
    if (!sess || !sess._zwS || sess._zwS.ended) return Promise.resolve();
    var st = sess._zwS;
    st.ended = true;
    if (st.timer != null) { try { clearTimeout(st.timer); } catch (_e) {} st.timer = null; }
    st.callbacks = [];
    for (var _gi = 0; _gi < (st.inputEntries || []).length; _gi++) {
      var _gEnt = st.inputEntries[_gi];
      if (_gEnt && _gEnt.source && _gEnt.source._zwInput && _gEnt.source._zwInput.gamepad) _gEnt.source._zwInput.gamepad.connected = false;
    }
    var sysObj = st.system;
    var sysSt = (sysObj && sysObj._zwSystem) ? sysObj._zwSystem : sysObj;
    var idx = sysSt._zwSessions ? sysSt._zwSessions.indexOf(sess) : -1;
    if (idx >= 0) sysSt._zwSessions.splice(idx, 1);
    if (st.exclusive && sysSt) sysSt._zwExclusive = null;
    try { if (globalThis.__zwXrOverlay && globalThis.__zwXrOverlay.session === sess) globalThis.__zwXrOverlay = null; } catch (_eXrOvE) {}
    if (!st.endScheduled) {
      st.endScheduled = true;
      setTimeout(function () {
        if (st.endFired) return;
        st.endFired = true;
        try { _fire(sess, 'end', new XRSessionEvent('end', { session: sess })); } catch (_eS) {}
      }, 0);
    }
    return Promise.resolve();
  }
  XRSession.prototype.updateRenderState = function (init) {
    if (!this || !this._zwS) throw new TypeError('Illegal invocation');
    var st = this._zwS;
    if (st.ended) throw _domErr('Cannot update render state on an ended session.', 'InvalidStateError');
    if (init !== undefined && init !== null && typeof init !== 'object') throw new TypeError("Failed to execute 'updateRenderState': argument is not a dictionary.");
    var dict = init || {};
    var pending = st.pendingRenderState || {};
    if (dict.baseLayer !== undefined && dict.layers !== undefined && dict.baseLayer !== null && dict.layers !== null) {
      throw _domErr('baseLayer and layers cannot both be set.', 'NotSupportedError');
    }
    if (dict.baseLayer !== undefined) {
      if (dict.baseLayer !== null && (typeof dict.baseLayer !== 'object' || !dict.baseLayer._zwLayer || dict.baseLayer._zwLayer.session !== this)) {
        throw _domErr('baseLayer belongs to a different session.', 'InvalidStateError');
      }
      pending.baseLayer = dict.baseLayer;
      if (dict.baseLayer !== null) pending.layers = null;
    }
    if (dict.depthNear !== undefined) { var dn = Number(dict.depthNear); if (isFinite(dn)) pending.depthNear = Math.max(0, dn); }
    if (dict.depthFar !== undefined) { var df = Number(dict.depthFar); if (isFinite(df)) pending.depthFar = Math.max(0, df); }
    if (dict.inlineVerticalFieldOfView !== undefined) {
      if (st.mode !== 'inline') throw _domErr('inlineVerticalFieldOfView is only valid for inline sessions.', 'InvalidStateError');
      var fov = Number(dict.inlineVerticalFieldOfView); if (isFinite(fov)) pending.inlineVerticalFieldOfView = Math.max(0.01, Math.min(Math.PI - 0.01, fov));
    }
    if (dict.passthroughFullyObscured !== undefined) pending.passthroughFullyObscured = (dict.passthroughFullyObscured === null ? null : !!dict.passthroughFullyObscured);
    if (dict.layers !== undefined) {
      if (dict.layers !== null) {
        if (!Array.isArray(dict.layers) && !(typeof dict.layers === 'object' && typeof dict.layers.length === 'number')) throw new TypeError('Invalid layers sequence');
        var arr = [], seenLayers = [];
        for (var i = 0; i < dict.layers.length; i++) {
          var l = dict.layers[i];
          var lSess = l && l._zwComp ? l._zwComp.session : (l && l._zwLayer ? l._zwLayer.session : null);
          if (!lSess) throw new TypeError('layers element is not an XRLayer.');
          if (lSess !== this) throw new TypeError('Layer belongs to a different session.');
          if (l._zwComp && l._zwComp.destroyed) throw _domErr('Layer has been destroyed.', 'InvalidStateError');
          if (seenLayers.indexOf(l) >= 0) throw new TypeError('Duplicate layers are not allowed.');
          seenLayers.push(l);
          arr.push(l);
        }
        if (arr.length > 1 && st.enabledFeatures.indexOf('layers') < 0) throw _domErr('Multiple layers require the layers feature.', 'NotSupportedError');
        var maxL = st.enabledFeatures.indexOf('layers') >= 0 ? 4 : 1;
        if (arr.length > maxL) throw _domErr('Too many layers for maxRenderLayers.', 'NotSupportedError');
        pending.layers = Object.freeze(arr);
        pending.baseLayer = null;
      } else pending.layers = null;
    }
    st.pendingRenderState = pending;
    if (st.callbacks.length) _scheduleSessionFrame(this);
    return undefined;
  };
  _setMeta(XRSession.prototype.updateRenderState, 'updateRenderState', 0);
  function _applyPendingRenderState(sess) {
    var st = sess._zwS;
    var p = st.pendingRenderState;
    if (!p) return;
    st.pendingRenderState = null;
    var rs = st.renderState._zwRS;
    for (var k in p) if (Object.prototype.hasOwnProperty.call(p, k)) rs[k] = p[k];
    if (rs.layers && rs.baseLayer && rs.layers.length) {
      // Spec: layers take precedence over baseLayer when provided.
    }
  }
  XRSession.prototype.requestAnimationFrame = function (cb) {
    if (!this || !this._zwS) throw new TypeError('Illegal invocation');
    if (arguments.length < 1 || typeof cb !== 'function') throw new TypeError("Failed to execute 'requestAnimationFrame': callback is not a function.");
    var st = this._zwS;
    if (st.ended) return 0;
    var id = ++st.nextFrameId;
    st.callbacks.push({ id: id, cb: cb });
    _scheduleSessionFrame(this);
    return id;
  };
  _setMeta(XRSession.prototype.requestAnimationFrame, 'requestAnimationFrame', 1);
  XRSession.prototype.cancelAnimationFrame = function (handle) {
    if (!this || !this._zwS) throw new TypeError('Illegal invocation');
    if (arguments.length < 1) throw new TypeError("Failed to execute 'cancelAnimationFrame' on 'XRSession': 1 argument required.");
    var n = Number(handle) >>> 0;
    var st = this._zwS;
    for (var i = 0; i < st.callbacks.length; i++) {
      if (st.callbacks[i].id === n) { st.callbacks.splice(i, 1); return undefined; }
    }
    if (st.currentBatch) {
      for (var j = 0; j < st.currentBatch.length; j++) {
        if (st.currentBatch[j].id === n) { st.currentBatch[j].cancelled = true; break; }
      }
    }
    return undefined;
  };
  _setMeta(XRSession.prototype.cancelAnimationFrame, 'cancelAnimationFrame', 1);
  XRSession.prototype.end = function () {
    if (!this || !this._zwS) return Promise.reject(new TypeError('Illegal invocation'));
    return _endSession(this);
  };
  _setMeta(XRSession.prototype.end, 'end', 0);
  XRSession.prototype.requestReferenceSpace = function (type) {
    if (!this || !this._zwS) return Promise.reject(new TypeError('Illegal invocation'));
    var st = this._zwS;
    var t = String(type);
    if (['viewer', 'local', 'local-floor', 'bounded-floor', 'unbounded'].indexOf(t) < 0) {
      return Promise.reject(new TypeError("Failed to execute 'requestReferenceSpace': '" + t + "' is not a valid XRReferenceSpaceType."));
    }
    if (st.ended) return Promise.reject(_domErr('Session has ended.', 'InvalidStateError'));
    if (t === 'bounded-floor' && st.mode === 'inline') return Promise.reject(_domErr('bounded-floor is not supported in inline sessions.', 'NotSupportedError'));
    if (t === 'unbounded' && st.mode === 'inline') return Promise.reject(_domErr('unbounded is not supported in inline sessions.', 'NotSupportedError'));
    var need = t;
    if (['viewer', 'local', 'local-floor', 'bounded-floor', 'unbounded'].indexOf(t) >= 0) {
      var defaults = { inline: ['viewer'], 'immersive-vr': ['viewer', 'local'], 'immersive-ar': ['viewer', 'local'] }[st.mode] || ['viewer'];
      if (defaults.indexOf(t) < 0 && st.enabledFeatures.indexOf(t) < 0) {
        return Promise.reject(_domErr('Reference space feature not requested/enabled.', 'NotSupportedError'));
      }
    }
    var space = _createRefSpace(this, t, false, null, null);
    st.spaces.push(space);
    return Promise.resolve(space);
  };
  _setMeta(XRSession.prototype.requestReferenceSpace, 'requestReferenceSpace', 1);
  XRSession.prototype.updateTargetFrameRate = function (rate) {
    if (!this || !this._zwS) return Promise.reject(new TypeError('Illegal invocation'));
    var n = Number(rate);
    if (!isFinite(n) || n <= 0) return Promise.reject(new TypeError('Invalid frame rate.'));
    return Promise.reject(_domErr('Frame rate control is not supported.', 'NotSupportedError'));
  };
  _setMeta(XRSession.prototype.updateTargetFrameRate, 'updateTargetFrameRate', 1);

  _defGetter(XRSession.prototype, 'visibilityState', function () { if (!this || !this._zwS) throw new TypeError('Illegal invocation'); return this._zwS.visibilityState; });
  _defGetter(XRSession.prototype, 'frameRate', function () { if (!this || !this._zwS) throw new TypeError('Illegal invocation'); return null; });
  _defGetter(XRSession.prototype, 'supportedFrameRates', function () { if (!this || !this._zwS) throw new TypeError('Illegal invocation'); return null; });
  _defGetter(XRSession.prototype, 'renderState', function () { if (!this || !this._zwS) throw new TypeError('Illegal invocation'); return this._zwS.renderState; });
  _defGetter(XRSession.prototype, 'inputSources', function () { if (!this || !this._zwS) throw new TypeError('Illegal invocation'); return this._zwS.inputSources; });
  _defGetter(XRSession.prototype, 'trackedSources', function () { if (!this || !this._zwS) throw new TypeError('Illegal invocation'); return this._zwS.inputSources; });
  _defGetter(XRSession.prototype, 'enabledFeatures', function () { if (!this || !this._zwS) throw new TypeError('Illegal invocation'); return this._zwS.enabledFeatures; });
  _defGetter(XRSession.prototype, 'isSystemKeyboardSupported', function () { if (!this || !this._zwS) throw new TypeError('Illegal invocation'); return false; });
  _defGetter(XRSession.prototype, 'environmentBlendMode', function () { if (!this || !this._zwS) throw new TypeError('Illegal invocation'); return this._zwS.device.environmentBlendMode || 'opaque'; });
  _defGetter(XRSession.prototype, 'interactionMode', function () { if (!this || !this._zwS) throw new TypeError('Illegal invocation'); return this._zwS.device.interactionMode || 'world-space'; });
  _defGetter(XRSession.prototype, 'domOverlayState', function () { if (!this || !this._zwS) throw new TypeError('Illegal invocation'); return this._zwS.domOverlayState || null; });
  _defGetter(XRSession.prototype, 'maxRenderLayers', function () { if (!this || !this._zwS) throw new TypeError('Illegal invocation'); return this._zwS.enabledFeatures.indexOf('layers') >= 0 ? 4 : 1; });
  _defGetter(XRSession.prototype, 'preferredReflectionFormat', function () { if (!this || !this._zwS) throw new TypeError('Illegal invocation'); return 'rgba16f'; });
  ['end', 'inputsourceschange', 'select', 'selectstart', 'selectend', 'squeeze', 'squeezestart', 'squeezeend', 'visibilitychange', 'frameratechange'].forEach(function (t) {
    _defHandler(XRSession.prototype, 'on' + t, t);
  });

  // ===== Space transform evaluation =====
  function _isViewerBasedSpace(space) {
    if (!space || !space._zwRef) return false;
    var ref = space._zwRef;
    var guard = 0;
    while (ref && ref.offset && ref.parent && guard++ < 64) ref = ref.parent._zwRef;
    return !!(ref && ref.type === 'viewer');
  }
  function _spaceLocalFrom(space, snap) {
    if (!space) return null;
    if (space._zwAnchorSpace) {
      try { return space._zwAnchorSpace.getLocalFrom(snap); } catch (_eAncSp) { return null; }
    }
    if (space._zwSpace) {
      var ins = space._zwSpace;
      if (!snap || !snap.inputMatrices) return null;
      var m = snap.inputMatrices.get(ins.input);
      if (!m) return null;
      return ins.kind === 'grip' ? m.grip : m.target;
    }
    if (space._zwRef) {
      var ref = space._zwRef;
      if (ref.offset) {
        var pm = _spaceLocalFrom(ref.parent, snap);
        if (!pm) return null;
        return _mul(pm, ref.offsetMat || _ident);
      }
      if (ref.type === 'viewer') return snap.viewerOrigin || _ident;
      if (ref.type === 'local') return _ident;
      if (ref.type === 'local-floor' || ref.type === 'bounded-floor') return snap.floorOrigin || _matCfg({ position: [0, -1.6, 0], orientation: [0, 0, 0, 1] });
      if (ref.type === 'unbounded') return _ident;
    }
    return null;
  }
  function _applyVectorFromMatrix(m, v) {
    var x = v[0], y = v[1], z = v[2];
    return [m[0] * x + m[4] * y + m[8] * z, m[1] * x + m[5] * y + m[9] * z, m[2] * x + m[6] * y + m[10] * z];
  }
  function _inputVelocityFor(space, snap, baseLocalInv) {
    if (!space || !space._zwSpace) return null;
    var ctrl = space._zwSpace.input;
    var vel = (space._zwSpace.kind === 'grip') ? ctrl.velocity : null;
    if (!vel) return null;
    var mat = baseLocalInv ? _transpose(baseLocalInv) : _ident;
    var lin = _applyVectorFromMatrix(mat, vel.linear);
    var ang = _applyVectorFromMatrix(mat, vel.angular);
    return { linear: lin, angular: ang };
  }
  XRFrame.prototype.getPose = function (space, baseSpace) {
    if (!this || !this._zwFrame) throw new TypeError('Illegal invocation');
    _requireFrameActive(this, false);
    var st = this._zwFrame, snap = st.snap;
    if (!space || !(space instanceof XRSpace) || !baseSpace || !(baseSpace instanceof XRSpace)) return null;
    if (space._zwSpace && space._zwSpace.session !== st.session) return null;
    if (baseSpace._zwSpace && baseSpace._zwSpace.session !== st.session) return null;
    if (space._zwRef && space._zwRef.session !== st.session) return null;
    if (baseSpace._zwRef && baseSpace._zwRef.session !== st.session) return null;
    var localFromSpace = _spaceLocalFrom(space, snap);
    var localFromBase = _spaceLocalFrom(baseSpace, snap);
    if (!localFromSpace || !localFromBase) return null;
    var rel = _mul(_inv(localFromBase), localFromSpace);
    var emulated = false;
    if (space._zwSpace && space._zwSpace.kind === 'grip') emulated = !!space._zwSpace.input.emulatedGrip;
    else if (space._zwSpace) emulated = !!space._zwSpace.input.emulatedPosition;
    var vel = null;
    if (space._zwSpace) {
      var ctrl = space._zwSpace.input;
      vel = (space._zwSpace.kind === 'grip') ? ctrl.velocity : (ctrl.pointerVelocity || ctrl.velocity);
    }
    if (space._zwRef && space._zwRef.type === 'viewer') vel = snap.velocity;
    var lin = null, ang = null;
    if (vel) {
      if (space === baseSpace) { lin = [0, 0, 0]; ang = [0, 0, 0]; }
      else {
        var invBaseRot = _transpose(localFromBase);
        lin = _applyVectorFromMatrix(invBaseRot, vel.linear);
        ang = _applyVectorFromMatrix(invBaseRot, vel.angular);
      }
    }
    var p = _createPose(rel, emulated, lin, ang, false);
    return p;
  };
  _setMeta(XRFrame.prototype.getPose, 'getPose', 2);
  XRFrame.prototype.getViewerPose = function (referenceSpace) {
    if (!this || !this._zwFrame) throw new TypeError('Illegal invocation');
    _requireFrameActive(this, true);
    if (!referenceSpace || !(referenceSpace instanceof XRReferenceSpace)) throw new TypeError("Failed to execute 'getViewerPose': argument is not an XRReferenceSpace.");
    var st = this._zwFrame, snap = st.snap;
    if (referenceSpace._zwRef && referenceSpace._zwRef.session !== st.session) return null;
    var _trackingLoss = snap.viewerOrigin === null;
    if (_trackingLoss && !_isViewerBasedSpace(referenceSpace)) return null;
    var localFromRef = _spaceLocalFrom(referenceSpace, snap);
    if (!localFromRef) return null;
    var rel = _trackingLoss ? localFromRef : _mul(_inv(localFromRef), snap.viewerOrigin);
    var lin = null, ang = null;
    if (snap.velocity) {
      if (referenceSpace._zwRef && !referenceSpace._zwRef.offset && referenceSpace._zwRef.type === 'viewer') {
        lin = [0, 0, 0]; ang = [0, 0, 0];
      } else {
        var invBase = _transpose(localFromRef);
        lin = _applyVectorFromMatrix(invBase, snap.velocity.linear);
        ang = _applyVectorFromMatrix(invBase, snap.velocity.angular);
      }
    }
    var pose = _createPose(rel, !!snap.viewerEmulatedPosition, lin, ang, true);
    var list = [];
    var rawViews = snap.views || [];
    if (st.session._zwS.mode === 'inline') {
      var first = rawViews[0] || { eye: 'none', projectionMatrix: _ident, viewOffset: _ident };
      var v0 = _createView({ eye: 'none', projectionMatrix: first.projectionMatrix || _ident, viewOffset: first.viewOffset || _ident, isFirstPersonObserver: false }, 0, rel, st.session);
      v0._zwView.connCount = 1; v0._zwView.ownerFrame = this;
      list.push(v0);
    } else {
      for (var i = 0; i < rawViews.length; i++) {
        var v = _createView(rawViews[i], i, rel, st.session);
        v._zwView.ownerFrame = this;
        v._zwView.connCount = rawViews.length + ((st.session._zwS.enabledFeatures.indexOf('secondary-views') >= 0 && snap.secondaryViews && snap.secondaryViews.length) ? snap.secondaryViews.length : 0);
        list.push(v);
      }
      if (st.session._zwS.enabledFeatures.indexOf('secondary-views') >= 0 && snap.secondaryViews) {
        for (var j = 0; j < snap.secondaryViews.length; j++) {
          var sv = _createView(snap.secondaryViews[j], rawViews.length + j, rel, st.session);
          sv._zwView.ownerFrame = this;
          sv._zwView.connCount = rawViews.length + snap.secondaryViews.length;
          list.push(sv);
        }
      }
    }
    Object.defineProperty(pose._zwPose, 'views', { value: Object.freeze(list), writable: false, enumerable: false, configurable: false });
    return pose;
  };
  _setMeta(XRFrame.prototype.getViewerPose, 'getViewerPose', 1);

  // ===== Fake device / session frame scheduling =====
  var _xrBrand = {};
  function _parseViewConfig(v) {
    if (!v || typeof v !== 'object') return null;
    var vf = v.fieldOfView ? {
      upDegrees: Number(v.fieldOfView.upDegrees) || 0, downDegrees: Number(v.fieldOfView.downDegrees) || 0,
      leftDegrees: Number(v.fieldOfView.leftDegrees) || 0, rightDegrees: Number(v.fieldOfView.rightDegrees) || 0
    } : null;
    var vm = v.visibilityMask ? {
      vertices: Array.prototype.slice.call(v.visibilityMask.vertices || []).map(Number),
      indices: Array.prototype.slice.call(v.visibilityMask.indices || []).map(Number)
    } : null;
    var ci = (v.cameraImageInit && typeof v.cameraImageInit === 'object') ? {
      width: Number(v.cameraImageInit.width) || 0, height: Number(v.cameraImageInit.height) || 0
    } : null;
    return {
      eye: v.eye || 'none',
      projectionMatrix: Array.isArray(v.projectionMatrix) ? v.projectionMatrix.slice() : (v.projectionMatrix && v.projectionMatrix.length ? Array.prototype.slice.call(v.projectionMatrix) : _ident.slice()),
      viewOffset: v.viewOffset ? v.viewOffset : _ident,
      resolution: v.resolution || { width: 200, height: 200 },
      isFirstPersonObserver: !!v.isFirstPersonObserver,
      fieldOfView: vf, visibilityMask: vm, cameraImageInit: ci
    };
  }
  function _createDevice(init, controller) {
    var supportedModes = Array.isArray(init.supportedModes) ? init.supportedModes.slice() : (init.supportsImmersive ? ['inline', 'immersive-vr'] : ['inline']);
    var supportedFeatures = Array.isArray(init.supportedFeatures) ? init.supportedFeatures.slice() : [];
    var views = Array.isArray(init.views) ? init.views.map(_parseViewConfig).filter(Boolean) : [];
    if (!views.length) views = [{ eye: 'none', projectionMatrix: _ident.slice(), viewOffset: _ident, resolution: { width: 200, height: 200 } }];
    var secViews = Array.isArray(init.secondaryViews) ? init.secondaryViews.map(_parseViewConfig).filter(Boolean) : [];
    var bounds = Array.isArray(init.boundsGeometry) ? init.boundsGeometry.slice() : (Array.isArray(init.boundsCoordinates) ? init.boundsCoordinates.slice() : (Array.isArray(init.bounds) ? init.bounds.slice() : null));
    var d = {
      supportsImmersive: init.supportsImmersive === undefined ? true : !!init.supportsImmersive,
      supportedModes: supportedModes,
      supportedFeatures: supportedFeatures,
      viewerOrigin: init.viewerOrigin ? _cloneMatrix(_matCfg(init.viewerOrigin)) : null,
      floorOrigin: init.floorOrigin ? _cloneMatrix(_matCfg(init.floorOrigin)) : _cloneMatrix(_matCfg({ position: [0, -1.6, 0], orientation: [0, 0, 0, 1] })),
      views: views,
      secondaryViews: secViews,
      bounds: bounds,
      connected: true,
      controller: controller,
      inputControllers: [],
      velocity: null,
      viewerEmulatedPosition: !!init.emulatedPosition,
      environmentBlendMode: init.environmentBlendMode || 'opaque',
      interactionMode: init.interactionMode || 'world-space',
      world: init.world || null,
      hitTestRegions: init.hitTestRegions || (init.world && init.world.hitTestRegions) || null,
      depthSensing: init.depthSensing || null,
      anchorCreationCallback: null,
      lightEstimate: null,
      world: init.world || null,
      planeVersion: 1, planeTimestamp: (typeof performance !== 'undefined' && performance.now) ? performance.now() : 0,
      incompletePlaneData: false,
      depthSensingData: init.depthSensingData || null,
      depthSupport: init.depthSupport || null,
      defaultFramebufferScale_: 1.0,
      domOverlay: init.domOverlay || null,
      maxLayers: Number(init.maxLayers) > 0 ? Number(init.maxLayers) : 1
    };
    return d;
  }
  function _deviceSupportsMode(device, mode) {
    return !!device && device.connected && device.supportedModes.indexOf(mode) >= 0 &&
      (mode === 'inline' || device.supportsImmersive !== false);
  }
  function _snapshotForSession(sess) {
    var st = sess._zwS, d = st.device;
    var inputMatrices = new Map();
    for (var i = 0; i < st.inputEntries.length; i++) {
      var e = st.inputEntries[i];
      inputMatrices.set(e.ctrl, {
        target: _cloneMatrix(e.ctrl.pointerOrigin), grip: e.ctrl.gripOrigin ? _cloneMatrix(e.ctrl.gripOrigin) : null
      });
    }
    return {
      viewerOrigin: d.viewerOrigin ? _cloneMatrix(d.viewerOrigin) : null,
      floorOrigin: d.floorOrigin ? _cloneMatrix(d.floorOrigin) : null,
      hitTestRegions: d.hitTestRegions || null,
      depthSensingData: d.depthSensingData || null,
      world: d.world || null, planeVersion: d.planeVersion || 1, planeTimestamp: d.planeTimestamp || 0, incompletePlaneData: !!d.incompletePlaneData,
      views: d.views.map(function (v) { return { eye: v.eye, projectionMatrix: v.projectionMatrix, viewOffset: v.viewOffset, resolution: v.resolution, isFirstPersonObserver: v.isFirstPersonObserver, fieldOfView: v.fieldOfView, visibilityMask: v.visibilityMask, cameraImageInit: v.cameraImageInit }; }),
      secondaryViews: d.secondaryViews.map(function (v) { return { eye: v.eye, projectionMatrix: v.projectionMatrix, viewOffset: v.viewOffset, resolution: v.resolution, isFirstPersonObserver: v.isFirstPersonObserver, fieldOfView: v.fieldOfView, visibilityMask: v.visibilityMask, cameraImageInit: v.cameraImageInit }; }),
      bounds: d.bounds ? d.bounds.slice() : null,
      lightEstimate: d.lightEstimate ? {
        sphericalHarmonicsCoefficients: Array.prototype.slice.call(d.lightEstimate.sphericalHarmonicsCoefficients || []),
        primaryLightDirection: d.lightEstimate.primaryLightDirection ? Object.assign({}, d.lightEstimate.primaryLightDirection) : null,
        primaryLightIntensity: d.lightEstimate.primaryLightIntensity ? Object.assign({}, d.lightEstimate.primaryLightIntensity) : null
      } : null,
      velocity: d.velocity ? { linear: d.velocity.linear.slice(), angular: d.velocity.angular.slice() } : null,
      viewerEmulatedPosition: d.viewerEmulatedPosition,
      inputMatrices: inputMatrices,
      inputControllers: d.inputControllers.slice()
    };
  }
  function _inputSignature(ctrl) {
    var gpSig = ctrl.supportedButtons ? ctrl.supportedButtons.map(function (b) { return String(b && b.buttonType || ''); }).join(',') : '';
    return [ctrl.handedness, ctrl.targetRayMode, (ctrl.profiles || []).join('\u0001'), !!ctrl.gripOrigin, gpSig].join('\u0000');
  }
  function _syncInputSources(sess, snap) {
    var st = sess._zwS;
    var device = st.device;
    var active = [];
    for (var i = 0; i < device.inputControllers.length; i++) {
      if (device.inputControllers[i].connected) active.push(device.inputControllers[i]);
    }
    var oldByCtrl = new Map();
    for (var x = 0; x < st.inputEntries.length; x++) oldByCtrl.set(st.inputEntries[x].ctrl, st.inputEntries[x]);
    var entries = [], added = [], removed = [];
    for (var a = 0; a < active.length; a++) {
      var c = active[a];
      var prev = oldByCtrl.get(c);
      var sig = _inputSignature(c);
      if (prev && prev.sig === sig) {
        prev.source._zwInput.handedness = c.handedness;
        prev.source._zwInput.targetRayMode = c.targetRayMode;
        if (prev.source._zwInput.gamepad) _applyGamepadState(prev.source._zwInput.gamepad, c);
        entries.push(prev);
        oldByCtrl.delete(c);
      } else {
        if (prev) { removed.push(prev.source); if (prev.source._zwInput.gamepad) prev.source._zwInput.gamepad.connected = false; oldByCtrl.delete(c); }
        c._zwSess = sess;
        var src = _createInputSource(c);
        var ent = { ctrl: c, source: src, sig: sig, clickedFired: !!c._clickedFired };
        c._clickedFired = ent.clickedFired;
        entries.push(ent);
        added.push(src);
      }
    }
    oldByCtrl.forEach(function (e) { removed.push(e.source); if (e.source._zwInput.gamepad) e.source._zwInput.gamepad.connected = false; });
    st.inputEntries = entries;
    _updateInputArray(st.inputSources, entries.map(function (e) { return e.source; }));
    for (var sz = 0; sz < entries.length; sz++) {
      var se = entries[sz], sc = se.ctrl;
      if (sc._zwWantGripDown && !sc._zwGripActive) {
        sc._zwWantGripDown = false; sc._zwGripActive = true;
        _dispatchInputEvent(sess, 'squeezestart', se.source, snap);
        if (sess._zwS.ended) return;
      }
      if (sc._zwWantGripUp && sc._zwGripActive) {
        sc._zwWantGripUp = false; sc._zwGripActive = false;
        if (_dispatchInputEvent(sess, 'squeeze', se.source, snap)) _dispatchInputEvent(sess, 'squeezeend', se.source, snap);
        if (sess._zwS.ended) return;
      }
    }
    if (added.length || removed.length) {
      var ev = new XRInputSourcesChangeEvent('inputsourceschange', { session: sess, added: added, removed: removed });
      _fire(sess, 'inputsourceschange', ev);
      if (st.ended) return;
      for (var k = 0; k < added.length; k++) {
        var ent2 = null;
        for (var q = 0; q < entries.length; q++) if (entries[q].source === added[k]) { ent2 = entries[q]; break; }
        if (ent2 && ent2.ctrl._selectionClicked && !ent2.clickedFired) {
          ent2.clickedFired = true; ent2.ctrl._clickedFired = true;
          _dispatchClickSequence(sess, ent2, snap);
          if (st.ended) return;
        }
      }
    }
  }
  function _syntheticFrame(sess, snap) {
    return _createFrame(sess, sess._zwS.lastFrameTime || (typeof performance !== 'undefined' ? performance.now() : 0), snap || sess._zwS.lastSnap || _snapshotForSession(sess), false);
  }
  function _dispatchInputEvent(sess, type, source, snap, allowEnded) {
    var st = sess._zwS;
    if (st.ended && !allowEnded) return false;
    var frame = _syntheticFrame(sess, snap);
    try {
      var ev = new XRInputSourceEvent(type, { frame: frame, inputSource: source });
      _fire(sess, type, ev);
      return !st.ended;
    } finally {
      frame._zwFrame.active = false;
    }
  }
  function _dispatchClickSequence(sess, ent, snap) {
    var src = ent.source;
    var st = sess._zwS;
    if (!_dispatchInputEvent(sess, 'selectstart', src, snap)) { _dispatchInputEvent(sess, 'selectend', src, snap, true); return; }
    if (!_dispatchInputEvent(sess, 'select', src, snap)) { _dispatchInputEvent(sess, 'selectend', src, snap, true); return; }
    _dispatchInputEvent(sess, 'selectend', src, snap);
  }
  function _scheduleSessionFrame(sess) {
    var st = sess._zwS;
    if (st.ended || st.visibilityState === 'hidden' || st.timer != null) return;
    st.timer = setTimeout(function () {
      st.timer = null;
      _runSessionFrame(sess);
    }, 0);
  }
  function _runSessionFrame(sess) {
    var st = sess._zwS;
    if (st.ended || st.visibilityState === 'hidden') return;
    if (!st.callbacks.length) { return; }
    _applyPendingRenderState(sess);
    var _rsNow = st.renderState._zwRS;
    if (!_rsNow.baseLayer && !(_rsNow.layers && _rsNow.layers.length)) return;
    var snap = _snapshotForSession(sess);
    st.lastSnap = snap;
    if (st.device && st.device.pendingResetPose) {
      st.device.pendingResetPose = false;
      var rspaces = st.spaces.slice();
      for (var rsi = 0; rsi < rspaces.length; rsi++) {
        _fire(rspaces[rsi], 'reset', new XRReferenceSpaceEvent('reset', { referenceSpace: rspaces[rsi], transform: null }));
      }
    }
    var _maskSig = [];
    for (var mvi = 0; mvi < (snap.views || []).length; mvi++) {
      var mv = snap.views[mvi];
      _maskSig.push(mv.visibilityMask ? (mv.visibilityMask.vertices.join(',') + ':' + mv.visibilityMask.indices.join(',')) : '');
    }
    var _newMaskSig = _maskSig.join('|');
    if (_newMaskSig && _newMaskSig !== st.lastMaskSig) {
      for (var mvi2 = 0; mvi2 < (snap.views || []).length; mvi2++) {
        var mvv = snap.views[mvi2];
        if (!mvv.visibilityMask) continue;
        var mev = new XRVisibilityMaskChangeEvent('visibilitymaskchange', { session: sess, eye: mvv.eye, index: mvi2, vertices: mvv.visibilityMask.vertices, indices: mvv.visibilityMask.indices });
        _fire(sess, 'visibilitymaskchange', mev);
      }
    }
    st.lastMaskSig = _newMaskSig;
    _syncInputSources(sess, snap);
    if (st.ended) return;
    var now = (typeof performance !== 'undefined' && performance.now) ? performance.now() : Date.now();
    if (!(now > st.lastTimestamp)) now = st.lastTimestamp + 0.001;
    st.lastTimestamp = now;
    st.lastFrameTime = now;
    var batch = st.callbacks.slice();
    st.callbacks = [];
    st.currentBatch = batch;
    var frame = _createFrame(sess, now, snap, true);
    st.activeFrame = frame;
    setTimeout(function () { frame._zwFrame.active = false; }, 0);
    try {
      for (var i = 0; i < batch.length; i++) {
        if (st.ended) break;
        if (batch[i].cancelled) continue;
        try { batch[i].cb.call(globalThis, now, frame); } catch (e) { setTimeout(function () { throw e; }, 0); }
      }
    } finally {
      st.currentBatch = null;
      st.activeFrame = null;
    }
    if (!st.ended) {
      _applyPendingRenderState(sess);
      if (typeof globalThis.__zwWebXrPruneLayers === 'function') { try { globalThis.__zwWebXrPruneLayers(sess); } catch (_ePr) {} }
      if (st.callbacks.length) _scheduleSessionFrame(sess);
    }
  }

  function _createInputController(session, device, init) {
    if (!init || typeof init !== 'object') throw new TypeError('Invalid input source init');
    var c = {
      _zwSess: session, _device: device, connected: true,
      handedness: _enumValue(init.handedness === undefined ? 'none' : init.handedness, { none: 1, left: 1, right: 1 }, 'XRInputSource'),
      targetRayMode: _enumValue(init.targetRayMode === undefined ? 'gaze' : init.targetRayMode, { gaze: 1, 'tracked-pointer': 1, screen: 1, 'transient-pointer': 1 }, 'XRInputSource'),
      pointerOrigin: _cloneMatrix(_matCfg(init.pointerOrigin || { position: [0, 0, 0], orientation: [0, 0, 0, 1] })),
      gripOrigin: init.gripOrigin ? _cloneMatrix(_matCfg(init.gripOrigin)) : null,
      profiles: Array.isArray(init.profiles) ? init.profiles.map(String) : [],
      skipRendering: !!init.skipRendering,
      emulatedPosition: !!init.emulatedPosition,
      emulatedGrip: !!init.emulatedGrip,
      _selectionClicked: !!init.selectionClicked,
      _clickedFired: false,
      velocity: null, pointerVelocity: null,
      supportedButtons: Array.isArray(init.supportedButtons) ? init.supportedButtons.map(function (b) { return Object.assign({}, b); }) : null,
      buttonState: {}, axisState: null,
      _zwGripActive: false, _zwWantGripDown: false, _zwWantGripUp: false
    };
    if (c.supportedButtons) {
      for (var bsi = 0; bsi < c.supportedButtons.length; bsi++) {
        var sb = c.supportedButtons[bsi];
        if (sb && sb.buttonType) c.buttonState[String(sb.buttonType)] = Object.assign({}, sb);
      }
    }
    c.disconnect = function () {
      if (!c.connected) return;
      c.connected = false;
    };
    c.reconnect = function () { c.connected = true; };
    c.setSupportedButtons = function (arr) {
      if (!Array.isArray(arr)) throw new TypeError('supportedButtons must be a sequence');
      c.supportedButtons = arr.map(function (b) { return Object.assign({}, b); });
    };
    c.updateButtonState = function (dict) {
      if (!dict || typeof dict !== 'object') throw new TypeError('Invalid button state');
      var t = String(dict.buttonType);
      var st = c.buttonState[t] || { buttonType: t };
      if (dict.pressed !== undefined) st.pressed = !!dict.pressed;
      if (dict.touched !== undefined) st.touched = !!dict.touched;
      if (dict.value !== undefined) st.value = Number(dict.value);
      else if (dict.pressedValue !== undefined) st.value = Number(dict.pressedValue);
      if (dict.xValue !== undefined) { st.xValue = Number(dict.xValue); }
      if (dict.yValue !== undefined) { st.yValue = Number(dict.yValue); }
      c.buttonState[t] = st;
      if (t === 'grip') {
        if (st.pressed && !c._zwGripActive) c._zwWantGripDown = true;
        else if (!st.pressed && c._zwGripActive) c._zwWantGripUp = true;
      }
    };
    c.setOverlayPointerPosition = function (x, y) {
      var nx = Number(x), ny = Number(y);
      if (!isFinite(nx) || !isFinite(ny)) throw new TypeError('Invalid overlay pointer position.');
      c.overlayPoint = { x: nx, y: ny };
      c._overlaySuppressed = false;
    };
    function _overlayHitTarget(root, x, y) {
      if (!root) return null;
      var all = [];
      try { all = Array.prototype.slice.call(root.querySelectorAll ? root.querySelectorAll('*') : []); } catch (_eAll) { all = []; }
      all.unshift(root);
      var best = null, bestDepth = -1;
      for (var i = 0; i < all.length; i++) {
        var el = all[i];
        if (!el || typeof el.getBoundingClientRect !== 'function') continue;
        var r;
        try { r = el.getBoundingClientRect(); } catch (_eR) { continue; }
        if (!r || !(r.width > 0) || !(r.height > 0)) continue;
        if (x < r.left || x >= r.right || y < r.top || y >= r.bottom) continue;
        var d = 0, p = el;
        while (p && p.parentNode) { d++; p = p.parentNode; }
        if (d > bestDepth) { bestDepth = d; best = el; }
      }
      return best;
    }
    function _isCrossOriginEmbed(el, root) {
      var p = el;
      while (p && p !== root) {
        var tag = String(p.tagName || p.nodeName || '').toUpperCase();
        if (tag === 'IFRAME' || tag === 'OBJECT') return true;
        p = p.parentNode;
      }
      return false;
    }
    c.startSelection = function () {
      var st = session._zwS;
      if (st.ended) return;
      var src = null;
      for (var i = 0; i < st.inputEntries.length; i++) if (st.inputEntries[i].ctrl === c) { src = st.inputEntries[i].source; break; }
      if (!src) return;
      c._overlaySuppressed = false;
      if (st.domOverlayRoot && c.overlayPoint) {
        var target = _overlayHitTarget(st.domOverlayRoot, c.overlayPoint.x, c.overlayPoint.y);
        if (target) {
          if (_isCrossOriginEmbed(target, st.domOverlayRoot)) { c._overlaySuppressed = true; return; }
          var canceled = false;
          try {
            var bev = new Event('beforexrselect', { bubbles: true, cancelable: true });
            target.dispatchEvent(bev);
            canceled = !!bev.defaultPrevented;
          } catch (_eBev) {}
          if (canceled) { c._overlaySuppressed = true; return; }
        }
      }
      st._activeSelect = { ctrl: c, source: src };
      _dispatchInputEvent(session, 'selectstart', src, st.lastSnap);
    };
    c.endSelection = function () {
      var st = session._zwS;
      if (st.ended) return;
      var src = null;
      for (var i = 0; i < st.inputEntries.length; i++) if (st.inputEntries[i].ctrl === c) { src = st.inputEntries[i].source; break; }
      if (!src) return;
      if (c._overlaySuppressed) return;
      if (_dispatchInputEvent(session, 'select', src, st.lastSnap)) _dispatchInputEvent(session, 'selectend', src, st.lastSnap);
    };
    c.startSqueeze = function () {
      var st = session._zwS; if (st.ended) return;
      var src = null; for (var i = 0; i < st.inputEntries.length; i++) if (st.inputEntries[i].ctrl === c) { src = st.inputEntries[i].source; break; }
      if (src) _dispatchInputEvent(session, 'squeezestart', src, st.lastSnap);
    };
    c.endSqueeze = function () {
      var st = session._zwS; if (st.ended) return;
      var src = null; for (var i = 0; i < st.inputEntries.length; i++) if (st.inputEntries[i].ctrl === c) { src = st.inputEntries[i].source; break; }
      if (src && _dispatchInputEvent(session, 'squeeze', src, st.lastSnap)) _dispatchInputEvent(session, 'squeezeend', src, st.lastSnap);
    };
    c.setHandedness = function (v) { c.handedness = _enumValue(v, { none: 1, left: 1, right: 1 }, 'setHandedness'); };
    c.setTargetRayMode = function (v) { c.targetRayMode = _enumValue(v, { gaze: 1, 'tracked-pointer': 1, screen: 1, 'transient-pointer': 1 }, 'setTargetRayMode'); };
    c.setProfiles = function (v) { if (!Array.isArray(v)) throw new TypeError('profiles must be sequence'); c.profiles = v.map(String); };
    c.setPointerOrigin = function (t) { if (t === null || t === undefined) throw new TypeError('Invalid pointer origin'); c.pointerOrigin = _cloneMatrix(_matCfg(t)); };
    c.setGripOrigin = function (t, emulated) { if (t === null || t === undefined) throw new TypeError('Invalid grip origin'); c.gripOrigin = _cloneMatrix(_matCfg(t)); if (emulated !== undefined) c.emulatedGrip = !!emulated; };
    c.setGripVelocity = function (vel) { c.velocity = _validateVelocity(vel); };
    c.clearGripVelocity = function () { c.velocity = null; c.pointerVelocity = null; };
    c.setPointerVelocity = function (vel) { c.pointerVelocity = _validateVelocity(vel); };
    c.clearPointerVelocity = function () { c.pointerVelocity = null; };
    return c;
  }
  function _validateVelocity(vel) {
    if (!vel || typeof vel !== 'object' || !Array.isArray(vel.linear) || !Array.isArray(vel.angular) || vel.linear.length !== 3 || vel.angular.length !== 3) throw new TypeError('Velocity must contain 3-element linear and angular arrays.');
    var out = { linear: [], angular: [] };
    for (var i = 0; i < 3; i++) {
      var a = Number(vel.linear[i]), b = Number(vel.angular[i]);
      if (!isFinite(a) || !isFinite(b)) throw new TypeError('Velocity values must be finite.');
      out.linear.push(a); out.angular.push(b);
    }
    return out;
  }
  function _createController(session, device) {
    var c = {
      device: device, defaultFramebufferScale_: 1.0
    };
    c.simulateInputSourceConnection = function (init) {
      var i = _createInputController(session, device, init);
      device.inputControllers.push(i);
      return i;
    };
    c.simulateUserActivation = function (fn) {
      var prev = session._zwS.window._zwUserActivation;
      try { session._zwS.window._zwUserActivation = true; if (typeof fn === 'function') fn(); return undefined; }
      finally { setTimeout(function () { session._zwS.window._zwUserActivation = prev; }, 0); }
    };
    c.setViewerOrigin = function (transform, emulatedPosition) {
      if (transform === null || transform === undefined) throw new TypeError('setViewerOrigin requires a transform.');
      device.viewerOrigin = _cloneMatrix(_matCfg(transform));
      if (emulatedPosition !== undefined) device.viewerEmulatedPosition = !!emulatedPosition;
    };
    c.setViews = function (views) {
      if (!Array.isArray(views)) throw new TypeError('setViews requires an array.');
      device.views = views.map(_parseViewConfig).filter(Boolean);
      if (!device.views.length) throw new TypeError('setViews requires at least one view.');
    };
    c.setFloorOrigin = function (transform) {
      if (transform === null || transform === undefined) throw new TypeError('setFloorOrigin requires a transform.');
      device.floorOrigin = _cloneMatrix(_matCfg(transform));
    };
    c.setBoundsGeometry = function (bounds) {
      if (!Array.isArray(bounds)) throw new TypeError('setBoundsGeometry requires an array.');
      device.bounds = bounds.map(function (b) { return { x: Number(b.x), z: Number(b.z) }; });
    };
    c.simulateResetPose = function () {
      var spaces = session._zwS.spaces.slice();
      for (var i = 0; i < spaces.length; i++) {
        _fire(spaces[i], 'reset', new XRReferenceSpaceEvent('reset', { referenceSpace: spaces[i], transform: null }));
      }
    };
    c.simulateVisibilityChange = function (state) {
      _enumValue(state, { visible: 1, 'visible-blurred': 1, hidden: 1 }, 'simulateVisibilityChange');
      _sessionSetVisibility(session, state);
    };
    c.setViewerVelocity = function (vel) { device.velocity = _validateVelocity(vel); };
    c.clearViewerVelocity = function () { device.velocity = null; };
    c.setAnchorCreationCallback = function (cb) { device.anchorCreationCallback = cb; };
    c.disconnect = function () {
      if (!device.connected) return;
      device.connected = false;
      for (var i = 0; i < session._zwS.system._zwSessions.length; i++) {
        var s = session._zwS.system._zwSessions[i];
        if (s._zwS.device === device) _endSession(s);
      }
      if (globalThis.__zwXrSpatialTrackingDisabled !== true) _fire(session._zwS.system, 'devicechange', new Event('devicechange'));
    };
    return c;
  }

  // ===== XRSystem =====
  function XRSystem() { throw _illegal(); }
  _setMeta(XRSystem, 'XRSystem', 0);
  _seal(XRSystem, 'XRSystem', EventTargetProto, EventTargetCtor);
  function _createSystem() {
    var sys = Object.create(XRSystem.prototype);
    _initET(sys);
    var st = { devices: [], controllers: [], _zwSessions: [], _zwExclusive: null, _zwUserActivation: false };
    Object.defineProperty(sys, '_zwSystem', { value: st, writable: false, enumerable: false, configurable: false });
    Object.defineProperty(sys, '_zwBrandOk', { value: true, writable: true, enumerable: false, configurable: true });
    var test = {};
    var _activeTest = true;
    test.Debug = function () {};
    test.simulateUserActivation = function (fn) {
      if (typeof fn !== 'function') return undefined;
      st._zwUserActivation = true;
      try { return fn(); } finally {
        setTimeout(function () { st._zwUserActivation = false; }, 1000);
      }
    };
    test.disconnectAllDevices = function () {
      for (var i = 0; i < st.controllers.length; i++) {
        try { st.controllers[i].disconnect(); } catch (_e) {}
      }
      return Promise.resolve();
    };
    test.simulateDeviceConnection = function (init) {
      if (!init || typeof init !== 'object') return Promise.reject(new TypeError('Invalid fake device init'));
      var controller = null;
      var device = _createDevice(init, null);
      // Create a controller bound to a temporary session-window object; methods resolve active session dynamically.
      var holder = { _zwS: { window: st, device: device, system: sys, ended: false, inputEntries: [] } };
      // Controller needs session only for input source controllers on sessions; bind lazily per session below.
      var ctrl = _makeDeviceController(device, sys);
      device.controller = ctrl;
      st.devices.push(device);
      st.controllers.push(ctrl);
      if (globalThis.__zwXrSpatialTrackingDisabled !== true) _fire(sys, 'devicechange', new Event('devicechange'));
      return Promise.resolve(ctrl);
    };
    Object.defineProperty(sys, 'test', { value: test, writable: false, enumerable: true, configurable: true });
    return sys;
  }
  function _makeDeviceController(device, system) {
    var sys = system._zwSystem;
    var c = { device: device, defaultFramebufferScale_: 1.0 };
    function sessionsForDevice() {
      var list = [];
      for (var i = 0; i < sys._zwSessions.length; i++) if (sys._zwSessions[i]._zwS.device === device) list.push(sys._zwSessions[i]);
      return list;
    }
    c.simulateInputSourceConnection = function (init) {
      if (!init || typeof init !== 'object') throw new TypeError('Invalid input source init');
      var sessions = sessionsForDevice();
      var sess = sessions.length ? sessions[0] : { _zwS: { ended: false, inputEntries: [], lastSnap: null } };
      var i = _createInputController(sess, device, init);
      device.inputControllers.push(i);
      if (sessions.length) {
        for (var s = 0; s < sessions.length; s++) {
          // rebind ctrl's session reference to each active session on reconciliation
        }
      }
      return i;
    };
    c.simulateUserActivation = function (fn) {
      if (typeof fn !== 'function') return undefined;
      sys._zwUserActivation = true;
      try { return fn(); } finally { setTimeout(function () { sys._zwUserActivation = false; }, 1000); }
    };
    c.disconnect = function () {
      if (!device.connected) return;
      device.connected = false;
      var sessions = sessionsForDevice();
      for (var i = 0; i < sessions.length; i++) _endSession(sessions[i]);
      if (globalThis.__zwXrSpatialTrackingDisabled !== true) _fire(system, 'devicechange', new Event('devicechange'));
    };
    c.setViewerOrigin = function (transform, emulatedPosition) {
      if (transform === null || transform === undefined) throw new TypeError('setViewerOrigin requires a transform.');
      device.viewerOrigin = _cloneMatrix(_matCfg(transform));
      if (emulatedPosition !== undefined) device.viewerEmulatedPosition = !!emulatedPosition;
    };
    c.setViews = function (views) {
      if (!Array.isArray(views)) throw new TypeError('setViews requires an array.');
      device.views = views.map(_parseViewConfig).filter(Boolean);
      if (!device.views.length) throw new TypeError('setViews requires at least one view.');
    };
    c.setFloorOrigin = function (transform) {
      if (transform === null || transform === undefined) throw new TypeError('setFloorOrigin requires a transform.');
      device.floorOrigin = _cloneMatrix(_matCfg(transform));
    };
    c.setBoundsGeometry = function (bounds) {
      if (!Array.isArray(bounds)) throw new TypeError('setBoundsGeometry requires an array.');
      device.bounds = bounds.map(function (b) { return { x: Number(b.x), z: Number(b.z) }; });
    };
    c.simulateResetPose = function () { device.pendingResetPose = true; };
    c.simulateVisibilityChange = function (state) {
      _enumValue(state, { visible: 1, 'visible-blurred': 1, hidden: 1 }, 'simulateVisibilityChange');
      var sessions = sessionsForDevice();
      for (var i = 0; i < sessions.length; i++) _sessionSetVisibility(sessions[i], state);
    };
    c.setViewerVelocity = function (vel) { device.velocity = _validateVelocity(vel); };
    c.clearViewerVelocity = function () { device.velocity = null; };
    c.setAnchorCreationCallback = function (cb) { device.anchorCreationCallback = cb; };
    c.setDepthSensingData = function (data) {
      if (data === null || typeof data !== 'object') throw new TypeError('Invalid depth sensing data.');
      device.depthSensingData = data;
    };
    c.clearDepthSensingData = function () { device.depthSensingData = null; };
    c.setWorld = function (world) {
      device.world = (world && typeof world === 'object') ? world : null;
      device.hitTestRegions = device.world && device.world.hitTestRegions ? device.world.hitTestRegions : null;
      device.incompletePlaneData = false;
      device.planeVersion = (device.planeVersion || 0) + 1;
      var nowp = (typeof performance !== 'undefined' && performance.now) ? performance.now() : Date.now();
      device.planeTimestamp = Math.max(nowp, (device.planeTimestamp || 0) + 0.001);
    };
    c.clearWorld = function () {
      device.world = null; device.hitTestRegions = null; device.incompletePlaneData = false;
      device.planeVersion = (device.planeVersion || 0) + 1;
      var nowp2 = (typeof performance !== 'undefined' && performance.now) ? performance.now() : Date.now();
      device.planeTimestamp = Math.max(nowp2, (device.planeTimestamp || 0) + 0.001);
    };
    c.simulateIncompletePlaneDetectionData = function () { device.incompletePlaneData = true; };
    c.setLightEstimate = function (init) {
      if (init === null || typeof init !== 'object') { device.lightEstimate = null; return; }
      var sh = init.sphericalHarmonicsCoefficients ? Array.prototype.slice.call(init.sphericalHarmonicsCoefficients).map(Number) : [];
      var pd = init.primaryLightDirection ? _clonePointInit(init.primaryLightDirection) : { x: 0, y: 1, z: 0, w: 0 };
      var pi = init.primaryLightIntensity ? _clonePointInit(init.primaryLightIntensity) : { x: 0, y: 0, z: 0, w: 1 };
      device.lightEstimate = { sphericalHarmonicsCoefficients: sh, primaryLightDirection: pd, primaryLightIntensity: pi };
    };
    return c;
  }
  function _clonePointInit(v) {
    if (Array.isArray(v)) return { x: Number(v[0]) || 0, y: Number(v[1]) || 0, z: Number(v[2]) || 0, w: Number(v[3]) || 0 };
    return { x: Number(v.x) || 0, y: Number(v.y) || 0, z: Number(v.z) || 0, w: v.w === undefined ? 0 : Number(v.w) || 0 };
  }
  // Define event handler properly after prototype exists.
  _defHandler(XRSystem.prototype, 'ondevicechange', 'devicechange');
  XRSystem.prototype.isSessionSupported = function (mode) {
    if (!this || !this._zwSystem) return Promise.reject(new TypeError('Illegal invocation'));
    var m = String(mode);
    if (['inline', 'immersive-vr', 'immersive-ar'].indexOf(m) < 0) {
      throw new TypeError("Failed to execute 'isSessionSupported': The provided value '" + m + "' is not a valid XRSessionMode.");
    }
    if (m === 'inline') return Promise.resolve(true);
    if (globalThis.__zwXrSpatialTrackingDisabled === true) return Promise.reject(_domErr('xr-spatial-tracking permissions policy is required.', 'SecurityError'));
    var anyDev = false, ok = false;
    for (var i = 0; i < this._zwSystem.devices.length; i++) {
      if (this._zwSystem.devices[i].connected) anyDev = true;
      if (_deviceSupportsMode(this._zwSystem.devices[i], m)) { ok = true; break; }
    }
    if (!anyDev) return Promise.reject(_domErr('xr-spatial-tracking permissions policy is required.', 'SecurityError'));
    return Promise.resolve(ok);
  };
  _setMeta(XRSystem.prototype.isSessionSupported, 'isSessionSupported', 1);
  XRSystem.prototype.requestSession = function (mode, options) {
    if (!this || !this._zwSystem) return Promise.reject(new TypeError('Illegal invocation'));
    if (arguments.length < 1) throw new TypeError("Failed to execute 'requestSession' on 'XRSystem': 1 argument required, but only 0 present.");
    var m = String(mode);
    if (['inline', 'immersive-vr', 'immersive-ar'].indexOf(m) < 0) throw new TypeError("Failed to execute 'requestSession': The provided value '" + m + "' is not a valid XRSessionMode.");
    var st = this._zwSystem;
    var opts = (options && typeof options === 'object') ? options : {};
    if (m !== 'inline' && !st._zwUserActivation) {
      return Promise.reject(_domErr('Immersive sessions require a user gesture.', 'SecurityError'));
    }
    if (m !== 'inline' && st._zwExclusive) return Promise.reject(_domErr('An exclusive session is already active.', 'InvalidStateError'));
    var chosen = null;
    for (var i = 0; i < st.devices.length; i++) {
      if (_deviceSupportsMode(st.devices[i], m)) { chosen = st.devices[i]; break; }
    }
    if (!chosen && m === 'inline') {
      chosen = _createDevice({
        supportsImmersive: false, supportedModes: ['inline'], supportedFeatures: ['viewer'],
        views: [{ eye: 'none', projectionMatrix: _ident.slice(), viewOffset: _ident.slice(), resolution: { width: 200, height: 200 } }],
        viewerOrigin: { position: [0, 0, 0], orientation: [0, 0, 0, 1] }
      }, null);
      chosen.ephemeral = true;
    }
    if (!chosen) return Promise.reject(_domErr('No device supports session mode ' + m + '.', 'NotSupportedError'));
    var defaults = { inline: ['viewer'], 'immersive-vr': ['viewer', 'local'], 'immersive-ar': ['viewer', 'local'] }[m] || ['viewer'];
    var req = opts.requiredFeatures === undefined ? [] : opts.requiredFeatures;
    var opt = opts.optionalFeatures === undefined ? [] : opts.optionalFeatures;
    if (!Array.isArray(req) && typeof req === 'object' && typeof req.length === 'number') req = Array.prototype.slice.call(req);
    if (!Array.isArray(req)) req = [req];
    if (!Array.isArray(opt) && typeof opt === 'object' && typeof opt.length === 'number') opt = Array.prototype.slice.call(opt);
    if (!Array.isArray(opt)) opt = [opt];
    if (globalThis.__zwXrSpatialTrackingDisabled === true && m !== 'inline') {
      return Promise.reject(_domErr('xr-spatial-tracking permissions policy is required.', 'NotSupportedError'));
    }
    var supported = chosen.supportedFeatures || [];
    var reqStr = [], optStr = [];
    for (var r = 0; r < req.length; r++) {
      var rs = String(req[r]);
      if (supported.indexOf(rs) < 0) return Promise.reject(_domErr("Required feature '" + rs + "' is not supported.", 'NotSupportedError'));
      reqStr.push(rs);
    }
    if (globalThis.__zwXrSpatialTrackingDisabled === true) {
      for (var rp = 0; rp < reqStr.length; rp++) {
        if (reqStr[rp] !== 'viewer') return Promise.reject(_domErr('xr-spatial-tracking permissions policy is required.', 'NotSupportedError'));
      }
    }
    for (var o = 0; o < opt.length; o++) {
      var os = String(opt[o]);
      if (globalThis.__zwXrSpatialTrackingDisabled === true && os !== 'viewer') continue;
      optStr.push(os);
    }
    var domRoot = opts.domOverlay && opts.domOverlay.root;
    var domRootValid = !!(domRoot && typeof domRoot === 'object' && domRoot.nodeType === 1);
    if (reqStr.indexOf('dom-overlay') >= 0 && !domRootValid) {
      return Promise.reject(_domErr('DOM Overlay requires a root element.', 'NotSupportedError'));
    }
    if (chosen.ephemeral && !st._zwUserActivation) {
      var _nonViewerReq = false;
      for (var _ri = 0; _ri < reqStr.length; _ri++) if (reqStr[_ri] !== 'viewer') _nonViewerReq = true;
      for (var _oi = 0; _oi < optStr.length; _oi++) if (optStr[_oi] !== 'viewer') _nonViewerReq = true;
      if (_nonViewerReq) return Promise.reject(_domErr('Requesting features without user activation is not allowed.', 'SecurityError'));
    }
    var enabled = [];
    function addF(n) { if (enabled.indexOf(n) < 0) enabled.push(n); }
    defaults.forEach(addF);
    reqStr.forEach(addF);
    for (var oi = 0; oi < optStr.length; oi++) if (supported.indexOf(optStr[oi]) >= 0) addF(optStr[oi]);
    var depthReq = reqStr.indexOf('depth-sensing') >= 0;
    var depthOpt = optStr.indexOf('depth-sensing') >= 0;
    var depthCfg = opts.depthSensing;
    var depthCfgPresent = opts.depthSensing !== undefined && opts.depthSensing !== null;
    var depthCfgValid = !!(depthCfg && typeof depthCfg === 'object' && Array.isArray(depthCfg.usagePreference) && Array.isArray(depthCfg.dataFormatPreference));
    if ((depthReq || (depthOpt && depthCfgPresent)) && !depthCfgValid && supported.indexOf('depth-sensing') >= 0) {
      return Promise.reject(_domErr('depth-sensing requires depthSensing configuration with usagePreference and dataFormatPreference.', 'NotSupportedError'));
    }
    if (depthOpt && !depthCfgPresent) {
      var dIdx = enabled.indexOf('depth-sensing');
      if (dIdx >= 0) enabled.splice(dIdx, 1);
    }
    var depthUsage = null, depthFormat = null, depthType = null, depthActive = false, matchDepthView = true;
    if (enabled.indexOf('depth-sensing') >= 0 && depthCfgValid) {
      var up = depthCfg.usagePreference;
      depthUsage = 'gpu-optimized';
      for (var ui = 0; ui < up.length; ui++) { var uv = String(up[ui]); if (uv === 'cpu-optimized' || uv === 'gpu-optimized') { depthUsage = uv; break; } }
      var fp = depthCfg.dataFormatPreference;
      depthFormat = 'luminance-alpha';
      for (var fi = 0; fi < fp.length; fi++) { var fv = String(fp[fi]); if (fv === 'luminance-alpha' || fv === 'unsigned-short' || fv === 'float32') { depthFormat = fv; break; } }
      var dtr = Array.isArray(depthCfg.depthTypeRequest) ? depthCfg.depthTypeRequest : [];
      var dtSup = (chosen.depthSupport && Array.isArray(chosen.depthSupport.depthTypes)) ? chosen.depthSupport.depthTypes : ['raw', 'smooth'];
      depthType = null;
      for (var di = 0; di < dtr.length; di++) { var dv = String(dtr[di]); if (dtSup.indexOf(dv) >= 0) { depthType = dv; break; } }
      depthActive = true;
      matchDepthView = depthCfg.matchDepthView === undefined ? true : !!depthCfg.matchDepthView;
    }
    var sess = Object.create(XRSession.prototype);
    _initET(sess);
    var ss = {
      mode: m, device: chosen, system: this, window: this,
      viewerOrigin: null, ended: false, endScheduled: false, endFired: false,
      visibilityState: 'visible', nextFrameId: 0, callbacks: [], timer: null,
      lastTimestamp: 0, lastFrameTime: 0, lastSnap: null,
      enabledFeatures: Object.freeze(enabled.slice()),
      sessionInit: opts,
      inputSources: _createInputSourceArray(), inputEntries: [],
      renderState: _createRenderState(m), pendingRenderState: null,
      spaces: [], exclusive: m !== 'inline', viewScale: 1.0, activeFrame: null,
      depthUsage: depthUsage, depthDataFormat: depthFormat, depthType: depthType, depthActive: depthActive, matchDepthView: matchDepthView,
      lastMaskSig: '',
      domOverlayState: (enabled.indexOf('dom-overlay') >= 0 && domRootValid) ? { type: 'screen' } : null,
      domOverlayRoot: (enabled.indexOf('dom-overlay') >= 0 && domRootValid) ? domRoot : null
    };
    if (ss.domOverlayRoot) {
      try { globalThis.__zwXrOverlay = { session: sess, root: ss.domOverlayRoot }; } catch (_eXrOv) {}
    }
    Object.defineProperty(sess, '_zwS', { value: ss, writable: false, enumerable: false, configurable: false });
    Object.defineProperty(sess, '_zwBrandOk', { value: true, writable: true, enumerable: false, configurable: true });
    ss.window = st;
    st._zwSessions.push(sess);
    if (ss.exclusive) st._zwExclusive = sess;
    // Keep controller's default scale synced.
    if (chosen.controller) chosen.controller.defaultFramebufferScale_ = 1.0;
    return Promise.resolve(sess);
  };
  _setMeta(XRSystem.prototype.requestSession, 'requestSession', 1);

  // Sync all sessions with the document's visibility state (Window minimize/restore).
  globalThis.__zwXrDocumentVisibility = function (hidden) {
    try {
      var sys = _windowSystem && _windowSystem._zwSystem;
      if (!sys || !sys._zwSessions) return;
      var sessions = sys._zwSessions.slice();
      var target = hidden ? 'hidden' : 'visible';
      for (var i = 0; i < sessions.length; i++) {
        var sess = sessions[i];
        if (!sess || !sess._zwS || sess._zwS.ended) continue;
        if (sess._zwS.visibilityState !== target) _sessionSetVisibility(sess, target);
      }
    } catch (_eVisSync) {}
  };

  // ===== expose window globals =====
  try { Object.defineProperty(XRWebGLLayerCtor.prototype, 'constructor', { value: XRWebGLLayerCtor, writable: true, enumerable: false, configurable: true }); } catch (_eCtorLayer) {}
  _expose('XRSystem', XRSystem);
  _expose('XRSession', XRSession);
  _expose('XRFrame', XRFrame);
  _expose('XRSpace', XRSpace);
  _expose('XRReferenceSpace', XRReferenceSpace);
  _expose('XRBoundedReferenceSpace', XRBoundedReferenceSpace);
  _expose('XRView', XRView);
  _expose('XRViewport', XRViewport);
  _expose('XRPose', XRPose);
  _expose('XRViewerPose', XRViewerPose);
  _expose('XRInputSource', XRInputSource);
  _expose('XRInputSourceArray', XRInputSourceArray);
  _expose('XRLayer', XRLayer);
  _expose('XRWebGLLayer', XRWebGLLayerCtor);
  _expose('XRRenderState', XRRenderState);
  _expose('XRSessionEvent', XRSessionEvent);
  _expose('XRInputSourceEvent', XRInputSourceEvent);
  _expose('XRInputSourcesChangeEvent', XRInputSourcesChangeEvent);
  _expose('XRReferenceSpaceEvent', XRReferenceSpaceEvent);
  _expose('XRVisibilityMaskChangeEvent', XRVisibilityMaskChangeEvent);

  // Navigator.prototype.xr ([SameObject]).
  var _windowSystem = _createSystem();
  if (typeof globalThis.Navigator === 'function' && globalThis.Navigator.prototype) {
    _defGetter(globalThis.Navigator.prototype, 'xr', function () {
      if (!(this instanceof globalThis.Navigator)) throw new TypeError('Illegal invocation');
      return _windowSystem;
    });
    if (globalThis.navigator && Object.prototype.hasOwnProperty.call(globalThis.navigator, 'xr')) {
      try { delete globalThis.navigator.xr; } catch (_eNav) {}
    }
  }

  // Minimal XRPermissionStatus interface for idlharness.
  function XRPermissionStatus() { throw _illegal(); }
  _setMeta(XRPermissionStatus, 'XRPermissionStatus', 0);
  var _permProto = (globalThis.PermissionStatus && globalThis.PermissionStatus.prototype) || Object.prototype;
  _seal(XRPermissionStatus, 'XRPermissionStatus', _permProto, globalThis.PermissionStatus || Function.prototype);
  Object.defineProperty(XRPermissionStatus.prototype, 'granted', {
    get: _setMeta(function () { if (!this || !this._zwGranted) throw new TypeError('Illegal invocation'); return this._zwGranted; }, 'get granted', 0),
    set: _setMeta(function (v) { if (!this || !this._zwGranted) throw new TypeError('Illegal invocation'); this._zwGranted = v; }, 'set granted', 1),
    enumerable: true, configurable: true
  });
  _expose('XRPermissionStatus', XRPermissionStatus);

  globalThis.__zwWebXrInternal = {
    system: _windowSystem,
    spaceLocalFrom: _spaceLocalFrom,
    createPose: _createPose,
    snapshotForSession: _snapshotForSession,
    getState: function (sess) { return sess && sess._zwS ? sess._zwS : null; },
    dispatchEvent: _fire,
    domErr: _domErr,
    hasDevice: function () {
      var sys = _windowSystem && _windowSystem._zwSystem;
      if (!sys) return false;
      for (var i = 0; i < sys.devices.length; i++) if (sys.devices[i].connected) return true;
      return false;
    },
    createSession: function () { return null; }
  };

  if (typeof queueMicrotask === 'function') {
    queueMicrotask(function () {
      var et = globalThis.EventTarget, ev = globalThis.Event;
      if (typeof et === 'function') {
        ['XRSystem', 'XRSession', 'XRSpace', 'XRReferenceSpace', 'XRBoundedReferenceSpace', 'XRLayer', 'XRWebGLLayer'].forEach(function (n) {
          var c = globalThis[n];
          if (typeof c === 'function' && Object.getPrototypeOf(c) !== et) { try { Object.setPrototypeOf(c, et); } catch (_e) {} }
        });
      }
      if (typeof ev === 'function') {
        ['XRSessionEvent', 'XRInputSourceEvent', 'XRInputSourcesChangeEvent', 'XRReferenceSpaceEvent', 'XRVisibilityMaskChangeEvent'].forEach(function (n) {
          var c = globalThis[n];
          if (typeof c === 'function' && Object.getPrototypeOf(c) !== ev) { try { Object.setPrototypeOf(c, ev); } catch (_e2) {} }
        });
      }
    });
  }
})();
