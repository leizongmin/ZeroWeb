// part67-orientation-event.js — Device Orientation and Motion (W3C)
// Exposes DeviceOrientationEvent / DeviceMotionEvent and their helper
// interfaces, static requestPermission(), Window event handlers and the
// testdriver virtual-sensor bridge used by the orientation-event corpus.
// https://w3c.github.io/deviceorientation/

(function () {
  'use strict';
  if (globalThis.__zwOrientationEventInternal) return;
  if (globalThis.isSecureContext !== true) return;
  if (typeof globalThis.Event !== 'function') return;

  var EventCtor = globalThis.Event;
  var DOMExceptionCtor = globalThis.DOMException;

  function _setFnMeta(fn, name, length) {
    if (name !== undefined) {
      try { Object.defineProperty(fn, 'name', { value: name, configurable: true }); } catch (_e1) {}
    }
    if (length !== undefined) {
      try { Object.defineProperty(fn, 'length', { value: length, configurable: true }); } catch (_e2) {}
    }
    return fn;
  }
  function _defGetter(proto, name, fn) {
    _setFnMeta(fn, 'get ' + name, 0);
    Object.defineProperty(proto, name, {
      get: fn, enumerable: true, configurable: true
    });
  }
  function _defMethod(obj, name, fn, length) {
    _setFnMeta(fn, name, length);
    Object.defineProperty(obj, name, {
      value: fn, writable: true, enumerable: true, configurable: true
    });
  }
  function _sealInterface(ctor, name, parentCtor) {
    if (parentCtor) {
      try { Object.setPrototypeOf(ctor.prototype, parentCtor.prototype); } catch (_e1) {}
      try { Object.setPrototypeOf(ctor, parentCtor); } catch (_e2) {}
    }
    Object.defineProperty(ctor, 'prototype', {
      value: ctor.prototype, writable: false, enumerable: false, configurable: false
    });
    try { Object.defineProperty(ctor, 'name', { value: name, configurable: true }); } catch (_e3) {}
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
  function _typeErr(msg) { return new (globalThis.TypeError || TypeError)(String(msg)); }
  function _domErr(msg, name) {
    if (typeof DOMExceptionCtor === 'function') return new DOMExceptionCtor(String(msg), String(name));
    var e = new Error(String(msg)); e.name = String(name); return e;
  }
  function _defReadonlySlot(proto, slot, props) {
    for (var i = 0; i < props.length; i++) {
      (function (prop) {
        _defGetter(proto, prop, function () {
          if (!this || !this[slot]) throw _typeErr('Illegal invocation');
          return this[slot][prop];
        });
      })(props[i]);
    }
  }
  function _copyEventBase(target, type, init) {
    var ev = EventCtor.call(target, String(type), init);
    if (ev && ev !== target) {
      // EventCtor returns the same target when this is a derived instance;
      // fallback for non-subclass callers.
      var names = Object.getOwnPropertyNames(ev);
      for (var i = 0; i < names.length; i++) {
        var d = Object.getOwnPropertyDescriptor(ev, names[i]);
        if (d && names[i] !== 'constructor') {
          try { Object.defineProperty(target, names[i], d); } catch (_e) {}
        }
      }
      try { Object.setPrototypeOf(target, protoOf(target)); } catch (_e2) {}
    }
  }
  function protoOf(o) {
    try { return Object.getPrototypeOf(o); } catch (_e) { return Object.prototype; }
  }
  function _toRestrictedDouble(v) {
    var n = Number(v);
    if (!isFinite(n)) throw _typeErr('The provided double value is non-finite.');
    return n;
  }
  function _toNullableDouble(v) {
    if (v === undefined || v === null) return null;
    var n;
    try { n = Number(v); } catch (e) { throw e; }
    if (!isFinite(n)) throw _typeErr('The provided double value is non-finite.');
    return n;
  }
  function _coarsen(v) {
    if (v === null || v === undefined) return null;
    var n = Number(v);
    if (!isFinite(n)) return n;
    return Math.round(n / 0.1) * 0.1;
  }

  // ===== DeviceMotionEventAcceleration / DeviceMotionEventRotationRate =====
  function DeviceMotionEventAcceleration() {
    throw _typeErr("Failed to construct 'DeviceMotionEventAcceleration': Illegal constructor.");
  }
  _setFnMeta(DeviceMotionEventAcceleration, 'DeviceMotionEventAcceleration', 0);
  _defReadonlySlot(DeviceMotionEventAcceleration.prototype, '_zwMotionAccelState', ['x', 'y', 'z']);
  _sealInterface(DeviceMotionEventAcceleration, 'DeviceMotionEventAcceleration');

  function DeviceMotionEventRotationRate() {
    throw _typeErr("Failed to construct 'DeviceMotionEventRotationRate': Illegal constructor.");
  }
  _setFnMeta(DeviceMotionEventRotationRate, 'DeviceMotionEventRotationRate', 0);
  _defReadonlySlot(DeviceMotionEventRotationRate.prototype, '_zwMotionRotState', ['alpha', 'beta', 'gamma']);
  _sealInterface(DeviceMotionEventRotationRate, 'DeviceMotionEventRotationRate');

  function _makeAcceleration(x, y, z) {
    var out = Object.create(DeviceMotionEventAcceleration.prototype);
    Object.defineProperty(out, '_zwMotionAccelState', {
      value: { x: x, y: y, z: z }, writable: false, enumerable: false, configurable: false
    });
    return out;
  }
  function _makeRotationRate(alpha, beta, gamma) {
    var out = Object.create(DeviceMotionEventRotationRate.prototype);
    Object.defineProperty(out, '_zwMotionRotState', {
      value: { alpha: alpha, beta: beta, gamma: gamma }, writable: false, enumerable: false, configurable: false
    });
    return out;
  }
  function _convertAccelDict(dict) {
    var o = dict;
    var x = null, y = null, z = null;
    if (o !== null && o !== undefined) {
      var vx = o.x, vy = o.y, vz = o.z;
      x = _toNullableDouble(vx);
      y = _toNullableDouble(vy);
      z = _toNullableDouble(vz);
    }
    return _makeAcceleration(x, y, z);
  }
  function _convertRotationDict(dict) {
    var o = dict;
    var a = null, b = null, g = null;
    if (o !== null && o !== undefined) {
      var va = o.alpha, vb = o.beta, vg = o.gamma;
      a = _toNullableDouble(va);
      b = _toNullableDouble(vb);
      g = _toNullableDouble(vg);
    }
    return _makeRotationRate(a, b, g);
  }

  // ===== DeviceOrientationEvent =====
  function DeviceOrientationEvent(type) {
    if (!(this instanceof DeviceOrientationEvent)) {
      throw _typeErr("Failed to construct 'DeviceOrientationEvent': Please use the 'new' operator.");
    }
    if (arguments.length < 1) {
      throw _typeErr("Failed to construct 'DeviceOrientationEvent': 1 argument required, but only 0 present.");
    }
    var init = arguments.length > 1 ? arguments[1] : undefined;
    if (init === null || init === undefined) init = {};
    else if (typeof init !== 'object' && typeof init !== 'function') init = {};
    EventCtor.call(this, String(type), init);
    var alpha = init.alpha === undefined || init.alpha === null ? null : _toRestrictedDouble(init.alpha);
    var beta = init.beta === undefined || init.beta === null ? null : _toRestrictedDouble(init.beta);
    var gamma = init.gamma === undefined || init.gamma === null ? null : _toRestrictedDouble(init.gamma);
    var absolute = init.absolute === undefined ? false : Boolean(init.absolute);
    Object.defineProperty(this, '_zwOrientationEventState', {
      value: { alpha: alpha, beta: beta, gamma: gamma, absolute: absolute },
      writable: false, enumerable: false, configurable: false
    });
  }
  _setFnMeta(DeviceOrientationEvent, 'DeviceOrientationEvent', 1);
  _sealInterface(DeviceOrientationEvent, 'DeviceOrientationEvent', EventCtor);
  function _orientationCheck() {
    if (!this || !this._zwOrientationEventState) throw _typeErr('Illegal invocation');
    return this._zwOrientationEventState;
  }
  _defGetter(DeviceOrientationEvent.prototype, 'alpha', function () {
    return _orientationCheck.call(this).alpha;
  });
  _defGetter(DeviceOrientationEvent.prototype, 'beta', function () {
    return _orientationCheck.call(this).beta;
  });
  _defGetter(DeviceOrientationEvent.prototype, 'gamma', function () {
    return _orientationCheck.call(this).gamma;
  });
  _defGetter(DeviceOrientationEvent.prototype, 'absolute', function () {
    return _orientationCheck.call(this).absolute;
  });

  function _permissionStateFor(names) {
    var stateFn = globalThis.__zwPermissionState;
    if (typeof stateFn !== 'function') return 'prompt';
    var sawDenied = false, sawPrompt = false;
    for (var i = 0; i < names.length; i++) {
      var s = String(stateFn(names[i]) || 'prompt');
      if (s === 'denied') sawDenied = true;
      else if (s !== 'granted') sawPrompt = true;
    }
    if (sawDenied) return 'denied';
    if (sawPrompt) return 'prompt';
    return 'granted';
  }
  function _permissionDenied(names) {
    return _permissionStateFor(names) === 'denied';
  }
  _defMethod(DeviceOrientationEvent, 'requestPermission', function requestPermission(absolute) {
    return Promise.resolve(_permissionStateFor(['accelerometer', 'gyroscope']));
  }, 0);

  // ===== DeviceMotionEvent =====
  function DeviceMotionEvent(type) {
    if (!(this instanceof DeviceMotionEvent)) {
      throw _typeErr("Failed to construct 'DeviceMotionEvent': Please use the 'new' operator.");
    }
    if (arguments.length < 1) {
      throw _typeErr("Failed to construct 'DeviceMotionEvent': 1 argument required, but only 0 present.");
    }
    var init = arguments.length > 1 ? arguments[1] : undefined;
    if (init === null || init === undefined) init = {};
    else if (typeof init !== 'object' && typeof init !== 'function') init = {};
    EventCtor.call(this, String(type), init);
    var acceleration = null, accelerationIncludingGravity = null, rotationRate = null;
    if (init.acceleration !== undefined) {
      acceleration = _convertAccelDict(init.acceleration === null ? null : init.acceleration);
    }
    if (init.accelerationIncludingGravity !== undefined) {
      accelerationIncludingGravity = _convertAccelDict(
        init.accelerationIncludingGravity === null ? null : init.accelerationIncludingGravity);
    }
    if (init.rotationRate !== undefined) {
      rotationRate = _convertRotationDict(init.rotationRate === null ? null : init.rotationRate);
    }
    var interval = init.interval === undefined ? 0 : _toRestrictedDouble(init.interval);
    Object.defineProperty(this, '_zwMotionEventState', {
      value: {
        acceleration: acceleration,
        accelerationIncludingGravity: accelerationIncludingGravity,
        rotationRate: rotationRate,
        interval: interval
      },
      writable: false, enumerable: false, configurable: false
    });
  }
  _setFnMeta(DeviceMotionEvent, 'DeviceMotionEvent', 1);
  _sealInterface(DeviceMotionEvent, 'DeviceMotionEvent', EventCtor);
  function _motionCheck() {
    if (!this || !this._zwMotionEventState) throw _typeErr('Illegal invocation');
    return this._zwMotionEventState;
  }
  _defGetter(DeviceMotionEvent.prototype, 'acceleration', function () {
    return _motionCheck.call(this).acceleration;
  });
  _defGetter(DeviceMotionEvent.prototype, 'accelerationIncludingGravity', function () {
    return _motionCheck.call(this).accelerationIncludingGravity;
  });
  _defGetter(DeviceMotionEvent.prototype, 'rotationRate', function () {
    return _motionCheck.call(this).rotationRate;
  });
  _defGetter(DeviceMotionEvent.prototype, 'interval', function () {
    return _motionCheck.call(this).interval;
  });
  _defMethod(DeviceMotionEvent, 'requestPermission', function requestPermission() {
    return Promise.resolve(_permissionStateFor(['accelerometer', 'gyroscope']));
  }, 0);

  // ===== iframe realm wrappers =====
  function _makeFrameCtor(activeFn, kind) {
    var Base = kind === 'orientation' ? DeviceOrientationEvent : DeviceMotionEvent;
    var WrapperName = kind === 'orientation' ? 'DeviceOrientationEvent' : 'DeviceMotionEvent';
    function IframeOrientationEvent(type) {
      var args = arguments;
      if (!(this instanceof IframeOrientationEvent)) {
        throw _typeErr("Failed to construct '" + WrapperName + "': Please use the 'new' operator.");
      }
      if (kind === 'orientation') {
        return Base.apply(this, args);
      }
      return Base.apply(this, args);
    }
    IframeOrientationEvent.prototype = Base.prototype;
    _setFnMeta(IframeOrientationEvent, WrapperName, 1);
    try {
      Object.defineProperty(IframeOrientationEvent, 'prototype', {
        value: Base.prototype, writable: false, enumerable: false, configurable: false
      });
    } catch (_eP) {}
    _defMethod(IframeOrientationEvent, 'requestPermission', function requestPermission() {
      var ok = true;
      try { ok = (typeof activeFn !== 'function') || activeFn() !== false; } catch (_eA) { ok = false; }
      if (!ok) return Promise.reject(_domErr('The document is not fully active.', 'InvalidStateError'));
      return Promise.resolve(_permissionStateFor(['accelerometer', 'gyroscope']));
    }, 0);
    return IframeOrientationEvent;
  }

  // ===== Window event handlers =====
  (function () {
    var names = ['deviceorientation', 'deviceorientationabsolute', 'devicemotion'];
    var slots = {};
    function _recv(self) {
      if (self !== undefined && self !== null && self !== globalThis &&
          !(typeof globalThis.Window === 'function' && self instanceof globalThis.Window)) {
        throw _typeErr('Illegal invocation');
      }
    }
    for (var i = 0; i < names.length; i++) {
      (function (type) {
        var prop = 'on' + type;
        var getter = function () {
          _recv(this);
          return typeof slots[type] === 'function' ? slots[type] : null;
        };
        var setter = function (fn) {
          _recv(this);
          var prev = slots[type];
          if (typeof prev === 'function' && typeof globalThis.removeEventListener === 'function') {
            globalThis.removeEventListener(type, prev);
          }
          if (typeof fn === 'function') {
            slots[type] = fn;
            if (typeof globalThis.addEventListener === 'function') globalThis.addEventListener(type, fn);
          } else {
            slots[type] = null;
          }
        };
        _setFnMeta(getter, 'get ' + prop, 0);
        _setFnMeta(setter, 'set ' + prop, 1);
        Object.defineProperty(globalThis, prop, {
          enumerable: true, configurable: true, get: getter, set: setter
        });
      })(names[i]);
    }
  })();

  // ===== document.createEvent legacy aliases =====
  var _legacyOriginal = null;
  if (globalThis.document && typeof globalThis.document.createEvent === 'function') {
    _legacyOriginal = globalThis.document.createEvent;
    globalThis.document.createEvent = function createEvent(type) {
      var t = String(type == null ? '' : type).toLowerCase();
      if (t === 'devicemotionevent') {
        var me = new DeviceMotionEvent('');
        try { me._zwUninitialized = true; } catch (_eM) {}
        return me;
      }
      if (t === 'deviceorientationevent') {
        var oe = new DeviceOrientationEvent('');
        try { oe._zwUninitialized = true; } catch (_eO) {}
        return oe;
      }
      return _legacyOriginal.apply(this, arguments);
    };
  }

  // ===== Virtual sensor -> orientation/motion event bridge =====
  var _vsStore = typeof WeakMap === 'function' ? new WeakMap() : null;
  var _sensorState = Object.create(null);
  var _emitTimer = null;
  var _emitQueued = false;

  function _hasAnySensor() {
    for (var k in _sensorState) {
      if (Object.prototype.hasOwnProperty.call(_sensorState, k)) return true;
    }
    return false;
  }
  function _pageHidden() {
    try { return globalThis.document && globalThis.document.hidden === true; } catch (_e) { return false; }
  }
  function _readingOf(name, field) {
    var s = _sensorState[name];
    if (!s || s.connected === false || !s.reading) return null;
    var v = s.reading[field];
    if (v === undefined || v === null) return null;
    try { return Number(v); } catch (_e) { return null; }
  }
  function _accelFrom(name, permsDenied) {
    if (permsDenied) return { x: null, y: null, z: null };
    return {
      x: _readingOf(name, 'x'),
      y: _readingOf(name, 'y'),
      z: _readingOf(name, 'z')
    };
  }
  function _rotationFrom() {
    var denied = _permissionDenied(['accelerometer', 'gyroscope', 'magnetometer']);
    if (denied) return { alpha: null, beta: null, gamma: null };
    var rad = Math.PI / 180;
    return {
      alpha: _readingOf('gyroscope', 'x') === null ? null : _coarsen(_readingOf('gyroscope', 'x') / rad),
      beta: _readingOf('gyroscope', 'y') === null ? null : _coarsen(_readingOf('gyroscope', 'y') / rad),
      gamma: _readingOf('gyroscope', 'z') === null ? null : _coarsen(_readingOf('gyroscope', 'z') / rad)
    };
  }
  function _fireWindowEvent(ev) {
    try {
      if (typeof globalThis._zwWinDispatchEvent === 'function') {
        globalThis._zwWinDispatchEvent(ev);
      } else if (typeof globalThis.dispatchEvent === 'function') {
        globalThis.dispatchEvent(ev);
      }
    } catch (_eFire) {}
  }
  function _emitMotion() {
    var hasAny = _sensorState['accelerometer'] || _sensorState['linear-acceleration'] ||
      _sensorState['gyroscope'];
    if (!hasAny) return;
    var permsDenied = _permissionDenied(['accelerometer', 'gyroscope']);
    function coarsenField(v) { return v === null ? null : _coarsen(v); }
    var accel = _accelFrom('linear-acceleration', permsDenied);
    var gravity = _accelFrom('accelerometer', permsDenied);
    var rot = _rotationFrom();
    var event = new DeviceMotionEvent('devicemotion', {
      acceleration: { x: coarsenField(accel.x), y: coarsenField(accel.y), z: coarsenField(accel.z) },
      accelerationIncludingGravity: { x: coarsenField(gravity.x), y: coarsenField(gravity.y), z: coarsenField(gravity.z) },
      rotationRate: { alpha: rot.alpha, beta: rot.beta, gamma: rot.gamma },
      interval: 16
    });
    _fireWindowEvent(event);
  }
  function _orientationEvent(eventType, sensorName, absolute) {
    var permsDenied = _permissionDenied(['accelerometer', 'gyroscope', 'magnetometer']);
    var alpha = null, beta = null, gamma = null;
    if (!permsDenied) {
      alpha = _coarsen(_readingOf(sensorName, 'alpha'));
      beta = _coarsen(_readingOf(sensorName, 'beta'));
      gamma = _coarsen(_readingOf(sensorName, 'gamma'));
    }
    var event = new DeviceOrientationEvent(eventType, {
      alpha: alpha, beta: beta, gamma: gamma, absolute: absolute
    });
    _fireWindowEvent(event);
  }
  function _emitOrientation() {
    var rel = _sensorState['relative-orientation'];
    var abs = _sensorState['absolute-orientation'];
    if (abs) _orientationEvent('deviceorientationabsolute', 'absolute-orientation', true);
    if (rel) {
      var useAbsFallback = !rel.connected && abs && abs.connected && abs.reading;
      if (useAbsFallback) {
        _orientationEvent('deviceorientation', 'absolute-orientation', true);
      } else {
        _orientationEvent('deviceorientation', 'relative-orientation', false);
      }
    }
  }
  function _emitNow() {
    _emitQueued = false;
    if (!_pageHidden()) {
      _emitMotion();
      _emitOrientation();
    }
    if (_hasAnySensor()) _scheduleEmit(16);
  }
  function _scheduleEmit(delay) {
    if (_emitTimer !== null) return;
    if (typeof setTimeout !== 'function') return;
    _emitTimer = setTimeout(function () {
      _emitTimer = null;
      _emitNow();
    }, delay == null ? 0 : delay);
  }

  (function () {
    var vs = globalThis.__zwVirtualSensors;
    if (!vs || typeof vs.create !== 'function' || typeof vs.update !== 'function' || typeof vs.remove !== 'function') return;
    if (_vsStore) {
      try {
        var existing = _vsStore.get(vs);
        if (existing) { _sensorState = existing._sensorState; return; }
      } catch (_eEx) {}
    }
    var origCreate = vs.create;
    var origUpdate = vs.update;
    var origRemove = vs.remove;
    vs.create = function (type, options) {
      var key = String(type == null ? '' : type);
      var self = this;
      var args = arguments;
      var p = origCreate.apply(self, args);
      return p.then(function () {
        _sensorState[key] = {
          connected: options && options.connected !== undefined ? Boolean(options.connected) : true,
          reading: null
        };
        _scheduleEmit(16);
      });
    };
    vs.update = function (type, reading) {
      var key = String(type == null ? '' : type);
      var self = this;
      var args = arguments;
      var p = origUpdate.apply(self, args);
      return p.then(function () {
        if (_sensorState[key]) {
          _sensorState[key].reading = reading && typeof reading === 'object'
            ? {
                x: reading.x, y: reading.y, z: reading.z,
                alpha: reading.alpha, beta: reading.beta, gamma: reading.gamma
              }
            : null;
        }
        _scheduleEmit(16);
      });
    };
    vs.remove = function (type) {
      var key = String(type == null ? '' : type);
      var self = this;
      var args = arguments;
      var p = origRemove.apply(self, args);
      return p.then(function () {
        delete _sensorState[key];
        if (!_hasAnySensor() && _emitTimer !== null && typeof clearTimeout === 'function') {
          try { clearTimeout(_emitTimer); } catch (_eClr) {}
          _emitTimer = null;
        }
      });
    };
    if (_vsStore) {
      try { _vsStore.set(vs, { _sensorState: _sensorState }); } catch (_eSt) {}
    }
  })();

  _expose('DeviceMotionEventAcceleration', DeviceMotionEventAcceleration);
  _expose('DeviceMotionEventRotationRate', DeviceMotionEventRotationRate);
  _expose('DeviceOrientationEvent', DeviceOrientationEvent);
  _expose('DeviceMotionEvent', DeviceMotionEvent);

  globalThis.__zwOrientationEventInternal = {
    makeFrameCtor: _makeFrameCtor
  };

  if (typeof queueMicrotask === 'function') {
    queueMicrotask(function () {
      var et = globalThis.Event;
      if (typeof et === 'function') {
        [DeviceOrientationEvent, DeviceMotionEvent].forEach(function (c) {
          if (typeof c !== 'function') return;
          if (Object.getPrototypeOf(c) !== et) {
            try { Object.setPrototypeOf(c, et); } catch (_e1) {}
          }
          if (et.prototype && Object.getPrototypeOf(c.prototype) !== et.prototype) {
            try { Object.setPrototypeOf(c.prototype, et.prototype); } catch (_e2) {}
          }
        });
      }
    });
  }
})();
