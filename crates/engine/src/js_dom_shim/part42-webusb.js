// part42-webusb.js — WICG WebUSB API and WebUSB Testing API
// IDL: https://wicg.github.io/webusb/#idl-index
// Test API: https://wicg.github.io/webusb/test/
//
// Dedicated virtual USB bus: navigator.usb / navigator.usb.test
// FakeUSBDevice hooks drive connect/disconnect events, device state machine,
// control/bulk/interrupt/isochronous transfer results and failure injection.

(function () {
  'use strict';
  if (globalThis.__zwWebUsbInternal) return;
  // All interfaces are [SecureContext]; non-secure documents expose none.
  if (globalThis.isSecureContext !== true) return;
  if (typeof globalThis.USB === 'function' && globalThis.USB.prototype &&
      typeof globalThis.USB.prototype.getDevices === 'function') {
    return;
  }

  var EventTargetCtor = globalThis.EventTarget;
  var EventCtor = globalThis.Event;
  var DOMExceptionCtor = globalThis.DOMException;
  var _usbBrand = {};
  var _MAX_TRANSFER_SIZE = 33554432;
  var _PROTECTED_INTERFACE_CLASSES = {
    0x01: 1, 0x03: 1, 0x08: 1, 0x0B: 1, 0x0E: 1, 0x10: 1, 0xE0: 1
  };
  var _TRANSFER_STATUS = { ok: 1, stall: 1, babble: 1 };
  var _DIRECTION = { 'in': 1, 'out': 1 };
  var _ENDPOINT_TYPE = { bulk: 1, interrupt: 1, isochronous: 1 };
  var _REQUEST_TYPE = { standard: 1, class: 1, vendor: 1 };
  var _RECIPIENT = { device: 1, interface: 1, endpoint: 1, other: 1 };
  var _TRANSFER_ERRORS = {
    'transfer-error': 'NetworkError',
    'permission-denied': 'SecurityError',
    'timeout': 'TimeoutError',
    'cancelled': 'AbortError',
    'disconnect': 'NotFoundError'
  };

  function _domErr(message, name) {
    if (typeof DOMExceptionCtor === 'function') {
      return new DOMExceptionCtor(String(message || ''), String(name || 'Error'));
    }
    var e = new Error(String(message || ''));
    e.name = String(name || 'Error');
    return e;
  }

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

  function _defEventHandler(proto, propName, eventType) {
    var slot = '_zwOn_' + eventType;
    var getter = function () {
      if (!this || !this._zwUsbState) throw new TypeError('Illegal invocation');
      var h = this[slot];
      return (typeof h === 'function') ? h : null;
    };
    var setter = function (v) {
      if (!this || !this._zwUsbState) throw new TypeError('Illegal invocation');
      this[slot] = (typeof v === 'function') ? v : null;
    };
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

  function _enumValue(value, allowed, label) {
    var s = String(value);
    if (!allowed[s]) {
      throw new TypeError("Failed to execute '" + label + "': The provided value '" + s +
        "' is not a valid enum value.");
    }
    return s;
  }

  function _toOctet(value) {
    var n = Number(value);
    if (!isFinite(n) || n === 0) return 0;
    n = Math.trunc(n) % 256;
    if (n < 0) n += 256;
    return n;
  }

  function _toUShort(value) {
    var n = Number(value);
    if (!isFinite(n) || n === 0) return 0;
    n = Math.trunc(n) % 65536;
    if (n < 0) n += 65536;
    return n;
  }

  function _toULong(value) {
    var n = Number(value);
    if (!isFinite(n) || n === 0) return 0;
    n = Math.trunc(n) % 4294967296;
    if (n < 0) n += 4294967296;
    return n;
  }

  function _isDataView(value) {
    if (value === null || value === undefined) return false;
    try { return Object.prototype.toString.call(value) === '[object DataView]'; } catch (_e) { return false; }
  }

  function _isArrayBuffer(value) {
    try { return value instanceof ArrayBuffer || Object.prototype.toString.call(value) === '[object ArrayBuffer]'; } catch (_e) { return false; }
  }

  function _toSequence(value, label) {
    if (value === null || value === undefined) {
      throw new TypeError("Failed to execute '" + label + "': The provided value is not a sequence.");
    }
    if (Array.isArray(value)) return value.slice();
    if (typeof value === 'object' || typeof value === 'function') {
      var iterFn = typeof Symbol === 'function' && Symbol.iterator ? value[Symbol.iterator] : undefined;
      if (typeof iterFn === 'function') {
        var out = [];
        var it = iterFn.call(value);
        for (var step = it.next(); !step.done; step = it.next()) out.push(step.value);
        return out;
      }
    }
    throw new TypeError("Failed to execute '" + label + "': The provided value is not a sequence.");
  }

  function _bufferSourceLength(data) {
    if (data === undefined || data === null) return 0;
    if (_isArrayBuffer(data)) return data.byteLength;
    if (typeof ArrayBuffer !== 'undefined' && typeof ArrayBuffer.isView === 'function' && ArrayBuffer.isView(data)) {
      return data.byteLength;
    }
    if (typeof SharedArrayBuffer === 'function' && data instanceof SharedArrayBuffer) return data.byteLength;
    throw new TypeError("Failed to read the 'BYTES' property from 'BufferSource': The provided value is not of type '(ArrayBuffer or ArrayBufferView)'.");
  }

  function _toDataViewOrNull(value, ctorName) {
    if (value === undefined || value === null) return null;
    if (!_isDataView(value)) {
      throw new TypeError("Failed to construct '" + ctorName + "': The provided value is not of type 'DataView'.");
    }
    return value;
  }

  // ===== Result & transfer value types =====

  function USBInTransferResult(status, data) {
    if (!(this instanceof USBInTransferResult)) {
      throw new TypeError("Failed to construct 'USBInTransferResult': Please use the 'new' operator, this DOM object constructor cannot be called as a function.");
    }
    if (arguments.length < 1) {
      throw new TypeError("Failed to construct 'USBInTransferResult': 1 argument required, but only 0 present.");
    }
    var st = _enumValue(status, _TRANSFER_STATUS, 'USBInTransferResult');
    var dv = _toDataViewOrNull(data, 'USBInTransferResult');
    Object.defineProperty(this, '_zwUsbResult', {
      value: { status: st, data: dv }, writable: false, enumerable: false, configurable: false
    });
  }
  _setFnMeta(USBInTransferResult, 'USBInTransferResult', 1);
  _defGetter(USBInTransferResult.prototype, 'status', function () {
    if (!this || !this._zwUsbResult) throw new TypeError('Illegal invocation');
    return this._zwUsbResult.status;
  });
  _defGetter(USBInTransferResult.prototype, 'data', function () {
    if (!this || !this._zwUsbResult) throw new TypeError('Illegal invocation');
    return this._zwUsbResult.data;
  });
  _sealInterface(USBInTransferResult, 'USBInTransferResult', Object.prototype, null);

  function USBOutTransferResult(status, bytesWritten) {
    if (!(this instanceof USBOutTransferResult)) {
      throw new TypeError("Failed to construct 'USBOutTransferResult': Please use the 'new' operator, this DOM object constructor cannot be called as a function.");
    }
    if (arguments.length < 1) {
      throw new TypeError("Failed to construct 'USBOutTransferResult': 1 argument required, but only 0 present.");
    }
    var st = _enumValue(status, _TRANSFER_STATUS, 'USBOutTransferResult');
    var bw = (arguments.length > 1 && bytesWritten !== undefined) ? _toULong(bytesWritten) : 0;
    Object.defineProperty(this, '_zwUsbResult', {
      value: { status: st, bytesWritten: bw }, writable: false, enumerable: false, configurable: false
    });
  }
  _setFnMeta(USBOutTransferResult, 'USBOutTransferResult', 1);
  _defGetter(USBOutTransferResult.prototype, 'status', function () {
    if (!this || !this._zwUsbResult) throw new TypeError('Illegal invocation');
    return this._zwUsbResult.status;
  });
  _defGetter(USBOutTransferResult.prototype, 'bytesWritten', function () {
    if (!this || !this._zwUsbResult) throw new TypeError('Illegal invocation');
    return this._zwUsbResult.bytesWritten;
  });
  _sealInterface(USBOutTransferResult, 'USBOutTransferResult', Object.prototype, null);

  function USBIsochronousInTransferPacket(status, data) {
    if (!(this instanceof USBIsochronousInTransferPacket)) {
      throw new TypeError("Failed to construct 'USBIsochronousInTransferPacket': Please use the 'new' operator, this DOM object constructor cannot be called as a function.");
    }
    if (arguments.length < 1) {
      throw new TypeError("Failed to construct 'USBIsochronousInTransferPacket': 1 argument required, but only 0 present.");
    }
    var st = _enumValue(status, _TRANSFER_STATUS, 'USBIsochronousInTransferPacket');
    var dv = _toDataViewOrNull(data, 'USBIsochronousInTransferPacket');
    Object.defineProperty(this, '_zwUsbPacket', {
      value: { status: st, data: dv }, writable: false, enumerable: false, configurable: false
    });
  }
  _setFnMeta(USBIsochronousInTransferPacket, 'USBIsochronousInTransferPacket', 1);
  _defGetter(USBIsochronousInTransferPacket.prototype, 'status', function () {
    if (!this || !this._zwUsbPacket) throw new TypeError('Illegal invocation');
    return this._zwUsbPacket.status;
  });
  _defGetter(USBIsochronousInTransferPacket.prototype, 'data', function () {
    if (!this || !this._zwUsbPacket) throw new TypeError('Illegal invocation');
    return this._zwUsbPacket.data;
  });
  _sealInterface(USBIsochronousInTransferPacket, 'USBIsochronousInTransferPacket', Object.prototype, null);

  function USBIsochronousOutTransferPacket(status, bytesWritten) {
    if (!(this instanceof USBIsochronousOutTransferPacket)) {
      throw new TypeError("Failed to construct 'USBIsochronousOutTransferPacket': Please use the 'new' operator, this DOM object constructor cannot be called as a function.");
    }
    if (arguments.length < 1) {
      throw new TypeError("Failed to construct 'USBIsochronousOutTransferPacket': 1 argument required, but only 0 present.");
    }
    var st = _enumValue(status, _TRANSFER_STATUS, 'USBIsochronousOutTransferPacket');
    var bw = (arguments.length > 1 && bytesWritten !== undefined) ? _toULong(bytesWritten) : 0;
    Object.defineProperty(this, '_zwUsbPacket', {
      value: { status: st, bytesWritten: bw }, writable: false, enumerable: false, configurable: false
    });
  }
  _setFnMeta(USBIsochronousOutTransferPacket, 'USBIsochronousOutTransferPacket', 1);
  _defGetter(USBIsochronousOutTransferPacket.prototype, 'status', function () {
    if (!this || !this._zwUsbPacket) throw new TypeError('Illegal invocation');
    return this._zwUsbPacket.status;
  });
  _defGetter(USBIsochronousOutTransferPacket.prototype, 'bytesWritten', function () {
    if (!this || !this._zwUsbPacket) throw new TypeError('Illegal invocation');
    return this._zwUsbPacket.bytesWritten;
  });
  _sealInterface(USBIsochronousOutTransferPacket, 'USBIsochronousOutTransferPacket', Object.prototype, null);

  function _toInPacketSequence(packets, ctorName) {
    var raw = _toSequence(packets, ctorName);
    var out = [];
    for (var i = 0; i < raw.length; i++) {
      var p = raw[i];
      if (!p || !p._zwUsbPacket || typeof p._zwUsbPacket.status !== 'string' ||
          !Object.prototype.hasOwnProperty.call(p._zwUsbPacket, 'data')) {
        throw new TypeError("Failed to construct '" + ctorName + "': The provided value is not of type 'USBIsochronousInTransferPacket'.");
      }
      out.push(p);
    }
    return out;
  }

  function _toOutPacketSequence(packets, ctorName) {
    var raw = _toSequence(packets, ctorName);
    var out = [];
    for (var i = 0; i < raw.length; i++) {
      var p = raw[i];
      if (!p || !p._zwUsbPacket || typeof p._zwUsbPacket.status !== 'string' ||
          !Object.prototype.hasOwnProperty.call(p._zwUsbPacket, 'bytesWritten')) {
        throw new TypeError("Failed to construct '" + ctorName + "': The provided value is not of type 'USBIsochronousOutTransferPacket'.");
      }
      out.push(p);
    }
    return out;
  }

  function USBIsochronousInTransferResult(packets, data) {
    if (!(this instanceof USBIsochronousInTransferResult)) {
      throw new TypeError("Failed to construct 'USBIsochronousInTransferResult': Please use the 'new' operator, this DOM object constructor cannot be called as a function.");
    }
    if (arguments.length < 1) {
      throw new TypeError("Failed to construct 'USBIsochronousInTransferResult': 1 argument required, but only 0 present.");
    }
    var list = _toInPacketSequence(packets, 'USBIsochronousInTransferResult');
    var dv = _toDataViewOrNull(data, 'USBIsochronousInTransferResult');
    Object.defineProperty(this, '_zwUsbResult', {
      value: { packets: Object.freeze(list), data: dv }, writable: false, enumerable: false, configurable: false
    });
  }
  _setFnMeta(USBIsochronousInTransferResult, 'USBIsochronousInTransferResult', 1);
  _defGetter(USBIsochronousInTransferResult.prototype, 'packets', function () {
    if (!this || !this._zwUsbResult) throw new TypeError('Illegal invocation');
    return this._zwUsbResult.packets;
  });
  _defGetter(USBIsochronousInTransferResult.prototype, 'data', function () {
    if (!this || !this._zwUsbResult) throw new TypeError('Illegal invocation');
    return this._zwUsbResult.data;
  });
  _sealInterface(USBIsochronousInTransferResult, 'USBIsochronousInTransferResult', Object.prototype, null);

  function USBIsochronousOutTransferResult(packets) {
    if (!(this instanceof USBIsochronousOutTransferResult)) {
      throw new TypeError("Failed to construct 'USBIsochronousOutTransferResult': Please use the 'new' operator, this DOM object constructor cannot be called as a function.");
    }
    if (arguments.length < 1) {
      throw new TypeError("Failed to construct 'USBIsochronousOutTransferResult': 1 argument required, but only 0 present.");
    }
    var list = _toOutPacketSequence(packets, 'USBIsochronousOutTransferResult');
    Object.defineProperty(this, '_zwUsbResult', {
      value: { packets: Object.freeze(list) }, writable: false, enumerable: false, configurable: false
    });
  }
  _setFnMeta(USBIsochronousOutTransferResult, 'USBIsochronousOutTransferResult', 1);
  _defGetter(USBIsochronousOutTransferResult.prototype, 'packets', function () {
    if (!this || !this._zwUsbResult) throw new TypeError('Illegal invocation');
    return this._zwUsbResult.packets;
  });
  _sealInterface(USBIsochronousOutTransferResult, 'USBIsochronousOutTransferResult', Object.prototype, null);

  // ===== Descriptor object graph: USBDevice / USBConfiguration / USBInterface /
  //       USBAlternateInterface / USBEndpoint =====

  function USBDevice() { throw new TypeError('Illegal constructor'); }
  _setFnMeta(USBDevice, 'USBDevice', 0);
  _sealInterface(USBDevice, 'USBDevice', Object.prototype, null);

  function USBConfiguration(device, configurationValue) {
    if (!(this instanceof USBConfiguration)) {
      throw new TypeError("Failed to construct 'USBConfiguration': Please use the 'new' operator, this DOM object constructor cannot be called as a function.");
    }
    if (arguments.length < 2) {
      throw new TypeError("Failed to construct 'USBConfiguration': 2 arguments required, but only " + arguments.length + " present.");
    }
    if (!device || !device._zwUsbState) {
      throw new TypeError("Failed to construct 'USBConfiguration': parameter 1 is not of type 'USBDevice'.");
    }
    var value = _toOctet(configurationValue);
    var cfg = _findConfigurationByValue(device._zwUsbState, value);
    if (!cfg) {
      throw new RangeError("Failed to construct 'USBConfiguration': The configuration value " + value + " is not valid.");
    }
    return cfg;
  }
  _setFnMeta(USBConfiguration, 'USBConfiguration', 2);
  _defGetter(USBConfiguration.prototype, 'configurationValue', function () {
    if (!this || !this._zwUsbCfg) throw new TypeError('Illegal invocation');
    return this._zwUsbCfg.value;
  });
  _defGetter(USBConfiguration.prototype, 'configurationName', function () {
    if (!this || !this._zwUsbCfg) throw new TypeError('Illegal invocation');
    return this._zwUsbCfg.name;
  });
  _defGetter(USBConfiguration.prototype, 'interfaces', function () {
    if (!this || !this._zwUsbCfg) throw new TypeError('Illegal invocation');
    return this._zwUsbCfg.interfacesFrozen;
  });
  _sealInterface(USBConfiguration, 'USBConfiguration', Object.prototype, null);

  function USBInterface(configuration, interfaceNumber) {
    if (!(this instanceof USBInterface)) {
      throw new TypeError("Failed to construct 'USBInterface': Please use the 'new' operator, this DOM object constructor cannot be called as a function.");
    }
    if (arguments.length < 2) {
      throw new TypeError("Failed to construct 'USBInterface': 2 arguments required, but only " + arguments.length + " present.");
    }
    if (!configuration || !configuration._zwUsbCfg) {
      throw new TypeError("Failed to construct 'USBInterface': parameter 1 is not of type 'USBConfiguration'.");
    }
    var number = _toOctet(interfaceNumber);
    var iface = _findInterfaceByNumber(configuration._zwUsbCfg, number);
    if (!iface) {
      throw new RangeError("Failed to construct 'USBInterface': The interface number " + number + " is not valid.");
    }
    return iface;
  }
  _setFnMeta(USBInterface, 'USBInterface', 2);
  _defGetter(USBInterface.prototype, 'interfaceNumber', function () {
    if (!this || !this._zwUsbIface) throw new TypeError('Illegal invocation');
    return this._zwUsbIface.number;
  });
  _defGetter(USBInterface.prototype, 'alternate', function () {
    if (!this || !this._zwUsbIface) throw new TypeError('Illegal invocation');
    return this._zwUsbIface.active;
  });
  _defGetter(USBInterface.prototype, 'alternates', function () {
    if (!this || !this._zwUsbIface) throw new TypeError('Illegal invocation');
    return this._zwUsbIface.alternatesFrozen;
  });
  _defGetter(USBInterface.prototype, 'claimed', function () {
    if (!this || !this._zwUsbIface) throw new TypeError('Illegal invocation');
    return this._zwUsbIface.claimed;
  });
  _sealInterface(USBInterface, 'USBInterface', Object.prototype, null);

  function USBAlternateInterface(deviceInterface, alternateSetting) {
    if (!(this instanceof USBAlternateInterface)) {
      throw new TypeError("Failed to construct 'USBAlternateInterface': Please use the 'new' operator, this DOM object constructor cannot be called as a function.");
    }
    if (arguments.length < 2) {
      throw new TypeError("Failed to construct 'USBAlternateInterface': 2 arguments required, but only " + arguments.length + " present.");
    }
    if (!deviceInterface || !deviceInterface._zwUsbIface) {
      throw new TypeError("Failed to construct 'USBAlternateInterface': parameter 1 is not of type 'USBInterface'.");
    }
    var setting = _toOctet(alternateSetting);
    var list = deviceInterface._zwUsbIface.alternates;
    for (var i = 0; i < list.length; i++) {
      if (list[i]._zwUsbAlt.setting === setting) return list[i];
    }
    throw new RangeError("Failed to construct 'USBAlternateInterface': The alternate setting " + setting + " is not valid.");
  }
  _setFnMeta(USBAlternateInterface, 'USBAlternateInterface', 2);
  _defGetter(USBAlternateInterface.prototype, 'alternateSetting', function () {
    if (!this || !this._zwUsbAlt) throw new TypeError('Illegal invocation');
    return this._zwUsbAlt.setting;
  });
  _defGetter(USBAlternateInterface.prototype, 'interfaceClass', function () {
    if (!this || !this._zwUsbAlt) throw new TypeError('Illegal invocation');
    return this._zwUsbAlt.interfaceClass;
  });
  _defGetter(USBAlternateInterface.prototype, 'interfaceSubclass', function () {
    if (!this || !this._zwUsbAlt) throw new TypeError('Illegal invocation');
    return this._zwUsbAlt.interfaceSubclass;
  });
  _defGetter(USBAlternateInterface.prototype, 'interfaceProtocol', function () {
    if (!this || !this._zwUsbAlt) throw new TypeError('Illegal invocation');
    return this._zwUsbAlt.interfaceProtocol;
  });
  _defGetter(USBAlternateInterface.prototype, 'interfaceName', function () {
    if (!this || !this._zwUsbAlt) throw new TypeError('Illegal invocation');
    return this._zwUsbAlt.interfaceName;
  });
  _defGetter(USBAlternateInterface.prototype, 'endpoints', function () {
    if (!this || !this._zwUsbAlt) throw new TypeError('Illegal invocation');
    return this._zwUsbAlt.endpoints;
  });
  _sealInterface(USBAlternateInterface, 'USBAlternateInterface', Object.prototype, null);

  function USBEndpoint(alternate, endpointNumber, direction) {
    if (!(this instanceof USBEndpoint)) {
      throw new TypeError("Failed to construct 'USBEndpoint': Please use the 'new' operator, this DOM object constructor cannot be called as a function.");
    }
    if (arguments.length < 3) {
      throw new TypeError("Failed to construct 'USBEndpoint': 3 arguments required, but only " + arguments.length + " present.");
    }
    if (!alternate || !alternate._zwUsbAlt) {
      throw new TypeError("Failed to construct 'USBEndpoint': parameter 1 is not of type 'USBAlternateInterface'.");
    }
    var number = _toOctet(endpointNumber);
    var dir = _enumValue(direction, _DIRECTION, 'USBEndpoint');
    var list = alternate._zwUsbAlt.endpoints;
    for (var i = 0; i < list.length; i++) {
      var ep = list[i];
      if (ep._zwUsbEp.endpointNumber === number && ep._zwUsbEp.direction === dir) return ep;
    }
    throw new RangeError("Failed to construct 'USBEndpoint': The endpoint number " + number + " is not valid.");
  }
  _setFnMeta(USBEndpoint, 'USBEndpoint', 3);
  _defGetter(USBEndpoint.prototype, 'endpointNumber', function () {
    if (!this || !this._zwUsbEp) throw new TypeError('Illegal invocation');
    return this._zwUsbEp.endpointNumber;
  });
  _defGetter(USBEndpoint.prototype, 'direction', function () {
    if (!this || !this._zwUsbEp) throw new TypeError('Illegal invocation');
    return this._zwUsbEp.direction;
  });
  _defGetter(USBEndpoint.prototype, 'type', function () {
    if (!this || !this._zwUsbEp) throw new TypeError('Illegal invocation');
    return this._zwUsbEp.type;
  });
  _defGetter(USBEndpoint.prototype, 'packetSize', function () {
    if (!this || !this._zwUsbEp) throw new TypeError('Illegal invocation');
    return this._zwUsbEp.packetSize;
  });
  _sealInterface(USBEndpoint, 'USBEndpoint', Object.prototype, null);

  // ===== Event type =====

  function USBConnectionEvent(type, eventInitDict) {
    if (!(this instanceof USBConnectionEvent)) {
      throw new TypeError("Failed to construct 'USBConnectionEvent': Please use the 'new' operator, this DOM object constructor cannot be called as a function.");
    }
    if (arguments.length < 2) {
      throw new TypeError("Failed to construct 'USBConnectionEvent': 2 arguments required, but only " + arguments.length + " present.");
    }
    if (!eventInitDict || typeof eventInitDict !== 'object') {
      throw new TypeError("Failed to construct 'USBConnectionEvent': parameter 2 is not of type 'USBConnectionEventInit'.");
    }
    var dev = eventInitDict.device;
    if (!dev || !dev._zwUsbState) {
      throw new TypeError("Failed to construct 'USBConnectionEvent': Failed to read the 'device' property from 'USBConnectionEventInit': The provided value is not of type 'USBDevice'.");
    }
    _initEvent(this, String(type), eventInitDict);
    Object.defineProperty(this, '_zwUsbEventDevice', {
      value: dev, writable: false, enumerable: false, configurable: false
    });
  }
  _setFnMeta(USBConnectionEvent, 'USBConnectionEvent', 2);
  _defGetter(USBConnectionEvent.prototype, 'device', function () {
    if (!this || !this._zwUsbEventDevice) throw new TypeError('Illegal invocation');
    return this._zwUsbEventDevice;
  });
  _sealInterface(USBConnectionEvent, 'USBConnectionEvent',
    EventCtor ? EventCtor.prototype : Object.prototype, EventCtor);

  // ===== USB (EventTarget) + Testing API =====

  function _parseFilterList(raw, label) {
    if (raw === null || typeof raw !== 'object') {
      throw new TypeError("Failed to execute 'requestDevice' on 'USB': The provided value for '" + label + "' is not a sequence.");
    }
    var arr;
    if (Array.isArray(raw)) arr = raw;
    else {
      var iterFn = typeof Symbol === 'function' && Symbol.iterator ? raw[Symbol.iterator] : undefined;
      if (typeof iterFn !== 'function') {
        throw new TypeError("Failed to execute 'requestDevice' on 'USB': The provided value for '" + label + "' is not a sequence.");
      }
      arr = [];
      var it = iterFn.call(raw);
      for (var step = it.next(); !step.done; step = it.next()) arr.push(step.value);
    }
    var out = [];
    for (var i = 0; i < arr.length; i++) {
      var f = arr[i];
      if (f === null || typeof f !== 'object') {
        throw new TypeError("Failed to execute 'requestDevice' on 'USB': A filter is not an object.");
      }
      var vendorId = f.vendorId;
      var productId = f.productId;
      var classCode = f.classCode;
      var subclassCode = f.subclassCode;
      var protocolCode = f.protocolCode;
      var serialNumber = f.serialNumber;
      void serialNumber;
      if (productId !== undefined && vendorId === undefined) {
        throw new TypeError("Failed to execute 'requestDevice' on 'USB': A filter with productId must also specify vendorId.");
      }
      if (subclassCode !== undefined && classCode === undefined) {
        throw new TypeError("Failed to execute 'requestDevice' on 'USB': A filter with subclassCode must also specify classCode.");
      }
      if (protocolCode !== undefined && subclassCode === undefined) {
        throw new TypeError("Failed to execute 'requestDevice' on 'USB': A filter with protocolCode must also specify subclassCode.");
      }
      var copy = {};
      for (var k in f) {
        if (Object.prototype.hasOwnProperty.call(f, k)) copy[k] = f[k];
      }
      out.push(copy);
    }
    return out;
  }

  function _parseRequestDeviceOptions(options) {
    if (options === null || typeof options !== 'object') {
      throw new TypeError("Failed to execute 'requestDevice' on 'USB': The provided value is not of type 'USBDeviceRequestOptions'.");
    }
    var filtersRaw = options.filters;
    if (filtersRaw === undefined) {
      throw new TypeError("Failed to execute 'requestDevice' on 'USB': Failed to read the 'filters' property from 'USBDeviceRequestOptions': Required member is undefined.");
    }
    var filters = _parseFilterList(filtersRaw, 'filters');
    var excl = (options.exclusionFilters === undefined)
      ? [] : _parseFilterList(options.exclusionFilters, 'exclusionFilters');
    return { filters: filters, exclusionFilters: excl };
  }

  function _requestDeviceHasActivation() {
    try {
      var ua = globalThis.navigator && globalThis.navigator.userActivation;
      if (ua && ua.isActive === true) return true;
    } catch (_e) {}
    return false;
  }

  function _createTestApi(usb) {
    var test = {
      onrequestdevice: undefined,
      initialize: function initialize() {
        return Promise.resolve();
      },
      reset: function reset() {
        var state = usb._zwUsbState;
        if (state) {
          var list = state.devices.slice();
          for (var i = 0; i < list.length; i++) {
            var fake = list[i]._zwUsbState;
            if (fake) {
              fake.disconnected = true;
              fake.opened = false;
              fake.busy = false;
              var pend = fake.pendingStall.splice(0);
              for (var j = 0; j < pend.length; j++) {
                try { pend[j](_domErr('The device was disconnected.', 'NotFoundError')); } catch (_e) {}
              }
            }
          }
          state.devices.length = 0;
        }
        test.onrequestdevice = undefined;
        return Promise.resolve();
      },
      addFakeDevice: function addFakeDevice(deviceInit) {
        if (!deviceInit || typeof deviceInit !== 'object') {
          throw new TypeError("Failed to execute 'addFakeDevice': deviceInit must be an object.");
        }
        var created = _createDeviceObject(usb, deviceInit);
        var state = usb._zwUsbState;
        state.devices.push(created.dev);
        var fakeDevice = created.fakeDevice;
        // Connection events are queued (matching real device hot-plug delivery).
        Promise.resolve().then(function () {
          if (created.fake.disconnected) return;
          _dispatchUsbEvent(usb, 'connect', created.dev);
        });
        return fakeDevice;
      },
      attachToContext: function attachToContext(context) {
        return Promise.resolve();
      }
    };
    return test;
  }

  function _initUsbState(usb) {
    var state = { devices: [] };
    Object.defineProperty(usb, '_zwUsbState', {
      value: state, writable: false, enumerable: false, configurable: false
    });
    state.test = _createTestApi(usb);
    Object.defineProperty(usb, 'test', {
      value: state.test, writable: false, enumerable: false, configurable: true
    });
  }

  function USB(brand) {
    if (brand !== _usbBrand || !(this instanceof USB)) {
      throw new TypeError('Illegal constructor');
    }
    _initEventTarget(this);
    _initUsbState(this);
  }
  _setFnMeta(USB, 'USB', 0);
  _defMethod(USB.prototype, 'getDevices', function getDevices() {
    if (!this || !this._zwUsbState) return Promise.reject(new TypeError('Illegal invocation'));
    var self = this;
    return new Promise(function (resolve) {
      var list = self._zwUsbState.devices.slice();
      resolve(list);
    });
  }, 0);
  _defMethod(USB.prototype, 'requestDevice', function requestDevice(options) {
    if (!this || !this._zwUsbState) return Promise.reject(new TypeError('Illegal invocation'));
    var parsed;
    try {
      parsed = _parseRequestDeviceOptions(options);
    } catch (e) {
      return Promise.reject(e);
    }
    if (!_requestDeviceHasActivation()) {
      return Promise.reject(_domErr("Failed to execute 'requestDevice' on 'USB': Must be handling a user gesture to show a permission request.", 'SecurityError'));
    }
    globalThis.__usbDbg = 'entered activation ok';
    var test = this._zwUsbState.test;
    var handler = test && test.onrequestdevice;
    globalThis.__usbDbg += ' handler=' + typeof handler;
    if (typeof handler !== 'function') {
      return Promise.reject(_domErr('No device selected.', 'NotFoundError'));
    }
    return new Promise(function (resolve, reject) {
      var settled = false;
      var ev = {
        filters: parsed.filters,
        exclusionFilters: parsed.exclusionFilters,
        respondWith: function respondWith(device) {
          globalThis.__usbDbg += ' respondWith settled=' + settled + ' dev=' + (device && typeof device);
          if (settled) return;
          settled = true;
          if (device === null || device === undefined) {
            reject(_domErr('No device selected.', 'NotFoundError'));
            return;
          }
          var real = null;
          if (device && device._zwUsbState) real = device;
          else if (device && device._zwUsbContainerDevice && device._zwUsbContainerDevice._zwUsbState) {
            real = device._zwUsbContainerDevice;
          }
          globalThis.__usbDbg += ' real=' + !!real;
          if (real) resolve(real);
          else reject(new TypeError('The provided value is not of type USBDevice.'));
          globalThis.__usbDbg += ' after resolve';
        }
      };
      try {
        handler(ev);
      } catch (e) {
        if (!settled) {
          settled = true;
          reject(e);
        }
      }
    });
  }, 1);
  _defEventHandler(USB.prototype, 'onconnect', 'connect');
  _defEventHandler(USB.prototype, 'ondisconnect', 'disconnect');
  _sealInterface(USB, 'USB', EventTargetCtor ? EventTargetCtor.prototype : Object.prototype, EventTargetCtor);

  // [SameObject] Navigator.prototype.usb (Window only).
  var _windowUsb = new USB(_usbBrand);
  if (typeof globalThis.Navigator === 'function' && globalThis.Navigator.prototype) {
    _defGetter(globalThis.Navigator.prototype, 'usb', function () {
      if (!(this instanceof globalThis.Navigator)) throw new TypeError('Illegal invocation');
      return _windowUsb;
    });
    if (globalThis.navigator && Object.prototype.hasOwnProperty.call(globalThis.navigator, 'usb')) {
      try { delete globalThis.navigator.usb; } catch (_eNavDel) {}
    }
  }

  // USBPermissionResult : PermissionStatus (idlharness exposure surface).
  function USBPermissionResult() { throw new TypeError('Illegal constructor'); }
  _setFnMeta(USBPermissionResult, 'USBPermissionResult', 0);
  _defGetter(USBPermissionResult.prototype, 'devices', function () {
    if (!this || !this._zwUsbPerm) throw new TypeError('Illegal invocation');
    return this._zwUsbPerm.devices;
  });
  var _emptyDeviceList = Object.freeze([]);
  if (typeof globalThis.PermissionStatus === 'function') {
    _sealInterface(USBPermissionResult, 'USBPermissionResult',
      globalThis.PermissionStatus.prototype, globalThis.PermissionStatus);
  } else {
    _sealInterface(USBPermissionResult, 'USBPermissionResult', Object.prototype, null);
  }
  void _emptyDeviceList;

  // ===== Descriptor builders & lookups =====

  function _toNullableString(value) {
    return (value === undefined || value === null) ? null : String(value);
  }

  function _createEndpointObject(epInit) {
    if (!epInit || typeof epInit !== 'object') epInit = {};
    var ep = Object.create(USBEndpoint.prototype);
    Object.defineProperty(ep, '_zwUsbEp', {
      value: {
        endpointNumber: _toOctet(epInit.endpointNumber),
        direction: _enumValue(epInit.direction, _DIRECTION, 'USBEndpoint'),
        type: _enumValue(epInit.type, _ENDPOINT_TYPE, 'USBEndpoint'),
        packetSize: _toULong(epInit.packetSize)
      },
      writable: false, enumerable: false, configurable: false
    });
    return ep;
  }

  function _createAlternateObject(altInit) {
    if (!altInit || typeof altInit !== 'object') altInit = {};
    var alt = Object.create(USBAlternateInterface.prototype);
    var state = {
      setting: _toOctet(altInit.alternateSetting),
      interfaceClass: _toOctet(altInit.interfaceClass),
      interfaceSubclass: _toOctet(altInit.interfaceSubclass),
      interfaceProtocol: _toOctet(altInit.interfaceProtocol),
      interfaceName: _toNullableString(altInit.interfaceName),
      endpoints: []
    };
    Object.defineProperty(alt, '_zwUsbAlt', {
      value: state, writable: false, enumerable: false, configurable: false
    });
    var initEps = Array.isArray(altInit.endpoints) ? altInit.endpoints : [];
    var eps = [];
    for (var i = 0; i < initEps.length; i++) eps.push(_createEndpointObject(initEps[i]));
    state.endpoints = Object.freeze(eps);
    return alt;
  }

  function _createInterfaceObject(ifaceInit) {
    if (!ifaceInit || typeof ifaceInit !== 'object') ifaceInit = {};
    var iface = Object.create(USBInterface.prototype);
    var state = {
      number: _toOctet(ifaceInit.interfaceNumber),
      alternates: [],
      alternatesFrozen: null,
      claimed: false,
      active: null
    };
    Object.defineProperty(iface, '_zwUsbIface', {
      value: state, writable: false, enumerable: false, configurable: false
    });
    var initAlts = Array.isArray(ifaceInit.alternates) ? ifaceInit.alternates : [];
    for (var i = 0; i < initAlts.length; i++) {
      state.alternates.push(_createAlternateObject(initAlts[i]));
    }
    state.alternatesFrozen = Object.freeze(state.alternates.slice());
    for (var j = 0; j < state.alternates.length; j++) {
      if (state.alternates[j]._zwUsbAlt.setting === 0) {
        state.active = state.alternates[j];
        break;
      }
    }
    if (!state.active) state.active = state.alternates[0] || null;
    return iface;
  }

  function _createConfigurationObject(device, cfgInit) {
    if (!cfgInit || typeof cfgInit !== 'object') cfgInit = {};
    var cfg = Object.create(USBConfiguration.prototype);
    var state = {
      device: device,
      value: _toOctet(cfgInit.configurationValue),
      name: _toNullableString(cfgInit.configurationName),
      interfaces: [],
      interfacesFrozen: null
    };
    Object.defineProperty(cfg, '_zwUsbCfg', {
      value: state, writable: false, enumerable: false, configurable: false
    });
    var initIfaces = Array.isArray(cfgInit.interfaces) ? cfgInit.interfaces : [];
    for (var i = 0; i < initIfaces.length; i++) {
      state.interfaces.push(_createInterfaceObject(initIfaces[i]));
    }
    state.interfacesFrozen = Object.freeze(state.interfaces.slice());
    return cfg;
  }

  function _findConfigurationByValue(fake, value) {
    for (var i = 0; i < fake.configs.length; i++) {
      if (fake.configs[i]._zwUsbCfg.value === value) return fake.configs[i];
    }
    return null;
  }

  function _findInterfaceByNumber(cfgState, number) {
    for (var i = 0; i < cfgState.interfaces.length; i++) {
      if (cfgState.interfaces[i]._zwUsbIface.number === number) return cfgState.interfaces[i];
    }
    return null;
  }

  function _findAlternateBySetting(iface, setting) {
    var list = iface._zwUsbIface.alternates;
    for (var i = 0; i < list.length; i++) {
      if (list[i]._zwUsbAlt.setting === setting) return list[i];
    }
    return null;
  }

  function _resetClaimsAndAlternates(fake) {
    for (var i = 0; i < fake.configs.length; i++) {
      var ifaces = fake.configs[i]._zwUsbCfg.interfaces;
      for (var j = 0; j < ifaces.length; j++) {
        var iface = ifaces[j];
        iface._zwUsbIface.claimed = false;
        var alt0 = null;
        for (var k = 0; k < iface._zwUsbIface.alternates.length; k++) {
          if (iface._zwUsbIface.alternates[k]._zwUsbAlt.setting === 0) {
            alt0 = iface._zwUsbIface.alternates[k];
            break;
          }
        }
        iface._zwUsbIface.active = alt0 || iface._zwUsbIface.alternates[0] || null;
      }
    }
  }

  function _createDeviceObject(usb, init) {
    var dev = Object.create(USBDevice.prototype);
    var fake = {
      device: dev,
      usb: usb,
      configs: [],
      activeConfig: null,
      disconnected: false,
      opened: false,
      busy: false,
      failOps: {},
      stallOps: {},
      ifaceBusy: {},
      ifacePendingCount: 0,
      nextTransferStatus: null,
      pendingStall: [],
      fakeDevice: null,
      info: {
        usbVersionMajor: _toOctet(init.usbVersionMajor),
        usbVersionMinor: _toOctet(init.usbVersionMinor),
        usbVersionSubminor: _toOctet(init.usbVersionSubminor),
        deviceClass: _toOctet(init.deviceClass),
        deviceSubclass: _toOctet(init.deviceSubclass),
        deviceProtocol: _toOctet(init.deviceProtocol),
        vendorId: _toUShort(init.vendorId),
        productId: _toUShort(init.productId),
        deviceVersionMajor: _toOctet(init.deviceVersionMajor),
        deviceVersionMinor: _toOctet(init.deviceVersionMinor),
        deviceVersionSubminor: _toOctet(init.deviceVersionSubminor),
        manufacturerName: _toNullableString(init.manufacturerName),
        productName: _toNullableString(init.productName),
        serialNumber: _toNullableString(init.serialNumber)
      }
    };
    Object.defineProperty(dev, '_zwUsbState', {
      value: fake, writable: false, enumerable: false, configurable: false
    });
    var initConfigs = Array.isArray(init.configurations) ? init.configurations : [];
    for (var i = 0; i < initConfigs.length; i++) {
      fake.configs.push(_createConfigurationObject(dev, initConfigs[i]));
    }
    fake.configsFrozen = Object.freeze(fake.configs.slice());
    var activeValue = _toOctet(init.activeConfigurationValue);
    if (activeValue !== 0) {
      for (var j = 0; j < fake.configs.length; j++) {
        if (fake.configs[j]._zwUsbCfg.value === activeValue) {
          fake.activeConfig = fake.configs[j];
          break;
        }
      }
    }
    var fakeDevice = {
      onclose: null,
      setNextTransferStatus: function setNextTransferStatus(status) {
        fake.nextTransferStatus = String(status);
      },
      failNextOperation: function failNextOperation(operation) {
        var key = String(operation);
        fake.failOps[key] = (fake.failOps[key] || 0) + 1;
      },
      stallNextOperation: function stallNextOperation(operation) {
        var key = String(operation);
        fake.stallOps[key] = (fake.stallOps[key] || 0) + 1;
      },
      disconnect: function disconnect() {
        _disconnectDevice(fake);
      }
    };
    fake.fakeDevice = fakeDevice;
    fake._zwUsbContainerDevice = dev;
    fakeDevice._zwUsbContainerDevice = dev;
    return { dev: dev, fake: fake, fakeDevice: fakeDevice };
  }

  function _dispatchUsbEvent(usb, type, device) {
    var ev = new USBConnectionEvent(type, { device: device });
    var h = usb['_zwOn_' + type];
    if (typeof h === 'function') {
      try { h.call(usb, ev); } catch (_e1) {}
    }
    if (typeof usb.dispatchEvent === 'function') {
      try { usb.dispatchEvent(ev); } catch (_e2) {}
    }
  }

  function _disconnectDevice(fake) {
    if (fake.disconnected) return;
    fake.disconnected = true;
    fake.opened = false;
    fake.busy = false;
    fake.ifaceBusy = {};
    fake.ifacePendingCount = 0;
    fake.nextTransferStatus = null;
    _resetClaimsAndAlternates(fake);
    var devices = fake.usb._zwUsbState.devices;
    var idx = devices.indexOf(fake.device);
    if (idx >= 0) devices.splice(idx, 1);
    var pending = fake.pendingStall.splice(0);
    for (var i = 0; i < pending.length; i++) {
      try { pending[i](_domErr('The device was disconnected.', 'NotFoundError')); } catch (_e1) {}
    }
    _dispatchUsbEvent(fake.usb, 'disconnect', fake.device);
    if (typeof fake.fakeDevice.onclose === 'function') {
      try { fake.fakeDevice.onclose(); } catch (_e2) {}
    }
  }

  function _consumeFail(fake, operation) {
    if ((fake.failOps[operation] || 0) > 0) {
      fake.failOps[operation]--;
      return operation === 'open' ? 'SecurityError' : 'NetworkError';
    }
    return null;
  }

  function _consumeStall(fake, operation) {
    if ((fake.stallOps[operation] || 0) > 0) {
      fake.stallOps[operation]--;
      return true;
    }
    return false;
  }

  function _consumeTransferStatus(fake) {
    var st = fake.nextTransferStatus;
    fake.nextTransferStatus = null;
    return st;
  }

  function _checkEndpointNumber(n) {
    if (n > 15) throw _domErr('The endpoint number ' + n + ' is out of range.', 'IndexSizeError');
  }

  function _findEndpointInClaimed(dev, endpointNumber, direction) {
    var fake = dev._zwUsbState;
    if (!fake.activeConfig) return null;
    var ifaces = fake.activeConfig._zwUsbCfg.interfaces;
    for (var i = 0; i < ifaces.length; i++) {
      var iface = ifaces[i];
      if (!iface._zwUsbIface.claimed) continue;
      var alt = iface._zwUsbIface.active;
      if (!alt) continue;
      var eps = alt._zwUsbAlt.endpoints;
      for (var j = 0; j < eps.length; j++) {
        if (eps[j]._zwUsbEp.endpointNumber === endpointNumber &&
            eps[j]._zwUsbEp.direction === direction) {
          return eps[j];
        }
      }
    }
    return null;
  }

  function _findAnyOutEndpoint(dev, endpointNumber) {
    var fake = dev._zwUsbState;
    if (!fake.activeConfig) return null;
    var ifaces = fake.activeConfig._zwUsbCfg.interfaces;
    for (var i = 0; i < ifaces.length; i++) {
      var alt = ifaces[i]._zwUsbIface.active;
      if (!alt) continue;
      var eps = alt._zwUsbAlt.endpoints;
      for (var j = 0; j < eps.length; j++) {
        if (eps[j]._zwUsbEp.endpointNumber === endpointNumber &&
            eps[j]._zwUsbEp.direction === 'out') {
          return eps[j];
        }
      }
    }
    return null;
  }

  function _parseControlSetup(setup) {
    if (setup === null || typeof setup !== 'object') {
      throw new TypeError("Failed to execute 'controlTransfer' on 'USBDevice': The provided value is not of type 'USBControlTransferParameters'.");
    }
    var requestType = setup.requestType;
    var recipient = setup.recipient;
    var request = setup.request;
    var value = setup.value;
    var index = setup.index;
    if (requestType === undefined) throw new TypeError("Required member requestType is undefined.");
    if (recipient === undefined) throw new TypeError("Required member recipient is undefined.");
    if (request === undefined) throw new TypeError("Required member request is undefined.");
    if (value === undefined) throw new TypeError("Required member value is undefined.");
    if (index === undefined) throw new TypeError("Required member index is undefined.");
    return {
      requestType: _enumValue(requestType, _REQUEST_TYPE, 'USBRequestType'),
      recipient: _enumValue(recipient, _RECIPIENT, 'USBRecipient'),
      request: _toOctet(request),
      value: _toUShort(value),
      index: _toUShort(index)
    };
  }

  function _controlSetupError(fake, setup) {
    if (setup.recipient === 'device' || setup.recipient === 'other') return null;
    if (!fake.activeConfig) return 'InvalidStateError';
    if (setup.recipient === 'interface') {
      var ifno = setup.index & 0xff;
      var iface = _findInterfaceByNumber(fake.activeConfig._zwUsbCfg, ifno);
      if (!iface) return 'NotFoundError';
      if (!iface._zwUsbIface.claimed) return 'InvalidStateError';
      return null;
    }
    // endpoint recipient: low byte of index is the endpoint address.
    var addr = setup.index & 0xff;
    var epNum = addr & 0x0f;
    var dir = (addr & 0x80) ? 'in' : 'out';
    var ep = _findEndpointInClaimed(fake.device, epNum, dir);
    if (!ep) return 'NotFoundError';
    return null;
  }

  function _makeControlInData(length, setup) {
    var buf = new ArrayBuffer(length);
    var bytes = new Uint8Array(buf);
    // Test API layout (read big-endian by DataView#getUint16): length, request,
    // value, index.
    if (length > 0) bytes[0] = (length >> 8) & 0xff;
    if (length > 1) bytes[1] = length & 0xff;
    if (length > 2) bytes[2] = setup.request & 0xff;
    if (length > 3) bytes[3] = (setup.value >> 8) & 0xff;
    if (length > 4) bytes[4] = setup.value & 0xff;
    if (length > 5) bytes[5] = (setup.index >> 8) & 0xff;
    if (length > 6) bytes[6] = setup.index & 0xff;
    return new DataView(buf);
  }

  function _makePatternData(length) {
    var buf = new ArrayBuffer(length);
    var bytes = new Uint8Array(buf);
    for (var i = 0; i < length; i++) bytes[i] = i & 0xff;
    return new DataView(buf);
  }

  function _stateGuard(fake) {
    if (fake.disconnected) return _domErr('The device was disconnected.', 'NotFoundError');
    if (fake.busy) return _domErr('An operation is already in progress.', 'InvalidStateError');
    return null;
  }

  function _deviceStateGuard(fake) {
    if (fake.disconnected) return _domErr('The device was disconnected.', 'NotFoundError');
    if (fake.busy || fake.ifacePendingCount > 0) {
      return _domErr('An operation is already in progress.', 'InvalidStateError');
    }
    return null;
  }

  function _ifaceOpGuard(fake, number) {
    if (fake.disconnected) return _domErr('The device was disconnected.', 'NotFoundError');
    if (fake.busy || fake.ifaceBusy[number]) {
      return _domErr('An operation is already in progress.', 'InvalidStateError');
    }
    return null;
  }

  // ===== USBDevice members =====

  _defGetter(USBDevice.prototype, 'usbVersionMajor', function () {
    if (!this || !this._zwUsbState) throw new TypeError('Illegal invocation');
    return this._zwUsbState.info.usbVersionMajor;
  });
  _defGetter(USBDevice.prototype, 'usbVersionMinor', function () {
    if (!this || !this._zwUsbState) throw new TypeError('Illegal invocation');
    return this._zwUsbState.info.usbVersionMinor;
  });
  _defGetter(USBDevice.prototype, 'usbVersionSubminor', function () {
    if (!this || !this._zwUsbState) throw new TypeError('Illegal invocation');
    return this._zwUsbState.info.usbVersionSubminor;
  });
  _defGetter(USBDevice.prototype, 'deviceClass', function () {
    if (!this || !this._zwUsbState) throw new TypeError('Illegal invocation');
    return this._zwUsbState.info.deviceClass;
  });
  _defGetter(USBDevice.prototype, 'deviceSubclass', function () {
    if (!this || !this._zwUsbState) throw new TypeError('Illegal invocation');
    return this._zwUsbState.info.deviceSubclass;
  });
  _defGetter(USBDevice.prototype, 'deviceProtocol', function () {
    if (!this || !this._zwUsbState) throw new TypeError('Illegal invocation');
    return this._zwUsbState.info.deviceProtocol;
  });
  _defGetter(USBDevice.prototype, 'vendorId', function () {
    if (!this || !this._zwUsbState) throw new TypeError('Illegal invocation');
    return this._zwUsbState.info.vendorId;
  });
  _defGetter(USBDevice.prototype, 'productId', function () {
    if (!this || !this._zwUsbState) throw new TypeError('Illegal invocation');
    return this._zwUsbState.info.productId;
  });
  _defGetter(USBDevice.prototype, 'deviceVersionMajor', function () {
    if (!this || !this._zwUsbState) throw new TypeError('Illegal invocation');
    return this._zwUsbState.info.deviceVersionMajor;
  });
  _defGetter(USBDevice.prototype, 'deviceVersionMinor', function () {
    if (!this || !this._zwUsbState) throw new TypeError('Illegal invocation');
    return this._zwUsbState.info.deviceVersionMinor;
  });
  _defGetter(USBDevice.prototype, 'deviceVersionSubminor', function () {
    if (!this || !this._zwUsbState) throw new TypeError('Illegal invocation');
    return this._zwUsbState.info.deviceVersionSubminor;
  });
  _defGetter(USBDevice.prototype, 'manufacturerName', function () {
    if (!this || !this._zwUsbState) throw new TypeError('Illegal invocation');
    return this._zwUsbState.info.manufacturerName;
  });
  _defGetter(USBDevice.prototype, 'productName', function () {
    if (!this || !this._zwUsbState) throw new TypeError('Illegal invocation');
    return this._zwUsbState.info.productName;
  });
  _defGetter(USBDevice.prototype, 'serialNumber', function () {
    if (!this || !this._zwUsbState) throw new TypeError('Illegal invocation');
    return this._zwUsbState.info.serialNumber;
  });
  _defGetter(USBDevice.prototype, 'configuration', function () {
    if (!this || !this._zwUsbState) throw new TypeError('Illegal invocation');
    return this._zwUsbState.activeConfig;
  });
  _defGetter(USBDevice.prototype, 'configurations', function () {
    if (!this || !this._zwUsbState) throw new TypeError('Illegal invocation');
    return this._zwUsbState.configsFrozen;
  });
  _defGetter(USBDevice.prototype, 'opened', function () {
    if (!this || !this._zwUsbState) throw new TypeError('Illegal invocation');
    return this._zwUsbState.opened;
  });

  _defMethod(USBDevice.prototype, 'open', function open() {
    var dev = this;
    return new Promise(function (resolve, reject) {
      try {
        if (!dev || !(dev instanceof USBDevice) || !dev._zwUsbState) {
          reject(new TypeError('Illegal invocation')); return;
        }
        var fake = dev._zwUsbState;
        var err = _deviceStateGuard(fake);
        if (err) { reject(err); return; }
        if (_consumeStall(fake, 'open')) {
          fake.busy = true;
          fake.pendingStall.push(function (e) { fake.busy = false; reject(e); });
          return;
        }
        var failErr = _consumeFail(fake, 'open');
        if (failErr) {
          fake.busy = true;
          queueMicrotask(function () { fake.busy = false; reject(_domErr('Failed to open the device.', failErr)); });
          return;
        }
        if (fake.opened) { resolve(undefined); return; }
        fake.busy = true;
        queueMicrotask(function () {
          fake.busy = false;
          if (!fake.disconnected) fake.opened = true;
          resolve(undefined);
        });
      } catch (e) { reject(e); }
    });
  }, 0);

  _defMethod(USBDevice.prototype, 'close', function close() {
    var dev = this;
    return new Promise(function (resolve, reject) {
      try {
        if (!dev || !(dev instanceof USBDevice) || !dev._zwUsbState) {
          reject(new TypeError('Illegal invocation')); return;
        }
        var fake = dev._zwUsbState;
        var err = _deviceStateGuard(fake);
        if (err) { reject(err); return; }
        var failErr = _consumeFail(fake, 'close');
        if (failErr) {
          fake.busy = true;
          queueMicrotask(function () { fake.busy = false; reject(_domErr('Failed to close the device.', failErr)); });
          return;
        }
        if (!fake.opened) { resolve(undefined); return; }
        fake.busy = true;
        queueMicrotask(function () {
          fake.opened = false;
          _resetClaimsAndAlternates(fake);
          fake.busy = false;
          resolve(undefined);
        });
      } catch (e) { reject(e); }
    });
  }, 0);

  _defMethod(USBDevice.prototype, 'forget', function forget() {
    var dev = this;
    return new Promise(function (resolve, reject) {
      try {
        if (!dev || !(dev instanceof USBDevice) || !dev._zwUsbState) {
          reject(new TypeError('Illegal invocation')); return;
        }
        var fake = dev._zwUsbState;
        var err = _deviceStateGuard(fake);
        if (err) { reject(err); return; }
        var failErr = _consumeFail(fake, 'forget');
        if (failErr) {
          fake.busy = true;
          queueMicrotask(function () { fake.busy = false; reject(_domErr('Failed to forget the device.', failErr)); });
          return;
        }
        fake.busy = true;
        queueMicrotask(function () { fake.busy = false; resolve(undefined); });
      } catch (e) { reject(e); }
    });
  }, 0);

  _defMethod(USBDevice.prototype, 'selectConfiguration', function selectConfiguration(configurationValue) {
    var dev = this;
    var argc = arguments.length;
    return new Promise(function (resolve, reject) {
      try {
        if (!dev || !(dev instanceof USBDevice) || !dev._zwUsbState) {
          reject(new TypeError('Illegal invocation')); return;
        }
        if (argc < 1) {
          reject(new TypeError("Failed to execute 'selectConfiguration' on 'USBDevice': 1 argument required, but only 0 present."));
          return;
        }
        var fake = dev._zwUsbState;
        var err = _deviceStateGuard(fake);
        if (err) { reject(err); return; }
        if (!fake.opened) { reject(_domErr('The device is not opened.', 'InvalidStateError')); return; }
        var value = _toOctet(configurationValue);
        var cfg = _findConfigurationByValue(fake, value);
        if (!cfg) { reject(_domErr('The configuration value ' + value + ' is not valid.', 'NotFoundError')); return; }
        var failErr = _consumeFail(fake, 'selectConfiguration');
        if (failErr) {
          fake.busy = true;
          queueMicrotask(function () { fake.busy = false; reject(_domErr('Failed to select configuration.', failErr)); });
          return;
        }
        fake.busy = true;
        queueMicrotask(function () {
          fake.activeConfig = cfg;
          _resetClaimsAndAlternates(fake);
          fake.busy = false;
          resolve(undefined);
        });
      } catch (e) { reject(e); }
    });
  }, 1);

  _defMethod(USBDevice.prototype, 'claimInterface', function claimInterface(interfaceNumber) {
    var dev = this;
    var argc = arguments.length;
    return new Promise(function (resolve, reject) {
      try {
        if (!dev || !(dev instanceof USBDevice) || !dev._zwUsbState) {
          reject(new TypeError('Illegal invocation')); return;
        }
        if (argc < 1) {
          reject(new TypeError("Failed to execute 'claimInterface' on 'USBDevice': 1 argument required, but only 0 present."));
          return;
        }
        var fake = dev._zwUsbState;
        var number = _toOctet(interfaceNumber);
        var err = _ifaceOpGuard(fake, number);
        if (err) { reject(err); return; }
        if (!fake.opened) { reject(_domErr('The device is not opened.', 'InvalidStateError')); return; }
        if (!fake.activeConfig) { reject(_domErr('The device is not configured.', 'InvalidStateError')); return; }
        var iface = _findInterfaceByNumber(fake.activeConfig._zwUsbCfg, number);
        if (!iface) { reject(_domErr('The interface ' + number + ' does not exist.', 'NotFoundError')); return; }
        var alts = iface._zwUsbIface.alternates;
        for (var i = 0; i < alts.length; i++) {
          if (_PROTECTED_INTERFACE_CLASSES[alts[i]._zwUsbAlt.interfaceClass]) {
            reject(_domErr('The interface class is protected.', 'SecurityError'));
            return;
          }
        }
        var failErr = _consumeFail(fake, 'claimInterface');
        if (failErr) {
          fake.ifaceBusy[number] = true;
          fake.ifacePendingCount++;
          queueMicrotask(function () {
            if (fake.ifaceBusy[number]) { delete fake.ifaceBusy[number]; fake.ifacePendingCount--; }
            reject(_domErr('Failed to claim interface.', failErr));
          });
          return;
        }
        fake.ifaceBusy[number] = true;
        fake.ifacePendingCount++;
        queueMicrotask(function () {
          if (fake.ifaceBusy[number]) { delete fake.ifaceBusy[number]; fake.ifacePendingCount--; }
          if (fake.disconnected) { reject(_domErr('The device was disconnected.', 'NotFoundError')); return; }
          iface._zwUsbIface.claimed = true;
          resolve(undefined);
        });
      } catch (e) { reject(e); }
    });
  }, 1);

  _defMethod(USBDevice.prototype, 'releaseInterface', function releaseInterface(interfaceNumber) {
    var dev = this;
    var argc = arguments.length;
    return new Promise(function (resolve, reject) {
      try {
        if (!dev || !(dev instanceof USBDevice) || !dev._zwUsbState) {
          reject(new TypeError('Illegal invocation')); return;
        }
        if (argc < 1) {
          reject(new TypeError("Failed to execute 'releaseInterface' on 'USBDevice': 1 argument required, but only 0 present."));
          return;
        }
        var fake = dev._zwUsbState;
        var number = _toOctet(interfaceNumber);
        var err = _ifaceOpGuard(fake, number);
        if (err) { reject(err); return; }
        if (!fake.opened) { reject(_domErr('The device is not opened.', 'InvalidStateError')); return; }
        if (!fake.activeConfig) { reject(_domErr('The device is not configured.', 'InvalidStateError')); return; }
        var iface = _findInterfaceByNumber(fake.activeConfig._zwUsbCfg, number);
        if (!iface) { reject(_domErr('The interface ' + number + ' does not exist.', 'NotFoundError')); return; }
        var failErr = _consumeFail(fake, 'releaseInterface');
        if (failErr) {
          fake.ifaceBusy[number] = true;
          fake.ifacePendingCount++;
          queueMicrotask(function () {
            if (fake.ifaceBusy[number]) { delete fake.ifaceBusy[number]; fake.ifacePendingCount--; }
            reject(_domErr('Failed to release interface.', failErr));
          });
          return;
        }
        fake.ifaceBusy[number] = true;
        fake.ifacePendingCount++;
        queueMicrotask(function () {
          if (fake.ifaceBusy[number]) { delete fake.ifaceBusy[number]; fake.ifacePendingCount--; }
          if (fake.disconnected) { reject(_domErr('The device was disconnected.', 'NotFoundError')); return; }
          iface._zwUsbIface.claimed = false;
          resolve(undefined);
        });
      } catch (e) { reject(e); }
    });
  }, 1);

  _defMethod(USBDevice.prototype, 'selectAlternateInterface', function selectAlternateInterface(interfaceNumber, alternateSetting) {
    var dev = this;
    var argc = arguments.length;
    return new Promise(function (resolve, reject) {
      try {
        if (!dev || !(dev instanceof USBDevice) || !dev._zwUsbState) {
          reject(new TypeError('Illegal invocation')); return;
        }
        if (argc < 2) {
          reject(new TypeError("Failed to execute 'selectAlternateInterface' on 'USBDevice': 2 arguments required, but only " + argc + " present."));
          return;
        }
        var fake = dev._zwUsbState;
        var number = _toOctet(interfaceNumber);
        var setting = _toOctet(alternateSetting);
        var err = _ifaceOpGuard(fake, number);
        if (err) { reject(err); return; }
        if (!fake.opened) { reject(_domErr('The device is not opened.', 'InvalidStateError')); return; }
        if (!fake.activeConfig) { reject(_domErr('The device is not configured.', 'InvalidStateError')); return; }
        var iface = _findInterfaceByNumber(fake.activeConfig._zwUsbCfg, number);
        if (!iface) { reject(_domErr('The interface ' + number + ' does not exist.', 'NotFoundError')); return; }
        if (!iface._zwUsbIface.claimed) {
          reject(_domErr('The interface ' + number + ' is not claimed.', 'InvalidStateError'));
          return;
        }
        var alt = _findAlternateBySetting(iface, setting);
        if (!alt) { reject(_domErr('The alternate setting ' + setting + ' does not exist.', 'NotFoundError')); return; }
        var failErr = _consumeFail(fake, 'selectAlternateInterface');
        if (failErr) {
          fake.ifaceBusy[number] = true;
          fake.ifacePendingCount++;
          queueMicrotask(function () {
            if (fake.ifaceBusy[number]) { delete fake.ifaceBusy[number]; fake.ifacePendingCount--; }
            reject(_domErr('Failed to select alternate interface.', failErr));
          });
          return;
        }
        fake.ifaceBusy[number] = true;
        fake.ifacePendingCount++;
        queueMicrotask(function () {
          if (fake.ifaceBusy[number]) { delete fake.ifaceBusy[number]; fake.ifacePendingCount--; }
          if (fake.disconnected) { reject(_domErr('The device was disconnected.', 'NotFoundError')); return; }
          iface._zwUsbIface.active = alt;
          resolve(undefined);
        });
      } catch (e) { reject(e); }
    });
  }, 2);

  _defMethod(USBDevice.prototype, 'reset', function reset() {
    var dev = this;
    return new Promise(function (resolve, reject) {
      try {
        if (!dev || !(dev instanceof USBDevice) || !dev._zwUsbState) {
          reject(new TypeError('Illegal invocation')); return;
        }
        var fake = dev._zwUsbState;
        var err = _deviceStateGuard(fake);
        if (err) { reject(err); return; }
        if (!fake.opened) { reject(_domErr('The device is not opened.', 'InvalidStateError')); return; }
        var failErr = _consumeFail(fake, 'reset');
        if (failErr) {
          fake.busy = true;
          queueMicrotask(function () { fake.busy = false; reject(_domErr('Failed to reset the device.', failErr)); });
          return;
        }
        fake.busy = true;
        queueMicrotask(function () { fake.busy = false; resolve(undefined); });
      } catch (e) { reject(e); }
    });
  }, 0);

  _defMethod(USBDevice.prototype, 'clearHalt', function clearHalt(direction, endpointNumber) {
    var dev = this;
    var argc = arguments.length;
    return new Promise(function (resolve, reject) {
      try {
        if (!dev || !(dev instanceof USBDevice) || !dev._zwUsbState) {
          reject(new TypeError('Illegal invocation')); return;
        }
        if (argc < 2) {
          reject(new TypeError("Failed to execute 'clearHalt' on 'USBDevice': 2 arguments required, but only " + argc + " present."));
          return;
        }
        var dir = _enumValue(direction, _DIRECTION, 'clearHalt');
        var number = _toOctet(endpointNumber);
        var fake = dev._zwUsbState;
        var err = _stateGuard(fake);
        if (err) { reject(err); return; }
        if (!fake.opened) { reject(_domErr('The device is not opened.', 'InvalidStateError')); return; }
        if (!fake.activeConfig) { reject(_domErr('The device is not configured.', 'InvalidStateError')); return; }
        var ep = _findEndpointInClaimed(dev, number, dir);
        if (!ep) { reject(_domErr('The endpoint does not exist or its interface is not claimed.', 'NotFoundError')); return; }
        var failErr = _consumeFail(fake, 'clearHalt');
        if (failErr) {
          queueMicrotask(function () { reject(_domErr('Failed to clear halt.', failErr)); });
          return;
        }
        queueMicrotask(function () { resolve(undefined); });
      } catch (e) { reject(e); }
    });
  }, 2);

  function _applyTransferOutcome(fake, buildResult, resolve, reject) {
    var st = _consumeTransferStatus(fake);
    if (st === 'stall' || st === 'babble') {
      resolve(buildResult(st));
      return;
    }
    if (st && _TRANSFER_ERRORS[st]) {
      reject(_domErr('A transfer error occurred.', _TRANSFER_ERRORS[st]));
      return;
    }
    resolve(buildResult('ok'));
  }

  _defMethod(USBDevice.prototype, 'controlTransferIn', function controlTransferIn(setup, length) {
    var dev = this;
    var argc = arguments.length;
    return new Promise(function (resolve, reject) {
      try {
        if (!dev || !(dev instanceof USBDevice) || !dev._zwUsbState) {
          reject(new TypeError('Illegal invocation')); return;
        }
        if (argc < 2) {
          reject(new TypeError("Failed to execute 'controlTransferIn' on 'USBDevice': 2 arguments required, but only " + argc + " present."));
          return;
        }
        var parsed = _parseControlSetup(setup);
        var len = _toUShort(length);
        var fake = dev._zwUsbState;
        var err = _stateGuard(fake);
        if (err) { reject(err); return; }
        if (!fake.opened) { reject(_domErr('The device is not opened.', 'InvalidStateError')); return; }
        var scopeErr = _controlSetupError(fake, parsed);
        if (scopeErr) { reject(_domErr('Invalid control transfer target.', scopeErr)); return; }
        if (parsed.recipient === 'interface') {
          if (fake.ifaceBusy[parsed.index & 0xff]) {
            reject(_domErr('An operation is already in progress.', 'InvalidStateError'));
            return;
          }
        } else if (parsed.recipient === 'endpoint' && fake.ifacePendingCount > 0) {
          reject(_domErr('An operation is already in progress.', 'InvalidStateError'));
          return;
        }
        _applyTransferOutcome(fake, function (status) {
          var dv = null;
          if (status === 'ok') dv = _makeControlInData(len, parsed);
          return new USBInTransferResult(status, dv);
        }, resolve, reject);
      } catch (e) { reject(e); }
    });
  }, 2);

  _defMethod(USBDevice.prototype, 'controlTransferOut', function controlTransferOut(setup, data) {
    var dev = this;
    var argc = arguments.length;
    return new Promise(function (resolve, reject) {
      try {
        if (!dev || !(dev instanceof USBDevice) || !dev._zwUsbState) {
          reject(new TypeError('Illegal invocation')); return;
        }
        if (argc < 1) {
          reject(new TypeError("Failed to execute 'controlTransferOut' on 'USBDevice': 1 argument required, but only 0 present."));
          return;
        }
        var parsed = _parseControlSetup(setup);
        var dataLen = (argc > 1) ? _bufferSourceLength(data) : 0;
        var fake = dev._zwUsbState;
        var err = _stateGuard(fake);
        if (err) { reject(err); return; }
        if (!fake.opened) { reject(_domErr('The device is not opened.', 'InvalidStateError')); return; }
        if (dataLen > _MAX_TRANSFER_SIZE) {
          reject(_domErr('The transfer length exceeds the maximum size.', 'DataError'));
          return;
        }
        var scopeErr = _controlSetupError(fake, parsed);
        if (scopeErr) { reject(_domErr('Invalid control transfer target.', scopeErr)); return; }
        if (parsed.recipient === 'interface') {
          if (fake.ifaceBusy[parsed.index & 0xff]) {
            reject(_domErr('An operation is already in progress.', 'InvalidStateError'));
            return;
          }
        } else if (parsed.recipient === 'endpoint' && fake.ifacePendingCount > 0) {
          reject(_domErr('An operation is already in progress.', 'InvalidStateError'));
          return;
        }
        _applyTransferOutcome(fake, function (status) {
          return new USBOutTransferResult(status, status === 'ok' ? dataLen : 0);
        }, resolve, reject);
      } catch (e) { reject(e); }
    });
  }, 1);

  _defMethod(USBDevice.prototype, 'transferIn', function transferIn(endpointNumber, length) {
    var dev = this;
    var argc = arguments.length;
    return new Promise(function (resolve, reject) {
      try {
        if (!dev || !(dev instanceof USBDevice) || !dev._zwUsbState) {
          reject(new TypeError('Illegal invocation')); return;
        }
        if (argc < 2) {
          reject(new TypeError("Failed to execute 'transferIn' on 'USBDevice': 2 arguments required, but only " + argc + " present."));
          return;
        }
        var number = _toOctet(endpointNumber);
        var len = _toULong(length);
        var fake = dev._zwUsbState;
        var err = _stateGuard(fake);
        if (err) { reject(err); return; }
        if (!fake.opened) { reject(_domErr('The device is not opened.', 'InvalidStateError')); return; }
        if (!fake.activeConfig) { reject(_domErr('The device is not configured.', 'InvalidStateError')); return; }
        _checkEndpointNumber(number);
        if (len > _MAX_TRANSFER_SIZE) {
          reject(_domErr('The transfer length exceeds the maximum size.', 'DataError'));
          return;
        }
        var ep = _findEndpointInClaimed(dev, number, 'in');
        if (!ep) { reject(_domErr('The endpoint does not exist or its interface is not claimed.', 'NotFoundError')); return; }
        _applyTransferOutcome(fake, function (status) {
          var dv = (status === 'ok') ? _makePatternData(len) : null;
          return new USBInTransferResult(status, dv);
        }, resolve, reject);
      } catch (e) { reject(e); }
    });
  }, 2);

  _defMethod(USBDevice.prototype, 'transferOut', function transferOut(endpointNumber, data) {
    var dev = this;
    var argc = arguments.length;
    return new Promise(function (resolve, reject) {
      try {
        if (!dev || !(dev instanceof USBDevice) || !dev._zwUsbState) {
          reject(new TypeError('Illegal invocation')); return;
        }
        if (argc < 2) {
          reject(new TypeError("Failed to execute 'transferOut' on 'USBDevice': 2 arguments required, but only " + argc + " present."));
          return;
        }
        var number = _toOctet(endpointNumber);
        var dataLen = _bufferSourceLength(data);
        var fake = dev._zwUsbState;
        var err = _stateGuard(fake);
        if (err) { reject(err); return; }
        if (!fake.opened) { reject(_domErr('The device is not opened.', 'InvalidStateError')); return; }
        if (!fake.activeConfig) { reject(_domErr('The device is not configured.', 'InvalidStateError')); return; }
        _checkEndpointNumber(number);
        if (dataLen > _MAX_TRANSFER_SIZE) {
          reject(_domErr('The transfer length exceeds the maximum size.', 'DataError'));
          return;
        }
        var ep = _findEndpointInClaimed(dev, number, 'out');
        if (!ep) { reject(_domErr('The endpoint does not exist or its interface is not claimed.', 'NotFoundError')); return; }
        _applyTransferOutcome(fake, function (status) {
          return new USBOutTransferResult(status, status === 'ok' ? dataLen : 0);
        }, resolve, reject);
      } catch (e) { reject(e); }
    });
  }, 2);

  _defMethod(USBDevice.prototype, 'isochronousTransferIn', function isochronousTransferIn(endpointNumber, packetLengths) {
    var dev = this;
    var argc = arguments.length;
    return new Promise(function (resolve, reject) {
      try {
        if (!dev || !(dev instanceof USBDevice) || !dev._zwUsbState) {
          reject(new TypeError('Illegal invocation')); return;
        }
        if (argc < 2) {
          reject(new TypeError("Failed to execute 'isochronousTransferIn' on 'USBDevice': 2 arguments required, but only " + argc + " present."));
          return;
        }
        var number = _toOctet(endpointNumber);
        var rawLengths = _toSequence(packetLengths, 'isochronousTransferIn');
        var lengths = [];
        var total = 0;
        for (var i = 0; i < rawLengths.length; i++) {
          var l = _toULong(rawLengths[i]);
          lengths.push(l);
          total += l;
          if (total > _MAX_TRANSFER_SIZE) {
            reject(_domErr('The total transfer length exceeds the maximum size.', 'DataError'));
            return;
          }
        }
        var fake = dev._zwUsbState;
        var err = _stateGuard(fake);
        if (err) { reject(err); return; }
        if (!fake.opened) { reject(_domErr('The device is not opened.', 'InvalidStateError')); return; }
        if (!fake.activeConfig) { reject(_domErr('The device is not configured.', 'InvalidStateError')); return; }
        _checkEndpointNumber(number);
        var ep = _findEndpointInClaimed(dev, number, 'in');
        if (!ep) { reject(_domErr('The endpoint does not exist or its interface is not claimed.', 'NotFoundError')); return; }
        _applyTransferOutcome(fake, function (status) {
          if (status !== 'ok') return new USBIsochronousInTransferResult([], null);
          var buffer = new ArrayBuffer(total);
          var bytes = new Uint8Array(buffer);
          var packets = [];
          var offset = 0;
          for (var p = 0; p < lengths.length; p++) {
            var plen = lengths[p];
            var view = new DataView(buffer, offset, plen);
            for (var j = 0; j < plen; j++) bytes[offset + j] = j & 0xff;
            packets.push(new USBIsochronousInTransferPacket('ok', view));
            offset += plen;
          }
          return new USBIsochronousInTransferResult(packets, new DataView(buffer));
        }, resolve, reject);
      } catch (e) { reject(e); }
    });
  }, 2);

  _defMethod(USBDevice.prototype, 'isochronousTransferOut', function isochronousTransferOut(endpointNumber, data, packetLengths) {
    var dev = this;
    var argc = arguments.length;
    return new Promise(function (resolve, reject) {
      try {
        if (!dev || !(dev instanceof USBDevice) || !dev._zwUsbState) {
          reject(new TypeError('Illegal invocation')); return;
        }
        if (argc < 3) {
          reject(new TypeError("Failed to execute 'isochronousTransferOut' on 'USBDevice': 3 arguments required, but only " + argc + " present."));
          return;
        }
        var number = _toOctet(endpointNumber);
        var dataLen = _bufferSourceLength(data);
        var rawLengths = _toSequence(packetLengths, 'isochronousTransferOut');
        var lengths = [];
        var total = 0;
        for (var i = 0; i < rawLengths.length; i++) {
          var l = _toULong(rawLengths[i]);
          lengths.push(l);
          total += l;
          if (total > _MAX_TRANSFER_SIZE) {
            reject(_domErr('The total transfer length exceeds the maximum size.', 'DataError'));
            return;
          }
        }
        if (total !== dataLen) {
          reject(_domErr('The length of the data does not match the sum of packet lengths.', 'DataError'));
          return;
        }
        var fake = dev._zwUsbState;
        var err = _stateGuard(fake);
        if (err) { reject(err); return; }
        if (!fake.opened) { reject(_domErr('The device is not opened.', 'InvalidStateError')); return; }
        if (!fake.activeConfig) { reject(_domErr('The device is not configured.', 'InvalidStateError')); return; }
        _checkEndpointNumber(number);
        var ep = _findAnyOutEndpoint(dev, number);
        if (!ep) { reject(_domErr('The endpoint does not exist.', 'NotFoundError')); return; }
        _applyTransferOutcome(fake, function (status) {
          var packets = [];
          for (var p = 0; p < lengths.length; p++) {
            packets.push(new USBIsochronousOutTransferPacket(status, status === 'ok' ? lengths[p] : 0));
          }
          return new USBIsochronousOutTransferResult(packets);
        }, resolve, reject);
      } catch (e) { reject(e); }
    });
  }, 3);

  // ===== Expose globals =====

  _expose('USB', USB);
  _expose('USBConnectionEvent', USBConnectionEvent);
  _expose('USBConfiguration', USBConfiguration);
  _expose('USBInterface', USBInterface);
  _expose('USBAlternateInterface', USBAlternateInterface);
  _expose('USBEndpoint', USBEndpoint);
  _expose('USBDevice', USBDevice);
  _expose('USBInTransferResult', USBInTransferResult);
  _expose('USBOutTransferResult', USBOutTransferResult);
  _expose('USBIsochronousInTransferPacket', USBIsochronousInTransferPacket);
  _expose('USBIsochronousOutTransferPacket', USBIsochronousOutTransferPacket);
  _expose('USBIsochronousInTransferResult', USBIsochronousInTransferResult);
  _expose('USBIsochronousOutTransferResult', USBIsochronousOutTransferResult);
  _expose('USBPermissionResult', USBPermissionResult);

  // ===== Worker context support ([Exposed=Worker] interfaces / WorkerNavigator.usb) =====

  var _WORKER_INTERFACE_NAMES = [
    'USBConnectionEvent', 'USBConfiguration', 'USBInterface', 'USBAlternateInterface',
    'USBEndpoint', 'USBDevice', 'USBInTransferResult', 'USBOutTransferResult',
    'USBIsochronousInTransferPacket', 'USBIsochronousOutTransferPacket',
    'USBIsochronousInTransferResult', 'USBIsochronousOutTransferResult',
    'USBPermissionResult'
  ];

  function _makeWorkerUsbCtor() {
    var currentET = globalThis.EventTarget || EventTargetCtor;
    var proto = Object.create(currentET && currentET.prototype ? currentET.prototype : Object.prototype);
    var names = Object.getOwnPropertyNames(USB.prototype);
    for (var i = 0; i < names.length; i++) {
      var name = names[i];
      if (name === 'requestDevice' || name === 'constructor') continue;
      var desc = Object.getOwnPropertyDescriptor(USB.prototype, name);
      if (desc) Object.defineProperty(proto, name, desc);
    }
    function WorkerUSB(brand) {
      if (brand !== _usbBrand || !(this instanceof WorkerUSB)) {
        throw new TypeError('Illegal constructor');
      }
      _initEventTarget(this);
      _initUsbState(this);
    }
    _setFnMeta(WorkerUSB, 'USB', 0);
    Object.defineProperty(proto, 'constructor', {
      value: WorkerUSB, writable: true, enumerable: false, configurable: true
    });
    if (typeof Symbol === 'function' && Symbol.toStringTag) {
      Object.defineProperty(proto, Symbol.toStringTag, {
        value: 'USB', writable: false, enumerable: false, configurable: true
      });
    }
    WorkerUSB.prototype = proto;
    if (currentET) {
      try { Object.setPrototypeOf(WorkerUSB, currentET); } catch (_e1) {}
    }
    Object.defineProperty(WorkerUSB, 'prototype', {
      value: proto, writable: false, enumerable: false, configurable: false
    });
    return WorkerUSB;
  }

  function _attachWorkerContext(wctx, WorkerNavigatorCtor) {
    if (!wctx || !wctx.navigator) return;
    if (globalThis.isSecureContext !== true) return;
    var WorkerUSB = _makeWorkerUsbCtor();
    Object.defineProperty(wctx, 'USB', {
      value: WorkerUSB, writable: true, enumerable: false, configurable: true
    });
    for (var i = 0; i < _WORKER_INTERFACE_NAMES.length; i++) {
      var name = _WORKER_INTERFACE_NAMES[i];
      if (wctx[name] === undefined && globalThis[name] !== undefined) {
        Object.defineProperty(wctx, name, {
          value: globalThis[name], writable: true, enumerable: false, configurable: true
        });
      }
    }
    if (typeof WorkerNavigatorCtor === 'function' && WorkerNavigatorCtor.prototype &&
        !Object.prototype.hasOwnProperty.call(WorkerNavigatorCtor.prototype, 'usb')) {
      var getter = function () {
        if (!(this instanceof WorkerNavigatorCtor)) throw new TypeError('Illegal invocation');
        var existing = this._zwUsb;
        if (!existing) {
          var ctor = this._zwUsbCtor;
          if (typeof ctor !== 'function') ctor = WorkerUSB;
          existing = new ctor(_usbBrand);
          Object.defineProperty(this, '_zwUsb', {
            value: existing, writable: false, enumerable: false, configurable: true
          });
        }
        return existing;
      };
      _setFnMeta(getter, 'get usb', 0);
      Object.defineProperty(WorkerNavigatorCtor.prototype, 'usb', {
        get: getter, enumerable: true, configurable: true
      });
    }
    Object.defineProperty(wctx.navigator, '_zwUsbCtor', {
      value: WorkerUSB, writable: false, enumerable: false, configurable: true
    });
    try { delete wctx.navigator.usb; } catch (_e2) {}
  }

  globalThis.__zwWebUsbInternal = {
    attachWorkerContext: _attachWorkerContext
  };

  // Post-part18 microtask relink: part18 swaps EventTarget/Event globals in a
  // queueMicrotask callback; keep interface object [[Prototype]] chains aligned.
  if (typeof queueMicrotask === 'function') {
    queueMicrotask(function () {
      var et = globalThis.EventTarget;
      if (typeof et === 'function') {
        ['USB'].forEach(function (nm) {
          var c = globalThis[nm];
          if (typeof c === 'function' && Object.getPrototypeOf(c) !== et) {
            try { Object.setPrototypeOf(c, et); } catch (_e1) {}
          }
        });
      }
      var ev = globalThis.Event;
      if (typeof ev === 'function') {
        ['USBConnectionEvent'].forEach(function (nm) {
          var c = globalThis[nm];
          if (typeof c === 'function' && Object.getPrototypeOf(c) !== ev) {
            try { Object.setPrototypeOf(c, ev); } catch (_e2) {}
          }
        });
      }
    });
  }
})();
