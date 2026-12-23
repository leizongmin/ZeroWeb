// ============================================================================
// part31-sensors.js — W3C Generic Sensor API & Concrete Sensors
// https://w3c.github.io/sensors/
// https://w3c.github.io/accelerometer/
// https://w3c.github.io/gyroscope/
// https://w3c.github.io/magnetometer/
// https://w3c.github.io/orientation-sensor/
// https://w3c.github.io/ambient-light/
// ============================================================================
(function () {
  // All Generic Sensor interfaces are [SecureContext]
  if (globalThis.isSecureContext === false) return;

  var _brand = {};
  var _isWindow = typeof globalThis.Window === 'function' || typeof globalThis.document === 'object';

  function _lockProto(ctor) {
    Object.defineProperty(ctor, 'prototype', {
      value: ctor.prototype, writable: false, enumerable: false, configurable: false
    });
  }

  function _inherit(sub, sup, name) {
    sub.prototype = Object.create(sup.prototype);
    Object.setPrototypeOf(sub, sup);
    Object.defineProperty(sub.prototype, 'constructor', {
      value: sub, writable: true, enumerable: false, configurable: true
    });
    Object.defineProperty(sub.prototype, Symbol.toStringTag, {
      value: name, writable: false, enumerable: false, configurable: true
    });
    _lockProto(sub);
  }

  function _expose(name, ctor) {
    Object.defineProperty(globalThis, name, {
      value: ctor, writable: true, enumerable: false, configurable: true
    });
  }

  function _defGetter(proto, propName, getterFn) {
    Object.defineProperty(getterFn, 'name', { value: 'get ' + propName, configurable: true });
    Object.defineProperty(proto, propName, {
      get: getterFn,
      enumerable: true,
      configurable: true
    });
  }

  function _defineEventHandler(proto, propName, eventType, checkFn) {
    var slot = '_zwOn_' + eventType;
    var gFn = function () {
      if (checkFn && !checkFn(this)) throw new TypeError('Illegal invocation');
      return this[slot] || null;
    };
    var sFn = function (fn) {
      if (checkFn && !checkFn(this)) throw new TypeError('Illegal invocation');
      var prev = this[slot];
      if (prev && typeof this.removeEventListener === 'function') {
        this.removeEventListener(eventType, prev);
      }
      var next = (typeof fn === 'function') ? fn : null;
      Object.defineProperty(this, slot, { value: next, writable: true, enumerable: false, configurable: true });
      if (next && typeof this.addEventListener === 'function') {
        this.addEventListener(eventType, next);
      }
    };
    Object.defineProperty(gFn, 'name', { value: 'get ' + propName, configurable: true });
    Object.defineProperty(sFn, 'name', { value: 'set ' + propName, configurable: true });
    Object.defineProperty(proto, propName, {
      get: gFn,
      set: sFn,
      enumerable: true, configurable: true
    });
  }

  // Virtual sensor registry (backed by test_driver.*_virtual_sensor hooks)
  var _virtualSensors = {};
  var _activeSensors = [];

  globalThis.__zwVirtualSensors = {
    create: function (type, options) {
      var opts = options || {};
      var key = String(type || '');
      if (_virtualSensors[key]) {
        return Promise.reject(new globalThis.DOMException('Virtual sensor already exists: ' + key, 'InvalidStateError'));
      }
      _virtualSensors[key] = {
        type: key,
        connected: opts.connected !== undefined ? Boolean(opts.connected) : true,
        minSamplingFrequency: opts.minSamplingFrequency !== undefined ? Number(opts.minSamplingFrequency) : 1,
        maxSamplingFrequency: opts.maxSamplingFrequency !== undefined ? Number(opts.maxSamplingFrequency) : 60,
        reading: null,
        requestedSamplingFrequency: 0
      };
      return Promise.resolve();
    },
    update: function (type, reading) {
      var key = String(type || '');
      var vs = _virtualSensors[key];
      if (!vs) {
        return Promise.reject(new globalThis.DOMException('Virtual sensor not found: ' + key, 'InvalidStateError'));
      }
      vs.reading = reading || {};
      var ts = (typeof globalThis.performance === 'object' && typeof globalThis.performance.now === 'function')
        ? globalThis.performance.now()
        : Date.now();
      for (var i = 0; i < _activeSensors.length; i++) {
        var s = _activeSensors[i];
        if (s._zwSensor && s._zwSensor.driverType === key && s._zwSensor.state === 'activated') {
          s._zwSensor.reading = Object.assign({}, vs.reading);
          s._zwSensor.hasReading = true;
          s._zwSensor.timestamp = ts;
          _dispatchSensorEvent(s, 'reading');
        }
      }
      return Promise.resolve();
    },
    remove: function (type) {
      var key = String(type || '');
      delete _virtualSensors[key];
      for (var i = _activeSensors.length - 1; i >= 0; i--) {
        var s = _activeSensors[i];
        if (s._zwSensor && s._zwSensor.driverType === key) {
          s._zwSensor.state = 'idle';
          s._zwSensor.activated = false;
          s._zwSensor.hasReading = false;
          s._zwSensor.timestamp = null;
          s._zwSensor.reading = null;
          _activeSensors.splice(i, 1);
        }
      }
      return Promise.resolve();
    },
    getInfo: function (type) {
      var key = String(type || '');
      var vs = _virtualSensors[key];
      if (!vs) {
        return Promise.reject(new globalThis.DOMException('Virtual sensor not found: ' + key, 'InvalidStateError'));
      }
      var maxReq = 0;
      for (var i = 0; i < _activeSensors.length; i++) {
        var s = _activeSensors[i];
        if (s._zwSensor && s._zwSensor.driverType === key && s._zwSensor.state === 'activated') {
          if (s._zwSensor.frequency > maxReq) maxReq = s._zwSensor.frequency;
        }
      }
      return Promise.resolve({ requestedSamplingFrequency: maxReq });
    }
  };

  function _dispatchSensorEvent(sensor, type) {
    try {
      if (typeof sensor.dispatchEvent === 'function' && typeof globalThis.Event === 'function') {
        sensor.dispatchEvent(new globalThis.Event(type));
      }
    } catch (_e) {}
  }

  function _dispatchSensorError(sensor, domErr) {
    try {
      if (typeof sensor.dispatchEvent === 'function') {
        sensor.dispatchEvent(new SensorErrorEvent('error', { error: domErr }));
      }
    } catch (_e) {}
  }

  function _parseSensorOptions(options, allowRefFrame) {
    if (options !== undefined && options !== null && typeof options !== 'object') {
      throw new TypeError('SensorOptions must be an object.');
    }
    var opts = options || {};
    var freq = 10;
    if (opts.frequency !== undefined) {
      var f = Number(opts.frequency);
      if (!isFinite(f) || isNaN(f)) {
        throw new TypeError("Failed to construct sensor: The provided double value is non-finite.");
      }
      freq = f;
    }
    var refFrame = 'device';
    if (allowRefFrame && opts.referenceFrame !== undefined) {
      var rf = String(opts.referenceFrame);
      if (rf !== 'device' && rf !== 'screen') {
        throw new TypeError("Failed to construct sensor: The provided value '" + rf + "' is not a valid enum value of type LocalCoordinateSystem.");
      }
      refFrame = rf;
    }
    return { frequency: freq, referenceFrame: refFrame };
  }

  // ==========================================================================
  // 1. SensorErrorEvent (https://w3c.github.io/sensors/#sensorerrorevent)
  // ==========================================================================
  function SensorErrorEvent(type, errorEventInitDict) {
    if (!(this instanceof SensorErrorEvent)) {
      throw new TypeError("Failed to construct 'SensorErrorEvent': Please use the 'new' operator.");
    }
    if (arguments.length < 2) {
      throw new TypeError("Failed to construct 'SensorErrorEvent': 2 arguments required, but only " + arguments.length + " present.");
    }
    if (!errorEventInitDict || typeof errorEventInitDict !== 'object') {
      throw new TypeError("Failed to construct 'SensorErrorEvent': parameter 2 is not an object.");
    }
    if (!errorEventInitDict.error || !(errorEventInitDict.error instanceof globalThis.DOMException)) {
      throw new TypeError("Failed to construct 'SensorErrorEvent': Failed to read the 'error' property from 'SensorErrorEventInit': Required member is not a DOMException.");
    }
    var ev;
    if (typeof globalThis.Event === 'function') {
      ev = new globalThis.Event(String(type), errorEventInitDict);
      Object.setPrototypeOf(ev, new.target.prototype);
    } else {
      ev = this;
    }
    Object.defineProperty(ev, '_zwSeeErr', {
      value: errorEventInitDict.error, writable: false, enumerable: false, configurable: false
    });
    return ev;
  }
  Object.defineProperty(SensorErrorEvent, 'length', { value: 2, configurable: true });
  _inherit(SensorErrorEvent, globalThis.Event || Object, 'SensorErrorEvent');
  _defGetter(SensorErrorEvent.prototype, 'error', function () {
    if (!this || !this._zwSeeErr) throw new TypeError('Illegal invocation');
    return this._zwSeeErr;
  });
  _expose('SensorErrorEvent', SensorErrorEvent);

  // ==========================================================================
  // 2. Sensor (https://w3c.github.io/sensors/#sensor)
  // ==========================================================================
  function Sensor(brand, meta) {
    if (brand !== _brand) throw new TypeError('Illegal constructor');
    if (typeof globalThis.EventTarget === 'function') {
      try { globalThis.EventTarget.call(this); } catch (_eEt) {}
    }
    Object.defineProperty(this, '_zwSensor', {
      value: {
        driverType: meta.driverType,
        permissionName: meta.permissionName,
        frequency: meta.frequency || 10,
        referenceFrame: meta.referenceFrame || 'device',
        state: 'idle',
        activated: false,
        hasReading: false,
        timestamp: null,
        reading: null
      },
      writable: false, enumerable: false, configurable: false
    });
  }
  Object.defineProperty(Sensor, 'length', { value: 0, configurable: true });
  _inherit(Sensor, globalThis.EventTarget || Object, 'Sensor');

  var _sensorCheck = function (o) { return Boolean(o && o._zwSensor); };
  _defGetter(Sensor.prototype, 'activated', function () {
    if (!_sensorCheck(this)) throw new TypeError('Illegal invocation');
    return this._zwSensor.activated;
  });
  _defGetter(Sensor.prototype, 'hasReading', function () {
    if (!_sensorCheck(this)) throw new TypeError('Illegal invocation');
    return this._zwSensor.hasReading;
  });
  _defGetter(Sensor.prototype, 'timestamp', function () {
    if (!_sensorCheck(this)) throw new TypeError('Illegal invocation');
    return this._zwSensor.timestamp;
  });
  Sensor.prototype.start = function start() {
    if (!_sensorCheck(this)) throw new TypeError('Illegal invocation');
    var st = this._zwSensor;
    if (st.state === 'activating' || st.state === 'activated') return;
    st.state = 'activating';
    var self = this;
    Promise.resolve().then(function () {
      if (st.state !== 'activating') return;
      var perm = (typeof globalThis.__zwPermissionState === 'function')
        ? globalThis.__zwPermissionState(st.permissionName)
        : 'granted';
      if (perm === 'denied') {
        st.state = 'idle';
        st.activated = false;
        _dispatchSensorError(self, new globalThis.DOMException('Permission to access sensor was denied.', 'NotAllowedError'));
        return;
      }
      var vs = _virtualSensors[st.driverType];
      if (!vs || !vs.connected) {
        st.state = 'idle';
        st.activated = false;
        _dispatchSensorError(self, new globalThis.DOMException('Could not connect to a sensor.', 'NotReadableError'));
        return;
      }
      var clampedFreq = Math.min(Math.max(st.frequency, vs.minSamplingFrequency), vs.maxSamplingFrequency);
      st.frequency = clampedFreq;
      st.state = 'activated';
      st.activated = true;
      if (_activeSensors.indexOf(self) === -1) _activeSensors.push(self);
      _dispatchSensorEvent(self, 'activate');
      if (vs.reading && st.state === 'activated') {
        st.reading = Object.assign({}, vs.reading);
        st.hasReading = true;
        st.timestamp = (typeof globalThis.performance === 'object' && typeof globalThis.performance.now === 'function')
          ? globalThis.performance.now()
          : Date.now();
        _dispatchSensorEvent(self, 'reading');
      }
    });
  };
  Object.defineProperty(Sensor.prototype.start, 'length', { value: 0, configurable: true });
  Sensor.prototype.stop = function stop() {
    if (!_sensorCheck(this)) throw new TypeError('Illegal invocation');
    var st = this._zwSensor;
    if (st.state === 'idle') return;
    st.state = 'idle';
    st.activated = false;
    st.hasReading = false;
    st.timestamp = null;
    st.reading = null;
    var idx = _activeSensors.indexOf(this);
    if (idx !== -1) _activeSensors.splice(idx, 1);
  };
  Object.defineProperty(Sensor.prototype.stop, 'length', { value: 0, configurable: true });
  _defineEventHandler(Sensor.prototype, 'onreading', 'reading', _sensorCheck);
  _defineEventHandler(Sensor.prototype, 'onactivate', 'activate', _sensorCheck);
  _defineEventHandler(Sensor.prototype, 'onerror', 'error', _sensorCheck);
  _expose('Sensor', Sensor);

  if (!_isWindow) return;

  function _readVal(sensor, key) {
    var st = sensor._zwSensor;
    if (!st || !st.hasReading || !st.reading || st.reading[key] === undefined || st.reading[key] === null) {
      return null;
    }
    return Number(st.reading[key]);
  }

  // ==========================================================================
  // 3. Accelerometer / LinearAccelerationSensor / GravitySensor
  // ==========================================================================
  function Accelerometer(options) {
    if (!(this instanceof Accelerometer)) {
      throw new TypeError("Failed to construct 'Accelerometer': Please use the 'new' operator.");
    }
    var parsed = _parseSensorOptions(options, true);
    Sensor.call(this, _brand, {
      driverType: 'accelerometer',
      permissionName: 'accelerometer',
      frequency: parsed.frequency,
      referenceFrame: parsed.referenceFrame
    });
    Object.defineProperty(this, '_zwAccel', { value: true, enumerable: false });
  }
  Object.defineProperty(Accelerometer, 'length', { value: 0, configurable: true });
  _inherit(Accelerometer, Sensor, 'Accelerometer');
  ['x', 'y', 'z'].forEach(function (axis) {
    _defGetter(Accelerometer.prototype, axis, function () {
      if (!this || !this._zwAccel) throw new TypeError('Illegal invocation');
      return _readVal(this, axis);
    });
  });
  _expose('Accelerometer', Accelerometer);

  function LinearAccelerationSensor(options) {
    if (!(this instanceof LinearAccelerationSensor)) {
      throw new TypeError("Failed to construct 'LinearAccelerationSensor': Please use the 'new' operator.");
    }
    var parsed = _parseSensorOptions(options, true);
    Sensor.call(this, _brand, {
      driverType: 'linear-acceleration',
      permissionName: 'accelerometer',
      frequency: parsed.frequency,
      referenceFrame: parsed.referenceFrame
    });
    Object.defineProperty(this, '_zwAccel', { value: true, enumerable: false });
  }
  Object.defineProperty(LinearAccelerationSensor, 'length', { value: 0, configurable: true });
  _inherit(LinearAccelerationSensor, Accelerometer, 'LinearAccelerationSensor');
  _expose('LinearAccelerationSensor', LinearAccelerationSensor);

  function GravitySensor(options) {
    if (!(this instanceof GravitySensor)) {
      throw new TypeError("Failed to construct 'GravitySensor': Please use the 'new' operator.");
    }
    var parsed = _parseSensorOptions(options, true);
    Sensor.call(this, _brand, {
      driverType: 'gravity',
      permissionName: 'accelerometer',
      frequency: parsed.frequency,
      referenceFrame: parsed.referenceFrame
    });
    Object.defineProperty(this, '_zwAccel', { value: true, enumerable: false });
  }
  Object.defineProperty(GravitySensor, 'length', { value: 0, configurable: true });
  _inherit(GravitySensor, Accelerometer, 'GravitySensor');
  _expose('GravitySensor', GravitySensor);

  // ==========================================================================
  // 4. Gyroscope
  // ==========================================================================
  function Gyroscope(options) {
    if (!(this instanceof Gyroscope)) {
      throw new TypeError("Failed to construct 'Gyroscope': Please use the 'new' operator.");
    }
    var parsed = _parseSensorOptions(options, true);
    Sensor.call(this, _brand, {
      driverType: 'gyroscope',
      permissionName: 'gyroscope',
      frequency: parsed.frequency,
      referenceFrame: parsed.referenceFrame
    });
    Object.defineProperty(this, '_zwGyro', { value: true, enumerable: false });
  }
  Object.defineProperty(Gyroscope, 'length', { value: 0, configurable: true });
  _inherit(Gyroscope, Sensor, 'Gyroscope');
  ['x', 'y', 'z'].forEach(function (axis) {
    _defGetter(Gyroscope.prototype, axis, function () {
      if (!this || !this._zwGyro) throw new TypeError('Illegal invocation');
      return _readVal(this, axis);
    });
  });
  _expose('Gyroscope', Gyroscope);

  // ==========================================================================
  // 5. Magnetometer / UncalibratedMagnetometer
  // ==========================================================================
  function Magnetometer(options) {
    if (!(this instanceof Magnetometer)) {
      throw new TypeError("Failed to construct 'Magnetometer': Please use the 'new' operator.");
    }
    var parsed = _parseSensorOptions(options, true);
    Sensor.call(this, _brand, {
      driverType: 'magnetometer',
      permissionName: 'magnetometer',
      frequency: parsed.frequency,
      referenceFrame: parsed.referenceFrame
    });
    Object.defineProperty(this, '_zwMag', { value: true, enumerable: false });
  }
  Object.defineProperty(Magnetometer, 'length', { value: 0, configurable: true });
  _inherit(Magnetometer, Sensor, 'Magnetometer');
  ['x', 'y', 'z'].forEach(function (axis) {
    _defGetter(Magnetometer.prototype, axis, function () {
      if (!this || !this._zwMag) throw new TypeError('Illegal invocation');
      return _readVal(this, axis);
    });
  });
  _expose('Magnetometer', Magnetometer);

  function UncalibratedMagnetometer(options) {
    if (!(this instanceof UncalibratedMagnetometer)) {
      throw new TypeError("Failed to construct 'UncalibratedMagnetometer': Please use the 'new' operator.");
    }
    var parsed = _parseSensorOptions(options, true);
    Sensor.call(this, _brand, {
      driverType: 'uncalibrated-magnetometer',
      permissionName: 'magnetometer',
      frequency: parsed.frequency,
      referenceFrame: parsed.referenceFrame
    });
    Object.defineProperty(this, '_zwUmag', { value: true, enumerable: false });
  }
  Object.defineProperty(UncalibratedMagnetometer, 'length', { value: 0, configurable: true });
  _inherit(UncalibratedMagnetometer, Sensor, 'UncalibratedMagnetometer');
  ['x', 'y', 'z', 'xBias', 'yBias', 'zBias'].forEach(function (prop) {
    _defGetter(UncalibratedMagnetometer.prototype, prop, function () {
      if (!this || !this._zwUmag) throw new TypeError('Illegal invocation');
      return _readVal(this, prop);
    });
  });
  _expose('UncalibratedMagnetometer', UncalibratedMagnetometer);

  // ==========================================================================
  // 6. OrientationSensor / AbsoluteOrientationSensor / RelativeOrientationSensor
  // ==========================================================================
  function OrientationSensor(brand, meta) {
    if (brand !== _brand) throw new TypeError('Illegal constructor');
    Sensor.call(this, _brand, meta);
    Object.defineProperty(this, '_zwOrient', { value: true, enumerable: false });
  }
  Object.defineProperty(OrientationSensor, 'length', { value: 0, configurable: true });
  _inherit(OrientationSensor, Sensor, 'OrientationSensor');
  _defGetter(OrientationSensor.prototype, 'quaternion', function () {
    if (!this || !this._zwOrient) throw new TypeError('Illegal invocation');
    var st = this._zwSensor;
    if (!st.hasReading || !st.reading) return null;
    var q = st.reading.quaternion;
    if (Array.isArray(q) && q.length === 4) {
      return Object.freeze([Number(q[0]), Number(q[1]), Number(q[2]), Number(q[3])]);
    }
    if (st.reading.x !== undefined && st.reading.y !== undefined &&
        st.reading.z !== undefined && st.reading.w !== undefined) {
      return Object.freeze([Number(st.reading.x), Number(st.reading.y), Number(st.reading.z), Number(st.reading.w)]);
    }
    return null;
  });
  OrientationSensor.prototype.populateMatrix = function populateMatrix(targetMatrix) {
    if (!this || !this._zwOrient) throw new TypeError('Illegal invocation');
    if (arguments.length < 1) {
      throw new TypeError("Failed to execute 'populateMatrix' on 'OrientationSensor': 1 argument required.");
    }
    var isF32 = typeof Float32Array === 'function' && targetMatrix instanceof Float32Array;
    var isF64 = typeof Float64Array === 'function' && targetMatrix instanceof Float64Array;
    var isDM = typeof globalThis.DOMMatrix === 'function' && targetMatrix instanceof globalThis.DOMMatrix;
    if (!isF32 && !isF64 && !isDM) {
      throw new TypeError("Failed to execute 'populateMatrix' on 'OrientationSensor': targetMatrix must be Float32Array, Float64Array, or DOMMatrix.");
    }
    if ((isF32 || isF64) && targetMatrix.length < 16) {
      throw new TypeError("Failed to execute 'populateMatrix' on 'OrientationSensor': Target buffer must have at least 16 elements.");
    }
    var q = this.quaternion;
    if (!q) {
      throw new globalThis.DOMException('OrientationSensor has no reading.', 'NotReadableError');
    }
    var x = q[0], y = q[1], z = q[2], w = q[3];
    // https://w3c.github.io/orientation-sensor/#orientationsensor-populatematrix
    var m = [
      1 - 2 * y * y - 2 * z * z, 2 * x * y - 2 * z * w,     2 * x * z + 2 * y * w,     0,
      2 * x * y + 2 * z * w,     1 - 2 * x * x - 2 * z * z, 2 * y * z - 2 * x * w,     0,
      2 * x * z - 2 * y * w,     2 * y * z + 2 * x * w,     1 - 2 * x * x - 2 * y * y, 0,
      0,                         0,                         0,                         1
    ];
    if (isDM) {
      targetMatrix.m11 = m[0];  targetMatrix.m12 = m[1];  targetMatrix.m13 = m[2];  targetMatrix.m14 = m[3];
      targetMatrix.m21 = m[4];  targetMatrix.m22 = m[5];  targetMatrix.m23 = m[6];  targetMatrix.m24 = m[7];
      targetMatrix.m31 = m[8];  targetMatrix.m32 = m[9];  targetMatrix.m33 = m[10]; targetMatrix.m34 = m[11];
      targetMatrix.m41 = m[12]; targetMatrix.m42 = m[13]; targetMatrix.m43 = m[14]; targetMatrix.m44 = m[15];
    } else {
      for (var i = 0; i < 16; i++) targetMatrix[i] = m[i];
    }
  };
  Object.defineProperty(OrientationSensor.prototype.populateMatrix, 'length', { value: 1, configurable: true });
  _expose('OrientationSensor', OrientationSensor);

  function AbsoluteOrientationSensor(options) {
    if (!(this instanceof AbsoluteOrientationSensor)) {
      throw new TypeError("Failed to construct 'AbsoluteOrientationSensor': Please use the 'new' operator.");
    }
    var parsed = _parseSensorOptions(options, true);
    OrientationSensor.call(this, _brand, {
      driverType: 'absolute-orientation',
      permissionName: 'accelerometer',
      frequency: parsed.frequency,
      referenceFrame: parsed.referenceFrame
    });
  }
  Object.defineProperty(AbsoluteOrientationSensor, 'length', { value: 0, configurable: true });
  _inherit(AbsoluteOrientationSensor, OrientationSensor, 'AbsoluteOrientationSensor');
  _expose('AbsoluteOrientationSensor', AbsoluteOrientationSensor);

  function RelativeOrientationSensor(options) {
    if (!(this instanceof RelativeOrientationSensor)) {
      throw new TypeError("Failed to construct 'RelativeOrientationSensor': Please use the 'new' operator.");
    }
    var parsed = _parseSensorOptions(options, true);
    OrientationSensor.call(this, _brand, {
      driverType: 'relative-orientation',
      permissionName: 'accelerometer',
      frequency: parsed.frequency,
      referenceFrame: parsed.referenceFrame
    });
  }
  Object.defineProperty(RelativeOrientationSensor, 'length', { value: 0, configurable: true });
  _inherit(RelativeOrientationSensor, OrientationSensor, 'RelativeOrientationSensor');
  _expose('RelativeOrientationSensor', RelativeOrientationSensor);

  // ==========================================================================
  // 7. AmbientLightSensor (https://w3c.github.io/ambient-light/)
  // ==========================================================================
  function AmbientLightSensor(options) {
    if (!(this instanceof AmbientLightSensor)) {
      throw new TypeError("Failed to construct 'AmbientLightSensor': Please use the 'new' operator.");
    }
    var parsed = _parseSensorOptions(options, false);
    Sensor.call(this, _brand, {
      driverType: 'ambient-light',
      permissionName: 'ambient-light-sensor',
      frequency: parsed.frequency,
      referenceFrame: 'device'
    });
    Object.defineProperty(this, '_zwAls', { value: true, enumerable: false });
  }
  Object.defineProperty(AmbientLightSensor, 'length', { value: 0, configurable: true });
  _inherit(AmbientLightSensor, Sensor, 'AmbientLightSensor');
  _defGetter(AmbientLightSensor.prototype, 'illuminance', function () {
    if (!this || !this._zwAls) throw new TypeError('Illegal invocation');
    return _readVal(this, 'illuminance');
  });
  _expose('AmbientLightSensor', AmbientLightSensor);
})();
