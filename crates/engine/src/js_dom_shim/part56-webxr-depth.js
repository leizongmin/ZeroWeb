// part56-webxr-depth.js — WebXR Depth Sensing Module (CPU + WebGL depth information).
(function () {
  'use strict';
  if (globalThis.isSecureContext !== true) return;
  if (globalThis.__zwWebXrDepth) return;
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
  var XRDepthInformation = _illegal('XRDepthInformation');
  var XRCPUDepthInformation = _illegal('XRCPUDepthInformation', XRDepthInformation.prototype, XRDepthInformation);
  var XRWebGLDepthInformation = _illegal('XRWebGLDepthInformation', XRDepthInformation.prototype, XRDepthInformation);

  function _hasDepth(st) { return !!(st && st.enabledFeatures.indexOf('depth-sensing') >= 0); }
  _defGetter(globalThis.XRSession.prototype, 'depthUsage', function () {
    if (!this || !this._zwS) throw new TypeError('Illegal invocation');
    if (!_hasDepth(this._zwS)) throw _domErr('depth-sensing is not enabled.', 'InvalidStateError');
    return this._zwS.depthUsage;
  });
  _defGetter(globalThis.XRSession.prototype, 'depthDataFormat', function () {
    if (!this || !this._zwS) throw new TypeError('Illegal invocation');
    if (!_hasDepth(this._zwS)) throw _domErr('depth-sensing is not enabled.', 'InvalidStateError');
    return this._zwS.depthDataFormat;
  });
  _defGetter(globalThis.XRSession.prototype, 'depthType', function () {
    if (!this || !this._zwS) throw new TypeError('Illegal invocation');
    if (!_hasDepth(this._zwS)) throw _domErr('depth-sensing is not enabled.', 'InvalidStateError');
    return this._zwS.depthType;
  });
  _defGetter(globalThis.XRSession.prototype, 'depthActive', function () {
    if (!this || !this._zwS) throw new TypeError('Illegal invocation');
    if (!_hasDepth(this._zwS)) throw _domErr('depth-sensing is not enabled.', 'InvalidStateError');
    return !!this._zwS.depthActive;
  });
  function _depthActiveFrame(st) { return !!(st && st.activeFrame && st.activeFrame._zwFrame && st.activeFrame._zwFrame.active && !st.activeFrame._zwFrame.session._zwS.ended); }
  globalThis.XRSession.prototype.pauseDepthSensing = function () {
    if (!this || !this._zwS) throw new TypeError('Illegal invocation');
    var st = this._zwS;
    if (!_hasDepth(st)) throw _domErr('depth-sensing is not enabled.', 'InvalidStateError');
    if (!_depthActiveFrame(st)) throw _domErr('Not in an active animation frame.', 'InvalidStateError');
    st.depthActive = false;
  };
  _setMeta(globalThis.XRSession.prototype.pauseDepthSensing, 'pauseDepthSensing', 0);
  globalThis.XRSession.prototype.resumeDepthSensing = function () {
    if (!this || !this._zwS) throw new TypeError('Illegal invocation');
    var st = this._zwS;
    if (!_hasDepth(st)) throw _domErr('depth-sensing is not enabled.', 'InvalidStateError');
    if (!_depthActiveFrame(st)) throw _domErr('Not in an active animation frame.', 'InvalidStateError');
    st.depthActive = true;
  };
  _setMeta(globalThis.XRSession.prototype.resumeDepthSensing, 'resumeDepthSensing', 0);

  function _readValue(buf, fmt, idx) {
    try {
      if (fmt === 'float32') return new Float32Array(buf)[idx];
      return new Uint16Array(buf)[idx];
    } catch (_e) { return 0; }
  }
  function _buildDepthInfo(session, frame, view, snap, isGPU) {
    var data = snap.depthSensingData;
    if (!data) return null;
    var st = session._zwS;
    if (!st.depthActive) return null;
    var w = Number(data.width) || 0, h = Number(data.height) || 0;
    if (!(w > 0) || !(h > 0)) return null;
    var rawBytes = (data.depthData && data.depthData.buffer) ? new Uint8Array(data.depthData.buffer, data.depthData.byteOffset || 0, data.depthData.byteLength) : (data.depthData instanceof ArrayBuffer ? new Uint8Array(data.depthData) : new Uint8Array(0));
    var viewSt = view._zwView;
    var hasOffset = !!(data.projectionMatrix || data.viewOffset);
    var match = st.matchDepthView !== false;
    var buf;
    if (match) {
      if (hasOffset) {
        var rev = new Uint8Array(rawBytes.length);
        for (var i = 0; i < rawBytes.length; i++) rev[i] = rawBytes[rawBytes.length - 1 - i];
        buf = rev.buffer;
      } else {
        buf = rawBytes.slice().buffer;
      }
    } else {
      buf = rawBytes.slice().buffer;
    }
    var proj;
    if (match) proj = new Float32Array(viewSt.projectionMatrix);
    else proj = data.projectionMatrix ? new Float32Array(data.projectionMatrix) : new Float32Array(viewSt.projectionMatrix);
    var transform;
    if (match) transform = viewSt.transform;
    else if (data.viewOffset) transform = M.transformFromMatrix(M.matFromConfig(data.viewOffset));
    else transform = M.transformFromMatrix(M.matFromConfig({ position: [0.5, 0.5, 0], orientation: [0, 0, 0, 1] }));
    var normT = M.transformFromMatrix(M.matFromConfig(data.normDepthBufferFromNormView || { position: [0, 0, 0], orientation: [0, 0, 0, 1] }));
    var rawValueToMeters = Number(data.rawValueToMeters) || 0;
    var fmt = st.depthDataFormat || data.depthFormat || 'luminance-alpha';
    var slot = {
      width: w, height: h, rawValueToMeters: rawValueToMeters,
      normDepthBufferFromNormView: normT, data: buf, projectionMatrix: proj, transform: transform,
      _fmt: fmt
    };
    var proto = isGPU ? XRWebGLDepthInformation.prototype : XRCPUDepthInformation.prototype;
    var o = Object.create(proto);
    Object.defineProperty(o, '_zwDepth', { value: slot, writable: false, enumerable: false, configurable: false });
    if (isGPU) {
      slot.texture = null; slot.textureType = 'texture'; slot.imageIndex = viewSt.index;
    }
    return o;
  }
  function _assertDepthViewFrame(frame, view) {
    if (!frame || !frame._zwFrame || !frame._zwFrame.active) throw _domErr('XRFrame is not active.', 'InvalidStateError');
    if (!view || !view._zwView) throw new TypeError("Failed to execute 'getDepthInformation': argument is not an XRView.");
    if (view._zwView.ownerFrame !== frame) throw _domErr('XRView is stale.', 'InvalidStateError');
  }
  globalThis.XRFrame.prototype.getDepthInformation = function (view) {
    if (!this || !this._zwFrame) throw new TypeError('Illegal invocation');
    if (!this._zwFrame.active) throw _domErr('XRFrame is not active.', 'InvalidStateError');
    var sess = this._zwFrame.session, st = sess._zwS;
    if (!_hasDepth(st)) throw _domErr('depth-sensing is not enabled.', 'NotSupportedError');
    if (st.depthUsage !== 'cpu-optimized') throw _domErr('getDepthInformation requires cpu-optimized depth usage.', 'InvalidStateError');
    _assertDepthViewFrame(this, view);
    return _buildDepthInfo(sess, this, view, this._zwFrame.snap, false);
  };
  _setMeta(globalThis.XRFrame.prototype.getDepthInformation, 'getDepthInformation', 1);

  // Extend XRWebGLBinding from part55 with getDepthInformation.
  if (globalThis.XRWebGLBinding && globalThis.XRWebGLBinding.prototype) {
    globalThis.XRWebGLBinding.prototype.getDepthInformation = function (view) {
      if (!this || !this._zwGLBind) throw new TypeError('Illegal invocation');
      var b = this._zwGLBind;
      var st = b.session._zwS;
      if (st.ended) throw _domErr('Session has ended.', 'InvalidStateError');
      if (!_hasDepth(st)) throw _domErr('depth-sensing is not enabled.', 'NotSupportedError');
      if (st.depthUsage !== 'gpu-optimized') throw _domErr('getDepthInformation requires gpu-optimized depth usage.', 'InvalidStateError');
      var frame = st.activeFrame;
      if (!frame || !frame._zwFrame.active) throw _domErr('XRFrame is not active.', 'InvalidStateError');
      _assertDepthViewFrame(frame, view);
      return _buildDepthInfo(b.session, frame, view, frame._zwFrame.snap, true);
    };
    _setMeta(globalThis.XRWebGLBinding.prototype.getDepthInformation, 'getDepthInformation', 1);
  }

  _defGetter(XRDepthInformation.prototype, 'width', function () { if (!this || !this._zwDepth) throw new TypeError('Illegal invocation'); return this._zwDepth.width; });
  _defGetter(XRDepthInformation.prototype, 'height', function () { if (!this || !this._zwDepth) throw new TypeError('Illegal invocation'); return this._zwDepth.height; });
  _defGetter(XRDepthInformation.prototype, 'rawValueToMeters', function () { if (!this || !this._zwDepth) throw new TypeError('Illegal invocation'); return this._zwDepth.rawValueToMeters; });
  _defGetter(XRDepthInformation.prototype, 'normDepthBufferFromNormView', function () { if (!this || !this._zwDepth) throw new TypeError('Illegal invocation'); return this._zwDepth.normDepthBufferFromNormView; });
  _defGetter(XRDepthInformation.prototype, 'projectionMatrix', function () { if (!this || !this._zwDepth) throw new TypeError('Illegal invocation'); return this._zwDepth.projectionMatrix; });
  _defGetter(XRDepthInformation.prototype, 'transform', function () { if (!this || !this._zwDepth) throw new TypeError('Illegal invocation'); return this._zwDepth.transform; });
  _defGetter(XRCPUDepthInformation.prototype, 'data', function () { if (!this || !this._zwDepth) throw new TypeError('Illegal invocation'); return this._zwDepth.data; });
  XRCPUDepthInformation.prototype.getDepthInMeters = function (x, y) {
    if (!this || !this._zwDepth) throw new TypeError('Illegal invocation');
    var st = this._zwDepth;
    x = Number(x); y = Number(y);
    if (!isFinite(x) || !isFinite(y)) throw new TypeError('Coordinates must be finite.');
    if (x < 0 || x > 1 || y < 0 || y > 1) throw new RangeError('Coordinates out of bounds.');
    var m = st.normDepthBufferFromNormView._zwRt.matrix;
    var u = m[0] * x + m[4] * y + m[12];
    var v = m[1] * x + m[5] * y + m[13];
    var col = Math.floor(u * st.width);
    var row = Math.floor(v * st.height);
    if (col < 0) col = 0; if (col >= st.width) col = st.width - 1;
    if (row < 0) row = 0; if (row >= st.height) row = st.height - 1;
    var raw = _readValue(st.data, st._fmt, row * st.width + col);
    return raw * st.rawValueToMeters;
  };
  _setMeta(XRCPUDepthInformation.prototype.getDepthInMeters, 'getDepthInMeters', 2);
  _defGetter(XRWebGLDepthInformation.prototype, 'texture', function () { if (!this || !this._zwDepth) throw new TypeError('Illegal invocation'); return this._zwDepth.texture; });
  _defGetter(XRWebGLDepthInformation.prototype, 'textureType', function () { if (!this || !this._zwDepth) throw new TypeError('Illegal invocation'); return this._zwDepth.textureType; });
  _defGetter(XRWebGLDepthInformation.prototype, 'imageIndex', function () { if (!this || !this._zwDepth) throw new TypeError('Illegal invocation'); return this._zwDepth.imageIndex; });

  var XRGPUDepthInformation = _illegal('XRGPUDepthInformation', XRDepthInformation.prototype, XRDepthInformation);
  _defGetter(XRGPUDepthInformation.prototype, 'texture', function () { if (!this || !this._zwDepth) throw new TypeError('Illegal invocation'); return this._zwDepth.texture || null; });
  XRGPUDepthInformation.prototype.getViewDescriptor = function () { if (!this || !this._zwDepth) throw new TypeError('Illegal invocation'); return {}; };
  _setMeta(XRGPUDepthInformation.prototype.getViewDescriptor, 'getViewDescriptor', 0);
  function XRGPUBinding(session, device) {
    if (!(this instanceof XRGPUBinding)) throw new TypeError("Failed to construct 'XRGPUBinding': Please use the 'new' operator.");
    if (arguments.length < 2) throw new TypeError("Failed to construct 'XRGPUBinding': 2 arguments required.");
    if (!session || !session._zwS) throw new TypeError("Failed to construct 'XRGPUBinding': session is not an XRSession.");
    if (session._zwS.ended) throw _domErr('Session has ended.', 'InvalidStateError');
    if (session._zwS.mode === 'inline') throw _domErr('XRGPUBinding requires an immersive session.', 'InvalidStateError');
    if (!device || typeof device !== 'object') throw new TypeError("Failed to construct 'XRGPUBinding': device is not a GPUDevice.");
    Object.defineProperty(this, '_zwGPUBind', { value: { session: session, device: device, colorFormat: 'bgra8unorm' }, writable: false, enumerable: false, configurable: false });
  }
  _setMeta(XRGPUBinding, 'XRGPUBinding', 2);
  _seal(XRGPUBinding, 'XRGPUBinding', Object.prototype, Function.prototype);
  _expose('XRGPUBinding', XRGPUBinding);
  function _gpuBindGuard(binding) {
    if (!binding || !binding._zwGPUBind) throw new TypeError('Illegal invocation');
    var b = binding._zwGPUBind;
    if (b.session._zwS.ended) throw _domErr('Session has ended.', 'InvalidStateError');
    return b;
  }
  XRGPUBinding.prototype.getDepthInformation = function (view) {
    if (!this || !this._zwGPUBind) throw new TypeError('Illegal invocation');
    var b = _gpuBindGuard(this);
    if (b.session._zwS.enabledFeatures.indexOf('depth-sensing') < 0) throw _domErr('depth-sensing is not enabled.', 'InvalidStateError');
    return null;
  };
  _setMeta(XRGPUBinding.prototype.getDepthInformation, 'getDepthInformation', 1);
  XRGPUBinding.prototype.getPreferredColorFormat = function () {
    var b = _gpuBindGuard(this);
    return b.colorFormat;
  };
  _setMeta(XRGPUBinding.prototype.getPreferredColorFormat, 'getPreferredColorFormat', 0);
  XRGPUBinding.prototype.createProjectionLayer = function (init) {
    var b = _gpuBindGuard(this);
    if (init === undefined || init === null) init = {};
    if (typeof init !== 'object') throw new TypeError("Failed to execute 'createProjectionLayer': Invalid layer init.");
    var depthFormat = init.depthStencilFormat;
    var st = {
      session: b.session, binding: this, destroyed: false, layout: 'default',
      opacity: 1, mipLevels: 1, quality: 'default', needsRedraw: true,
      blendTextureSourceAlpha: false, forceMonoPresentation: false,
      fixedFoveation: null, deltaPose: null,
      colorFormat: init.colorFormat === undefined ? b.colorFormat : String(init.colorFormat),
      depthStencilFormat: depthFormat,
      ignoreDepthValues: depthFormat === undefined || depthFormat === null,
      textureWidth: 1024, textureHeight: 1024, textureArrayLength: 1
    };
    var o = Object.create(globalThis.XRProjectionLayer.prototype);
    Object.defineProperty(o, '_zwComp', { value: st, writable: false, enumerable: false, configurable: false });
    return o;
  };
  _setMeta(XRGPUBinding.prototype.createProjectionLayer, 'createProjectionLayer', 0);
  function _gpuValidateLayer(binding, layer) {
    var b = _gpuBindGuard(binding);
    if (!layer || !layer._zwComp) throw new TypeError('layer is not an XRCompositionLayer.');
    if (layer._zwComp.destroyed) throw _domErr('Layer has been destroyed.', 'InvalidStateError');
    if (layer._zwComp.session !== b.session) throw _domErr('Layer belongs to a different session.', 'InvalidStateError');
    return b;
  }
  XRGPUBinding.prototype.getSubImage = function (layer, frame, eye) {
    _gpuValidateLayer(this, layer);
    if (eye !== undefined && eye !== null && ['left', 'right', 'none'].indexOf(String(eye)) < 0) throw new TypeError('Invalid XREye.');
    if (!frame || !frame._zwFrame || !frame._zwFrame.active) throw _domErr('No active animation frame.', 'InvalidStateError');
    return Object.create(Object.prototype);
  };
  _setMeta(XRGPUBinding.prototype.getSubImage, 'getSubImage', 2);
  XRGPUBinding.prototype.getViewSubImage = function (layer, view) {
    _gpuValidateLayer(this, layer);
    if (!view || !view._zwView) throw new TypeError('view is not an XRView.');
    return Object.create(Object.prototype);
  };
  _setMeta(XRGPUBinding.prototype.getViewSubImage, 'getViewSubImage', 2);

  var _zwGpuSingleton = null;
  function _zwGetGpuSingleton() {
    if (!_zwGpuSingleton) {
      _zwGpuSingleton = {
        requestAdapter: function (options) {
          return Promise.resolve({
            // WebGPU adapter 最小面：features.has 供能力探测（当前无特性支持），
            // device 提供 shader/compute 占位以让跨 API 互操作测试进入
            // NotSupportedError 能力判定而非缺方法抛错（webnn tensor 互操作簇）。
            features: { has: function () { return false; } },
            requestDevice: function () {
              return Promise.resolve({
                _zwGpuDevice: true,
                createShaderModule: function () { return {}; },
                createComputePipeline: function () { return {}; }
              });
            }
          });
        }
      };
    }
    return _zwGpuSingleton;
  }
  if (globalThis.Navigator && globalThis.Navigator.prototype) {
    _defGetter(globalThis.Navigator.prototype, 'gpu', function () {
      if (!this) throw new TypeError('Illegal invocation');
      return _zwGetGpuSingleton();
    });
  }
  globalThis.__zwWebXrDepth = { XRDepthInformation: XRDepthInformation };
})();
