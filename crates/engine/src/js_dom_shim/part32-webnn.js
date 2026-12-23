// ============================================================================
// part32-webnn.js — W3C Web Neural Network (WebNN) API
// https://www.w3.org/TR/webnn/
// ============================================================================
// [SecureContext, Exposed=(Window, Worker)]:
//   ML, MLContext, MLGraph, MLOperand, MLTensor, MLGraphBuilder
//   Navigator.prototype.ml / WorkerNavigator.prototype.ml ([SameObject])
// Delegates tensor operator execution to part33-webnn-ops.js (__zwWebNNExecOp).
(function () {
  if (typeof globalThis.ML === 'function') return;
  if (globalThis.isSecureContext !== true) return;

  var _mlBrand = {};
  var _ctxBrand = {};
  var _graphBrand = {};
  var _opBrand = {};
  var _tensorBrand = {};
  var _builderBrand = {};

  var MAX_TENSOR_BYTE_LENGTH = 1073741824; // 1 GiB (divisible by 4 & 8)
  var MAX_RANK = 8;

  var ALL_DTYPES = ['float32', 'float16', 'int32', 'uint32', 'int64', 'uint64', 'int8', 'uint8'];
  var ALL_SPEC_DTYPES = {
    'float32': true, 'float16': true, 'int32': true, 'uint32': true,
    'int64': true, 'uint64': true, 'int8': true, 'uint8': true,
    'bfloat16': true, 'float8e4m3': true, 'int4': true, 'uint4': true
  };
  var SUPPORTED_INPUT_DTYPES = ['float32', 'float16', 'int32', 'uint32', 'int64', 'uint64', 'int8', 'uint8'];
  var FLOAT_DTYPES = ['float32', 'float16'];
  var SIGNED_DTYPES = ['float32', 'float16', 'int32', 'int64', 'int8'];
  var FLOAT_AND_SIGNED_INT_DTYPES = ['float32', 'float16', 'int32', 'int64', 'int8'];
  var INDEX_DTYPES = ['int32', 'uint32', 'int64'];
  var QUANT_INT_DTYPES = ['int8', 'uint8', 'int32', 'int4', 'uint4'];
  var DEQUANT_INT_DTYPES = ['int8', 'uint8', 'int32', 'int4', 'uint4'];

  var POWER_PREFS = { 'default': true, 'high-performance': true, 'low-power': true };
  var DEVICE_TYPES = { 'cpu': true, 'gpu': true, 'npu': true };
  var INPUT_LAYOUTS = { 'nchw': true, 'nhwc': true };
  var CONV_FILTER_LAYOUTS = { 'oihw': true, 'hwio': true, 'ohwi': true, 'ihwo': true };
  var CONVT_FILTER_LAYOUTS = { 'iohw': true, 'hwoi': true, 'ohwi': true };
  var PAD_MODES = { 'constant': true, 'edge': true, 'reflection': true };
  var ROUNDING_TYPES = { 'floor': true, 'ceil': true };
  var INTERP_MODES = { 'nearest-neighbor': true, 'linear': true };
  var GRU_LAYOUTS = { 'zrn': true, 'rzn': true };
  var LSTM_LAYOUTS = { 'iofg': true, 'ifgo': true };
  var RNN_DIRS = { 'forward': true, 'backward': true, 'both': true };
  var RNN_ACTS = { 'relu': true, 'sigmoid': true, 'tanh': true };

  function makeDomErr(name, msg) {
    if (typeof DOMException === 'function') return new DOMException(msg, name);
    var e = new Error(msg);
    e.name = name;
    return e;
  }

  function opError(label, msg) {
    var prefix = (label !== undefined && label !== null && String(label).length > 0)
      ? ('[' + String(label) + '] ')
      : '';
    return new TypeError(prefix + msg);
  }

  function setFnMeta(fn, name, length) {
    try { Object.defineProperty(fn, 'name', { value: name, configurable: true }); } catch (_e) {}
    if (length !== undefined) {
      try { Object.defineProperty(fn, 'length', { value: length, configurable: true }); } catch (_e) {}
    }
    return fn;
  }

  function defineROProp(proto, name, getter) {
    setFnMeta(getter, 'get ' + name, 0);
    Object.defineProperty(proto, name, {
      enumerable: true, configurable: true, get: getter
    });
  }

  function defineMethod(proto, name, fn, length) {
    setFnMeta(fn, name, length);
    Object.defineProperty(proto, name, {
      value: fn, writable: true, enumerable: true, configurable: true
    });
  }

  function setTag(proto, tag) {
    if (typeof Symbol === 'function' && Symbol.toStringTag) {
      Object.defineProperty(proto, Symbol.toStringTag, {
        value: tag, writable: false, enumerable: false, configurable: true
      });
    }
  }

  function sealProto(ctor) {
    Object.defineProperty(ctor, 'prototype', {
      value: ctor.prototype, writable: false, enumerable: false, configurable: false
    });
  }

  // --- WebIDL type conversions ---
  function toEnforceRangeUnsignedLong(val, label, fieldName) {
    if (typeof val === 'bigint' || typeof val === 'symbol') {
      throw opError(label, fieldName + ' cannot be converted to unsigned long');
    }
    var n = Number(val);
    if (!Number.isFinite(n)) throw opError(label, fieldName + ' must be finite');
    var t = Math.trunc(n);
    if (t < 0 || t > 4294967295) {
      throw opError(label, fieldName + ' out of unsigned long range: ' + n);
    }
    return t;
  }

  function toEnforceRangeLong(val, label, fieldName) {
    if (typeof val === 'bigint' || typeof val === 'symbol') {
      throw opError(label, fieldName + ' cannot be converted to long');
    }
    var n = Number(val);
    if (!Number.isFinite(n)) throw opError(label, fieldName + ' must be finite');
    var t = Math.trunc(n);
    if (t < -2147483648 || t > 2147483647) {
      throw opError(label, fieldName + ' out of long range: ' + n);
    }
    return t;
  }

  function toUnsignedLongSequence(seq, label, fieldName) {
    if (seq === null || seq === undefined || typeof seq !== 'object' || typeof seq[Symbol.iterator] !== 'function') {
      throw opError(label, fieldName + ' must be a sequence');
    }
    var arr = Array.from(seq);
    var out = new Array(arr.length);
    for (var i = 0; i < arr.length; i++) {
      out[i] = toEnforceRangeUnsignedLong(arr[i], label, fieldName + '[' + i + ']');
    }
    return out;
  }

  function toFloatSequence(seq, label, fieldName) {
    if (seq === null || seq === undefined || typeof seq !== 'object' || typeof seq[Symbol.iterator] !== 'function') {
      throw opError(label, fieldName + ' must be a sequence');
    }
    var arr = Array.from(seq);
    var out = new Array(arr.length);
    for (var i = 0; i < arr.length; i++) {
      if (typeof arr[i] === 'bigint' || typeof arr[i] === 'symbol') {
        throw opError(label, fieldName + '[' + i + '] is not a float');
      }
      var n = Number(arr[i]);
      if (!Number.isFinite(n)) throw opError(label, fieldName + '[' + i + '] must be finite');
      out[i] = Math.fround(n);
    }
    return out;
  }

  function toDouble(val, label, fieldName, allowUnrestricted) {
    if (typeof val === 'bigint' || typeof val === 'symbol') {
      throw opError(label, fieldName + ' must be a number');
    }
    var n = Number(val);
    if (!allowUnrestricted && !Number.isFinite(n)) {
      throw opError(label, fieldName + ' must be finite');
    }
    return n;
  }

  function toEnum(val, validMap, label, fieldName) {
    var s = String(val);
    if (!validMap[s]) throw opError(label, 'Invalid ' + fieldName + ': ' + s);
    return s;
  }

  function toMLNumber(val, dtype, label, fieldName) {
    if (typeof val === 'symbol') throw opError(label, fieldName + ' cannot be a symbol');
    if (dtype === 'int64' || dtype === 'uint64') {
      var b;
      if (typeof val === 'bigint') {
        b = val;
      } else {
        var n = Number(val);
        if (!Number.isFinite(n)) throw opError(label, fieldName + ' must be finite for ' + dtype);
        b = BigInt(Math.trunc(n));
      }
      if (dtype === 'int64') {
        if (b < -9223372036854775808n) b = -9223372036854775808n;
        if (b > 9223372036854775807n) b = 9223372036854775807n;
      } else {
        if (b < 0n) b = 0n;
        if (b > 18446744073709551615n) b = 18446744073709551615n;
      }
      return b;
    }
    if (typeof val === 'bigint') {
      throw opError(label, fieldName + ' BigInt is only allowed for int64/uint64');
    }
    var num = Number(val);
    if (dtype === 'float32') return Math.fround(num);
    if (dtype === 'float16') return num;
    if (Number.isNaN(num)) return 0;
    var t = Math.trunc(num);
    if (dtype === 'int32') return Math.max(-2147483648, Math.min(2147483647, t));
    if (dtype === 'uint32') return Math.max(0, Math.min(4294967295, t));
    if (dtype === 'int8') return Math.max(-128, Math.min(127, t));
    if (dtype === 'uint8') return Math.max(0, Math.min(255, t));
    if (dtype === 'int4') return Math.max(-8, Math.min(7, t));
    if (dtype === 'uint4') return Math.max(0, Math.min(15, t));
    return num;
  }

  function validateBufferViewType(source, dtype, label) {
    if (!ArrayBuffer.isView(source) || source instanceof DataView || source instanceof Uint8Array) return;
    if (dtype === 'float32' && !(source instanceof Float32Array)) {
      throw opError(label, 'Expected Float32Array for float32');
    }
    if (dtype === 'float16') {
      var okF16 = (typeof Float16Array === 'function' && source instanceof Float16Array) || (source instanceof Uint16Array);
      if (!okF16) throw opError(label, 'Expected Float16Array or Uint16Array for float16');
    }
    if (dtype === 'int32' && !(source instanceof Int32Array)) throw opError(label, 'Expected Int32Array for int32');
    if (dtype === 'uint32' && !(source instanceof Uint32Array)) throw opError(label, 'Expected Uint32Array for uint32');
    if (dtype === 'int64' && !(source instanceof BigInt64Array)) throw opError(label, 'Expected BigInt64Array for int64');
    if (dtype === 'uint64' && !(source instanceof BigUint64Array)) throw opError(label, 'Expected BigUint64Array for uint64');
    if (dtype === 'int8' && !(source instanceof Int8Array)) throw opError(label, 'Expected Int8Array for int8');
    if ((dtype === 'uint8' || dtype === 'int4' || dtype === 'uint4') && !(source instanceof Uint8Array)) {
      throw opError(label, 'Expected Uint8Array for ' + dtype);
    }
  }

  function extractBufferBytes(source, label) {
    if (source instanceof ArrayBuffer || (typeof SharedArrayBuffer === 'function' && source instanceof SharedArrayBuffer)) {
      if (source.byteLength === 0 && source.detached) {
        throw opError(label, 'Buffer is detached');
      }
      var u8 = new Uint8Array(source);
      var copy = new Uint8Array(u8.length);
      copy.set(u8);
      return copy.buffer;
    }
    if (ArrayBuffer.isView(source)) {
      if (source.buffer && source.buffer.detached) {
        throw opError(label, 'Buffer is detached');
      }
      var view = new Uint8Array(source.buffer, source.byteOffset, source.byteLength);
      var out = new Uint8Array(view.length);
      out.set(view);
      return out.buffer;
    }
    throw opError(label, 'Expected an ArrayBuffer or ArrayBufferView');
  }

  function validateDescriptor(desc, label, allowedDtypes, maxRank) {
    if (!desc || typeof desc !== 'object') {
      throw opError(label, 'Descriptor must be an object');
    }
    if (!('dataType' in desc) || desc.dataType === undefined) {
      throw opError(label, 'Descriptor missing required dataType');
    }
    var dtype = String(desc.dataType);
    if (!ALL_SPEC_DTYPES[dtype]) {
      throw opError(label, 'Invalid dataType: ' + dtype);
    }
    if (allowedDtypes && allowedDtypes.indexOf(dtype) === -1) {
      throw opError(label, 'Unsupported dataType: ' + dtype);
    }
    if (!('shape' in desc) || desc.shape === undefined) {
      throw opError(label, 'Descriptor missing required shape');
    }
    var shape = toUnsignedLongSequence(desc.shape, label, 'shape');
    var rkMax = maxRank !== undefined ? maxRank : MAX_RANK;
    if (shape.length > rkMax) {
      throw opError(label, 'Shape rank ' + shape.length + ' exceeds maximum ' + rkMax);
    }
    var count = 1;
    for (var i = 0; i < shape.length; i++) {
      if (shape[i] === 0) {
        throw opError(label, 'Empty dimension (size 0) is not supported');
      }
      count *= shape[i];
      if (!Number.isSafeInteger(count) || count > MAX_TENSOR_BYTE_LENGTH * 2) {
        throw opError(label, 'Tensor element count overflow');
      }
    }
    var bl = globalThis.__zwWebNNCodec.byteLengthFor(dtype, shape);
    if (bl > MAX_TENSOR_BYTE_LENGTH) {
      throw opError(label, 'Tensor byte length ' + bl + ' exceeds maxTensorByteLength ' + MAX_TENSOR_BYTE_LENGTH);
    }
    return { dataType: dtype, shape: shape, byteLength: bl, count: count };
  }

  function checkOutputByteLength(dtype, shape, label) {
    var count = 1;
    for (var i = 0; i < shape.length; i++) {
      if (shape[i] <= 0 || !Number.isSafeInteger(shape[i])) {
        throw opError(label, 'Invalid output dimension: ' + shape[i]);
      }
      count *= shape[i];
      if (!Number.isSafeInteger(count) || count > MAX_TENSOR_BYTE_LENGTH * 2) {
        throw opError(label, 'Output tensor byte length exceeds limit');
      }
    }
    var bl = globalThis.__zwWebNNCodec.byteLengthFor(dtype, shape);
    if (bl > MAX_TENSOR_BYTE_LENGTH) {
      throw opError(label, 'Output tensor byte length ' + bl + ' exceeds maxTensorByteLength ' + MAX_TENSOR_BYTE_LENGTH);
    }
    return bl;
  }

  function broadcastShapes(sA, sB, label) {
    var rA = sA.length, rB = sB.length;
    var r = Math.max(rA, rB);
    var out = new Array(r);
    for (var i = 0; i < r; i++) {
      var dA = i < r - rA ? 1 : sA[i - (r - rA)];
      var dB = i < r - rB ? 1 : sB[i - (r - rB)];
      if (dA !== dB && dA !== 1 && dB !== 1) {
        throw opError(label, 'Shapes [' + sA.join(',') + '] and [' + sB.join(',') + '] are not broadcastable');
      }
      out[i] = Math.max(dA, dB);
    }
    return out;
  }

  // --- opSupportLimits factory ---
  function lim(dts, minR, maxR) {
    return { dataTypes: dts.slice(), rankRange: { min: minR, max: maxR } };
  }
  function singleLim(inDts, outDts, minR, maxR, outMinR, outMaxR) {
    return {
      input: lim(inDts, minR, maxR),
      output: lim(outDts || inDts, outMinR !== undefined ? outMinR : minR, outMaxR !== undefined ? outMaxR : maxR)
    };
  }
  function binaryLim(inDts, outDts, minR, maxR) {
    return {
      a: lim(inDts, minR, maxR),
      b: lim(inDts, minR, maxR),
      output: lim(outDts || inDts, minR, maxR)
    };
  }

  function buildOpSupportLimits() {
    var all = SUPPORTED_INPUT_DTYPES;
    var flt = FLOAT_DTYPES;
    var sgn = SIGNED_DTYPES;
    var u8 = ['uint8'];
    var idx = INDEX_DTYPES;
    var castDts = ['float32', 'float16', 'int32', 'uint32', 'int64', 'uint64', 'int8', 'uint8'];
    var qDts = ['int8', 'uint8', 'int32', 'int4', 'uint4'];
    var deqInDts = ['int8', 'uint8', 'int32', 'int4', 'uint4'];
    return {
      preferredInputLayout: 'nchw',
      maxTensorByteLength: MAX_TENSOR_BYTE_LENGTH,
      input: lim(all, 0, MAX_RANK),
      constant: lim(all, 0, MAX_RANK),
      output: lim(all, 0, MAX_RANK),

      argMin: singleLim(all, ['int32', 'int64'], 1, MAX_RANK, 0, MAX_RANK),
      argMax: singleLim(all, ['int32', 'int64'], 1, MAX_RANK, 0, MAX_RANK),
      batchNormalization: {
        input: lim(flt, 1, MAX_RANK),
        mean: lim(flt, 1, 1),
        variance: lim(flt, 1, 1),
        scale: lim(flt, 1, 1),
        bias: lim(flt, 1, 1),
        output: lim(flt, 1, MAX_RANK)
      },
      cast: singleLim(castDts, castDts, 0, MAX_RANK),
      clamp: singleLim(all, all, 0, MAX_RANK),
      concat: { inputs: lim(all, 1, MAX_RANK), output: lim(all, 1, MAX_RANK) },
      conv2d: {
        input: lim(flt, 4, 4), filter: lim(flt, 4, 4), bias: lim(flt, 1, 1), output: lim(flt, 4, 4)
      },
      convTranspose2d: {
        input: lim(flt, 4, 4), filter: lim(flt, 4, 4), bias: lim(flt, 1, 1), output: lim(flt, 4, 4)
      },
      cumulativeSum: singleLim(['float32', 'float16', 'int32', 'uint32', 'int64', 'uint64'], null, 1, MAX_RANK),

      add: binaryLim(all, all, 0, MAX_RANK),
      sub: binaryLim(all, all, 0, MAX_RANK),
      mul: binaryLim(all, all, 0, MAX_RANK),
      div: binaryLim(all, all, 0, MAX_RANK),
      max: binaryLim(all, all, 0, MAX_RANK),
      min: binaryLim(all, all, 0, MAX_RANK),
      pow: binaryLim(['float32', 'float16', 'int32', 'uint32', 'int64', 'uint64'], null, 0, MAX_RANK),

      equal: binaryLim(all, u8, 0, MAX_RANK),
      notEqual: binaryLim(all, u8, 0, MAX_RANK),
      greater: binaryLim(all, u8, 0, MAX_RANK),
      greaterOrEqual: binaryLim(all, u8, 0, MAX_RANK),
      lesser: binaryLim(all, u8, 0, MAX_RANK),
      lesserOrEqual: binaryLim(all, u8, 0, MAX_RANK),
      logicalNot: { a: lim(u8, 0, MAX_RANK), output: lim(u8, 0, MAX_RANK) },
      logicalAnd: binaryLim(u8, u8, 0, MAX_RANK),
      logicalOr: binaryLim(u8, u8, 0, MAX_RANK),
      logicalXor: binaryLim(u8, u8, 0, MAX_RANK),
      isNaN: { a: lim(flt, 0, MAX_RANK), output: lim(u8, 0, MAX_RANK) },
      isInfinite: { a: lim(flt, 0, MAX_RANK), output: lim(u8, 0, MAX_RANK) },

      abs: singleLim(sgn, sgn, 0, MAX_RANK),
      ceil: singleLim(flt, flt, 0, MAX_RANK),
      cos: singleLim(flt, flt, 0, MAX_RANK),
      erf: singleLim(flt, flt, 0, MAX_RANK),
      exp: singleLim(flt, flt, 0, MAX_RANK),
      floor: singleLim(flt, flt, 0, MAX_RANK),
      identity: singleLim(all, all, 0, MAX_RANK),
      log: singleLim(flt, flt, 0, MAX_RANK),
      neg: singleLim(sgn, sgn, 0, MAX_RANK),
      reciprocal: singleLim(flt, flt, 0, MAX_RANK),
      roundEven: singleLim(flt, flt, 0, MAX_RANK),
      sin: singleLim(flt, flt, 0, MAX_RANK),
      sign: singleLim(sgn, sgn, 0, MAX_RANK),
      sqrt: singleLim(flt, flt, 0, MAX_RANK),
      tan: singleLim(flt, flt, 0, MAX_RANK),

      dequantizeLinear: {
        input: lim(deqInDts, 0, MAX_RANK),
        scale: lim(flt, 0, MAX_RANK),
        zeroPoint: lim(deqInDts, 0, MAX_RANK),
        output: lim(flt, 0, MAX_RANK)
      },
      quantizeLinear: {
        input: lim(flt, 0, MAX_RANK),
        scale: lim(flt, 0, MAX_RANK),
        zeroPoint: lim(qDts, 0, MAX_RANK),
        output: lim(qDts, 0, MAX_RANK)
      },

      elu: singleLim(flt, flt, 0, MAX_RANK),
      expand: singleLim(all, all, 0, MAX_RANK),
      gather: {
        input: lim(all, 1, MAX_RANK),
        indices: lim(idx, 0, MAX_RANK),
        output: lim(all, 0, MAX_RANK)
      },
      gatherElements: {
        input: lim(all, 1, MAX_RANK),
        indices: lim(idx, 1, MAX_RANK),
        output: lim(all, 1, MAX_RANK)
      },
      gatherND: {
        input: lim(all, 1, MAX_RANK),
        indices: lim(idx, 1, MAX_RANK),
        output: lim(all, 0, MAX_RANK)
      },
      gelu: singleLim(flt, flt, 0, MAX_RANK),
      gemm: {
        a: lim(flt, 2, 2), b: lim(flt, 2, 2), c: lim(flt, 0, 2), output: lim(flt, 2, 2)
      },
      gru: {
        input: lim(flt, 3, 3), weight: lim(flt, 3, 3), recurrentWeight: lim(flt, 3, 3),
        bias: lim(flt, 2, 2), recurrentBias: lim(flt, 2, 2), initialHiddenState: lim(flt, 3, 3),
        output0: lim(flt, 3, 3), output1: lim(flt, 4, 4)
      },
      gruCell: {
        input: lim(flt, 2, 2), weight: lim(flt, 2, 2), recurrentWeight: lim(flt, 2, 2),
        hiddenState: lim(flt, 2, 2), bias: lim(flt, 1, 1), recurrentBias: lim(flt, 1, 1),
        output: lim(flt, 2, 2)
      },
      hardSigmoid: singleLim(flt, flt, 0, MAX_RANK),
      hardSwish: singleLim(flt, flt, 0, MAX_RANK),
      instanceNormalization: {
        input: lim(flt, 4, 4), scale: lim(flt, 1, 1), bias: lim(flt, 1, 1), output: lim(flt, 4, 4)
      },
      layerNormalization: {
        input: lim(flt, 0, MAX_RANK), scale: lim(flt, 0, MAX_RANK), bias: lim(flt, 0, MAX_RANK), output: lim(flt, 0, MAX_RANK)
      },
      leakyRelu: singleLim(flt, flt, 0, MAX_RANK),
      linear: singleLim(flt, flt, 0, MAX_RANK),
      lstm: {
        input: lim(flt, 3, 3), weight: lim(flt, 3, 3), recurrentWeight: lim(flt, 3, 3),
        bias: lim(flt, 2, 2), recurrentBias: lim(flt, 2, 2), peepholeWeight: lim(flt, 2, 2),
        initialHiddenState: lim(flt, 3, 3), initialCellState: lim(flt, 3, 3),
        output0: lim(flt, 3, 3), output1: lim(flt, 3, 3), output2: lim(flt, 4, 4)
      },
      lstmCell: {
        input: lim(flt, 2, 2), weight: lim(flt, 2, 2), recurrentWeight: lim(flt, 2, 2),
        hiddenState: lim(flt, 2, 2), cellState: lim(flt, 2, 2),
        bias: lim(flt, 1, 1), recurrentBias: lim(flt, 1, 1), peepholeWeight: lim(flt, 1, 1),
        output0: lim(flt, 2, 2), output1: lim(flt, 2, 2)
      },
      matmul: binaryLim(flt, flt, 2, MAX_RANK),
      pad: singleLim(all, all, 0, MAX_RANK),
      averagePool2d: singleLim(flt, flt, 4, 4),
      l2Pool2d: singleLim(flt, flt, 4, 4),
      maxPool2d: singleLim(all, all, 4, 4),
      prelu: { input: lim(sgn, 0, MAX_RANK), slope: lim(sgn, 0, MAX_RANK), output: lim(sgn, 0, MAX_RANK) },
      reduceL1: singleLim(all, all, 0, MAX_RANK),
      reduceL2: singleLim(flt, flt, 0, MAX_RANK),
      reduceLogSum: singleLim(flt, flt, 0, MAX_RANK),
      reduceLogSumExp: singleLim(flt, flt, 0, MAX_RANK),
      reduceMax: singleLim(all, all, 0, MAX_RANK),
      reduceMean: singleLim(flt, flt, 0, MAX_RANK),
      reduceMin: singleLim(all, all, 0, MAX_RANK),
      reduceProduct: singleLim(all, all, 0, MAX_RANK),
      reduceSum: singleLim(all, all, 0, MAX_RANK),
      reduceSumSquare: singleLim(all, all, 0, MAX_RANK),
      relu: singleLim(sgn, sgn, 0, MAX_RANK),
      resample2d: singleLim(flt, flt, 4, 4),
      reshape: singleLim(all, all, 0, MAX_RANK),
      reverse: singleLim(all, all, 0, MAX_RANK),
      scatterElements: {
        input: lim(all, 1, MAX_RANK), indices: lim(idx, 1, MAX_RANK),
        updates: lim(all, 1, MAX_RANK), output: lim(all, 1, MAX_RANK)
      },
      scatterND: {
        input: lim(all, 1, MAX_RANK), indices: lim(idx, 1, MAX_RANK),
        updates: lim(all, 0, MAX_RANK), output: lim(all, 1, MAX_RANK)
      },
      sigmoid: singleLim(flt, flt, 0, MAX_RANK),
      slice: singleLim(all, all, 0, MAX_RANK),
      softmax: singleLim(flt, flt, 1, MAX_RANK),
      softplus: singleLim(flt, flt, 0, MAX_RANK),
      softsign: singleLim(flt, flt, 0, MAX_RANK),
      split: { input: lim(all, 1, MAX_RANK), outputs: lim(all, 1, MAX_RANK) },
      tanh: singleLim(flt, flt, 0, MAX_RANK),
      tile: singleLim(all, all, 0, MAX_RANK),
      transpose: singleLim(all, all, 0, MAX_RANK),
      triangular: singleLim(all, all, 2, MAX_RANK),
      where: {
        condition: lim(u8, 0, MAX_RANK), trueValue: lim(all, 0, MAX_RANK),
        falseValue: lim(all, 0, MAX_RANK), output: lim(all, 0, MAX_RANK)
      }
    };
  }

  // =========================================================================
  // MLOperand
  // =========================================================================
  function MLOperand(brand, builder, dataType, shape, kind, meta) {
    if (brand !== _opBrand) throw new TypeError('Illegal constructor');
    Object.defineProperty(this, '_zwOp', {
      value: {
        builder: builder,
        dataType: dataType,
        shape: Object.freeze(shape.slice()),
        kind: kind, // 'input' | 'constant' | 'output'
        meta: meta || {}
      },
      writable: false, enumerable: false, configurable: false
    });
  }
  setFnMeta(MLOperand, 'MLOperand', 0);
  sealProto(MLOperand);
  setTag(MLOperand.prototype, 'MLOperand');
  defineROProp(MLOperand.prototype, 'dataType', function () {
    if (!this || !this._zwOp) throw new TypeError('Illegal invocation');
    return this._zwOp.dataType;
  });
  defineROProp(MLOperand.prototype, 'shape', function () {
    if (!this || !this._zwOp) throw new TypeError('Illegal invocation');
    return this._zwOp.shape;
  });

  // =========================================================================
  // MLTensor
  // =========================================================================
  function MLTensor(brand, ctx, dataType, shape, readable, writable, constant, initBuf) {
    if (brand !== _tensorBrand) throw new TypeError('Illegal constructor');
    var bl = globalThis.__zwWebNNCodec.byteLengthFor(dataType, shape);
    var buf = initBuf ? initBuf : new ArrayBuffer(bl);
    Object.defineProperty(this, '_zwTensor', {
      value: {
        context: ctx,
        dataType: dataType,
        shape: Object.freeze(shape.slice()),
        byteLength: bl,
        readable: !!readable,
        writable: !!writable,
        constant: !!constant,
        destroyed: false,
        buffer: buf
      },
      writable: false, enumerable: false, configurable: false
    });
  }
  setFnMeta(MLTensor, 'MLTensor', 0);
  sealProto(MLTensor);
  setTag(MLTensor.prototype, 'MLTensor');
  defineROProp(MLTensor.prototype, 'dataType', function () {
    if (!this || !this._zwTensor) throw new TypeError('Illegal invocation');
    return this._zwTensor.dataType;
  });
  defineROProp(MLTensor.prototype, 'shape', function () {
    if (!this || !this._zwTensor) throw new TypeError('Illegal invocation');
    return this._zwTensor.shape;
  });
  defineROProp(MLTensor.prototype, 'readable', function () {
    if (!this || !this._zwTensor) throw new TypeError('Illegal invocation');
    return this._zwTensor.readable;
  });
  defineROProp(MLTensor.prototype, 'writable', function () {
    if (!this || !this._zwTensor) throw new TypeError('Illegal invocation');
    return this._zwTensor.writable;
  });
  defineROProp(MLTensor.prototype, 'constant', function () {
    if (!this || !this._zwTensor) throw new TypeError('Illegal invocation');
    return this._zwTensor.constant;
  });
  defineMethod(MLTensor.prototype, 'destroy', function () {
    if (!this || !this._zwTensor) throw new TypeError('Illegal invocation');
    this._zwTensor.destroyed = true;
    this._zwTensor.buffer = null;
  }, 0);

  // =========================================================================
  // MLGraph
  // =========================================================================
  function MLGraph(brand, ctx, inputDescs, outputDescs, outputOperands, topoNodes) {
    if (brand !== _graphBrand) throw new TypeError('Illegal constructor');
    Object.defineProperty(this, '_zwGraph', {
      value: {
        context: ctx,
        inputs: inputDescs,         // Map<name, {dataType, shape, operand}>
        outputs: outputDescs,       // Map<name, {dataType, shape, operand}>
        outputOperands: outputOperands,
        topoNodes: topoNodes,       // Array of op nodes in topological order
        destroyed: false
      },
      writable: false, enumerable: false, configurable: false
    });
  }
  setFnMeta(MLGraph, 'MLGraph', 0);
  sealProto(MLGraph);
  setTag(MLGraph.prototype, 'MLGraph');
  defineROProp(MLGraph.prototype, 'devices', function () {
    if (!this || !this._zwGraph) throw new TypeError('Illegal invocation');
    return Object.freeze(['cpu']);
  });
  defineMethod(MLGraph.prototype, 'destroy', function () {
    if (!this || !this._zwGraph) throw new TypeError('Illegal invocation');
    this._zwGraph.destroyed = true;
  }, 0);

  // =========================================================================
  // MLContext
  // =========================================================================
  function MLContext(brand, accelerated) {
    if (brand !== _ctxBrand) throw new TypeError('Illegal constructor');
    var resolveLost;
    var lostPromise = new Promise(function (res) { resolveLost = res; });
    Object.defineProperty(this, '_zwCtx', {
      value: {
        accelerated: !!accelerated,
        destroyed: false,
        lostPromise: lostPromise,
        resolveLost: resolveLost,
        pendingReads: [],
        limits: buildOpSupportLimits()
      },
      writable: false, enumerable: false, configurable: false
    });
  }
  setFnMeta(MLContext, 'MLContext', 0);
  sealProto(MLContext);
  setTag(MLContext.prototype, 'MLContext');
  defineROProp(MLContext.prototype, 'accelerated', function () {
    if (!this || !this._zwCtx) throw new TypeError('Illegal invocation');
    return this._zwCtx.accelerated;
  });
  defineROProp(MLContext.prototype, 'lost', function () {
    if (!this || !this._zwCtx) return Promise.reject(new TypeError('Illegal invocation'));
    return this._zwCtx.lostPromise;
  });

  defineMethod(MLContext.prototype, 'opSupportLimits', function () {
    if (!this || !this._zwCtx) throw new TypeError('Illegal invocation');
    return buildOpSupportLimits();
  }, 0);

  defineMethod(MLContext.prototype, 'destroy', function () {
    if (!this || !this._zwCtx) throw new TypeError('Illegal invocation');
    if (!this._zwCtx.destroyed) {
      this._zwCtx.destroyed = true;
      var pending = this._zwCtx.pendingReads.splice(0);
      for (var i = 0; i < pending.length; i++) {
        pending[i].reject(makeDomErr('InvalidStateError', 'Context was destroyed'));
      }
      this._zwCtx.resolveLost({ message: 'Context was destroyed' });
    }
  }, 0);

  defineMethod(MLContext.prototype, 'createTensor', function (descriptor) {
    if (!this || !this._zwCtx) return Promise.reject(new TypeError('Illegal invocation'));
    if (this._zwCtx.destroyed) return Promise.reject(makeDomErr('InvalidStateError', 'Context is destroyed'));
    try {
      var d = validateDescriptor(descriptor, '', SUPPORTED_INPUT_DTYPES, MAX_RANK);
      var t = new MLTensor(_tensorBrand, this, d.dataType, d.shape, !!descriptor.readable, !!descriptor.writable, false, null);
      return Promise.resolve(t);
    } catch (e) {
      return Promise.reject(e);
    }
  }, 1);

  defineMethod(MLContext.prototype, 'createExportableTensor', function (descriptor, gpuDevice) {
    if (!this || !this._zwCtx) return Promise.reject(new TypeError('Illegal invocation'));
    if (this._zwCtx.destroyed) return Promise.reject(makeDomErr('InvalidStateError', 'Context is destroyed'));
    return Promise.reject(makeDomErr('NotSupportedError', 'WebGPU interop is not supported'));
  }, 2);

  defineMethod(MLContext.prototype, 'createConstantTensor', function (descriptor, inputData) {
    if (!this || !this._zwCtx) return Promise.reject(new TypeError('Illegal invocation'));
    if (this._zwCtx.destroyed) return Promise.reject(makeDomErr('InvalidStateError', 'Context is destroyed'));
    try {
      if (arguments.length < 2) throw new TypeError('createConstantTensor requires 2 arguments');
      var d = validateDescriptor(descriptor, '', SUPPORTED_INPUT_DTYPES, MAX_RANK);
      var buf = extractBufferBytes(inputData, '');
      if (buf.byteLength !== d.byteLength) {
        throw new TypeError('inputData byteLength ' + buf.byteLength + ' does not match descriptor byteLength ' + d.byteLength);
      }
      var t = new MLTensor(_tensorBrand, this, d.dataType, d.shape, false, false, true, buf);
      return Promise.resolve(t);
    } catch (e) {
      return Promise.reject(e);
    }
  }, 2);

  defineMethod(MLContext.prototype, 'writeTensor', function (tensor, inputData) {
    if (!this || !this._zwCtx) throw new TypeError('Illegal invocation');
    if (arguments.length < 2) throw new TypeError('writeTensor requires 2 arguments');
    if (!tensor || !tensor._zwTensor) throw new TypeError('First argument must be an MLTensor');
    if (this._zwCtx.destroyed) throw makeDomErr('InvalidStateError', 'Context is destroyed');
    var st = tensor._zwTensor;
    if (st.context !== this) throw new TypeError('Tensor belongs to a different MLContext');
    if (!st.writable) throw new TypeError('Tensor is not writable');
    if (st.destroyed) throw makeDomErr('InvalidStateError', 'Tensor is destroyed');
    var buf = extractBufferBytes(inputData, '');
    if (buf.byteLength !== st.byteLength) {
      throw new TypeError('inputData byteLength ' + buf.byteLength + ' does not match tensor byteLength ' + st.byteLength);
    }
    st.buffer = buf;
  }, 2);

  defineMethod(MLContext.prototype, 'readTensor', function (tensor, outputData) {
    if (!this || !this._zwCtx) return Promise.reject(new TypeError('Illegal invocation'));
    if (arguments.length < 1) return Promise.reject(new TypeError('readTensor requires at least 1 argument'));
    if (!tensor || !tensor._zwTensor) return Promise.reject(new TypeError('First argument must be an MLTensor'));
    if (this._zwCtx.destroyed) return Promise.reject(makeDomErr('InvalidStateError', 'Context is destroyed'));
    var st = tensor._zwTensor;
    if (st.context !== this) return Promise.reject(new TypeError('Tensor belongs to a different MLContext'));
    if (!st.readable) return Promise.reject(new TypeError('Tensor is not readable'));
    if (st.destroyed || !st.buffer) return Promise.reject(makeDomErr('InvalidStateError', 'Tensor is destroyed'));
    var src = new Uint8Array(st.buffer);
    if (arguments.length >= 2 && outputData !== undefined) {
      var dstView;
      if (outputData instanceof ArrayBuffer || (typeof SharedArrayBuffer === 'function' && outputData instanceof SharedArrayBuffer)) {
        if (outputData.detached) return Promise.reject(new TypeError('outputData buffer is detached'));
        dstView = new Uint8Array(outputData);
      } else if (ArrayBuffer.isView(outputData)) {
        if (outputData.buffer && outputData.buffer.detached) return Promise.reject(new TypeError('outputData buffer is detached'));
        dstView = new Uint8Array(outputData.buffer, outputData.byteOffset, outputData.byteLength);
      } else {
        return Promise.reject(new TypeError('outputData must be an ArrayBuffer or ArrayBufferView'));
      }
      if (dstView.byteLength < st.byteLength) {
        return Promise.reject(new TypeError('outputData byteLength ' + dstView.byteLength + ' is smaller than tensor byteLength ' + st.byteLength));
      }
      var snap = new Uint8Array(src.length);
      snap.set(src);
      var ctxObj = this._zwCtx;
      return new Promise(function (resolve, reject) {
        var entry = { settled: false, reject: function (err) { if (!entry.settled) { entry.settled = true; reject(err); } } };
        ctxObj.pendingReads.push(entry);
        Promise.resolve().then(function () {
          if (entry.settled) return;
          var idx = ctxObj.pendingReads.indexOf(entry);
          if (idx !== -1) ctxObj.pendingReads.splice(idx, 1);
          if (ctxObj.destroyed || st.destroyed) {
            entry.settled = true;
            reject(makeDomErr('InvalidStateError', 'Context or tensor is destroyed'));
            return;
          }
          if (dstView.buffer && dstView.buffer.detached) {
            entry.settled = true;
            reject(new TypeError('outputData buffer was detached'));
            return;
          }
          entry.settled = true;
          dstView.set(snap);
          resolve(undefined);
        });
      });
    }
    var outBuf = new ArrayBuffer(src.length);
    new Uint8Array(outBuf).set(src);
    var ctxObj2 = this._zwCtx;
    return new Promise(function (resolve, reject) {
      var entry = { settled: false, reject: function (err) { if (!entry.settled) { entry.settled = true; reject(err); } } };
      ctxObj2.pendingReads.push(entry);
      Promise.resolve().then(function () {
        if (entry.settled) return;
        var idx = ctxObj2.pendingReads.indexOf(entry);
        if (idx !== -1) ctxObj2.pendingReads.splice(idx, 1);
        if (ctxObj2.destroyed || st.destroyed) {
          entry.settled = true;
          reject(makeDomErr('InvalidStateError', 'Context or tensor is destroyed'));
          return;
        }
        entry.settled = true;
        resolve(outBuf);
      });
    });
  }, 1);

  defineMethod(MLContext.prototype, 'exportToGPU', function (tensor) {
    if (!this || !this._zwCtx) throw new TypeError('Illegal invocation');
    if (!tensor || !tensor._zwTensor) throw new TypeError('Argument must be an MLTensor');
    throw makeDomErr('NotSupportedError', 'WebGPU interop is not supported');
  }, 1);

  defineMethod(MLContext.prototype, 'dispatch', function (graph, inputs, outputs) {
    if (!this || !this._zwCtx) throw new TypeError('Illegal invocation');
    if (arguments.length < 3) throw new TypeError('dispatch requires 3 arguments');
    if (!graph || !graph._zwGraph) throw new TypeError('First argument must be an MLGraph');
    if (this._zwCtx.destroyed) throw makeDomErr('InvalidStateError', 'Context is destroyed');
    var g = graph._zwGraph;
    if (g.context !== this) throw new TypeError('Graph belongs to a different MLContext');
    if (g.destroyed) throw makeDomErr('InvalidStateError', 'Graph is destroyed');
    if (!inputs || typeof inputs !== 'object') throw new TypeError('inputs must be a record');
    if (!outputs || typeof outputs !== 'object') throw new TypeError('outputs must be a record');

    var inKeys = Object.keys(inputs);
    var outKeys = Object.keys(outputs);
    if (inKeys.length !== g.inputs.size) {
      throw new TypeError('Expected ' + g.inputs.size + ' inputs, got ' + inKeys.length);
    }
    if (outKeys.length !== g.outputs.size) {
      throw new TypeError('Expected ' + g.outputs.size + ' outputs, got ' + outKeys.length);
    }

    var usedOutputs = new Set();
    var usedInputs = new Set();
    var values = new Map(); // operand -> ArrayBuffer

    g.inputs.forEach(function (spec, name) {
      if (!Object.prototype.hasOwnProperty.call(inputs, name)) {
        throw new TypeError('Missing input tensor: ' + name);
      }
      var t = inputs[name];
      if (!t || !t._zwTensor) throw new TypeError('Input "' + name + '" is not an MLTensor');
      var ts = t._zwTensor;
      if (ts.context !== graph._zwGraph.context) throw new TypeError('Input tensor belongs to different context');
      if (ts.constant) throw new TypeError('Constant tensor cannot be passed as input');
      if (ts.destroyed) throw makeDomErr('InvalidStateError', 'Input tensor is destroyed');
      if (ts.dataType !== spec.dataType || ts.shape.length !== spec.shape.length ||
          !ts.shape.every(function (v, idx) { return v === spec.shape[idx]; })) {
        throw new TypeError('Input tensor "' + name + '" descriptor mismatch');
      }
      usedInputs.add(t);
      values.set(spec.operand, ts.buffer);
    });

    var outTensors = [];
    g.outputs.forEach(function (spec, name) {
      if (!Object.prototype.hasOwnProperty.call(outputs, name)) {
        throw new TypeError('Missing output tensor: ' + name);
      }
      var t = outputs[name];
      if (!t || !t._zwTensor) throw new TypeError('Output "' + name + '" is not an MLTensor');
      var ts = t._zwTensor;
      if (ts.context !== graph._zwGraph.context) throw new TypeError('Output tensor belongs to different context');
      if (ts.constant) throw new TypeError('Constant tensor cannot be passed as output');
      if (ts.destroyed) throw makeDomErr('InvalidStateError', 'Output tensor is destroyed');
      if (usedOutputs.has(t)) throw new TypeError('Same tensor used for multiple outputs');
      if (usedInputs.has(t)) throw new TypeError('Same tensor used as both input and output');
      if (ts.dataType !== spec.dataType || ts.shape.length !== spec.shape.length ||
          !ts.shape.every(function (v, idx) { return v === spec.shape[idx]; })) {
        throw new TypeError('Output tensor "' + name + '" descriptor mismatch');
      }
      usedOutputs.add(t);
      outTensors.push({ spec: spec, tensor: t });
    });

    // Execute topological graph
    var codec = globalThis.__zwWebNNCodec;
    var execOp = globalThis.__zwWebNNExecOp;
    var decodedCache = new Map();

    function getDecoded(operand) {
      if (decodedCache.has(operand)) return decodedCache.get(operand);
      var opMeta = operand._zwOp;
      var buf;
      if (opMeta.kind === 'constant') {
        buf = opMeta.meta.buffer;
      } else {
        buf = values.get(operand);
      }
      var cnt = codec.sizeOfShape(opMeta.shape);
      var data = codec.decodeBuffer(opMeta.dataType, buf, cnt);
      var entry = { data: data, shape: opMeta.shape, dataType: opMeta.dataType };
      decodedCache.set(operand, entry);
      return entry;
    }

    for (var i = 0; i < g.topoNodes.length; i++) {
      var node = g.topoNodes[i];
      var res = execOp(node, getDecoded);
      if (node.multiOutputs) {
        for (var k = 0; k < node.multiOutputs.length; k++) {
          values.set(node.multiOutputs[k], res[k]);
        }
      } else {
        values.set(node.outputOperand, res);
      }
    }

    for (var i = 0; i < outTensors.length; i++) {
      var item = outTensors[i];
      var outBuf = values.get(item.spec.operand);
      var srcBytes = new Uint8Array(outBuf);
      var copy = new ArrayBuffer(srcBytes.length);
      new Uint8Array(copy).set(srcBytes);
      item.tensor._zwTensor.buffer = copy;
    }
  }, 3);

  // =========================================================================
  // ML
  // =========================================================================
  function ML(brand) {
    if (brand !== _mlBrand) throw new TypeError('Illegal constructor');
    Object.defineProperty(this, '_zwML', {
      value: true, writable: false, enumerable: false, configurable: false
    });
  }
  setFnMeta(ML, 'ML', 0);
  sealProto(ML);
  setTag(ML.prototype, 'ML');
  defineMethod(ML.prototype, 'createContext', function (options) {
    if (!this || !this._zwML) return Promise.reject(new TypeError('Illegal invocation'));
    try {
      var accelerated = true;
      if (options !== undefined && options !== null) {
        if (typeof options !== 'object') {
          return Promise.reject(new TypeError('MLContextOptions must be an object'));
        }
        if (options.powerPreference !== undefined) {
          toEnum(options.powerPreference, POWER_PREFS, '', 'powerPreference');
        }
        if (options.deviceType !== undefined) {
          toEnum(options.deviceType, DEVICE_TYPES, '', 'deviceType');
        }
        if (options.accelerated !== undefined) {
          accelerated = !!options.accelerated;
        }
        if (options.deviceType === 'cpu') {
          accelerated = false;
        }
      }
      return Promise.resolve(new MLContext(_ctxBrand, accelerated));
    } catch (e) {
      return Promise.reject(e);
    }
  }, 0);

  // =========================================================================
  // MLGraphBuilder
  // =========================================================================
  function MLGraphBuilder(context) {
    if (!(this instanceof MLGraphBuilder)) throw new TypeError("Failed to construct 'MLGraphBuilder': Please use the 'new' operator");
    if (arguments.length < 1 || !context || !context._zwCtx) {
      throw new TypeError("Failed to construct 'MLGraphBuilder': parameter 1 is not of type 'MLContext'");
    }
    if (context._zwCtx.destroyed) {
      throw makeDomErr('InvalidStateError', 'Cannot create MLGraphBuilder from a destroyed MLContext');
    }
    Object.defineProperty(this, '_zwBuilder', {
      value: {
        context: context,
        built: false,
        inputNames: new Set(),
        limits: context._zwCtx.limits
      },
      writable: false, enumerable: false, configurable: false
    });
  }
  setFnMeta(MLGraphBuilder, 'MLGraphBuilder', 1);
  sealProto(MLGraphBuilder);
  setTag(MLGraphBuilder.prototype, 'MLGraphBuilder');

  function ensureBuilderActive(builder, argCount, minArgs, opName) {
    if (!builder || !builder._zwBuilder) throw new TypeError('Illegal invocation');
    if (minArgs !== undefined && argCount < minArgs) {
      throw new TypeError((opName || 'method') + ' requires at least ' + minArgs + ' argument(s)');
    }
    if (builder._zwBuilder.context._zwCtx.destroyed) {
      throw makeDomErr('InvalidStateError', 'MLContext is destroyed');
    }
    if (builder._zwBuilder.built) {
      throw makeDomErr('InvalidStateError', 'MLGraphBuilder has already built a graph');
    }
    return builder._zwBuilder;
  }

  function ensureOperand(builder, operand, label, argName) {
    if (!operand || !operand._zwOp) {
      throw opError(label, argName + ' must be an MLOperand');
    }
    if (operand._zwOp.builder !== builder) {
      throw opError(label, argName + ' was created by a different MLGraphBuilder');
    }
    return operand._zwOp;
  }

  function checkOperandLimit(opMeta, limitSpec, label, argName) {
    if (limitSpec.dataTypes.indexOf(opMeta.dataType) === -1) {
      throw opError(label, argName + ' dataType "' + opMeta.dataType + '" is not supported');
    }
    var r = opMeta.shape.length;
    if (r < limitSpec.rankRange.min || r > limitSpec.rankRange.max) {
      throw opError(label, argName + ' rank ' + r + ' is out of range [' + limitSpec.rankRange.min + ', ' + limitSpec.rankRange.max + ']');
    }
  }

  function getLabel(options) {
    if (options === undefined || options === null) return '';
    if (typeof options !== 'object') throw new TypeError('options must be an object');
    return options.label !== undefined ? String(options.label) : '';
  }

  function makeOutputOp(builder, opName, inputs, opts, outType, outShape) {
    var node = {
      op: opName,
      inputs: inputs,
      opts: opts,
      dataType: outType,
      shape: outShape.slice(),
      outputOperand: null
    };
    var operand = new MLOperand(_opBrand, builder, outType, outShape, 'output', { node: node });
    node.outputOperand = operand;
    return operand;
  }

  function makeMultiOutputOps(builder, opName, inputs, opts, specs) {
    var node = {
      op: opName,
      inputs: inputs,
      opts: opts,
      multiOutputs: []
    };
    var outOps = [];
    for (var i = 0; i < specs.length; i++) {
      var op = new MLOperand(_opBrand, builder, specs[i].dataType, specs[i].shape, 'output', { node: node });
      node.multiOutputs.push(op);
      outOps.push(op);
    }
    return outOps;
  }

  // --- input / constant / build ---
  defineMethod(MLGraphBuilder.prototype, 'input', function (name, descriptor) {
    var b = ensureBuilderActive(this, arguments.length, 2, 'input');
    var n = String(name);
    if (n.length === 0) throw new TypeError('Input name must not be empty');
    var d = validateDescriptor(descriptor, '', b.limits.input.dataTypes, b.limits.input.rankRange.max);
    return new MLOperand(_opBrand, this, d.dataType, d.shape, 'input', { name: n });
  }, 2);

  defineMethod(MLGraphBuilder.prototype, 'constant', function (arg1, arg2) {
    var b = ensureBuilderActive(this, arguments.length, 1, 'constant');
    // Overload 3: constant(MLTensor tensor)
    if (arg1 && typeof arg1 === 'object' && arg1._zwTensor) {
      var ts = arg1._zwTensor;
      if (ts.context !== b.context) throw new TypeError('Constant tensor belongs to a different MLContext');
      if (!ts.constant) throw new TypeError('Tensor was not created as a constant tensor');
      if (ts.destroyed) throw makeDomErr('InvalidStateError', 'Constant tensor is destroyed');
      var copy = new ArrayBuffer(ts.buffer.byteLength);
      new Uint8Array(copy).set(new Uint8Array(ts.buffer));
      return new MLOperand(_opBrand, this, ts.dataType, ts.shape, 'constant', { buffer: copy });
    }
    if (arguments.length < 2) throw new TypeError('constant requires 2 arguments');
    // Overload 2: constant(MLOperandDataType dataType, MLNumber value)
    if (typeof arg1 === 'string') {
      if (!ALL_SPEC_DTYPES[arg1] || b.limits.constant.dataTypes.indexOf(arg1) === -1) {
        throw new TypeError('Unsupported constant dataType: ' + arg1);
      }
      var val = toMLNumber(arg2, arg1, '', 'value');
      var buf = globalThis.__zwWebNNCodec.encodeBuffer(arg1, [val], 1);
      return new MLOperand(_opBrand, this, arg1, [], 'constant', { buffer: buf });
    }
    // Overload 1: constant(MLOperandDescriptor descriptor, AllowSharedBufferSource buffer)
    var d = validateDescriptor(arg1, '', b.limits.constant.dataTypes, b.limits.constant.rankRange.max);
    validateBufferViewType(arg2, d.dataType, '');
    var bytes = extractBufferBytes(arg2, '');
    if (bytes.byteLength !== d.byteLength) {
      throw new TypeError('Constant buffer byteLength ' + bytes.byteLength + ' does not match descriptor byteLength ' + d.byteLength);
    }
    return new MLOperand(_opBrand, this, d.dataType, d.shape, 'constant', { buffer: bytes });
  }, 1);

  defineMethod(MLGraphBuilder.prototype, 'build', function (outputs) {
    if (!this || !this._zwBuilder) return Promise.reject(new TypeError('Illegal invocation'));
    if (arguments.length < 1) return Promise.reject(new TypeError('build requires 1 argument'));
    var b = this._zwBuilder;
    if (b.context._zwCtx.destroyed) return Promise.reject(makeDomErr('InvalidStateError', 'Context is destroyed'));
    if (b.built) return Promise.reject(makeDomErr('InvalidStateError', 'MLGraphBuilder has already built a graph'));
    try {
      if (!outputs || typeof outputs !== 'object') {
        throw new TypeError('outputs must be an object');
      }
      var keys = Object.keys(outputs);
      if (keys.length === 0) throw new TypeError('outputs must not be empty');
      var outputDescs = new Map();
      var outputOps = [];
      for (var i = 0; i < keys.length; i++) {
        var name = keys[i];
        if (name.length === 0) throw new TypeError('Output name must not be empty');
        var op = outputs[name];
        if (!op || !op._zwOp) throw new TypeError('Output "' + name + '" must be an MLOperand');
        if (op._zwOp.builder !== this) throw new TypeError('Output "' + name + '" belongs to a different MLGraphBuilder');
        if (op._zwOp.kind === 'input') throw new TypeError('Graph output "' + name + '" cannot directly be an input operand');
        if (op._zwOp.kind === 'constant') throw new TypeError('Graph output "' + name + '" cannot directly be a constant operand');
        if (b.limits.output.dataTypes.indexOf(op._zwOp.dataType) === -1) {
          throw new TypeError('Unsupported output dataType: ' + op._zwOp.dataType);
        }
        outputDescs.set(name, { dataType: op._zwOp.dataType, shape: op._zwOp.shape, operand: op });
        outputOps.push(op);
      }

      // Topological sort from outputs back to inputs/constants
      var visitedNodes = new Set();
      var topoNodes = [];
      var inputDescs = new Map();

      function visit(operand) {
        if (!operand || !operand._zwOp) return;
        var om = operand._zwOp;
        if (om.kind === 'input') {
          var existing = inputDescs.get(om.meta.name);
          if (existing && existing.operand !== operand) {
            throw new TypeError('Duplicate reachable input name: ' + om.meta.name);
          }
          inputDescs.set(om.meta.name, { dataType: om.dataType, shape: om.shape, operand: operand });
          return;
        }
        if (om.kind === 'constant') return;
        var node = om.meta.node;
        if (visitedNodes.has(node)) return;
        visitedNodes.add(node);
        for (var j = 0; j < node.inputs.length; j++) {
          if (node.inputs[j]) visit(node.inputs[j]);
        }
        topoNodes.push(node);
      }

      for (var i = 0; i < outputOps.length; i++) visit(outputOps[i]);

      // Mark builder built ONLY after all parameter validation succeeds!
      b.built = true;
      var graph = new MLGraph(_graphBrand, b.context, inputDescs, outputDescs, outputOps, topoNodes);
      return Promise.resolve(graph);
    } catch (e) {
      return Promise.reject(e);
    }
  }, 1);


  // Internal hook consumed once by part34-webnn-builder.js then deleted.
  Object.defineProperty(globalThis, '__zwWebNNInternals', {
    value: {
      MLGraphBuilder: MLGraphBuilder,
      ALL_SPEC_DTYPES: ALL_SPEC_DTYPES,
      INPUT_LAYOUTS: INPUT_LAYOUTS,
      CONV_FILTER_LAYOUTS: CONV_FILTER_LAYOUTS,
      CONVT_FILTER_LAYOUTS: CONVT_FILTER_LAYOUTS,
      PAD_MODES: PAD_MODES,
      ROUNDING_TYPES: ROUNDING_TYPES,
      INTERP_MODES: INTERP_MODES,
      GRU_LAYOUTS: GRU_LAYOUTS,
      LSTM_LAYOUTS: LSTM_LAYOUTS,
      RNN_DIRS: RNN_DIRS,
      RNN_ACTS: RNN_ACTS,
      opError: opError,
      defineMethod: defineMethod,
      toEnforceRangeUnsignedLong: toEnforceRangeUnsignedLong,
      toEnforceRangeLong: toEnforceRangeLong,
      toUnsignedLongSequence: toUnsignedLongSequence,
      toFloatSequence: toFloatSequence,
      toDouble: toDouble,
      toEnum: toEnum,
      toMLNumber: toMLNumber,
      checkOutputByteLength: checkOutputByteLength,
      broadcastShapes: broadcastShapes,
      ensureBuilderActive: ensureBuilderActive,
      ensureOperand: ensureOperand,
      checkOperandLimit: checkOperandLimit,
      getLabel: getLabel,
      makeOutputOp: makeOutputOp,
      makeMultiOutputOps: makeMultiOutputOps
    },
    writable: true, enumerable: false, configurable: true
  });

  // --- Expose WebIDL globals & Navigator.prototype.ml ---
  function exposeGlobal(name, val) {
    Object.defineProperty(globalThis, name, {
      value: val, writable: true, enumerable: false, configurable: true
    });
  }
  exposeGlobal('ML', ML);
  exposeGlobal('MLContext', MLContext);
  exposeGlobal('MLGraph', MLGraph);
  exposeGlobal('MLOperand', MLOperand);
  exposeGlobal('MLTensor', MLTensor);
  exposeGlobal('MLGraphBuilder', MLGraphBuilder);

  var _windowML = new ML(_mlBrand);
  Object.defineProperty(globalThis, '__zwCreateML', {
    value: function () { return new ML(_mlBrand); },
    writable: false, enumerable: false, configurable: true
  });

  if (typeof globalThis.Navigator === 'function' && globalThis.Navigator.prototype) {
    var _mlGet = function () {
      if (!(this instanceof globalThis.Navigator)) throw new TypeError('Illegal invocation');
      return _windowML;
    };
    setFnMeta(_mlGet, 'get ml', 0);
    Object.defineProperty(globalThis.Navigator.prototype, 'ml', {
      enumerable: true, configurable: true, get: _mlGet
    });
    if (globalThis.navigator && Object.prototype.hasOwnProperty.call(globalThis.navigator, 'ml')) {
      try { delete globalThis.navigator.ml; } catch (_e) {}
    }
  }
})();
