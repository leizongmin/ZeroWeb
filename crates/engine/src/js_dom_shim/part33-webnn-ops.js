// ============================================================================
// part33-webnn-ops.js — W3C WebNN CPU Tensor Execution Engine
// https://www.w3.org/TR/webnn/
// ============================================================================
// Pure typed-array CPU execution engine consumed by part32-webnn.js during
// MLContext.prototype.dispatch(). Supports all W3C WebNN data types
// (float32, float16, int32, uint32, int64, uint64, int8, uint8, int4, uint4)
// and operators (elementwise binary/logical/unary, activations, reductions,
// matmul/gemm, conv2d/convTranspose2d, pooling, normalizations, data movement,
// indexing, quantization, resample2d, GRU/LSTM).
(function () {
  if (typeof globalThis.__zwWebNNExecOp === 'function') return;

  // --- IEEE-754 binary16 helpers (fallback when Float16Array is absent) ---
  var _f32Buf = new ArrayBuffer(4);
  var _f32View = new Float32Array(_f32Buf);
  var _u32View = new Uint32Array(_f32Buf);
  var _hasF16 = typeof Float16Array === 'function';
  var _f16Tmp = _hasF16 ? new Float16Array(1) : null;
  var _u16Tmp = _hasF16 ? new Uint16Array(_f16Tmp.buffer) : null;

  function f16ToNumber(h) {
    if (_hasF16) {
      _u16Tmp[0] = h & 0xFFFF;
      return _f16Tmp[0];
    }
    var s = (h & 0x8000) >> 15;
    var e = (h & 0x7C00) >> 10;
    var f = h & 0x03FF;
    if (e === 0) {
      return (s ? -1 : 1) * Math.pow(2, -14) * (f / 1024);
    }
    if (e === 31) {
      return f ? NaN : (s ? -Infinity : Infinity);
    }
    return (s ? -1 : 1) * Math.pow(2, e - 15) * (1 + f / 1024);
  }

  function numberToF16(v) {
    if (_hasF16) {
      _f16Tmp[0] = v;
      return _u16Tmp[0];
    }
    _f32View[0] = v;
    var x = _u32View[0];
    var sign = (x >> 16) & 0x8000;
    var exp = ((x >> 23) & 0xFF) - 127 + 15;
    var frac = x & 0x007FFFFF;
    if (((x >> 23) & 0xFF) === 0xFF) {
      if (frac !== 0) return sign | 0x7E00 | (frac >> 13);
      return sign | 0x7C00;
    }
    if (exp <= 0) {
      if (exp < -10) return sign;
      frac = (frac | 0x00800000) >> (1 - exp);
      if ((frac & 0x00001000) && ((frac & 0x00000FFF) || (frac & 0x00002000))) {
        frac += 0x00002000;
      }
      return sign | (frac >> 13);
    }
    if (exp >= 31) return sign | 0x7C00;
    var half = sign | (exp << 10) | (frac >> 13);
    var rem = frac & 0x1FFF;
    if (rem > 0x1000 || (rem === 0x1000 && (half & 1))) half += 1;
    return half & 0xFFFF;
  }

  function roundEven(x) {
    if (!Number.isFinite(x) || x === 0) return x;
    var f = Math.floor(x);
    var diff = x - f;
    if (diff > 0.5) return f + 1;
    if (diff < 0.5) return f;
    return (f % 2 === 0) ? f : f + 1;
  }

  // High-precision complementary error function erfc(x): Maclaurin series for
  // |x| <= 2.2 and continued fraction for |x| > 2.2 (accurate to < 1e-15 across
  // all finite x, avoiding cancellation in gelu negative tails).
  function erfc(x) {
    if (Number.isNaN(x)) return NaN;
    if (x === Infinity) return 0;
    if (x === -Infinity) return 2;
    var ax = Math.abs(x);
    if (ax <= 2.2) {
      var s = ax;
      var term = ax;
      var x2 = ax * ax;
      for (var n = 1; n < 45; n++) {
        term = -term * x2 / n;
        var add = term / (2 * n + 1);
        s += add;
        if (Math.abs(add) < 1e-17 * Math.abs(s)) break;
      }
      var e = s * (2.0 / Math.sqrt(Math.PI));
      return x < 0 ? (1.0 + e) : (1.0 - e);
    }
    if (ax > 26.6) return x < 0 ? 2.0 : 0.0;
    var cf = 0.0;
    for (var n = 80; n >= 1; n--) {
      cf = (0.5 * n) / (ax + cf);
    }
    var res = Math.exp(-ax * ax) / (Math.sqrt(Math.PI) * (ax + cf));
    return x < 0 ? (2.0 - res) : res;
  }

  function erf(x) {
    if (Number.isNaN(x)) return NaN;
    if (x === Infinity) return 1;
    if (x === -Infinity) return -1;
    if (Math.abs(x) <= 2.2) return 1.0 - erfc(x);
    return x < 0 ? -(1.0 - erfc(-x)) : (1.0 - erfc(x));
  }

  function sizeOfShape(shape) {
    var n = 1;
    for (var i = 0; i < shape.length; i++) n *= shape[i];
    return n;
  }

  function byteLengthFor(dtype, shape) {
    var count = sizeOfShape(shape);
    if (dtype === 'int4' || dtype === 'uint4') return Math.ceil(count / 2);
    if (dtype === 'int8' || dtype === 'uint8') return count;
    if (dtype === 'float16') return count * 2;
    if (dtype === 'float32' || dtype === 'int32' || dtype === 'uint32') return count * 4;
    if (dtype === 'int64' || dtype === 'uint64') return count * 8;
    return count * 4;
  }

  function isBigIntType(dtype) {
    return dtype === 'int64' || dtype === 'uint64';
  }

  function isIntType(dtype) {
    return dtype === 'int32' || dtype === 'uint32' || dtype === 'int64' ||
      dtype === 'uint64' || dtype === 'int8' || dtype === 'uint8' ||
      dtype === 'int4' || dtype === 'uint4';
  }

  function isFloatType(dtype) {
    return dtype === 'float32' || dtype === 'float16';
  }

  // Wrap/decode an ArrayBuffer into a JS value array (Number or BigInt) for math
  function decodeBuffer(dtype, buf, count) {
    var out = new Array(count);
    if (dtype === 'float32') {
      var v = new Float32Array(buf, 0, count);
      for (var i = 0; i < count; i++) out[i] = v[i];
    } else if (dtype === 'float16') {
      var u16 = new Uint16Array(buf, 0, count);
      for (var i = 0; i < count; i++) out[i] = f16ToNumber(u16[i]);
    } else if (dtype === 'int32') {
      var i32 = new Int32Array(buf, 0, count);
      for (var i = 0; i < count; i++) out[i] = i32[i];
    } else if (dtype === 'uint32') {
      var u32 = new Uint32Array(buf, 0, count);
      for (var i = 0; i < count; i++) out[i] = u32[i];
    } else if (dtype === 'int8') {
      var i8 = new Int8Array(buf, 0, count);
      for (var i = 0; i < count; i++) out[i] = i8[i];
    } else if (dtype === 'uint8') {
      var u8 = new Uint8Array(buf, 0, count);
      for (var i = 0; i < count; i++) out[i] = u8[i];
    } else if (dtype === 'int64') {
      var b64 = new BigInt64Array(buf, 0, count);
      for (var i = 0; i < count; i++) out[i] = b64[i];
    } else if (dtype === 'uint64') {
      var bu64 = new BigUint64Array(buf, 0, count);
      for (var i = 0; i < count; i++) out[i] = bu64[i];
    } else if (dtype === 'int4' || dtype === 'uint4') {
      var bytes = new Uint8Array(buf);
      var signed = dtype === 'int4';
      for (var i = 0; i < count; i++) {
        var b = bytes[i >> 1];
        var nib = (i & 1) ? ((b >> 4) & 0xF) : (b & 0xF);
        if (signed && (nib & 0x8)) nib -= 16;
        out[i] = nib;
      }
    }
    return out;
  }

  function clampInt(v, lo, hi) {
    if (Number.isNaN(v)) return 0;
    var t = Math.trunc(v);
    if (t < lo) return lo;
    if (t > hi) return hi;
    return t;
  }

  function encodeBuffer(dtype, vals, count) {
    var bl = byteLengthFor(dtype, [count]);
    var buf = new ArrayBuffer(bl);
    if (dtype === 'float32') {
      var v = new Float32Array(buf);
      for (var i = 0; i < count; i++) v[i] = typeof vals[i] === 'bigint' ? Number(vals[i]) : vals[i];
    } else if (dtype === 'float16') {
      var u16 = new Uint16Array(buf);
      for (var i = 0; i < count; i++) u16[i] = numberToF16(typeof vals[i] === 'bigint' ? Number(vals[i]) : vals[i]);
    } else if (dtype === 'int32') {
      var i32 = new Int32Array(buf);
      for (var i = 0; i < count; i++) {
        var x = vals[i];
        i32[i] = typeof x === 'bigint' ? Number(BigInt.asIntN(32, x)) : (x | 0);
      }
    } else if (dtype === 'uint32') {
      var u32 = new Uint32Array(buf);
      for (var i = 0; i < count; i++) {
        var x = vals[i];
        u32[i] = typeof x === 'bigint' ? Number(BigInt.asUintN(32, x)) : (x >>> 0);
      }
    } else if (dtype === 'int8') {
      var i8 = new Int8Array(buf);
      for (var i = 0; i < count; i++) {
        var x = vals[i];
        i8[i] = typeof x === 'bigint' ? Number(BigInt.asIntN(8, x)) : x;
      }
    } else if (dtype === 'uint8') {
      var u8 = new Uint8Array(buf);
      for (var i = 0; i < count; i++) {
        var x = vals[i];
        u8[i] = typeof x === 'bigint' ? Number(BigInt.asUintN(8, x)) : x;
      }
    } else if (dtype === 'int64') {
      var b64 = new BigInt64Array(buf);
      for (var i = 0; i < count; i++) {
        var x = vals[i];
        if (typeof x === 'bigint') b64[i] = BigInt.asIntN(64, x);
        else if (!Number.isFinite(x)) b64[i] = 0n;
        else b64[i] = BigInt.asIntN(64, BigInt(Math.trunc(x)));
      }
    } else if (dtype === 'uint64') {
      var bu64 = new BigUint64Array(buf);
      for (var i = 0; i < count; i++) {
        var x = vals[i];
        if (typeof x === 'bigint') bu64[i] = BigInt.asUintN(64, x);
        else if (!Number.isFinite(x)) bu64[i] = 0n;
        else bu64[i] = BigInt.asUintN(64, BigInt(Math.trunc(x)));
      }
    } else if (dtype === 'int4' || dtype === 'uint4') {
      var bytes = new Uint8Array(buf);
      for (var i = 0; i < count; i++) {
        var x = vals[i];
        var n = (typeof x === 'bigint' ? Number(x) : (x | 0)) & 0xF;
        if (i & 1) bytes[i >> 1] |= (n << 4);
        else bytes[i >> 1] = n;
      }
    }
    return buf;
  }

  function computeStrides(shape) {
    var r = shape.length;
    var s = new Array(r);
    var acc = 1;
    for (var i = r - 1; i >= 0; i--) {
      s[i] = acc;
      acc *= shape[i];
    }
    return s;
  }

  function broadcastStrides(inShape, outShape) {
    var outRank = outShape.length;
    var inRank = inShape.length;
    var inStrides = computeStrides(inShape);
    var res = new Array(outRank);
    var pad = outRank - inRank;
    for (var i = 0; i < outRank; i++) {
      if (i < pad) res[i] = 0;
      else {
        var dim = inShape[i - pad];
        res[i] = dim === 1 ? 0 : inStrides[i - pad];
      }
    }
    return res;
  }

  function flatToCoords(flat, strides, coords) {
    var rem = flat;
    for (var i = 0; i < strides.length; i++) {
      var st = strides[i];
      if (st > 0) {
        coords[i] = (rem / st) | 0;
        rem = rem % st;
      } else {
        coords[i] = 0;
      }
    }
  }

  function dotCoords(coords, strides) {
    var idx = 0;
    for (var i = 0; i < coords.length; i++) idx += coords[i] * strides[i];
    return idx;
  }

  function toNum(v) {
    return typeof v === 'bigint' ? Number(v) : v;
  }

  function castSingleValue(val, srcType, dstType) {
    if (srcType === dstType) return val;
    var n = typeof val === 'bigint' ? Number(val) : val;
    if (dstType === 'float32') return Math.fround(n);
    if (dstType === 'float16') return f16ToNumber(numberToF16(n));
    if (dstType === 'int64') {
      if (typeof val === 'bigint') return BigInt.asIntN(64, val);
      if (Number.isNaN(n)) return 0n;
      if (n >= 9223372036854775808) return 9223372036854775807n;
      if (n <= -9223372036854775808) return -9223372036854775808n;
      return BigInt(Math.trunc(n));
    }
    if (dstType === 'uint64') {
      if (typeof val === 'bigint') return BigInt.asUintN(64, val);
      if (Number.isNaN(n) || n <= 0) return 0n;
      if (n >= 18446744073709551616) return 18446744073709551615n;
      return BigInt(Math.trunc(n));
    }
    if (dstType === 'int32') {
      if (typeof val === 'bigint') return Number(BigInt.asIntN(32, val));
      if (Number.isNaN(n)) return 0;
      return clampInt(n, -2147483648, 2147483647);
    }
    if (dstType === 'uint32') {
      if (typeof val === 'bigint') return Number(BigInt.asUintN(32, val));
      if (Number.isNaN(n)) return 0;
      return clampInt(n, 0, 4294967295);
    }
    if (dstType === 'int8') {
      if (typeof val === 'bigint') return Number(BigInt.asIntN(8, val));
      if (Number.isNaN(n)) return 0;
      return clampInt(n, -128, 127);
    }
    if (dstType === 'uint8') {
      if (typeof val === 'bigint') return Number(BigInt.asUintN(8, val));
      if (Number.isNaN(n)) return 0;
      return clampInt(n, 0, 255);
    }
    if (dstType === 'int4') {
      if (typeof val === 'bigint') {
        var b = Number(BigInt.asIntN(4, val));
        return b;
      }
      if (Number.isNaN(n)) return 0;
      return clampInt(n, -8, 7);
    }
    if (dstType === 'uint4') {
      if (typeof val === 'bigint') return Number(BigInt.asUintN(4, val));
      if (Number.isNaN(n)) return 0;
      return clampInt(n, 0, 15);
    }
    return n;
  }

  function applyActivation(name, x) {
    if (name === 'relu') return x > 0 ? x : 0;
    if (name === 'sigmoid') return 1 / (1 + Math.exp(-x));
    if (name === 'tanh') return Math.tanh(x);
    return x;
  }

  // --- Main operator dispatcher ---
  // node: { op, inputs: [operand...], opts, shape, dataType, multiOutputs?: [operand...] }
  // getData(operand) -> { data: Array, shape: number[], dataType: string }
  // returns ArrayBuffer (or Array<ArrayBuffer> for multi-output ops)
  function execOp(node, getVal) {
    var op = node.op;
    var opts = node.opts || {};
    var outShape = node.shape;
    var outType = node.dataType;
    var outCount = outShape ? sizeOfShape(outShape) : 0;

    // 1. Elementwise binary arithmetic & comparison & logical
    if (op === 'add' || op === 'sub' || op === 'mul' || op === 'div' ||
        op === 'max' || op === 'min' || op === 'pow' ||
        op === 'equal' || op === 'notEqual' || op === 'greater' ||
        op === 'greaterOrEqual' || op === 'lesser' || op === 'lesserOrEqual' ||
        op === 'logicalAnd' || op === 'logicalOr' || op === 'logicalXor') {
      var A = getVal(node.inputs[0]);
      var B = getVal(node.inputs[1]);
      var sA = broadcastStrides(A.shape, outShape);
      var sB = broadcastStrides(B.shape, outShape);
      var outS = computeStrides(outShape);
      var coords = new Array(outShape.length);
      var out = new Array(outCount);
      var isBI = isBigIntType(A.dataType);
      var isInt = isIntType(A.dataType);
      for (var i = 0; i < outCount; i++) {
        flatToCoords(i, outS, coords);
        var a = A.data[dotCoords(coords, sA)];
        var b = B.data[dotCoords(coords, sB)];
        var r;
        if (isBI) {
          if (op === 'add') r = a + b;
          else if (op === 'sub') r = a - b;
          else if (op === 'mul') r = a * b;
          else if (op === 'div') r = b === 0n ? 0n : (a / b);
          else if (op === 'max') r = a >= b ? a : b;
          else if (op === 'min') r = a <= b ? a : b;
          else if (op === 'pow') r = b < 0n ? 0n : (a ** b);
          else if (op === 'equal') r = a === b ? 1 : 0;
          else if (op === 'notEqual') r = a !== b ? 1 : 0;
          else if (op === 'greater') r = a > b ? 1 : 0;
          else if (op === 'greaterOrEqual') r = a >= b ? 1 : 0;
          else if (op === 'lesser') r = a < b ? 1 : 0;
          else if (op === 'lesserOrEqual') r = a <= b ? 1 : 0;
          else r = 0;
        } else {
          if (op === 'add') r = a + b;
          else if (op === 'sub') r = a - b;
          else if (op === 'mul') r = a * b;
          else if (op === 'div') r = isInt ? (b === 0 ? 0 : Math.trunc(a / b)) : (a / b);
          else if (op === 'max') r = (Number.isNaN(a) || Number.isNaN(b)) ? NaN : Math.max(a, b);
          else if (op === 'min') r = (Number.isNaN(a) || Number.isNaN(b)) ? NaN : Math.min(a, b);
          else if (op === 'pow') r = Math.pow(a, b);
          else if (op === 'equal') r = a === b ? 1 : 0;
          else if (op === 'notEqual') r = a !== b ? 1 : 0;
          else if (op === 'greater') r = a > b ? 1 : 0;
          else if (op === 'greaterOrEqual') r = a >= b ? 1 : 0;
          else if (op === 'lesser') r = a < b ? 1 : 0;
          else if (op === 'lesserOrEqual') r = a <= b ? 1 : 0;
          else if (op === 'logicalAnd') r = (a !== 0 && b !== 0) ? 1 : 0;
          else if (op === 'logicalOr') r = (a !== 0 || b !== 0) ? 1 : 0;
          else if (op === 'logicalXor') r = ((a !== 0) !== (b !== 0)) ? 1 : 0;
        }
        out[i] = r;
      }
      return encodeBuffer(outType, out, outCount);
    }

    // 2. Elementwise unary, logicalNot, isNaN, isInfinite, activations, clamp
    if (op === 'abs' || op === 'ceil' || op === 'cos' || op === 'erf' ||
        op === 'exp' || op === 'floor' || op === 'identity' || op === 'log' ||
        op === 'neg' || op === 'reciprocal' || op === 'roundEven' ||
        op === 'sin' || op === 'sign' || op === 'sqrt' || op === 'tan' ||
        op === 'logicalNot' || op === 'isNaN' || op === 'isInfinite' ||
        op === 'relu' || op === 'elu' || op === 'gelu' || op === 'hardSigmoid' ||
        op === 'hardSwish' || op === 'leakyRelu' || op === 'linear' ||
        op === 'sigmoid' || op === 'softplus' || op === 'softsign' ||
        op === 'tanh' || op === 'clamp') {
      var X = getVal(node.inputs[0]);
      var out = new Array(outCount);
      var isBI = isBigIntType(X.dataType);
      var alpha = opts.alpha;
      var beta = opts.beta;
      var minVal = opts.minValue;
      var maxVal = opts.maxValue;
      for (var i = 0; i < outCount; i++) {
        var x = X.data[i];
        var r;
        if (op === 'identity') r = x;
        else if (op === 'logicalNot') r = (x === 0 || x === 0n) ? 1 : 0;
        else if (op === 'isNaN') r = Number.isNaN(x) ? 1 : 0;
        else if (op === 'isInfinite') r = (x === Infinity || x === -Infinity) ? 1 : 0;
        else if (op === 'abs') r = isBI ? (x < 0n ? -x : x) : Math.abs(x);
        else if (op === 'neg') r = isBI ? -x : -x;
        else if (op === 'sign') {
          if (isBI) r = x > 0n ? 1n : (x < 0n ? -1n : 0n);
          else if (Number.isNaN(x)) r = NaN;
          else r = x > 0 ? 1 : (x < 0 ? -1 : 0);
        } else if (op === 'relu') r = isBI ? (x > 0n ? x : 0n) : (x > 0 ? x : (Number.isNaN(x) ? NaN : 0));
        else if (op === 'clamp') {
          r = x;
          if (minVal !== undefined && (isBI || !Number.isNaN(minVal))) {
            if (isBI) { if (r < minVal) r = minVal; }
            else r = Number.isNaN(r) ? NaN : Math.max(r, minVal);
          }
          if (maxVal !== undefined && (isBI || !Number.isNaN(maxVal))) {
            if (isBI) { if (r > maxVal) r = maxVal; }
            else r = Number.isNaN(r) ? NaN : Math.min(r, maxVal);
          }
        } else if (op === 'ceil') r = Math.ceil(x);
        else if (op === 'floor') r = Math.floor(x);
        else if (op === 'roundEven') r = roundEven(x);
        else if (op === 'cos') r = Math.cos(x);
        else if (op === 'sin') r = Math.sin(x);
        else if (op === 'tan') r = Math.tan(x);
        else if (op === 'exp') r = Math.exp(x);
        else if (op === 'log') r = Math.log(x);
        else if (op === 'sqrt') r = Math.sqrt(x);
        else if (op === 'reciprocal') r = 1 / x;
        else if (op === 'erf') r = erf(x);
        else if (op === 'elu') r = x >= 0 ? x : alpha * (Math.exp(x) - 1);
        else if (op === 'gelu') r = x < 0 ? 0.5 * x * erfc(-x / Math.SQRT2) : 0.5 * x * (1 + erf(x / Math.SQRT2));
        else if (op === 'hardSigmoid') r = Math.max(0, Math.min(1, alpha * x + beta));
        else if (op === 'hardSwish') r = x * Math.max(0, Math.min(6, x + 3)) / 6;
        else if (op === 'leakyRelu') r = x >= 0 ? x : alpha * x;
        else if (op === 'linear') r = alpha * x + beta;
        else if (op === 'sigmoid') r = 1 / (1 + Math.exp(-x));
        else if (op === 'softplus') r = x > 20 ? x : Math.log1p(Math.exp(x));
        else if (op === 'softsign') r = x / (1 + Math.abs(x));
        else if (op === 'tanh') r = Math.tanh(x);
        out[i] = r;
      }
      return encodeBuffer(outType, out, outCount);
    }

    // 3. prelu(input, slope)
    if (op === 'prelu') {
      var X = getVal(node.inputs[0]);
      var S = getVal(node.inputs[1]);
      var sX = broadcastStrides(X.shape, outShape);
      var sS = broadcastStrides(S.shape, outShape);
      var outS = computeStrides(outShape);
      var coords = new Array(outShape.length);
      var out = new Array(outCount);
      var isBI = isBigIntType(X.dataType);
      for (var i = 0; i < outCount; i++) {
        flatToCoords(i, outS, coords);
        var x = X.data[dotCoords(coords, sX)];
        var s = S.data[dotCoords(coords, sS)];
        if (isBI) out[i] = x < 0n ? s * x : x;
        else out[i] = x < 0 ? s * x : x;
      }
      return encodeBuffer(outType, out, outCount);
    }

    // 4. cast(input, dataType)
    if (op === 'cast') {
      var X = getVal(node.inputs[0]);
      var out = new Array(outCount);
      for (var i = 0; i < outCount; i++) {
        out[i] = castSingleValue(X.data[i], X.dataType, outType);
      }
      return encodeBuffer(outType, out, outCount);
    }

    // 5. where(condition, trueValue, falseValue)
    if (op === 'where') {
      var C = getVal(node.inputs[0]);
      var T = getVal(node.inputs[1]);
      var F = getVal(node.inputs[2]);
      var sC = broadcastStrides(C.shape, outShape);
      var sT = broadcastStrides(T.shape, outShape);
      var sF = broadcastStrides(F.shape, outShape);
      var outS = computeStrides(outShape);
      var coords = new Array(outShape.length);
      var out = new Array(outCount);
      for (var i = 0; i < outCount; i++) {
        flatToCoords(i, outS, coords);
        var cond = C.data[dotCoords(coords, sC)];
        out[i] = cond !== 0 ? T.data[dotCoords(coords, sT)] : F.data[dotCoords(coords, sF)];
      }
      return encodeBuffer(outType, out, outCount);
    }

    // 6. reshape
    if (op === 'reshape') {
      var X = getVal(node.inputs[0]);
      return encodeBuffer(outType, X.data, outCount);
    }

    // 7. expand
    if (op === 'expand') {
      var X = getVal(node.inputs[0]);
      var sX = broadcastStrides(X.shape, outShape);
      var outS = computeStrides(outShape);
      var coords = new Array(outShape.length);
      var out = new Array(outCount);
      for (var i = 0; i < outCount; i++) {
        flatToCoords(i, outS, coords);
        out[i] = X.data[dotCoords(coords, sX)];
      }
      return encodeBuffer(outType, out, outCount);
    }

    // 8. transpose
    if (op === 'transpose') {
      var X = getVal(node.inputs[0]);
      var perm = opts.permutation;
      var inS = computeStrides(X.shape);
      var outS = computeStrides(outShape);
      var rank = outShape.length;
      var coords = new Array(rank);
      var out = new Array(outCount);
      for (var i = 0; i < outCount; i++) {
        flatToCoords(i, outS, coords);
        var inIdx = 0;
        for (var d = 0; d < rank; d++) {
          inIdx += coords[d] * inS[perm[d]];
        }
        out[i] = X.data[inIdx];
      }
      return encodeBuffer(outType, out, outCount);
    }

    // 9. slice
    if (op === 'slice') {
      var X = getVal(node.inputs[0]);
      var starts = opts.starts;
      var stridesArg = opts.strides;
      var inS = computeStrides(X.shape);
      var outS = computeStrides(outShape);
      var rank = outShape.length;
      var coords = new Array(rank);
      var out = new Array(outCount);
      for (var i = 0; i < outCount; i++) {
        flatToCoords(i, outS, coords);
        var inIdx = 0;
        for (var d = 0; d < rank; d++) {
          inIdx += (starts[d] + coords[d] * stridesArg[d]) * inS[d];
        }
        out[i] = X.data[inIdx];
      }
      return encodeBuffer(outType, out, outCount);
    }

    // 10. concat
    if (op === 'concat') {
      var axis = opts.axis;
      var rank = outShape.length;
      var outS = computeStrides(outShape);
      var ins = [];
      var inStrides = [];
      var offsets = [];
      var acc = 0;
      for (var k = 0; k < node.inputs.length; k++) {
        var v = getVal(node.inputs[k]);
        ins.push(v);
        inStrides.push(computeStrides(v.shape));
        offsets.push(acc);
        acc += v.shape[axis];
      }
      var coords = new Array(rank);
      var out = new Array(outCount);
      for (var i = 0; i < outCount; i++) {
        flatToCoords(i, outS, coords);
        var aCoord = coords[axis];
        var srcIdx = 0;
        for (var k = ins.length - 1; k >= 0; k--) {
          if (aCoord >= offsets[k]) {
            srcIdx = k;
            break;
          }
        }
        var localA = aCoord - offsets[srcIdx];
        var st = inStrides[srcIdx];
        var flat = 0;
        for (var d = 0; d < rank; d++) {
          flat += (d === axis ? localA : coords[d]) * st[d];
        }
        out[i] = ins[srcIdx].data[flat];
      }
      return encodeBuffer(outType, out, outCount);
    }

    // 11. split (returns Array<ArrayBuffer>)
    if (op === 'split') {
      var X = getVal(node.inputs[0]);
      var axis = opts.axis;
      var inS = computeStrides(X.shape);
      var rank = X.shape.length;
      var outs = [];
      var offset = 0;
      for (var k = 0; k < node.multiOutputs.length; k++) {
        var oShape = node.multiOutputs[k].shape;
        var oCount = sizeOfShape(oShape);
        var oS = computeStrides(oShape);
        var coords = new Array(rank);
        var arr = new Array(oCount);
        for (var i = 0; i < oCount; i++) {
          flatToCoords(i, oS, coords);
          var flat = 0;
          for (var d = 0; d < rank; d++) {
            flat += (d === axis ? coords[d] + offset : coords[d]) * inS[d];
          }
          arr[i] = X.data[flat];
        }
        outs.push(encodeBuffer(X.dataType, arr, oCount));
        offset += oShape[axis];
      }
      return outs;
    }

    // 12. pad
    if (op === 'pad') {
      var X = getVal(node.inputs[0]);
      var beg = opts.beginningPadding;
      var mode = opts.mode || 'constant';
      var padVal = opts.value;
      var inShape = X.shape;
      var inS = computeStrides(inShape);
      var outS = computeStrides(outShape);
      var rank = outShape.length;
      var coords = new Array(rank);
      var out = new Array(outCount);
      for (var i = 0; i < outCount; i++) {
        flatToCoords(i, outS, coords);
        var oob = false;
        var flat = 0;
        for (var d = 0; d < rank; d++) {
          var c = coords[d] - beg[d];
          var dim = inShape[d];
          if (c < 0 || c >= dim) {
            if (mode === 'constant') {
              oob = true;
              break;
            } else if (mode === 'edge') {
              c = c < 0 ? 0 : dim - 1;
            } else if (mode === 'reflection') {
              // Reflect around boundary without repeating edge (WebNN spec)
              while (c < 0 || c >= dim) {
                if (c < 0) c = -c;
                if (c >= dim) c = 2 * dim - 2 - c;
              }
            }
          }
          flat += c * inS[d];
        }
        out[i] = oob ? padVal : X.data[flat];
      }
      return encodeBuffer(outType, out, outCount);
    }

    // 13. reverse
    if (op === 'reverse') {
      var X = getVal(node.inputs[0]);
      var axesSet = new Set(opts.axes);
      var inS = computeStrides(X.shape);
      var rank = outShape.length;
      var coords = new Array(rank);
      var out = new Array(outCount);
      for (var i = 0; i < outCount; i++) {
        flatToCoords(i, inS, coords);
        var flat = 0;
        for (var d = 0; d < rank; d++) {
          var c = axesSet.has(d) ? (outShape[d] - 1 - coords[d]) : coords[d];
          flat += c * inS[d];
        }
        out[i] = X.data[flat];
      }
      return encodeBuffer(outType, out, outCount);
    }

    // 14. tile
    if (op === 'tile') {
      var X = getVal(node.inputs[0]);
      var inShape = X.shape;
      var inS = computeStrides(inShape);
      var outS = computeStrides(outShape);
      var rank = outShape.length;
      var coords = new Array(rank);
      var out = new Array(outCount);
      for (var i = 0; i < outCount; i++) {
        flatToCoords(i, outS, coords);
        var flat = 0;
        for (var d = 0; d < rank; d++) {
          flat += (coords[d] % inShape[d]) * inS[d];
        }
        out[i] = X.data[flat];
      }
      return encodeBuffer(outType, out, outCount);
    }

    // 15. triangular
    if (op === 'triangular') {
      var X = getVal(node.inputs[0]);
      var upper = opts.upper !== false;
      var diag = opts.diagonal || 0;
      var rank = outShape.length;
      var outS = computeStrides(outShape);
      var coords = new Array(rank);
      var out = new Array(outCount);
      var zero = isBigIntType(outType) ? 0n : 0;
      for (var i = 0; i < outCount; i++) {
        flatToCoords(i, outS, coords);
        var row = coords[rank - 2];
        var col = coords[rank - 1];
        var keep = upper ? (col - row >= diag) : (col - row <= diag);
        out[i] = keep ? X.data[i] : zero;
      }
      return encodeBuffer(outType, out, outCount);
    }

    // 16. cumulativeSum
    if (op === 'cumulativeSum') {
      var X = getVal(node.inputs[0]);
      var axis = opts.axis;
      var exclusive = !!opts.exclusive;
      var reversed = !!opts.reversed;
      var inS = computeStrides(outShape);
      var rank = outShape.length;
      var axisLen = outShape[axis];
      var out = new Array(outCount);
      var isBI = isBigIntType(outType);
      var coords = new Array(rank);
      var totalLines = outCount / (axisLen || 1);
      // Iterate over all coordinates with coords[axis] === 0
      var outerShape = outShape.slice();
      outerShape[axis] = 1;
      var outerS = computeStrides(outerShape);
      for (var line = 0; line < totalLines; line++) {
        flatToCoords(line, outerS, coords);
        var base = 0;
        for (var d = 0; d < rank; d++) if (d !== axis) base += coords[d] * inS[d];
        var acc = isBI ? 0n : 0;
        for (var k = 0; k < axisLen; k++) {
          var idx = reversed ? (axisLen - 1 - k) : k;
          var flat = base + idx * inS[axis];
          if (exclusive) {
            out[flat] = acc;
            acc = acc + X.data[flat];
          } else {
            acc = acc + X.data[flat];
            out[flat] = acc;
          }
        }
      }
      return encodeBuffer(outType, out, outCount);
    }

    // 17. softmax(input, axis)
    if (op === 'softmax') {
      var X = getVal(node.inputs[0]);
      var axis = opts.axis;
      var inS = computeStrides(outShape);
      var rank = outShape.length;
      var axisLen = outShape[axis];
      var out = new Array(outCount);
      var outerShape = outShape.slice();
      outerShape[axis] = 1;
      var outerS = computeStrides(outerShape);
      var totalLines = outCount / (axisLen || 1);
      var coords = new Array(rank);
      for (var line = 0; line < totalLines; line++) {
        flatToCoords(line, outerS, coords);
        var base = 0;
        for (var d = 0; d < rank; d++) if (d !== axis) base += coords[d] * inS[d];
        var maxV = -Infinity;
        for (var k = 0; k < axisLen; k++) {
          var v = X.data[base + k * inS[axis]];
          if (v > maxV) maxV = v;
        }
        var sumE = 0;
        var exps = new Array(axisLen);
        for (var k = 0; k < axisLen; k++) {
          var e = Math.exp(X.data[base + k * inS[axis]] - maxV);
          exps[k] = e;
          sumE += e;
        }
        for (var k = 0; k < axisLen; k++) {
          out[base + k * inS[axis]] = exps[k] / sumE;
        }
      }
      return encodeBuffer(outType, out, outCount);
    }

    // 18. argMin / argMax
    if (op === 'argMin' || op === 'argMax') {
      var X = getVal(node.inputs[0]);
      var axis = opts.axis;
      var keepDims = !!opts.keepDimensions;
      var inShape = X.shape;
      var inS = computeStrides(inShape);
      var outS = computeStrides(outShape);
      var axisLen = inShape[axis];
      var outCoords = new Array(outShape.length);
      var inCoords = new Array(inShape.length);
      var out = new Array(outCount);
      var isBIOut = isBigIntType(outType);
      for (var i = 0; i < outCount; i++) {
        flatToCoords(i, outS, outCoords);
        var oi = 0;
        for (var d = 0; d < inShape.length; d++) {
          if (d === axis) {
            inCoords[d] = 0;
            if (keepDims) oi++;
          } else {
            inCoords[d] = outCoords[oi++];
          }
        }
        var base = dotCoords(inCoords, inS);
        var bestIdx = 0;
        var bestVal = X.data[base];
        for (var k = 1; k < axisLen; k++) {
          var v = X.data[base + k * inS[axis]];
          if (op === 'argMin' ? (v < bestVal) : (v > bestVal)) {
            bestVal = v;
            bestIdx = k;
          }
        }
        out[i] = isBIOut ? BigInt(bestIdx) : bestIdx;
      }
      return encodeBuffer(outType, out, outCount);
    }

    // 19. Reductions
    if (op === 'reduceL1' || op === 'reduceL2' || op === 'reduceLogSum' ||
        op === 'reduceLogSumExp' || op === 'reduceMax' || op === 'reduceMean' ||
        op === 'reduceMin' || op === 'reduceProduct' || op === 'reduceSum' ||
        op === 'reduceSumSquare') {
      var X = getVal(node.inputs[0]);
      var axes = opts.axes;
      var keepDims = !!opts.keepDimensions;
      var inShape = X.shape;
      var inRank = inShape.length;
      var inS = computeStrides(inShape);
      var outS = computeStrides(outShape);
      var axesSet = new Set(axes);
      var redDims = [];
      for (var d = 0; d < inRank; d++) if (axesSet.has(d)) redDims.push(d);
      var redShape = redDims.map(function (d) { return inShape[d]; });
      var redCount = sizeOfShape(redShape);
      var redS = computeStrides(redShape);
      var outCoords = new Array(outShape.length);
      var inCoords = new Array(inRank);
      var redCoords = new Array(redDims.length);
      var out = new Array(outCount);
      var isBI = isBigIntType(outType);

      for (var i = 0; i < outCount; i++) {
        flatToCoords(i, outS, outCoords);
        var oi = 0;
        for (var d = 0; d < inRank; d++) {
          if (axesSet.has(d)) {
            inCoords[d] = 0;
            if (keepDims) oi++;
          } else {
            inCoords[d] = outCoords[oi++];
          }
        }
        var base = dotCoords(inCoords, inS);
        if (redCount === 0) {
          out[i] = isBI ? 0n : 0;
          continue;
        }
        if (op === 'reduceMax' || op === 'reduceMin') {
          var best = X.data[base];
          for (var r = 1; r < redCount; r++) {
            flatToCoords(r, redS, redCoords);
            var off = 0;
            for (var rd = 0; rd < redDims.length; rd++) off += redCoords[rd] * inS[redDims[rd]];
            var v = X.data[base + off];
            if (isBI) {
              if (op === 'reduceMax' ? v > best : v < best) best = v;
            } else {
              if (Number.isNaN(v) || Number.isNaN(best)) best = NaN;
              else if (op === 'reduceMax' ? v > best : v < best) best = v;
            }
          }
          out[i] = best;
        } else if (op === 'reduceLogSumExp') {
          var maxV = -Infinity;
          for (var r = 0; r < redCount; r++) {
            flatToCoords(r, redS, redCoords);
            var off = 0;
            for (var rd = 0; rd < redDims.length; rd++) off += redCoords[rd] * inS[redDims[rd]];
            var v = X.data[base + off];
            if (v > maxV) maxV = v;
          }
          if (!Number.isFinite(maxV)) {
            out[i] = maxV;
          } else {
            var s = 0;
            for (var r = 0; r < redCount; r++) {
              flatToCoords(r, redS, redCoords);
              var off = 0;
              for (var rd = 0; rd < redDims.length; rd++) off += redCoords[rd] * inS[redDims[rd]];
              s += Math.exp(X.data[base + off] - maxV);
            }
            out[i] = maxV + Math.log(s);
          }
        } else {
          var acc = isBI ? (op === 'reduceProduct' ? 1n : 0n) : (op === 'reduceProduct' ? 1 : 0);
          for (var r = 0; r < redCount; r++) {
            flatToCoords(r, redS, redCoords);
            var off = 0;
            for (var rd = 0; rd < redDims.length; rd++) off += redCoords[rd] * inS[redDims[rd]];
            var v = X.data[base + off];
            if (op === 'reduceSum' || op === 'reduceMean' || op === 'reduceLogSum') acc += v;
            else if (op === 'reduceProduct') acc *= v;
            else if (op === 'reduceL1') acc += (isBI ? (v < 0n ? -v : v) : Math.abs(v));
            else if (op === 'reduceL2' || op === 'reduceSumSquare') acc += v * v;
          }
          if (op === 'reduceMean') out[i] = isBI ? (acc / BigInt(redCount)) : (acc / redCount);
          else if (op === 'reduceL2') out[i] = Math.sqrt(acc);
          else if (op === 'reduceLogSum') out[i] = Math.log(acc);
          else out[i] = acc;
        }
      }
      return encodeBuffer(outType, out, outCount);
    }

    // 20. gather(input, indices, {axis})
    if (op === 'gather') {
      var X = getVal(node.inputs[0]);
      var I = getVal(node.inputs[1]);
      var axis = opts.axis || 0;
      var inShape = X.shape;
      var inS = computeStrides(inShape);
      var idxShape = I.shape;
      var idxS = computeStrides(idxShape);
      var outS = computeStrides(outShape);
      var idxRank = idxShape.length;
      var inRank = inShape.length;
      var axisDim = inShape[axis];
      var outCoords = new Array(outShape.length);
      var out = new Array(outCount);
      for (var i = 0; i < outCount; i++) {
        flatToCoords(i, outS, outCoords);
        var idxFlat = 0;
        for (var j = 0; j < idxRank; j++) idxFlat += outCoords[axis + j] * idxS[j];
        var rawIdx = toNum(I.data[idxFlat]);
        var gIdx = rawIdx < 0 ? rawIdx + axisDim : rawIdx;
        if (gIdx < 0) gIdx = 0;
        if (gIdx >= axisDim) gIdx = axisDim - 1;
        var inFlat = 0;
        for (var d = 0; d < inRank; d++) {
          var c;
          if (d < axis) c = outCoords[d];
          else if (d === axis) c = gIdx;
          else c = outCoords[d - 1 + idxRank];
          inFlat += c * inS[d];
        }
        out[i] = X.data[inFlat];
      }
      return encodeBuffer(outType, out, outCount);
    }

    // 21. gatherElements(input, indices, {axis})
    if (op === 'gatherElements') {
      var X = getVal(node.inputs[0]);
      var I = getVal(node.inputs[1]);
      var axis = opts.axis || 0;
      var inShape = X.shape;
      var inS = computeStrides(inShape);
      var outS = computeStrides(outShape);
      var rank = outShape.length;
      var axisDim = inShape[axis];
      var coords = new Array(rank);
      var out = new Array(outCount);
      for (var i = 0; i < outCount; i++) {
        flatToCoords(i, outS, coords);
        var rawIdx = toNum(I.data[i]);
        var gIdx = rawIdx < 0 ? rawIdx + axisDim : rawIdx;
        if (gIdx < 0) gIdx = 0;
        if (gIdx >= axisDim) gIdx = axisDim - 1;
        var flat = 0;
        for (var d = 0; d < rank; d++) {
          flat += (d === axis ? gIdx : coords[d]) * inS[d];
        }
        out[i] = X.data[flat];
      }
      return encodeBuffer(outType, out, outCount);
    }

    // 22. gatherND(input, indices)
    if (op === 'gatherND') {
      var X = getVal(node.inputs[0]);
      var I = getVal(node.inputs[1]);
      var inShape = X.shape;
      var inS = computeStrides(inShape);
      var idxShape = I.shape;
      var idxS = computeStrides(idxShape);
      var idxRank = idxShape.length;
      var k = idxShape[idxRank - 1];
      var outS = computeStrides(outShape);
      var outCoords = new Array(outShape.length);
      var out = new Array(outCount);
      var batchRank = idxRank - 1;
      for (var i = 0; i < outCount; i++) {
        flatToCoords(i, outS, outCoords);
        var idxBase = 0;
        for (var b = 0; b < batchRank; b++) idxBase += outCoords[b] * idxS[b];
        var inFlat = 0;
        for (var j = 0; j < k; j++) {
          var raw = toNum(I.data[idxBase + j]);
          var c = raw < 0 ? raw + inShape[j] : raw;
          if (c < 0) c = 0;
          if (c >= inShape[j]) c = inShape[j] - 1;
          inFlat += c * inS[j];
        }
        for (var d = k; d < inShape.length; d++) {
          inFlat += outCoords[batchRank + (d - k)] * inS[d];
        }
        out[i] = X.data[inFlat];
      }
      return encodeBuffer(outType, out, outCount);
    }

    // 23. scatterElements(input, indices, updates, {axis})
    if (op === 'scatterElements') {
      var X = getVal(node.inputs[0]);
      var I = getVal(node.inputs[1]);
      var U = getVal(node.inputs[2]);
      var axis = opts.axis || 0;
      var out = X.data.slice();
      var outS = computeStrides(outShape);
      var idxShape = I.shape;
      var idxS = computeStrides(idxShape);
      var idxCount = sizeOfShape(idxShape);
      var rank = outShape.length;
      var axisDim = outShape[axis];
      var coords = new Array(rank);
      for (var i = 0; i < idxCount; i++) {
        flatToCoords(i, idxS, coords);
        var raw = toNum(I.data[i]);
        var gIdx = raw < 0 ? raw + axisDim : raw;
        if (gIdx < 0) gIdx = 0;
        if (gIdx >= axisDim) gIdx = axisDim - 1;
        var flat = 0;
        for (var d = 0; d < rank; d++) {
          flat += (d === axis ? gIdx : coords[d]) * outS[d];
        }
        out[flat] = U.data[i];
      }
      return encodeBuffer(outType, out, outCount);
    }

    // 24. scatterND(input, indices, updates)
    if (op === 'scatterND') {
      var X = getVal(node.inputs[0]);
      var I = getVal(node.inputs[1]);
      var U = getVal(node.inputs[2]);
      var out = X.data.slice();
      var outS = computeStrides(outShape);
      var idxShape = I.shape;
      var idxRank = idxShape.length;
      var k = idxShape[idxRank - 1];
      var batchRank = idxRank - 1;
      var batchShape = idxShape.slice(0, batchRank);
      var batchCount = sizeOfShape(batchShape);
      var sliceShape = outShape.slice(k);
      var sliceCount = sizeOfShape(sliceShape);
      var sliceS = computeStrides(sliceShape);
      var sCoords = new Array(sliceShape.length);
      for (var b = 0; b < batchCount; b++) {
        var inBase = 0;
        for (var j = 0; j < k; j++) {
          var raw = toNum(I.data[b * k + j]);
          var c = raw < 0 ? raw + outShape[j] : raw;
          if (c < 0) c = 0;
          if (c >= outShape[j]) c = outShape[j] - 1;
          inBase += c * outS[j];
        }
        var uBase = b * sliceCount;
        for (var s = 0; s < sliceCount; s++) {
          flatToCoords(s, sliceS, sCoords);
          var off = 0;
          for (var d = 0; d < sliceShape.length; d++) off += sCoords[d] * outS[k + d];
          out[inBase + off] = U.data[uBase + s];
        }
      }
      return encodeBuffer(outType, out, outCount);
    }

    // 25. matmul(a, b)
    if (op === 'matmul') {
      var A = getVal(node.inputs[0]);
      var B = getVal(node.inputs[1]);
      var aShape = A.shape;
      var bShape = B.shape;
      var aRank = aShape.length;
      var bRank = bShape.length;
      // Normalize 1D inputs: [K] -> [1, K] for A, [K] -> [K, 1] for B
      var aMat = aRank === 1 ? [1, aShape[0]] : aShape;
      var bMat = bRank === 1 ? [bShape[0], 1] : bShape;
      var M = aMat[aMat.length - 2];
      var K = aMat[aMat.length - 1];
      var N = bMat[bMat.length - 1];
      var aBatch = aMat.slice(0, aMat.length - 2);
      var bBatch = bMat.slice(0, bMat.length - 2);
      var outBatchRank = Math.max(aBatch.length, bBatch.length);
      var outBatch = new Array(outBatchRank);
      for (var i = 0; i < outBatchRank; i++) {
        var da = i < outBatchRank - aBatch.length ? 1 : aBatch[i - (outBatchRank - aBatch.length)];
        var db = i < outBatchRank - bBatch.length ? 1 : bBatch[i - (outBatchRank - bBatch.length)];
        outBatch[i] = Math.max(da, db);
      }
      var batchCount = sizeOfShape(outBatch);
      var outBatchS = computeStrides(outBatch);
      var aBatchS = broadcastStrides(aBatch, outBatch);
      var bBatchS = broadcastStrides(bBatch, outBatch);
      var aMatStride = M * K;
      var bMatStride = K * N;
      var out = new Array(outCount);
      var bCoords = new Array(outBatchRank);
      var isBI = isBigIntType(outType);
      for (var bi = 0; bi < batchCount; bi++) {
        flatToCoords(bi, outBatchS, bCoords);
        var aOff = dotCoords(bCoords, aBatchS) * aMatStride;
        var bOff = dotCoords(bCoords, bBatchS) * bMatStride;
        var oOff = bi * M * N;
        for (var m = 0; m < M; m++) {
          for (var n = 0; n < N; n++) {
            var sum = isBI ? 0n : 0;
            for (var k = 0; k < K; k++) {
              sum += A.data[aOff + m * K + k] * B.data[bOff + k * N + n];
            }
            out[oOff + m * N + n] = sum;
          }
        }
      }
      return encodeBuffer(outType, out, outCount);
    }

    // 26. gemm(a, b, {c, alpha, beta, aTranspose, bTranspose})
    if (op === 'gemm') {
      var A = getVal(node.inputs[0]);
      var B = getVal(node.inputs[1]);
      var C = node.inputs.length > 2 && node.inputs[2] ? getVal(node.inputs[2]) : null;
      var alpha = opts.alpha !== undefined ? opts.alpha : 1.0;
      var beta = opts.beta !== undefined ? opts.beta : 1.0;
      var aT = !!opts.aTranspose;
      var bT = !!opts.bTranspose;
      var M = aT ? A.shape[1] : A.shape[0];
      var K = aT ? A.shape[0] : A.shape[1];
      var N = bT ? B.shape[0] : B.shape[1];
      var aCols = A.shape[1];
      var bCols = B.shape[1];
      var sC = C ? broadcastStrides(C.shape, outShape) : null;
      var out = new Array(M * N);
      for (var m = 0; m < M; m++) {
        for (var n = 0; n < N; n++) {
          var sum = 0;
          for (var k = 0; k < K; k++) {
            var av = aT ? A.data[k * aCols + m] : A.data[m * aCols + k];
            var bv = bT ? B.data[n * bCols + k] : B.data[k * bCols + n];
            sum += av * bv;
          }
          var val = alpha * sum;
          if (C) {
            var cv = C.data[m * sC[0] + n * sC[1]];
            val += beta * cv;
          }
          out[m * N + n] = val;
        }
      }
      return encodeBuffer(outType, out, outCount);
    }

    // 27. conv2d(input, filter, options)
    if (op === 'conv2d') {
      var X = getVal(node.inputs[0]);
      var W = getVal(node.inputs[1]);
      var Bias = node.inputs.length > 2 && node.inputs[2] ? getVal(node.inputs[2]) : null;
      var inLayout = opts.inputLayout || 'nchw';
      var fLayout = opts.filterLayout || 'oihw';
      var pad = opts.padding || [0, 0, 0, 0];
      var strides = opts.strides || [1, 1];
      var dil = opts.dilations || [1, 1];
      var groups = opts.groups || 1;
      var nchw = inLayout === 'nchw';
      var N = X.shape[0];
      var inC = nchw ? X.shape[1] : X.shape[3];
      var inH = nchw ? X.shape[2] : X.shape[1];
      var inW = nchw ? X.shape[3] : X.shape[2];
      var outC = nchw ? outShape[1] : outShape[3];
      var outH = nchw ? outShape[2] : outShape[1];
      var outW = nchw ? outShape[3] : outShape[2];
      var fH, fW, inCPerGroup;
      if (fLayout === 'oihw') { inCPerGroup = W.shape[1]; fH = W.shape[2]; fW = W.shape[3]; }
      else if (fLayout === 'hwio') { fH = W.shape[0]; fW = W.shape[1]; inCPerGroup = W.shape[2]; }
      else if (fLayout === 'ohwi') { fH = W.shape[1]; fW = W.shape[2]; inCPerGroup = W.shape[3]; }
      else { /* ihwo */ inCPerGroup = W.shape[0]; fH = W.shape[1]; fW = W.shape[2]; }
      var outCPerGroup = outC / groups;
      var xS = computeStrides(X.shape);
      var wS = computeStrides(W.shape);
      var oS = computeStrides(outShape);
      var out = new Array(outCount);

      for (var n = 0; n < N; n++) {
        for (var oc = 0; oc < outC; oc++) {
          var g = (oc / outCPerGroup) | 0;
          var icBase = g * inCPerGroup;
          var biasV = Bias ? Bias.data[oc] : 0;
          for (var oh = 0; oh < outH; oh++) {
            for (var ow = 0; ow < outW; ow++) {
              var sum = biasV;
              for (var icl = 0; icl < inCPerGroup; icl++) {
                var ic = icBase + icl;
                for (var kh = 0; kh < fH; kh++) {
                  var ih = oh * strides[0] - pad[0] + kh * dil[0];
                  if (ih < 0 || ih >= inH) continue;
                  for (var kw = 0; kw < fW; kw++) {
                    var iw = ow * strides[1] - pad[2] + kw * dil[1];
                    if (iw < 0 || iw >= inW) continue;
                    var xIdx = nchw
                      ? (n * xS[0] + ic * xS[1] + ih * xS[2] + iw)
                      : (n * xS[0] + ih * xS[1] + iw * xS[2] + ic);
                    var wIdx;
                    if (fLayout === 'oihw') wIdx = oc * wS[0] + icl * wS[1] + kh * wS[2] + kw;
                    else if (fLayout === 'hwio') wIdx = kh * wS[0] + kw * wS[1] + icl * wS[2] + oc;
                    else if (fLayout === 'ohwi') wIdx = oc * wS[0] + kh * wS[1] + kw * wS[2] + icl;
                    else wIdx = icl * wS[0] + kh * wS[1] + kw * wS[2] + oc;
                    sum += X.data[xIdx] * W.data[wIdx];
                  }
                }
              }
              var oIdx = nchw
                ? (n * oS[0] + oc * oS[1] + oh * oS[2] + ow)
                : (n * oS[0] + oh * oS[1] + ow * oS[2] + oc);
              out[oIdx] = sum;
            }
          }
        }
      }
      return encodeBuffer(outType, out, outCount);
    }

    // 28. convTranspose2d(input, filter, options)
    if (op === 'convTranspose2d') {
      var X = getVal(node.inputs[0]);
      var W = getVal(node.inputs[1]);
      var Bias = node.inputs.length > 2 && node.inputs[2] ? getVal(node.inputs[2]) : null;
      var inLayout = opts.inputLayout || 'nchw';
      var fLayout = opts.filterLayout || 'iohw';
      var pad = opts.padding || [0, 0, 0, 0];
      var strides = opts.strides || [1, 1];
      var dil = opts.dilations || [1, 1];
      var groups = opts.groups || 1;
      var nchw = inLayout === 'nchw';
      var N = X.shape[0];
      var inC = nchw ? X.shape[1] : X.shape[3];
      var inH = nchw ? X.shape[2] : X.shape[1];
      var inW = nchw ? X.shape[3] : X.shape[2];
      var outC = nchw ? outShape[1] : outShape[3];
      var outH = nchw ? outShape[2] : outShape[1];
      var outW = nchw ? outShape[3] : outShape[2];
      var fH, fW, outCPerGroup;
      if (fLayout === 'iohw') { outCPerGroup = W.shape[1]; fH = W.shape[2]; fW = W.shape[3]; }
      else if (fLayout === 'hwoi') { fH = W.shape[0]; fW = W.shape[1]; outCPerGroup = W.shape[2]; }
      else { /* ohwi */ fH = W.shape[1]; fW = W.shape[2]; outCPerGroup = W.shape[0]; }
      var inCPerGroup = inC / groups;
      var xS = computeStrides(X.shape);
      var wS = computeStrides(W.shape);
      var oS = computeStrides(outShape);
      var out = new Array(outCount).fill(0);
      if (Bias) {
        for (var n = 0; n < N; n++) {
          for (var oc = 0; oc < outC; oc++) {
            var bv = Bias.data[oc];
            for (var oh = 0; oh < outH; oh++) {
              for (var ow = 0; ow < outW; ow++) {
                var oIdx = nchw
                  ? (n * oS[0] + oc * oS[1] + oh * oS[2] + ow)
                  : (n * oS[0] + oh * oS[1] + ow * oS[2] + oc);
                out[oIdx] = bv;
              }
            }
          }
        }
      }
      for (var n = 0; n < N; n++) {
        for (var ic = 0; ic < inC; ic++) {
          var g = (ic / inCPerGroup) | 0;
          var ocBase = g * outCPerGroup;
          for (var ih = 0; ih < inH; ih++) {
            for (var iw = 0; iw < inW; iw++) {
              var xIdx = nchw
                ? (n * xS[0] + ic * xS[1] + ih * xS[2] + iw)
                : (n * xS[0] + ih * xS[1] + iw * xS[2] + ic);
              var xv = X.data[xIdx];
              for (var ocl = 0; ocl < outCPerGroup; ocl++) {
                var oc = ocBase + ocl;
                for (var kh = 0; kh < fH; kh++) {
                  var oh = ih * strides[0] - pad[0] + kh * dil[0];
                  if (oh < 0 || oh >= outH) continue;
                  for (var kw = 0; kw < fW; kw++) {
                    var ow = iw * strides[1] - pad[2] + kw * dil[1];
                    if (ow < 0 || ow >= outW) continue;
                    var wIdx;
                    if (fLayout === 'iohw') wIdx = ic * wS[0] + ocl * wS[1] + kh * wS[2] + kw;
                    else if (fLayout === 'hwoi') wIdx = kh * wS[0] + kw * wS[1] + ocl * wS[2] + ic;
                    else wIdx = ocl * wS[0] + kh * wS[1] + kw * wS[2] + ic;
                    var oIdx = nchw
                      ? (n * oS[0] + oc * oS[1] + oh * oS[2] + ow)
                      : (n * oS[0] + oh * oS[1] + ow * oS[2] + oc);
                    out[oIdx] += xv * W.data[wIdx];
                  }
                }
              }
            }
          }
        }
      }
      return encodeBuffer(outType, out, outCount);
    }

    // 29. Pooling: averagePool2d, l2Pool2d, maxPool2d
    if (op === 'averagePool2d' || op === 'l2Pool2d' || op === 'maxPool2d') {
      var X = getVal(node.inputs[0]);
      var layout = opts.layout || 'nchw';
      var nchw = layout === 'nchw';
      var N = X.shape[0];
      var C = nchw ? X.shape[1] : X.shape[3];
      var inH = nchw ? X.shape[2] : X.shape[1];
      var inW = nchw ? X.shape[3] : X.shape[2];
      var outH = nchw ? outShape[2] : outShape[1];
      var outW = nchw ? outShape[3] : outShape[2];
      var win = opts.windowDimensions || [inH, inW];
      var pad = opts.padding || [0, 0, 0, 0];
      var strides = opts.strides || [1, 1];
      var dil = opts.dilations || [1, 1];
      var xS = computeStrides(X.shape);
      var oS = computeStrides(outShape);
      var out = new Array(outCount);
      var isBI = isBigIntType(outType);

      for (var n = 0; n < N; n++) {
        for (var c = 0; c < C; c++) {
          for (var oh = 0; oh < outH; oh++) {
            for (var ow = 0; ow < outW; ow++) {
              var acc = isBI ? 0n : 0;
              var best = null;
              var cnt = 0;
              for (var kh = 0; kh < win[0]; kh++) {
                var ih = oh * strides[0] - pad[0] + kh * dil[0];
                if (ih < 0 || ih >= inH) continue;
                for (var kw = 0; kw < win[1]; kw++) {
                  var iw = ow * strides[1] - pad[2] + kw * dil[1];
                  if (iw < 0 || iw >= inW) continue;
                  var xIdx = nchw
                    ? (n * xS[0] + c * xS[1] + ih * xS[2] + iw)
                    : (n * xS[0] + ih * xS[1] + iw * xS[2] + c);
                  var v = X.data[xIdx];
                  cnt++;
                  if (op === 'maxPool2d') {
                    if (best === null || (isBI ? v > best : (Number.isNaN(v) || v > best))) best = v;
                  } else if (op === 'averagePool2d') {
                    acc += v;
                  } else {
                    acc += v * v;
                  }
                }
              }
              var res;
              if (op === 'maxPool2d') res = best === null ? (isBI ? 0n : -Infinity) : best;
              else if (op === 'averagePool2d') res = cnt > 0 ? acc / cnt : 0;
              else res = cnt > 0 ? Math.sqrt(acc) : 0;
              var oIdx = nchw
                ? (n * oS[0] + c * oS[1] + oh * oS[2] + ow)
                : (n * oS[0] + oh * oS[1] + ow * oS[2] + c);
              out[oIdx] = res;
            }
          }
        }
      }
      return encodeBuffer(outType, out, outCount);
    }

    // 30. batchNormalization
    if (op === 'batchNormalization') {
      var X = getVal(node.inputs[0]);
      var Mean = getVal(node.inputs[1]);
      var Var = getVal(node.inputs[2]);
      var Scale = node.inputs[3] ? getVal(node.inputs[3]) : null;
      var Bias = node.inputs[4] ? getVal(node.inputs[4]) : null;
      var axis = opts.axis !== undefined ? opts.axis : 1;
      var eps = opts.epsilon !== undefined ? opts.epsilon : 1e-5;
      var outS = computeStrides(outShape);
      var coords = new Array(outShape.length);
      var out = new Array(outCount);
      for (var i = 0; i < outCount; i++) {
        flatToCoords(i, outS, coords);
        var c = coords[axis];
        var v = (X.data[i] - Mean.data[c]) / Math.sqrt(Var.data[c] + eps);
        if (Scale) v *= Scale.data[c];
        if (Bias) v += Bias.data[c];
        out[i] = v;
      }
      return encodeBuffer(outType, out, outCount);
    }

    // 31. instanceNormalization
    if (op === 'instanceNormalization') {
      var X = getVal(node.inputs[0]);
      var Scale = node.inputs[1] ? getVal(node.inputs[1]) : null;
      var Bias = node.inputs[2] ? getVal(node.inputs[2]) : null;
      var eps = opts.epsilon !== undefined ? opts.epsilon : 1e-5;
      var nchw = (opts.layout || 'nchw') === 'nchw';
      var N = outShape[0];
      var C = nchw ? outShape[1] : outShape[3];
      var H = nchw ? outShape[2] : outShape[1];
      var W = nchw ? outShape[3] : outShape[2];
      var xS = computeStrides(outShape);
      var out = new Array(outCount);
      var hw = H * W;
      for (var n = 0; n < N; n++) {
        for (var c = 0; c < C; c++) {
          var sum = 0;
          for (var h = 0; h < H; h++) {
            for (var w = 0; w < W; w++) {
              var idx = nchw ? (n * xS[0] + c * xS[1] + h * xS[2] + w) : (n * xS[0] + h * xS[1] + w * xS[2] + c);
              sum += X.data[idx];
            }
          }
          var mean = sum / hw;
          var varSum = 0;
          for (var h = 0; h < H; h++) {
            for (var w = 0; w < W; w++) {
              var idx = nchw ? (n * xS[0] + c * xS[1] + h * xS[2] + w) : (n * xS[0] + h * xS[1] + w * xS[2] + c);
              var d = X.data[idx] - mean;
              varSum += d * d;
            }
          }
          var invStd = 1 / Math.sqrt(varSum / hw + eps);
          var sc = Scale ? Scale.data[c] : 1;
          var bi = Bias ? Bias.data[c] : 0;
          for (var h = 0; h < H; h++) {
            for (var w = 0; w < W; w++) {
              var idx = nchw ? (n * xS[0] + c * xS[1] + h * xS[2] + w) : (n * xS[0] + h * xS[1] + w * xS[2] + c);
              out[idx] = (X.data[idx] - mean) * invStd * sc + bi;
            }
          }
        }
      }
      return encodeBuffer(outType, out, outCount);
    }

    // 32. layerNormalization
    if (op === 'layerNormalization') {
      var X = getVal(node.inputs[0]);
      var Scale = node.inputs[1] ? getVal(node.inputs[1]) : null;
      var Bias = node.inputs[2] ? getVal(node.inputs[2]) : null;
      var axes = opts.axes;
      var eps = opts.epsilon !== undefined ? opts.epsilon : 1e-5;
      var rank = outShape.length;
      var xS = computeStrides(outShape);
      var axesSet = new Set(axes);
      var out = new Array(outCount);
      if (axes.length === 0) {
        var scS0 = Scale ? broadcastStrides(Scale.shape, outShape) : null;
        var biS0 = Bias ? broadcastStrides(Bias.shape, outShape) : null;
        var coords0 = new Array(rank);
        for (var i = 0; i < outCount; i++) {
          flatToCoords(i, xS, coords0);
          var v0 = 0;
          if (Scale) v0 *= Scale.data[dotCoords(coords0, scS0)];
          if (Bias) v0 += Bias.data[dotCoords(coords0, biS0)];
          out[i] = v0;
        }
        return encodeBuffer(outType, out, outCount);
      }
      var outerDims = [];
      for (var d = 0; d < rank; d++) if (!axesSet.has(d)) outerDims.push(d);
      var outerShape = outerDims.map(function (d) { return outShape[d]; });
      var outerCount = sizeOfShape(outerShape);
      var outerS = computeStrides(outerShape);
      var redShape = axes.map(function (d) { return outShape[d]; });
      var redCount = sizeOfShape(redShape);
      var redS = computeStrides(redShape);
      var oCoords = new Array(outerDims.length);
      var rCoords = new Array(axes.length);
      var fullCoords = new Array(rank);
      var scS = Scale ? computeStrides(Scale.shape) : null;
      var biS = Bias ? computeStrides(Bias.shape) : null;

      for (var oi = 0; oi < outerCount; oi++) {
        flatToCoords(oi, outerS, oCoords);
        for (var j = 0; j < outerDims.length; j++) fullCoords[outerDims[j]] = oCoords[j];
        var sum = 0;
        for (var ri = 0; ri < redCount; ri++) {
          flatToCoords(ri, redS, rCoords);
          for (var j = 0; j < axes.length; j++) fullCoords[axes[j]] = rCoords[j];
          sum += X.data[dotCoords(fullCoords, xS)];
        }
        var mean = sum / redCount;
        var varSum = 0;
        for (var ri = 0; ri < redCount; ri++) {
          flatToCoords(ri, redS, rCoords);
          for (var j = 0; j < axes.length; j++) fullCoords[axes[j]] = rCoords[j];
          var diff = X.data[dotCoords(fullCoords, xS)] - mean;
          varSum += diff * diff;
        }
        var invStd = 1 / Math.sqrt(varSum / redCount + eps);
        for (var ri = 0; ri < redCount; ri++) {
          flatToCoords(ri, redS, rCoords);
          for (var j = 0; j < axes.length; j++) fullCoords[axes[j]] = rCoords[j];
          var flat = dotCoords(fullCoords, xS);
          var val = (X.data[flat] - mean) * invStd;
          if (Scale) val *= Scale.data[dotCoords(rCoords, scS)];
          if (Bias) val += Bias.data[dotCoords(rCoords, biS)];
          out[flat] = val;
        }
      }
      return encodeBuffer(outType, out, outCount);
    }

    // 33. dequantizeLinear(input, scale, zeroPoint) — supports per-tensor, per-axis & block-wise
    if (op === 'dequantizeLinear') {
      var X = getVal(node.inputs[0]);
      var Sc = getVal(node.inputs[1]);
      var Zp = getVal(node.inputs[2]);
      var rank = outShape.length;
      var scS = computeStrides(Sc.shape);
      var blockSizes = new Array(rank);
      for (var d = 0; d < rank; d++) blockSizes[d] = (outShape[d] / Sc.shape[d]) | 0;
      var outS = computeStrides(outShape);
      var coords = new Array(rank);
      var out = new Array(outCount);
      for (var i = 0; i < outCount; i++) {
        flatToCoords(i, outS, coords);
        var pIdx = 0;
        for (var d = 0; d < rank; d++) pIdx += ((coords[d] / blockSizes[d]) | 0) * scS[d];
        var xv = toNum(X.data[i]);
        var zv = toNum(Zp.data[pIdx]);
        var sv = toNum(Sc.data[pIdx]);
        out[i] = (xv - zv) * sv;
      }
      return encodeBuffer(outType, out, outCount);
    }

    // 34. quantizeLinear(input, scale, zeroPoint) — supports per-tensor, per-axis & block-wise
    if (op === 'quantizeLinear') {
      var X = getVal(node.inputs[0]);
      var Sc = getVal(node.inputs[1]);
      var Zp = getVal(node.inputs[2]);
      var rank = outShape.length;
      var scS = computeStrides(Sc.shape);
      var blockSizes = new Array(rank);
      for (var d = 0; d < rank; d++) blockSizes[d] = (outShape[d] / Sc.shape[d]) | 0;
      var outS = computeStrides(outShape);
      var coords = new Array(rank);
      var out = new Array(outCount);
      var lo = -128, hi = 127;
      if (outType === 'uint8') { lo = 0; hi = 255; }
      else if (outType === 'int4') { lo = -8; hi = 7; }
      else if (outType === 'uint4') { lo = 0; hi = 15; }
      else if (outType === 'int32') { lo = -2147483648; hi = 2147483647; }
      else if (outType === 'uint32') { lo = 0; hi = 4294967295; }
      for (var i = 0; i < outCount; i++) {
        flatToCoords(i, outS, coords);
        var pIdx = 0;
        for (var d = 0; d < rank; d++) pIdx += ((coords[d] / blockSizes[d]) | 0) * scS[d];
        var xv = toNum(X.data[i]);
        var sv = toNum(Sc.data[pIdx]);
        var zv = toNum(Zp.data[pIdx]);
        var q = roundEven(xv / sv) + zv;
        if (Number.isNaN(q)) q = 0;
        if (q < lo) q = lo;
        if (q > hi) q = hi;
        out[i] = q;
      }
      return encodeBuffer(outType, out, outCount);
    }

    // 35. resample2d(input, {mode, scales, sizes, axes})
    if (op === 'resample2d') {
      var X = getVal(node.inputs[0]);
      var mode = opts.mode || 'nearest-neighbor';
      var axes = opts.axes || [2, 3];
      var a0 = axes[0], a1 = axes[1];
      var inShape = X.shape;
      var inS = computeStrides(inShape);
      var outS = computeStrides(outShape);
      var rank = outShape.length;
      var inH = inShape[a0], inW = inShape[a1];
      var outH = outShape[a0], outW = outShape[a1];
      var scaleH = outH / inH;
      var scaleW = outW / inW;
      var coords = new Array(rank);
      var inCoords = new Array(rank);
      var out = new Array(outCount);

      for (var i = 0; i < outCount; i++) {
        flatToCoords(i, outS, coords);
        for (var d = 0; d < rank; d++) inCoords[d] = coords[d];
        var oh = coords[a0];
        var ow = coords[a1];
        if (mode === 'nearest-neighbor') {
          // WebNN half-pixel coordinates clamped to [0, in-1], then ceil(coord - 0.5)
          // so ties (exact .5) select the smaller index.
          var cy = (oh + 0.5) / scaleH - 0.5;
          var cx = (ow + 0.5) / scaleW - 0.5;
          if (cy < 0) cy = 0;
          if (cy > inH - 1) cy = inH - 1;
          if (cx < 0) cx = 0;
          if (cx > inW - 1) cx = inW - 1;
          var ih = Math.ceil(cy - 0.5);
          var iw = Math.ceil(cx - 0.5);
          if (ih < 0) ih = 0;
          if (iw < 0) iw = 0;
          inCoords[a0] = ih;
          inCoords[a1] = iw;
          out[i] = X.data[dotCoords(inCoords, inS)];
        } else {
          // Bilinear half-pixel coordinate mapping
          var y = (oh + 0.5) / scaleH - 0.5;
          var x = (ow + 0.5) / scaleW - 0.5;
          var y0 = Math.max(0, Math.min(inH - 1, Math.floor(y)));
          var y1 = Math.max(0, Math.min(inH - 1, y0 + 1));
          var x0 = Math.max(0, Math.min(inW - 1, Math.floor(x)));
          var x1 = Math.max(0, Math.min(inW - 1, x0 + 1));
          var wy = Math.max(0, Math.min(1, y - Math.floor(y)));
          var wx = Math.max(0, Math.min(1, x - Math.floor(x)));
          if (y <= 0) { y0 = 0; y1 = 0; wy = 0; }
          else if (y >= inH - 1) { y0 = inH - 1; y1 = inH - 1; wy = 0; }
          if (x <= 0) { x0 = 0; x1 = 0; wx = 0; }
          else if (x >= inW - 1) { x0 = inW - 1; x1 = inW - 1; wx = 0; }
          inCoords[a0] = y0; inCoords[a1] = x0; var v00 = X.data[dotCoords(inCoords, inS)];
          inCoords[a0] = y0; inCoords[a1] = x1; var v01 = X.data[dotCoords(inCoords, inS)];
          inCoords[a0] = y1; inCoords[a1] = x0; var v10 = X.data[dotCoords(inCoords, inS)];
          inCoords[a0] = y1; inCoords[a1] = x1; var v11 = X.data[dotCoords(inCoords, inS)];
          var top = v00 * (1 - wx) + v01 * wx;
          var bot = v10 * (1 - wx) + v11 * wx;
          out[i] = top * (1 - wy) + bot * wy;
        }
      }
      return encodeBuffer(outType, out, outCount);
    }

    // 36. gruCell
    if (op === 'gruCell') {
      var X = getVal(node.inputs[0]);
      var W = getVal(node.inputs[1]);
      var R = getVal(node.inputs[2]);
      var H = getVal(node.inputs[3]);
      var B = node.inputs[4] ? getVal(node.inputs[4]) : null;
      var RB = node.inputs[5] ? getVal(node.inputs[5]) : null;
      var batch = X.shape[0];
      var inSize = X.shape[1];
      var hidden = opts.hiddenSize;
      var resetAfter = opts.resetAfter !== false;
      var layout = opts.layout || 'zrn';
      var acts = opts.activations || ['sigmoid', 'tanh'];
      var out = runGruStep(X.data, 0, W.data, 0, R.data, 0, H.data, 0,
        B ? B.data : null, 0, RB ? RB.data : null, 0,
        batch, inSize, hidden, resetAfter, layout, acts);
      return encodeBuffer(outType, out, outCount);
    }

    // 37. gru (returns [finalHidden] or [finalHidden, allHidden])
    if (op === 'gru') {
      var X = getVal(node.inputs[0]);
      var W = getVal(node.inputs[1]);
      var R = getVal(node.inputs[2]);
      var B = node.inputs[3] ? getVal(node.inputs[3]) : null;
      var RB = node.inputs[4] ? getVal(node.inputs[4]) : null;
      var H0 = node.inputs[5] ? getVal(node.inputs[5]) : null;
      var steps = opts.steps;
      var batch = X.shape[1];
      var inSize = X.shape[2];
      var hidden = opts.hiddenSize;
      var resetAfter = opts.resetAfter !== false;
      var returnSeq = !!opts.returnSequence;
      var dir = opts.direction || 'forward';
      var layout = opts.layout || 'zrn';
      var acts = opts.activations || ['sigmoid', 'tanh'];
      var numDirs = dir === 'both' ? 2 : 1;
      var finalOut = new Array(numDirs * batch * hidden);
      var seqOut = returnSeq ? new Array(steps * numDirs * batch * hidden) : null;

      for (var d = 0; d < numDirs; d++) {
        var reverseDir = (dir === 'backward') || (dir === 'both' && d === 1);
        var hCur = new Array(batch * hidden);
        if (H0) {
          var h0Off = d * batch * hidden;
          for (var i = 0; i < batch * hidden; i++) hCur[i] = H0.data[h0Off + i];
        } else {
          hCur.fill(0);
        }
        var wOff = d * 3 * hidden * inSize;
        var rOff = d * 3 * hidden * hidden;
        var bOff = d * 3 * hidden;
        for (var s = 0; s < steps; s++) {
          var t = reverseDir ? (steps - 1 - s) : s;
          hCur = runGruStep(X.data, t * batch * inSize, W.data, wOff, R.data, rOff,
            hCur, 0, B ? B.data : null, bOff, RB ? RB.data : null, bOff,
            batch, inSize, hidden, resetAfter, layout, acts);
          if (seqOut) {
            var dst = (t * numDirs + d) * batch * hidden;
            for (var i = 0; i < batch * hidden; i++) seqOut[dst + i] = hCur[i];
          }
        }
        var fDst = d * batch * hidden;
        for (var i = 0; i < batch * hidden; i++) finalOut[fDst + i] = hCur[i];
      }
      var res = [encodeBuffer(X.dataType, finalOut, finalOut.length)];
      if (returnSeq) res.push(encodeBuffer(X.dataType, seqOut, seqOut.length));
      return res;
    }

    // 38. lstmCell (returns [hiddenOut, cellOut])
    if (op === 'lstmCell') {
      var X = getVal(node.inputs[0]);
      var W = getVal(node.inputs[1]);
      var R = getVal(node.inputs[2]);
      var H = getVal(node.inputs[3]);
      var C = getVal(node.inputs[4]);
      var B = node.inputs[5] ? getVal(node.inputs[5]) : null;
      var RB = node.inputs[6] ? getVal(node.inputs[6]) : null;
      var P = node.inputs[7] ? getVal(node.inputs[7]) : null;
      var batch = X.shape[0];
      var inSize = X.shape[1];
      var hidden = opts.hiddenSize;
      var layout = opts.layout || 'iofg';
      var acts = opts.activations || ['sigmoid', 'tanh', 'tanh'];
      var stepRes = runLstmStep(X.data, 0, W.data, 0, R.data, 0, H.data, 0, C.data, 0,
        B ? B.data : null, 0, RB ? RB.data : null, 0, P ? P.data : null, 0,
        batch, inSize, hidden, layout, acts);
      return [
        encodeBuffer(X.dataType, stepRes.h, stepRes.h.length),
        encodeBuffer(X.dataType, stepRes.c, stepRes.c.length)
      ];
    }

    // 39. lstm (returns [finalH, finalC] or [finalH, finalC, seqH])
    if (op === 'lstm') {
      var X = getVal(node.inputs[0]);
      var W = getVal(node.inputs[1]);
      var R = getVal(node.inputs[2]);
      var B = node.inputs[3] ? getVal(node.inputs[3]) : null;
      var RB = node.inputs[4] ? getVal(node.inputs[4]) : null;
      var P = node.inputs[5] ? getVal(node.inputs[5]) : null;
      var H0 = node.inputs[6] ? getVal(node.inputs[6]) : null;
      var C0 = node.inputs[7] ? getVal(node.inputs[7]) : null;
      var steps = opts.steps;
      var batch = X.shape[1];
      var inSize = X.shape[2];
      var hidden = opts.hiddenSize;
      var returnSeq = !!opts.returnSequence;
      var dir = opts.direction || 'forward';
      var layout = opts.layout || 'iofg';
      var acts = opts.activations || ['sigmoid', 'tanh', 'tanh'];
      var numDirs = dir === 'both' ? 2 : 1;
      var finalH = new Array(numDirs * batch * hidden);
      var finalC = new Array(numDirs * batch * hidden);
      var seqH = returnSeq ? new Array(steps * numDirs * batch * hidden) : null;

      for (var d = 0; d < numDirs; d++) {
        var reverseDir = (dir === 'backward') || (dir === 'both' && d === 1);
        var hCur = new Array(batch * hidden);
        var cCur = new Array(batch * hidden);
        if (H0) {
          for (var i = 0; i < batch * hidden; i++) hCur[i] = H0.data[d * batch * hidden + i];
        } else hCur.fill(0);
        if (C0) {
          for (var i = 0; i < batch * hidden; i++) cCur[i] = C0.data[d * batch * hidden + i];
        } else cCur.fill(0);
        var wOff = d * 4 * hidden * inSize;
        var rOff = d * 4 * hidden * hidden;
        var bOff = d * 4 * hidden;
        var pOff = d * 3 * hidden;
        for (var s = 0; s < steps; s++) {
          var t = reverseDir ? (steps - 1 - s) : s;
          var stepRes = runLstmStep(X.data, t * batch * inSize, W.data, wOff, R.data, rOff,
            hCur, 0, cCur, 0, B ? B.data : null, bOff, RB ? RB.data : null, bOff,
            P ? P.data : null, pOff, batch, inSize, hidden, layout, acts);
          hCur = stepRes.h;
          cCur = stepRes.c;
          if (seqH) {
            var dst = (t * numDirs + d) * batch * hidden;
            for (var i = 0; i < batch * hidden; i++) seqH[dst + i] = hCur[i];
          }
        }
        var fDst = d * batch * hidden;
        for (var i = 0; i < batch * hidden; i++) {
          finalH[fDst + i] = hCur[i];
          finalC[fDst + i] = cCur[i];
        }
      }
      var res = [
        encodeBuffer(X.dataType, finalH, finalH.length),
        encodeBuffer(X.dataType, finalC, finalC.length)
      ];
      if (returnSeq) res.push(encodeBuffer(X.dataType, seqH, seqH.length));
      return res;
    }

    throw new Error('Unsupported WebNN op: ' + op);
  }

  function runGruStep(xData, xOff, wData, wOff, rData, rOff, hData, hOff,
      bData, bOff, rbData, rbOff, batch, inSize, hidden, resetAfter, layout, acts) {
    var zIdx = layout === 'zrn' ? 0 : 1;
    var rIdx = layout === 'zrn' ? 1 : 0;
    var nIdx = 2;
    var fAct = acts[0] || 'sigmoid';
    var gAct = acts[1] || 'tanh';
    var out = new Array(batch * hidden);
    for (var b = 0; b < batch; b++) {
      var xBase = xOff + b * inSize;
      var hBase = hOff + b * hidden;
      var zGate = new Array(hidden);
      var rGate = new Array(hidden);
      for (var h = 0; h < hidden; h++) {
        // z gate
        var zr = zIdx * hidden + h;
        var sumZ = (bData ? bData[bOff + zr] : 0) + (rbData ? rbData[rbOff + zr] : 0);
        for (var k = 0; k < inSize; k++) sumZ += xData[xBase + k] * wData[wOff + zr * inSize + k];
        for (var k = 0; k < hidden; k++) sumZ += hData[hBase + k] * rData[rOff + zr * hidden + k];
        zGate[h] = applyActivation(fAct, sumZ);
        // r gate
        var rr = rIdx * hidden + h;
        var sumR = (bData ? bData[bOff + rr] : 0) + (rbData ? rbData[rbOff + rr] : 0);
        for (var k = 0; k < inSize; k++) sumR += xData[xBase + k] * wData[wOff + rr * inSize + k];
        for (var k = 0; k < hidden; k++) sumR += hData[hBase + k] * rData[rOff + rr * hidden + k];
        rGate[h] = applyActivation(fAct, sumR);
      }
      for (var h = 0; h < hidden; h++) {
        var nr = nIdx * hidden + h;
        var wxN = (bData ? bData[bOff + nr] : 0);
        for (var k = 0; k < inSize; k++) wxN += xData[xBase + k] * wData[wOff + nr * inSize + k];
        var rhN = 0;
        if (resetAfter) {
          rhN = rbData ? rbData[rbOff + nr] : 0;
          for (var k = 0; k < hidden; k++) rhN += hData[hBase + k] * rData[rOff + nr * hidden + k];
          rhN *= rGate[h];
        } else {
          rhN = rbData ? rbData[rbOff + nr] : 0;
          for (var k = 0; k < hidden; k++) rhN += (rGate[k] * hData[hBase + k]) * rData[rOff + nr * hidden + k];
        }
        var nGate = applyActivation(gAct, wxN + rhN);
        out[b * hidden + h] = (1 - zGate[h]) * nGate + zGate[h] * hData[hBase + h];
      }
    }
    return out;
  }

  function runLstmStep(xData, xOff, wData, wOff, rData, rOff, hData, hOff, cData, cOff,
      bData, bOff, rbData, rbOff, pData, pOff, batch, inSize, hidden, layout, acts) {
    // iofg: [i=0, o=1, f=2, g=3]; ifgo: [i=0, f=1, g=2, o=3]
    var iIdx = 0;
    var oIdx = layout === 'iofg' ? 1 : 3;
    var fIdx = layout === 'iofg' ? 2 : 1;
    var gIdx = layout === 'iofg' ? 3 : 2;
    var fAct = acts[0] || 'sigmoid';
    var gAct = acts[1] || 'tanh';
    var hAct = acts[2] || 'tanh';
    var hOut = new Array(batch * hidden);
    var cOut = new Array(batch * hidden);
    for (var b = 0; b < batch; b++) {
      var xBase = xOff + b * inSize;
      var hBase = hOff + b * hidden;
      var cBase = cOff + b * hidden;
      for (var h = 0; h < hidden; h++) {
        var gates = [0, 0, 0, 0];
        for (var g = 0; g < 4; g++) {
          var row = g * hidden + h;
          var s = (bData ? bData[bOff + row] : 0) + (rbData ? rbData[rbOff + row] : 0);
          for (var k = 0; k < inSize; k++) s += xData[xBase + k] * wData[wOff + row * inSize + k];
          for (var k = 0; k < hidden; k++) s += hData[hBase + k] * rData[rOff + row * hidden + k];
          gates[g] = s;
        }
        var prevC = cData[cBase + h];
        // peepholeWeight layout: [i, o, f] * hiddenSize (WebNN spec)
        var pI = pData ? pData[pOff + h] * prevC : 0;
        var pO = pData ? pData[pOff + hidden + h] : 0;
        var pF = pData ? pData[pOff + 2 * hidden + h] * prevC : 0;
        var iGate = applyActivation(fAct, gates[iIdx] + pI);
        var fGate = applyActivation(fAct, gates[fIdx] + pF);
        var gGate = applyActivation(gAct, gates[gIdx]);
        var newC = fGate * prevC + iGate * gGate;
        var oGate = applyActivation(fAct, gates[oIdx] + pO * newC);
        var newH = oGate * applyActivation(hAct, newC);
        cOut[b * hidden + h] = newC;
        hOut[b * hidden + h] = newH;
      }
    }
    return { h: hOut, c: cOut };
  }

  Object.defineProperty(globalThis, '__zwWebNNExecOp', {
    value: execOp, writable: false, enumerable: false, configurable: true
  });
  Object.defineProperty(globalThis, '__zwWebNNCodec', {
    value: {
      sizeOfShape: sizeOfShape,
      byteLengthFor: byteLengthFor,
      decodeBuffer: decodeBuffer,
      encodeBuffer: encodeBuffer,
      castSingleValue: castSingleValue,
      isBigIntType: isBigIntType,
      isIntType: isIntType,
      isFloatType: isFloatType
    },
    writable: false, enumerable: false, configurable: true
  });
})();
