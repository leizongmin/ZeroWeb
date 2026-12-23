// ============================================================================
// part30-device-apis.js — W3C Badging / Geolocation / Screen Wake Lock /
//                         Battery Status / Screen Orientation APIs
// https://w3c.github.io/badging/
// https://w3c.github.io/geolocation/
// https://w3c.github.io/screen-wake-lock/
// https://w3c.github.io/battery/
// https://w3c.github.io/screen-orientation/
// ============================================================================
(function () {
  var _brand = {};
  var _isSecure = globalThis.isSecureContext !== false;
  var _isWindow = typeof globalThis.Window === 'function' || typeof globalThis.document === 'object';

  function _lockProto(ctor) {
    Object.defineProperty(ctor, 'prototype', {
      value: ctor.prototype, writable: false, enumerable: false, configurable: false
    });
  }

  function _makeEventTargetSub(ctor, name) {
    var ET = globalThis.EventTarget;
    if (typeof ET === 'function') {
      ctor.prototype = Object.create(ET.prototype);
      Object.setPrototypeOf(ctor, ET);
    }
    Object.defineProperty(ctor.prototype, 'constructor', {
      value: ctor, writable: true, enumerable: false, configurable: true
    });
    Object.defineProperty(ctor.prototype, Symbol.toStringTag, {
      value: name, writable: false, enumerable: false, configurable: true
    });
    _lockProto(ctor);
  }

  function _defGetter(proto, propName, getterFn) {
    Object.defineProperty(getterFn, 'name', { value: 'get ' + propName, configurable: true });
    Object.defineProperty(proto, propName, {
      get: getterFn,
      enumerable: true,
      configurable: true
    });
  }

  function _defineEventHandler(proto, propName, eventType, brandCheck) {
    var slot = '_zwOn_' + eventType;
    var gFn = function () {
      if (brandCheck && !brandCheck(this)) throw new TypeError('Illegal invocation');
      return this[slot] || null;
    };
    var sFn = function (fn) {
      if (brandCheck && !brandCheck(this)) throw new TypeError('Illegal invocation');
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
      enumerable: true,
      configurable: true
    });
  }

  function _exposeInterface(name, ctor) {
    Object.defineProperty(globalThis, name, {
      value: ctor, writable: true, enumerable: false, configurable: true
    });
  }

  var _navProto = null;
  if (_isWindow) {
    if (typeof globalThis.Navigator !== 'function') {
      function Navigator() { throw new TypeError('Illegal constructor'); }
      Object.defineProperty(Navigator, 'length', { value: 0, configurable: true });
      _lockProto(Navigator);
      Object.defineProperty(Navigator.prototype, Symbol.toStringTag, {
        value: 'Navigator', writable: false, enumerable: false, configurable: true
      });
      _exposeInterface('Navigator', Navigator);
      if (globalThis.navigator && typeof globalThis.navigator === 'object' &&
          Object.getPrototypeOf(globalThis.navigator) === Object.prototype) {
        try { Object.setPrototypeOf(globalThis.navigator, Navigator.prototype); } catch (_eNp) {}
      }
    }
    _navProto = globalThis.Navigator.prototype;
  }
  var _workerNavProto = null;
  if (!_isWindow) {
    if (typeof globalThis.WorkerNavigator !== 'function') {
      function WorkerNavigator() { throw new TypeError('Illegal constructor'); }
      Object.defineProperty(WorkerNavigator, 'length', { value: 0, configurable: true });
      _lockProto(WorkerNavigator);
      Object.defineProperty(WorkerNavigator.prototype, Symbol.toStringTag, {
        value: 'WorkerNavigator', writable: false, enumerable: false, configurable: true
      });
      _exposeInterface('WorkerNavigator', WorkerNavigator);
    }
    _workerNavProto = globalThis.WorkerNavigator.prototype;
    if (globalThis.navigator && typeof globalThis.navigator === 'object' &&
        Object.getPrototypeOf(globalThis.navigator) === Object.prototype) {
      try { Object.setPrototypeOf(globalThis.navigator, _workerNavProto); } catch (_eWnp) {}
    }
  } else if (typeof globalThis.WorkerNavigator === 'function') {
    _workerNavProto = globalThis.WorkerNavigator.prototype;
  }

  // ==========================================================================
  // 1. W3C Badging API (https://w3c.github.io/badging/)
  //    [SecureContext] Navigator includes NavigatorBadge;
  //    WorkerNavigator includes NavigatorBadge;
  // ==========================================================================
  if (_isSecure) {
    function _installBadgeMixin(proto) {
      if (!proto || proto === Object.prototype) return;
      Object.defineProperty(proto, 'setAppBadge', {
        value: function setAppBadge(contents) {
          if (this !== globalThis.navigator && !(this instanceof (globalThis.Navigator || Object)) &&
              !(typeof globalThis.WorkerNavigator === 'function' && this instanceof globalThis.WorkerNavigator)) {
            return Promise.reject(new TypeError('Illegal invocation'));
          }
          if (arguments.length === 0 || contents === undefined) {
            return Promise.resolve(undefined);
          }
          // WebIDL [EnforceRange] unsigned long long (0 .. Number.MAX_SAFE_INTEGER)
          var num;
          try {
            if (typeof contents === 'symbol' || typeof contents === 'bigint') {
              return Promise.reject(new TypeError("Failed to execute 'setAppBadge': invalid contents."));
            }
            if (typeof contents === 'object' && contents !== null) {
              // Array/object with non-numeric primitive coercion must reject if NaN/out of range
              var prim = Number(contents);
              if (Array.isArray(contents) && contents.length === 0) {
                return Promise.reject(new TypeError("Failed to execute 'setAppBadge': empty array is not a valid number."));
              }
              num = prim;
            } else {
              num = Number(contents);
            }
          } catch (e) {
            return Promise.reject(new TypeError(String(e)));
          }
          if (!isFinite(num) || isNaN(num)) {
            return Promise.reject(new TypeError("Failed to execute 'setAppBadge': Value is not finite."));
          }
          var truncated = num < 0 ? Math.ceil(num) : Math.floor(num);
          if (truncated < 0 || truncated > Number.MAX_SAFE_INTEGER) {
            return Promise.reject(new TypeError("Failed to execute 'setAppBadge': Value is outside the 'unsigned long long' value range."));
          }
          return Promise.resolve(undefined);
        },
        writable: true, enumerable: true, configurable: true
      });
      Object.defineProperty(proto.setAppBadge, 'length', { value: 0, configurable: true });
      Object.defineProperty(proto, 'clearAppBadge', {
        value: function clearAppBadge() {
          if (this !== globalThis.navigator && !(this instanceof (globalThis.Navigator || Object)) &&
              !(typeof globalThis.WorkerNavigator === 'function' && this instanceof globalThis.WorkerNavigator)) {
            return Promise.reject(new TypeError('Illegal invocation'));
          }
          return Promise.resolve(undefined);
        },
        writable: true, enumerable: true, configurable: true
      });
      Object.defineProperty(proto.clearAppBadge, 'length', { value: 0, configurable: true });
    }
    _installBadgeMixin(_navProto);
    _installBadgeMixin(_workerNavProto);
  }

  // ==========================================================================
  // 2. W3C Geolocation API (https://w3c.github.io/geolocation/)
  // ==========================================================================
  if (_isWindow) {
    var _geoOverride = null;
    globalThis.__zwSetGeolocationOverride = function (params) {
      if (!params || params.coordinates === null) {
        _geoOverride = null;
      } else if (params.error) {
        _geoOverride = { error: params.error };
      } else if (params.coordinates) {
        _geoOverride = { coordinates: params.coordinates };
      }
      return Promise.resolve();
    };

    function GeolocationCoordinates(brand, c) {
      if (brand !== _brand) throw new TypeError('Illegal constructor');
      Object.defineProperty(this, '_zwGc', {
        value: {
          accuracy: c && c.accuracy !== undefined ? Number(c.accuracy) : 1,
          latitude: c && c.latitude !== undefined ? Number(c.latitude) : 0,
          longitude: c && c.longitude !== undefined ? Number(c.longitude) : 0,
          altitude: c && c.altitude !== undefined && c.altitude !== null ? Number(c.altitude) : null,
          altitudeAccuracy: c && c.altitudeAccuracy !== undefined && c.altitudeAccuracy !== null ? Number(c.altitudeAccuracy) : null,
          heading: c && c.heading !== undefined && c.heading !== null ? Number(c.heading) : null,
          speed: c && c.speed !== undefined && c.speed !== null ? Number(c.speed) : null
        },
        writable: false, enumerable: false, configurable: false
      });
    }
    Object.defineProperty(GeolocationCoordinates, 'length', { value: 0, configurable: true });
    _lockProto(GeolocationCoordinates);
    Object.defineProperty(GeolocationCoordinates.prototype, 'constructor', {
      value: GeolocationCoordinates, writable: true, enumerable: false, configurable: true
    });
    Object.defineProperty(GeolocationCoordinates.prototype, Symbol.toStringTag, {
      value: 'GeolocationCoordinates', writable: false, enumerable: false, configurable: true
    });
    ['accuracy', 'latitude', 'longitude', 'altitude', 'altitudeAccuracy', 'heading', 'speed'].forEach(function (k) {
      _defGetter(GeolocationCoordinates.prototype, k, function () {
        if (!this || !this._zwGc) throw new TypeError('Illegal invocation');
        return this._zwGc[k];
      });
    });
    GeolocationCoordinates.prototype.toJSON = function toJSON() {
      if (!this || !this._zwGc) throw new TypeError('Illegal invocation');
      var g = this._zwGc;
      return {
        accuracy: g.accuracy,
        latitude: g.latitude,
        longitude: g.longitude,
        altitude: g.altitude,
        altitudeAccuracy: g.altitudeAccuracy,
        heading: g.heading,
        speed: g.speed
      };
    };

    function GeolocationPosition(brand, coords, timestamp) {
      if (brand !== _brand) throw new TypeError('Illegal constructor');
      Object.defineProperty(this, '_zwGp', {
        value: {
          coords: coords,
          timestamp: timestamp !== undefined ? Number(timestamp) : Date.now()
        },
        writable: false, enumerable: false, configurable: false
      });
    }
    Object.defineProperty(GeolocationPosition, 'length', { value: 0, configurable: true });
    _lockProto(GeolocationPosition);
    Object.defineProperty(GeolocationPosition.prototype, 'constructor', {
      value: GeolocationPosition, writable: true, enumerable: false, configurable: true
    });
    Object.defineProperty(GeolocationPosition.prototype, Symbol.toStringTag, {
      value: 'GeolocationPosition', writable: false, enumerable: false, configurable: true
    });
    _defGetter(GeolocationPosition.prototype, 'coords', function () {
      if (!this || !this._zwGp) throw new TypeError('Illegal invocation');
      return this._zwGp.coords;
    });
    _defGetter(GeolocationPosition.prototype, 'timestamp', function () {
      if (!this || !this._zwGp) throw new TypeError('Illegal invocation');
      return this._zwGp.timestamp;
    });
    GeolocationPosition.prototype.toJSON = function toJSON() {
      if (!this || !this._zwGp) throw new TypeError('Illegal invocation');
      return {
        coords: this._zwGp.coords.toJSON(),
        timestamp: this._zwGp.timestamp
      };
    };

    function GeolocationPositionError(brand, code, message) {
      if (brand !== _brand) throw new TypeError('Illegal constructor');
      Object.defineProperty(this, '_zwGpe', {
        value: { code: Number(code), message: String(message || '') },
        writable: false, enumerable: false, configurable: false
      });
    }
    Object.defineProperty(GeolocationPositionError, 'length', { value: 0, configurable: true });
    _lockProto(GeolocationPositionError);
    Object.defineProperty(GeolocationPositionError.prototype, 'constructor', {
      value: GeolocationPositionError, writable: true, enumerable: false, configurable: true
    });
    Object.defineProperty(GeolocationPositionError.prototype, Symbol.toStringTag, {
      value: 'GeolocationPositionError', writable: false, enumerable: false, configurable: true
    });
    var GPE_CONSTS = { PERMISSION_DENIED: 1, POSITION_UNAVAILABLE: 2, TIMEOUT: 3 };
    Object.keys(GPE_CONSTS).forEach(function (ck) {
      Object.defineProperty(GeolocationPositionError, ck, {
        value: GPE_CONSTS[ck], writable: false, enumerable: true, configurable: false
      });
      Object.defineProperty(GeolocationPositionError.prototype, ck, {
        value: GPE_CONSTS[ck], writable: false, enumerable: true, configurable: false
      });
    });
    _defGetter(GeolocationPositionError.prototype, 'code', function () {
      if (!this || !this._zwGpe) throw new TypeError('Illegal invocation');
      return this._zwGpe.code;
    });
    _defGetter(GeolocationPositionError.prototype, 'message', function () {
      if (!this || !this._zwGpe) throw new TypeError('Illegal invocation');
      return this._zwGpe.message;
    });

    function _clampU32(val, defVal) {
      if (val === undefined) return defVal;
      var n = Number(val);
      if (isNaN(n) || n <= 0) return 0;
      if (n >= 0xFFFFFFFF) return 0xFFFFFFFF;
      return Math.round(n);
    }

    function _validateGeoArgs(fnName, args) {
      if (args.length < 1 || typeof args[0] !== 'function') {
        throw new TypeError("Failed to execute '" + fnName + "' on 'Geolocation': parameter 1 is not of type 'PositionCallback'.");
      }
      var errCb = args.length > 1 ? args[1] : null;
      if (errCb !== undefined && errCb !== null && typeof errCb !== 'function') {
        throw new TypeError("Failed to execute '" + fnName + "' on 'Geolocation': parameter 2 is not of type 'PositionErrorCallback'.");
      }
      var opts = args.length > 2 ? args[2] : undefined;
      if (opts !== undefined && opts !== null && typeof opts !== 'object') {
        throw new TypeError("Failed to execute '" + fnName + "' on 'Geolocation': parameter 3 is not an object.");
      }
      opts = opts || {};
      return {
        success: args[0],
        error: errCb || null,
        enableHighAccuracy: Boolean(opts.enableHighAccuracy),
        timeout: _clampU32(opts.timeout, 0xFFFFFFFF),
        maximumAge: _clampU32(opts.maximumAge, 0)
      };
    }

    var _nextWatchId = 1;
    var _activeWatches = {};

    function _deliverGeo(parsed, watchId) {
      Promise.resolve().then(function () {
        if (watchId !== undefined && !_activeWatches[watchId]) return;
        if (!_isSecure) {
          if (parsed.error) parsed.error(new GeolocationPositionError(_brand, 1, 'Only secure origins are allowed'));
          return;
        }
        var permState = (typeof globalThis.__zwPermissionState === 'function')
          ? globalThis.__zwPermissionState('geolocation')
          : 'granted';
        if (permState === 'denied') {
          if (parsed.error) parsed.error(new GeolocationPositionError(_brand, 1, 'User denied Geolocation'));
          return;
        }
        if (parsed.timeout === 0 && parsed.maximumAge === 0) {
          if (parsed.error) parsed.error(new GeolocationPositionError(_brand, 3, 'Timeout expired'));
          return;
        }
        if (_geoOverride && _geoOverride.error) {
          var ec = _geoOverride.error.type === 'positionUnavailable' ? 2 : 1;
          if (parsed.error) parsed.error(new GeolocationPositionError(_brand, ec, 'Position unavailable'));
          return;
        }
        var coordsObj = (_geoOverride && _geoOverride.coordinates)
          ? _geoOverride.coordinates
          : { latitude: 0, longitude: 0, accuracy: 1 };
        var pos = new GeolocationPosition(_brand, new GeolocationCoordinates(_brand, coordsObj), Date.now());
        parsed.success(pos);
      });
    }

    function Geolocation(brand) {
      if (brand !== _brand) throw new TypeError('Illegal constructor');
      Object.defineProperty(this, '_zwGeoInst', { value: true, enumerable: false });
    }
    Object.defineProperty(Geolocation, 'length', { value: 0, configurable: true });
    _lockProto(Geolocation);
    Object.defineProperty(Geolocation.prototype, 'constructor', {
      value: Geolocation, writable: true, enumerable: false, configurable: true
    });
    Object.defineProperty(Geolocation.prototype, Symbol.toStringTag, {
      value: 'Geolocation', writable: false, enumerable: false, configurable: true
    });
    Geolocation.prototype.getCurrentPosition = function getCurrentPosition(successCallback) {
      if (!this || !this._zwGeoInst) throw new TypeError('Illegal invocation');
      var parsed = _validateGeoArgs('getCurrentPosition', arguments);
      _deliverGeo(parsed);
    };
    Object.defineProperty(Geolocation.prototype.getCurrentPosition, 'length', { value: 1, configurable: true });
    Geolocation.prototype.watchPosition = function watchPosition(successCallback) {
      if (!this || !this._zwGeoInst) throw new TypeError('Illegal invocation');
      var parsed = _validateGeoArgs('watchPosition', arguments);
      var id = _nextWatchId++;
      _activeWatches[id] = true;
      _deliverGeo(parsed, id);
      return id;
    };
    Object.defineProperty(Geolocation.prototype.watchPosition, 'length', { value: 1, configurable: true });
    Geolocation.prototype.clearWatch = function clearWatch(watchId) {
      if (!this || !this._zwGeoInst) throw new TypeError('Illegal invocation');
      if (arguments.length < 1) {
        throw new TypeError("Failed to execute 'clearWatch' on 'Geolocation': 1 argument required, but only 0 present.");
      }
      var n = (Number(watchId) | 0);
      delete _activeWatches[n];
    };
    Object.defineProperty(Geolocation.prototype.clearWatch, 'length', { value: 1, configurable: true });

    _exposeInterface('Geolocation', Geolocation);
    _exposeInterface('GeolocationPositionError', GeolocationPositionError);
    if (_isSecure) {
      _exposeInterface('GeolocationPosition', GeolocationPosition);
      _exposeInterface('GeolocationCoordinates', GeolocationCoordinates);
    }

    var _geoInstance = new Geolocation(_brand);
    if (globalThis.navigator) {
      try { delete globalThis.navigator.geolocation; } catch (_eDg) {}
    }
    if (_navProto) {
      _defGetter(_navProto, 'geolocation', function () { return _geoInstance; });
    }
  }

  // ==========================================================================
  // 3. W3C Screen Wake Lock API (https://w3c.github.io/screen-wake-lock/)
  // ==========================================================================
  if (_isWindow && _isSecure) {
    function WakeLockSentinel(brand, type) {
      if (brand !== _brand) throw new TypeError('Illegal constructor');
      if (typeof globalThis.EventTarget === 'function') {
        try { globalThis.EventTarget.call(this); } catch (_eEt) {}
      }
      Object.defineProperty(this, '_zwWls', {
        value: { released: false, type: type || 'screen' },
        writable: false, enumerable: false, configurable: false
      });
    }
    Object.defineProperty(WakeLockSentinel, 'length', { value: 0, configurable: true });
    _makeEventTargetSub(WakeLockSentinel, 'WakeLockSentinel');
    _defGetter(WakeLockSentinel.prototype, 'released', function () {
      if (!this || !this._zwWls) throw new TypeError('Illegal invocation');
      return this._zwWls.released;
    });
    _defGetter(WakeLockSentinel.prototype, 'type', function () {
      if (!this || !this._zwWls) throw new TypeError('Illegal invocation');
      return this._zwWls.type;
    });
    WakeLockSentinel.prototype.release = function release() {
      if (!this || !this._zwWls) return Promise.reject(new TypeError('Illegal invocation'));
      if (this._zwWls.released) return Promise.resolve(undefined);
      this._zwWls.released = true;
      var self = this;
      return Promise.resolve().then(function () {
        try {
          if (typeof self.dispatchEvent === 'function' && typeof globalThis.Event === 'function') {
            self.dispatchEvent(new globalThis.Event('release'));
          }
        } catch (_eRe) {}
        return undefined;
      });
    };
    Object.defineProperty(WakeLockSentinel.prototype.release, 'length', { value: 0, configurable: true });
    _defineEventHandler(WakeLockSentinel.prototype, 'onrelease', 'release', function (o) { return Boolean(o && o._zwWls); });

    function WakeLock(brand) {
      if (brand !== _brand) throw new TypeError('Illegal constructor');
      Object.defineProperty(this, '_zwWlInst', { value: true, enumerable: false });
    }
    Object.defineProperty(WakeLock, 'length', { value: 0, configurable: true });
    _lockProto(WakeLock);
    Object.defineProperty(WakeLock.prototype, 'constructor', {
      value: WakeLock, writable: true, enumerable: false, configurable: true
    });
    Object.defineProperty(WakeLock.prototype, Symbol.toStringTag, {
      value: 'WakeLock', writable: false, enumerable: false, configurable: true
    });
    WakeLock.prototype.request = function request(type) {
      if (!this || !this._zwWlInst) return Promise.reject(new TypeError('Illegal invocation'));
      var t = type === undefined ? 'screen' : String(type);
      if (t !== 'screen') {
        return Promise.reject(new TypeError("Failed to execute 'request' on 'WakeLock': The provided value '" + t + "' is not a valid enum value of type WakeLockType."));
      }
      if (globalThis.document && globalThis.document.visibilityState === 'hidden') {
        return Promise.reject(new globalThis.DOMException('The requesting page is not visible', 'NotAllowedError'));
      }
      var permState = (typeof globalThis.__zwPermissionState === 'function')
        ? globalThis.__zwPermissionState('screen-wake-lock')
        : 'granted';
      if (permState === 'denied') {
        return Promise.reject(new globalThis.DOMException('Wake Lock permission denied', 'NotAllowedError'));
      }
      return Promise.resolve(new WakeLockSentinel(_brand, 'screen'));
    };
    Object.defineProperty(WakeLock.prototype.request, 'length', { value: 0, configurable: true });

    _exposeInterface('WakeLock', WakeLock);
    _exposeInterface('WakeLockSentinel', WakeLockSentinel);
    var _wlInstance = new WakeLock(_brand);
    if (_navProto) {
      _defGetter(_navProto, 'wakeLock', function () { return _wlInstance; });
    }
  }

  // ==========================================================================
  // 4. W3C Battery Status API (https://w3c.github.io/battery/)
  // ==========================================================================
  if (_isWindow && _isSecure) {
    function BatteryManager(brand) {
      if (brand !== _brand) throw new TypeError('Illegal constructor');
      if (typeof globalThis.EventTarget === 'function') {
        try { globalThis.EventTarget.call(this); } catch (_eEt) {}
      }
      Object.defineProperty(this, '_zwBat', {
        value: { charging: true, chargingTime: 0, dischargingTime: Infinity, level: 1.0 },
        writable: false, enumerable: false, configurable: false
      });
    }
    Object.defineProperty(BatteryManager, 'length', { value: 0, configurable: true });
    _makeEventTargetSub(BatteryManager, 'BatteryManager');
    ['charging', 'chargingTime', 'dischargingTime', 'level'].forEach(function (prop) {
      _defGetter(BatteryManager.prototype, prop, function () {
        if (!this || !this._zwBat) throw new TypeError('Illegal invocation');
        return this._zwBat[prop];
      });
    });
    var _batCheck = function (o) { return Boolean(o && o._zwBat); };
    _defineEventHandler(BatteryManager.prototype, 'onchargingchange', 'chargingchange', _batCheck);
    _defineEventHandler(BatteryManager.prototype, 'onchargingtimechange', 'chargingtimechange', _batCheck);
    _defineEventHandler(BatteryManager.prototype, 'ondischargingtimechange', 'dischargingtimechange', _batCheck);
    _defineEventHandler(BatteryManager.prototype, 'onlevelchange', 'levelchange', _batCheck);

    _exposeInterface('BatteryManager', BatteryManager);
    var _batInstance = new BatteryManager(_brand);
    var _batPromise = null;
    if (_navProto) {
      Object.defineProperty(_navProto, 'getBattery', {
        value: function getBattery() {
          if (this !== globalThis.navigator && !(this instanceof (globalThis.Navigator || Object))) {
            return Promise.reject(new TypeError('Illegal invocation'));
          }
          if (!_batPromise) _batPromise = Promise.resolve(_batInstance);
          return _batPromise;
        },
        writable: true, enumerable: true, configurable: true
      });
      Object.defineProperty(_navProto.getBattery, 'length', { value: 0, configurable: true });
    }
  }

  // ==========================================================================
  // 5. W3C Screen Orientation API (https://w3c.github.io/screen-orientation/)
  // ==========================================================================
  if (_isWindow) {
    var VALID_ORIENTATION_LOCKS = {
      'any': true, 'natural': true, 'landscape': true, 'portrait': true,
      'portrait-primary': true, 'portrait-secondary': true,
      'landscape-primary': true, 'landscape-secondary': true
    };
    function ScreenOrientation(brand) {
      if (brand !== _brand) throw new TypeError('Illegal constructor');
      if (typeof globalThis.EventTarget === 'function') {
        try { globalThis.EventTarget.call(this); } catch (_eEt) {}
      }
      Object.defineProperty(this, '_zwSo', {
        value: { type: 'landscape-primary', angle: 0 },
        writable: false, enumerable: false, configurable: false
      });
    }
    Object.defineProperty(ScreenOrientation, 'length', { value: 0, configurable: true });
    _makeEventTargetSub(ScreenOrientation, 'ScreenOrientation');
    _defGetter(ScreenOrientation.prototype, 'type', function () {
      if (!this || !this._zwSo) throw new TypeError('Illegal invocation');
      return this._zwSo.type;
    });
    _defGetter(ScreenOrientation.prototype, 'angle', function () {
      if (!this || !this._zwSo) throw new TypeError('Illegal invocation');
      return this._zwSo.angle;
    });
    ScreenOrientation.prototype.lock = function lock(orientation) {
      if (!this || !this._zwSo) return Promise.reject(new TypeError('Illegal invocation'));
      if (arguments.length < 1) {
        return Promise.reject(new TypeError("Failed to execute 'lock' on 'ScreenOrientation': 1 argument required, but only 0 present."));
      }
      var o = String(orientation);
      if (!VALID_ORIENTATION_LOCKS[o]) {
        return Promise.reject(new TypeError("Failed to execute 'lock' on 'ScreenOrientation': The provided value '" + o + "' is not a valid enum value of type OrientationLockType."));
      }
      return Promise.reject(new globalThis.DOMException('screen.orientation.lock() is not available on this device.', 'NotSupportedError'));
    };
    Object.defineProperty(ScreenOrientation.prototype.lock, 'length', { value: 1, configurable: true });
    ScreenOrientation.prototype.unlock = function unlock() {
      if (!this || !this._zwSo) throw new TypeError('Illegal invocation');
    };
    Object.defineProperty(ScreenOrientation.prototype.unlock, 'length', { value: 0, configurable: true });
    _defineEventHandler(ScreenOrientation.prototype, 'onchange', 'change', function (o) { return Boolean(o && o._zwSo); });

    _exposeInterface('ScreenOrientation', ScreenOrientation);
    var _soInstance = new ScreenOrientation(_brand);
    if (typeof globalThis.Screen !== 'function') {
      function Screen() { throw new TypeError('Illegal constructor'); }
      Object.defineProperty(Screen, 'length', { value: 0, configurable: true });
      _lockProto(Screen);
      Object.defineProperty(Screen.prototype, Symbol.toStringTag, {
        value: 'Screen', writable: false, enumerable: false, configurable: true
      });
      _exposeInterface('Screen', Screen);
    }
    if (globalThis.screen && typeof globalThis.screen === 'object' &&
        Object.getPrototypeOf(globalThis.screen) === Object.prototype) {
      try { Object.setPrototypeOf(globalThis.screen, globalThis.Screen.prototype); } catch (_eSp) {}
    }
    var _scrProto = globalThis.Screen.prototype;
    if (globalThis.screen) {
      try { delete globalThis.screen.orientation; } catch (_eDso) {}
    }
    if (_scrProto && _scrProto !== Object.prototype) {
      _defGetter(_scrProto, 'orientation', function () { return _soInstance; });
    }
  }
})();
