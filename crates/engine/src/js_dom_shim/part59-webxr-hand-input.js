// part59-webxr-hand-input.js — WebXR Hand Input Module + DOM Overlay event handler attribute.
// Implements XRHand / XRJointSpace / XRJointPose / partial XRFrame + XRInputSource.hand
// and the HTML onbeforexrselect event handler attribute required by dom-overlays IDL.
(function () {
  'use strict';
  if (globalThis.isSecureContext !== true) return;
  if (globalThis.__zwWebXrHandInput) return;
  var X = globalThis.__zwWebXrInternal;
  var M = globalThis.__zwWebXrMath;
  if (!X || !M) return;
  var _domErr = X.domErr, _setMeta = M.setMeta, _defGetter = M.defGetter, _seal = M.seal, _expose = M.expose;

  function _illegal(name, parentProto, parentCtor) {
    var C = function () { throw new TypeError('Illegal constructor'); };
    _setMeta(C, name, 0);
    _seal(C, name, parentProto || Object.prototype, parentCtor || Function.prototype);
    _expose(name, C);
    return C;
  }
  var XRSpaceC = globalThis.XRSpace, XRPoseC = globalThis.XRPose;
  var XRCamera = _illegal('XRCamera');
  _defGetter(XRCamera.prototype, 'width', function () { if (!this || !this._zwCamera) throw new TypeError('Illegal invocation'); return this._zwCamera.width; });
  _defGetter(XRCamera.prototype, 'height', function () { if (!this || !this._zwCamera) throw new TypeError('Illegal invocation'); return this._zwCamera.height; });
  var XRJointSpace = _illegal('XRJointSpace', XRSpaceC.prototype, XRSpaceC);
  var XRHand = _illegal('XRHand');
  var XRJointPose = _illegal('XRJointPose', XRPoseC.prototype, XRPoseC);

  var JOINT_NAMES = [
    'wrist',
    'thumb-metacarpal', 'thumb-phalanx-proximal', 'thumb-phalanx-distal', 'thumb-tip',
    'index-finger-metacarpal', 'index-finger-phalanx-proximal', 'index-finger-phalanx-intermediate', 'index-finger-phalanx-distal', 'index-finger-tip',
    'middle-finger-metacarpal', 'middle-finger-phalanx-proximal', 'middle-finger-phalanx-intermediate', 'middle-finger-phalanx-distal', 'middle-finger-tip',
    'ring-finger-metacarpal', 'ring-finger-phalanx-proximal', 'ring-finger-phalanx-intermediate', 'ring-finger-phalanx-distal', 'ring-finger-tip',
    'pinky-finger-metacarpal', 'pinky-finger-phalanx-proximal', 'pinky-finger-phalanx-intermediate', 'pinky-finger-phalanx-distal', 'pinky-finger-tip'
  ];

  _defGetter(XRJointSpace.prototype, 'jointName', function () {
    if (!this || !this._zwJointSpace) throw new TypeError('Illegal invocation');
    return this._zwJointSpace.jointName;
  });

  function _createJointSpace(session, jointName, localMatrix) {
    var o = Object.create(XRJointSpace.prototype);
    try { if (typeof globalThis.EventTarget === 'function') globalThis.EventTarget.call(o); } catch (_e) {}
    if (!o._et_listeners) o._et_listeners = {};
    Object.defineProperty(o, '_zwSpace', { value: { session: session, kind: 'joint', jointName: jointName, localMatrix: localMatrix || null }, writable: false, enumerable: false, configurable: false });
    Object.defineProperty(o, '_zwJointSpace', { value: { jointName: jointName, localMatrix: localMatrix || null }, writable: false, enumerable: false, configurable: false });
    return o;
  }

  function _createHand(session, jointMap) {
    var o = Object.create(XRHand.prototype);
    var map = new Map();
    if (jointMap && typeof jointMap === 'object') {
      for (var i = 0; i < JOINT_NAMES.length; i++) {
        var jn = JOINT_NAMES[i];
        if (Object.prototype.hasOwnProperty.call(jointMap, jn)) {
          var lm = jointMap[jn] || null;
          map.set(jn, _createJointSpace(session, jn, lm));
        }
      }
    }
    Object.defineProperty(o, '_zwHand', { value: { map: map }, writable: false, enumerable: false, configurable: false });
    return o;
  }
  (function (proto) {
    function entries() { if (!this || !this._zwHand) throw new TypeError('Illegal invocation'); return this._zwHand.map.entries(); }
    function forEach(cb, thisArg) { if (!this || !this._zwHand) throw new TypeError('Illegal invocation'); return this._zwHand.map.forEach(cb, thisArg); }
    function keys() { if (!this || !this._zwHand) throw new TypeError('Illegal invocation'); return this._zwHand.map.keys(); }
    function values() { if (!this || !this._zwHand) throw new TypeError('Illegal invocation'); return this._zwHand.map.values(); }
    function get(k) {
      if (!this || !this._zwHand) throw new TypeError('Illegal invocation');
      var key = String(k);
      if (JOINT_NAMES.indexOf(key) < 0) throw new TypeError("The provided value '" + key + "' is not a valid enum value of type XRHandJoint.");
      return this._zwHand.map.get(key);
    }
    _setMeta(entries, 'entries', 0); _setMeta(forEach, 'forEach', 1); _setMeta(keys, 'keys', 0); _setMeta(values, 'values', 0); _setMeta(get, 'get', 1);
    Object.defineProperty(proto, 'entries', { value: entries, writable: true, enumerable: true, configurable: true });
    Object.defineProperty(proto, 'forEach', { value: forEach, writable: true, enumerable: true, configurable: true });
    Object.defineProperty(proto, 'keys', { value: keys, writable: true, enumerable: true, configurable: true });
    Object.defineProperty(proto, 'values', { value: values, writable: true, enumerable: true, configurable: true });
    Object.defineProperty(proto, Symbol.iterator, { value: entries, writable: true, enumerable: false, configurable: true });
    Object.defineProperty(proto, 'get', { value: get, writable: true, enumerable: true, configurable: true });
    _defGetter(proto, 'size', function () { if (!this || !this._zwHand) throw new TypeError('Illegal invocation'); return this._zwHand.map.size; });
  })(XRHand.prototype);

  function _makeJointPose(mat, radius, emulated) {
    var o = Object.create(XRJointPose.prototype);
    var transform = M.transformFromMatrix(mat);
    Object.defineProperty(o, '_zwPose', { value: { transform: transform, emulated: !!emulated, linearVelocity: null, angularVelocity: null, views: null, _viewer: false }, writable: false, enumerable: false, configurable: false });
    Object.defineProperty(o, '_zwJointPose', { value: { radius: Number(radius) || 0 }, writable: false, enumerable: false, configurable: false });
    return o;
  }
  _defGetter(XRJointPose.prototype, 'radius', function () {
    if (!this || !this._zwJointPose) throw new TypeError('Illegal invocation');
    return this._zwJointPose.radius;
  });

  _defGetter(globalThis.XRInputSource.prototype, 'hand', function () {
    if (!this || !this._zwInput) throw new TypeError('Illegal invocation');
    return this._zwInput.hand || null;
  });

  globalThis.XRFrame.prototype.getJointPose = function (joint, baseSpace) {
    if (!this || !this._zwFrame) throw new TypeError('Illegal invocation');
    if (!(joint instanceof XRJointSpace)) throw new TypeError("Failed to execute 'getJointPose': argument 1 is not an XRJointSpace.");
    if (!(baseSpace instanceof XRSpaceC)) throw new TypeError("Failed to execute 'getJointPose': argument 2 is not an XRSpace.");
    var fst = this._zwFrame;
    if (!fst.active) throw _domErr('XRFrame is not active.', 'InvalidStateError');
    var snap = fst.snap;
    if (fst.session._zwS.enabledFeatures.indexOf('hand-tracking') < 0) return null;
    if (!joint._zwJointSpace || !joint._zwJointSpace.localMatrix) return null;
    var baseLocal;
    try { baseLocal = X.spaceLocalFrom(baseSpace, snap); } catch (_e1) { baseLocal = null; }
    if (!baseLocal) return null;
    var mat = M.mul(M.inverseRigid(baseLocal), joint._zwJointSpace.localMatrix);
    return _makeJointPose(mat, joint._zwJointSpace.radius || 0.01, false);
  };
  _setMeta(globalThis.XRFrame.prototype.getJointPose, 'getJointPose', 2);
  globalThis.XRFrame.prototype.fillJointRadii = function (jointSpaces, radii) {
    if (!this || !this._zwFrame) throw new TypeError('Illegal invocation');
    var fst = this._zwFrame;
    if (!fst.active) throw _domErr('XRFrame is not active.', 'InvalidStateError');
    if (!radii || typeof radii.length !== 'number') throw new TypeError('radii must be a Float32Array');
    for (var i = 0; i < jointSpaces.length; i++) {
      if (!(jointSpaces[i] instanceof XRJointSpace)) throw new TypeError('jointSpaces must contain XRJointSpace');
      radii[i] = jointSpaces[i]._zwJointSpace ? (jointSpaces[i]._zwJointSpace.radius || 0.01) : 0;
    }
    return true;
  };
  _setMeta(globalThis.XRFrame.prototype.fillJointRadii, 'fillJointRadii', 2);
  globalThis.XRFrame.prototype.fillPoses = function (spaces, baseSpace, transforms) {
    if (!this || !this._zwFrame) throw new TypeError('Illegal invocation');
    var fst = this._zwFrame;
    if (!fst.active) throw _domErr('XRFrame is not active.', 'InvalidStateError');
    if (!(baseSpace instanceof XRSpaceC)) throw new TypeError('baseSpace is not an XRSpace');
    if (!transforms || typeof transforms.length !== 'number') throw new TypeError('transforms must be a Float32Array');
    for (var i = 0; i < spaces.length; i++) {
      if (!(spaces[i] instanceof XRSpaceC)) throw new TypeError('spaces must contain XRSpace');
      var baseLocal = X.spaceLocalFrom(baseSpace, fst.snap) || M.ident;
      var spLocal = X.spaceLocalFrom(spaces[i], fst.snap);
      var mat = spLocal ? M.mul(M.inverseRigid(baseLocal), spLocal) : M.ident;
      for (var j = 0; j < 16; j++) transforms[i * 16 + j] = mat[j] || 0;
    }
    return true;
  };
  _setMeta(globalThis.XRFrame.prototype.fillPoses, 'fillPoses', 3);

  globalThis.__zwWebXrHandInput = { XRHand: XRHand, XRJointSpace: XRJointSpace, XRJointPose: XRJointPose, createHand: _createHand };

  // DOM Overlays: onbeforexrselect event handler attribute on Window/HTMLElement/SVGElement/Document.
  function _installXrSelectHandler(target, ctor, isGlobal) {
    if (!target) return;
    try {
      if (Object.getOwnPropertyDescriptor(target, 'onbeforexrselect')) return;
      var getFn = _setMeta(function () {
        if (isGlobal) {
          if (this === undefined) return globalThis.__zwOn_beforexrselect !== undefined ? globalThis.__zwOn_beforexrselect : null;
          if (this === globalThis) return this.__zwOn_beforexrselect !== undefined ? this.__zwOn_beforexrselect : null;
          throw new TypeError('Illegal invocation');
        }
        if (this === target || !ctor || !(this instanceof ctor)) throw new TypeError('Illegal invocation');
        return this.__zwOn_beforexrselect !== undefined ? this.__zwOn_beforexrselect : null;
      }, 'get onbeforexrselect', 0);
      var setFn = _setMeta(function (v) {
        if (isGlobal) {
          if (this === undefined || this === globalThis) { globalThis.__zwOn_beforexrselect = typeof v === 'function' ? v : null; return; }
          throw new TypeError('Illegal invocation');
        }
        if (this === target || !ctor || !(this instanceof ctor)) throw new TypeError('Illegal invocation');
        this.__zwOn_beforexrselect = typeof v === 'function' ? v : null;
      }, 'set onbeforexrselect', 1);
      Object.defineProperty(target, 'onbeforexrselect', { get: getFn, set: setFn, enumerable: true, configurable: true });
    } catch (_eBx) {}
  }
  _installXrSelectHandler(globalThis, null, true);
  if (globalThis.Document && globalThis.Document.prototype) _installXrSelectHandler(globalThis.Document.prototype, globalThis.Document, false);
  if (globalThis.HTMLElement && globalThis.HTMLElement.prototype) _installXrSelectHandler(globalThis.HTMLElement.prototype, globalThis.HTMLElement, false);
  if (globalThis.SVGElement && globalThis.SVGElement.prototype) _installXrSelectHandler(globalThis.SVGElement.prototype, globalThis.SVGElement, false);

  // XRSessionInit.handTracking is not exposed as an attribute; input source hand is wired from
  // controller/simulateInputSourceConnection init.hand / pointerOrigin-map extension points.
  X.createHand = _createHand;
})();
