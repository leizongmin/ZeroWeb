// part63-webmidi.js — Web MIDI API (https://webaudio.github.io/web-midi-api/)
// Exposes MIDIAccess, MIDIPort, MIDIInput, MIDIOutput, MIDIMessageEvent,
// MIDIConnectionEvent, MIDIInputMap, MIDIOutputMap and navigator.requestMIDIAccess.

(function () {
  'use strict';
  if (globalThis.__zwWebMidiInternal) return;
  if (globalThis.isSecureContext !== true) return;
  if (typeof globalThis.MIDIAccess === 'function' && globalThis.MIDIAccess.prototype &&
      globalThis.MIDIAccess.prototype.hasOwnProperty('inputs')) {
    return;
  }

  var EventTargetCtor = globalThis.EventTarget;
  var EventCtor = globalThis.Event;
  var _accessBrand = {};
  var _portBrand = {};
  var _mapBrand = {};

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

  function _accessCheck() {
    if (!this || !this._zwMidiAccessState) throw new TypeError('Illegal invocation');
  }
  function _portCheck() {
    if (!this || !this._zwMidiPortState) throw new TypeError('Illegal invocation');
  }
  function _mapCheck() {
    if (!this || !this._zwMidiMap) throw new TypeError('Illegal invocation');
  }

  // ===== MIDIInputMap / MIDIOutputMap =====
  function _makeMapInterface(name, ctor) {
    _setFnMeta(ctor, name, 0);
    var proto = ctor.prototype;
    _defMethod(proto, 'entries', function entries() {
      _mapCheck.call(this);
      return this._zwMidiMap.entries();
    }, 0);
    _defMethod(proto, 'keys', function keys() {
      _mapCheck.call(this);
      return this._zwMidiMap.keys();
    }, 0);
    _defMethod(proto, 'values', function values() {
      _mapCheck.call(this);
      return this._zwMidiMap.values();
    }, 0);
    _defMethod(proto, 'forEach', function forEach(cb, thisArg) {
      _mapCheck.call(this);
      return this._zwMidiMap.forEach(cb, thisArg);
    }, 1);
    _defMethod(proto, 'get', function get(key) {
      _mapCheck.call(this);
      return this._zwMidiMap.get(String(key));
    }, 1);
    _defMethod(proto, 'has', function has(key) {
      _mapCheck.call(this);
      return this._zwMidiMap.has(String(key));
    }, 1);
    _defGetter(proto, 'size', function size() {
      _mapCheck.call(this);
      return this._zwMidiMap.size;
    });
    Object.defineProperty(proto, Symbol.iterator, {
      value: proto.entries,
      writable: true,
      enumerable: false,
      configurable: true
    });
    _sealInterface(ctor, name, Object.prototype, null);
  }

  function MIDIInputMap() {
    throw new TypeError('Illegal constructor');
  }
  _makeMapInterface('MIDIInputMap', MIDIInputMap);

  function MIDIOutputMap() {
    throw new TypeError('Illegal constructor');
  }
  _makeMapInterface('MIDIOutputMap', MIDIOutputMap);

  function _makeMapInstance(ctor) {
    var obj = Object.create(ctor.prototype);
    Object.defineProperty(obj, '_zwMidiMap', {
      value: new Map(), writable: false, enumerable: false, configurable: false
    });
    return obj;
  }

  // ===== MIDIAccess =====
  function MIDIAccess(brand) {
    if (brand !== _accessBrand || !(this instanceof MIDIAccess)) {
      throw new TypeError('Illegal constructor');
    }
    _initEventTarget(this);
    var inputs = _makeMapInstance(MIDIInputMap);
    var outputs = _makeMapInstance(MIDIOutputMap);
    Object.defineProperty(this, '_zwMidiAccessState', {
      value: { inputs: inputs, outputs: outputs, sysexEnabled: false },
      writable: false, enumerable: false, configurable: false
    });
  }
  _setFnMeta(MIDIAccess, 'MIDIAccess', 0);
  _defGetter(MIDIAccess.prototype, 'inputs', function () {
    _accessCheck.call(this);
    return this._zwMidiAccessState.inputs;
  });
  _defGetter(MIDIAccess.prototype, 'outputs', function () {
    _accessCheck.call(this);
    return this._zwMidiAccessState.outputs;
  });
  _defGetter(MIDIAccess.prototype, 'sysexEnabled', function () {
    _accessCheck.call(this);
    return Boolean(this._zwMidiAccessState.sysexEnabled);
  });
  _defEventHandler(MIDIAccess.prototype, 'onstatechange', _accessCheck);
  _sealInterface(MIDIAccess, 'MIDIAccess',
    EventTargetCtor ? EventTargetCtor.prototype : Object.prototype, EventTargetCtor);

  // ===== MIDIPort =====
  function MIDIPort() {
    throw new TypeError('Illegal constructor');
  }
  _setFnMeta(MIDIPort, 'MIDIPort', 0);
  _defGetter(MIDIPort.prototype, 'id', function () {
    _portCheck.call(this);
    return String(this._zwMidiPortState.id || '');
  });
  _defGetter(MIDIPort.prototype, 'manufacturer', function () {
    _portCheck.call(this);
    return this._zwMidiPortState.manufacturer === undefined ? null : this._zwMidiPortState.manufacturer;
  });
  _defGetter(MIDIPort.prototype, 'name', function () {
    _portCheck.call(this);
    return this._zwMidiPortState.name === undefined ? null : this._zwMidiPortState.name;
  });
  _defGetter(MIDIPort.prototype, 'type', function () {
    _portCheck.call(this);
    return this._zwMidiPortState.type || 'input';
  });
  _defGetter(MIDIPort.prototype, 'version', function () {
    _portCheck.call(this);
    return this._zwMidiPortState.version === undefined ? null : this._zwMidiPortState.version;
  });
  _defGetter(MIDIPort.prototype, 'state', function () {
    _portCheck.call(this);
    return this._zwMidiPortState.state || 'disconnected';
  });
  _defGetter(MIDIPort.prototype, 'connection', function () {
    _portCheck.call(this);
    return this._zwMidiPortState.connection || 'closed';
  });
  _defEventHandler(MIDIPort.prototype, 'onstatechange', _portCheck);
  _defMethod(MIDIPort.prototype, 'open', function open() {
    if (!this || !this._zwMidiPortState) return Promise.reject(new TypeError('Illegal invocation'));
    this._zwMidiPortState.connection = 'open';
    return Promise.resolve(this);
  }, 0);
  _defMethod(MIDIPort.prototype, 'close', function close() {
    if (!this || !this._zwMidiPortState) return Promise.reject(new TypeError('Illegal invocation'));
    this._zwMidiPortState.connection = 'closed';
    return Promise.resolve(this);
  }, 0);
  _sealInterface(MIDIPort, 'MIDIPort',
    EventTargetCtor ? EventTargetCtor.prototype : Object.prototype, EventTargetCtor);

  // ===== MIDIInput / MIDIOutput =====
  function MIDIInput() {
    throw new TypeError('Illegal constructor');
  }
  _setFnMeta(MIDIInput, 'MIDIInput', 0);
  _defEventHandler(MIDIInput.prototype, 'onmidimessage', _portCheck);
  _sealInterface(MIDIInput, 'MIDIInput', MIDIPort.prototype, MIDIPort);

  function MIDIOutput() {
    throw new TypeError('Illegal constructor');
  }
  _setFnMeta(MIDIOutput, 'MIDIOutput', 0);
  _defMethod(MIDIOutput.prototype, 'send', function send(data, timestamp) {
    _portCheck.call(this);
    return undefined;
  }, 1);
  _defMethod(MIDIOutput.prototype, 'clear', function clear() {
    _portCheck.call(this);
    return undefined;
  }, 0);
  _sealInterface(MIDIOutput, 'MIDIOutput', MIDIPort.prototype, MIDIPort);

  // ===== MIDIMessageEvent =====
  function MIDIMessageEvent(type, eventInitDict) {
    if (!(this instanceof MIDIMessageEvent)) {
      throw new TypeError("Failed to construct 'MIDIMessageEvent': Please use the 'new' operator.");
    }
    if (arguments.length < 1) {
      throw new TypeError("Failed to construct 'MIDIMessageEvent': 1 argument required.");
    }
    var opt = (eventInitDict && typeof eventInitDict === 'object') ? eventInitDict : {};
    var data = (opt.data === undefined) ? null : opt.data;
    if (data !== null && !(data instanceof Uint8Array)) {
      throw new TypeError("Failed to construct 'MIDIMessageEvent': Failed to read the 'data' property from 'MIDIMessageEventInit': The provided value is not of type 'Uint8Array'.");
    }
    _initEvent(this, String(type), opt);
    Object.defineProperty(this, '_zwMidiData', {
      value: data, writable: false, enumerable: false, configurable: false
    });
  }
  _setFnMeta(MIDIMessageEvent, 'MIDIMessageEvent', 1);
  _defGetter(MIDIMessageEvent.prototype, 'data', function () {
    if (!this || !Object.prototype.hasOwnProperty.call(this, '_zwMidiData')) {
      throw new TypeError('Illegal invocation');
    }
    return this._zwMidiData;
  });
  _sealInterface(MIDIMessageEvent, 'MIDIMessageEvent',
    EventCtor ? EventCtor.prototype : Object.prototype, EventCtor);

  // ===== MIDIConnectionEvent =====
  function MIDIConnectionEvent(type, eventInitDict) {
    if (!(this instanceof MIDIConnectionEvent)) {
      throw new TypeError("Failed to construct 'MIDIConnectionEvent': Please use the 'new' operator.");
    }
    if (arguments.length < 1) {
      throw new TypeError("Failed to construct 'MIDIConnectionEvent': 1 argument required.");
    }
    var opt = (eventInitDict && typeof eventInitDict === 'object') ? eventInitDict : {};
    var port = (opt.port === undefined) ? null : opt.port;
    if (port !== null && !(port instanceof MIDIPort)) {
      throw new TypeError("Failed to construct 'MIDIConnectionEvent': Failed to read the 'port' property from 'MIDIConnectionEventInit': The provided value is not of type 'MIDIPort'.");
    }
    _initEvent(this, String(type), opt);
    Object.defineProperty(this, '_zwMidiConnPort', {
      value: port, writable: false, enumerable: false, configurable: false
    });
  }
  _setFnMeta(MIDIConnectionEvent, 'MIDIConnectionEvent', 1);
  _defGetter(MIDIConnectionEvent.prototype, 'port', function () {
    if (!this || !Object.prototype.hasOwnProperty.call(this, '_zwMidiConnPort')) {
      throw new TypeError('Illegal invocation');
    }
    return this._zwMidiConnPort;
  });
  _sealInterface(MIDIConnectionEvent, 'MIDIConnectionEvent',
    EventCtor ? EventCtor.prototype : Object.prototype, EventCtor);

  // ===== Navigator.requestMIDIAccess =====
  var _windowAccess = new MIDIAccess(_accessBrand);
  if (typeof globalThis.Navigator === 'function' && globalThis.Navigator.prototype) {
    _defMethod(globalThis.Navigator.prototype, 'requestMIDIAccess', function requestMIDIAccess(options) {
      if (!(this instanceof globalThis.Navigator)) return Promise.reject(new TypeError('Illegal invocation'));
      if (options !== undefined && (options === null || typeof options !== 'object')) {
        return Promise.reject(new TypeError("Failed to execute 'requestMIDIAccess' on 'Navigator': The provided value is not of type 'MIDIOptions'."));
      }
      return Promise.resolve(_windowAccess);
    }, 0);
  }

  _expose('MIDIAccess', MIDIAccess);
  _expose('MIDIPort', MIDIPort);
  _expose('MIDIInput', MIDIInput);
  _expose('MIDIOutput', MIDIOutput);
  _expose('MIDIMessageEvent', MIDIMessageEvent);
  _expose('MIDIConnectionEvent', MIDIConnectionEvent);
  _expose('MIDIInputMap', MIDIInputMap);
  _expose('MIDIOutputMap', MIDIOutputMap);

  globalThis.__zwWebMidiInternal = {};

  if (typeof queueMicrotask === 'function') {
    queueMicrotask(function () {
      var et = globalThis.EventTarget;
      if (typeof et === 'function') {
        ['MIDIAccess', 'MIDIPort', 'MIDIInput', 'MIDIOutput'].forEach(function (nm) {
          var c = globalThis[nm];
          if (typeof c === 'function' && Object.getPrototypeOf(c) !== et &&
              nm !== 'MIDIInput' && nm !== 'MIDIOutput') {
            try { Object.setPrototypeOf(c, et); } catch (_e1) {}
          }
        });
      }
      var ev = globalThis.Event;
      if (typeof ev === 'function') {
        ['MIDIMessageEvent', 'MIDIConnectionEvent'].forEach(function (nm) {
          var c = globalThis[nm];
          if (typeof c === 'function' && Object.getPrototypeOf(c) !== ev) {
            try { Object.setPrototypeOf(c, ev); } catch (_e2) {}
          }
        });
      }
    });
  }
})();
