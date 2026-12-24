// part57-webxr-plane.js — WebXR Plane Detection Module.
(function () {
  'use strict';
  if (globalThis.isSecureContext !== true) return;
  if (globalThis.__zwWebXrPlane) return;
  var X = globalThis.__zwWebXrInternal;
  var M = globalThis.__zwWebXrMath;
  if (!X || !M) return;
  var _domErr = X.domErr, _setMeta = M.setMeta, _defGetter = M.defGetter, _seal = M.seal, _expose = M.expose, _point = M.point;
  function XRPlane() { throw new TypeError('Illegal constructor'); }
  _setMeta(XRPlane, 'XRPlane', 0);
  _seal(XRPlane, 'XRPlane', Object.prototype, Function.prototype);
  _expose('XRPlane', XRPlane);
  function XRPlaneSet() { throw new TypeError('Illegal constructor'); }
  _setMeta(XRPlaneSet, 'XRPlaneSet', 0);
  _seal(XRPlaneSet, 'XRPlaneSet', Object.prototype, Function.prototype);
  _expose('XRPlaneSet', XRPlaneSet);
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
  })(XRPlaneSet.prototype);
  function _planeSpace() {
    var sp = Object.create(globalThis.XRSpace.prototype);
    try { if (typeof globalThis.EventTarget === 'function') globalThis.EventTarget.call(sp); } catch (_e) {}
    if (!sp._et_listeners) sp._et_listeners = {};
    return sp;
  }
  function _createPlane(region, ts) {
    var info = (region && region.planeInfo) || {};
    var o = Object.create(XRPlane.prototype);
    var poly = [];
    var srcPoly = Array.isArray(info.polygon) ? info.polygon : [];
    for (var i = 0; i < srcPoly.length; i++) {
      var p = srcPoly[i] || {};
      poly.push(_point(Number(p.x) || 0, 0, Number(p.z) || 0, 1));
    }
    var st = {
      orientation: String(info.orientation || 'horizontal'),
      semanticLabel: info.semanticLabel === undefined ? '' : String(info.semanticLabel),
      polygon: Object.freeze(poly),
      lastChangedTime: ts,
      planeSpace: _planeSpace()
    };
    Object.defineProperty(o, '_zwPlane', { value: st, writable: false, enumerable: false, configurable: false });
    return o;
  }
  _defGetter(XRPlane.prototype, 'orientation', function () { if (!this || !this._zwPlane) throw new TypeError('Illegal invocation'); return this._zwPlane.orientation; });
  _defGetter(XRPlane.prototype, 'semanticLabel', function () { if (!this || !this._zwPlane) throw new TypeError('Illegal invocation'); return this._zwPlane.semanticLabel; });
  _defGetter(XRPlane.prototype, 'polygon', function () { if (!this || !this._zwPlane) throw new TypeError('Illegal invocation'); return this._zwPlane.polygon; });
  _defGetter(XRPlane.prototype, 'lastChangedTime', function () { if (!this || !this._zwPlane) throw new TypeError('Illegal invocation'); return this._zwPlane.lastChangedTime; });
  _defGetter(XRPlane.prototype, 'planeSpace', function () { if (!this || !this._zwPlane) throw new TypeError('Illegal invocation'); return this._zwPlane.planeSpace; });
  _defGetter(globalThis.XRFrame.prototype, 'detectedPlanes', function () {
    if (!this || !this._zwFrame) throw new TypeError('Illegal invocation');
    var fst = this._zwFrame;
    if (!fst.active) throw _domErr('XRFrame is not active.', 'InvalidStateError');
    var snap = fst.snap;
    if (snap._detectedPlanes) return snap._detectedPlanes;
    var set = new Set();
    try { Object.setPrototypeOf(set, XRPlaneSet.prototype); } catch (_ePs) {}
    var sess = fst.session, st = sess._zwS;
    if (st.enabledFeatures.indexOf('plane-detection') >= 0 && !snap.incompletePlaneData && snap.hitTestRegions) {
      var regions = snap.hitTestRegions;
      var cache = snap.planeVersion ? (st.planeObjectCache && st.planeObjectCache.version === snap.planeVersion ? st.planeObjectCache.map : null) : null;
      if (!cache) {
        cache = {};
        for (var i = 0; i < regions.length; i++) {
          var reg = regions[i];
          if (reg && reg.type === 'plane' && reg.planeInfo) cache[i] = _createPlane(reg, snap.planeTimestamp || 0);
        }
        st.planeObjectCache = { version: snap.planeVersion || 1, map: cache };
      }
      for (var k in cache) if (Object.prototype.hasOwnProperty.call(cache, k)) set.add(cache[k]);
    }
    Object.defineProperty(snap, '_detectedPlanes', { value: set, writable: false, enumerable: false, configurable: true });
    return set;
  });
  globalThis.XRSession.prototype.initiateRoomCapture = function () {
    if (!this || !this._zwS) return Promise.reject(new TypeError('Illegal invocation'));
    var st = this._zwS;
    if (st.ended) return Promise.reject(_domErr('Session has ended.', 'InvalidStateError'));
    if (st.enabledFeatures.indexOf('plane-detection') < 0) return Promise.reject(_domErr('plane-detection feature is not enabled.', 'NotSupportedError'));
    if (st.roomCaptureInitiated) return Promise.reject(_domErr('Room capture already initiated.', 'InvalidStateError'));
    st.roomCaptureInitiated = true;
    return Promise.resolve();
  };
  _setMeta(globalThis.XRSession.prototype.initiateRoomCapture, 'initiateRoomCapture', 0);
  globalThis.__zwWebXrPlane = { XRPlane: XRPlane };
})();
