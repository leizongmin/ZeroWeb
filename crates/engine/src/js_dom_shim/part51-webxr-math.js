// part51-webxr-math.js — W3C WebXR math/geometry primitives (XRRigidTransform / XRRay).
// Implements the immutable rigid-transform and ray surfaces used by XRSpace poses.
(function () {
  'use strict';
  if (globalThis.isSecureContext !== true) return;
  if (globalThis.__zwWebXrMath) return;

  function _domErr(message, name) {
    var D = globalThis.DOMException;
    if (typeof D === 'function') return new D(String(message || ''), String(name || 'Error'));
    var e = new Error(String(message || ''));
    e.name = String(name || 'Error');
    return e;
  }
  function _setMeta(fn, name, length) {
    if (name !== undefined) { try { Object.defineProperty(fn, 'name', { value: name, configurable: true }); } catch (_e1) {} }
    if (length !== undefined) { try { Object.defineProperty(fn, 'length', { value: length, configurable: true }); } catch (_e2) {} }
    return fn;
  }
  function _defGetter(proto, name, fn) {
    _setMeta(fn, 'get ' + name, 0);
    Object.defineProperty(proto, name, { get: fn, enumerable: true, configurable: true });
  }
  function _seal(ctor, name, parentProto, parentCtor) {
    if (parentProto) { try { Object.setPrototypeOf(ctor.prototype, parentProto); } catch (_e1) {} }
    if (parentCtor) { try { Object.setPrototypeOf(ctor, parentCtor); } catch (_e2) {} }
    try { Object.defineProperty(ctor, 'name', { value: name, configurable: true }); } catch (_e3) {}
    try { Object.defineProperty(ctor, 'prototype', { writable: false, enumerable: false, configurable: false }); } catch (_e4) {}
    try { Object.defineProperty(ctor.prototype, Symbol.toStringTag, { value: name, writable: false, enumerable: false, configurable: true }); } catch (_e5) {}
  }
  function _expose(name, ctor) {
    Object.defineProperty(globalThis, name, { value: ctor, writable: true, enumerable: false, configurable: true });
  }
  function _point(x, y, z, w) {
    var C = globalThis.DOMPointReadOnly;
    if (typeof C === 'function') {
      try { return new C(x, y, z, w); } catch (_eP) {}
    }
    return { x: x, y: y, z: z, w: w };
  }
  function _readPointInit(v, defaults) {
    if (v === undefined || v === null) return { x: defaults.x, y: defaults.y, z: defaults.z, w: defaults.w };
    if (typeof v !== 'object') throw new TypeError('Not a DOMPointInit');
    var x = v.x === undefined ? defaults.x : Number(v.x);
    var y = v.y === undefined ? defaults.y : Number(v.y);
    var z = v.z === undefined ? defaults.z : Number(v.z);
    var w = v.w === undefined ? defaults.w : Number(v.w);
    return { x: x, y: y, z: z, w: w };
  }
  function _ident() {
    return [1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1];
  }
  function _matFromQuatPos(p, q) {
    var x = q.x, y = q.y, z = q.z, w = q.w;
    var xx = x * x, yy = y * y, zz = z * z, xy = x * y, xz = x * z, yz = y * z, wx = w * x, wy = w * y, wz = w * z;
    var m = [
      1 - 2 * (yy + zz), 2 * (xy + wz), 2 * (xz - wy), 0,
      2 * (xy - wz), 1 - 2 * (xx + zz), 2 * (yz + wx), 0,
      2 * (xz + wy), 2 * (yz - wx), 1 - 2 * (xx + yy), 0,
      p.x, p.y, p.z, 1
    ];
    return m;
  }
  function _mul(a, b) {
    var o = new Array(16);
    for (var c = 0; c < 4; c++) {
      for (var r = 0; r < 4; r++) {
        o[c * 4 + r] = a[r] * b[c * 4] + a[4 + r] * b[c * 4 + 1] + a[8 + r] * b[c * 4 + 2] + a[12 + r] * b[c * 4 + 3];
      }
    }
    return o;
  }
  function _inverseRigid(m) {
    var r00 = m[0], r01 = m[4], r02 = m[8];
    var r10 = m[1], r11 = m[5], r12 = m[9];
    var r20 = m[2], r21 = m[6], r22 = m[10];
    var tx = m[12], ty = m[13], tz = m[14];
    return [
      r00, r01, r02, 0,
      r10, r11, r12, 0,
      r20, r21, r22, 0,
      -(r00 * tx + r10 * ty + r20 * tz), -(r01 * tx + r11 * ty + r21 * tz), -(r02 * tx + r12 * ty + r22 * tz), 1
    ];
  }
  function _transpose(m) {
    return [m[0], m[4], m[8], m[12], m[1], m[5], m[9], m[13], m[2], m[6], m[10], m[14], m[3], m[7], m[11], m[15]];
  }
  function _f32(arr) { return new Float32Array(arr); }
  function _matFromConfig(cfg) {
    if (!cfg) return null;
    if (cfg && cfg._zwRt) return cfg._zwRt.matrix;
    if (cfg instanceof XRRigidTransform) return cfg._zwRt.matrix;
    var p = cfg.position || cfg;
    var q = cfg.orientation || { x: 0, y: 0, z: 0, w: 1 };
    if (Array.isArray(p)) p = { x: p[0], y: p[1], z: p[2] };
    if (Array.isArray(q)) q = { x: q[0], y: q[1], z: q[2], w: q[3] };
    var pp = { x: p && p.x !== undefined ? Number(p.x) : 0, y: p && p.y !== undefined ? Number(p.y) : 0, z: p && p.z !== undefined ? Number(p.z) : 0, w: 1 };
    var qq = { x: q && q.x !== undefined ? Number(q.x) : 0, y: q && q.y !== undefined ? Number(q.y) : 0, z: q && q.z !== undefined ? Number(q.z) : 0, w: q && q.w !== undefined ? Number(q.w) : 1 };
    var n = Math.sqrt(qq.x * qq.x + qq.y * qq.y + qq.z * qq.z + qq.w * qq.w);
    if (!(n > 0) || !isFinite(n)) return _ident();
    qq.x /= n; qq.y /= n; qq.z /= n; qq.w /= n;
    return _matFromQuatPos(pp, qq);
  }

  // ---- XRRigidTransform ----
  function XRRigidTransform(position, orientation) {
    if (!(this instanceof XRRigidTransform)) {
      throw new TypeError("Failed to construct 'XRRigidTransform': Please use the 'new' operator.");
    }
    var p = _readPointInit(position, { x: 0, y: 0, z: 0, w: 1 });
    var q = _readPointInit(orientation, { x: 0, y: 0, z: 0, w: 1 });
    if (!isFinite(p.x) || !isFinite(p.y) || !isFinite(p.z) || p.w !== 1) {
      throw new TypeError("Failed to construct 'XRRigidTransform': position values must be finite and w must be 1.");
    }
    if (!isFinite(q.x) || !isFinite(q.y) || !isFinite(q.z) || !isFinite(q.w)) {
      throw new TypeError("Failed to construct 'XRRigidTransform': orientation values must be finite.");
    }
    var qn = Math.sqrt(q.x * q.x + q.y * q.y + q.z * q.z + q.w * q.w);
    if (!(qn > 0) || !isFinite(qn)) {
      throw _domErr("Failed to construct 'XRRigidTransform': orientation is not normalizable.", 'InvalidStateError');
    }
    var nq = { x: q.x / qn, y: q.y / qn, z: q.z / qn, w: q.w / qn };
    var m = _matFromQuatPos(p, nq);
    var positionPoint = _point(p.x, p.y, p.z, 1);
    var orientationPoint = _point(nq.x, nq.y, nq.z, nq.w);
    var matrix = _f32(m);
    var invM = _inverseRigid(m);
    var invQn = (q.w === 0 && q.x === 0 && q.y === 0 && q.z === 0) ? { x: 0, y: 0, z: 0, w: 0 } : { x: -nq.x, y: -nq.y, z: -nq.z, w: nq.w };
    var invP = { x: invM[12], y: invM[13], z: invM[14] };
    var st = {
      position: positionPoint, orientation: orientationPoint, matrix: matrix, inverse: null,
      pos: p, quat: nq
    };
    Object.defineProperty(this, '_zwRt', { value: st, writable: false, enumerable: false, configurable: false });
    var inv = Object.create(XRRigidTransform.prototype);
    var invSt = {
      position: _point(invP.x, invP.y, invP.z, 1),
      orientation: _point(invQn.x, invQn.y, invQn.z, invQn.w),
      matrix: _f32(invM), inverse: this,
      pos: { x: invP.x, y: invP.y, z: invP.z, w: 1 }, quat: invQn
    };
    Object.defineProperty(inv, '_zwRt', { value: invSt, writable: false, enumerable: false, configurable: false });
    st.inverse = inv;
  }
  _setMeta(XRRigidTransform, 'XRRigidTransform', 0);
  _defGetter(XRRigidTransform.prototype, 'position', function () {
    if (!this || !this._zwRt) throw new TypeError('Illegal invocation');
    return this._zwRt.position;
  });
  _defGetter(XRRigidTransform.prototype, 'orientation', function () {
    if (!this || !this._zwRt) throw new TypeError('Illegal invocation');
    return this._zwRt.orientation;
  });
  _defGetter(XRRigidTransform.prototype, 'matrix', function () {
    if (!this || !this._zwRt) throw new TypeError('Illegal invocation');
    return this._zwRt.matrix;
  });
  _defGetter(XRRigidTransform.prototype, 'inverse', function () {
    if (!this || !this._zwRt) throw new TypeError('Illegal invocation');
    return this._zwRt.inverse;
  });
  _seal(XRRigidTransform, 'XRRigidTransform', Object.prototype, Function.prototype);

  function _identityTransform() {
    return new XRRigidTransform();
  }
  function _transformFromMatrix(m) {
    // Build a public XRRigidTransform carrying the supplied rigid matrix.
    var t = Object.create(XRRigidTransform.prototype);
    var mat = _f32(m);
    var invM = _inverseRigid(m);
    var pos = _point(m[12], m[13], m[14], 1);
    // Extract quaternion from rotation matrix for orientation/inverse.
    var m00 = m[0], m01 = m[4], m02 = m[8], m10 = m[1], m11 = m[5], m12 = m[9], m20 = m[2], m21 = m[6], m22 = m[10];
    var tr = m00 + m11 + m22, qx, qy, qz, qw;
    if (tr > 0) {
      var s = Math.sqrt(tr + 1) * 2; qw = 0.25 * s; qx = (m21 - m12) / s; qy = (m02 - m20) / s; qz = (m10 - m01) / s;
    } else if (m00 > m11 && m00 > m22) {
      var s1 = Math.sqrt(1 + m00 - m11 - m22) * 2; qw = (m21 - m12) / s1; qx = 0.25 * s1; qy = (m01 + m10) / s1; qz = (m02 + m20) / s1;
    } else if (m11 > m22) {
      var s2 = Math.sqrt(1 + m11 - m00 - m22) * 2; qw = (m02 - m20) / s2; qx = (m01 + m10) / s2; qy = 0.25 * s2; qz = (m12 + m21) / s2;
    } else {
      var s3 = Math.sqrt(1 + m22 - m00 - m11) * 2; qw = (m10 - m01) / s3; qx = (m02 + m20) / s3; qy = (m12 + m21) / s3; qz = 0.25 * s3;
    }
    var q = { x: qx, y: qy, z: qz, w: qw };
    var invP = { x: invM[12], y: invM[13], z: invM[14] };
    var invQ = { x: -qx, y: -qy, z: -qz, w: qw };
    var st = { position: pos, orientation: _point(qx, qy, qz, qw), matrix: mat, inverse: null,
      pos: { x: m[12], y: m[13], z: m[14], w: 1 }, quat: q };
    var inv = Object.create(XRRigidTransform.prototype);
    var invSt = { position: _point(invP.x, invP.y, invP.z, 1), orientation: _point(invQ.x, invQ.y, invQ.z, invQ.w),
      matrix: _f32(invM), inverse: t, pos: { x: invP.x, y: invP.y, z: invP.z, w: 1 }, quat: invQ };
    Object.defineProperty(t, '_zwRt', { value: st, writable: false, enumerable: false, configurable: false });
    Object.defineProperty(inv, '_zwRt', { value: invSt, writable: false, enumerable: false, configurable: false });
    st.inverse = inv;
    return t;
  }

  // ---- XRRay ----
  function XRRay(origin, direction) {
    if (!(this instanceof XRRay)) {
      throw new TypeError("Failed to construct 'XRRay': Please use the 'new' operator.");
    }
    var o, d, mat;
    if (origin instanceof XRRigidTransform) {
      var rs = origin._zwRt;
      o = { x: rs.pos.x, y: rs.pos.y, z: rs.pos.z, w: 1 };
      var m = rs.matrix;
      var dx = -(m[8]), dy = -(m[9]), dz = -(m[10]);
      d = { x: dx, y: dy, z: dz, w: 0 };
      var dn0 = Math.sqrt(dx * dx + dy * dy + dz * dz);
      if (!(dn0 > 0) || !isFinite(dn0)) throw new TypeError('Invalid XRRay direction');
      d.x /= dn0; d.y /= dn0; d.z /= dn0;
      mat = Array.prototype.slice.call(m);
      mat[12] = o.x; mat[13] = o.y; mat[14] = o.z;
    } else {
      o = _readPointInit(origin, { x: 0, y: 0, z: 0, w: 1 });
      d = _readPointInit(direction, { x: 0, y: 0, z: -1, w: 0 });
      if (!isFinite(o.x) || !isFinite(o.y) || !isFinite(o.z) || o.w !== 1) throw new TypeError('Invalid XRRay origin');
      if (!isFinite(d.x) || !isFinite(d.y) || !isFinite(d.z) || d.w !== 0) throw new TypeError('Invalid XRRay direction');
      var dn = Math.sqrt(d.x * d.x + d.y * d.y + d.z * d.z);
      if (!(dn > 0) || !isFinite(dn)) throw new TypeError('Invalid XRRay direction');
      d.x /= dn; d.y /= dn; d.z /= dn;
      // Canonical basis: local -Z maps to direction.
      var f = { x: d.x, y: d.y, z: d.z };
      var ux = 0, uy = 1, uz = 0;
      var rx = f.y * uz - f.z * uy, ry = f.z * ux - f.x * uz, rz = f.x * uy - f.y * ux;
      var rn = Math.sqrt(rx * rx + ry * ry + rz * rz);
      if (!(rn > 1e-6)) {
        ux = 1; uy = 0; uz = 0;
        rx = f.y * uz - f.z * uy; ry = f.z * ux - f.x * uz; rz = f.x * uy - f.y * ux;
        rn = Math.sqrt(rx * rx + ry * ry + rz * rz);
      }
      rx /= rn; ry /= rn; rz /= rn;
      var c2x = -f.x, c2y = -f.y, c2z = -f.z;
      var c1x = c2y * rz - c2z * ry, c1y = c2z * rx - c2x * rz, c1z = c2x * ry - c2y * rx;
      mat = [rx, ry, rz, 0, c1x, c1y, c1z, 0, c2x, c2y, c2z, 0, o.x, o.y, o.z, 1];
    }
    var ray = {
      origin: _point(o.x, o.y, o.z, 1),
      direction: _point(d.x, d.y, d.z, 0),
      matrix: _f32(mat)
    };
    Object.defineProperty(this, '_zwRay', { value: ray, writable: false, enumerable: false, configurable: false });
  }
  _setMeta(XRRay, 'XRRay', 0);
  _defGetter(XRRay.prototype, 'origin', function () {
    if (!this || !this._zwRay) throw new TypeError('Illegal invocation');
    return this._zwRay.origin;
  });
  _defGetter(XRRay.prototype, 'direction', function () {
    if (!this || !this._zwRay) throw new TypeError('Illegal invocation');
    return this._zwRay.direction;
  });
  _defGetter(XRRay.prototype, 'matrix', function () {
    if (!this || !this._zwRay) throw new TypeError('Illegal invocation');
    return this._zwRay.matrix;
  });
  _seal(XRRay, 'XRRay', Object.prototype, Function.prototype);

  _expose('XRRigidTransform', XRRigidTransform);
  _expose('XRRay', XRRay);

  globalThis.__zwWebXrMath = {
    domErr: _domErr,
    setMeta: _setMeta,
    defGetter: _defGetter,
    seal: _seal,
    expose: _expose,
    point: _point,
    matFromConfig: _matFromConfig,
    identity: _identityTransform,
    transformFromMatrix: _transformFromMatrix,
    mul: _mul,
    inverseRigid: _inverseRigid,
    transpose: _transpose,
    f32: _f32
  };

  if (typeof queueMicrotask === 'function') {
    queueMicrotask(function () {
      var et = globalThis.EventTarget, ev = globalThis.Event;
      if (typeof et === 'function') {
        try { if (Object.getPrototypeOf(XRRigidTransform) !== Function.prototype) {} } catch (_e1) {}
      }
      void et; void ev;
    });
  }
})();
