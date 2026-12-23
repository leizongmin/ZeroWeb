// ============================================================================
// part34-webnn-builder.js — W3C WebNN MLGraphBuilder Operator Methods
// https://www.w3.org/TR/webnn/
// ============================================================================
// Split from part32-webnn.js to keep every shim file under the 2000-line cap.
(function () {
  var _w = globalThis.__zwWebNNInternals;
  if (!_w) return;
  delete globalThis.__zwWebNNInternals;
  var MLGraphBuilder = _w.MLGraphBuilder;
  var ALL_SPEC_DTYPES = _w.ALL_SPEC_DTYPES;
  var INPUT_LAYOUTS = _w.INPUT_LAYOUTS;
  var CONV_FILTER_LAYOUTS = _w.CONV_FILTER_LAYOUTS;
  var CONVT_FILTER_LAYOUTS = _w.CONVT_FILTER_LAYOUTS;
  var PAD_MODES = _w.PAD_MODES;
  var ROUNDING_TYPES = _w.ROUNDING_TYPES;
  var INTERP_MODES = _w.INTERP_MODES;
  var GRU_LAYOUTS = _w.GRU_LAYOUTS;
  var LSTM_LAYOUTS = _w.LSTM_LAYOUTS;
  var RNN_DIRS = _w.RNN_DIRS;
  var RNN_ACTS = _w.RNN_ACTS;
  var opError = _w.opError;
  var defineMethod = _w.defineMethod;
  var toEnforceRangeUnsignedLong = _w.toEnforceRangeUnsignedLong;
  var toEnforceRangeLong = _w.toEnforceRangeLong;
  var toUnsignedLongSequence = _w.toUnsignedLongSequence;
  var toFloatSequence = _w.toFloatSequence;
  var toDouble = _w.toDouble;
  var toEnum = _w.toEnum;
  var toMLNumber = _w.toMLNumber;
  var checkOutputByteLength = _w.checkOutputByteLength;
  var broadcastShapes = _w.broadcastShapes;
  var ensureBuilderActive = _w.ensureBuilderActive;
  var ensureOperand = _w.ensureOperand;
  var checkOperandLimit = _w.checkOperandLimit;
  var getLabel = _w.getLabel;
  var makeOutputOp = _w.makeOutputOp;
  var makeMultiOutputOps = _w.makeMultiOutputOps;

  // --- Helper: Elementwise binary ops ---
  var BINARY_OPS = ['add', 'sub', 'mul', 'div', 'max', 'min', 'pow',
    'equal', 'notEqual', 'greater', 'greaterOrEqual', 'lesser', 'lesserOrEqual',
    'logicalAnd', 'logicalOr', 'logicalXor'];
  var LOGICAL_COMP_OPS = {
    equal: true, notEqual: true, greater: true, greaterOrEqual: true,
    lesser: true, lesserOrEqual: true, logicalAnd: true, logicalOr: true, logicalXor: true
  };
  BINARY_OPS.forEach(function (opName) {
    defineMethod(MLGraphBuilder.prototype, opName, function (a, b, options) {
      var st = ensureBuilderActive(this, arguments.length, 2, opName);
      var label = getLabel(options);
      var mA = ensureOperand(this, a, label, 'a');
      var mB = ensureOperand(this, b, label, 'b');
      var limSpec = st.limits[opName];
      checkOperandLimit(mA, limSpec.a, label, 'a');
      checkOperandLimit(mB, limSpec.b, label, 'b');
      if (mA.dataType !== mB.dataType) {
        throw opError(label, 'Input dataTypes must match: ' + mA.dataType + ' vs ' + mB.dataType);
      }
      var outShape = broadcastShapes(mA.shape, mB.shape, label);
      var outType = LOGICAL_COMP_OPS[opName] ? 'uint8' : mA.dataType;
      checkOutputByteLength(outType, outShape, label);
      return makeOutputOp(this, opName, [a, b], {}, outType, outShape);
    }, 2);
  });

  // --- Helper: Elementwise unary & simple activations ---
  var SIMPLE_UNARY_OPS = ['abs', 'ceil', 'cos', 'erf', 'exp', 'floor', 'identity',
    'log', 'neg', 'reciprocal', 'roundEven', 'sin', 'sign', 'sqrt', 'tan',
    'gelu', 'hardSwish', 'relu', 'sigmoid', 'softplus', 'softsign', 'tanh',
    'logicalNot', 'isNaN', 'isInfinite'];
  SIMPLE_UNARY_OPS.forEach(function (opName) {
    defineMethod(MLGraphBuilder.prototype, opName, function (input, options) {
      var st = ensureBuilderActive(this, arguments.length, 1, opName);
      var label = getLabel(options);
      var m = ensureOperand(this, input, label, 'input');
      var limSpec = st.limits[opName];
      var inLim = limSpec.input || limSpec.a;
      checkOperandLimit(m, inLim, label, 'input');
      var outType = (opName === 'logicalNot' || opName === 'isNaN' || opName === 'isInfinite') ? 'uint8' : m.dataType;
      return makeOutputOp(this, opName, [input], {}, outType, m.shape);
    }, 1);
  });

  // --- Parameterized activations: elu, hardSigmoid, leakyRelu, linear, clamp ---
  defineMethod(MLGraphBuilder.prototype, 'elu', function (input, options) {
    var st = ensureBuilderActive(this, arguments.length, 1, 'elu');
    var label = getLabel(options);
    var m = ensureOperand(this, input, label, 'input');
    checkOperandLimit(m, st.limits.elu.input, label, 'input');
    var alpha = (options && options.alpha !== undefined) ? toDouble(options.alpha, label, 'alpha', false) : 1;
    return makeOutputOp(this, 'elu', [input], { alpha: alpha }, m.dataType, m.shape);
  }, 1);

  defineMethod(MLGraphBuilder.prototype, 'hardSigmoid', function (input, options) {
    var st = ensureBuilderActive(this, arguments.length, 1, 'hardSigmoid');
    var label = getLabel(options);
    var m = ensureOperand(this, input, label, 'input');
    checkOperandLimit(m, st.limits.hardSigmoid.input, label, 'input');
    var alpha = (options && options.alpha !== undefined) ? toDouble(options.alpha, label, 'alpha', false) : 0.2;
    var beta = (options && options.beta !== undefined) ? toDouble(options.beta, label, 'beta', false) : 0.5;
    return makeOutputOp(this, 'hardSigmoid', [input], { alpha: alpha, beta: beta }, m.dataType, m.shape);
  }, 1);

  defineMethod(MLGraphBuilder.prototype, 'leakyRelu', function (input, options) {
    var st = ensureBuilderActive(this, arguments.length, 1, 'leakyRelu');
    var label = getLabel(options);
    var m = ensureOperand(this, input, label, 'input');
    checkOperandLimit(m, st.limits.leakyRelu.input, label, 'input');
    var alpha = (options && options.alpha !== undefined) ? toDouble(options.alpha, label, 'alpha', false) : 0.01;
    return makeOutputOp(this, 'leakyRelu', [input], { alpha: alpha }, m.dataType, m.shape);
  }, 1);

  defineMethod(MLGraphBuilder.prototype, 'linear', function (input, options) {
    var st = ensureBuilderActive(this, arguments.length, 1, 'linear');
    var label = getLabel(options);
    var m = ensureOperand(this, input, label, 'input');
    checkOperandLimit(m, st.limits.linear.input, label, 'input');
    var alpha = (options && options.alpha !== undefined) ? toDouble(options.alpha, label, 'alpha', false) : 1;
    var beta = (options && options.beta !== undefined) ? toDouble(options.beta, label, 'beta', false) : 0;
    return makeOutputOp(this, 'linear', [input], { alpha: alpha, beta: beta }, m.dataType, m.shape);
  }, 1);

  defineMethod(MLGraphBuilder.prototype, 'clamp', function (input, options) {
    var st = ensureBuilderActive(this, arguments.length, 1, 'clamp');
    var label = getLabel(options);
    var m = ensureOperand(this, input, label, 'input');
    checkOperandLimit(m, st.limits.clamp.input, label, 'input');
    var minVal, maxVal;
    if (options && options.minValue !== undefined) {
      minVal = toMLNumber(options.minValue, m.dataType, label, 'minValue');
    }
    if (options && options.maxValue !== undefined) {
      maxVal = toMLNumber(options.maxValue, m.dataType, label, 'maxValue');
    }
    var minIsNaN = typeof minVal === 'number' && Number.isNaN(minVal);
    var maxIsNaN = typeof maxVal === 'number' && Number.isNaN(maxVal);
    if (minVal !== undefined && maxVal !== undefined && !minIsNaN && !maxIsNaN && minVal > maxVal) {
      throw opError(label, 'clamp minValue must be <= maxValue');
    }
    return makeOutputOp(this, 'clamp', [input], { minValue: minIsNaN ? undefined : minVal, maxValue: maxIsNaN ? undefined : maxVal }, m.dataType, m.shape);
  }, 1);

  defineMethod(MLGraphBuilder.prototype, 'prelu', function (input, slope, options) {
    var st = ensureBuilderActive(this, arguments.length, 2, 'prelu');
    var label = getLabel(options);
    var mX = ensureOperand(this, input, label, 'input');
    var mS = ensureOperand(this, slope, label, 'slope');
    checkOperandLimit(mX, st.limits.prelu.input, label, 'input');
    checkOperandLimit(mS, st.limits.prelu.slope, label, 'slope');
    if (mX.dataType !== mS.dataType) throw opError(label, 'prelu input and slope dataTypes must match');
    var outShape = broadcastShapes(mX.shape, mS.shape, label);
    checkOutputByteLength(mX.dataType, outShape, label);
    return makeOutputOp(this, 'prelu', [input, slope], {}, mX.dataType, outShape);
  }, 2);

  defineMethod(MLGraphBuilder.prototype, 'cast', function (input, dataType, options) {
    var st = ensureBuilderActive(this, arguments.length, 2, 'cast');
    var label = getLabel(options);
    var m = ensureOperand(this, input, label, 'input');
    checkOperandLimit(m, st.limits.cast.input, label, 'input');
    var dt = String(dataType);
    if (!ALL_SPEC_DTYPES[dt] || st.limits.cast.output.dataTypes.indexOf(dt) === -1) {
      throw opError(label, 'Unsupported cast output dataType: ' + dt);
    }
    checkOutputByteLength(dt, m.shape, label);
    return makeOutputOp(this, 'cast', [input], {}, dt, m.shape);
  }, 2);

  defineMethod(MLGraphBuilder.prototype, 'where', function (condition, trueValue, falseValue, options) {
    var st = ensureBuilderActive(this, arguments.length, 3, 'where');
    var label = getLabel(options);
    var mC = ensureOperand(this, condition, label, 'condition');
    var mT = ensureOperand(this, trueValue, label, 'trueValue');
    var mF = ensureOperand(this, falseValue, label, 'falseValue');
    checkOperandLimit(mC, st.limits.where.condition, label, 'condition');
    checkOperandLimit(mT, st.limits.where.trueValue, label, 'trueValue');
    checkOperandLimit(mF, st.limits.where.falseValue, label, 'falseValue');
    if (mT.dataType !== mF.dataType) throw opError(label, 'where trueValue and falseValue dataTypes must match');
    var s1 = broadcastShapes(mT.shape, mF.shape, label);
    var outShape = broadcastShapes(mC.shape, s1, label);
    if (outShape.length > st.limits.where.output.rankRange.max) {
      throw opError(label, 'where output rank exceeds limit');
    }
    checkOutputByteLength(mT.dataType, outShape, label);
    return makeOutputOp(this, 'where', [condition, trueValue, falseValue], {}, mT.dataType, outShape);
  }, 3);

  // --- Data movement: reshape, expand, transpose, slice, concat, split, pad, reverse, tile, triangular ---
  defineMethod(MLGraphBuilder.prototype, 'reshape', function (input, newShape, options) {
    var st = ensureBuilderActive(this, arguments.length, 2, 'reshape');
    var label = getLabel(options);
    var m = ensureOperand(this, input, label, 'input');
    checkOperandLimit(m, st.limits.reshape.input, label, 'input');
    var ns = toUnsignedLongSequence(newShape, label, 'newShape');
    if (ns.length > st.limits.reshape.output.rankRange.max) {
      throw opError(label, 'reshape newShape rank exceeds max');
    }
    var inCount = globalThis.__zwWebNNCodec.sizeOfShape(m.shape);
    var outCount = 1;
    for (var i = 0; i < ns.length; i++) {
      if (ns[i] === 0) throw opError(label, 'reshape dimension cannot be 0');
      outCount *= ns[i];
    }
    if (outCount !== inCount) {
      throw opError(label, 'reshape element count mismatch: ' + inCount + ' vs ' + outCount);
    }
    return makeOutputOp(this, 'reshape', [input], {}, m.dataType, ns);
  }, 2);

  defineMethod(MLGraphBuilder.prototype, 'expand', function (input, newShape, options) {
    var st = ensureBuilderActive(this, arguments.length, 2, 'expand');
    var label = getLabel(options);
    var m = ensureOperand(this, input, label, 'input');
    checkOperandLimit(m, st.limits.expand.input, label, 'input');
    var ns = toUnsignedLongSequence(newShape, label, 'newShape');
    if (ns.length > st.limits.expand.output.rankRange.max) {
      throw opError(label, 'expand newShape rank exceeds max');
    }
    if (ns.length < m.shape.length) {
      throw opError(label, 'expand newShape rank must be >= input rank');
    }
    for (var i = 0; i < ns.length; i++) {
      if (ns[i] === 0) throw opError(label, 'expand dimension cannot be 0');
    }
    var pad = ns.length - m.shape.length;
    for (var i = 0; i < m.shape.length; i++) {
      if (m.shape[i] !== ns[i + pad] && m.shape[i] !== 1) {
        throw opError(label, 'expand input is not unidirectionally broadcastable to newShape');
      }
    }
    checkOutputByteLength(m.dataType, ns, label);
    return makeOutputOp(this, 'expand', [input], {}, m.dataType, ns);
  }, 2);

  defineMethod(MLGraphBuilder.prototype, 'transpose', function (input, options) {
    var st = ensureBuilderActive(this, arguments.length, 1, 'transpose');
    var label = getLabel(options);
    var m = ensureOperand(this, input, label, 'input');
    checkOperandLimit(m, st.limits.transpose.input, label, 'input');
    var rank = m.shape.length;
    var perm;
    if (options && options.permutation !== undefined) {
      perm = toUnsignedLongSequence(options.permutation, label, 'permutation');
      if (perm.length !== rank) throw opError(label, 'permutation length must equal input rank');
      var seen = new Set();
      for (var i = 0; i < rank; i++) {
        if (perm[i] >= rank || seen.has(perm[i])) {
          throw opError(label, 'Invalid permutation');
        }
        seen.add(perm[i]);
      }
    } else {
      perm = new Array(rank);
      for (var i = 0; i < rank; i++) perm[i] = rank - 1 - i;
    }
    var outShape = perm.map(function (p) { return m.shape[p]; });
    return makeOutputOp(this, 'transpose', [input], { permutation: perm }, m.dataType, outShape);
  }, 1);

  defineMethod(MLGraphBuilder.prototype, 'slice', function (input, starts, sizes, options) {
    var st = ensureBuilderActive(this, arguments.length, 3, 'slice');
    var label = getLabel(options);
    var m = ensureOperand(this, input, label, 'input');
    checkOperandLimit(m, st.limits.slice.input, label, 'input');
    var rank = m.shape.length;
    var stArr = toUnsignedLongSequence(starts, label, 'starts');
    var szArr = toUnsignedLongSequence(sizes, label, 'sizes');
    if (stArr.length !== rank || szArr.length !== rank) {
      throw opError(label, 'starts and sizes length must match input rank');
    }
    var stridesArr;
    if (options && options.strides !== undefined) {
      stridesArr = toUnsignedLongSequence(options.strides, label, 'strides');
      if (stridesArr.length !== rank) throw opError(label, 'strides length must match input rank');
      for (var i = 0; i < rank; i++) {
        if (stridesArr[i] < 1) throw opError(label, 'slice stride must be >= 1');
      }
    } else {
      stridesArr = new Array(rank).fill(1);
    }
    var outShape = new Array(rank);
    for (var i = 0; i < rank; i++) {
      if (szArr[i] === 0) throw opError(label, 'slice size must be > 0');
      if (stridesArr[i] > szArr[i]) throw opError(label, 'slice stride must be <= size');
      if (stArr[i] >= m.shape[i]) throw opError(label, 'slice start out of range');
      if (stArr[i] + szArr[i] > m.shape[i]) throw opError(label, 'slice start + size exceeds dimension');
      outShape[i] = Math.ceil(szArr[i] / stridesArr[i]);
    }
    return makeOutputOp(this, 'slice', [input], { starts: stArr, sizes: szArr, strides: stridesArr }, m.dataType, outShape);
  }, 3);

  defineMethod(MLGraphBuilder.prototype, 'concat', function (inputs, axis, options) {
    var st = ensureBuilderActive(this, arguments.length, 2, 'concat');
    var label = getLabel(options);
    if (!inputs || typeof inputs !== 'object' || typeof inputs[Symbol.iterator] !== 'function') {
      throw opError(label, 'concat inputs must be a sequence');
    }
    var arr = Array.from(inputs);
    if (arr.length === 0) throw opError(label, 'concat inputs must not be empty');
    var ax = toEnforceRangeUnsignedLong(axis, label, 'axis');
    var first = ensureOperand(this, arr[0], label, 'inputs[0]');
    checkOperandLimit(first, st.limits.concat.inputs, label, 'inputs[0]');
    var rank = first.shape.length;
    if (ax >= rank) throw opError(label, 'concat axis out of range');
    var outShape = first.shape.slice();
    for (var i = 1; i < arr.length; i++) {
      var m = ensureOperand(this, arr[i], label, 'inputs[' + i + ']');
      checkOperandLimit(m, st.limits.concat.inputs, label, 'inputs[' + i + ']');
      if (m.dataType !== first.dataType) throw opError(label, 'concat input dataTypes must match');
      if (m.shape.length !== rank) throw opError(label, 'concat input ranks must match');
      for (var d = 0; d < rank; d++) {
        if (d === ax) {
          outShape[d] += m.shape[d];
          if (outShape[d] > 4294967295) throw opError(label, 'concat output dimension overflow');
        } else if (m.shape[d] !== first.shape[d]) {
          throw opError(label, 'concat non-axis dimensions must match');
        }
      }
    }
    checkOutputByteLength(first.dataType, outShape, label);
    return makeOutputOp(this, 'concat', arr, { axis: ax }, first.dataType, outShape);
  }, 2);

  defineMethod(MLGraphBuilder.prototype, 'split', function (input, splits, options) {
    var st = ensureBuilderActive(this, arguments.length, 2, 'split');
    var label = getLabel(options);
    var m = ensureOperand(this, input, label, 'input');
    checkOperandLimit(m, st.limits.split.input, label, 'input');
    var axis = (options && options.axis !== undefined) ? toEnforceRangeUnsignedLong(options.axis, label, 'axis') : 0;
    if (axis >= m.shape.length) throw opError(label, 'split axis out of range');
    var dim = m.shape[axis];
    var sizes;
    if (typeof splits === 'number') {
      var n = toEnforceRangeUnsignedLong(splits, label, 'splits');
      if (n === 0 || n > 4096 || dim % n !== 0) throw opError(label, 'splits must evenly divide axis dimension and <= 4096');
      sizes = new Array(n).fill(dim / n);
    } else if (splits && typeof splits === 'object' && typeof splits[Symbol.iterator] === 'function') {
      sizes = toUnsignedLongSequence(splits, label, 'splits');
      if (sizes.length === 0 || sizes.length > 4096) throw opError(label, 'splits sequence length must be in [1, 4096]');
      var sum = 0;
      for (var i = 0; i < sizes.length; i++) {
        if (sizes[i] === 0) throw opError(label, 'split size cannot be 0');
        sum += sizes[i];
      }
      if (sum !== dim) throw opError(label, 'sum of splits must equal axis dimension');
    } else {
      throw opError(label, 'Invalid splits argument');
    }
    var specs = sizes.map(function (sz) {
      var sh = m.shape.slice();
      sh[axis] = sz;
      return { dataType: m.dataType, shape: sh };
    });
    return makeMultiOutputOps(this, 'split', [input], { axis: axis, sizes: sizes }, specs);
  }, 2);

  defineMethod(MLGraphBuilder.prototype, 'pad', function (input, beginningPadding, endingPadding, options) {
    var st = ensureBuilderActive(this, arguments.length, 3, 'pad');
    var label = getLabel(options);
    var m = ensureOperand(this, input, label, 'input');
    checkOperandLimit(m, st.limits.pad.input, label, 'input');
    var beg = toUnsignedLongSequence(beginningPadding, label, 'beginningPadding');
    var end = toUnsignedLongSequence(endingPadding, label, 'endingPadding');
    var rank = m.shape.length;
    if (beg.length !== rank || end.length !== rank) {
      throw opError(label, 'padding lengths must equal input rank');
    }
    var mode = (options && options.mode !== undefined) ? toEnum(options.mode, PAD_MODES, label, 'mode') : 'constant';
    var padVal = (options && options.value !== undefined)
      ? toMLNumber(options.value, m.dataType, label, 'value')
      : (globalThis.__zwWebNNCodec.isBigIntType(m.dataType) ? 0n : 0);
    if (mode !== 'constant' && options && options.value !== undefined && options.value !== 0 && options.value !== 0n) {
      // Spec ignores value when mode != constant
    }
    var outShape = new Array(rank);
    for (var i = 0; i < rank; i++) {
      if (mode === 'reflection' && (beg[i] >= m.shape[i] || end[i] >= m.shape[i])) {
        throw opError(label, 'reflection padding must be < input dimension');
      }
      var d = m.shape[i] + beg[i] + end[i];
      if (d > 4294967295) throw opError(label, 'padded dimension overflow');
      outShape[i] = d;
    }
    checkOutputByteLength(m.dataType, outShape, label);
    return makeOutputOp(this, 'pad', [input], { beginningPadding: beg, endingPadding: end, mode: mode, value: padVal }, m.dataType, outShape);
  }, 3);

  defineMethod(MLGraphBuilder.prototype, 'reverse', function (input, options) {
    var st = ensureBuilderActive(this, arguments.length, 1, 'reverse');
    var label = getLabel(options);
    var m = ensureOperand(this, input, label, 'input');
    checkOperandLimit(m, st.limits.reverse.input, label, 'input');
    var rank = m.shape.length;
    var axes;
    if (options && options.axes !== undefined) {
      axes = toUnsignedLongSequence(options.axes, label, 'axes');
      var seen = new Set();
      for (var i = 0; i < axes.length; i++) {
        if (axes[i] >= rank || seen.has(axes[i])) throw opError(label, 'Invalid reverse axes');
        seen.add(axes[i]);
      }
    } else {
      axes = [];
      for (var i = 0; i < rank; i++) axes.push(i);
    }
    return makeOutputOp(this, 'reverse', [input], { axes: axes }, m.dataType, m.shape);
  }, 1);

  defineMethod(MLGraphBuilder.prototype, 'tile', function (input, repetitions, options) {
    var st = ensureBuilderActive(this, arguments.length, 2, 'tile');
    var label = getLabel(options);
    var m = ensureOperand(this, input, label, 'input');
    checkOperandLimit(m, st.limits.tile.input, label, 'input');
    var reps = toUnsignedLongSequence(repetitions, label, 'repetitions');
    if (reps.length !== m.shape.length) throw opError(label, 'repetitions length must match input rank');
    var outShape = new Array(reps.length);
    for (var i = 0; i < reps.length; i++) {
      if (reps[i] === 0) throw opError(label, 'tile repetition must be > 0');
      var d = m.shape[i] * reps[i];
      if (d > 4294967295) throw opError(label, 'tile dimension overflow');
      outShape[i] = d;
    }
    checkOutputByteLength(m.dataType, outShape, label);
    return makeOutputOp(this, 'tile', [input], { repetitions: reps }, m.dataType, outShape);
  }, 2);

  defineMethod(MLGraphBuilder.prototype, 'triangular', function (input, options) {
    var st = ensureBuilderActive(this, arguments.length, 1, 'triangular');
    var label = getLabel(options);
    var m = ensureOperand(this, input, label, 'input');
    checkOperandLimit(m, st.limits.triangular.input, label, 'input');
    var upper = (options && options.upper !== undefined) ? !!options.upper : true;
    var diagonal = (options && options.diagonal !== undefined) ? toEnforceRangeLong(options.diagonal, label, 'diagonal') : 0;
    return makeOutputOp(this, 'triangular', [input], { upper: upper, diagonal: diagonal }, m.dataType, m.shape);
  }, 1);

  defineMethod(MLGraphBuilder.prototype, 'cumulativeSum', function (input, axis, options) {
    var st = ensureBuilderActive(this, arguments.length, 2, 'cumulativeSum');
    var label = getLabel(options);
    var m = ensureOperand(this, input, label, 'input');
    checkOperandLimit(m, st.limits.cumulativeSum.input, label, 'input');
    var ax = toEnforceRangeUnsignedLong(axis, label, 'axis');
    if (ax >= m.shape.length) throw opError(label, 'cumulativeSum axis out of range');
    var exclusive = !!(options && options.exclusive);
    var reversed = !!(options && options.reversed);
    return makeOutputOp(this, 'cumulativeSum', [input], { axis: ax, exclusive: exclusive, reversed: reversed }, m.dataType, m.shape);
  }, 2);

  defineMethod(MLGraphBuilder.prototype, 'softmax', function (input, axis, options) {
    var st = ensureBuilderActive(this, arguments.length, 2, 'softmax');
    var label = getLabel(options);
    var m = ensureOperand(this, input, label, 'input');
    checkOperandLimit(m, st.limits.softmax.input, label, 'input');
    var ax = toEnforceRangeUnsignedLong(axis, label, 'axis');
    if (ax >= m.shape.length) throw opError(label, 'softmax axis out of range');
    return makeOutputOp(this, 'softmax', [input], { axis: ax }, m.dataType, m.shape);
  }, 2);

  // --- argMin / argMax ---
  ['argMin', 'argMax'].forEach(function (opName) {
    defineMethod(MLGraphBuilder.prototype, opName, function (input, axis, options) {
      var st = ensureBuilderActive(this, arguments.length, 2, opName);
      var label = getLabel(options);
      var m = ensureOperand(this, input, label, 'input');
      checkOperandLimit(m, st.limits[opName].input, label, 'input');
      var ax = toEnforceRangeUnsignedLong(axis, label, 'axis');
      if (ax >= m.shape.length) throw opError(label, opName + ' axis out of range');
      var keepDims = !!(options && options.keepDimensions);
      var outType = (options && options.outputDataType !== undefined) ? String(options.outputDataType) : 'int32';
      if (!ALL_SPEC_DTYPES[outType] || st.limits[opName].output.dataTypes.indexOf(outType) === -1) {
        throw opError(label, 'Unsupported ' + opName + ' outputDataType: ' + outType);
      }
      var outShape = [];
      for (var d = 0; d < m.shape.length; d++) {
        if (d === ax) { if (keepDims) outShape.push(1); }
        else outShape.push(m.shape[d]);
      }
      checkOutputByteLength(outType, outShape, label);
      return makeOutputOp(this, opName, [input], { axis: ax, keepDimensions: keepDims }, outType, outShape);
    }, 2);
  });

  // --- Reductions ---
  var REDUCE_OPS = ['reduceL1', 'reduceL2', 'reduceLogSum', 'reduceLogSumExp',
    'reduceMax', 'reduceMean', 'reduceMin', 'reduceProduct', 'reduceSum', 'reduceSumSquare'];
  REDUCE_OPS.forEach(function (opName) {
    defineMethod(MLGraphBuilder.prototype, opName, function (input, options) {
      var st = ensureBuilderActive(this, arguments.length, 1, opName);
      var label = getLabel(options);
      var m = ensureOperand(this, input, label, 'input');
      checkOperandLimit(m, st.limits[opName].input, label, 'input');
      var rank = m.shape.length;
      var axes;
      if (options && options.axes !== undefined) {
        axes = toUnsignedLongSequence(options.axes, label, 'axes');
        var seen = new Set();
        for (var i = 0; i < axes.length; i++) {
          if (axes[i] >= rank || seen.has(axes[i])) throw opError(label, 'Invalid reduce axes');
          seen.add(axes[i]);
        }
      } else {
        axes = [];
        for (var i = 0; i < rank; i++) axes.push(i);
      }
      var keepDims = !!(options && options.keepDimensions);
      var axesSet = new Set(axes);
      var outShape = [];
      for (var d = 0; d < rank; d++) {
        if (axesSet.has(d)) { if (keepDims) outShape.push(1); }
        else outShape.push(m.shape[d]);
      }
      return makeOutputOp(this, opName, [input], { axes: axes, keepDimensions: keepDims }, m.dataType, outShape);
    }, 1);
  });

  // --- Indexing: gather, gatherElements, gatherND, scatterElements, scatterND ---
  defineMethod(MLGraphBuilder.prototype, 'gather', function (input, indices, options) {
    var st = ensureBuilderActive(this, arguments.length, 2, 'gather');
    var label = getLabel(options);
    var mX = ensureOperand(this, input, label, 'input');
    var mI = ensureOperand(this, indices, label, 'indices');
    checkOperandLimit(mX, st.limits.gather.input, label, 'input');
    checkOperandLimit(mI, st.limits.gather.indices, label, 'indices');
    var axis = (options && options.axis !== undefined) ? toEnforceRangeUnsignedLong(options.axis, label, 'axis') : 0;
    if (axis >= mX.shape.length) throw opError(label, 'gather axis out of range');
    var outShape = mX.shape.slice(0, axis).concat(mI.shape, mX.shape.slice(axis + 1));
    if (outShape.length > st.limits.gather.output.rankRange.max) {
      throw opError(label, 'gather output rank exceeds limit');
    }
    checkOutputByteLength(mX.dataType, outShape, label);
    return makeOutputOp(this, 'gather', [input, indices], { axis: axis }, mX.dataType, outShape);
  }, 2);

  defineMethod(MLGraphBuilder.prototype, 'gatherElements', function (input, indices, options) {
    var st = ensureBuilderActive(this, arguments.length, 2, 'gatherElements');
    var label = getLabel(options);
    var mX = ensureOperand(this, input, label, 'input');
    var mI = ensureOperand(this, indices, label, 'indices');
    checkOperandLimit(mX, st.limits.gatherElements.input, label, 'input');
    checkOperandLimit(mI, st.limits.gatherElements.indices, label, 'indices');
    if (mX.shape.length !== mI.shape.length) throw opError(label, 'gatherElements input and indices must have same rank');
    var axis = (options && options.axis !== undefined) ? toEnforceRangeUnsignedLong(options.axis, label, 'axis') : 0;
    if (axis >= mX.shape.length) throw opError(label, 'gatherElements axis out of range');
    for (var d = 0; d < mX.shape.length; d++) {
      if (d !== axis && mI.shape[d] !== mX.shape[d]) {
        throw opError(label, 'gatherElements non-axis dimensions must match');
      }
    }
    checkOutputByteLength(mX.dataType, mI.shape, label);
    return makeOutputOp(this, 'gatherElements', [input, indices], { axis: axis }, mX.dataType, mI.shape);
  }, 2);

  defineMethod(MLGraphBuilder.prototype, 'gatherND', function (input, indices, options) {
    var st = ensureBuilderActive(this, arguments.length, 2, 'gatherND');
    var label = getLabel(options);
    var mX = ensureOperand(this, input, label, 'input');
    var mI = ensureOperand(this, indices, label, 'indices');
    checkOperandLimit(mX, st.limits.gatherND.input, label, 'input');
    checkOperandLimit(mI, st.limits.gatherND.indices, label, 'indices');
    var k = mI.shape[mI.shape.length - 1];
    if (k > mX.shape.length) throw opError(label, 'gatherND last indices dim exceeds input rank');
    var outShape = mI.shape.slice(0, mI.shape.length - 1).concat(mX.shape.slice(k));
    if (outShape.length > st.limits.gatherND.output.rankRange.max) {
      throw opError(label, 'gatherND output rank exceeds limit');
    }
    checkOutputByteLength(mX.dataType, outShape, label);
    return makeOutputOp(this, 'gatherND', [input, indices], {}, mX.dataType, outShape);
  }, 2);

  defineMethod(MLGraphBuilder.prototype, 'scatterElements', function (input, indices, updates, options) {
    var st = ensureBuilderActive(this, arguments.length, 3, 'scatterElements');
    var label = getLabel(options);
    var mX = ensureOperand(this, input, label, 'input');
    var mI = ensureOperand(this, indices, label, 'indices');
    var mU = ensureOperand(this, updates, label, 'updates');
    checkOperandLimit(mX, st.limits.scatterElements.input, label, 'input');
    checkOperandLimit(mI, st.limits.scatterElements.indices, label, 'indices');
    checkOperandLimit(mU, st.limits.scatterElements.updates, label, 'updates');
    if (mX.dataType !== mU.dataType) throw opError(label, 'scatterElements input and updates dataTypes must match');
    var rank = mX.shape.length;
    if (mI.shape.length !== rank || mU.shape.length !== rank) {
      throw opError(label, 'scatterElements ranks must match');
    }
    var axis = (options && options.axis !== undefined) ? toEnforceRangeUnsignedLong(options.axis, label, 'axis') : 0;
    if (axis >= rank) throw opError(label, 'scatterElements axis out of range');
    for (var d = 0; d < rank; d++) {
      if (mI.shape[d] !== mU.shape[d]) throw opError(label, 'scatterElements indices and updates shapes must match');
      if (d !== axis && mI.shape[d] !== mX.shape[d]) {
        throw opError(label, 'scatterElements non-axis dimensions must match input');
      }
    }
    return makeOutputOp(this, 'scatterElements', [input, indices, updates], { axis: axis }, mX.dataType, mX.shape);
  }, 3);

  defineMethod(MLGraphBuilder.prototype, 'scatterND', function (input, indices, updates, options) {
    var st = ensureBuilderActive(this, arguments.length, 3, 'scatterND');
    var label = getLabel(options);
    var mX = ensureOperand(this, input, label, 'input');
    var mI = ensureOperand(this, indices, label, 'indices');
    var mU = ensureOperand(this, updates, label, 'updates');
    checkOperandLimit(mX, st.limits.scatterND.input, label, 'input');
    checkOperandLimit(mI, st.limits.scatterND.indices, label, 'indices');
    checkOperandLimit(mU, st.limits.scatterND.updates, label, 'updates');
    if (mX.dataType !== mU.dataType) throw opError(label, 'scatterND input and updates dataTypes must match');
    var k = mI.shape[mI.shape.length - 1];
    if (k > mX.shape.length) throw opError(label, 'scatterND indices last dim exceeds input rank');
    var expectedUpdates = mI.shape.slice(0, mI.shape.length - 1).concat(mX.shape.slice(k));
    if (mU.shape.length !== expectedUpdates.length ||
        !mU.shape.every(function (v, idx) { return v === expectedUpdates[idx]; })) {
      throw opError(label, 'scatterND updates shape mismatch');
    }
    return makeOutputOp(this, 'scatterND', [input, indices, updates], {}, mX.dataType, mX.shape);
  }, 3);

  // --- Linear Algebra: matmul, gemm ---
  defineMethod(MLGraphBuilder.prototype, 'matmul', function (a, b, options) {
    var st = ensureBuilderActive(this, arguments.length, 2, 'matmul');
    var label = getLabel(options);
    var mA = ensureOperand(this, a, label, 'a');
    var mB = ensureOperand(this, b, label, 'b');
    checkOperandLimit(mA, st.limits.matmul.a, label, 'a');
    checkOperandLimit(mB, st.limits.matmul.b, label, 'b');
    if (mA.dataType !== mB.dataType) throw opError(label, 'matmul input dataTypes must match');
    var rA = mA.shape.length, rB = mB.shape.length;
    var kA = mA.shape[rA - 1];
    var kB = mB.shape[rB - 2];
    if (kA !== kB) throw opError(label, 'matmul inner dimensions must match: ' + kA + ' vs ' + kB);
    var batchA = mA.shape.slice(0, rA - 2);
    var batchB = mB.shape.slice(0, rB - 2);
    var outBatch = broadcastShapes(batchA, batchB, label);
    var outShape = outBatch.concat([mA.shape[rA - 2], mB.shape[rB - 1]]);
    if (outShape.length > st.limits.matmul.output.rankRange.max) {
      throw opError(label, 'matmul output rank exceeds limit');
    }
    checkOutputByteLength(mA.dataType, outShape, label);
    return makeOutputOp(this, 'matmul', [a, b], {}, mA.dataType, outShape);
  }, 2);

  defineMethod(MLGraphBuilder.prototype, 'gemm', function (a, b, options) {
    var st = ensureBuilderActive(this, arguments.length, 2, 'gemm');
    var label = getLabel(options);
    var mA = ensureOperand(this, a, label, 'a');
    var mB = ensureOperand(this, b, label, 'b');
    checkOperandLimit(mA, st.limits.gemm.a, label, 'a');
    checkOperandLimit(mB, st.limits.gemm.b, label, 'b');
    if (mA.dataType !== mB.dataType) throw opError(label, 'gemm a and b dataTypes must match');
    var aT = !!(options && options.aTranspose);
    var bT = !!(options && options.bTranspose);
    var alpha = (options && options.alpha !== undefined) ? toDouble(options.alpha, label, 'alpha', false) : 1.0;
    var beta = (options && options.beta !== undefined) ? toDouble(options.beta, label, 'beta', false) : 1.0;
    var M = aT ? mA.shape[1] : mA.shape[0];
    var K1 = aT ? mA.shape[0] : mA.shape[1];
    var K2 = bT ? mB.shape[1] : mB.shape[0];
    var N = bT ? mB.shape[0] : mB.shape[1];
    if (K1 !== K2) throw opError(label, 'gemm inner dimensions must match');
    var outShape = [M, N];
    var inputs = [a, b];
    if (options && options.c !== undefined) {
      var mC = ensureOperand(this, options.c, label, 'c');
      checkOperandLimit(mC, st.limits.gemm.c, label, 'c');
      if (mC.dataType !== mA.dataType) throw opError(label, 'gemm c dataType must match a');
      var bc = broadcastShapes(outShape, mC.shape, label);
      if (bc.length !== 2 || bc[0] !== M || bc[1] !== N) {
        throw opError(label, 'gemm c is not unidirectionally broadcastable to output shape');
      }
      inputs.push(options.c);
    }
    checkOutputByteLength(mA.dataType, outShape, label);
    return makeOutputOp(this, 'gemm', inputs, { alpha: alpha, beta: beta, aTranspose: aT, bTranspose: bT }, mA.dataType, outShape);
  }, 2);

  // --- Convolutions & Pooling ---
  defineMethod(MLGraphBuilder.prototype, 'conv2d', function (input, filter, options) {
    var st = ensureBuilderActive(this, arguments.length, 2, 'conv2d');
    var label = getLabel(options);
    var mX = ensureOperand(this, input, label, 'input');
    var mW = ensureOperand(this, filter, label, 'filter');
    checkOperandLimit(mX, st.limits.conv2d.input, label, 'input');
    checkOperandLimit(mW, st.limits.conv2d.filter, label, 'filter');
    if (mX.dataType !== mW.dataType) throw opError(label, 'conv2d input and filter dataTypes must match');
    var inLayout = (options && options.inputLayout !== undefined) ? toEnum(options.inputLayout, INPUT_LAYOUTS, label, 'inputLayout') : 'nchw';
    var fLayout = (options && options.filterLayout !== undefined) ? toEnum(options.filterLayout, CONV_FILTER_LAYOUTS, label, 'filterLayout') : 'oihw';
    var pad = (options && options.padding !== undefined) ? toUnsignedLongSequence(options.padding, label, 'padding') : [0, 0, 0, 0];
    var strides = (options && options.strides !== undefined) ? toUnsignedLongSequence(options.strides, label, 'strides') : [1, 1];
    var dil = (options && options.dilations !== undefined) ? toUnsignedLongSequence(options.dilations, label, 'dilations') : [1, 1];
    var groups = (options && options.groups !== undefined) ? toEnforceRangeUnsignedLong(options.groups, label, 'groups') : 1;
    if (pad.length !== 4) throw opError(label, 'conv2d padding must have length 4');
    if (strides.length !== 2 || strides[0] < 1 || strides[1] < 1) throw opError(label, 'conv2d strides must have 2 positive integers');
    if (dil.length !== 2 || dil[0] < 1 || dil[1] < 1) throw opError(label, 'conv2d dilations must have 2 positive integers');
    if (groups < 1) throw opError(label, 'conv2d groups must be >= 1');

    var nchw = inLayout === 'nchw';
    var N = mX.shape[0];
    var inC = nchw ? mX.shape[1] : mX.shape[3];
    var inH = nchw ? mX.shape[2] : mX.shape[1];
    var inW = nchw ? mX.shape[3] : mX.shape[2];
    var outC, inCPerGroup, fH, fW;
    if (fLayout === 'oihw') { outC = mW.shape[0]; inCPerGroup = mW.shape[1]; fH = mW.shape[2]; fW = mW.shape[3]; }
    else if (fLayout === 'hwio') { fH = mW.shape[0]; fW = mW.shape[1]; inCPerGroup = mW.shape[2]; outC = mW.shape[3]; }
    else if (fLayout === 'ohwi') { outC = mW.shape[0]; fH = mW.shape[1]; fW = mW.shape[2]; inCPerGroup = mW.shape[3]; }
    else { inCPerGroup = mW.shape[0]; fH = mW.shape[1]; fW = mW.shape[2]; outC = mW.shape[3]; }
    if (inC % groups !== 0 || inC / groups !== inCPerGroup) {
      throw opError(label, 'conv2d input channels / groups mismatch');
    }
    if (outC % groups !== 0) throw opError(label, 'conv2d output channels must be divisible by groups');
    var effFH = dil[0] * (fH - 1) + 1;
    var effFW = dil[1] * (fW - 1) + 1;
    var paddedH = inH + pad[0] + pad[1];
    var paddedW = inW + pad[2] + pad[3];
    if (paddedH > 4294967295 || paddedW > 4294967295) throw opError(label, 'conv2d padded dimension overflow');
    checkOutputByteLength(mX.dataType, [N, inC, paddedH, paddedW], label);
    if (strides[0] > paddedH || strides[1] > paddedW) throw opError(label, 'conv2d stride exceeds padded input');
    if (dil[0] > paddedH || dil[1] > paddedW) throw opError(label, 'conv2d dilation exceeds padded input');
    if (paddedH < effFH || paddedW < effFW) throw opError(label, 'conv2d effective filter exceeds padded input');
    var outH = Math.floor((paddedH - effFH) / strides[0]) + 1;
    var outW = Math.floor((paddedW - effFW) / strides[1]) + 1;
    var inputs = [input, filter];
    if (options && options.bias !== undefined) {
      var mB = ensureOperand(this, options.bias, label, 'bias');
      checkOperandLimit(mB, st.limits.conv2d.bias, label, 'bias');
      if (mB.dataType !== mX.dataType) throw opError(label, 'conv2d bias dataType must match input');
      if (mB.shape[0] !== outC) throw opError(label, 'conv2d bias length must equal output channels');
      inputs.push(options.bias);
    }
    var outShape = nchw ? [N, outC, outH, outW] : [N, outH, outW, outC];
    checkOutputByteLength(mX.dataType, outShape, label);
    return makeOutputOp(this, 'conv2d', inputs, {
      padding: pad, strides: strides, dilations: dil, groups: groups,
      inputLayout: inLayout, filterLayout: fLayout
    }, mX.dataType, outShape);
  }, 2);

  defineMethod(MLGraphBuilder.prototype, 'convTranspose2d', function (input, filter, options) {
    var st = ensureBuilderActive(this, arguments.length, 2, 'convTranspose2d');
    var label = getLabel(options);
    var mX = ensureOperand(this, input, label, 'input');
    var mW = ensureOperand(this, filter, label, 'filter');
    checkOperandLimit(mX, st.limits.convTranspose2d.input, label, 'input');
    checkOperandLimit(mW, st.limits.convTranspose2d.filter, label, 'filter');
    if (mX.dataType !== mW.dataType) throw opError(label, 'convTranspose2d input and filter dataTypes must match');
    var inLayout = (options && options.inputLayout !== undefined) ? toEnum(options.inputLayout, INPUT_LAYOUTS, label, 'inputLayout') : 'nchw';
    var fLayout = (options && options.filterLayout !== undefined) ? toEnum(options.filterLayout, CONVT_FILTER_LAYOUTS, label, 'filterLayout') : 'iohw';
    var pad = (options && options.padding !== undefined) ? toUnsignedLongSequence(options.padding, label, 'padding') : [0, 0, 0, 0];
    var strides = (options && options.strides !== undefined) ? toUnsignedLongSequence(options.strides, label, 'strides') : [1, 1];
    var dil = (options && options.dilations !== undefined) ? toUnsignedLongSequence(options.dilations, label, 'dilations') : [1, 1];
    var hasOutSizes = !!(options && options.outputSizes !== undefined);
    var outPad = (!hasOutSizes && options && options.outputPadding !== undefined)
      ? toUnsignedLongSequence(options.outputPadding, label, 'outputPadding')
      : [0, 0];
    var groups = (options && options.groups !== undefined) ? toEnforceRangeUnsignedLong(options.groups, label, 'groups') : 1;
    if (pad.length !== 4) throw opError(label, 'convTranspose2d padding must have length 4');
    if (strides.length !== 2 || strides[0] < 1 || strides[1] < 1) throw opError(label, 'convTranspose2d strides invalid');
    if (dil.length !== 2 || dil[0] < 1 || dil[1] < 1) throw opError(label, 'convTranspose2d dilations invalid');
    if (!hasOutSizes && (outPad.length !== 2 || outPad[0] >= strides[0] || outPad[1] >= strides[1])) {
      throw opError(label, 'convTranspose2d outputPadding must be < strides');
    }
    if (groups < 1) throw opError(label, 'convTranspose2d groups must be >= 1');

    var nchw = inLayout === 'nchw';
    var N = mX.shape[0];
    var inC = nchw ? mX.shape[1] : mX.shape[3];
    var inH = nchw ? mX.shape[2] : mX.shape[1];
    var inW = nchw ? mX.shape[3] : mX.shape[2];
    var fInC, outCPerGroup, fH, fW;
    if (fLayout === 'iohw') { fInC = mW.shape[0]; outCPerGroup = mW.shape[1]; fH = mW.shape[2]; fW = mW.shape[3]; }
    else if (fLayout === 'hwoi') { fH = mW.shape[0]; fW = mW.shape[1]; outCPerGroup = mW.shape[2]; fInC = mW.shape[3]; }
    else { outCPerGroup = mW.shape[0]; fH = mW.shape[1]; fW = mW.shape[2]; fInC = mW.shape[3]; }
    if (inC !== fInC) throw opError(label, 'convTranspose2d input channels mismatch');
    var outC = outCPerGroup * groups;
    if (outC > 4294967295) throw opError(label, 'convTranspose2d output channels overflow');

    var effFH = dil[0] * (fH - 1) + 1;
    var effFW = dil[1] * (fW - 1) + 1;
    var minOutH = (inH - 1) * strides[0] + effFH - pad[0] - pad[1];
    var minOutW = (inW - 1) * strides[1] + effFW - pad[2] - pad[3];
    var outH, outW;
    if (hasOutSizes) {
      var os = toUnsignedLongSequence(options.outputSizes, label, 'outputSizes');
      if (os.length !== 2 || os[0] < 1 || os[1] < 1) throw opError(label, 'convTranspose2d outputSizes invalid');
      if (os[0] < minOutH || os[0] >= minOutH + strides[0] ||
          os[1] < minOutW || os[1] >= minOutW + strides[1]) {
        throw opError(label, 'convTranspose2d outputSizes out of valid range');
      }
      outH = os[0];
      outW = os[1];
    } else {
      outH = minOutH + outPad[0];
      outW = minOutW + outPad[1];
      if (outH < 1 || outW < 1) throw opError(label, 'convTranspose2d computed output size < 1');
    }
    if (strides[0] > outH || strides[1] > outW) throw opError(label, 'convTranspose2d stride exceeds output size');
    if (dil[0] > outH || dil[1] > outW) throw opError(label, 'convTranspose2d dilation exceeds output size');
    var inputs = [input, filter];
    if (options && options.bias !== undefined) {
      var mB = ensureOperand(this, options.bias, label, 'bias');
      checkOperandLimit(mB, st.limits.convTranspose2d.bias, label, 'bias');
      if (mB.dataType !== mX.dataType) throw opError(label, 'convTranspose2d bias dataType mismatch');
      if (mB.shape[0] !== outC) throw opError(label, 'convTranspose2d bias length mismatch');
      inputs.push(options.bias);
    }
    var outShape = nchw ? [N, outC, outH, outW] : [N, outH, outW, outC];
    checkOutputByteLength(mX.dataType, outShape, label);
    return makeOutputOp(this, 'convTranspose2d', inputs, {
      padding: pad, strides: strides, dilations: dil, groups: groups,
      inputLayout: inLayout, filterLayout: fLayout
    }, mX.dataType, outShape);
  }, 2);

  ['averagePool2d', 'l2Pool2d', 'maxPool2d'].forEach(function (opName) {
    defineMethod(MLGraphBuilder.prototype, opName, function (input, options) {
      var st = ensureBuilderActive(this, arguments.length, 1, opName);
      var label = getLabel(options);
      var m = ensureOperand(this, input, label, 'input');
      checkOperandLimit(m, st.limits[opName].input, label, 'input');
      var layout = (options && options.layout !== undefined) ? toEnum(options.layout, INPUT_LAYOUTS, label, 'layout') : 'nchw';
      var rounding = (options && options.outputShapeRounding !== undefined) ? toEnum(options.outputShapeRounding, ROUNDING_TYPES, label, 'outputShapeRounding') : 'floor';
      var nchw = layout === 'nchw';
      var N = m.shape[0];
      var C = nchw ? m.shape[1] : m.shape[3];
      var inH = nchw ? m.shape[2] : m.shape[1];
      var inW = nchw ? m.shape[3] : m.shape[2];
      var win = (options && options.windowDimensions !== undefined)
        ? toUnsignedLongSequence(options.windowDimensions, label, 'windowDimensions')
        : [inH, inW];
      var pad = (options && options.padding !== undefined) ? toUnsignedLongSequence(options.padding, label, 'padding') : [0, 0, 0, 0];
      var strides = (options && options.strides !== undefined) ? toUnsignedLongSequence(options.strides, label, 'strides') : [1, 1];
      var dil = (options && options.dilations !== undefined) ? toUnsignedLongSequence(options.dilations, label, 'dilations') : [1, 1];
      if (win.length !== 2 || win[0] < 1 || win[1] < 1) throw opError(label, opName + ' windowDimensions invalid');
      if (win[0] * win[1] > 4294967295) throw opError(label, opName + ' product of window dimensions too large');
      if (pad.length !== 4) throw opError(label, opName + ' padding must have length 4');
      if (strides.length !== 2 || strides[0] < 1 || strides[1] < 1) throw opError(label, opName + ' strides invalid');
      if (dil.length !== 2 || dil[0] < 1 || dil[1] < 1) throw opError(label, opName + ' dilations invalid');

      var effH = dil[0] * (win[0] - 1) + 1;
      var effW = dil[1] * (win[1] - 1) + 1;
      var paddedH = inH + pad[0] + pad[1];
      var paddedW = inW + pad[2] + pad[3];
      if (paddedH > 4294967295 || paddedW > 4294967295) throw opError(label, opName + ' padded dimension overflow');
      if (strides[0] > paddedH || strides[1] > paddedW) throw opError(label, opName + ' stride exceeds padded input');
      if (dil[0] > inH || dil[1] > inW) throw opError(label, opName + ' dilation exceeds input');
      if (dil[0] > paddedH || dil[1] > paddedW) throw opError(label, opName + ' dilation exceeds padded input');
      if (pad[0] >= effH || pad[1] >= effH || pad[2] >= effW || pad[3] >= effW) {
        throw opError(label, opName + ' padding must be < effective window');
      }
      if (paddedH < effH || paddedW < effW) throw opError(label, opName + ' effective window exceeds padded input');
      var floorH = Math.floor((paddedH - effH) / strides[0]) + 1;
      var floorW = Math.floor((paddedW - effW) / strides[1]) + 1;
      var ceilH = Math.ceil((paddedH - effH) / strides[0]) + 1;
      var ceilW = Math.ceil((paddedW - effW) / strides[1]) + 1;
      var outH, outW;
      if (options && options.outputSizes !== undefined) {
        var os = toUnsignedLongSequence(options.outputSizes, label, 'outputSizes');
        if (os.length !== 2 || os[0] < 1 || os[1] < 1) throw opError(label, opName + ' outputSizes invalid');
        if ((os[0] !== floorH && os[0] !== ceilH) || (os[1] !== floorW && os[1] !== ceilW)) {
          throw opError(label, opName + ' outputSizes must match floor or ceil size');
        }
        outH = os[0];
        outW = os[1];
      } else {
        outH = rounding === 'ceil' ? ceilH : floorH;
        outW = rounding === 'ceil' ? ceilW : floorW;
      }
      if ((outH - 1) * strides[0] >= inH + pad[0] || (outW - 1) * strides[1] >= inW + pad[2]) {
        throw opError(label, opName + ' last pooling window lies entirely in padding');
      }
      var outShape = nchw ? [N, C, outH, outW] : [N, outH, outW, C];
      checkOutputByteLength(m.dataType, outShape, label);
      return makeOutputOp(this, opName, [input], {
        windowDimensions: win, padding: pad, strides: strides, dilations: dil, layout: layout
      }, m.dataType, outShape);
    }, 1);
  });

  // --- Normalizations ---
  defineMethod(MLGraphBuilder.prototype, 'batchNormalization', function (input, mean, variance, options) {
    var st = ensureBuilderActive(this, arguments.length, 3, 'batchNormalization');
    var label = getLabel(options);
    var mX = ensureOperand(this, input, label, 'input');
    var mM = ensureOperand(this, mean, label, 'mean');
    var mV = ensureOperand(this, variance, label, 'variance');
    checkOperandLimit(mX, st.limits.batchNormalization.input, label, 'input');
    checkOperandLimit(mM, st.limits.batchNormalization.mean, label, 'mean');
    checkOperandLimit(mV, st.limits.batchNormalization.variance, label, 'variance');
    if (mM.dataType !== mX.dataType || mV.dataType !== mX.dataType) {
      throw opError(label, 'batchNormalization dataTypes must match');
    }
    var axis = (options && options.axis !== undefined) ? toEnforceRangeUnsignedLong(options.axis, label, 'axis') : 1;
    if (axis >= mX.shape.length) throw opError(label, 'batchNormalization axis out of range');
    var eps = (options && options.epsilon !== undefined) ? toDouble(options.epsilon, label, 'epsilon', false) : 1e-5;
    var dim = mX.shape[axis];
    if (mM.shape[0] !== dim || mV.shape[0] !== dim) throw opError(label, 'batchNormalization mean/variance length mismatch');
    var sc = null, bi = null;
    if (options && options.scale !== undefined) {
      var mS = ensureOperand(this, options.scale, label, 'scale');
      checkOperandLimit(mS, st.limits.batchNormalization.scale, label, 'scale');
      if (mS.dataType !== mX.dataType || mS.shape[0] !== dim) throw opError(label, 'batchNormalization scale invalid');
      sc = options.scale;
    }
    if (options && options.bias !== undefined) {
      var mB = ensureOperand(this, options.bias, label, 'bias');
      checkOperandLimit(mB, st.limits.batchNormalization.bias, label, 'bias');
      if (mB.dataType !== mX.dataType || mB.shape[0] !== dim) throw opError(label, 'batchNormalization bias invalid');
      bi = options.bias;
    }
    return makeOutputOp(this, 'batchNormalization', [input, mean, variance, sc, bi], { axis: axis, epsilon: eps }, mX.dataType, mX.shape);
  }, 3);

  defineMethod(MLGraphBuilder.prototype, 'instanceNormalization', function (input, options) {
    var st = ensureBuilderActive(this, arguments.length, 1, 'instanceNormalization');
    var label = getLabel(options);
    var mX = ensureOperand(this, input, label, 'input');
    checkOperandLimit(mX, st.limits.instanceNormalization.input, label, 'input');
    var layout = (options && options.layout !== undefined) ? toEnum(options.layout, INPUT_LAYOUTS, label, 'layout') : 'nchw';
    var eps = (options && options.epsilon !== undefined) ? toDouble(options.epsilon, label, 'epsilon', false) : 1e-5;
    var C = layout === 'nchw' ? mX.shape[1] : mX.shape[3];
    var sc = null, bi = null;
    if (options && options.scale !== undefined) {
      var mS = ensureOperand(this, options.scale, label, 'scale');
      checkOperandLimit(mS, st.limits.instanceNormalization.scale, label, 'scale');
      if (mS.dataType !== mX.dataType || mS.shape[0] !== C) throw opError(label, 'instanceNormalization scale invalid');
      sc = options.scale;
    }
    if (options && options.bias !== undefined) {
      var mB = ensureOperand(this, options.bias, label, 'bias');
      checkOperandLimit(mB, st.limits.instanceNormalization.bias, label, 'bias');
      if (mB.dataType !== mX.dataType || mB.shape[0] !== C) throw opError(label, 'instanceNormalization bias invalid');
      bi = options.bias;
    }
    return makeOutputOp(this, 'instanceNormalization', [input, sc, bi], { layout: layout, epsilon: eps }, mX.dataType, mX.shape);
  }, 1);

  defineMethod(MLGraphBuilder.prototype, 'layerNormalization', function (input, options) {
    var st = ensureBuilderActive(this, arguments.length, 1, 'layerNormalization');
    var label = getLabel(options);
    var mX = ensureOperand(this, input, label, 'input');
    checkOperandLimit(mX, st.limits.layerNormalization.input, label, 'input');
    var rank = mX.shape.length;
    var eps = (options && options.epsilon !== undefined) ? toDouble(options.epsilon, label, 'epsilon', false) : 1e-5;
    var axes;
    if (options && options.axes !== undefined) {
      axes = toUnsignedLongSequence(options.axes, label, 'axes');
      var seen = new Set();
      for (var i = 0; i < axes.length; i++) {
        if (axes[i] >= rank || seen.has(axes[i])) throw opError(label, 'layerNormalization invalid axes');
        seen.add(axes[i]);
      }
    } else {
      // Per W3C WebNN spec: default axes = [1, 2, ..., rank - 1] (empty for rank <= 1)
      axes = [];
      for (var i = 1; i < rank; i++) axes.push(i);
    }
    var expectedParamShape = axes.map(function (a) { return mX.shape[a]; });
    var sc = null, bi = null;
    if (options && options.scale !== undefined) {
      var mS = ensureOperand(this, options.scale, label, 'scale');
      checkOperandLimit(mS, st.limits.layerNormalization.scale, label, 'scale');
      if (mS.dataType !== mX.dataType || mS.shape.length !== expectedParamShape.length ||
          !mS.shape.every(function (v, idx) { return v === expectedParamShape[idx]; })) {
        throw opError(label, 'layerNormalization scale shape/dataType mismatch');
      }
      sc = options.scale;
    }
    if (options && options.bias !== undefined) {
      var mB = ensureOperand(this, options.bias, label, 'bias');
      checkOperandLimit(mB, st.limits.layerNormalization.bias, label, 'bias');
      if (mB.dataType !== mX.dataType || mB.shape.length !== expectedParamShape.length ||
          !mB.shape.every(function (v, idx) { return v === expectedParamShape[idx]; })) {
        throw opError(label, 'layerNormalization bias shape/dataType mismatch');
      }
      bi = options.bias;
    }
    return makeOutputOp(this, 'layerNormalization', [input, sc, bi], { axes: axes, epsilon: eps }, mX.dataType, mX.shape);
  }, 1);

  // --- Quantization: dequantizeLinear, quantizeLinear ---
  function validateQuantShapes(xShape, sShape, zShape, label, opName) {
    if (sShape.length !== zShape.length || !sShape.every(function (v, i) { return v === zShape[i]; })) {
      throw opError(label, opName + ' scale and zeroPoint shapes must match');
    }
    if (sShape.length !== xShape.length) {
      throw opError(label, opName + ' scale rank must equal input rank');
    }
    for (var d = 0; d < xShape.length; d++) {
      if (xShape[d] % sShape[d] !== 0) {
        throw opError(label, opName + ' input dimension must be divisible by scale dimension');
      }
    }
  }

  defineMethod(MLGraphBuilder.prototype, 'dequantizeLinear', function (input, scale, zeroPoint, options) {
    var st = ensureBuilderActive(this, arguments.length, 3, 'dequantizeLinear');
    var label = getLabel(options);
    var mX = ensureOperand(this, input, label, 'input');
    var mS = ensureOperand(this, scale, label, 'scale');
    var mZ = ensureOperand(this, zeroPoint, label, 'zeroPoint');
    checkOperandLimit(mX, st.limits.dequantizeLinear.input, label, 'input');
    checkOperandLimit(mS, st.limits.dequantizeLinear.scale, label, 'scale');
    checkOperandLimit(mZ, st.limits.dequantizeLinear.zeroPoint, label, 'zeroPoint');
    if (mX.dataType !== mZ.dataType) throw opError(label, 'dequantizeLinear input and zeroPoint dataTypes must match');
    validateQuantShapes(mX.shape, mS.shape, mZ.shape, label, 'dequantizeLinear');
    checkOutputByteLength(mS.dataType, mX.shape, label);
    return makeOutputOp(this, 'dequantizeLinear', [input, scale, zeroPoint], {}, mS.dataType, mX.shape);
  }, 3);

  defineMethod(MLGraphBuilder.prototype, 'quantizeLinear', function (input, scale, zeroPoint, options) {
    var st = ensureBuilderActive(this, arguments.length, 3, 'quantizeLinear');
    var label = getLabel(options);
    var mX = ensureOperand(this, input, label, 'input');
    var mS = ensureOperand(this, scale, label, 'scale');
    var mZ = ensureOperand(this, zeroPoint, label, 'zeroPoint');
    checkOperandLimit(mX, st.limits.quantizeLinear.input, label, 'input');
    checkOperandLimit(mS, st.limits.quantizeLinear.scale, label, 'scale');
    checkOperandLimit(mZ, st.limits.quantizeLinear.zeroPoint, label, 'zeroPoint');
    if (mX.dataType !== mS.dataType) throw opError(label, 'quantizeLinear input and scale dataTypes must match');
    validateQuantShapes(mX.shape, mS.shape, mZ.shape, label, 'quantizeLinear');
    checkOutputByteLength(mZ.dataType, mX.shape, label);
    return makeOutputOp(this, 'quantizeLinear', [input, scale, zeroPoint], {}, mZ.dataType, mX.shape);
  }, 3);

  // --- resample2d ---
  defineMethod(MLGraphBuilder.prototype, 'resample2d', function (input, options) {
    var st = ensureBuilderActive(this, arguments.length, 1, 'resample2d');
    var label = getLabel(options);
    var mX = ensureOperand(this, input, label, 'input');
    checkOperandLimit(mX, st.limits.resample2d.input, label, 'input');
    var mode = (options && options.mode !== undefined) ? toEnum(options.mode, INTERP_MODES, label, 'mode') : 'nearest-neighbor';
    var axes = (options && options.axes !== undefined) ? toUnsignedLongSequence(options.axes, label, 'axes') : [2, 3];
    if (axes.length !== 2 || axes[0] >= 4 || axes[1] >= 4 || axes[0] === axes[1]) {
      throw opError(label, 'resample2d axes must be 2 distinct indices in [0, 3]');
    }
    var outShape = mX.shape.slice();
    var scales = null, sizes = null;
    if (options && options.sizes !== undefined) {
      sizes = toUnsignedLongSequence(options.sizes, label, 'sizes');
      if (sizes.length !== 2 || sizes[0] < 1 || sizes[1] < 1) throw opError(label, 'resample2d sizes invalid');
      outShape[axes[0]] = sizes[0];
      outShape[axes[1]] = sizes[1];
    } else if (options && options.scales !== undefined) {
      scales = toFloatSequence(options.scales, label, 'scales');
      if (scales.length !== 2 || !(scales[0] > 0) || !(scales[1] > 0)) throw opError(label, 'resample2d scales must be > 0');
      outShape[axes[0]] = Math.floor(mX.shape[axes[0]] * scales[0]);
      outShape[axes[1]] = Math.floor(mX.shape[axes[1]] * scales[1]);
      if (outShape[axes[0]] < 1 || outShape[axes[1]] < 1) throw opError(label, 'resample2d scaled output size < 1');
    } else {
      scales = [1, 1];
    }
    checkOutputByteLength(mX.dataType, outShape, label);
    return makeOutputOp(this, 'resample2d', [input], { mode: mode, axes: axes, scales: scales, sizes: sizes }, mX.dataType, outShape);
  }, 1);

  // --- RNNs: gru, gruCell, lstm, lstmCell ---
  function parseRnnActs(options, expectedLen, defaults, label) {
    if (!options || options.activations === undefined) return defaults;
    if (!options.activations || typeof options.activations[Symbol.iterator] !== 'function') {
      throw opError(label, 'activations must be a sequence');
    }
    var arr = Array.from(options.activations);
    if (arr.length !== expectedLen) throw opError(label, 'activations must have length ' + expectedLen);
    return arr.map(function (a) { return toEnum(a, RNN_ACTS, label, 'activation'); });
  }

  defineMethod(MLGraphBuilder.prototype, 'gruCell', function (input, weight, recurrentWeight, hiddenState, hiddenSize, options) {
    var st = ensureBuilderActive(this, arguments.length, 5, 'gruCell');
    var label = getLabel(options);
    var mX = ensureOperand(this, input, label, 'input');
    var mW = ensureOperand(this, weight, label, 'weight');
    var mR = ensureOperand(this, recurrentWeight, label, 'recurrentWeight');
    var mH = ensureOperand(this, hiddenState, label, 'hiddenState');
    var hs = toEnforceRangeUnsignedLong(hiddenSize, label, 'hiddenSize');
    if (hs < 1) throw opError(label, 'gruCell hiddenSize must be > 0');
    checkOperandLimit(mX, st.limits.gruCell.input, label, 'input');
    checkOperandLimit(mW, st.limits.gruCell.weight, label, 'weight');
    checkOperandLimit(mR, st.limits.gruCell.recurrentWeight, label, 'recurrentWeight');
    checkOperandLimit(mH, st.limits.gruCell.hiddenState, label, 'hiddenState');
    var dt = mX.dataType;
    if (mW.dataType !== dt || mR.dataType !== dt || mH.dataType !== dt) throw opError(label, 'gruCell dataTypes must match');
    var batch = mX.shape[0], inSize = mX.shape[1];
    if (mW.shape[0] !== 3 * hs || mW.shape[1] !== inSize) throw opError(label, 'gruCell weight shape mismatch');
    if (mR.shape[0] !== 3 * hs || mR.shape[1] !== hs) throw opError(label, 'gruCell recurrentWeight shape mismatch');
    if (mH.shape[0] !== batch || mH.shape[1] !== hs) throw opError(label, 'gruCell hiddenState shape mismatch');
    var layout = (options && options.layout !== undefined) ? toEnum(options.layout, GRU_LAYOUTS, label, 'layout') : 'zrn';
    var resetAfter = (options && options.resetAfter !== undefined) ? !!options.resetAfter : true;
    var acts = parseRnnActs(options, 2, ['sigmoid', 'tanh'], label);
    var bOp = null, rbOp = null;
    if (options && options.bias !== undefined) {
      var mB = ensureOperand(this, options.bias, label, 'bias');
      checkOperandLimit(mB, st.limits.gruCell.bias, label, 'bias');
      if (mB.dataType !== dt || mB.shape[0] !== 3 * hs) throw opError(label, 'gruCell bias invalid');
      bOp = options.bias;
    }
    if (options && options.recurrentBias !== undefined) {
      var mRB = ensureOperand(this, options.recurrentBias, label, 'recurrentBias');
      checkOperandLimit(mRB, st.limits.gruCell.recurrentBias, label, 'recurrentBias');
      if (mRB.dataType !== dt || mRB.shape[0] !== 3 * hs) throw opError(label, 'gruCell recurrentBias invalid');
      rbOp = options.recurrentBias;
    }
    var outShape = [batch, hs];
    checkOutputByteLength(dt, outShape, label);
    return makeOutputOp(this, 'gruCell', [input, weight, recurrentWeight, hiddenState, bOp, rbOp],
      { hiddenSize: hs, resetAfter: resetAfter, layout: layout, activations: acts }, dt, outShape);
  }, 5);

  defineMethod(MLGraphBuilder.prototype, 'gru', function (input, weight, recurrentWeight, steps, hiddenSize, options) {
    var st = ensureBuilderActive(this, arguments.length, 5, 'gru');
    var label = getLabel(options);
    var mX = ensureOperand(this, input, label, 'input');
    var mW = ensureOperand(this, weight, label, 'weight');
    var mR = ensureOperand(this, recurrentWeight, label, 'recurrentWeight');
    var stp = toEnforceRangeUnsignedLong(steps, label, 'steps');
    var hs = toEnforceRangeUnsignedLong(hiddenSize, label, 'hiddenSize');
    if (stp < 1 || hs < 1) throw opError(label, 'gru steps and hiddenSize must be > 0');
    checkOperandLimit(mX, st.limits.gru.input, label, 'input');
    checkOperandLimit(mW, st.limits.gru.weight, label, 'weight');
    checkOperandLimit(mR, st.limits.gru.recurrentWeight, label, 'recurrentWeight');
    var dt = mX.dataType;
    if (mW.dataType !== dt || mR.dataType !== dt) throw opError(label, 'gru dataTypes must match');
    var dir = (options && options.direction !== undefined) ? toEnum(options.direction, RNN_DIRS, label, 'direction') : 'forward';
    var numDirs = dir === 'both' ? 2 : 1;
    var batch = mX.shape[1], inSize = mX.shape[2];
    if (mX.shape[0] !== stp) throw opError(label, 'gru input steps mismatch');
    if (mW.shape[0] !== numDirs || mW.shape[1] !== 3 * hs || mW.shape[2] !== inSize) throw opError(label, 'gru weight shape mismatch');
    if (mR.shape[0] !== numDirs || mR.shape[1] !== 3 * hs || mR.shape[2] !== hs) throw opError(label, 'gru recurrentWeight shape mismatch');
    var layout = (options && options.layout !== undefined) ? toEnum(options.layout, GRU_LAYOUTS, label, 'layout') : 'zrn';
    var resetAfter = (options && options.resetAfter !== undefined) ? !!options.resetAfter : true;
    var returnSeq = !!(options && options.returnSequence);
    var acts = parseRnnActs(options, 2, ['sigmoid', 'tanh'], label);
    var bOp = null, rbOp = null, h0Op = null;
    if (options && options.bias !== undefined) {
      var mB = ensureOperand(this, options.bias, label, 'bias');
      checkOperandLimit(mB, st.limits.gru.bias, label, 'bias');
      if (mB.dataType !== dt || mB.shape[0] !== numDirs || mB.shape[1] !== 3 * hs) throw opError(label, 'gru bias invalid');
      bOp = options.bias;
    }
    if (options && options.recurrentBias !== undefined) {
      var mRB = ensureOperand(this, options.recurrentBias, label, 'recurrentBias');
      checkOperandLimit(mRB, st.limits.gru.recurrentBias, label, 'recurrentBias');
      if (mRB.dataType !== dt || mRB.shape[0] !== numDirs || mRB.shape[1] !== 3 * hs) throw opError(label, 'gru recurrentBias invalid');
      rbOp = options.recurrentBias;
    }
    if (options && options.initialHiddenState !== undefined) {
      var mH0 = ensureOperand(this, options.initialHiddenState, label, 'initialHiddenState');
      checkOperandLimit(mH0, st.limits.gru.initialHiddenState, label, 'initialHiddenState');
      if (mH0.dataType !== dt || mH0.shape[0] !== numDirs || mH0.shape[1] !== batch || mH0.shape[2] !== hs) {
        throw opError(label, 'gru initialHiddenState invalid');
      }
      h0Op = options.initialHiddenState;
    }
    var specs = [{ dataType: dt, shape: [numDirs, batch, hs] }];
    checkOutputByteLength(dt, [numDirs, batch, hs], label);
    checkOutputByteLength(dt, [stp, numDirs, batch, hs], label);
    if (returnSeq) {
      specs.push({ dataType: dt, shape: [stp, numDirs, batch, hs] });
    }
    return makeMultiOutputOps(this, 'gru', [input, weight, recurrentWeight, bOp, rbOp, h0Op],
      { steps: stp, hiddenSize: hs, resetAfter: resetAfter, returnSequence: returnSeq, direction: dir, layout: layout, activations: acts },
      specs);
  }, 5);

  defineMethod(MLGraphBuilder.prototype, 'lstmCell', function (input, weight, recurrentWeight, hiddenState, cellState, hiddenSize, options) {
    var st = ensureBuilderActive(this, arguments.length, 6, 'lstmCell');
    var label = getLabel(options);
    var mX = ensureOperand(this, input, label, 'input');
    var mW = ensureOperand(this, weight, label, 'weight');
    var mR = ensureOperand(this, recurrentWeight, label, 'recurrentWeight');
    var mH = ensureOperand(this, hiddenState, label, 'hiddenState');
    var mC = ensureOperand(this, cellState, label, 'cellState');
    var hs = toEnforceRangeUnsignedLong(hiddenSize, label, 'hiddenSize');
    if (hs < 1) throw opError(label, 'lstmCell hiddenSize must be > 0');
    checkOperandLimit(mX, st.limits.lstmCell.input, label, 'input');
    checkOperandLimit(mW, st.limits.lstmCell.weight, label, 'weight');
    checkOperandLimit(mR, st.limits.lstmCell.recurrentWeight, label, 'recurrentWeight');
    checkOperandLimit(mH, st.limits.lstmCell.hiddenState, label, 'hiddenState');
    checkOperandLimit(mC, st.limits.lstmCell.cellState, label, 'cellState');
    var dt = mX.dataType;
    if (mW.dataType !== dt || mR.dataType !== dt || mH.dataType !== dt || mC.dataType !== dt) {
      throw opError(label, 'lstmCell dataTypes must match');
    }
    var batch = mX.shape[0], inSize = mX.shape[1];
    if (mW.shape[0] !== 4 * hs || mW.shape[1] !== inSize) throw opError(label, 'lstmCell weight shape mismatch');
    if (mR.shape[0] !== 4 * hs || mR.shape[1] !== hs) throw opError(label, 'lstmCell recurrentWeight shape mismatch');
    if (mH.shape[0] !== batch || mH.shape[1] !== hs) throw opError(label, 'lstmCell hiddenState shape mismatch');
    if (mC.shape[0] !== batch || mC.shape[1] !== hs) throw opError(label, 'lstmCell cellState shape mismatch');
    var layout = (options && options.layout !== undefined) ? toEnum(options.layout, LSTM_LAYOUTS, label, 'layout') : 'iofg';
    var acts = parseRnnActs(options, 3, ['sigmoid', 'tanh', 'tanh'], label);
    var bOp = null, rbOp = null, pOp = null;
    if (options && options.bias !== undefined) {
      var mB = ensureOperand(this, options.bias, label, 'bias');
      checkOperandLimit(mB, st.limits.lstmCell.bias, label, 'bias');
      if (mB.dataType !== dt || mB.shape[0] !== 4 * hs) throw opError(label, 'lstmCell bias invalid');
      bOp = options.bias;
    }
    if (options && options.recurrentBias !== undefined) {
      var mRB = ensureOperand(this, options.recurrentBias, label, 'recurrentBias');
      checkOperandLimit(mRB, st.limits.lstmCell.recurrentBias, label, 'recurrentBias');
      if (mRB.dataType !== dt || mRB.shape[0] !== 4 * hs) throw opError(label, 'lstmCell recurrentBias invalid');
      rbOp = options.recurrentBias;
    }
    if (options && options.peepholeWeight !== undefined) {
      var mP = ensureOperand(this, options.peepholeWeight, label, 'peepholeWeight');
      checkOperandLimit(mP, st.limits.lstmCell.peepholeWeight, label, 'peepholeWeight');
      if (mP.dataType !== dt || mP.shape[0] !== 3 * hs) throw opError(label, 'lstmCell peepholeWeight invalid');
      pOp = options.peepholeWeight;
    }
    checkOutputByteLength(dt, [batch, hs], label);
    return makeMultiOutputOps(this, 'lstmCell',
      [input, weight, recurrentWeight, hiddenState, cellState, bOp, rbOp, pOp],
      { hiddenSize: hs, layout: layout, activations: acts },
      [{ dataType: dt, shape: [batch, hs] }, { dataType: dt, shape: [batch, hs] }]);
  }, 6);

  defineMethod(MLGraphBuilder.prototype, 'lstm', function (input, weight, recurrentWeight, steps, hiddenSize, options) {
    var st = ensureBuilderActive(this, arguments.length, 5, 'lstm');
    var label = getLabel(options);
    var mX = ensureOperand(this, input, label, 'input');
    var mW = ensureOperand(this, weight, label, 'weight');
    var mR = ensureOperand(this, recurrentWeight, label, 'recurrentWeight');
    var stp = toEnforceRangeUnsignedLong(steps, label, 'steps');
    var hs = toEnforceRangeUnsignedLong(hiddenSize, label, 'hiddenSize');
    if (stp < 1 || hs < 1) throw opError(label, 'lstm steps and hiddenSize must be > 0');
    checkOperandLimit(mX, st.limits.lstm.input, label, 'input');
    checkOperandLimit(mW, st.limits.lstm.weight, label, 'weight');
    checkOperandLimit(mR, st.limits.lstm.recurrentWeight, label, 'recurrentWeight');
    var dt = mX.dataType;
    if (mW.dataType !== dt || mR.dataType !== dt) throw opError(label, 'lstm dataTypes must match');
    var dir = (options && options.direction !== undefined) ? toEnum(options.direction, RNN_DIRS, label, 'direction') : 'forward';
    var numDirs = dir === 'both' ? 2 : 1;
    var batch = mX.shape[1], inSize = mX.shape[2];
    if (mX.shape[0] !== stp) throw opError(label, 'lstm input steps mismatch');
    if (mW.shape[0] !== numDirs || mW.shape[1] !== 4 * hs || mW.shape[2] !== inSize) throw opError(label, 'lstm weight shape mismatch');
    if (mR.shape[0] !== numDirs || mR.shape[1] !== 4 * hs || mR.shape[2] !== hs) throw opError(label, 'lstm recurrentWeight shape mismatch');
    var layout = (options && options.layout !== undefined) ? toEnum(options.layout, LSTM_LAYOUTS, label, 'layout') : 'iofg';
    var returnSeq = !!(options && options.returnSequence);
    var acts = parseRnnActs(options, 3, ['sigmoid', 'tanh', 'tanh'], label);
    var bOp = null, rbOp = null, pOp = null, h0Op = null, c0Op = null;
    if (options && options.bias !== undefined) {
      var mB = ensureOperand(this, options.bias, label, 'bias');
      checkOperandLimit(mB, st.limits.lstm.bias, label, 'bias');
      if (mB.dataType !== dt || mB.shape[0] !== numDirs || mB.shape[1] !== 4 * hs) throw opError(label, 'lstm bias invalid');
      bOp = options.bias;
    }
    if (options && options.recurrentBias !== undefined) {
      var mRB = ensureOperand(this, options.recurrentBias, label, 'recurrentBias');
      checkOperandLimit(mRB, st.limits.lstm.recurrentBias, label, 'recurrentBias');
      if (mRB.dataType !== dt || mRB.shape[0] !== numDirs || mRB.shape[1] !== 4 * hs) throw opError(label, 'lstm recurrentBias invalid');
      rbOp = options.recurrentBias;
    }
    if (options && options.peepholeWeight !== undefined) {
      var mP = ensureOperand(this, options.peepholeWeight, label, 'peepholeWeight');
      checkOperandLimit(mP, st.limits.lstm.peepholeWeight, label, 'peepholeWeight');
      if (mP.dataType !== dt || mP.shape[0] !== numDirs || mP.shape[1] !== 3 * hs) throw opError(label, 'lstm peepholeWeight invalid');
      pOp = options.peepholeWeight;
    }
    if (options && options.initialHiddenState !== undefined) {
      var mH0 = ensureOperand(this, options.initialHiddenState, label, 'initialHiddenState');
      checkOperandLimit(mH0, st.limits.lstm.initialHiddenState, label, 'initialHiddenState');
      if (mH0.dataType !== dt || mH0.shape[0] !== numDirs || mH0.shape[1] !== batch || mH0.shape[2] !== hs) {
        throw opError(label, 'lstm initialHiddenState invalid');
      }
      h0Op = options.initialHiddenState;
    }
    if (options && options.initialCellState !== undefined) {
      var mC0 = ensureOperand(this, options.initialCellState, label, 'initialCellState');
      checkOperandLimit(mC0, st.limits.lstm.initialCellState, label, 'initialCellState');
      if (mC0.dataType !== dt || mC0.shape[0] !== numDirs || mC0.shape[1] !== batch || mC0.shape[2] !== hs) {
        throw opError(label, 'lstm initialCellState invalid');
      }
      c0Op = options.initialCellState;
    }
    var specs = [
      { dataType: dt, shape: [numDirs, batch, hs] },
      { dataType: dt, shape: [numDirs, batch, hs] }
    ];
    checkOutputByteLength(dt, [numDirs, batch, hs], label);
    checkOutputByteLength(dt, [stp, numDirs, batch, hs], label);
    if (returnSeq) {
      specs.push({ dataType: dt, shape: [stp, numDirs, batch, hs] });
    }
    return makeMultiOutputOps(this, 'lstm',
      [input, weight, recurrentWeight, bOp, rbOp, pOp, h0Op, c0Op],
      { steps: stp, hiddenSize: hs, returnSequence: returnSeq, direction: dir, layout: layout, activations: acts },
      specs);
  }, 5);

})();
