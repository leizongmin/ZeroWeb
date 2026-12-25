// part62-serial.js — Web Serial API (https://serial.spec.whatwg.org/)
// Exposes Serial, SerialPort and navigator.serial / WorkerNavigator.serial.

(function () {
  'use strict';
  if (globalThis.__zwWebSerialInternal) return;
  if (globalThis.isSecureContext !== true) return;
  if (typeof globalThis.Serial === 'function' && globalThis.Serial.prototype &&
      typeof globalThis.Serial.prototype.getPorts === 'function') {
    return;
  }

  var EventTargetCtor = globalThis.EventTarget;
  var EventCtor = globalThis.Event;
  var DOMExceptionCtor = globalThis.DOMException;
  var _serialBrand = {};
  var _portBrand = {};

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
      get: fn,
      enumerable: true,
      configurable: true
    });
  }

  function _defMethod(proto, name, fn, length) {
    _setFnMeta(fn, name, length);
    Object.defineProperty(proto, name, {
      value: fn,
      writable: true,
      enumerable: true,
      configurable: true
    });
  }

  function _defEventHandler(proto, propName, check) {
    var slot = '_zwOn_' + propName;
    function getter() {
      check.call(this);
      var h = this[slot];
      return (typeof h === 'function') ? h : null;
    }
    function setter(v) {
      check.call(this);
      this[slot] = (typeof v === 'function') ? v : null;
    }
    _setFnMeta(getter, 'get ' + propName, 0);
    _setFnMeta(setter, 'set ' + propName, 1);
    Object.defineProperty(proto, propName, {
      get: getter,
      set: setter,
      enumerable: true,
      configurable: true
    });
  }

  function _sealInterface(ctor, name, parentProto, parentCtor) {
    if (parentProto) {
      try { Object.setPrototypeOf(ctor.prototype, parentProto); } catch (_e1) {}
    }
    if (parentCtor) {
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

  function _expose(name, ctor) {
    Object.defineProperty(globalThis, name, {
      value: ctor, writable: true, enumerable: false, configurable: true
    });
  }

  function _initEventTarget(target) {
    if (typeof EventTargetCtor === 'function') {
      try { EventTargetCtor.call(target); } catch (_e) {}
    }
    if (!target._et_listeners) target._et_listeners = {};
  }

  function _notFoundErr(msg) {
    if (typeof DOMExceptionCtor === 'function') {
      return new DOMExceptionCtor(msg || 'No port selected.', 'NotFoundError');
    }
    var e = new Error(msg || 'No port selected.');
    e.name = 'NotFoundError';
    return e;
  }

  function _serialCheck() {
    if (!this || !this._zwSerialState) throw new TypeError('Illegal invocation');
  }

  function _portCheck() {
    if (!this || !this._zwSerialPortState) throw new TypeError('Illegal invocation');
  }

  function Serial(brand) {
    if (brand !== _serialBrand || !(this instanceof Serial)) {
      throw new TypeError('Illegal constructor');
    }
    _initEventTarget(this);
    Object.defineProperty(this, '_zwSerialState', {
      value: { ports: [] }, writable: false, enumerable: false, configurable: false
    });
  }
  _setFnMeta(Serial, 'Serial', 0);
  _defMethod(Serial.prototype, 'getPorts', function getPorts() {
    if (!this || !this._zwSerialState) return Promise.reject(new TypeError('Illegal invocation'));
    return Promise.resolve(this._zwSerialState.ports.slice());
  }, 0);
  _defMethod(Serial.prototype, 'requestPort', function requestPort(options) {
    if (!this || !this._zwSerialState) return Promise.reject(new TypeError('Illegal invocation'));
    if (options !== undefined && (options === null || typeof options !== 'object')) {
      return Promise.reject(new TypeError("Failed to execute 'requestPort' on 'Serial': The provided value is not of type 'SerialPortRequestOptions'."));
    }
    return Promise.reject(_notFoundErr());
  }, 0);
  _defEventHandler(Serial.prototype, 'onconnect', _serialCheck);
  _defEventHandler(Serial.prototype, 'ondisconnect', _serialCheck);
  _sealInterface(Serial, 'Serial',
    EventTargetCtor ? EventTargetCtor.prototype : Object.prototype, EventTargetCtor);

  function SerialPort() {
    throw new TypeError('Illegal constructor');
  }
  _setFnMeta(SerialPort, 'SerialPort', 0);
  _defEventHandler(SerialPort.prototype, 'onconnect', _portCheck);
  _defEventHandler(SerialPort.prototype, 'ondisconnect', _portCheck);
  _defGetter(SerialPort.prototype, 'connected', function () {
    _portCheck.call(this);
    return Boolean(this._zwSerialPortState.connected);
  });
  _defGetter(SerialPort.prototype, 'readable', function () {
    _portCheck.call(this);
    return this._zwSerialPortState.readable || null;
  });
  _defGetter(SerialPort.prototype, 'writable', function () {
    _portCheck.call(this);
    return this._zwSerialPortState.writable || null;
  });
  _defMethod(SerialPort.prototype, 'getInfo', function getInfo() {
    _portCheck.call(this);
    return {};
  }, 0);
  _defMethod(SerialPort.prototype, 'open', function open(options) {
    if (!this || !this._zwSerialPortState) return Promise.reject(new TypeError('Illegal invocation'));
    return Promise.resolve();
  }, 1);
  _defMethod(SerialPort.prototype, 'setSignals', function setSignals(signals) {
    if (!this || !this._zwSerialPortState) return Promise.reject(new TypeError('Illegal invocation'));
    return Promise.resolve();
  }, 0);
  _defMethod(SerialPort.prototype, 'getSignals', function getSignals() {
    if (!this || !this._zwSerialPortState) return Promise.reject(new TypeError('Illegal invocation'));
    return Promise.resolve({
      dataCarrierDetect: false,
      clearToSend: false,
      ringIndicator: false,
      dataSetReady: false
    });
  }, 0);
  _defMethod(SerialPort.prototype, 'close', function close() {
    if (!this || !this._zwSerialPortState) return Promise.reject(new TypeError('Illegal invocation'));
    return Promise.resolve();
  }, 0);
  _defMethod(SerialPort.prototype, 'forget', function forget() {
    if (!this || !this._zwSerialPortState) return Promise.reject(new TypeError('Illegal invocation'));
    return Promise.resolve();
  }, 0);
  _sealInterface(SerialPort, 'SerialPort',
    EventTargetCtor ? EventTargetCtor.prototype : Object.prototype, EventTargetCtor);

  var _windowSerial = new Serial(_serialBrand);
  if (typeof globalThis.Navigator === 'function' && globalThis.Navigator.prototype) {
    _defGetter(globalThis.Navigator.prototype, 'serial', function () {
      if (!(this instanceof globalThis.Navigator)) throw new TypeError('Illegal invocation');
      return _windowSerial;
    });
    if (globalThis.navigator && Object.prototype.hasOwnProperty.call(globalThis.navigator, 'serial')) {
      try { delete globalThis.navigator.serial; } catch (_eNavDel) {}
    }
  }

  _expose('Serial', Serial);
  _expose('SerialPort', SerialPort);

  function _makeWorkerSerialCtor() {
    var currentET = globalThis.EventTarget || EventTargetCtor;
    var proto = Object.create(currentET && currentET.prototype ? currentET.prototype : Object.prototype);
    var names = Object.getOwnPropertyNames(Serial.prototype);
    for (var i = 0; i < names.length; i++) {
      var name = names[i];
      if (name === 'requestPort' || name === 'constructor') continue;
      var desc = Object.getOwnPropertyDescriptor(Serial.prototype, name);
      if (desc) Object.defineProperty(proto, name, desc);
    }
    function WorkerSerial(brand) {
      if (brand !== _serialBrand || !(this instanceof WorkerSerial)) {
        throw new TypeError('Illegal constructor');
      }
      _initEventTarget(this);
      Object.defineProperty(this, '_zwSerialState', {
        value: { ports: [] }, writable: false, enumerable: false, configurable: false
      });
    }
    _setFnMeta(WorkerSerial, 'Serial', 0);
    Object.defineProperty(proto, 'constructor', {
      value: WorkerSerial, writable: true, enumerable: false, configurable: true
    });
    if (typeof Symbol === 'function' && Symbol.toStringTag) {
      Object.defineProperty(proto, Symbol.toStringTag, {
        value: 'Serial', writable: false, enumerable: false, configurable: true
      });
    }
    WorkerSerial.prototype = proto;
    if (currentET) {
      try { Object.setPrototypeOf(WorkerSerial, currentET); } catch (_e1) {}
    }
    Object.defineProperty(WorkerSerial, 'prototype', {
      value: proto, writable: false, enumerable: false, configurable: false
    });
    return WorkerSerial;
  }

  function _attachWorkerContext(wctx, WorkerNavigatorCtor) {
    if (!wctx || !wctx.navigator) return;
    if (globalThis.isSecureContext !== true) return;
    var WorkerSerial = _makeWorkerSerialCtor();
    Object.defineProperty(wctx, 'Serial', {
      value: WorkerSerial, writable: true, enumerable: false, configurable: true
    });
    if (wctx.SerialPort === undefined && globalThis.SerialPort !== undefined) {
      Object.defineProperty(wctx, 'SerialPort', {
        value: globalThis.SerialPort, writable: true, enumerable: false, configurable: true
      });
    }
    if (typeof WorkerNavigatorCtor === 'function' && WorkerNavigatorCtor.prototype &&
        !Object.prototype.hasOwnProperty.call(WorkerNavigatorCtor.prototype, 'serial')) {
      var getter = function () {
        if (!(this instanceof WorkerNavigatorCtor)) throw new TypeError('Illegal invocation');
        var existing = this._zwSerial;
        if (!existing) {
          var ctor = this._zwSerialCtor;
          if (typeof ctor !== 'function') ctor = WorkerSerial;
          existing = new ctor(_serialBrand);
          Object.defineProperty(this, '_zwSerial', {
            value: existing, writable: false, enumerable: false, configurable: true
          });
        }
        return existing;
      };
      _setFnMeta(getter, 'get serial', 0);
      Object.defineProperty(WorkerNavigatorCtor.prototype, 'serial', {
        get: getter, enumerable: true, configurable: true
      });
    }
    Object.defineProperty(wctx.navigator, '_zwSerialCtor', {
      value: WorkerSerial, writable: false, enumerable: false, configurable: true
    });
    try { delete wctx.navigator.serial; } catch (_e2) {}
  }

  globalThis.__zwWebSerialInternal = {
    attachWorkerContext: _attachWorkerContext
  };

  if (typeof queueMicrotask === 'function') {
    queueMicrotask(function () {
      var et = globalThis.EventTarget;
      if (typeof et === 'function') {
        ['Serial', 'SerialPort'].forEach(function (nm) {
          var c = globalThis[nm];
          if (typeof c === 'function' && Object.getPrototypeOf(c) !== et) {
            try { Object.setPrototypeOf(c, et); } catch (_e1) {}
          }
        });
      }
    });
  }
})();
