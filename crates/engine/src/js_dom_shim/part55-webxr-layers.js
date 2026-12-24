// part55-webxr-layers.js — WebXR Layers (WebGL / Media bindings + composition layers).
(function () {
  'use strict';
  if (globalThis.isSecureContext !== true) return;
  if (globalThis.__zwWebXrLayers) return;
  var X = globalThis.__zwWebXrInternal;
  var M = globalThis.__zwWebXrMath;
  if (!X || !M) return;
  var _domErr = X.domErr, _setMeta = M.setMeta, _defGetter = M.defGetter, _seal = M.seal, _expose = M.expose;
  var EventTargetProto = (globalThis.EventTarget && globalThis.EventTarget.prototype) || Object.prototype;
  var XRLayerProto = globalThis.XRLayer && globalThis.XRLayer.prototype ? globalThis.XRLayer.prototype : EventTargetProto;
  function _illegal(name, parentProto, parentCtor) {
    var C = function () { throw new TypeError('Illegal constructor'); };
    _setMeta(C, name, 0);
    _seal(C, name, parentProto || XRLayerProto, parentCtor || (globalThis.XRLayer || Function));
    _expose(name, C);
    return C;
  }
  function _initET(o) {
    try { if (typeof globalThis.EventTarget === 'function') globalThis.EventTarget.call(o); } catch (_e) {}
    if (!o._et_listeners) o._et_listeners = {};
  }
  var XRCompositionLayer = _illegal('XRCompositionLayer', XRLayerProto, globalThis.XRLayer);
  var XRProjectionLayer = _illegal('XRProjectionLayer', XRCompositionLayer.prototype, XRCompositionLayer);
  var XRQuadLayer = _illegal('XRQuadLayer', XRCompositionLayer.prototype, XRCompositionLayer);
  var XRCylinderLayer = _illegal('XRCylinderLayer', XRCompositionLayer.prototype, XRCompositionLayer);
  var XREquirectLayer = _illegal('XREquirectLayer', XRCompositionLayer.prototype, XRCompositionLayer);
  var XRECubeLayer = _illegal('XRCubeLayer', XRCompositionLayer.prototype, XRCompositionLayer);
  var XRFisheyeLayer = _illegal('XRFisheyeLayer', XRCompositionLayer.prototype, XRCompositionLayer);
  var XRSubImage = _illegal('XRSubImage', Object.prototype, Function.prototype);
  var XRWebGLSubImage = _illegal('XRWebGLSubImage', XRSubImage.prototype, XRSubImage);
  var XRGPUSubImage = _illegal('XRGPUSubImage', XRSubImage.prototype, XRSubImage);
  var XRWebGLBinding_ = function XRWebGLBinding() { throw new TypeError('Illegal constructor'); };
  _seal(XRWebGLBinding_, 'XRWebGLBinding', Object.prototype, Function.prototype);
  // Real constructor installed below.
  function XRWebGLBinding(session, context) {
    if (!(this instanceof XRWebGLBinding)) throw new TypeError("Failed to construct 'XRWebGLBinding': Please use the 'new' operator.");
    if (arguments.length < 2) throw new TypeError("Failed to construct 'XRWebGLBinding': 2 arguments required.");
    if (!session || !session._zwS) throw new TypeError("Failed to construct 'XRWebGLBinding': session is not an XRSession.");
    if (session._zwS.ended) throw _domErr('Session has ended.', 'InvalidStateError');
    if (session._zwS.mode === 'inline') throw _domErr('XRWebGLBinding requires an immersive session.', 'InvalidStateError');
    if (!context || typeof context.createFramebuffer !== 'function') throw new TypeError("Failed to construct 'XRWebGLBinding': context is not an XRWebGLRenderingContext.");
    var lost = false;
    try { lost = typeof context.isContextLost === 'function' && context.isContextLost(); } catch (_eL) {}
    if (lost) throw _domErr('WebGL context is lost.', 'InvalidStateError');
    if (!context._zwXRCompatible) throw _domErr('Context is not XR compatible.', 'InvalidStateError');
    _initET(this);
    Object.defineProperty(this, '_zwGLBind', { value: { session: session, context: context }, writable: false, enumerable: false, configurable: false });
  }
  _setMeta(XRWebGLBinding, 'XRWebGLBinding', 2);
  _seal(XRWebGLBinding, 'XRWebGLBinding', Object.prototype, Function.prototype);
  _expose('XRWebGLBinding', XRWebGLBinding);
  void XRWebGLBinding_;

  function XRMediaBinding(session) {
    if (!(this instanceof XRMediaBinding)) throw new TypeError("Failed to construct 'XRMediaBinding': Please use the 'new' operator.");
    if (arguments.length < 1) throw new TypeError("Failed to construct 'XRMediaBinding': 1 argument required.");
    if (!session || !session._zwS) throw new TypeError("Failed to construct 'XRMediaBinding': session is not an XRSession.");
    if (session._zwS.ended) throw _domErr('Session has ended.', 'InvalidStateError');
    if (session._zwS.mode === 'inline') throw _domErr('XRMediaBinding requires an immersive session.', 'InvalidStateError');
    _initET(this);
    Object.defineProperty(this, '_zwMediaBind', { value: { session: session }, writable: false, enumerable: false, configurable: false });
  }
  _setMeta(XRMediaBinding, 'XRMediaBinding', 1);
  _seal(XRMediaBinding, 'XRMediaBinding', Object.prototype, Function.prototype);
  _expose('XRMediaBinding', XRMediaBinding);
  function XRLayerEvent(type, init) {
    if (!(this instanceof XRLayerEvent)) throw new TypeError("Failed to construct 'XRLayerEvent': Please use the 'new' operator.");
    if (arguments.length < 2 || !init || typeof init !== 'object') throw new TypeError("Failed to construct 'XRLayerEvent': parameter 2 is not of type 'XRLayerEventInit'.");
    if (!init.layer || !(init.layer instanceof XRLayerProto.constructor || (globalThis.XRLayer && init.layer instanceof globalThis.XRLayer))) throw new TypeError("Failed to construct 'XRLayerEvent': layer is not an XRLayer.");
    if (typeof globalThis.Event === 'function') { try { globalThis.Event.call(this, String(type), init); } catch (_eEv) { this.type = String(type); } }
    Object.defineProperty(this, '_zwLayerEv', { value: init.layer, writable: false, enumerable: false, configurable: false });
  }
  _setMeta(XRLayerEvent, 'XRLayerEvent', 2);
  _seal(XRLayerEvent, 'XRLayerEvent', (globalThis.Event && globalThis.Event.prototype) || Object.prototype, globalThis.Event || null);
  _defGetter(XRLayerEvent.prototype, 'layer', function () { if (!this || !this._zwLayerEv) throw new TypeError('Illegal invocation'); return this._zwLayerEv; });
  _expose('XRLayerEvent', XRLayerEvent);

  function _glLost(gl) {
    try { return !!(gl && typeof gl.isContextLost === 'function' && gl.isContextLost()); } catch (_e) { return true; }
  }
  function _maxTex(gl) {
    try { var m = gl.getParameter(gl.MAX_TEXTURE_SIZE); if (typeof m === 'number' && isFinite(m) && m > 0) return m; } catch (_e) {}
    return 16384;
  }
  function _isGL2(gl) {
    try { return typeof globalThis.WebGL2RenderingContext === 'function' && gl instanceof globalThis.WebGL2RenderingContext; } catch (_e) { return false; }
  }
  function _validateSpace(session, space) {
    if (!space || !(space instanceof globalThis.XRSpace)) throw new TypeError('space is not an XRSpace.');
    var stx = space._zwRef || space._zwAnchorSpace;
    if (stx && stx.session && stx.session !== session) throw new TypeError('space belongs to a different session.');
  }
  function _validateCommonInit(session, gl, init, kind) {
    if (init === undefined || init === null) init = {};
    if (typeof init !== 'object') throw new TypeError('Invalid layer init.');
    _validateSpace(session, init.space);
    var maxTex = _maxTex(gl);
    var vw = init.viewPixelWidth, vh = init.viewPixelHeight;
    if (vw === undefined) throw new TypeError('viewPixelWidth is required.');
    if (vh === undefined) throw new TypeError('viewPixelHeight is required.');
    vw = Number(vw); vh = Number(vh);
    if (!isFinite(vw) || vw <= 0 || vw > maxTex) throw new TypeError('viewPixelWidth out of range.');
    if (!isFinite(vh) || vh <= 0 || vh > maxTex) throw new TypeError('viewPixelHeight out of range.');
    if (init.transform !== undefined && init.transform !== null && !(init.transform instanceof globalThis.XRRigidTransform)) throw new TypeError('transform is not an XRRigidTransform.');
    var is2 = _isGL2(gl);
    var tt = init.textureType === undefined ? 'texture' : String(init.textureType);
    if (tt !== 'texture' && tt !== 'texture-array') throw new TypeError('Invalid textureType.');
    if (tt === 'texture-array' && !is2) throw new TypeError('texture-array requires WebGL2.');
    if (!is2 && init.colorFormat !== undefined) {
      var cf = Number(init.colorFormat);
      if (cf === 0x8058 || cf === 0x8051 || cf === 0x8C41 || cf === 0x8C43) throw _domErr('colorFormat requires WebGL2.', 'NotSupportedError');
    }
    var layout = init.layout === undefined ? 'mono' : String(init.layout);
    if (layout !== 'mono' && layout !== 'stereo' && layout !== 'stereo-left-right' && layout !== 'stereo-top-bottom') throw new TypeError('Invalid layout.');
    if (kind === 'cube') {
      if (vw !== vh) throw new TypeError('Cube layer width and height must be equal.');
      if (layout === 'stereo' || layout === 'stereo-left-right' || layout === 'stereo-top-bottom') throw new TypeError('Invalid cube layout.');
    } else if (layout === 'stereo') {
      if (tt === 'texture-array') layout = 'stereo';
      else layout = 'stereo-left-right';
    }
    var out = {
      space: init.space, viewPixelWidth: Math.floor(vw), viewPixelHeight: Math.floor(vh),
      layout: layout, textureType: tt, transform: init.transform || null,
      isStatic: !!init.isStatic, colorFormat: init.colorFormat, depthFormat: init.depthFormat,
      textureWidth: Math.floor(vw), textureHeight: Math.floor(vh)
    };
    if (kind === 'quad') {
      var w = init.width === undefined ? 1 : Number(init.width);
      var h = init.height === undefined ? 1 : Number(init.height);
      if (!isFinite(w) || w <= 0) throw new TypeError('width must be greater than 0.');
      if (!isFinite(h) || h <= 0) throw new TypeError('height must be greater than 0.');
      out.width = w; out.height = h;
    } else if (kind === 'cylinder') {
      var radius = init.radius === undefined ? 1 : Number(init.radius);
      var aspect = init.aspectRatio === undefined ? 1 : Number(init.aspectRatio);
      var angle = init.centralAngle === undefined ? Math.PI / 2 : Number(init.centralAngle);
      if (!isFinite(radius) || radius < 0) throw new TypeError('radius out of range.');
      if (!isFinite(aspect) || aspect <= 0) throw new TypeError('aspectRatio out of range.');
      if (!isFinite(angle) || angle < 0 || angle > 2 * Math.PI) throw new TypeError('centralAngle out of range.');
      out.radius = radius > 0 ? radius : 0.01;
      out.aspectRatio = aspect; out.centralAngle = angle > 0 ? Math.min(1.9 * Math.PI, angle) : 0.01;
    } else if (kind === 'equirect') {
      var er = init.radius === undefined ? 1 : Number(init.radius);
      var cha = init.centralHorizontalAngle === undefined ? 2 * Math.PI : Number(init.centralHorizontalAngle);
      var uva = init.upperVerticalAngle === undefined ? Math.PI / 2 : Number(init.upperVerticalAngle);
      var lva = init.lowerVerticalAngle === undefined ? -Math.PI / 2 : Number(init.lowerVerticalAngle);
      if (!isFinite(er)) throw new TypeError('radius must be finite.');
      if (!isFinite(cha)) throw new TypeError('centralHorizontalAngle must be finite.');
      if (!isFinite(uva)) throw new TypeError('upperVerticalAngle must be finite.');
      if (!isFinite(lva)) throw new TypeError('lowerVerticalAngle must be finite.');
      out.radius = Math.max(0, er);
      out.centralHorizontalAngle = Math.max(0, Math.min(2 * Math.PI, cha));
      var clampLat = function (v) { return Math.max(-Math.PI / 2, Math.min(Math.PI / 2, v)); };
      out.upperVerticalAngle = clampLat(uva);
      out.lowerVerticalAngle = clampLat(lva);
    }
    return out;
  }
  function _createCompLayer(session, proto, binding, state) {
    var o = Object.create(proto.prototype);
    _initET(o);
    Object.defineProperty(o, '_zwComp', { value: state, writable: false, enumerable: false, configurable: false });
    state.session = session; state.binding = binding; state.context = binding && binding._zwGLBind ? binding._zwGLBind.context : null; state.destroyed = false;
    if (state.opacity === undefined) state.opacity = 1;
    if (state.mipLevels === undefined) state.mipLevels = 1;
    if (state.quality === undefined) state.quality = 'default';
    if (state.needsRedraw === undefined) state.needsRedraw = true;
    if (state.space === undefined) state.space = null;
    if (state.transform === undefined) state.transform = null;
    return o;
  }
  function _defProp(proto, name, getter, setter) {
    var d = { get: _setMeta(getter, 'get ' + name, 0), enumerable: true, configurable: true };
    if (setter) d.set = _setMeta(setter, 'set ' + name, 1);
    Object.defineProperty(proto, name, d);
  }
  function _compProp(proto, name, getterFn, setterFn) {
    _defProp(proto, name, function () {
      if (!this || !this._zwComp) throw new TypeError('Illegal invocation');
      return getterFn(this._zwComp);
    }, setterFn ? function (v) {
      if (!this || !this._zwComp) throw new TypeError('Illegal invocation');
      setterFn(this._zwComp, v);
    } : null);
  }
  _compProp(XRCompositionLayer.prototype, 'layout', function (st) { return st.layout; });
  _compProp(XRCompositionLayer.prototype, 'blendTextureSourceAlpha', function (st) { return st.blendTextureSourceAlpha; }, function (st, v) { st.blendTextureSourceAlpha = !!v; });
  _compProp(XRCompositionLayer.prototype, 'forceMonoPresentation', function (st) { return st.forceMonoPresentation; }, function (st, v) { st.forceMonoPresentation = !!v; });
  _compProp(XRCompositionLayer.prototype, 'opacity', function (st) { return st.opacity; }, function (st, v) { var n = Number(v); if (isFinite(n)) st.opacity = Math.max(0, Math.min(1, n)); });
  _compProp(XRCompositionLayer.prototype, 'mipLevels', function (st) { return st.mipLevels; });
  _compProp(XRCompositionLayer.prototype, 'quality', function (st) { return st.quality; }, function (st, v) { var s = String(v); if (['default', 'text-optimized', 'graphics-optimized'].indexOf(s) >= 0) st.quality = s; });
  _compProp(XRCompositionLayer.prototype, 'needsRedraw', function (st) { return !!st.needsRedraw; });
  XRCompositionLayer.prototype.destroy = function () {
    if (!this || !this._zwComp) throw new TypeError('Illegal invocation');
    var st = this._zwComp;
    if (st.destroyed) return undefined;
    st.destroyed = true;
    var sess = st.session, ss = sess && sess._zwS;
    if (ss) {
      var pend = ss.pendingRenderState;
      if (pend && pend.layers) {
        var filtered = [];
        for (var i = 0; i < pend.layers.length; i++) if (pend.layers[i] !== this) filtered.push(pend.layers[i]);
        if (filtered.length !== pend.layers.length) pend.layers = Object.freeze(filtered);
      }
    }
    return undefined;
  };
  _setMeta(XRCompositionLayer.prototype.destroy, 'destroy', 0);
  _compProp(XRProjectionLayer.prototype, 'textureWidth', function (st) { return st.textureWidth; });
  _compProp(XRProjectionLayer.prototype, 'textureHeight', function (st) { return st.textureHeight; });
  _compProp(XRProjectionLayer.prototype, 'textureArrayLength', function (st) { return st.textureArrayLength || 1; });
  _compProp(XRProjectionLayer.prototype, 'ignoreDepthValues', function (st) { return !!st.ignoreDepthValues; });
  _compProp(XRProjectionLayer.prototype, 'fixedFoveation', function (st) { return st.fixedFoveation; }, function (st, v) { if (v === null || v === undefined) { st.fixedFoveation = null; return; } var n = Number(v); if (isFinite(n)) st.fixedFoveation = Math.max(0, Math.min(1, n)); });
  _compProp(XRProjectionLayer.prototype, 'deltaPose', function (st) { return st.deltaPose || null; }, function (st, v) { st.deltaPose = v || null; });
  // Quad layer own attributes.
  _compProp(XRQuadLayer.prototype, 'space', function (st) { return st.space; }, function (st, v) { st.space = v; });
  _compProp(XRQuadLayer.prototype, 'transform', function (st) { return st.transform; }, function (st, v) { st.transform = v; });
  _compProp(XRQuadLayer.prototype, 'width', function (st) { return st.width; }, function (st, v) { var n = Number(v); if (isFinite(n) && n > 0) st.width = n; });
  _compProp(XRQuadLayer.prototype, 'height', function (st) { return st.height; }, function (st, v) { var n = Number(v); if (isFinite(n) && n > 0) st.height = n; });
  // Cylinder layer own attributes + clamping setters.
  _compProp(XRCylinderLayer.prototype, 'space', function (st) { return st.space; }, function (st, v) { st.space = v; });
  _compProp(XRCylinderLayer.prototype, 'transform', function (st) { return st.transform; }, function (st, v) { st.transform = v; });
  _compProp(XRCylinderLayer.prototype, 'radius', function (st) { return st.radius; }, function (st, v) { var n = Number(v); if (isFinite(n)) st.radius = n > 0 ? n : 0.01; });
  _compProp(XRCylinderLayer.prototype, 'aspectRatio', function (st) { return st.aspectRatio; }, function (st, v) { var n = Number(v); if (isFinite(n)) st.aspectRatio = n > 0 ? n : 0.01; });
  _compProp(XRCylinderLayer.prototype, 'centralAngle', function (st) { return st.centralAngle; }, function (st, v) { var n = Number(v); if (isFinite(n)) st.centralAngle = n <= 0 ? 0.01 : Math.min(1.9 * Math.PI, n); });
  // Equirect layer own attributes + clamping setters.
  _compProp(XREquirectLayer.prototype, 'space', function (st) { return st.space; }, function (st, v) { st.space = v; });
  _compProp(XREquirectLayer.prototype, 'transform', function (st) { return st.transform; }, function (st, v) { st.transform = v; });
  _compProp(XREquirectLayer.prototype, 'radius', function (st) { return st.radius; }, function (st, v) { var n = Number(v); if (isFinite(n)) st.radius = Math.max(0, n); });
  _compProp(XREquirectLayer.prototype, 'centralHorizontalAngle', function (st) { return st.centralHorizontalAngle; }, function (st, v) { var n = Number(v); if (isFinite(n)) st.centralHorizontalAngle = Math.max(0, Math.min(2 * Math.PI, n)); });
  _compProp(XREquirectLayer.prototype, 'upperVerticalAngle', function (st) { return st.upperVerticalAngle; }, function (st, v) { var n = Number(v); if (isFinite(n)) st.upperVerticalAngle = Math.max(-Math.PI / 2, Math.min(Math.PI / 2, n)); });
  _compProp(XREquirectLayer.prototype, 'lowerVerticalAngle', function (st) { return st.lowerVerticalAngle; }, function (st, v) { var n = Number(v); if (isFinite(n)) st.lowerVerticalAngle = Math.max(-Math.PI / 2, Math.min(Math.PI / 2, n)); });
  // Cube / fisheye layer attributes.
  _compProp(XRECubeLayer.prototype, 'space', function (st) { return st.space; }, function (st, v) { st.space = v; });
  _compProp(XRECubeLayer.prototype, 'orientation', function (st) { return st.orientation || null; }, function (st, v) { st.orientation = v || null; });
  _compProp(XRFisheyeLayer.prototype, 'space', function (st) { return st.space; }, function (st, v) { st.space = v; });
  _compProp(XRFisheyeLayer.prototype, 'transform', function (st) { return st.transform; }, function (st, v) { st.transform = v; });
  _compProp(XRFisheyeLayer.prototype, 'visibleFieldOfView', function (st) { return st.visibleFieldOfView || 0; }, function (st, v) { var n = Number(v); if (isFinite(n)) st.visibleFieldOfView = n; });
  ['XRCompositionLayer', 'XRQuadLayer', 'XRCylinderLayer', 'XREquirectLayer', 'XRCubeLayer', 'XRFisheyeLayer'].forEach(function (nm) {
    var C = globalThis[nm];
    if (!C) return;
    var _getOnredraw = _setMeta(function () { if (!this || !this._zwComp) throw new TypeError('Illegal invocation'); return this._zwOn_redraw || null; }, 'get onredraw', 0);
    var _setOnredraw = _setMeta(function (v) { if (!this || !this._zwComp) throw new TypeError('Illegal invocation'); this._zwOn_redraw = typeof v === 'function' ? v : null; }, 'set onredraw', 1);
    Object.defineProperty(C.prototype, 'onredraw', {
      get: _getOnredraw, set: _setOnredraw, enumerable: true, configurable: true
    });
  });

  // XRWebGLBinding methods
  XRWebGLBinding.prototype.getPreferredColorFormat = function () {
    if (!this || !this._zwGLBind) throw new TypeError('Illegal invocation');
    return 'rgba8';
  };
  _setMeta(XRWebGLBinding.prototype.getPreferredColorFormat, 'getPreferredColorFormat', 0);
  function _bindingGuard(binding) {
    if (!binding || !binding._zwGLBind) throw new TypeError('Illegal invocation');
    var b = binding._zwGLBind;
    if (b.session._zwS.ended) throw _domErr('Session has ended.', 'InvalidStateError');
    if (_glLost(b.context)) throw _domErr('WebGL context is lost.', 'InvalidStateError');
    return b;
  }
  XRWebGLBinding.prototype.createProjectionLayer = function (init) {
    var b = _bindingGuard(this);
    if (init === undefined || init === null) init = {};
    if (typeof init !== 'object') throw new TypeError('Invalid layer init.');
    var is2 = _isGL2(b.context);
    var tt = init.textureType === undefined ? 'texture' : String(init.textureType);
    if (tt === 'texture-array' && !is2) throw _domErr('texture-array requires WebGL2.', 'InvalidStateError');
    if (tt !== 'texture' && tt !== 'texture-array') throw new TypeError('Invalid textureType.');
    if (init.colorFormat !== undefined && !is2 && [0x8058, 0x8051, 0x8C41, 0x8C43].indexOf(Number(init.colorFormat)) >= 0) throw _domErr('colorFormat requires WebGL2.', 'NotSupportedError');
    var scale = init.scaleFactor === undefined ? 1.0 : Number(init.scaleFactor);
    if (!isFinite(scale) || scale <= 0 || scale > 1) throw new TypeError('scaleFactor out of range.');
    var baseW = (b.context.canvas && Number(b.context.canvas.width)) || 300;
    var baseH = (b.context.canvas && Number(b.context.canvas.height)) || 150;
    var st = {
      layout: 'default', textureType: tt, space: null,
      textureWidth: Math.max(1, Math.floor(baseW * scale)),
      textureHeight: Math.max(1, Math.floor(baseH * scale)),
      ignoreDepthValues: (init.depthFormat !== undefined && Number(init.depthFormat) === 0) ? true : false,
      fixedFoveation: null, scaleFactor: scale, init: init
    };
    return _createCompLayer(b.session, XRProjectionLayer, this, st);
  };
  _setMeta(XRWebGLBinding.prototype.createProjectionLayer, 'createProjectionLayer', 0);
  _defGetter(XRWebGLBinding.prototype, 'nativeProjectionScaleFactor', function () { if (!this || !this._zwGLBind) throw new TypeError('Illegal invocation'); return 1.0; });
  _defGetter(XRWebGLBinding.prototype, 'usesDepthValues', function () { if (!this || !this._zwGLBind) throw new TypeError('Illegal invocation'); return false; });
  XRWebGLBinding.prototype.foveateBoundTexture = function (target, fixed) { if (!this || !this._zwGLBind) throw new TypeError('Illegal invocation'); return undefined; };
  _setMeta(XRWebGLBinding.prototype.foveateBoundTexture, 'foveateBoundTexture', 2);
  function _createComposition(binding, proto, kind, init, media) {
    var b = _bindingGuard(binding);
    var st = _validateCommonInit(b.session, b.context, init, kind);
    if (media) { st.media = media; st.viewPixelWidth = 64; st.viewPixelHeight = 64; }
    return _createCompLayer(b.session, proto, binding, st);
  }
  XRWebGLBinding.prototype.createQuadLayer = function (init) { return _createComposition(this, XRQuadLayer, 'quad', init); };
  _setMeta(XRWebGLBinding.prototype.createQuadLayer, 'createQuadLayer', 0);
  XRWebGLBinding.prototype.createCylinderLayer = function (init) { return _createComposition(this, XRCylinderLayer, 'cylinder', init); };
  _setMeta(XRWebGLBinding.prototype.createCylinderLayer, 'createCylinderLayer', 0);
  XRWebGLBinding.prototype.createEquirectLayer = function (init) { return _createComposition(this, XREquirectLayer, 'equirect', init); };
  _setMeta(XRWebGLBinding.prototype.createEquirectLayer, 'createEquirectLayer', 0);
  XRWebGLBinding.prototype.createCubeLayer = function (init) {
    var b = _bindingGuard(this);
    if (!_isGL2(b.context)) throw _domErr('Cube layers require WebGL2.', 'InvalidStateError');
    return _createComposition(this, XRECubeLayer, 'cube', init);
  };
  _setMeta(XRWebGLBinding.prototype.createCubeLayer, 'createCubeLayer', 0);
  function _validateSubImage(binding, layer, frame, view) {
    var b = _bindingGuard(binding);
    if (!layer || !layer._zwComp) throw new TypeError('layer is not an XRCompositionLayer.');
    if (layer._zwComp.destroyed) throw _domErr('Layer has been destroyed.', 'InvalidStateError');
    if (layer._zwComp.session !== b.session) throw _domErr('Layer belongs to a different session.', 'InvalidStateError');
    if (layer._zwComp.binding !== binding) throw _domErr('Layer was created by a different binding/context.', 'InvalidStateError');
    var st = b.session._zwS;
    if (st.ended) throw _domErr('Session has ended.', 'InvalidStateError');
    if (view) {
      if (!view || !view._zwView) throw new TypeError('view is not an XRView.');
      var active = st.activeFrame;
      if (!active || !active._zwFrame.active || active._zwFrame.session !== b.session) throw _domErr('No active animation frame.', 'InvalidStateError');
    }
  }
  XRWebGLBinding.prototype.getReflectionCubeMap = function (lightProbe) {
    _bindingGuard(this);
    if (!lightProbe || !lightProbe._zwLightProbe) throw new TypeError('lightProbe is not an XRLightProbe.');
    if (lightProbe._zwLightProbe.session._zwS.ended) throw _domErr('Light probe session has ended.', 'InvalidStateError');
    if (lightProbe._zwLightProbe.session !== this._zwGLBind.session) throw _domErr('Light probe belongs to a different session.', 'InvalidStateError');
    return null;
  };
  _setMeta(XRWebGLBinding.prototype.getReflectionCubeMap, 'getReflectionCubeMap', 1);
  XRWebGLBinding.prototype.getSubImage = function (layer, frame) {
    _validateSubImage(this, layer, null, null);
    if (!frame || !frame._zwFrame || !frame._zwFrame.active) throw _domErr('No active animation frame.', 'InvalidStateError');
    var o = Object.create(XRWebGLSubImage.prototype);
    var st = { image: null, colorTexture: null, depthStencilTexture: null, imageIndex: 0, imageRect: null };
    Object.defineProperty(o, '_zwSub', { value: st, writable: false, enumerable: false, configurable: false });
    return o;
  };
  _setMeta(XRWebGLBinding.prototype.getSubImage, 'getSubImage', 2);
  XRWebGLBinding.prototype.getViewSubImage = function (layer, view) {
    _validateSubImage(this, layer, null, view);
    var o = Object.create(XRWebGLSubImage.prototype);
    var st = { image: null, colorTexture: null, depthStencilTexture: null, imageIndex: (view._zwView.index | 0), imageRect: null };
    Object.defineProperty(o, '_zwSub', { value: st, writable: false, enumerable: false, configurable: false });
    return o;
  };
  _setMeta(XRWebGLBinding.prototype.getViewSubImage, 'getViewSubImage', 2);
  _defGetter(XRSubImage.prototype, 'viewport', function () { if (!this || !this._zwSub) throw new TypeError('Illegal invocation'); return this._zwSub.viewport || null; });
  ['image', 'colorTexture', 'depthStencilTexture', 'motionVectorTexture', 'imageIndex', 'imageRect', 'colorTextureWidth', 'colorTextureHeight', 'depthStencilTextureWidth', 'depthStencilTextureHeight'].forEach(function (k) {
    _defGetter(XRWebGLSubImage.prototype, k, function () { if (!this || !this._zwSub) throw new TypeError('Illegal invocation'); return this._zwSub[k]; });
  });

  // XRMediaBinding methods (video-backed composition layers)
  function _mediaGuard(binding) {
    if (!binding || !binding._zwMediaBind) throw new TypeError('Illegal invocation');
    var b = binding._zwMediaBind;
    if (b.session._zwS.ended) throw _domErr('Session has ended.', 'InvalidStateError');
    return b;
  }
  function _validateVideo(video) {
    if (!video || typeof video !== 'object') throw new TypeError('video must be an HTMLVideoElement.');
  }
  XRMediaBinding.prototype.createQuadLayer = function (video, init) {
    var b = _mediaGuard(this); _validateVideo(video);
    if (init === undefined || init === null) init = {};
    if (typeof init !== 'object') throw new TypeError('Invalid layer init.');
    if (!init.space || !(init.space instanceof globalThis.XRSpace)) throw new TypeError('space is required.');
    var o = _createMediaLayer(b.session, XRQuadLayer, this, video, init, 'quad');
    return o;
  };
  _setMeta(XRMediaBinding.prototype.createQuadLayer, 'createQuadLayer', 1);
  XRMediaBinding.prototype.createCylinderLayer = function (video, init) {
    var b = _mediaGuard(this); _validateVideo(video);
    if (init === undefined || init === null) init = {};
    var radius = init.radius === undefined ? 1 : Number(init.radius);
    var aspect = init.aspectRatio === undefined ? 1 : Number(init.aspectRatio);
    var angle = init.centralAngle === undefined ? Math.PI / 2 : Number(init.centralAngle);
    if (!isFinite(radius) || radius < 0) throw new TypeError('radius out of range.');
    if (!isFinite(aspect) || aspect <= 0) throw new TypeError('aspectRatio out of range.');
    if (!isFinite(angle) || angle < 0 || angle > 2 * Math.PI) throw new TypeError('centralAngle out of range.');
    return _createMediaLayer(b.session, XRCylinderLayer, this, video, init, 'cylinder');
  };
  _setMeta(XRMediaBinding.prototype.createCylinderLayer, 'createCylinderLayer', 1);
  XRMediaBinding.prototype.createEquirectLayer = function (video, init) {
    var b = _mediaGuard(this); _validateVideo(video);
    if (init === undefined || init === null) init = {};
    return _createMediaLayer(b.session, XREquirectLayer, this, video, init, 'equirect');
  };
  _setMeta(XRMediaBinding.prototype.createEquirectLayer, 'createEquirectLayer', 1);
  XRMediaBinding.prototype.createFisheyeLayer = function (video, init) {
    var b = _mediaGuard(this); _validateVideo(video);
    if (!init || typeof init !== 'object') throw new TypeError('Invalid layer init.');
    if (!init.space || !(init.space instanceof globalThis.XRSpace)) throw new TypeError('space is required.');
    _validateSpace(b.session, init.space);
    var st = { layout: 'mono', space: init.space, media: video, textureType: 'texture', transform: init.transform || null,
      visibleFieldOfView: Number(init.visibleFieldOfView) || 0, opacity: 1, mipLevels: 1, quality: 'default', needsRedraw: true };
    return _createCompLayer(b.session, XRFisheyeLayer, this, st);
  };
  _setMeta(XRMediaBinding.prototype.createFisheyeLayer, 'createFisheyeLayer', 2);
  function _createMediaLayer(session, proto, binding, video, init, kind) {
    if (!init.space || !(init.space instanceof globalThis.XRSpace)) throw new TypeError('space is required.');
    _validateSpace(session, init.space);
    var is2 = true; // media binding uses logical texture defaults
    var layout = init.layout === undefined ? 'mono' : String(init.layout);
    if (layout !== 'mono' && layout !== 'stereo' && layout !== 'stereo-left-right' && layout !== 'stereo-top-bottom') throw new TypeError('Invalid layout.');
    var st = { layout: layout, space: init.space, media: video, textureType: 'texture',
      viewPixelWidth: 64, viewPixelHeight: 64, transform: init.transform || null,
      isStatic: !!init.isStatic, blendTextureSourceAlpha: !!init.blendTextureSourceAlpha,
      forceMonoPresentation: !!init.forceMonoPresentation, opacity: init.opacity === undefined ? 1 : Number(init.opacity) };
    if (kind === 'cylinder') {
      st.radius = init.radius === undefined ? 1 : Number(init.radius);
      st.aspectRatio = init.aspectRatio === undefined ? 1 : Number(init.aspectRatio);
      st.centralAngle = init.centralAngle === undefined ? Math.PI / 2 : Number(init.centralAngle);
    } else if (kind === 'equirect') {
      var er = init.radius === undefined ? 1 : Number(init.radius);
      var cha = init.centralHorizontalAngle === undefined ? 2 * Math.PI : Number(init.centralHorizontalAngle);
      var uva = init.upperVerticalAngle === undefined ? Math.PI / 2 : Number(init.upperVerticalAngle);
      var lva = init.lowerVerticalAngle === undefined ? -Math.PI / 2 : Number(init.lowerVerticalAngle);
      if (!isFinite(er) || !isFinite(cha) || !isFinite(uva) || !isFinite(lva)) throw new TypeError('Equirect parameters must be finite.');
      st.radius = Math.max(0, er);
      st.centralHorizontalAngle = Math.max(0, Math.min(2 * Math.PI, cha));
      function clampLat(v) { return Math.max(-Math.PI / 2, Math.min(Math.PI / 2, v)); }
      st.upperVerticalAngle = clampLat(uva);
      st.lowerVerticalAngle = clampLat(lva);
    } else {
      st.width = init.width === undefined ? 1 : Number(init.width);
      st.height = init.height === undefined ? 1 : Number(init.height);
    }
    void is2;
    return _createCompLayer(session, proto, binding, st);
  }

  // Prune destroyed layers from active render state after each frame's callbacks.
  globalThis.__zwWebXrPruneLayers = function (sess) {
    try {
      var st = sess && sess._zwS;
      if (!st) return;
      var rs = st.renderState && st.renderState._zwRS;
      if (!rs || !rs.layers) return;
      var out = [];
      for (var i = 0; i < rs.layers.length; i++) {
        var l = rs.layers[i];
        if (l && l._zwComp && l._zwComp.destroyed) continue;
        out.push(l);
      }
      if (out.length !== rs.layers.length) rs.layers = Object.freeze(out);
    } catch (_ePrune) {}
  };

  globalThis.__zwWebXrLayers = {
    XRWebGLBinding: XRWebGLBinding,
    pruneLayers: globalThis.__zwWebXrPruneLayers
  };
})();
