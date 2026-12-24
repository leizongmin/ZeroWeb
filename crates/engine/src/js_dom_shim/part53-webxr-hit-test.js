// part53-webxr-hit-test.js — WebXR Hit Test Module (regular + transient input sources).
// Ray-casts against the fake device world hit-test regions and exposes XRHitTestSource /
// XRHitTestResult / XRTransientInputHitTestSource / XRTransientInputHitTestResult.
(function () {
  'use strict';
  if (globalThis.isSecureContext !== true) return;
  if (globalThis.__zwWebXrHitTest) return;
  var X = globalThis.__zwWebXrInternal;
  if (!X) return;
  var M = globalThis.__zwWebXrMath;
  if (!M) return;
  var _domErr = X.domErr, _setMeta = M.setMeta, _defGetter = M.defGetter, _seal = M.seal, _expose = M.expose;
  var _spaceLocalFrom = X.spaceLocalFrom;

  function _mkIllegal(name, parentProto, parentCtor) {
    var C = function () { throw new TypeError('Illegal constructor'); };
    _setMeta(C, name, 0);
    _seal(C, name, parentProto || Object.prototype, parentCtor || Function.prototype);
    _expose(name, C);
    return C;
  }
  function XRHitTestSource() { throw new TypeError('Illegal constructor'); }
  _setMeta(XRHitTestSource, 'XRHitTestSource', 0);
  _seal(XRHitTestSource, 'XRHitTestSource', Object.prototype, Function.prototype);
  _expose('XRHitTestSource', XRHitTestSource);
  function XRTransientInputHitTestSource() { throw new TypeError('Illegal constructor'); }
  _setMeta(XRTransientInputHitTestSource, 'XRTransientInputHitTestSource', 0);
  _seal(XRTransientInputHitTestSource, 'XRTransientInputHitTestSource', Object.prototype, Function.prototype);
  _expose('XRTransientInputHitTestSource', XRTransientInputHitTestSource);
  function XRHitTestResult() { throw new TypeError('Illegal constructor'); }
  _setMeta(XRHitTestResult, 'XRHitTestResult', 0);
  _seal(XRHitTestResult, 'XRHitTestResult', Object.prototype, Function.prototype);
  _expose('XRHitTestResult', XRHitTestResult);
  function XRTransientInputHitTestResult() { throw new TypeError('Illegal constructor'); }
  _setMeta(XRTransientInputHitTestResult, 'XRTransientInputHitTestResult', 0);
  _seal(XRTransientInputHitTestResult, 'XRTransientInputHitTestResult', Object.prototype, Function.prototype);
  _expose('XRTransientInputHitTestResult', XRTransientInputHitTestResult);

  function _cancelHitSource(src) {
    if (!src || !src._zwHit) throw new TypeError('Illegal invocation');
    var st = src._zwHit;
    if (st.session && st.session._zwS && st.session._zwS.ended) return;
    if (st.cancelled) throw _domErr('Hit test source is already cancelled.', 'InvalidStateError');
    st.cancelled = true;
  }
  XRHitTestSource.prototype.cancel = function () { _cancelHitSource(this); };
  _setMeta(XRHitTestSource.prototype.cancel, 'cancel', 0);
  XRTransientInputHitTestSource.prototype.cancel = function () { _cancelHitSource(this); };
  _setMeta(XRTransientInputHitTestSource.prototype.cancel, 'cancel', 0);

  function _createHitSource(session, kind, space, offsetRay, profile) {
    var C = kind === 'transient' ? XRTransientInputHitTestSource : XRHitTestSource;
    var o = Object.create(C.prototype);
    Object.defineProperty(o, '_zwHit', { value: { session: session, kind: kind, space: space, offsetRay: offsetRay, profile: profile || '', cancelled: false }, writable: false, enumerable: false, configurable: false });
    return o;
  }
  function _validateHitOptions(session, options, transient) {
    if (options === undefined || options === null || typeof options !== 'object') throw new TypeError('Hit test options dictionary required.');
    var offset = options.offsetRay;
    if (offset === undefined) offset = new globalThis.XRRay();
    if (offset === null || !(offset instanceof globalThis.XRRay)) throw new TypeError('offsetRay is not an XRRay.');
    var space = null, profile = '';
    if (transient) {
      if (options.profile === undefined || options.profile === null) throw new TypeError('profile is required.');
      profile = String(options.profile);
    } else {
      space = options.space;
      if (!space || !(space instanceof globalThis.XRSpace)) throw new TypeError('space is not an XRSpace.');
      var stx = space._zwRef || space._zwSpace;
      if (stx && stx.session && stx.session !== session) throw new TypeError('space belongs to a different XRSession.');
    }
    var st = session._zwS;
    if (st.ended) throw _domErr('Session has ended.', 'InvalidStateError');
    if (st.enabledFeatures.indexOf('hit-test') < 0) throw _domErr('hit-test feature is not enabled.', 'NotSupportedError');
    return { space: space, offsetRay: offset, profile: profile };
  }
  globalThis.XRSession.prototype.requestHitTestSource = function (options) {
    if (!this || !this._zwS) return Promise.reject(new TypeError('Illegal invocation'));
    var parsed;
    try { parsed = _validateHitOptions(this, options, false); }
    catch (e) { return Promise.reject(e); }
    return Promise.resolve(_createHitSource(this, 'regular', parsed.space, parsed.offsetRay, ''));
  };
  _setMeta(globalThis.XRSession.prototype.requestHitTestSource, 'requestHitTestSource', 1);
  globalThis.XRSession.prototype.requestHitTestSourceForTransientInput = function (options) {
    if (!this || !this._zwS) return Promise.reject(new TypeError('Illegal invocation'));
    var parsed;
    try { parsed = _validateHitOptions(this, options, true); }
    catch (e) { return Promise.reject(e); }
    return Promise.resolve(_createHitSource(this, 'transient', null, parsed.offsetRay, parsed.profile));
  };
  _setMeta(globalThis.XRSession.prototype.requestHitTestSourceForTransientInput, 'requestHitTestSourceForTransientInput', 1);

  // ---- vector/matrix helpers ----
  function _pt(m, p) {
    return [m[0] * p.x + m[4] * p.y + m[8] * p.z + m[12], m[1] * p.x + m[5] * p.y + m[9] * p.z + m[13], m[2] * p.x + m[6] * p.y + m[10] * p.z + m[14]];
  }
  function _dir(m, p) {
    return [m[0] * p.x + m[4] * p.y + m[8] * p.z, m[1] * p.x + m[5] * p.y + m[9] * p.z, m[2] * p.x + m[6] * p.y + m[10] * p.z];
  }
  function _sub(a, b) { return [a[0] - b[0], a[1] - b[1], a[2] - b[2]]; }
  function _dot(a, b) { return a[0] * b[0] + a[1] * b[1] + a[2] * b[2]; }
  function _cross(a, b) { return [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]; }
  function _len(a) { return Math.sqrt(_dot(a, a)); }
  function _norm(a) { var l = _len(a); return l > 0 ? [a[0] / l, a[1] / l, a[2] / l] : [0, 0, 0]; }

  function _rayTriangle(o, d, v0, v1, v2) {
    var e1 = _sub(v1, v0), e2 = _sub(v2, v0);
    var h = _cross(d, e2);
    var a = _dot(e1, h);
    if (Math.abs(a) < 1e-9) return null;
    var f = 1.0 / a;
    var s = _sub(o, v0);
    var u = f * _dot(s, h);
    if (u < -1e-7 || u > 1 + 1e-7) return null;
    var q = _cross(s, e1);
    var v = f * _dot(d, q);
    if (v < -1e-7 || u + v > 1 + 1e-7) return null;
    var t = f * _dot(e2, q);
    if (!(t > 1e-6)) return null;
    var n = _norm(_cross(e1, e2));
    return { t: t, normal: n, point: [o[0] + d[0] * t, o[1] + d[1] * t, o[2] + d[2] * t] };
  }

  function _hitsForRay(o, d, regions) {
    if (!regions || !regions.length) return [];
    var hits = [];
    for (var ri = 0; ri < regions.length; ri++) {
      var reg = regions[ri];
      if (!reg || (reg.type !== 'plane' && reg.type !== 'mesh')) continue;
      var faces = reg.faces || [];
      for (var fi = 0; fi < faces.length; fi++) {
        var vs = (faces[fi] && faces[fi].vertices) || [];
        if (vs.length < 3) continue;
        var v0 = [Number(vs[0].x) || 0, Number(vs[0].y) || 0, Number(vs[0].z) || 0];
        for (var k = 1; k + 1 < vs.length; k++) {
          var v1 = [Number(vs[k].x) || 0, Number(vs[k].y) || 0, Number(vs[k].z) || 0];
          var v2 = [Number(vs[k + 1].x) || 0, Number(vs[k + 1].y) || 0, Number(vs[k + 1].z) || 0];
          var hit = _rayTriangle(o, d, v0, v1, v2);
          if (hit) hits.push(hit);
        }
      }
    }
    hits.sort(function (a, b) { return a.t - b.t; });
    // Deduplicate nearly identical surface points (shared face diagonals / edges).
    var out = [];
    for (var i = 0; i < hits.length; i++) {
      var dup = false;
      for (var j = 0; j < out.length; j++) {
        if (Math.abs(hits[i].t - out[j].t) < 1e-5 && _len(_sub(hits[i].point, out[j].point)) < 1e-5) { dup = true; break; }
      }
      if (!dup) out.push(hits[i]);
    }
    return out;
  }

  function _hitMatrix(hit, rayOrigin) {
    var Y = _norm(hit.normal);
    var toward = _sub(rayOrigin, hit.point);
    if (_dot(Y, toward) < 0) Y = [-Y[0], -Y[1], -Y[2]];
    var Z0 = _norm(toward);
    var rz = _dot(Z0, Y);
    var Z = _sub(Z0, [Y[0] * rz, Y[1] * rz, Y[2] * rz]);
    if (_len(Z) < 1e-6) {
      var up = [0, 1, 0];
      var ru = _dot(up, Y);
      Z = _sub(up, [Y[0] * ru, Y[1] * ru, Y[2] * ru]);
      if (_len(Z) < 1e-6) {
        var right = [1, 0, 0];
        var rr = _dot(right, Y);
        Z = _sub(right, [Y[0] * rr, Y[1] * rr, Y[2] * rr]);
      }
    }
    Z = _norm(Z);
    var Xv = _norm(_cross(Y, Z));
    return [Xv[0], Xv[1], Xv[2], 0, Y[0], Y[1], Y[2], 0, Z[0], Z[1], Z[2], 0, hit.point[0], hit.point[1], hit.point[2], 1];
  }

  function _rayFromSpace(space, offsetRay, snap) {
    var lm = _spaceLocalFrom(space, snap);
    if (!lm) return null;
    var o = _pt(lm, offsetRay.origin);
    var d = _norm(_dir(lm, offsetRay.direction));
    return { origin: o, direction: d };
  }

  function _createHitResult(session, snap, hit, rayOrigin, frame) {
    var o = Object.create(XRHitTestResult.prototype);
    var mat = _hitMatrix(hit, rayOrigin);
    Object.defineProperty(o, '_zwHitRes', { value: { session: session, snap: snap, localMatrix: mat, frame: frame }, writable: false, enumerable: false, configurable: false });
    return o;
  }
  XRHitTestResult.prototype.getPose = function (baseSpace) {
    if (!this || !this._zwHitRes) throw new TypeError('Illegal invocation');
    if (!baseSpace || !(baseSpace instanceof globalThis.XRSpace)) throw new TypeError("Failed to execute 'getPose': argument is not an XRSpace.");
    if (baseSpace._zwSpace) return null; // input source spaces are not localizable for hit test result poses
    var st = this._zwHitRes;
    var baseLocal = _spaceLocalFrom(baseSpace, st.snap);
    if (!baseLocal) return null;
    var rel = M.mul(M.inverseRigid(baseLocal), st.localMatrix);
    return X.createPose(rel, false, null, null, false);
  };
  _setMeta(XRHitTestResult.prototype.getPose, 'getPose', 1);

  function _allHitsForSource(session, frame, src) {
    var snap = frame._zwFrame.snap;
    var regions = snap.hitTestRegions || (session._zwS.device && session._zwS.device.hitTestRegions) || [];
    var ray = _rayFromSpace(src._zwHit.space, src._zwHit.offsetRay, snap);
    if (!ray) return [];
    var raw = _hitsForRay(ray.origin, ray.direction, regions);
    var out = [];
    for (var i = 0; i < raw.length; i++) out.push(_createHitResult(session, snap, raw[i], ray.origin, frame));
    return out;
  }
  globalThis.XRFrame.prototype.getHitTestResults = function (source) {
    if (!this || !this._zwFrame) throw new TypeError('Illegal invocation');
    if (!source || !source._zwHit) return [];
    var st = source._zwHit;
    if (st.cancelled || st.kind !== 'regular' || st.session !== this._zwFrame.session) return [];
    if (!this._zwFrame.active) return [];
    var hits = _allHitsForSource(this._zwFrame.session, this, source);
    return Object.freeze(hits);
  };
  _setMeta(globalThis.XRFrame.prototype.getHitTestResults, 'getHitTestResults', 1);

  globalThis.XRFrame.prototype.getHitTestResultsForTransientInput = function (source) {
    if (!this || !this._zwFrame) throw new TypeError('Illegal invocation');
    if (!source || !source._zwHit) return [];
    var st = source._zwHit;
    var sess = this._zwFrame.session;
    if (st.cancelled || st.kind !== 'transient' || st.session !== sess || !this._zwFrame.active) return [];
    var snap = this._zwFrame.snap;
    var entries = sess._zwS.inputEntries;
    var out = [];
    for (var i = 0; i < entries.length; i++) {
      var ent = entries[i];
      if (!ent.ctrl || !ent.ctrl.connected) continue;
      if (ent.ctrl._overlaySuppressed) continue;
      if (ent.ctrl.profiles.indexOf(st.profile) < 0) continue;
      var ray = _rayFromSpace(ent.source.targetRaySpace, st.offsetRay, snap);
      if (!ray) continue;
      var regions = snap.hitTestRegions || (sess._zwS.device && sess._zwS.device.hitTestRegions) || [];
      var raw = _hitsForRay(ray.origin, ray.direction, regions);
      var results = [];
      for (var k = 0; k < raw.length; k++) results.push(_createHitResult(sess, snap, raw[k], ray.origin, this));
      var group = Object.create(XRTransientInputHitTestResult.prototype);
      Object.defineProperty(group, '_zwTRes', { value: { inputSource: ent.source, results: Object.freeze(results) }, writable: false, enumerable: false, configurable: false });
      out.push(group);
    }
    return Object.freeze(out);
  };
  _setMeta(globalThis.XRFrame.prototype.getHitTestResultsForTransientInput, 'getHitTestResultsForTransientInput', 1);
  _defGetter(XRTransientInputHitTestResult.prototype, 'inputSource', function () {
    if (!this || !this._zwTRes) throw new TypeError('Illegal invocation');
    return this._zwTRes.inputSource;
  });
  _defGetter(XRTransientInputHitTestResult.prototype, 'results', function () {
    if (!this || !this._zwTRes) throw new TypeError('Illegal invocation');
    return this._zwTRes.results;
  });

  globalThis.__zwWebXrHitTest = { raycaster: _hitsForRay };
})();
