// part66-compute-pressure.js — W3C Compute Pressure Level 1
// Exposes PressureObserver, PressureRecord, frozen knownSources and the
// test-only virtual pressure source backend used by testdriver.
// https://w3c.github.io/compute-pressure/

(function () {
  'use strict';
  if (globalThis.__zwComputePressureInternal) return;
  if (globalThis.isSecureContext !== true) return;
  if (typeof globalThis.PressureObserver === 'function' &&
      typeof globalThis.PressureRecord === 'function') {
    return;
  }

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
  function _defMethod(proto, name, fn, length) {
    _setFnMeta(fn, name, length);
    Object.defineProperty(proto, name, {
      value: fn, writable: true, enumerable: true, configurable: true
    });
  }
  function _sealInterface(ctor, name) {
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
  function _typeErr(message) {
    return new (globalThis.TypeError || TypeError)(String(message));
  }
  function _domErr(message, name) {
    if (typeof DOMExceptionCtor === 'function') {
      return new DOMExceptionCtor(String(message), String(name));
    }
    var err = new Error(String(message));
    err.name = String(name);
    return err;
  }
  function _now() {
    try {
      if (globalThis.performance && typeof globalThis.performance.now === 'function') {
        return Number(globalThis.performance.now());
      }
    } catch (_e) {}
    return Date.now();
  }
  function _queueTask(fn) {
    if (typeof queueMicrotask === 'function') queueMicrotask(fn);
    else Promise.resolve().then(fn);
  }
  function _dict(value, name) {
    if (value === undefined || value === null) return {};
    if (typeof value !== 'object' && typeof value !== 'function') {
      throw _typeErr("Failed to execute operation on 'PressureObserver': The provided value is not of type '" + (name || 'Dictionary') + "'.");
    }
    return value;
  }
  function _parseSource(source) {
    var value;
    try {
      value = String(source);
    } catch (_e) {
      throw _typeErr("Failed to convert PressureSource value.");
    }
    if (value !== 'cpu') {
      throw _typeErr("The provided value '" + value + "' is not a valid enum value of type PressureSource.");
    }
    return value;
  }
  function _parseSampleInterval(options) {
    var opts = _dict(options, 'PressureObserverOptions');
    if (opts.sampleInterval === undefined) return 0;
    var n = Number(opts.sampleInterval);
    if (!isFinite(n)) {
      throw _typeErr("Failed to read the 'sampleInterval' property from 'PressureObserverOptions': The provided value is not a valid unsigned long.");
    }
    n = n < 0 ? Math.ceil(n) : Math.floor(n);
    if (n < 0 || n > 4294967295) {
      throw _typeErr("Failed to read the 'sampleInterval' property from 'PressureObserverOptions': The provided value is outside the unsigned long range.");
    }
    return n;
  }

  // Virtual pressure sources (testdriver automation backend). The default
  // source is considered supported for ordinary observe() calls; tests can
  // disable it via create_virtual_pressure_source(source, {supported: false}).
  var _sources = {
    cpu: { virtual: false, supported: true, currentState: null }
  };
  var _observers = [];
  var _knownSources = Object.freeze(['cpu']);
  var _frameMeta = (typeof WeakMap === 'function') ? new WeakMap() : null;

  function _observerFrameActive(observer) {
    if (!_frameMeta) return true;
    var meta = _frameMeta.get(observer);
    if (!meta) return true;
    try { return meta.isActive() === true; } catch (_eActive) { return false; }
  }
  function _entryFrameActive(entry) {
    return !!entry && _observerFrameActive(entry.observer);
  }

  function _otherActiveObserver(source, entry) {
    for (var i = 0; i < _observers.length; i++) {
      var obs = _observers[i];
      var state = obs && obs._zwPressureState;
      if (!state) continue;
      var other = state.entries[source];
      if (other && other !== entry && other.active) return true;
    }
    return false;
  }

  function _deliverUpdate(entry, source, stateValue) {
    entry.updateSeq = (entry.updateSeq || 0) + 1;
    var seq = entry.updateSeq;
    _queueTask(function () {
      if (!entry.active || entry.updateSeq !== seq) return;
      if (!_entryFrameActive(entry)) return;
      if (entry.settled === false) {
        // Keep the observe() promise pending until its registration task runs;
        // the update will be folded into the initial delivery below.
        entry.deferredState = stateValue;
        return;
      }
      _emitChange(entry, source, stateValue);
    });
  }

  function _scheduleSourceUpdate(entry, source, stateValue) {
    if (!entry || !entry.active) return;
    if (!_entryFrameActive(entry)) return;
    if (entry.lastState !== null && entry.lastState !== undefined) {
      if (entry.sampleInterval === 0 && entry.lastState === stateValue) return;
    }
    entry.lastState = stateValue;
    _deliverUpdate(entry, source, stateValue);
  }

  function _emitChange(entry, source, stateValue) {
    if (!entry || !entry.active || !_entryFrameActive(entry)) return;
    var time = Math.max(0, Math.floor(_now()) - 1);
    if (entry.sampleInterval > 0 && entry.lastTime !== null) {
      time = Math.max(time, entry.lastTime + entry.sampleInterval);
    }
    entry.lastTime = time;
    var record = _makePressureRecord(source, stateValue, time);
    try {
      entry.observerState.callback.call(undefined, [record], entry.observer);
    } catch (_eCb) {}
  }

  function _notifySource(source, stateValue) {
    for (var i = 0; i < _observers.length; i++) {
      var obs = _observers[i];
      var st = obs && obs._zwPressureState;
      if (!st) continue;
      var entry = st.entries[source];
      if (!entry || !entry.active) continue;
      if (!_entryFrameActive(entry)) continue;
      _scheduleSourceUpdate(entry, source, stateValue);
    }
  }

  // ===== PressureRecord =====
  function PressureRecord() {
    throw _typeErr("Failed to construct 'PressureRecord': Illegal constructor");
  }
  _setFnMeta(PressureRecord, 'PressureRecord', 0);
  function _recordCheck() {
    if (!this || !this._zwPressureRecordState) throw _typeErr('Illegal invocation');
    return this._zwPressureRecordState;
  }
  function _makePressureRecord(source, stateValue, time) {
    var rec = Object.create(PressureRecord.prototype);
    Object.defineProperty(rec, '_zwPressureRecordState', {
      value: { source: String(source), state: String(stateValue), time: Number(time) },
      writable: false, enumerable: false, configurable: false
    });
    return rec;
  }
  _defGetter(PressureRecord.prototype, 'source', function () {
    return _recordCheck.call(this).source;
  });
  _defGetter(PressureRecord.prototype, 'state', function () {
    return _recordCheck.call(this).state;
  });
  _defGetter(PressureRecord.prototype, 'time', function () {
    return _recordCheck.call(this).time;
  });
  _defMethod(PressureRecord.prototype, 'toJSON', function toJSON() {
    var st = _recordCheck.call(this);
    return { source: st.source, state: st.state, time: st.time };
  }, 0);
  _sealInterface(PressureRecord, 'PressureRecord');

  // ===== PressureObserver =====
  function PressureObserver(callback) {
    if (!(this instanceof PressureObserver)) {
      throw _typeErr("Failed to construct 'PressureObserver': Please use the 'new' operator.");
    }
    if (arguments.length < 1) {
      throw _typeErr("Failed to construct 'PressureObserver': 1 argument required, but only 0 present.");
    }
    if (typeof callback !== 'function') {
      throw _typeErr("Failed to construct 'PressureObserver': The provided callback is not a function.");
    }
    Object.defineProperty(this, '_zwPressureState', {
      value: {
        callback: callback,
        entries: Object.create(null)
      },
      writable: false, enumerable: false, configurable: false
    });
    _observers.push(this);
  }
  _sealInterface(PressureObserver, 'PressureObserver');
  try { Object.defineProperty(PressureObserver, 'length', { value: 1, configurable: true }); } catch (_eLen) {}

  function _observerCheck(value) {
    if (!value || !value._zwPressureState) throw _typeErr('Illegal invocation');
    return value._zwPressureState;
  }

  _defMethod(PressureObserver.prototype, 'observe', function observe(source, options) {
    if (!this || !this._zwPressureState) return Promise.reject(_typeErr('Illegal invocation'));
    if (arguments.length < 1) {
      return Promise.reject(_typeErr("Failed to execute 'observe' on 'PressureObserver': 1 argument required, but only 0 present."));
    }
    var sourceValue, sampleInterval;
    try {
      sourceValue = _parseSource(source);
      sampleInterval = _parseSampleInterval(options);
    } catch (e) {
      return Promise.reject(e);
    }
    if (!_observerFrameActive(this)) {
      return Promise.reject(_domErr('The associated Document is not fully active.', 'NotSupportedError'));
    }
    var st = this._zwPressureState;
    var src = _sources[sourceValue] || _sources.cpu;
    if (!src.supported) {
      return Promise.reject(_domErr("Pressure source '" + sourceValue + "' is not supported.", 'NotSupportedError'));
    }
    var existing = st.entries[sourceValue];
    if (existing && existing.active) {
      if (options !== undefined && options !== null) {
        existing.sampleInterval = sampleInterval;
      }
      if (existing.settled) return Promise.resolve(undefined);
      return existing.promise;
    }
    var entry = {
      observer: this,
      observerState: st,
      source: sourceValue,
      sampleInterval: sampleInterval,
      active: true,
      settled: false,
      lastState: null,
      lastTime: null,
      updateSeq: 0,
      deferredState: null,
      initialEligible: _otherActiveObserver(sourceValue, null),
      resolve: null,
      reject: null,
      promise: null
    };
    entry.promise = new Promise(function (resolve, reject) {
      entry.resolve = resolve;
      entry.reject = reject;
    });
    st.entries[sourceValue] = entry;
    // Resolve observe() in a later task; unobserve()/disconnect() called before
    // it settles can still abort it with AbortError.
    _queueTask(function () {
      if (!entry.active || st.entries[sourceValue] !== entry) return;
      if (!_entryFrameActive(entry)) {
        if (!entry.settled) {
          entry.settled = true;
          try { entry.resolve(undefined); } catch (_eResDet) {}
        }
        entry.active = false;
        return;
      }
      if (!entry.settled) {
        entry.settled = true;
        try { entry.resolve(undefined); } catch (_eRes) {}
      }
      var pendingState = entry.deferredState;
      if (pendingState !== null && pendingState !== undefined) {
        entry.deferredState = null;
        _emitChange(entry, sourceValue, pendingState);
        return;
      }
      var cur = (_sources[sourceValue] || _sources.cpu).currentState;
      if (cur !== null && cur !== undefined && entry.lastState === null) {
        if (entry.initialEligible || entry.initialFromUpdate) {
          entry.lastState = cur;
          _emitChange(entry, sourceValue, cur);
        }
      }
    });
    return entry.promise;
  }, 1);

  _defMethod(PressureObserver.prototype, 'unobserve', function unobserve(source) {
    var st = _observerCheck(this);
    if (arguments.length < 1) {
      throw _typeErr("Failed to execute 'unobserve' on 'PressureObserver': 1 argument required, but only 0 present.");
    }
    var sourceValue = _parseSource(source);
    var entry = st.entries[sourceValue];
    if (!entry) return undefined;
    delete st.entries[sourceValue];
    entry.active = false;
    entry.updateSeq++;
    if (!entry.settled) {
      entry.settled = true;
      try { entry.reject(_domErr('The observer was unobserved before observe() resolved.', 'AbortError')); } catch (_eUnob) {}
    }
    return undefined;
  }, 1);

  _defMethod(PressureObserver.prototype, 'disconnect', function disconnect() {
    var st = _observerCheck(this);
    var keys = Object.keys(st.entries);
    for (var i = 0; i < keys.length; i++) {
      var entry = st.entries[keys[i]];
      if (!entry) continue;
      delete st.entries[keys[i]];
      entry.active = false;
      entry.updateSeq++;
      if (!entry.settled) {
        entry.settled = true;
        try { entry.reject(_domErr('The observer was disconnected before observe() resolved.', 'AbortError')); } catch (_eDisc) {}
      }
    }
    st.entries = Object.create(null);
    return undefined;
  }, 0);

  _defMethod(PressureObserver.prototype, 'takeRecords', function takeRecords() {
    _observerCheck(this);
    return [];
  }, 0);

  Object.defineProperty(PressureObserver, 'knownSources', {
    get: _setFnMeta(function () { return _knownSources; }, 'get knownSources', 0),
    enumerable: true,
    configurable: true
  });

  // ===== Testdriver virtual pressure source backend =====
  var _virtualPressure = {
    create: function (sourceType, metadata) {
      var sourceValue;
      try { sourceValue = _parseSource(sourceType); } catch (e) { return Promise.reject(e); }
      var meta = (metadata === undefined || metadata === null) ? {} : metadata;
      if (typeof meta !== 'object') return Promise.reject(_typeErr('metadata must be a dictionary'));
      _sources[sourceValue] = {
        virtual: true,
        supported: meta.supported !== false,
        currentState: null
      };
      return Promise.resolve();
    },
    update: function (sourceType, sample) {
      var sourceValue;
      try { sourceValue = _parseSource(sourceType); } catch (e) { return Promise.reject(e); }
      var src = _sources[sourceValue];
      if (!src || !src.virtual) {
        return Promise.reject(_domErr("No virtual pressure source exists for '" + sourceValue + "'.", 'NotSupportedError'));
      }
      if (!src.supported) {
        return Promise.reject(_domErr("Pressure source '" + sourceValue + "' is not supported.", 'NotSupportedError'));
      }
      var stateValue = String(sample);
      src.currentState = stateValue;
      _notifySource(sourceValue, stateValue);
      return Promise.resolve();
    },
    remove: function (sourceType) {
      var sourceValue;
      try { sourceValue = _parseSource(sourceType); } catch (e) { return Promise.reject(e); }
      _sources[sourceValue] = { virtual: false, supported: true, currentState: null };
      return Promise.resolve();
    }
  };

  _expose('PressureObserver', PressureObserver);
  _expose('PressureRecord', PressureRecord);

  function _attachWorkerContext(wctx) {
    if (!wctx) return;
    if (globalThis.isSecureContext !== true) return;
    var names = ['PressureObserver', 'PressureRecord'];
    for (var i = 0; i < names.length; i++) {
      var name = names[i];
      if (wctx[name] === undefined && globalThis[name] !== undefined) {
        Object.defineProperty(wctx, name, {
          value: globalThis[name], writable: true, enumerable: false, configurable: true
        });
      }
    }
  }

  function _makeFrameConstructor(isActive) {
    function IframePressureObserver(callback) {
      if (!(this instanceof IframePressureObserver)) {
        throw _typeErr("Failed to construct 'PressureObserver': Please use the 'new' operator.");
      }
      if (arguments.length < 1) {
        throw _typeErr("Failed to construct 'PressureObserver': 1 argument required, but only 0 present.");
      }
      if (typeof callback !== 'function') {
        throw _typeErr("Failed to construct 'PressureObserver': The provided callback is not a function.");
      }
      if (typeof isActive === 'function' && !isActive()) {
        throw _typeErr("Failed to construct 'PressureObserver': The associated Document is not fully active.");
      }
      var observer = new PressureObserver(callback);
      if (_frameMeta) _frameMeta.set(observer, { isActive: isActive });
      return observer;
    }
    IframePressureObserver.prototype = PressureObserver.prototype;
    try {
      Object.defineProperty(IframePressureObserver, 'prototype', {
        value: PressureObserver.prototype, writable: false, enumerable: false, configurable: false
      });
    } catch (_eFProto) {}
    _setFnMeta(IframePressureObserver, 'PressureObserver', 1);
    return IframePressureObserver;
  }

  globalThis.__zwComputePressureInternal = {
    attachWorkerContext: _attachWorkerContext,
    makeFrameConstructor: _makeFrameConstructor
  };
  globalThis.__zwVirtualPressure = _virtualPressure;
})();
