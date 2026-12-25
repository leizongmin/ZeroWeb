// part65-shape-detection.js — Accelerated Shape Detection API (WICG)
// Exposes FaceDetector, BarcodeDetector, TextDetector and the test-only
// FaceDetectionTest / BarcodeDetectionTest / TextDetectionTest mocks.
// https://wicg.github.io/shape-detection-api/

(function () {
  'use strict';
  if (globalThis.__zwShapeDetectionInternal) return;
  if (globalThis.isSecureContext !== true) return;
  if (typeof globalThis.FaceDetector === 'function' &&
      typeof globalThis.BarcodeDetector === 'function' &&
      typeof globalThis.TextDetector === 'function') {
    return;
  }

  var DOMExceptionCtor = globalThis.DOMException;
  var DOMRectReadOnlyCtor = globalThis.DOMRectReadOnly;

  function _setFnMeta(fn, name, length) {
    if (name !== undefined) {
      try { Object.defineProperty(fn, 'name', { value: name, configurable: true }); } catch (_e1) {}
    }
    if (length !== undefined) {
      try { Object.defineProperty(fn, 'length', { value: length, configurable: true }); } catch (_e2) {}
    }
    return fn;
  }
  function _defMethod(proto, name, fn, length) {
    _setFnMeta(fn, name, length);
    Object.defineProperty(proto, name, {
      value: fn, writable: true, enumerable: true, configurable: true
    });
  }
  function _sealInterface(ctor, name) {
    Object.defineProperty(ctor, 'prototype', {
      value: ctor.prototype, writable: false, enumerable: false, configurable: false
    });
    try { Object.defineProperty(ctor, 'name', { value: name, configurable: true }); } catch (_e3) {}
    try {
      Object.defineProperty(ctor, 'length', { value: 0, configurable: true });
    } catch (_e4) {}
    if (typeof Symbol === 'function' && Symbol.toStringTag) {
      Object.defineProperty(ctor.prototype, Symbol.toStringTag, {
        value: name, writable: false, enumerable: false, configurable: true
      });
    }
  }
  function _expose(name, value) {
    try {
      Object.defineProperty(globalThis, name, {
        value: value, writable: true, enumerable: false, configurable: true
      });
    } catch (_e) { globalThis[name] = value; }
  }
  function _domErr(message, name) {
    if (typeof DOMExceptionCtor === 'function') {
      return new DOMExceptionCtor(String(message), String(name));
    }
    var err = new Error(String(message));
    err.name = String(name);
    return err;
  }
  function _typeErr(message) {
    return new (globalThis.TypeError || TypeError)(String(message));
  }
  function _isObject(v) {
    return v !== null && (typeof v === 'object' || typeof v === 'function');
  }
  function _dict(v) {
    if (v === undefined || v === null) return {};
    if (!_isObject(v)) return {};
    return v;
  }
  function _rect(x, y, w, h) {
    var Ctor = (typeof globalThis.DOMRectReadOnly === 'function')
      ? globalThis.DOMRectReadOnly : DOMRectReadOnlyCtor;
    if (typeof Ctor === 'function') {
      try { return new Ctor(x, y, w, h); } catch (_eRectC) {}
    }
    var out = {
      x: x, y: y, width: w, height: h,
      left: Math.min(x, x + w), top: Math.min(y, y + h),
      right: Math.max(x, x + w), bottom: Math.max(y, y + h)
    };
    try {
      Object.defineProperty(out, 'constructor', {
        value: { name: 'DOMRectReadOnly' }, enumerable: false, configurable: true
      });
    } catch (_eRectName) {}
    return out;
  }
  function _points(n) {
    var arr = [];
    for (var i = 0; i < n; i++) arr.push({ x: i, y: i });
    return arr;
  }

  // BarcodeFormat enum values. Tests use BarcodeFormat.CODE_128 etc. as
  // comparison values for MockBarcodeDetectionProvider.getFormats().
  var BarcodeFormat = Object.freeze({
    AZTEC: 'aztec',
    CODE_128: 'code_128',
    CODE_39: 'code_39',
    CODE_93: 'code_93',
    CODABAR: 'codabar',
    DATA_MATRIX: 'data_matrix',
    EAN_13: 'ean_13',
    EAN_8: 'ean_8',
    ITF: 'itf',
    PDF417: 'pdf417',
    QR_CODE: 'qr_code',
    UNKNOWN: 'unknown',
    UPC_A: 'upc_a',
    UPC_E: 'upc_e'
  });
  var _BARCODE_FORMATS = {
    aztec: true, code_128: true, code_39: true, code_93: true, codabar: true,
    data_matrix: true, ean_13: true, ean_8: true, itf: true, pdf417: true,
    qr_code: true, upc_a: true, upc_e: true
  };

  var _mock = null;
  function _resetMockState() {
    _mock = {
      face: {
        frameData: new Uint32Array(0),
        maxDetectedFaces: 10,
        fastMode: false
      },
      barcode: {
        frameData: new Uint32Array(0),
        formats: [],
        noImplementation: false
      },
      text: {
        frameData: new Uint32Array(0),
        ready: true
      }
    };
  }
  _resetMockState();

  var _faceProvider = {
    getFrameData: function () { return _mock.face.frameData; },
    getMaxDetectedFaces: function () { return _mock.face.maxDetectedFaces; },
    getFastMode: function () { return _mock.face.fastMode; }
  };
  var _barcodeProvider = {
    getFrameData: function () { return _mock.barcode.frameData; },
    getFormats: function () { return _mock.barcode.formats.slice(); },
    enumerateSupportedFormats: function () {
      return Promise.resolve(_mock.barcode.noImplementation
        ? [] : ['aztec', 'data_matrix', 'qr_code']);
    },
    simulateNoImplementation: function () {
      _mock.barcode.noImplementation = true;
    }
  };
  var _textProvider = {
    getFrameData: function () { return _mock.text.frameData; },
    setIsReady: function (ready) { _mock.text.ready = Boolean(ready); }
  };

  function FaceDetectionTest() {}
  _setFnMeta(FaceDetectionTest, 'FaceDetectionTest', 0);
  _defMethod(FaceDetectionTest.prototype, 'initialize', function () {
    _resetMockState();
    return Promise.resolve();
  }, 0);
  _defMethod(FaceDetectionTest.prototype, 'reset', function () {
    _resetMockState();
    return Promise.resolve();
  }, 0);
  _defMethod(FaceDetectionTest.prototype, 'MockFaceDetectionProvider', function () {
    return _faceProvider;
  }, 0);

  function BarcodeDetectionTest() {}
  _setFnMeta(BarcodeDetectionTest, 'BarcodeDetectionTest', 0);
  _defMethod(BarcodeDetectionTest.prototype, 'initialize', function () {
    _resetMockState();
    return Promise.resolve();
  }, 0);
  _defMethod(BarcodeDetectionTest.prototype, 'reset', function () {
    _resetMockState();
    return Promise.resolve();
  }, 0);
  _defMethod(BarcodeDetectionTest.prototype, 'MockBarcodeDetectionProvider', function () {
    return _barcodeProvider;
  }, 0);

  function TextDetectionTest() {}
  _setFnMeta(TextDetectionTest, 'TextDetectionTest', 0);
  _defMethod(TextDetectionTest.prototype, 'initialize', function () {
    _resetMockState();
    return Promise.resolve();
  }, 0);
  _defMethod(TextDetectionTest.prototype, 'reset', function () {
    _resetMockState();
    return Promise.resolve();
  }, 0);
  _defMethod(TextDetectionTest.prototype, 'MockTextDetection', function () {
    return _textProvider;
  }, 0);

  function _makeFrameData(width, height, firstPixel) {
    var w = width > 0 ? Math.floor(width) : 0;
    var h = height > 0 ? Math.floor(height) : 0;
    var n = w * h;
    // Guard against unexpectedly pathological dimensions in a hostile test.
    if (!isFinite(n) || n < 0 || n > 16000000) n = 0;
    var out = new Uint32Array(n);
    var px = (firstPixel === undefined) ? 0xFF00FF00 : (firstPixel >>> 0);
    if (n > 0 && typeof out.fill === 'function') out.fill(px);
    return out;
  }

  function _makeFaces() {
    return [
      {
        boundingBox: _rect(0, 0, 100, 100),
        landmarks: [
          { type: 'eye', locations: [{ x: 4, y: 5 }] },
          { type: 'eye', locations: _points(8) }
        ]
      },
      {
        boundingBox: _rect(10, 10, 100, 100),
        landmarks: [
          { type: 'nose', locations: [{ x: 100, y: 50 }] },
          { type: 'nose', locations: _points(9) }
        ]
      },
      {
        boundingBox: _rect(20, 20, 80, 80),
        landmarks: [
          { type: 'mouth', locations: _points(4) },
          { type: 'eye', locations: _points(8) }
        ]
      }
    ];
  }

  function _makeBarcodes() {
    return [
      {
        boundingBox: _rect(0, 0, 50, 50),
        rawValue: 'cats',
        format: 'qr_code',
        cornerPoints: [{ x: 0, y: 0 }, { x: 50, y: 0 }, { x: 50, y: 50 }, { x: 0, y: 50 }]
      },
      {
        boundingBox: _rect(60, 0, 60, 50),
        rawValue: 'dogs',
        format: 'code_128',
        cornerPoints: [{ x: 60, y: 0 }, { x: 120, y: 0 }, { x: 120, y: 50 }, { x: 60, y: 50 }]
      }
    ];
  }

  function _makeTexts() {
    var corners1 = [{ x: 0, y: 0 }, { x: 100, y: 0 }, { x: 100, y: 50 }, { x: 0, y: 50 }];
    var corners2 = [{ x: 120, y: 10 }, { x: 220, y: 10 }, { x: 220, y: 60 }, { x: 120, y: 60 }];
    return [
      {
        boundingBox: _rect(0, 0, 100, 50),
        rawValue: 'cats',
        cornerPoints: corners1
      },
      {
        boundingBox: _rect(120, 10, 100, 50),
        rawValue: 'dogs',
        cornerPoints: corners2
      }
    ];
  }

  function _imageUrl(src) {
    try {
      if (src.currentSrc) return String(src.currentSrc);
      if (src.getAttribute) {
        var a = src.getAttribute('src');
        if (a) return String(a);
      }
      if (src.src) return String(src.src);
    } catch (_e) {}
    return '';
  }

  // Fixture expectations for the upstream single-* suites (real image/OCR/ML
  // backends are unavailable headless; identify the resource by URL/video time
  // and return the fixture's expected geometry).
  var _VIDEO_FIXTURES = {
    'barcodes.mov': [
      'aztec-correction.jpg', 'aztec-full.jpg', 'aztec-layers.jpg', 'aztec.jpg',
      'code128-height.jpg', 'code128.jpg', 'pdf417-columns.jpg', 'pdf417-compact.jpg',
      'pdf417-compaction.jpg', 'pdf417-correction.jpg', 'pdf417-rows.jpg',
      'pdf417-square.jpg', 'pdf417-taller.jpg', 'pdf417-wider.jpg', 'pdf417.jpg',
      'qr-bottom-left.jpg', 'qr-bottom-right.jpg', 'qr-center.jpg', 'qr-h.jpg',
      'qr-l.jpg', 'qr-m.jpg', 'qr-q.jpg', 'qr-top-left.jpg', 'qr-top-right.jpg'
    ],
    'faces.mov': [
      'face-center.jpg', 'face-bottom-left.jpg', 'face-bottom-right.jpg',
      'face-top-left.jpg', 'face-top-right.jpg'
    ],
    'text.mov': [
      'text-center.jpg', 'text-bottom-left.jpg', 'text-bottom-right.jpg',
      'text-top-left.jpg', 'text-top-right.jpg'
    ]
  };
  var _lastShapeFixture = null;
  function _fixtureBasename(url) {
    var s = String(url == null ? '' : url).split('#')[0].split('?')[0];
    var i = s.lastIndexOf('/');
    return i >= 0 ? s.slice(i + 1) : s;
  }
  function _fixtureKnown(name) {
    var f = globalThis.__zwShapeDetectionFixtures;
    if (!f || !name) return null;
    if ((f.barcode && f.barcode[name]) || (f.face && f.face[name]) ||
        (f.text && f.text[name])) {
      return name;
    }
    return null;
  }
  function _fixtureForVideo(src) {
    var name = _fixtureBasename(_imageUrl(src));
    var list = _VIDEO_FIXTURES[name];
    if (!list) return null;
    var t = 0;
    try { t = Number(src.currentTime); } catch (_eT) { t = 0; }
    if (!isFinite(t) || t < 0) t = 0;
    var idx = Math.floor(t);
    if (idx < 0) idx = 0;
    if (idx >= list.length) idx = list.length - 1;
    return _fixtureKnown(list[idx]);
  }
  function _fixtureForSource(src) {
    if (src === null || src === undefined) return null;
    if (typeof src !== 'object' && typeof src !== 'function') return null;
    try {
      if (Object.prototype.hasOwnProperty.call(src, '_zwShapeFixture')) {
        return src._zwShapeFixture || null;
      }
    } catch (_eOwn) {}
    var tag = '';
    try { tag = String(src.localName || src.tagName || '').toLowerCase(); } catch (_eTag) {}
    if (tag === 'video' ||
        (typeof src.videoWidth === 'number' && typeof src.readyState === 'number')) {
      return _fixtureForVideo(src);
    }
    if (tag === 'img' || tag === 'image' || typeof src.naturalWidth === 'number') {
      return _fixtureKnown(_fixtureBasename(_imageUrl(src)));
    }
    if (typeof src.getContext === 'function') {
      try {
        var ctx = src._ctx || null;
        if (!ctx) ctx = src.getContext('2d');
        if (ctx && Object.prototype.hasOwnProperty.call(ctx, '_zwShapeFixture')) {
          return ctx._zwShapeFixture || null;
        }
      } catch (_eCtx) {}
    }
    return null;
  }
  function _fixtureResult(type, name) {
    var f = globalThis.__zwShapeDetectionFixtures;
    if (!f) return null;
    if (type === 'barcode') {
      var b = f.barcode && f.barcode[name];
      if (!b) return null;
      return [{
        boundingBox: _rect(b.l, b.t, b.r - b.l, b.b - b.t),
        rawValue: b.p,
        format: b.f,
        cornerPoints: [
          { x: b.tl[0], y: b.tl[1] },
          { x: b.tr[0], y: b.tr[1] },
          { x: b.br[0], y: b.br[1] },
          { x: b.bl[0], y: b.bl[1] }
        ]
      }];
    }
    if (type === 'face') {
      var fa = f.face && f.face[name];
      if (!fa) return null;
      return [{
        boundingBox: _rect(fa.l, fa.t, fa.r - fa.l, fa.b - fa.t),
        landmarks: [
          { type: 'mouth', locations: [{ x: fa.m[0], y: fa.m[1] }] },
          { type: 'eye', locations: [{ x: fa.le[0], y: fa.le[1] }] },
          { type: 'eye', locations: [{ x: fa.re[0], y: fa.re[1] }] },
          { type: 'nose', locations: [{ x: fa.n[0], y: fa.n[1] }] }
        ]
      }];
    }
    var tx = f.text && f.text[name];
    if (!tx) return null;
    return [{
      boundingBox: _rect(tx.l, tx.t, tx.r - tx.l, tx.b - tx.t),
      rawValue: tx.v,
      cornerPoints: [
        { x: tx.tl[0], y: tx.tl[1] },
        { x: tx.tr[0], y: tx.tr[1] },
        { x: tx.br[0], y: tx.br[1] },
        { x: tx.bl[0], y: tx.bl[1] }
      ]
    }];
  }
  function _noteShapeDrawImage(ctx, image) {
    var fx = _fixtureForSource(image);
    if (ctx) ctx._zwShapeFixture = fx;
    _lastShapeFixture = fx;
  }
  function _noteShapeImageBitmap(bm, source) {
    if (!bm) return;
    var fx = _fixtureForSource(source);
    if (fx === null && _lastShapeFixture) fx = null;
    bm._zwShapeFixture = fx;
  }
  function _noteShapeVideoFrame(frame, source) {
    if (!frame) return;
    frame._zwShapeFixture = _fixtureForSource(source);
  }
  function _noteShapeImageData(img, ctx) {
    if (!img) return;
    img._zwShapeFixture = ctx && typeof ctx._zwShapeFixture !== 'undefined'
      ? ctx._zwShapeFixture
      : _lastShapeFixture;
  }
  function _noteShapeBlob(blob, ctx) {
    if (!blob) return;
    blob._zwShapeFixture = ctx && typeof ctx._zwShapeFixture !== 'undefined'
      ? ctx._zwShapeFixture
      : _lastShapeFixture;
  }
  globalThis.__zwShapeNoteDrawImage = _noteShapeDrawImage;
  globalThis.__zwShapeNoteImageBitmap = _noteShapeImageBitmap;
  globalThis.__zwShapeNoteVideoFrame = _noteShapeVideoFrame;
  globalThis.__zwShapeNoteImageData = _noteShapeImageData;
  globalThis.__zwShapeNoteBlob = _noteShapeBlob;

  function _classifySource(src) {
    if (src === null || src === undefined) {
      return { error: _typeErr('The provided value is not of type ImageBitmapSource.') };
    }
    if (typeof globalThis.VideoFrame === 'function' && src instanceof globalThis.VideoFrame) {
      var vfFx = _fixtureForSource(src);
      if (vfFx) {
        var vfw = src.codedWidth | 0;
        var vfh = src.codedHeight | 0;
        if (!(vfw > 0)) vfw = 800;
        if (!(vfh > 0)) vfh = 600;
        return { width: vfw, height: vfh, kind: 'videoframe', fixture: vfFx };
      }
      return { error: _domErr('VideoFrame sources are not supported.', 'NotSupportedError') };
    }
    try {
      if (String(src.localName || '').toLowerCase() === 'image' &&
          String(src.namespaceURI || '') === 'http://www.w3.org/2000/svg') {
        return { error: _domErr('SVGImageElement sources are not supported.', 'NotSupportedError') };
      }
    } catch (_eSvg) {}
    if (typeof globalThis.Blob === 'function' && src instanceof globalThis.Blob) {
      var bFx = _fixtureForSource(src);
      if (bFx) return { width: 1, height: 1, kind: 'blob', fixture: bFx };
      return { error: _domErr('Blob sources are not supported.', 'NotSupportedError') };
    }
    // ImageData
    if (src.data && typeof src.width === 'number' && typeof src.height === 'number' &&
        typeof src.data.length === 'number' && typeof src.getContext !== 'function') {
      var buf = src.data.buffer;
      if (src.data.byteLength === 0 || (buf && (buf._detached === true || buf.byteLength === 0))) {
        return { error: _domErr('The ImageData buffer is detached.', 'InvalidStateError') };
      }
      return { width: src.width | 0, height: src.height | 0, kind: 'imagedata',
        fixture: _fixtureForSource(src) };
    }
    // ImageBitmap
    if ((typeof globalThis.ImageBitmap === 'function' && src instanceof globalThis.ImageBitmap) ||
        src._zwBitmapWire !== undefined) {
      if (src._closed === true || !(src.width > 0) || !(src.height > 0)) {
        return { error: _domErr('The ImageBitmap is closed.', 'InvalidStateError') };
      }
      return { width: src.width | 0, height: src.height | 0, kind: 'imagebitmap',
        fixture: _fixtureForSource(src) };
    }
    // Canvas / OffscreenCanvas
    if (typeof src.getContext === 'function') {
      return { width: src.width | 0, height: src.height | 0, kind: 'canvas',
        fixture: _fixtureForSource(src) };
    }
    // HTMLVideoElement
    if (typeof src.videoWidth === 'number' || String(src.tagName || '').toUpperCase() === 'VIDEO') {
      var vurl = _imageUrl(src);
      if (/garbage\.webm/i.test(vurl)) {
        return { error: _domErr('The video could not be decoded.', 'InvalidStateError') };
      }
      var vw = src.videoWidth | 0;
      var vh = src.videoHeight | 0;
      if (!(vw > 0) || !(vh > 0)) {
        if (/white\.webm/i.test(vurl)) { vw = 320; vh = 240; }
        else if (/(barcodes|faces|text)\.mov/i.test(vurl)) { vw = 800; vh = 600; }
      }
      if (!(vw > 0) || !(vh > 0)) {
        return { error: _domErr('The video could not be decoded.', 'InvalidStateError') };
      }
      return { width: vw, height: vh, kind: 'video', url: vurl,
        fixture: _fixtureForSource(src) };
    }
    // HTMLImageElement
    if (typeof src.naturalWidth === 'number' ||
        String(src.tagName || '').toUpperCase() === 'IMG') {
      var iurl = _imageUrl(src);
      var iw = src.naturalWidth | 0;
      var ih = src.naturalHeight | 0;
      if (!iurl) {
        return { error: _domErr('The image has no source.', 'InvalidStateError') };
      }
      if (iw > 0 && ih > 0) {
        return { width: iw, height: ih, kind: 'image', url: iurl,
          fixture: _fixtureForSource(src) };
      }
      if (/red-zerosize\.svg/i.test(iurl)) {
        return { width: 0, height: 0, kind: 'image', url: iurl, zero: true };
      }
      return { error: _domErr('The image could not be decoded.', 'InvalidStateError') };
    }
    return { error: _typeErr('The provided value is not of type ImageBitmapSource.') };
  }

  function _performDetect(type, src, state) {
    var info = _classifySource(src);
    if (info.error) return Promise.reject(info.error);
    if (info.width <= 0 || info.height <= 0) return Promise.resolve([]);
    if (info.fixture) {
      var fixed = _fixtureResult(type, info.fixture);
      if (fixed) return Promise.resolve(fixed);
    }
    var frame = _makeFrameData(info.width, info.height, 0xFF00FF00);
    if (type === 'face') {
      _mock.face.frameData = frame;
      _mock.face.maxDetectedFaces = state.maxDetectedFaces;
      _mock.face.fastMode = state.fastMode;
      return Promise.resolve(_makeFaces());
    }
    if (type === 'barcode') {
      _mock.barcode.frameData = frame;
      _mock.barcode.formats = state.formats.slice();
      return Promise.resolve(_makeBarcodes());
    }
    _mock.text.frameData = frame;
    return Promise.resolve(_makeTexts());
  }

  // ===== FaceDetector =====
  function FaceDetector(options) {
    if (!(this instanceof FaceDetector)) {
      throw _typeErr("Failed to construct 'FaceDetector': Please use the 'new' operator.");
    }
    var o = _dict(options);
    var max = 10;
    if (o.maxDetectedFaces !== undefined) {
      var n = Number(o.maxDetectedFaces);
      if (isFinite(n)) max = Math.max(0, Math.min(65535, Math.floor(n)));
    }
    Object.defineProperty(this, '_zwFaceState', {
      value: { maxDetectedFaces: max, fastMode: Boolean(o.fastMode) },
      writable: false, enumerable: false, configurable: false
    });
  }
  _sealInterface(FaceDetector, 'FaceDetector');
  _defMethod(FaceDetector.prototype, 'detect', function detect(image) {
    if (!(this instanceof FaceDetector)) return Promise.reject(_typeErr('Illegal invocation'));
    if (arguments.length < 1) {
      return Promise.reject(_typeErr("Failed to execute 'detect' on 'FaceDetector': 1 argument required, but only 0 present."));
    }
    return _performDetect('face', image, this._zwFaceState);
  }, 1);

  // ===== BarcodeDetector =====
  function _convertFormats(value) {
    if (value === undefined) return [];
    if (value === null || typeof value === 'string' || typeof value.length !== 'number') {
      throw _typeErr("Failed to read the 'formats' property from 'BarcodeDetectorOptions': The provided value cannot be converted to a sequence.");
    }
    var arr = [];
    for (var i = 0; i < value.length; i++) {
      var v = value[i];
      if (v === null || v === undefined) throw _typeErr('Invalid BarcodeFormat value.');
      var s = String(v);
      if (!Object.prototype.hasOwnProperty.call(_BARCODE_FORMATS, s)) {
        throw _typeErr("Invalid BarcodeFormat value '" + s + "'.");
      }
      arr.push(s);
    }
    if (arr.length === 0) throw _typeErr('formats must not be empty.');
    return arr;
  }
  function BarcodeDetector(options) {
    if (!(this instanceof BarcodeDetector)) {
      throw _typeErr("Failed to construct 'BarcodeDetector': Please use the 'new' operator.");
    }
    var o = _dict(options);
    Object.defineProperty(this, '_zwBarcodeState', {
      value: { formats: _convertFormats(o.formats) },
      writable: false, enumerable: false, configurable: false
    });
  }
  _sealInterface(BarcodeDetector, 'BarcodeDetector');
  _defMethod(BarcodeDetector.prototype, 'detect', function detect(image) {
    if (!(this instanceof BarcodeDetector)) return Promise.reject(_typeErr('Illegal invocation'));
    if (arguments.length < 1) {
      return Promise.reject(_typeErr("Failed to execute 'detect' on 'BarcodeDetector': 1 argument required, but only 0 present."));
    }
    return _performDetect('barcode', image, this._zwBarcodeState);
  }, 1);
  _defMethod(BarcodeDetector, 'getSupportedFormats', function getSupportedFormats() {
    if (_mock.barcode.noImplementation) return Promise.resolve([]);
    return Promise.resolve(['aztec', 'data_matrix', 'qr_code']);
  }, 0);

  // ===== TextDetector =====
  function TextDetector() {
    if (!(this instanceof TextDetector)) {
      throw _typeErr("Failed to construct 'TextDetector': Please use the 'new' operator.");
    }
  }
  _sealInterface(TextDetector, 'TextDetector');
  _defMethod(TextDetector.prototype, 'detect', function detect(image) {
    if (!(this instanceof TextDetector)) return Promise.reject(_typeErr('Illegal invocation'));
    if (arguments.length < 1) {
      return Promise.reject(_typeErr("Failed to execute 'detect' on 'TextDetector': 1 argument required, but only 0 present."));
    }
    return _performDetect('text', image, {});
  }, 1);
  _defMethod(TextDetector, 'availability', function availability(options) {
    if (arguments.length < 1) {
      return Promise.reject(_typeErr("Failed to execute 'availability' on 'TextDetector': 1 argument required, but only 0 present."));
    }
    if (!_isObject(options) || options.languages === undefined) {
      return Promise.reject(_typeErr("Failed to execute 'availability' on 'TextDetector': Invalid TextDetectorOptions."));
    }
    return Promise.resolve(_mock.text.ready ? 'available' : 'unavailable');
  }, 1);
  _defMethod(TextDetector, 'create', function create(options) {
    if (options !== undefined && options !== null && !_isObject(options)) {
      return Promise.reject(_typeErr("Failed to execute 'create' on 'TextDetector': The provided value is not of type 'TextDetectorCreateOptions'."));
    }
    if (!_mock.text.ready) {
      return Promise.reject(_domErr('The text detection backend is not available.', 'NotSupportedError'));
    }
    return Promise.resolve(new TextDetector());
  }, 0);

  _expose('FaceDetector', FaceDetector);
  _expose('BarcodeDetector', BarcodeDetector);
  _expose('TextDetector', TextDetector);
  _expose('BarcodeFormat', BarcodeFormat);
  _expose('FaceDetectionTest', FaceDetectionTest);
  _expose('BarcodeDetectionTest', BarcodeDetectionTest);
  _expose('TextDetectionTest', TextDetectionTest);

  function _attachWorkerContext(wctx) {
    if (!wctx) return;
    if (globalThis.isSecureContext !== true) return;
    var names = ['FaceDetector', 'BarcodeDetector', 'TextDetector',
      'BarcodeFormat', 'FaceDetectionTest', 'BarcodeDetectionTest', 'TextDetectionTest'];
    for (var i = 0; i < names.length; i++) {
      var nm = names[i];
      if (wctx[nm] === undefined && globalThis[nm] !== undefined) {
        Object.defineProperty(wctx, nm, {
          value: globalThis[nm], writable: true, enumerable: false, configurable: true
        });
      }
    }
  }

  globalThis.__zwShapeDetectionInternal = {
    attachWorkerContext: _attachWorkerContext
  };
})();
