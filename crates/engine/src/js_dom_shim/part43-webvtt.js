// part43-webvtt.js — W3C WebVTT VTTRegion IDL surface
// Spec: https://w3c.github.io/webvtt/#the-vttregion-interface
//
// VTTCue lives in part01b.js; this slice adds the Window-exposed VTTRegion
// constructor and its validated attributes.

(function () {
  'use strict';
  if (typeof globalThis.VTTRegion === 'function') return;
  if (typeof globalThis.VTTRegion === 'object') return;

  function _typeError(msg) {
    return new (globalThis.TypeError || TypeError)(msg);
  }

  function _indexSizeError(msg) {
    if (typeof globalThis.DOMException === 'function') {
      return new globalThis.DOMException(msg, 'IndexSizeError');
    }
    var e = new Error(msg);
    e.name = 'IndexSizeError';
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

  function _brandCheck(region) {
    if (!region || !region._zwVttRegion) throw _typeError('Illegal invocation');
  }

  function _pctGetter(name) {
    return function () {
      _brandCheck(this);
      return this._zwVttRegion[name];
    };
  }

  function _pctSetter(name) {
    return function (value) {
      _brandCheck(this);
      var n = Number(value);
      if (!isFinite(n)) {
        throw _typeError("Failed to set '" + name + "': The provided value is non-finite.");
      }
      if (n < 0 || n > 100) {
        throw _indexSizeError("Failed to set '" + name + "': The provided value " + n + " is outside the range [0, 100].");
      }
      this._zwVttRegion[name] = n;
    };
  }

  function VTTRegion() {
    if (!(this instanceof VTTRegion)) {
      throw _typeError("Failed to construct 'VTTRegion': Please use the 'new' operator, this DOM object constructor cannot be called as a function.");
    }
    Object.defineProperty(this, '_zwVttRegion', {
      value: {
        id: '',
        width: 100,
        lines: 3,
        regionAnchorX: 0,
        regionAnchorY: 100,
        viewportAnchorX: 0,
        viewportAnchorY: 100,
        scroll: ''
      },
      writable: false,
      enumerable: false,
      configurable: false
    });
  }
  _setFnMeta(VTTRegion, 'VTTRegion', 0);

  function _defAttr(name, getter, setter) {
    _setFnMeta(getter, 'get ' + name, 0);
    if (setter) _setFnMeta(setter, 'set ' + name, 1);
    Object.defineProperty(VTTRegion.prototype, name, {
      get: getter,
      set: setter,
      enumerable: true,
      configurable: true
    });
  }

  _defAttr('id',
    function () { _brandCheck(this); return this._zwVttRegion.id; },
    function (v) { _brandCheck(this); this._zwVttRegion.id = String(v == null ? '' : v); });
  _defAttr('width', _pctGetter('width'), _pctSetter('width'));
  _defAttr('lines',
    function () { _brandCheck(this); return this._zwVttRegion.lines; },
    function (v) {
      _brandCheck(this);
      var n = Number(v);
      if (!isFinite(n) || n === 0) { this._zwVttRegion.lines = 0; return; }
      n = Math.trunc(n) % 4294967296;
      if (n < 0) n += 4294967296;
      this._zwVttRegion.lines = n;
    });
  _defAttr('regionAnchorX', _pctGetter('regionAnchorX'), _pctSetter('regionAnchorX'));
  _defAttr('regionAnchorY', _pctGetter('regionAnchorY'), _pctSetter('regionAnchorY'));
  _defAttr('viewportAnchorX', _pctGetter('viewportAnchorX'), _pctSetter('viewportAnchorX'));
  _defAttr('viewportAnchorY', _pctGetter('viewportAnchorY'), _pctSetter('viewportAnchorY'));
  _defAttr('scroll',
    function () { _brandCheck(this); return this._zwVttRegion.scroll; },
    function (v) {
      _brandCheck(this);
      var s = String(v == null ? '' : v);
      if (s === 'up' || s === '') this._zwVttRegion.scroll = s;
    });

  Object.defineProperty(VTTRegion, 'prototype', {
    value: VTTRegion.prototype, writable: false, enumerable: false, configurable: false
  });
  if (typeof Symbol === 'function' && Symbol.toStringTag) {
    Object.defineProperty(VTTRegion.prototype, Symbol.toStringTag, {
      value: 'VTTRegion', writable: false, enumerable: false, configurable: true
    });
  }
  Object.defineProperty(globalThis, 'VTTRegion', {
    value: VTTRegion, writable: true, enumerable: false, configurable: true
  });

  // ===== VTTCue IDL surface normalization =====
  if (typeof globalThis.VTTCue === 'function') {
    var C = globalThis.VTTCue;
    Object.defineProperty(globalThis, 'VTTCue', {
      value: C, writable: true, enumerable: false, configurable: true
    });
    Object.defineProperty(C, 'name', { value: 'VTTCue', configurable: true });
    Object.defineProperty(C, 'length', { value: 3, configurable: true });
    Object.defineProperty(C, 'prototype', {
      value: C.prototype, writable: false, enumerable: false, configurable: false
    });
    if (typeof globalThis.TextTrackCue === 'function') {
      var TTC = globalThis.TextTrackCue;
      try { Object.setPrototypeOf(C, TTC); } catch (_eTtc1) {}
      try { Object.setPrototypeOf(C.prototype, TTC.prototype); } catch (_eTtc2) {}
    }
    if (typeof Symbol === 'function' && Symbol.toStringTag) {
      Object.defineProperty(C.prototype, Symbol.toStringTag, {
        value: 'VTTCue', writable: false, enumerable: false, configurable: true
      });
    }
    var _attrNames = ['startTime', 'endTime', 'text', 'id', 'region', 'pauseOnExit',
      'track', 'vertical', 'snapToLines', 'line', 'lineAlign', 'position',
      'positionAlign', 'size', 'align', 'onenter', 'onexit'];
    for (var _i = 0; _i < _attrNames.length; _i++) {
      (function (name) {
        var d = Object.getOwnPropertyDescriptor(C.prototype, name);
        if (!d || typeof d.get !== 'function') return;
        var oldGet = d.get;
        var oldSet = d.set;
        var get = function () {
          if (!(this instanceof C)) throw _typeError('Illegal invocation');
          return oldGet.call(this);
        };
        var set = oldSet ? function (v) {
          if (!(this instanceof C)) throw _typeError('Illegal invocation');
          return oldSet.call(this, v);
        } : undefined;
        _setFnMeta(get, 'get ' + name, 0);
        if (set) _setFnMeta(set, 'set ' + name, 1);
        Object.defineProperty(C.prototype, name, {
          get: get,
          set: set,
          enumerable: true,
          configurable: true
        });
      })(_attrNames[_i]);
    }
    var _gcah = C.prototype.getCueAsHTML;
    if (typeof _gcah === 'function') {
      var _wrappedGcah = function getCueAsHTML() {
        if (!(this instanceof C)) throw _typeError('Illegal invocation');
        return _gcah.apply(this, arguments);
      };
      _setFnMeta(_wrappedGcah, 'getCueAsHTML', 0);
      Object.defineProperty(C.prototype, 'getCueAsHTML', {
        value: _wrappedGcah, writable: true, enumerable: true, configurable: true
      });
    }
    if (typeof queueMicrotask === 'function') {
      queueMicrotask(function () {
        var T = globalThis.TextTrackCue;
        var C2 = globalThis.VTTCue;
        if (typeof T !== 'function' || typeof C2 !== 'function') return;
        try { if (Object.getPrototypeOf(C2) !== T) Object.setPrototypeOf(C2, T); } catch (_eL1) {}
        if (T.prototype) {
          try {
            if (Object.getPrototypeOf(C2.prototype) !== T.prototype) Object.setPrototypeOf(C2.prototype, T.prototype);
          } catch (_eL2) {}
        }
      });
    }
  }
})();
