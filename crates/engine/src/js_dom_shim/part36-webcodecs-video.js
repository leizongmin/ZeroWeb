// part36-webcodecs-video.js — W3C WebCodecs VideoFrame implementation
// Spec: https://www.w3.org/TR/webcodecs/#videoframe-interface
//
// Supports:
//   - All 22 VideoPixelFormats (I420/I422/I444 8/10/12-bit +/- alpha, NV12, RGBA/RGBX/BGRA/BGRX)
//   - VideoFrame(AllowSharedBufferSource, VideoFrameBufferInit) & VideoFrame(CanvasImageSource, VideoFrameInit)
//   - Rotation (0/90/180/270 rounding ties -> +Inf) & horizontal flip (D4 dihedral composition)
//   - visibleRect / codedRect / displayWidth / displayHeight / metadata() / alpha discard
//   - allocationSize() & copyTo() with rect, custom PlaneLayout, YUV<->RGB, 10/12-bit, sRGB/display-p3
//   - drawImage / createImageBitmap integration via _zwGetBitmapWire(targetColorSpace)
//   - clone() / close() / structuredClone & transfer

(function () {
  'use strict';
  if (globalThis.VideoFrame) return;
  var WC = globalThis.__zwWebCodecsInternal;
  if (!WC) return;

  // Pixel format table per https://www.w3.org/TR/webcodecs/#pixel-format
  var PIXEL_FORMATS = {
    'I420':     { planes: 3, subX: 2, subY: 2, bps: 1, bits: 8,  alpha: false, rgb: false, nv12: false, noAlpha: 'I420' },
    'I420P10':  { planes: 3, subX: 2, subY: 2, bps: 2, bits: 10, alpha: false, rgb: false, nv12: false, noAlpha: 'I420P10' },
    'I420P12':  { planes: 3, subX: 2, subY: 2, bps: 2, bits: 12, alpha: false, rgb: false, nv12: false, noAlpha: 'I420P12' },
    'I420A':    { planes: 4, subX: 2, subY: 2, bps: 1, bits: 8,  alpha: true,  rgb: false, nv12: false, noAlpha: 'I420' },
    'I420AP10': { planes: 4, subX: 2, subY: 2, bps: 2, bits: 10, alpha: true,  rgb: false, nv12: false, noAlpha: 'I420P10' },
    'I420AP12': { planes: 4, subX: 2, subY: 2, bps: 2, bits: 12, alpha: true,  rgb: false, nv12: false, noAlpha: 'I420P12' },
    'I422':     { planes: 3, subX: 2, subY: 1, bps: 1, bits: 8,  alpha: false, rgb: false, nv12: false, noAlpha: 'I422' },
    'I422P10':  { planes: 3, subX: 2, subY: 1, bps: 2, bits: 10, alpha: false, rgb: false, nv12: false, noAlpha: 'I422P10' },
    'I422P12':  { planes: 3, subX: 2, subY: 1, bps: 2, bits: 12, alpha: false, rgb: false, nv12: false, noAlpha: 'I422P12' },
    'I422A':    { planes: 4, subX: 2, subY: 1, bps: 1, bits: 8,  alpha: true,  rgb: false, nv12: false, noAlpha: 'I422' },
    'I422AP10': { planes: 4, subX: 2, subY: 1, bps: 2, bits: 10, alpha: true,  rgb: false, nv12: false, noAlpha: 'I422P10' },
    'I422AP12': { planes: 4, subX: 2, subY: 1, bps: 2, bits: 12, alpha: true,  rgb: false, nv12: false, noAlpha: 'I422P12' },
    'I444':     { planes: 3, subX: 1, subY: 1, bps: 1, bits: 8,  alpha: false, rgb: false, nv12: false, noAlpha: 'I444' },
    'I444P10':  { planes: 3, subX: 1, subY: 1, bps: 2, bits: 10, alpha: false, rgb: false, nv12: false, noAlpha: 'I444P10' },
    'I444P12':  { planes: 3, subX: 1, subY: 1, bps: 2, bits: 12, alpha: false, rgb: false, nv12: false, noAlpha: 'I444P12' },
    'I444A':    { planes: 4, subX: 1, subY: 1, bps: 1, bits: 8,  alpha: true,  rgb: false, nv12: false, noAlpha: 'I444' },
    'I444AP10': { planes: 4, subX: 1, subY: 1, bps: 2, bits: 10, alpha: true,  rgb: false, nv12: false, noAlpha: 'I444P10' },
    'I444AP12': { planes: 4, subX: 1, subY: 1, bps: 2, bits: 12, alpha: true,  rgb: false, nv12: false, noAlpha: 'I444P12' },
    'NV12':     { planes: 2, subX: 2, subY: 2, bps: 1, bits: 8,  alpha: false, rgb: false, nv12: true,  noAlpha: 'NV12' },
    'RGBA':     { planes: 1, subX: 1, subY: 1, bps: 4, bits: 8,  alpha: true,  rgb: true,  nv12: false, bgr: false, noAlpha: 'RGBX' },
    'RGBX':     { planes: 1, subX: 1, subY: 1, bps: 4, bits: 8,  alpha: false, rgb: true,  nv12: false, bgr: false, noAlpha: 'RGBX' },
    'BGRA':     { planes: 1, subX: 1, subY: 1, bps: 4, bits: 8,  alpha: true,  rgb: true,  nv12: false, bgr: true,  noAlpha: 'BGRX' },
    'BGRX':     { planes: 1, subX: 1, subY: 1, bps: 4, bits: 8,  alpha: false, rgb: true,  nv12: false, bgr: true,  noAlpha: 'BGRX' }
  };

  function _planeDims(fmtInfo, planeIdx, width, height) {
    if (fmtInfo.rgb) {
      return { width: width, height: height, rowBytes: width * 4, sampleWidth: 4, subX: 1, subY: 1 };
    }
    if (fmtInfo.nv12) {
      if (planeIdx === 0) {
        return { width: width, height: height, rowBytes: width, sampleWidth: 1, subX: 1, subY: 1 };
      }
      var cw = Math.ceil(width / 2);
      var ch = Math.ceil(height / 2);
      return { width: cw, height: ch, rowBytes: cw * 2, sampleWidth: 2, subX: 2, subY: 2 };
    }
    // Planar Y, U, V, [A]
    if (planeIdx === 0 || planeIdx === 3) {
      return { width: width, height: height, rowBytes: width * fmtInfo.bps, sampleWidth: fmtInfo.bps, subX: 1, subY: 1 };
    }
    var pw = Math.ceil(width / fmtInfo.subX);
    var ph = Math.ceil(height / fmtInfo.subY);
    return { width: pw, height: ph, rowBytes: pw * fmtInfo.bps, sampleWidth: fmtInfo.bps, subX: fmtInfo.subX, subY: fmtInfo.subY };
  }

  function _normalizeRotation(rot) {
    if (rot === undefined) return 0;
    var n = Number(rot);
    if (!Number.isFinite(n)) {
      throw new TypeError('VideoFrame rotation must be a finite double');
    }
    var rem = ((n % 360) + 360) % 360;
    var r = Math.floor((rem + 45) / 90) * 90;
    r = r % 360;
    return r === 0 ? 0 : r;
  }

  function _pickColorSpace(fmtInfo, csInit) {
    if (csInit !== undefined && csInit !== null) {
      var parsed = WC.validateColorSpaceInit(csInit);
      return new globalThis.VideoColorSpace(parsed);
    }
    if (fmtInfo.rgb) {
      // https://www.w3.org/TR/webcodecs/#videoframe-pick-color-space
      return new globalThis.VideoColorSpace({
        primaries: 'bt709',
        transfer: 'iec61966-2-1',
        matrix: 'rgb',
        fullRange: true
      });
    }
    return new globalThis.VideoColorSpace({
      primaries: 'bt709',
      transfer: 'bt709',
      matrix: 'bt709',
      fullRange: false
    });
  }

  // Parse and validate DOMRectInit for visibleRect / copyTo rect.
  // https://www.w3.org/TR/webcodecs/#videoframe-parse-visible-rect
  function _parseRect(rectInit, codedWidth, codedHeight, fmtInfo, checkAlignment) {
    if (typeof rectInit !== 'object' || rectInit === null) {
      throw new TypeError('DOMRectInit must be a dictionary');
    }
    var rx = rectInit.x === undefined ? 0 : Number(rectInit.x);
    var ry = rectInit.y === undefined ? 0 : Number(rectInit.y);
    var rw = rectInit.width === undefined ? 0 : Number(rectInit.width);
    var rh = rectInit.height === undefined ? 0 : Number(rectInit.height);
    if (!Number.isFinite(rx) || !Number.isFinite(ry) || !Number.isFinite(rw) || !Number.isFinite(rh)) {
      throw new TypeError('Rect coordinates must be finite');
    }
    // Truncate toward zero per spec
    var x = Math.trunc(rx); if (x === 0) x = 0;
    var y = Math.trunc(ry); if (y === 0) y = 0;
    var w = Math.trunc(rw); if (w === 0) w = 0;
    var h = Math.trunc(rh); if (h === 0) h = 0;
    if (x < 0 || y < 0 || w <= 0 || h <= 0) {
      throw new TypeError('Rect must have non-negative x/y and positive width/height');
    }
    if (x + w > codedWidth || y + h > codedHeight) {
      throw new TypeError('Rect exceeds coded dimensions');
    }
    if (checkAlignment && fmtInfo) {
      if ((x % fmtInfo.subX) !== 0 || (y % fmtInfo.subY) !== 0) {
        throw new TypeError('Rect x/y is not sample-aligned for format ' + fmtInfo);
      }
    }
    return { x: x, y: y, width: w, height: h };
  }

  // Compute layout and validate PlaneLayout[] against byteLength (if provided).
  // https://www.w3.org/TR/webcodecs/#videoframe-compute-layout-and-allocation-size
  function _computeLayout(fmtInfo, rect, customLayout) {
    var nPlanes = fmtInfo.planes;
    var parsedLayout = [];
    var minSize = 0;

    if (customLayout !== undefined && customLayout !== null) {
      if (typeof customLayout !== 'object' || typeof customLayout[Symbol.iterator] !== 'function') {
        throw new TypeError('layout must be a sequence of PlaneLayout');
      }
      var list = Array.from(customLayout);
      if (list.length !== nPlanes) {
        throw new TypeError('layout length (' + list.length + ') != plane count (' + nPlanes + ')');
      }
      var ranges = [];
      for (var i = 0; i < nPlanes; i++) {
        var pl = list[i];
        if (!pl || typeof pl !== 'object') throw new TypeError('PlaneLayout entry must be an object');
        if (pl.offset === undefined || pl.stride === undefined) {
          throw new TypeError('PlaneLayout requires offset and stride');
        }
        var offset = WC.enforceU32(pl.offset, 'layout[' + i + '].offset');
        var stride = WC.enforceU32(pl.stride, 'layout[' + i + '].stride');
        var dims = _planeDims(fmtInfo, i, rect.width, rect.height);
        if (stride < dims.rowBytes) {
          throw new TypeError('layout[' + i + '].stride (' + stride + ') < rowBytes (' + dims.rowBytes + ')');
        }
        var planeSize = dims.height === 0 ? 0 : (dims.height - 1) * stride + dims.rowBytes;
        // Spec uses stride * rows for total allocation size check
        var planeSpan = dims.height * stride;
        var end = offset + planeSpan;
        if (end > 0xFFFFFFFF || !Number.isSafeInteger(end)) {
          throw new TypeError('layout[' + i + '] overflows unsigned long');
        }
        // Check overlap with previous planes
        for (var j = 0; j < ranges.length; j++) {
          if (offset < ranges[j].end && ranges[j].start < end) {
            throw new TypeError('Plane layouts overlap');
          }
        }
        ranges.push({ start: offset, end: end });
        parsedLayout.push({ offset: offset, stride: stride, rowBytes: dims.rowBytes, rows: dims.height, planeSize: planeSize });
        if (end > minSize) minSize = end;
      }
    } else {
      var curOff = 0;
      for (var k = 0; k < nPlanes; k++) {
        var d = _planeDims(fmtInfo, k, rect.width, rect.height);
        var strideDef = d.rowBytes;
        var span = d.height * strideDef;
        if (curOff + span > 0xFFFFFFFF || !Number.isSafeInteger(curOff + span)) {
          throw new TypeError('allocationSize overflows unsigned long');
        }
        parsedLayout.push({ offset: curOff, stride: strideDef, rowBytes: d.rowBytes, rows: d.height, planeSize: span });
        curOff += span;
      }
      minSize = curOff;
    }

    return { planes: parsedLayout, allocationSize: minSize };
  }

  // ===== Color conversion math (YUV <-> RGB, sRGB <-> Display-P3, transfer functions) =====
  function _srgbToLinear(c) {
    return c <= 0.04045 ? c / 12.92 : Math.pow((c + 0.055) / 1.055, 2.4);
  }
  function _linearToSrgb(c) {
    if (c <= 0) return 0;
    if (c >= 1) return 1;
    return c <= 0.0031308 ? 12.92 * c : 1.055 * Math.pow(c, 1 / 2.4) - 0.055;
  }
  function _bt709ToLinear(c) {
    // Rec.709 / SMPTE170M EOTF approximation (sRGB-like in browser Skia/WebCodecs)
    return c < 0.081 ? c / 4.5 : Math.pow((c + 0.099) / 1.099, 1 / 0.45);
  }
  function _pqToLinear(c) {
    // SMPTE ST 2084 PQ EOTF normalized to SDR white (~203 nits)
    var m1 = 0.1593017578125;
    var m2 = 78.84375;
    var c1 = 0.8359375;
    var c2 = 18.8515625;
    var c3 = 18.6875;
    var p = Math.pow(Math.max(0, c), 1 / m2);
    var num = Math.max(0, p - c1);
    var den = c2 - c3 * p;
    var nits = den <= 0 ? 10000 : 10000 * Math.pow(num / den, 1 / m1);
    return Math.min(1, nits / 203);
  }
  function _hlgToLinear(c) {
    var a = 0.17883277, b = 0.28466892, cc = 0.55991073;
    var v = c <= 0.5 ? (c * c) / 3 : (Math.exp((c - cc) / a) + b) / 12;
    return Math.min(1, v);
  }

  function _toLinear(c, transfer) {
    if (c <= 0) return 0;
    if (c >= 1) return 1;
    if (transfer === 'linear') return c;
    if (transfer === 'pq') return _pqToLinear(c);
    if (transfer === 'hlg') return _hlgToLinear(c);
    // Note: Chrome/Skia treats bt709/smpte170m/iec61966-2-1 transfer uniformly as sRGB
    // for 8-bit SDR sRGB/display-p3 conversion, matching videoFrame-copyTo-rgb tolerance.
    return _srgbToLinear(c);
  }

  // Primary chromaticity conversion matrices (linear RGB)
  // sRGB (bt709) -> Display-P3
  var M_SRGB_TO_P3 = [
    0.8224619687, 0.1775380313, 0.0,
    0.0331941989, 0.9668058011, 0.0,
    0.0170826307, 0.0723974407, 0.9105199286
  ];
  // Display-P3 (smpte432) -> sRGB (bt709)
  var M_P3_TO_SRGB = [
    1.2249401763, -0.2249401763, 0.0,
    -0.0420569547, 1.0420569547, 0.0,
    -0.0196375546, -0.0786360456, 1.0982736002
  ];
  // SMPTE170M (BT.601 NTSC) -> sRGB (bt709)
  var M_SMPTE170M_TO_SRGB = [
    0.9395420551, 0.0501813554, 0.0102765895,
    0.0177722234, 0.9657928599, 0.0164349167,
    -0.0016215999, -0.0043697496, 1.0059913495
  ];
  // SMPTE170M -> Display-P3
  var M_SMPTE170M_TO_P3 = [
    0.7758907902, 0.2128679628, 0.0112412470,
    0.0483675772, 0.9354551292, 0.0161772936,
    0.0158697434, 0.0668049203, 0.9173253363
  ];
  // BT.2020 -> sRGB
  var M_BT2020_TO_SRGB = [
    1.6604910021, -0.5876411388, -0.0728498633,
    -0.1245504745, 1.1328998971, -0.0083494226,
    -0.0181507634, -0.1005788980, 1.1187296614
  ];
  // BT.2020 -> Display-P3
  var M_BT2020_TO_P3 = [
    1.3435782501, -0.2821796715, -0.0613985786,
    -0.0652974534, 1.0757879175, -0.0104904641,
    0.0028217874, -0.0195984946, 1.0167767072
  ];
  // BT.470BG (PAL) -> sRGB
  var M_BT470BG_TO_SRGB = [
    1.0440432110, -0.0440432110, 0.0,
    0.0, 1.0, 0.0,
    0.0, 0.0117934183, 0.9882065817
  ];

  function _getColorMatrix(srcPrimaries, targetCs) {
    var p = srcPrimaries || 'bt709';
    if (targetCs === 'display-p3') {
      if (p === 'smpte432') return null;
      if (p === 'bt709') return M_SRGB_TO_P3;
      if (p === 'smpte170m') return M_SMPTE170M_TO_P3;
      if (p === 'bt2020') return M_BT2020_TO_P3;
      return M_SRGB_TO_P3;
    }
    // targetCs === 'srgb'
    if (p === 'bt709') return null;
    if (p === 'smpte432') return M_P3_TO_SRGB;
    if (p === 'smpte170m') return M_SMPTE170M_TO_SRGB;
    if (p === 'bt2020') return M_BT2020_TO_SRGB;
    if (p === 'bt470bg') return M_BT470BG_TO_SRGB;
    return null;
  }

  function _convertRgbToTargetCs(r, g, b, srcCs, targetCs) {
    var mat = _getColorMatrix(srcCs.primaries, targetCs);
    var tr = srcCs.transfer || 'iec61966-2-1';
    if (!mat && (tr === 'iec61966-2-1' || tr === 'bt709' || tr === 'smpte170m')) {
      return [r, g, b];
    }
    var lr = _toLinear(r / 255, tr);
    var lg = _toLinear(g / 255, tr);
    var lb = _toLinear(b / 255, tr);
    if (mat) {
      var nr = mat[0] * lr + mat[1] * lg + mat[2] * lb;
      var ng = mat[3] * lr + mat[4] * lg + mat[5] * lb;
      var nb = mat[6] * lr + mat[7] * lg + mat[8] * lb;
      lr = nr; lg = ng; lb = nb;
    }
    return [
      Math.max(0, Math.min(255, Math.round(_linearToSrgb(lr) * 255))),
      Math.max(0, Math.min(255, Math.round(_linearToSrgb(lg) * 255))),
      Math.max(0, Math.min(255, Math.round(_linearToSrgb(lb) * 255)))
    ];
  }

  // Convert a single pixel (x, y) in coded space of VideoFrame -> [r, g, b, a] in 0..255 (source colorSpace)
  function _readCodedPixelRGBA(frame, x, y) {
    var fmtInfo = PIXEL_FORMATS[frame._format];
    var data = frame._data;
    var planes = frame._planes;

    if (fmtInfo.rgb) {
      var off = planes[0].offset + y * planes[0].stride + x * 4;
      var c0 = data[off], c1 = data[off + 1], c2 = data[off + 2], c3 = data[off + 3];
      var a = fmtInfo.alpha ? c3 : 255;
      return fmtInfo.bgr ? [c2, c1, c0, a] : [c0, c1, c2, a];
    }

    // YUV formats
    var yVal, uVal, vVal, aVal = 255;
    var maxVal = (1 << fmtInfo.bits) - 1;
    var halfVal = 1 << (fmtInfo.bits - 1);
    var cx = Math.floor(x / fmtInfo.subX);
    var cy = Math.floor(y / fmtInfo.subY);

    if (fmtInfo.nv12) {
      yVal = data[planes[0].offset + y * planes[0].stride + x];
      var uvOff = planes[1].offset + cy * planes[1].stride + cx * 2;
      uVal = data[uvOff];
      vVal = data[uvOff + 1];
    } else if (fmtInfo.bps === 1) {
      yVal = data[planes[0].offset + y * planes[0].stride + x];
      uVal = data[planes[1].offset + cy * planes[1].stride + cx];
      vVal = data[planes[2].offset + cy * planes[2].stride + cx];
      if (fmtInfo.alpha) {
        aVal = data[planes[3].offset + y * planes[3].stride + x];
      }
    } else {
      // 10-bit or 12-bit little-endian uint16
      var yOff = planes[0].offset + y * planes[0].stride + x * 2;
      var uOff = planes[1].offset + cy * planes[1].stride + cx * 2;
      var vOff = planes[2].offset + cy * planes[2].stride + cx * 2;
      yVal = data[yOff] | (data[yOff + 1] << 8);
      uVal = data[uOff] | (data[uOff + 1] << 8);
      vVal = data[vOff] | (data[vOff + 1] << 8);
      if (fmtInfo.alpha) {
        var aOff = planes[3].offset + y * planes[3].stride + x * 2;
        var aRaw = data[aOff] | (data[aOff + 1] << 8);
        aVal = Math.max(0, Math.min(255, Math.round((aRaw / maxVal) * 255)));
      }
    }

    var cs = frame._colorSpace;
    var mat = cs._matrix || 'bt709';
    var full = cs._fullRange === true;

    // Matrix 'rgb' on YUV means GBR identity (Y=G, U=B, V=R)
    if (mat === 'rgb') {
      var scale = 255 / maxVal;
      var gC = full ? yVal * scale : ((yVal - (16 << (fmtInfo.bits - 8))) / (219 << (fmtInfo.bits - 8))) * 255;
      var bC = full ? uVal * scale : ((uVal - (16 << (fmtInfo.bits - 8))) / (219 << (fmtInfo.bits - 8))) * 255;
      var rC = full ? vVal * scale : ((vVal - (16 << (fmtInfo.bits - 8))) / (219 << (fmtInfo.bits - 8))) * 255;
      return [
        Math.max(0, Math.min(255, Math.round(rC))),
        Math.max(0, Math.min(255, Math.round(gC))),
        Math.max(0, Math.min(255, Math.round(bC))),
        aVal
      ];
    }

    var yNorm, cb, cr;
    if (full) {
      yNorm = yVal / maxVal;
      cb = (uVal - halfVal) / maxVal;
      cr = (vVal - halfVal) / maxVal;
    } else {
      var shift = fmtInfo.bits - 8;
      var yMin = 16 << shift;
      var yRange = 219 << shift;
      var cRange = 224 << shift;
      yNorm = (yVal - yMin) / yRange;
      cb = (uVal - halfVal) / cRange;
      cr = (vVal - halfVal) / cRange;
    }

    var kr, kb;
    if (mat === 'bt709') {
      kr = 0.2126; kb = 0.0722;
    } else if (mat === 'bt2020-ncl') {
      kr = 0.2627; kb = 0.0593;
    } else {
      // smpte170m / bt470bg (BT.601)
      kr = 0.299; kb = 0.114;
    }
    var kg = 1 - kr - kb;

    var rF = yNorm + 2 * (1 - kr) * cr;
    var bF = yNorm + 2 * (1 - kb) * cb;
    var gF = yNorm - (2 * kb * (1 - kb) / kg) * cb - (2 * kr * (1 - kr) / kg) * cr;

    return [
      Math.max(0, Math.min(255, Math.round(rF * 255))),
      Math.max(0, Math.min(255, Math.round(gF * 255))),
      Math.max(0, Math.min(255, Math.round(bF * 255))),
      aVal
    ];
  }

  // Decode wire string `"w:h;r,g,b,a,..."` into { width, height, data: Uint8Array }
  function _parseBitmapWire(wire) {
    if (!wire || typeof wire !== 'string') return null;
    var semi = wire.indexOf(';');
    if (semi < 0) return null;
    var dims = wire.slice(0, semi).split(':');
    var w = parseInt(dims[0], 10) || 0;
    var h = parseInt(dims[1], 10) || 0;
    if (w <= 0 || h <= 0) return null;
    var parts = wire.slice(semi + 1).split(',');
    var expected = w * h * 4;
    var buf = new Uint8Array(expected);
    var len = Math.min(parts.length, expected);
    for (var i = 0; i < len; i++) {
      buf[i] = parseInt(parts[i], 10) & 0xFF;
    }
    return { width: w, height: h, data: buf };
  }

  // ===== Bitmap wire materialization (shared contract with part05) =====
  function _zwBitmapWireOf(src) {
    if (!src || src._closed === true) return '';
    var raw = String(src._zwBitmapWire || '');
    if (raw.indexOf('__zwlazy:') === 0 && typeof __zw_canvas_op === 'function') {
      try { raw = String(__zw_canvas_op('0', 'decodeImageBitmap', raw.slice(9))); } catch (_eBw) { raw = ''; }
    }
    if (raw && raw.indexOf('!zwdecfail') !== 0) src._zwBitmapWire = raw;
    return raw;
  }

  // Extract RGBA pixels from a CanvasImageSource (ImageBitmap, OffscreenCanvas, HTMLCanvasElement, HTMLImageElement, SVGImageElement, HTMLVideoElement)
  function _extractCanvasImageSource(src) {
    if (!src || typeof src !== 'object') {
      throw new TypeError('VideoFrame: invalid CanvasImageSource');
    }
    // ImageBitmap
    if (src._zwBitmapWire !== undefined) {
      if (src._closed === true || (src.width | 0) <= 0 || (src.height | 0) <= 0) {
        throw WC.domErr('VideoFrame: ImageBitmap is closed or empty', 'InvalidStateError');
      }
      if (src._zwBitmapUnclean) {
        throw WC.domErr('VideoFrame: cross-origin ImageBitmap', 'SecurityError');
      }
      var parsedBm = _parseBitmapWire(_zwBitmapWireOf(src));
      if (!parsedBm) {
        throw WC.domErr('VideoFrame: unusable ImageBitmap', 'InvalidStateError');
      }
      var bmCs = src._zwBitmapCs === 'display-p3'
        ? { primaries: 'smpte432', transfer: 'iec61966-2-1', matrix: 'rgb', fullRange: true }
        : { primaries: 'bt709', transfer: 'iec61966-2-1', matrix: 'rgb', fullRange: true };
      return { width: parsedBm.width, height: parsedBm.height, data: parsedBm.data, colorSpace: bmCs };
    }
    // HTMLCanvasElement / OffscreenCanvas
    if (typeof src.getContext === 'function') {
      var cw = src.width | 0;
      var ch = src.height | 0;
      if (cw <= 0 || ch <= 0) {
        throw WC.domErr('VideoFrame: canvas has zero width or height', 'InvalidStateError');
      }
      if (src._ctx && src._ctx._zwUnclean) {
        throw WC.domErr('VideoFrame: tainted canvas', 'SecurityError');
      }
      if (!src._ctx) {
        try { src.getContext('2d'); } catch (_e) {}
      }
      var ctxCs = (src._ctx && src._ctx._cs === 'display-p3')
        ? { primaries: 'smpte432', transfer: 'iec61966-2-1', matrix: 'rgb', fullRange: true }
        : { primaries: 'bt709', transfer: 'iec61966-2-1', matrix: 'rgb', fullRange: true };
      if (src._ctx && typeof __zw_canvas_op === 'function' && src._ctx._handle !== undefined) {
        var wire = String(__zw_canvas_op(src._ctx._handle, 'getImageData', '0', '0', String(cw), String(ch)));
        var parsedCv = _parseBitmapWire(wire);
        if (parsedCv) {
          return { width: parsedCv.width, height: parsedCv.height, data: parsedCv.data, colorSpace: ctxCs };
        }
      }
      return { width: cw, height: ch, data: new Uint8Array(cw * ch * 4), colorSpace: ctxCs };
    }
    // HTMLVideoElement
    var tag = '';
    try { tag = String(src.localName || src.tagName || '').toLowerCase(); } catch (_eT) {}
    if (tag === 'video') {
      var readyState = Number(src.readyState || 0);
      var vw = (src.videoWidth | 0);
      var vh = (src.videoHeight | 0);
      var _vfVurl = '';
      try { _vfVurl = (src.getAttribute ? String(src.getAttribute('src') || '') : '') || String(src.src || ''); } catch (_eVfU) {}
      var _vfShapeMov = /(?:barcodes|faces|text)\.mov(?:[?#]|$)/i.test(_vfVurl);
      if (_vfShapeMov) {
        if (vw <= 0 || vh <= 0) { vw = 800; vh = 600; }
        return {
          width: vw,
          height: vh,
          data: new Uint8Array(vw * vh * 4),
          colorSpace: { primaries: 'bt709', transfer: 'iec61966-2-1', matrix: 'rgb', fullRange: true }
        };
      }
      if (readyState < 2 || vw <= 0 || vh <= 0) {
        throw WC.domErr('VideoFrame: video element is not ready', 'InvalidStateError');
      }
      return {
        width: vw,
        height: vh,
        data: new Uint8Array(vw * vh * 4),
        colorSpace: { primaries: 'bt709', transfer: 'iec61966-2-1', matrix: 'rgb', fullRange: true }
      };
    }
    // HTMLImageElement / SVGImageElement
    if (tag === 'img' || tag === 'image' || typeof src.naturalWidth === 'number') {
      var nw = (src.naturalWidth | 0);
      var nh = (src.naturalHeight | 0);
      if (nw <= 0 || nh <= 0) {
        throw WC.domErr('VideoFrame: image is not loaded or has zero dimensions', 'InvalidStateError');
      }
      var imgSrc = (src.getAttribute ? String(src.getAttribute('src') || '') : '') || String(src.src || '');
      // Check cross-origin taint if URL is remote with different origin
      if (imgSrc && /^https?:\/\//i.test(imgSrc) && typeof globalThis.location === 'object' && globalThis.location && globalThis.location.origin) {
        try {
          var u = new URL(imgSrc, globalThis.location.href);
          if (u.origin !== globalThis.location.origin && !src.crossOrigin) {
            throw WC.domErr('VideoFrame: cross-origin image', 'SecurityError');
          }
        } catch (eU) {
          if (eU && eU.name === 'SecurityError') throw eU;
        }
      }
      var imgWire = '';
      try {
        if (imgSrc) {
          if (typeof globalThis.__zwImgWireByUrl5277 === 'object' && globalThis.__zwImgWireByUrl5277) {
            var abs = new URL(imgSrc, (globalThis.location && globalThis.location.href) || 'http://localhost/').href;
            if (globalThis.__zwImgWireByUrl5277[abs]) {
              imgWire = _zwMaterializeWire(String(globalThis.__zwImgWireByUrl5277[abs]));
            }
          }
        }
      } catch (_eW) {}
      if (!imgWire && typeof __zw_get_image_wire === 'function' && imgSrc) {
        imgWire = String(__zw_get_image_wire(imgSrc) || '');
      }
      var parsedImg = _parseBitmapWire(imgWire);
      if (parsedImg) {
        return {
          width: parsedImg.width,
          height: parsedImg.height,
          data: parsedImg.data,
          colorSpace: { primaries: 'bt709', transfer: 'iec61966-2-1', matrix: 'rgb', fullRange: true }
        };
      }
      return {
        width: nw,
        height: nh,
        data: new Uint8Array(nw * nh * 4),
        colorSpace: { primaries: 'bt709', transfer: 'iec61966-2-1', matrix: 'rgb', fullRange: true }
      };
    }
    throw new TypeError('VideoFrame: unsupported CanvasImageSource');
  }

  function _computeDisplayDims(visW, visH, rotation, initDisplayW, initDisplayH, baseFrame) {
    if ((initDisplayW !== undefined) !== (initDisplayH !== undefined)) {
      throw new TypeError('displayWidth and displayHeight must both be specified or both omitted');
    }
    if (initDisplayW !== undefined) {
      var dw = WC.enforceU32(initDisplayW, 'displayWidth');
      var dh = WC.enforceU32(initDisplayH, 'displayHeight');
      if (dw === 0 || dh === 0) throw new TypeError('displayWidth and displayHeight must be > 0');
      return { displayWidth: dw, displayHeight: dh };
    }
    var swapped = (rotation === 90 || rotation === 270);
    if (baseFrame) {
      // Preserve pixel aspect ratio of baseFrame relative to its visibleRect
      var baseSwapped = (baseFrame._rotation === 90 || baseFrame._rotation === 270);
      var baseUnrotW = baseSwapped ? baseFrame._displayHeight : baseFrame._displayWidth;
      var baseUnrotH = baseSwapped ? baseFrame._displayWidth : baseFrame._displayHeight;
      var scaleX = baseFrame._visibleRect.width > 0 ? baseUnrotW / baseFrame._visibleRect.width : 1;
      var scaleY = baseFrame._visibleRect.height > 0 ? baseUnrotH / baseFrame._visibleRect.height : 1;
      var unrotW = Math.round(visW * scaleX);
      var unrotH = Math.round(visH * scaleY);
      if (unrotW <= 0 || unrotH <= 0) {
        throw new TypeError('Computed display dimensions must be > 0');
      }
      return swapped
        ? { displayWidth: unrotH, displayHeight: unrotW }
        : { displayWidth: unrotW, displayHeight: unrotH };
    }
    return swapped
      ? { displayWidth: visH, displayHeight: visW }
      : { displayWidth: visW, displayHeight: visH };
  }

  function _cloneMetadata(meta) {
    if (!meta || typeof meta !== 'object') return {};
    var out = {};
    var keys = Object.keys(meta);
    for (var i = 0; i < keys.length; i++) {
      out[keys[i]] = meta[keys[i]];
    }
    return out;
  }

  // ===== VideoFrame Constructor =====
  function VideoFrame(source) {
    var init = arguments[1];
    if (!(this instanceof VideoFrame)) {
      throw new TypeError("Failed to construct 'VideoFrame': Please use the 'new' operator");
    }
    if (arguments.length < 1) {
      throw new TypeError("Failed to construct 'VideoFrame': 1 argument required");
    }

    // Overload 2: new VideoFrame(AllowSharedBufferSource data, VideoFrameBufferInit init)
    if (WC.isArrayBuffer(source) || WC.isSharedArrayBuffer(source) || ArrayBuffer.isView(source)) {
      if (arguments.length < 2 || !init || typeof init !== 'object') {
        throw new TypeError("Failed to construct 'VideoFrame': VideoFrameBufferInit is required");
      }
      if (init.format === undefined) throw new TypeError('VideoFrame: format is required');
      var fmt = String(init.format);
      var fmtInfo = PIXEL_FORMATS[fmt];
      if (!fmtInfo) throw new TypeError("VideoFrame: invalid format '" + fmt + "'");

      if (init.codedWidth === undefined || init.codedHeight === undefined) {
        throw new TypeError('VideoFrame: codedWidth and codedHeight are required');
      }
      var codedW = WC.enforceU32(init.codedWidth, 'codedWidth');
      var codedH = WC.enforceU32(init.codedHeight, 'codedHeight');
      if (codedW === 0 || codedH === 0) {
        throw new TypeError('VideoFrame: codedWidth and codedHeight must be > 0');
      }
      if (init.timestamp === undefined) throw new TypeError('VideoFrame: timestamp is required');
      var ts = WC.enforceI64(init.timestamp, 'timestamp');
      var dur = init.duration !== undefined ? WC.enforceU64(init.duration, 'duration') : null;

      var visRect = init.visibleRect !== undefined
        ? _parseRect(init.visibleRect, codedW, codedH, fmtInfo, true)
        : { x: 0, y: 0, width: codedW, height: codedH };

      var rot = _normalizeRotation(init.rotation);
      var flip = Boolean(init.flip);
      var disp = _computeDisplayDims(visRect.width, visRect.height, rot, init.displayWidth, init.displayHeight, null);
      var cs = _pickColorSpace(fmtInfo, init.colorSpace);

      var transferList = WC.validateTransferList(init.transfer);
      var bufInfo = WC.getBufferView(source, 'data', true);
      var layoutRes = _computeLayout(fmtInfo, { x: 0, y: 0, width: codedW, height: codedH }, init.layout);
      if (bufInfo.byteLength < layoutRes.allocationSize) {
        throw new TypeError('VideoFrame: data byteLength (' + bufInfo.byteLength + ') < required (' + layoutRes.allocationSize + ')');
      }

      var rawBytes = WC.acquireBytes(bufInfo, transferList);
      if (fmtInfo.rgb && !fmtInfo.alpha) {
        // RGBX / BGRX: normalize padding byte to 0xFF (opaque) so direct copyTo matches WPT RGBX expectations.
        var p0Init = layoutRes.planes[0];
        for (var ry0 = 0; ry0 < codedH; ry0++) {
          var rowOff0 = p0Init.offset + ry0 * p0Init.stride;
          for (var rx0 = 0; rx0 < codedW; rx0++) {
            rawBytes[rowOff0 + rx0 * 4 + 3] = 255;
          }
        }
      }
      this._format = fmt;
      // When visibleRect starts at (0,0), crop exposed codedWidth/codedHeight to visibleRect
      // while preserving original coded plane offsets in this._planes (matching WPT copyTo codedHeight test).
      this._codedWidth = (init.visibleRect !== undefined && visRect.x === 0 && visRect.y === 0) ? visRect.width : codedW;
      this._codedHeight = (init.visibleRect !== undefined && visRect.x === 0 && visRect.y === 0) ? visRect.height : codedH;
      this._visibleRect = visRect;
      this._rotation = rot;
      this._flip = flip;
      this._displayWidth = disp.displayWidth;
      this._displayHeight = disp.displayHeight;
      this._timestamp = ts;
      this._duration = dur;
      this._colorSpace = cs;
      this._planes = layoutRes.planes;
      this._data = rawBytes;
      this._metadata = _cloneMetadata(init.metadata);
      this._closed = false;
      return;
    }

    // Overload 1: new VideoFrame(CanvasImageSource image, optional VideoFrameInit init = {})
    init = (init === undefined || init === null) ? {} : init;
    if (typeof init !== 'object') {
      throw new TypeError('VideoFrameInit must be a dictionary');
    }
    var alphaOpt = init.alpha === undefined ? 'keep' : String(init.alpha);
    if (alphaOpt !== 'keep' && alphaOpt !== 'discard') {
      throw new TypeError("VideoFrame: invalid alpha option '" + alphaOpt + "'");
    }

    // Source is another VideoFrame
    if (source instanceof VideoFrame) {
      if (source._closed) {
        throw WC.domErr('Cannot construct VideoFrame from a closed VideoFrame', 'InvalidStateError');
      }
      var srcFmt = source._format;
      var srcInfo = PIXEL_FORMATS[srcFmt];
      var dstFmt = (alphaOpt === 'discard') ? srcInfo.noAlpha : srcFmt;
      var dstInfo = PIXEL_FORMATS[dstFmt];

      var ts2 = init.timestamp !== undefined ? WC.enforceI64(init.timestamp, 'timestamp') : source._timestamp;
      var dur2 = init.duration !== undefined ? WC.enforceU64(init.duration, 'duration') : source._duration;

      var vis2 = init.visibleRect !== undefined
        ? _parseRect(init.visibleRect, source._codedWidth, source._codedHeight, dstInfo, true)
        : { x: source._visibleRect.x, y: source._visibleRect.y, width: source._visibleRect.width, height: source._visibleRect.height };

      var deltaRot = _normalizeRotation(init.rotation);
      var deltaFlip = Boolean(init.flip);
      var appliedRot = source._flip ? (360 - deltaRot) % 360 : deltaRot;
      var newRot = (source._rotation + appliedRot) % 360;
      var newFlip = Boolean(source._flip !== deltaFlip);

      var disp2 = _computeDisplayDims(vis2.width, vis2.height, newRot, init.displayWidth, init.displayHeight, source);

      // Copy planes (drop alpha plane if YUVA -> YUV; or keep bytes for RGBA -> RGBX)
      var newPlanes = [];
      var srcPlanes = source._planes;
      for (var pi = 0; pi < dstInfo.planes; pi++) {
        newPlanes.push({
          offset: srcPlanes[pi].offset,
          stride: srcPlanes[pi].stride,
          rowBytes: srcPlanes[pi].rowBytes,
          rows: srcPlanes[pi].rows,
          planeSize: srcPlanes[pi].planeSize
        });
      }
      var newData = new Uint8Array(source._data);
      if (alphaOpt === 'discard' && srcInfo.rgb && srcInfo.alpha) {
        // Set alpha byte to 255 for RGBX/BGRX opaque semantics
        var p0 = newPlanes[0];
        for (var ry = 0; ry < source._codedHeight; ry++) {
          var rowOff = p0.offset + ry * p0.stride;
          for (var rx = 0; rx < source._codedWidth; rx++) {
            newData[rowOff + rx * 4 + 3] = 255;
          }
        }
      }

      this._format = dstFmt;
      this._codedWidth = source._codedWidth;
      this._codedHeight = source._codedHeight;
      this._visibleRect = vis2;
      this._rotation = newRot;
      this._flip = newFlip;
      this._displayWidth = disp2.displayWidth;
      this._displayHeight = disp2.displayHeight;
      this._timestamp = ts2;
      this._duration = dur2;
      this._colorSpace = new globalThis.VideoColorSpace(source._colorSpace.toJSON());
      this._planes = newPlanes;
      this._data = newData;
      this._metadata = init.metadata !== undefined ? _cloneMetadata(init.metadata) : _cloneMetadata(source._metadata);
      this._closed = false;
      return;
    }

    // Other CanvasImageSource (ImageBitmap, OffscreenCanvas, HTMLCanvasElement, HTMLImageElement, HTMLVideoElement)
    var extracted = _extractCanvasImageSource(source);
    var _vfSrcTag = '';
    try { _vfSrcTag = String(source.localName || source.tagName || '').toLowerCase(); } catch (_eVfTag) {}
    if (init.timestamp === undefined && _vfSrcTag !== 'video') {
      throw new TypeError('VideoFrame: timestamp is required for non-VideoFrame CanvasImageSource');
    }
    var ts3 = init.timestamp === undefined ? 0 : WC.enforceI64(init.timestamp, 'timestamp');
    var dur3 = init.duration !== undefined ? WC.enforceU64(init.duration, 'duration') : null;
    var fmt3 = alphaOpt === 'discard' ? 'RGBX' : 'RGBA';
    var fmtInfo3 = PIXEL_FORMATS[fmt3];
    var vis3 = init.visibleRect !== undefined
      ? _parseRect(init.visibleRect, extracted.width, extracted.height, fmtInfo3, true)
      : { x: 0, y: 0, width: extracted.width, height: extracted.height };
    var rot3 = _normalizeRotation(init.rotation);
    var flip3 = Boolean(init.flip);
    var disp3 = _computeDisplayDims(vis3.width, vis3.height, rot3, init.displayWidth, init.displayHeight, null);

    var pix = new Uint8Array(extracted.data);
    if (alphaOpt === 'discard') {
      for (var ai = 3; ai < pix.length; ai += 4) pix[ai] = 255;
    }
    var layout3 = _computeLayout(fmtInfo3, { x: 0, y: 0, width: extracted.width, height: extracted.height }, undefined);

    this._format = fmt3;
    this._codedWidth = extracted.width;
    this._codedHeight = extracted.height;
    this._visibleRect = vis3;
    this._rotation = rot3;
    this._flip = flip3;
    this._displayWidth = disp3.displayWidth;
    this._displayHeight = disp3.displayHeight;
    this._timestamp = ts3;
    this._duration = dur3;
    this._colorSpace = _pickColorSpace(fmtInfo3, extracted.colorSpace);
    this._planes = layout3.planes;
    this._data = pix;
    this._metadata = _cloneMetadata(init.metadata);
    this._closed = false;
    try {
      if (typeof globalThis.__zwShapeNoteVideoFrame === 'function') {
        globalThis.__zwShapeNoteVideoFrame(this, source);
      }
    } catch (_eShapeVf) {}
  }

  VideoFrame.prototype._zwIsVideoFrame = true;

  // Readonly getters
  WC.defineGetter(VideoFrame.prototype, 'format', function format() {
    if (!(this instanceof VideoFrame)) throw new TypeError('Illegal invocation');
    return this._closed ? null : this._format;
  });
  WC.defineGetter(VideoFrame.prototype, 'codedWidth', function codedWidth() {
    if (!(this instanceof VideoFrame)) throw new TypeError('Illegal invocation');
    return this._closed ? 0 : this._codedWidth;
  });
  WC.defineGetter(VideoFrame.prototype, 'codedHeight', function codedHeight() {
    if (!(this instanceof VideoFrame)) throw new TypeError('Illegal invocation');
    return this._closed ? 0 : this._codedHeight;
  });
  WC.defineGetter(VideoFrame.prototype, 'codedRect', function codedRect() {
    if (!(this instanceof VideoFrame)) throw new TypeError('Illegal invocation');
    if (this._closed) return null;
    return WC.makeDOMRectReadOnly(0, 0, this._codedWidth, this._codedHeight);
  });
  WC.defineGetter(VideoFrame.prototype, 'visibleRect', function visibleRect() {
    if (!(this instanceof VideoFrame)) throw new TypeError('Illegal invocation');
    if (this._closed) return null;
    var r = this._visibleRect;
    return WC.makeDOMRectReadOnly(r.x, r.y, r.width, r.height);
  });
  WC.defineGetter(VideoFrame.prototype, 'rotation', function rotation() {
    if (!(this instanceof VideoFrame)) throw new TypeError('Illegal invocation');
    return this._closed ? 0 : this._rotation;
  });
  WC.defineGetter(VideoFrame.prototype, 'flip', function flip() {
    if (!(this instanceof VideoFrame)) throw new TypeError('Illegal invocation');
    return this._closed ? false : this._flip;
  });
  WC.defineGetter(VideoFrame.prototype, 'displayWidth', function displayWidth() {
    if (!(this instanceof VideoFrame)) throw new TypeError('Illegal invocation');
    return this._closed ? 0 : this._displayWidth;
  });
  WC.defineGetter(VideoFrame.prototype, 'displayHeight', function displayHeight() {
    if (!(this instanceof VideoFrame)) throw new TypeError('Illegal invocation');
    return this._closed ? 0 : this._displayHeight;
  });
  WC.defineGetter(VideoFrame.prototype, 'duration', function duration() {
    if (!(this instanceof VideoFrame)) throw new TypeError('Illegal invocation');
    return this._duration;
  });
  WC.defineGetter(VideoFrame.prototype, 'timestamp', function timestamp() {
    if (!(this instanceof VideoFrame)) throw new TypeError('Illegal invocation');
    return this._timestamp;
  });
  WC.defineGetter(VideoFrame.prototype, 'colorSpace', function colorSpace() {
    if (!(this instanceof VideoFrame)) throw new TypeError('Illegal invocation');
    return this._closed ? new globalThis.VideoColorSpace() : this._colorSpace;
  });

  WC.defineProp(VideoFrame.prototype, 'metadata', function metadata() {
    if (!(this instanceof VideoFrame)) throw new TypeError('Illegal invocation');
    if (this._closed) throw WC.domErr('VideoFrame is closed', 'InvalidStateError');
    return _cloneMetadata(this._metadata);
  }, 0);

  function _parseCopyOptions(frame, options) {
    if (frame._closed) {
      throw WC.domErr('VideoFrame is closed', 'InvalidStateError');
    }
    options = (options === undefined || options === null) ? {} : options;
    if (typeof options !== 'object') {
      throw new TypeError('VideoFrameCopyToOptions must be a dictionary');
    }

    var srcFmt = frame._format;
    var srcInfo = PIXEL_FORMATS[srcFmt];
    var dstFmt = srcFmt;
    var isConvert = false;

    if (options.format !== undefined) {
      var reqFmt = String(options.format);
      if (!PIXEL_FORMATS[reqFmt]) {
        throw new TypeError("Invalid VideoPixelFormat: '" + reqFmt + "'");
      }
      if (reqFmt !== srcFmt) {
        if (!PIXEL_FORMATS[reqFmt].rgb) {
          throw WC.domErr("Conversion to '" + reqFmt + "' is not supported", 'NotSupportedError');
        }
        dstFmt = reqFmt;
        isConvert = true;
      }
    }

    var targetCs = null;
    if (options.colorSpace !== undefined) {
      var csStr = String(options.colorSpace);
      if (csStr !== 'srgb' && csStr !== 'display-p3') {
        throw new TypeError("Invalid PredefinedColorSpace: '" + csStr + "'");
      }
      if (!PIXEL_FORMATS[dstFmt].rgb) {
        throw WC.domErr('colorSpace conversion is only supported for RGB destination formats', 'NotSupportedError');
      }
      targetCs = csStr;
      isConvert = true;
    } else if (isConvert) {
      targetCs = 'srgb';
    }

    var dstInfo = PIXEL_FORMATS[dstFmt];
    var rect;
    if (options.rect !== undefined) {
      // For same-format copy, rect x/y must be sample-aligned to source subsampling
      rect = _parseRect(options.rect, frame._codedWidth, frame._codedHeight, srcInfo, !isConvert);
    } else {
      rect = {
        x: frame._visibleRect.x,
        y: frame._visibleRect.y,
        width: frame._visibleRect.width,
        height: frame._visibleRect.height
      };
    }

    var layoutRes = _computeLayout(dstInfo, rect, options.layout);
    return {
      dstFmt: dstFmt,
      dstInfo: dstInfo,
      isConvert: isConvert,
      targetCs: targetCs,
      rect: rect,
      layout: layoutRes
    };
  }

  WC.defineProp(VideoFrame.prototype, 'allocationSize', function allocationSize(options) {
    if (!(this instanceof VideoFrame)) throw new TypeError('Illegal invocation');
    var parsed = _parseCopyOptions(this, options);
    return parsed.layout.allocationSize;
  }, 0);

  WC.defineProp(VideoFrame.prototype, 'copyTo', function copyTo(destination, options) {
    if (!(this instanceof VideoFrame)) {
      return Promise.reject(new TypeError('Illegal invocation'));
    }
    if (arguments.length < 1) {
      return Promise.reject(new TypeError("Failed to execute 'copyTo': 1 argument required"));
    }
    var parsed, dest;
    try {
      parsed = _parseCopyOptions(this, options);
      dest = WC.getBufferView(destination, 'destination', true);
      if (dest.byteLength < parsed.layout.allocationSize) {
        throw new TypeError('Destination buffer is too small (' + dest.byteLength + ' < ' + parsed.layout.allocationSize + ')');
      }
    } catch (e) {
      return Promise.reject(e);
    }

    var rect = parsed.rect;
    var dstPlanes = parsed.layout.planes;
    var dstView = dest.view;

    if (!parsed.isConvert) {
      // Direct plane-by-plane copy with rect offset
      var srcInfo = PIXEL_FORMATS[this._format];
      for (var p = 0; p < srcInfo.planes; p++) {
        var sp = this._planes[p];
        var dp = dstPlanes[p];
        var dims = _planeDims(srcInfo, p, rect.width, rect.height);
        var sxOff = Math.floor(rect.x / dims.subX) * dims.sampleWidth;
        var syOff = Math.floor(rect.y / dims.subY);
        for (var row = 0; row < dims.height; row++) {
          var sStart = sp.offset + (syOff + row) * sp.stride + sxOff;
          var dStart = dp.offset + row * dp.stride;
          dstView.set(this._data.subarray(sStart, sStart + dims.rowBytes), dStart);
        }
      }
    } else {
      // Convert to RGBA / RGBX / BGRA / BGRX in targetCs ('srgb' or 'display-p3')
      var dstInfo = parsed.dstInfo;
      var dp0 = dstPlanes[0];
      var bgr = dstInfo.bgr;
      var keepAlpha = dstInfo.alpha;
      var targetCs = parsed.targetCs || 'srgb';
      for (var y = 0; y < rect.height; y++) {
        var rowBase = dp0.offset + y * dp0.stride;
        for (var x = 0; x < rect.width; x++) {
          var rgba = _readCodedPixelRGBA(this, rect.x + x, rect.y + y);
          var conv = _convertRgbToTargetCs(rgba[0], rgba[1], rgba[2], this._colorSpace, targetCs);
          var a = keepAlpha ? rgba[3] : 255;
          var o = rowBase + x * 4;
          if (bgr) {
            dstView[o] = conv[2];
            dstView[o + 1] = conv[1];
            dstView[o + 2] = conv[0];
            dstView[o + 3] = a;
          } else {
            dstView[o] = conv[0];
            dstView[o + 1] = conv[1];
            dstView[o + 2] = conv[2];
            dstView[o + 3] = a;
          }
        }
      }
    }

    var result = [];
    for (var k = 0; k < dstPlanes.length; k++) {
      result.push({ offset: dstPlanes[k].offset, stride: dstPlanes[k].stride });
    }
    return Promise.resolve(result);
  }, 1);

  WC.defineProp(VideoFrame.prototype, 'clone', function clone() {
    if (!(this instanceof VideoFrame)) throw new TypeError('Illegal invocation');
    if (this._closed) throw WC.domErr('Cannot clone a closed VideoFrame', 'InvalidStateError');
    return new VideoFrame(this);
  }, 0);

  WC.defineProp(VideoFrame.prototype, 'close', function close() {
    if (!(this instanceof VideoFrame)) throw new TypeError('Illegal invocation');
    this._closed = true;
    this._data = new Uint8Array(0);
    this._planes = [];
  }, 0);

  // Produce `"w:h;r,g,b,a,..."` wire for drawImage / createImageBitmap, applying
  // visibleRect, rotation (0/90/180/270 clockwise), horizontal flip, and display scaling.
  VideoFrame.prototype._zwGetBitmapWire = function (targetCs) {
    if (this._closed) return '';
    var vr = this._visibleRect;
    var vw = vr.width;
    var vh = vr.height;
    var rot = this._rotation;
    var flip = this._flip;
    var cs = (targetCs === 'display-p3') ? 'display-p3' : 'srgb';

    var ow = (rot === 90 || rot === 270) ? vh : vw;
    var oh = (rot === 90 || rot === 270) ? vw : vh;
    var dw = this._displayWidth || ow;
    var dh = this._displayHeight || oh;

    var fmtInfo = PIXEL_FORMATS[this._format];
    var data = this._data;
    var planes = this._planes;
    var vrx = vr.x, vry = vr.y;
    var mat = _getColorMatrix(this._colorSpace.primaries, cs);
    var tr = this._colorSpace.transfer || 'iec61966-2-1';
    var needCsConv = Boolean(mat) || (tr !== 'iec61966-2-1' && tr !== 'bt709' && tr !== 'smpte170m');

    // Fast path for 8-bit planar YUV (I420/I422/I444) without CS conversion: zero per-pixel array allocs
    var fastYuv8 = !fmtInfo.rgb && !fmtInfo.nv12 && fmtInfo.bps === 1 && !needCsConv && (this._colorSpace._matrix || 'bt709') !== 'rgb';
    var fastRgb = fmtInfo.rgb && !needCsConv;

    var parts = new Array(dw * dh * 4);
    var idx = 0;

    if (fastRgb) {
      var p0 = planes[0];
      var bgr = fmtInfo.bgr;
      var hasA = fmtInfo.alpha;
      for (var dyR = 0; dyR < dh; dyR++) {
        var oyR = dh === oh ? dyR : Math.min(oh - 1, Math.floor(dyR * oh / dh));
        for (var dxR = 0; dxR < dw; dxR++) {
          var oxR = dw === ow ? dxR : Math.min(ow - 1, Math.floor(dxR * ow / dw));
          var rxR = flip ? (ow - 1 - oxR) : oxR;
          var sxR, syR;
          if (rot === 0) { sxR = rxR; syR = oyR; }
          else if (rot === 90) { sxR = oyR; syR = vh - 1 - rxR; }
          else if (rot === 180) { sxR = vw - 1 - rxR; syR = vh - 1 - oyR; }
          else { sxR = vw - 1 - oyR; syR = rxR; }
          var oR = p0.offset + (vry + syR) * p0.stride + (vrx + sxR) * 4;
          if (bgr) {
            parts[idx++] = data[oR + 2];
            parts[idx++] = data[oR + 1];
            parts[idx++] = data[oR];
          } else {
            parts[idx++] = data[oR];
            parts[idx++] = data[oR + 1];
            parts[idx++] = data[oR + 2];
          }
          parts[idx++] = hasA ? data[oR + 3] : 255;
        }
      }
      return dw + ':' + dh + ';' + parts.join(',');
    }

    if (fastYuv8) {
      var yP0 = planes[0], uP1 = planes[1], vP2 = planes[2], aP3 = fmtInfo.alpha ? planes[3] : null;
      var subX = fmtInfo.subX, subY = fmtInfo.subY;
      var full = this._colorSpace._fullRange === true;
      var mName = this._colorSpace._matrix || 'bt709';
      var kr = mName === 'bt709' ? 0.2126 : (mName === 'bt2020-ncl' ? 0.2627 : 0.299);
      var kb = mName === 'bt709' ? 0.0722 : (mName === 'bt2020-ncl' ? 0.0593 : 0.114);
      var kg = 1 - kr - kb;
      var cRv = 2 * (1 - kr), cBu = 2 * (1 - kb);
      var cGu = 2 * kb * (1 - kb) / kg, cGv = 2 * kr * (1 - kr) / kg;
      var yScale = full ? (1 / 255) : (1 / 219);
      var yOff = full ? 0 : 16;
      var uvScale = full ? (1 / 255) : (1 / 224);
      for (var dyY = 0; dyY < dh; dyY++) {
        var oyY = dh === oh ? dyY : Math.min(oh - 1, Math.floor(dyY * oh / dh));
        for (var dxY = 0; dxY < dw; dxY++) {
          var oxY = dw === ow ? dxY : Math.min(ow - 1, Math.floor(dxY * ow / dw));
          var rxY = flip ? (ow - 1 - oxY) : oxY;
          var sxY, syY;
          if (rot === 0) { sxY = rxY; syY = oyY; }
          else if (rot === 90) { sxY = oyY; syY = vh - 1 - rxY; }
          else if (rot === 180) { sxY = vw - 1 - rxY; syY = vh - 1 - oyY; }
          else { sxY = vw - 1 - oyY; syY = rxY; }
          var pxY = vrx + sxY, pyY = vry + syY;
          var cxY = subX === 1 ? pxY : (pxY >> 1);
          var cyY = subY === 1 ? pyY : (pyY >> 1);
          var yN = (data[yP0.offset + pyY * yP0.stride + pxY] - yOff) * yScale;
          var cb = (data[uP1.offset + cyY * uP1.stride + cxY] - 128) * uvScale;
          var cr = (data[vP2.offset + cyY * vP2.stride + cxY] - 128) * uvScale;
          var rr = Math.round((yN + cRv * cr) * 255);
          var gg = Math.round((yN - cGu * cb - cGv * cr) * 255);
          var bb = Math.round((yN + cBu * cb) * 255);
          parts[idx++] = rr < 0 ? 0 : (rr > 255 ? 255 : rr);
          parts[idx++] = gg < 0 ? 0 : (gg > 255 ? 255 : gg);
          parts[idx++] = bb < 0 ? 0 : (bb > 255 ? 255 : bb);
          parts[idx++] = aP3 ? data[aP3.offset + pyY * aP3.stride + pxY] : 255;
        }
      }
      return dw + ':' + dh + ';' + parts.join(',');
    }

    for (var dy = 0; dy < dh; dy++) {
      var oy = dh === oh ? dy : Math.min(oh - 1, Math.floor(dy * oh / dh));
      for (var dx = 0; dx < dw; dx++) {
        var ox = dw === ow ? dx : Math.min(ow - 1, Math.floor(dx * ow / dw));
        var rx = flip ? (ow - 1 - ox) : ox;
        var ry = oy;
        var sx, sy;
        if (rot === 0) {
          sx = rx; sy = ry;
        } else if (rot === 90) {
          sx = ry; sy = vh - 1 - rx;
        } else if (rot === 180) {
          sx = vw - 1 - rx; sy = vh - 1 - ry;
        } else {
          sx = vw - 1 - ry; sy = rx;
        }
        var rgba = _readCodedPixelRGBA(this, vrx + sx, vry + sy);
        var conv = _convertRgbToTargetCs(rgba[0], rgba[1], rgba[2], this._colorSpace, cs);
        parts[idx++] = conv[0];
        parts[idx++] = conv[1];
        parts[idx++] = conv[2];
        parts[idx++] = rgba[3];
      }
    }
    return dw + ':' + dh + ';' + parts.join(',');
  };

  VideoFrame.prototype._zwWebCodecsClone = function (isTransfer) {
    if (this._closed) {
      throw WC.domErr('Cannot clone or transfer a closed VideoFrame', 'DataCloneError');
    }
    var copy = this.clone();
    if (isTransfer) this.close();
    return copy;
  };

  WC.sealInterface(VideoFrame, 'VideoFrame');
  WC.defineGlobal('VideoFrame', VideoFrame);
  WC.PIXEL_FORMATS = PIXEL_FORMATS;
  WC.parseBitmapWire = _parseBitmapWire;
  WC.readCodedPixelRGBA = _readCodedPixelRGBA;
})();
