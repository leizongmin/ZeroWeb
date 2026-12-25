// part61-webhid.js — WebHID API (https://hid.spec.whatwg.org/)
// Exposes HID, HIDDevice, HIDConnectionEvent, HIDInputReportEvent and
// navigator.hid / worker navigator.hid (SameObject, SecureContext).

(function () {
  'use strict';
  if (globalThis.__zwWebHidInternal) return;
  if (globalThis.isSecureContext !== true) return;
  if (typeof globalThis.HID === 'function' && globalThis.HID.prototype &&
      typeof globalThis.HID.prototype.getDevices === 'function') {
    return;
  }

  var EventTargetCtor = globalThis.EventTarget;
  var EventCtor = globalThis.Event;
  var _hidBrand = {};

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

  function _initEvent(target, type, init) {
    if (typeof EventCtor === 'function') {
      try { EventCtor.call(target, type, init); return; } catch (_e) {}
    }
    target.type = String(type);
    target.bubbles = Boolean(init && init.bubbles);
    target.cancelable = Boolean(init && init.cancelable);
  }

  function _hidCheck() {
    if (!this || !this._zwHidState) throw new TypeError('Illegal invocation');
  }

  function _hidDeviceCheck() {
    if (!this || !this._zwHidDevState) throw new TypeError('Illegal invocation');
  }

  // ===== HID =====
  function HID(brand) {
    if (brand !== _hidBrand || !(this instanceof HID)) {
      throw new TypeError('Illegal constructor');
    }
    _initEventTarget(this);
    Object.defineProperty(this, '_zwHidState', {
      value: { devices: [] }, writable: false, enumerable: false, configurable: false
    });
  }
  _setFnMeta(HID, 'HID', 0);
  _defMethod(HID.prototype, 'getDevices', function getDevices() {
    if (!this || !this._zwHidState) return Promise.reject(new TypeError('Illegal invocation'));
    return Promise.resolve(this._zwHidState.devices.slice());
  }, 0);
  _defMethod(HID.prototype, 'requestDevice', function requestDevice(options) {
    if (!this || !this._zwHidState) return Promise.reject(new TypeError('Illegal invocation'));
    if (options === undefined || options === null || typeof options !== 'object') {
      return Promise.reject(new TypeError("Failed to execute 'requestDevice' on 'HID': The provided value is not of type 'HIDDeviceRequestOptions'."));
    }
    return Promise.resolve([]);
  }, 1);
  _defEventHandler(HID.prototype, 'onconnect', _hidCheck);
  _defEventHandler(HID.prototype, 'ondisconnect', _hidCheck);
  _sealInterface(HID, 'HID',
    EventTargetCtor ? EventTargetCtor.prototype : Object.prototype, EventTargetCtor);

  // ===== HIDDevice =====
  function HIDDevice() {
    throw new TypeError('Illegal constructor');
  }
  _setFnMeta(HIDDevice, 'HIDDevice', 0);
  _defEventHandler(HIDDevice.prototype, 'oninputreport', _hidDeviceCheck);
  _defGetter(HIDDevice.prototype, 'opened', function () {
    _hidDeviceCheck.call(this);
    return Boolean(this._zwHidDevState.opened);
  });
  _defGetter(HIDDevice.prototype, 'vendorId', function () {
    _hidDeviceCheck.call(this);
    return this._zwHidDevState.vendorId || 0;
  });
  _defGetter(HIDDevice.prototype, 'productId', function () {
    _hidDeviceCheck.call(this);
    return this._zwHidDevState.productId || 0;
  });
  _defGetter(HIDDevice.prototype, 'productName', function () {
    _hidDeviceCheck.call(this);
    return this._zwHidDevState.productName || '';
  });
  _defGetter(HIDDevice.prototype, 'collections', function () {
    _hidDeviceCheck.call(this);
    return this._zwHidDevState.collections || Object.freeze([]);
  });
  _defMethod(HIDDevice.prototype, 'open', function open() {
    if (!this || !this._zwHidDevState) return Promise.reject(new TypeError('Illegal invocation'));
    this._zwHidDevState.opened = true;
    return Promise.resolve();
  }, 0);
  _defMethod(HIDDevice.prototype, 'close', function close() {
    if (!this || !this._zwHidDevState) return Promise.reject(new TypeError('Illegal invocation'));
    this._zwHidDevState.opened = false;
    return Promise.resolve();
  }, 0);
  _defMethod(HIDDevice.prototype, 'forget', function forget() {
    if (!this || !this._zwHidDevState) return Promise.reject(new TypeError('Illegal invocation'));
    return Promise.resolve();
  }, 0);
  _defMethod(HIDDevice.prototype, 'sendReport', function sendReport(reportId, data) {
    if (!this || !this._zwHidDevState) return Promise.reject(new TypeError('Illegal invocation'));
    return Promise.resolve();
  }, 2);
  _defMethod(HIDDevice.prototype, 'sendFeatureReport', function sendFeatureReport(reportId, data) {
    if (!this || !this._zwHidDevState) return Promise.reject(new TypeError('Illegal invocation'));
    return Promise.resolve();
  }, 2);
  _defMethod(HIDDevice.prototype, 'receiveFeatureReport', function receiveFeatureReport(reportId) {
    if (!this || !this._zwHidDevState) return Promise.reject(new TypeError('Illegal invocation'));
    return Promise.resolve(new DataView(new ArrayBuffer(0)));
  }, 1);
  _sealInterface(HIDDevice, 'HIDDevice',
    EventTargetCtor ? EventTargetCtor.prototype : Object.prototype, EventTargetCtor);

  // ===== HIDConnectionEvent =====
  function HIDConnectionEvent(type, eventInitDict) {
    if (!(this instanceof HIDConnectionEvent)) {
      throw new TypeError("Failed to construct 'HIDConnectionEvent': Please use the 'new' operator.");
    }
    if (arguments.length < 2) {
      throw new TypeError("Failed to construct 'HIDConnectionEvent': 2 arguments required.");
    }
    if (!eventInitDict || typeof eventInitDict !== 'object') {
      throw new TypeError("Failed to construct 'HIDConnectionEvent': parameter 2 is not of type 'HIDConnectionEventInit'.");
    }
    if (!(eventInitDict.device instanceof HIDDevice)) {
      throw new TypeError("Failed to construct 'HIDConnectionEvent': Failed to read the 'device' property from 'HIDConnectionEventInit': The provided value is not of type 'HIDDevice'.");
    }
    _initEvent(this, String(type), eventInitDict);
    Object.defineProperty(this, '_zwHidConnDevice', {
      value: eventInitDict.device, writable: false, enumerable: false, configurable: false
    });
  }
  _setFnMeta(HIDConnectionEvent, 'HIDConnectionEvent', 2);
  _defGetter(HIDConnectionEvent.prototype, 'device', function () {
    if (!this || !Object.prototype.hasOwnProperty.call(this, '_zwHidConnDevice')) {
      throw new TypeError('Illegal invocation');
    }
    return this._zwHidConnDevice;
  });
  _sealInterface(HIDConnectionEvent, 'HIDConnectionEvent',
    EventCtor ? EventCtor.prototype : Object.prototype, EventCtor);

  // ===== HIDInputReportEvent =====
  function HIDInputReportEvent(type, eventInitDict) {
    if (!(this instanceof HIDInputReportEvent)) {
      throw new TypeError("Failed to construct 'HIDInputReportEvent': Please use the 'new' operator.");
    }
    if (arguments.length < 2) {
      throw new TypeError("Failed to construct 'HIDInputReportEvent': 2 arguments required.");
    }
    if (!eventInitDict || typeof eventInitDict !== 'object') {
      throw new TypeError("Failed to construct 'HIDInputReportEvent': parameter 2 is not of type 'HIDInputReportEventInit'.");
    }
    if (!(eventInitDict.device instanceof HIDDevice)) {
      throw new TypeError("Failed to construct 'HIDInputReportEvent': Failed to read the 'device' property from 'HIDInputReportEventInit': The provided value is not of type 'HIDDevice'.");
    }
    if (eventInitDict.reportId === undefined || eventInitDict.reportId === null) {
      throw new TypeError("Failed to construct 'HIDInputReportEvent': Failed to read the 'reportId' property from 'HIDInputReportEventInit': Required member is undefined.");
    }
    if (!(eventInitDict.data instanceof DataView)) {
      throw new TypeError("Failed to construct 'HIDInputReportEvent': Failed to read the 'data' property from 'HIDInputReportEventInit': The provided value is not of type 'DataView'.");
    }
    var rid = Number(eventInitDict.reportId) & 0xFF;
    _initEvent(this, String(type), eventInitDict);
    Object.defineProperty(this, '_zwHidInputReport', {
      value: { device: eventInitDict.device, reportId: rid, data: eventInitDict.data },
      writable: false, enumerable: false, configurable: false
    });
  }
  _setFnMeta(HIDInputReportEvent, 'HIDInputReportEvent', 2);
  _defGetter(HIDInputReportEvent.prototype, 'device', function () {
    if (!this || !this._zwHidInputReport) throw new TypeError('Illegal invocation');
    return this._zwHidInputReport.device;
  });
  _defGetter(HIDInputReportEvent.prototype, 'reportId', function () {
    if (!this || !this._zwHidInputReport) throw new TypeError('Illegal invocation');
    return this._zwHidInputReport.reportId;
  });
  _defGetter(HIDInputReportEvent.prototype, 'data', function () {
    if (!this || !this._zwHidInputReport) throw new TypeError('Illegal invocation');
    return this._zwHidInputReport.data;
  });
  _sealInterface(HIDInputReportEvent, 'HIDInputReportEvent',
    EventCtor ? EventCtor.prototype : Object.prototype, EventCtor);

  // ===== Navigator / WorkerNavigator =====
  var _windowHid = new HID(_hidBrand);
  if (typeof globalThis.Navigator === 'function' && globalThis.Navigator.prototype) {
    _defGetter(globalThis.Navigator.prototype, 'hid', function () {
      if (!(this instanceof globalThis.Navigator)) throw new TypeError('Illegal invocation');
      return _windowHid;
    });
    if (globalThis.navigator && Object.prototype.hasOwnProperty.call(globalThis.navigator, 'hid')) {
      try { delete globalThis.navigator.hid; } catch (_eNavDel) {}
    }
  }

  _expose('HID', HID);
  _expose('HIDDevice', HIDDevice);
  _expose('HIDConnectionEvent', HIDConnectionEvent);
  _expose('HIDInputReportEvent', HIDInputReportEvent);

  // ===== Worker context support =====
  function _makeWorkerHidCtor() {
    var currentET = globalThis.EventTarget || EventTargetCtor;
    var proto = Object.create(currentET && currentET.prototype ? currentET.prototype : Object.prototype);
    var names = Object.getOwnPropertyNames(HID.prototype);
    for (var i = 0; i < names.length; i++) {
      var name = names[i];
      if (name === 'requestDevice' || name === 'constructor') continue;
      var desc = Object.getOwnPropertyDescriptor(HID.prototype, name);
      if (desc) Object.defineProperty(proto, name, desc);
    }
    function WorkerHID(brand) {
      if (brand !== _hidBrand || !(this instanceof WorkerHID)) {
        throw new TypeError('Illegal constructor');
      }
      _initEventTarget(this);
      Object.defineProperty(this, '_zwHidState', {
        value: { devices: [] }, writable: false, enumerable: false, configurable: false
      });
    }
    _setFnMeta(WorkerHID, 'HID', 0);
    Object.defineProperty(proto, 'constructor', {
      value: WorkerHID, writable: true, enumerable: false, configurable: true
    });
    if (typeof Symbol === 'function' && Symbol.toStringTag) {
      Object.defineProperty(proto, Symbol.toStringTag, {
        value: 'HID', writable: false, enumerable: false, configurable: true
      });
    }
    WorkerHID.prototype = proto;
    if (currentET) {
      try { Object.setPrototypeOf(WorkerHID, currentET); } catch (_e1) {}
    }
    Object.defineProperty(WorkerHID, 'prototype', {
      value: proto, writable: false, enumerable: false, configurable: false
    });
    return WorkerHID;
  }

  function _attachWorkerContext(wctx, WorkerNavigatorCtor) {
    if (!wctx || !wctx.navigator) return;
    if (globalThis.isSecureContext !== true) return;
    var WorkerHID = _makeWorkerHidCtor();
    Object.defineProperty(wctx, 'HID', {
      value: WorkerHID, writable: true, enumerable: false, configurable: true
    });
    var workerNames = ['HIDDevice', 'HIDConnectionEvent', 'HIDInputReportEvent'];
    for (var i = 0; i < workerNames.length; i++) {
      var name = workerNames[i];
      if (wctx[name] === undefined && globalThis[name] !== undefined) {
        Object.defineProperty(wctx, name, {
          value: globalThis[name], writable: true, enumerable: false, configurable: true
        });
      }
    }
    if (typeof WorkerNavigatorCtor === 'function' && WorkerNavigatorCtor.prototype &&
        !Object.prototype.hasOwnProperty.call(WorkerNavigatorCtor.prototype, 'hid')) {
      var getter = function () {
        if (!(this instanceof WorkerNavigatorCtor)) throw new TypeError('Illegal invocation');
        var existing = this._zwHid;
        if (!existing) {
          var ctor = this._zwHidCtor;
          if (typeof ctor !== 'function') ctor = WorkerHID;
          existing = new ctor(_hidBrand);
          Object.defineProperty(this, '_zwHid', {
            value: existing, writable: false, enumerable: false, configurable: true
          });
        }
        return existing;
      };
      _setFnMeta(getter, 'get hid', 0);
      Object.defineProperty(WorkerNavigatorCtor.prototype, 'hid', {
        get: getter, enumerable: true, configurable: true
      });
    }
    Object.defineProperty(wctx.navigator, '_zwHidCtor', {
      value: WorkerHID, writable: false, enumerable: false, configurable: true
    });
    try { delete wctx.navigator.hid; } catch (_e2) {}
  }

  globalThis.__zwWebHidInternal = {
    attachWorkerContext: _attachWorkerContext
  };

  // Post-part18 microtask relink for swapped EventTarget/Event globals.
  if (typeof queueMicrotask === 'function') {
    queueMicrotask(function () {
      var et = globalThis.EventTarget;
      if (typeof et === 'function') {
        ['HID', 'HIDDevice'].forEach(function (nm) {
          var c = globalThis[nm];
          if (typeof c === 'function' && Object.getPrototypeOf(c) !== et) {
            try { Object.setPrototypeOf(c, et); } catch (_e1) {}
          }
        });
      }
      var ev = globalThis.Event;
      if (typeof ev === 'function') {
        ['HIDConnectionEvent', 'HIDInputReportEvent'].forEach(function (nm) {
          var c = globalThis[nm];
          if (typeof c === 'function' && Object.getPrototypeOf(c) !== ev) {
            try { Object.setPrototypeOf(c, ev); } catch (_e2) {}
          }
        });
      }
    });
  }
})();
