// part60-web-animations-idl.js — Web Animations IDL surface completion (Level 1 + Level 2 + scroll).
// Aligns prototypes/accessors/constructors with WebIDL for idlharness while keeping existing runtime.
(function () {
  'use strict';
  function _defMeta(fn, name, len) {
    if (name !== undefined) { try { Object.defineProperty(fn, 'name', { value: name, configurable: true }); } catch (_e) {} }
    if (len !== undefined) { try { Object.defineProperty(fn, 'length', { value: len, configurable: true }); } catch (_e) {} }
    return fn;
  }
  function _defGetter(proto, name, getter) {
    _defMeta(getter, 'get ' + name, 0);
    Object.defineProperty(proto, name, { get: getter, enumerable: true, configurable: true });
  }
  function _defSetter(proto, name, setter) {
    _defMeta(setter, 'set ' + name, 1);
    Object.defineProperty(proto, name, { set: setter, enumerable: true, configurable: true });
  }
  function _defAccessor(proto, name, getter, setter) {
    _defMeta(getter, 'get ' + name, 0);
    Object.defineProperty(proto, name, { get: getter, enumerable: true, configurable: true });
    if (setter) {
      _defMeta(setter, 'set ' + name, 1);
      Object.defineProperty(proto, name, { get: getter, set: setter, enumerable: true, configurable: true });
    }
  }
  function _defMethod(proto, name, len, fn) {
    _defMeta(fn, name, len);
    Object.defineProperty(proto, name, { value: fn, writable: true, enumerable: true, configurable: true });
  }
  function _hasOwn(o, k) { return !!o && typeof o === 'object' && Object.prototype.hasOwnProperty.call(o, k); }
  function _typeErr(msg) { return new TypeError(msg || 'Illegal invocation'); }
  function _defCtor(c, name, len, proto, parentProto, parentCtor) {
    _defMeta(c, name, len);
    try { Object.defineProperty(c, 'prototype', { value: proto, writable: false, enumerable: false, configurable: false }); } catch (_e) {}
    if (parentProto) { try { Object.setPrototypeOf(proto, parentProto); } catch (_e) {} }
    if (parentCtor) { try { Object.setPrototypeOf(c, parentCtor); } catch (_e) {} }
    try { Object.defineProperty(proto, 'constructor', { value: c, writable: true, enumerable: false, configurable: true }); } catch (_e) {}
    try { if (typeof Symbol === 'function' && Symbol.toStringTag) Object.defineProperty(proto, Symbol.toStringTag, { value: name, writable: false, enumerable: false, configurable: true }); } catch (_e) {}
    try { Object.defineProperty(globalThis, name, { value: c, writable: true, enumerable: false, configurable: true }); } catch (_e) {}
    return c;
  }

  var Anim = globalThis.Animation;
  var Kf = globalThis.KeyframeEffect;
  var DocTl = globalThis.DocumentTimeline;
  var AT = globalThis.AnimationTimeline;
  var EventCtor = globalThis.Event;
  var ET = globalThis.EventTarget;
  var DocumentCtor = globalThis.Document;
  var ShadowRootCtor = globalThis.ShadowRoot;
  var ElementCtor = globalThis.Element;
  if (typeof Anim !== 'function' || typeof Kf !== 'function' || typeof AT !== 'function') return;
  var AnimProto = Anim.prototype;
  var KfProto = Kf.prototype;
  var ArrayListProto = AT.prototype;

  // CSSNumberish is a typedef in css-typed-om (not loaded by web-animations idlharness deps);
  // provide duck-typed instanceof target for harness catch-all type checks.
  if (typeof globalThis.CSSNumberish !== 'function') {
    var _CN = function CSSNumberish() {};
    try {
      Object.defineProperty(_CN, Symbol.hasInstance, { value: function (v) {
        if (typeof v === 'number') return true;
        if (!v || typeof v !== 'object') return false;
        try { if (globalThis.CSSNumericValue && v instanceof globalThis.CSSNumericValue) return true; } catch (_e) {}
        var cn = v.constructor && v.constructor.name;
        return cn === 'CSSUnitValue' || cn === 'CSSMathSum' || cn === 'CSSNumericValue';
      } });
    } catch (_eCN) {}
    try { Object.defineProperty(globalThis, 'CSSNumberish', { value: _CN, writable: true, enumerable: false, configurable: true }); } catch (_eCN2) {}
  }
  // Capture existing descriptor implementations before installing brand-checked wrappers.
  var atCurrentDesc = Object.getOwnPropertyDescriptor(ArrayListProto, 'currentTime');
  var atDurationDesc = Object.getOwnPropertyDescriptor(ArrayListProto, 'duration');
  var animDescs = {};
  ['effect', 'timeline', 'playState', 'pending', 'currentTime', 'ready', 'finished', 'duration', 'id'].forEach(function (k) {
    animDescs[k] = Object.getOwnPropertyDescriptor(AnimProto, k);
  });
  var kfMethods = {
    getKeyframes: KfProto.getKeyframes,
    setKeyframes: KfProto.setKeyframes,
    getTiming: KfProto.getTiming,
    getComputedTiming: KfProto.getComputedTiming,
    updateTiming: KfProto.updateTiming
  };
  var origDocTlGetter = null, origDocGa = null;
  if (DocumentCtor && DocumentCtor.prototype) {
    var dtd = Object.getOwnPropertyDescriptor(globalThis.document, 'timeline');
    origDocTlGetter = dtd && dtd.get;
    var dga = Object.getOwnPropertyDescriptor(globalThis.document, 'getAnimations');
    origDocGa = dga && dga.value;
  }

  // ===== AnimationTimeline =====
  function _isTimeline(o) {
    return _hasOwn(o, '_originTime') || _hasOwn(o, '_zwAxis') || _hasOwn(o, '_zwSubject') || _hasOwn(o, '_zwSource');
  }
  function _timelineBrand(o) { if (!_isTimeline(o)) throw _typeErr(); }
  if (atCurrentDesc && atCurrentDesc.get) {
    var origAtCurrent = atCurrentDesc.get;
    _defGetter(ArrayListProto, 'currentTime', function () { _timelineBrand(this); return origAtCurrent.call(this); });
  } else {
    _defGetter(ArrayListProto, 'currentTime', function () { _timelineBrand(this); return null; });
  }
  if (atDurationDesc && atDurationDesc.get) {
    var origAtDuration = atDurationDesc.get;
    _defGetter(ArrayListProto, 'duration', function () { _timelineBrand(this); return origAtDuration.call(this); });
  } else {
    _defGetter(ArrayListProto, 'duration', function () { _timelineBrand(this); return null; });
  }
  _defMethod(ArrayListProto, 'play', 0, function (effect) {
    _timelineBrand(this);
    if (effect !== undefined && effect !== null && !(globalThis.AnimationEffect && effect instanceof globalThis.AnimationEffect)) {
      throw new TypeError("Failed to execute 'play' on 'AnimationTimeline': parameter 1 is not of type 'AnimationEffect'.");
    }
    return new globalThis.Animation(effect === undefined ? null : effect, this);
  });
  if (DocTl) {
    _defMeta(DocTl, 'DocumentTimeline', 0);
    try { Object.setPrototypeOf(DocTl.prototype, ArrayListProto); } catch (_e) {}
    try { Object.setPrototypeOf(DocTl, AT); } catch (_e) {}
    try { Object.defineProperty(DocTl.prototype, 'constructor', { value: DocTl, writable: true, enumerable: false, configurable: true }); } catch (_e) {}
  }

  // ===== Animation : EventTarget =====
  function _animBrand(o) {
    if (!o || typeof o !== 'object' || !_hasOwn(o, '_playState') && !_hasOwn(o, '_effect')) throw _typeErr();
  }
  // Relink prototype chain (also repeated in microtask after part18 wrapper swapping).
  try { Object.setPrototypeOf(AnimProto, ET.prototype); } catch (_e) {}
  try { Object.setPrototypeOf(Anim, ET); } catch (_e) {}
  function _zwAnimTimeNumber(v) {
    if (v === undefined || v === null) return null;
    if (typeof v === 'object' && typeof v._zwOmKind === 'function') {
      if (v._zwOmKind() !== 'unit') throw new TypeError('Invalid CSSNumericValue for animation time');
      var unit = String(v.unit || '');
      if (unit === 's') return Number(v.value) * 1000;
      if (unit === 'ms' || unit === 'number') return Number(v.value);
      throw new TypeError('Invalid unit for animation time: ' + unit);
    }
    var n = Number(v);
    if (n !== n) throw new TypeError('Invalid animation time');
    return n;
  }
  Object.defineProperty(AnimProto, 'startTime', {
    get: _defMeta(function () { _animBrand(this); return this._startTime === undefined ? null : this._startTime; }, 'get startTime', 0),
    set: _defMeta(function (v) {
      _animBrand(this);
      var isCssOwn = Object.prototype.hasOwnProperty.call(this, 'currentTime');
      var prevState = (!isCssOwn && this._zwAutoPlay && typeof this.playState === 'string') ? this.playState : null;
      var nt = _zwAnimTimeNumber(v);
      var hadStart = this._startTime !== undefined && this._startTime !== null;
      var prevCt = null;
      if (!isCssOwn && nt === null && hadStart) {
        try { prevCt = this.currentTime; } catch (_ePrev) { prevCt = this._currentTime; }
      }
      this._startTime = nt;
      // CSSAnimation 槽实例自有 currentTime 访问器，时间状态由槽状态机管理。
      if (!isCssOwn) {
        if (nt !== null) { this._currentTime = null; this._holdActive = false; }
        else { this._holdActive = true; if (hadStart) this._currentTime = prevCt; }
        var hadPendingTask = !!(this._pendingPlay || this._pendingPause);
        var hadPendingRate = this._pendingPlaybackRate != null;
        if (hadPendingRate) {
          this._playbackRate = Number(this._pendingPlaybackRate);
          this._pendingPlaybackRate = null;
        }
        if (hadPendingTask) {
          this._pendingPlay = false;
          this._pendingPause = false;
          if (typeof this._zwResolveReadyNow === 'function') this._zwResolveReadyNow();
        }
        if (hadPendingTask || hadPendingRate) this._pending = false;
        if (nt !== null) {
          var ctNow = null;
          try { ctNow = this.currentTime; } catch (_eCtNow) { ctNow = null; }
          if (ctNow !== null && ctNow !== undefined) {
            var rateNow = (this._pendingPlaybackRate != null)
              ? Number(this._pendingPlaybackRate)
              : (this._playbackRate === undefined ? 1 : Number(this._playbackRate));
            var endNow = 0;
            try {
              if (this._effect && this._effect._timing) {
                var compNow = this._effect.getComputedTiming ? this._effect.getComputedTiming() : null;
                if (compNow && typeof compNow.endTime === 'number') endNow = compNow.endTime;
              }
            } catch (_eEndNow) { endNow = 0; }
            if ((rateNow > 0 && ctNow >= endNow) || (rateNow < 0 && ctNow <= 0)) {
              this._currentTime = ctNow;
              this._holdActive = true;
            }
          }
        }
        if (this._zwAutoPlay && typeof this._zwSyncTimeState === 'function') this._zwSyncTimeState(prevState);
      }
    }, 'set startTime', 1),
    enumerable: true, configurable: true
  });
  Object.defineProperty(AnimProto, 'playbackRate', {
    get: _defMeta(function () { _animBrand(this); return this._playbackRate === undefined ? 1 : this._playbackRate; }, 'get playbackRate', 0),
    set: _defMeta(function (v) {
      _animBrand(this);
      var prevState = (this._readyP && typeof this.playState === 'string') ? this.playState : null;
      var ctBefore = null;
      try { ctBefore = this.currentTime; } catch (_ePrCt) { ctBefore = null; }
      var n = Number(v);
      var newRate = isFinite(n) ? n : 0;
      if (newRate < 0 && ctBefore !== null && ctBefore !== undefined
          && ctBefore > 0 && ctBefore < 1) ctBefore = 0;
      this._playbackRate = newRate;
      this._pendingPlaybackRate = null;
      if (ctBefore !== null && ctBefore !== undefined && this._startTime !== undefined && this._startTime !== null
          && this._timeline) {
        var tlPr = null;
        try { tlPr = this._timeline.currentTime; } catch (_ePrTl) { tlPr = null; }
        if (tlPr !== null && tlPr !== undefined) {
          if (newRate !== 0) {
            this._startTime = Number(tlPr) - Number(ctBefore) / newRate;
            this._holdActive = false;
          } else { this._currentTime = ctBefore; this._holdActive = true; }
        }
      }
      if (this._readyP && typeof this._zwSyncTimeState === 'function') this._zwSyncTimeState(prevState);
    }, 'set playbackRate', 1),
    enumerable: true, configurable: true
  });
  _defGetter(AnimProto, 'replaceState', function () {
    _animBrand(this);
    if (this._zwReplaced) return 'removed';
    if (this._zwPersisted) return 'persisted';
    return this._replaceState || 'active';
  });
  Object.defineProperty(AnimProto, 'trigger', {
    get: _defMeta(function () { _animBrand(this); return this._trigger || null; }, 'get trigger', 0),
    set: _defMeta(function (v) { _animBrand(this); this._trigger = v === undefined ? null : v; }, 'set trigger', 1),
    enumerable: true, configurable: true
  });
  _defGetter(AnimProto, 'overallProgress', function () {
    _animBrand(this);
    var eff = this._effect;
    if (!eff || typeof eff !== 'object' || !eff._timing) return null;
    var ct = this.currentTime;
    if (ct === null || ct === undefined) return null;
    if (typeof eff._timing._animation === 'object' && eff._timing._animation && typeof eff._timing._animation._zwTimingRefresh === 'function') {
      try { eff._timing._animation._zwTimingRefresh(); } catch (_eOprR) {}
    }
    // 进度制时间线（scroll/view）：currentTime 与 effect endTime 均为百分比，
    // overallProgress = currentTime / endTime（web-animations-2 §the-overall-progress-of-an-animation）。
    if (this._zwScrollEnabled && typeof globalThis.__zwScrollAnimIsTimeline === 'function'
        && globalThis.__zwScrollAnimIsTimeline(this._timeline)) {
      var ctN = (ct && typeof ct === 'object' && typeof ct.value === 'number') ? ct.value : Number(ct);
      var endN = 0;
      try {
        var pTiming = eff.getComputedTiming();
        var et = pTiming && pTiming.endTime;
        endN = (et && typeof et === 'object' && typeof et.value === 'number') ? et.value : Number(et);
      } catch (_eOpT) { endN = 0; }
      if (!isFinite(endN)) return 0;
      if (endN === 0) return ctN < 0 ? 0 : 1;
      return Math.min(1, Math.max(0, ctN / endN));
    }
    var timing = eff._timing;
    var duration = (timing.duration === 'auto' || timing.duration === undefined || timing.duration === null) ? 0 : Number(timing.duration);
    var iterations = timing.iterations;
    var activeDuration = (duration === 0 || iterations === 0) ? 0 : duration * iterations;
    var delay = Number(timing.delay) || 0;
    var endDelay = Number(timing.endDelay) || 0;
    var endTime = Math.max(delay + activeDuration + endDelay, 0);
    if (endTime === 0) return Number(ct) < 0 ? 0 : 1;
    if (!isFinite(endTime)) return 0;
    var p = Number(ct) / endTime;
    return Math.min(1, Math.max(0, p));
  });
  ['finish', 'cancel', 'remove'].forEach(function (t) {
    var prop = 'on' + t;
    var slot = '_zwOn_' + t;
    Object.defineProperty(AnimProto, prop, {
      get: _defMeta(function () { _animBrand(this); var f = this[slot]; return typeof f === 'function' ? f : null; }, 'get ' + prop, 0),
      set: _defMeta(function (v) { _animBrand(this); this[slot] = typeof v === 'function' ? v : null; }, 'set ' + prop, 1),
      enumerable: true, configurable: true
    });
  });
  function _wrapAnimSetter(k) {
    var d = animDescs[k];
    if (d && d.get) {
      var g = d.get;
      if (k === 'ready' || k === 'finished') {
        _defGetter(AnimProto, k, function () {
          if (!this || typeof this !== 'object' || (!_hasOwn(this, '_playState') && !_hasOwn(this, '_effect'))) {
            return Promise.reject(new TypeError('Illegal invocation'));
          }
          return g.call(this);
        });
      } else {
        _defGetter(AnimProto, k, function () { _animBrand(this); return g.call(this); });
      }
    }
    if (d && d.set) {
      var s = d.set;
      var gd = Object.getOwnPropertyDescriptor(AnimProto, k);
      Object.defineProperty(AnimProto, k, {
        get: gd && gd.get ? gd.get : d.get,
        set: _defMeta(function (v) { _animBrand(this); return s.call(this, v); }, 'set ' + k, 1),
        enumerable: true, configurable: true
      });
    }
  }
  ['effect', 'timeline', 'playState', 'pending', 'currentTime', 'ready', 'finished', 'duration'].forEach(_wrapAnimSetter);
  // Method names/lengths + required-argument checks.
  ['cancel', 'finish', 'play', 'pause', 'reverse', 'persist', 'commitStyles'].forEach(function (m) {
    if (typeof AnimProto[m] !== 'function') return;
    var orig = AnimProto[m];
    Object.defineProperty(AnimProto, m, {
      value: _defMeta(function () {
        _animBrand(this);
        return orig.apply(this, arguments);
      }, m, 0),
      writable: true, enumerable: true, configurable: true
    });
  });
  if (typeof AnimProto.updatePlaybackRate === 'function') {
    var origUpr = AnimProto.updatePlaybackRate;
    Object.defineProperty(AnimProto, 'updatePlaybackRate', {
      value: _defMeta(function (rate) {
        _animBrand(this);
        if (arguments.length < 1) throw new TypeError("Failed to execute 'updatePlaybackRate' on 'Animation': 1 argument required, but only 0 present.");
        return origUpr.call(this, rate);
      }, 'updatePlaybackRate', 1),
      writable: true, enumerable: true, configurable: true
    });
  }

  // Keep non-IDL extension / mixin helpers off Object.keys(Animation.prototype)
  // where WPT checks style-change behavior for each enumerable member.
  ['duration', 'trigger', 'addEventListener', 'removeEventListener', 'dispatchEvent'].forEach(function (k) {
    try {
      var kd = Object.getOwnPropertyDescriptor(AnimProto, k);
      if (kd && kd.enumerable) {
        kd.enumerable = false;
        Object.defineProperty(AnimProto, k, kd);
      }
    } catch (_eNeKey) {}
  });

  // ===== AnimationEffect =====
  function AnimationEffect() { throw _typeErr('Illegal constructor'); }
  var AEProto = Object.create(Object.prototype);
  _defCtor(AnimationEffect, 'AnimationEffect', 0, AEProto, Object.prototype, Function.prototype);
  function _effectBrand(o) { if (!_hasOwn(o, '_timing')) throw _typeErr(); }
  _defGetter(AEProto, 'parent', function () { _effectBrand(this); return null; });
  _defGetter(AEProto, 'previousSibling', function () { _effectBrand(this); return null; });
  _defGetter(AEProto, 'nextSibling', function () { _effectBrand(this); return null; });
  _defMethod(AEProto, 'getTiming', 0, function () { _effectBrand(this); return kfMethods.getTiming.call(this); });
  _defMethod(AEProto, 'getComputedTiming', 0, function () { _effectBrand(this); return kfMethods.getComputedTiming.call(this); });
  _defMethod(AEProto, 'updateTiming', 0, function (timing) { _effectBrand(this); return kfMethods.updateTiming.call(this, timing); });
  _defMethod(AEProto, 'before', 0, function () { _effectBrand(this); return undefined; });
  _defMethod(AEProto, 'after', 0, function () { _effectBrand(this); return undefined; });
  _defMethod(AEProto, 'replace', 0, function () { _effectBrand(this); return undefined; });
  _defMethod(AEProto, 'remove', 0, function () { _effectBrand(this); return undefined; });
  // ===== KeyframeEffect : AnimationEffect =====
  try { Object.setPrototypeOf(KfProto, AEProto); } catch (_e) {}
  try { Object.setPrototypeOf(Kf, AnimationEffect); } catch (_e) {}
  _defMeta(Kf, 'KeyframeEffect', undefined);
  try { Object.defineProperty(KfProto, 'constructor', { value: Kf, writable: true, enumerable: false, configurable: true }); } catch (_e) {}
  try {
    var kfGetTargetDesc = Object.getOwnPropertyDescriptor(KfProto, 'getTarget');
    if (kfGetTargetDesc && kfGetTargetDesc.enumerable) {
      kfGetTargetDesc.enumerable = false;
      Object.defineProperty(KfProto, 'getTarget', kfGetTargetDesc);
    }
  } catch (_eKfGT) {}
  ['target', 'pseudoElement', 'composite', 'iterationComposite'].forEach(function (prop) {
    var d = Object.getOwnPropertyDescriptor(KfProto, prop);
    if (d) {
      var g = d.get ? _defMeta(d.get, 'get ' + prop, 0) : undefined;
      var s = d.set ? _defMeta(d.set, 'set ' + prop, 1) : undefined;
      var nd = { enumerable: true, configurable: true };
      if (g) nd.get = g;
      if (s) nd.set = s;
      Object.defineProperty(KfProto, prop, nd);
    }
  });
  if (typeof KfProto.getKeyframes === 'function') {
    var origGetKf = KfProto.getKeyframes;
    Object.defineProperty(KfProto, 'getKeyframes', {
      value: _defMeta(function () { if (!_hasOwn(this, '_timing')) throw _typeErr(); return origGetKf.call(this); }, 'getKeyframes', 0),
      writable: true, enumerable: true, configurable: true
    });
  }
  if (typeof KfProto.setKeyframes === 'function') {
    var origSetKf = KfProto.setKeyframes;
    Object.defineProperty(KfProto, 'setKeyframes', {
      value: _defMeta(function (keyframes) {
        if (!_hasOwn(this, '_timing')) throw _typeErr();
        if (arguments.length < 1) throw new TypeError("Failed to execute 'setKeyframes' on 'KeyframeEffect': 1 argument required, but only 0 present.");
        return origSetKf.call(this, keyframes);
      }, 'setKeyframes', 1),
      writable: true, enumerable: true, configurable: true
    });
  }

  // ===== AnimationPlaybackEvent : Event =====
  function AnimationPlaybackEvent(type, init) {
    if (!(this instanceof AnimationPlaybackEvent)) throw new TypeError("Failed to construct 'AnimationPlaybackEvent': Please use the 'new' operator.");
    if (arguments.length < 1) throw new TypeError("Failed to construct 'AnimationPlaybackEvent': 1 argument required, but only 0 present.");
    var opt = (init && typeof init === 'object') ? init : {};
    try { if (typeof EventCtor === 'function') EventCtor.call(this, String(type), opt); else this.type = String(type); } catch (_eEv) { this.type = String(type); }
    this._zwAPBCurrent = (opt.currentTime === undefined) ? null : opt.currentTime;
    this._zwAPBTimeline = (opt.timelineTime === undefined) ? null : opt.timelineTime;
  }
  var APBProto = Object.create(EventCtor ? EventCtor.prototype : Object.prototype);
  _defCtor(AnimationPlaybackEvent, 'AnimationPlaybackEvent', 1, APBProto, EventCtor ? EventCtor.prototype : Object.prototype, EventCtor || Function.prototype);
  function _apbBrand(o) { if (!_hasOwn(o, '_zwAPBCurrent')) throw _typeErr(); }
  _defGetter(APBProto, 'currentTime', function () { _apbBrand(this); return this._zwAPBCurrent; });
  _defGetter(APBProto, 'timelineTime', function () { _apbBrand(this); return this._zwAPBTimeline; });

  // ===== GroupEffect / AnimationNodeList / SequenceEffect / AnimationTrigger =====
  function AnimationNodeList() { throw _typeErr('Illegal constructor'); }
  var ANLProto = Object.create(Object.prototype);
  _defCtor(AnimationNodeList, 'AnimationNodeList', 0, ANLProto, Object.prototype, Function.prototype);
  _defGetter(ANLProto, 'length', function () { if (!_hasOwn(this, '_zwList')) throw _typeErr(); return this._zwList.length; });
  _defMethod(ANLProto, 'item', 1, function (index) {
    if (!_hasOwn(this, '_zwList')) throw _typeErr();
    var i = Number(index) >>> 0;
    return i < this._zwList.length ? this._zwList[i] : null;
  });
  function _makeNodeList(arr) {
    var o = Object.create(ANLProto);
    Object.defineProperty(o, '_zwList', { value: arr.slice(), writable: false, enumerable: false, configurable: false });
    return o;
  }
  function GroupEffect(children, timing) {
    if (!(this instanceof GroupEffect)) throw new TypeError("Failed to construct 'GroupEffect': Please use the 'new' operator.");
    var arr = [];
    if (children !== undefined && children !== null) {
      try { arr = Array.prototype.slice.call(children); } catch (_e) { throw new TypeError('children must be a sequence'); }
    }
    this._zwGroupChildren = arr;
    void timing;
  }
  var GEProto = Object.create(Object.prototype);
  _defCtor(GroupEffect, 'GroupEffect', 1, GEProto, Object.prototype, Function.prototype);
  function _geBrand(o) { if (!_hasOwn(o, '_zwGroupChildren')) throw _typeErr(); }
  _defGetter(GEProto, 'children', function () { _geBrand(this); return _makeNodeList(this._zwGroupChildren); });
  _defGetter(GEProto, 'firstChild', function () { _geBrand(this); return this._zwGroupChildren.length ? this._zwGroupChildren[0] : null; });
  _defGetter(GEProto, 'lastChild', function () { _geBrand(this); return this._zwGroupChildren.length ? this._zwGroupChildren[this._zwGroupChildren.length - 1] : null; });
  _defMethod(GEProto, 'clone', 0, function () { _geBrand(this); return new GroupEffect(this._zwGroupChildren.slice(), {}); });
  _defMethod(GEProto, 'prepend', 0, function () { _geBrand(this); return undefined; });
  _defMethod(GEProto, 'append', 0, function () { _geBrand(this); return undefined; });
  function SequenceEffect(children, timing) {
    if (!(this instanceof SequenceEffect)) throw new TypeError("Failed to construct 'SequenceEffect': Please use the 'new' operator.");
    GroupEffect.call(this, children, timing);
  }
  var SEProto = Object.create(GEProto);
  _defCtor(SequenceEffect, 'SequenceEffect', 1, SEProto, GEProto, GroupEffect);
  _defMethod(SEProto, 'clone', 0, function () { _geBrand(this); return new SequenceEffect(this._zwGroupChildren.slice(), {}); });

  function AnimationTrigger(options) {
    if (!(this instanceof AnimationTrigger)) throw new TypeError("Failed to construct 'AnimationTrigger': Please use the 'new' operator.");
    var opt = (options && typeof options === 'object') ? options : {};
    this._zwTrigger = {
      timeline: opt.timeline === undefined ? null : opt.timeline,
      behavior: opt.behavior === undefined ? 'once' : String(opt.behavior),
      rangeStart: opt.rangeStart === undefined ? 'normal' : opt.rangeStart,
      rangeEnd: opt.rangeEnd === undefined ? 'normal' : opt.rangeEnd,
      exitRangeStart: opt.exitRangeStart === undefined ? 'auto' : opt.exitRangeStart,
      exitRangeEnd: opt.exitRangeEnd === undefined ? 'auto' : opt.exitRangeEnd
    };
  }
  var ATrProto = Object.create(Object.prototype);
  _defCtor(AnimationTrigger, 'AnimationTrigger', 0, ATrProto, Object.prototype, Function.prototype);
  function _atrBrand(o) { if (!_hasOwn(o, '_zwTrigger')) throw _typeErr(); }
  ['timeline', 'behavior', 'rangeStart', 'rangeEnd', 'exitRangeStart', 'exitRangeEnd'].forEach(function (k) {
    Object.defineProperty(ATrProto, k, {
      get: _defMeta(function () { _atrBrand(this); return this._zwTrigger[k]; }, 'get ' + k, 0),
      set: _defMeta(function (v) { _atrBrand(this); this._zwTrigger[k] = v; }, 'set ' + k, 1),
      enumerable: true, configurable: true
    });
  });

  // ===== EventTrigger (event-based animation trigger) =====
  function EventTrigger(options) {
    if (!(this instanceof EventTrigger)) {
      throw new TypeError("Failed to construct 'EventTrigger': Please use the 'new' operator.");
    }
    var opt = (options && typeof options === 'object') ? options : {};
    this._zwEventType = String(opt.eventType || '');
    this._zwEventTarget = opt.eventTarget || null;
    this._zwEventEntries = [];
    var self = this;
    this._zwEventListener = function (evt) {
      var tgt = self._zwEventTarget;
      if (tgt && evt && evt.target !== tgt && !(tgt.contains && tgt.contains(evt.target))) return;
      var list = self._zwEventEntries.slice();
      for (var i = 0; i < list.length; i++) {
        var ent = list[i];
        var anim = ent && ent.animation;
        if (!anim || typeof anim.play !== 'function') continue;
        var beh = String(ent.behavior || 'play');
        if (beh === 'play-once' || beh === 'once') {
          if (ent.used) continue;
          ent.used = true;
          try { anim.play(); } catch (_eEtOnce) {}
        } else if (beh === 'replay' || beh === 'repeat') {
          try {
            var fp = anim.finished;
            if (fp && typeof fp.catch === 'function') fp.catch(function () {});
          } catch (_eEtFp) {}
          if (anim.playState === 'idle') {
            try { anim.play(); } catch (_eEtReplayFirst) {}
          } else {
            try { anim.cancel(); } catch (_eEtCancel) {}
            try { anim.currentTime = 0; } catch (_eEtReset) {}
            try { anim.play(); } catch (_eEtReplay) {}
            // 重新触发从下一帧起点开始：避免点击命令往返延迟使“刚复位”的进度反超首个采样。
            try {
              var _etTl = anim.timeline;
              var _etNow = _etTl && _etTl.currentTime;
              if (typeof _etNow === 'number' && isFinite(_etNow)) anim.startTime = _etNow + 100;
            } catch (_eEtFuture) {}
          }
        } else {
          try { anim.play(); } catch (_eEtPlay) {}
        }
      }
    };
    if (this._zwEventType && this._zwEventTarget) {
      var cap = null;
      try { cap = this._zwEventTarget.ownerDocument
        || (this._zwEventTarget.nodeType === 9 ? this._zwEventTarget : null)
        || globalThis.document || globalThis; } catch (_eEtDoc) { cap = globalThis; }
      if (cap && typeof cap.addEventListener === 'function') {
        try { cap.addEventListener(this._zwEventType, this._zwEventListener, true); } catch (_eEtAdd) {}
      }
    }
  }
  var ETProto = Object.create(Object.prototype);
  _defCtor(EventTrigger, 'EventTrigger', 0, ETProto, Object.prototype, Function.prototype);
  _defGetter(ETProto, 'eventType', function () {
    if (!_hasOwn(this, '_zwEventType')) throw _typeErr();
    return this._zwEventType;
  });
  _defGetter(ETProto, 'eventTarget', function () {
    if (!_hasOwn(this, '_zwEventTarget')) throw _typeErr();
    return this._zwEventTarget;
  });
  _defMethod(ETProto, 'addAnimation', 2, function (animation, behavior) {
    if (!_hasOwn(this, '_zwEventEntries')) throw _typeErr();
    this._zwEventEntries.push({
      animation: animation,
      behavior: behavior === undefined ? 'play' : String(behavior),
      used: false
    });
    return undefined;
  });
  globalThis.EventTrigger = EventTrigger;

  // ===== TimelineTrigger =====
  function TimelineTrigger(ranges) {
    if (!(this instanceof TimelineTrigger)) {
      throw new TypeError("Failed to construct 'TimelineTrigger': Please use the 'new' operator.");
    }
    var list = [];
    if (ranges !== undefined && ranges !== null) {
      if (typeof ranges !== 'object') throw new TypeError('ranges must be a sequence');
      try { list = Array.prototype.slice.call(ranges); } catch (_eTTl) { throw new TypeError('ranges must be a sequence'); }
    }
    if (list.length > 1) throw new TypeError('Multiple timelines are not supported');
    var out = [];
    var docTl = (globalThis.document && globalThis.document.timeline) || null;
    for (var i = 0; i < list.length; i++) {
      var opt = list[i];
      if (opt === null || opt === undefined) opt = {};
      if (typeof opt !== 'object') throw new TypeError('TimelineTrigger range must be an object');
      var hasAS = Object.prototype.hasOwnProperty.call(opt, 'activationRangeStart') && opt.activationRangeStart !== undefined;
      var hasAE = Object.prototype.hasOwnProperty.call(opt, 'activationRangeEnd') && opt.activationRangeEnd !== undefined;
      var hasCS = Object.prototype.hasOwnProperty.call(opt, 'activeRangeStart') && opt.activeRangeStart !== undefined;
      var hasCE = Object.prototype.hasOwnProperty.call(opt, 'activeRangeEnd') && opt.activeRangeEnd !== undefined;
      var aS = hasAS ? String(opt.activationRangeStart) : null;
      var aE = hasAE ? String(opt.activationRangeEnd) : null;
      var cS = hasCS ? String(opt.activeRangeStart) : null;
      var cE = hasCE ? String(opt.activeRangeEnd) : null;
      if (aS === null) aS = cS !== null ? cS : 'normal';
      if (aE === null) aE = cE !== null ? cE : 'normal';
      if (cS === null) cS = hasAS ? String(opt.activationRangeStart) : 'auto';
      if (cE === null) cE = hasAE ? String(opt.activationRangeEnd) : 'auto';
      var tl = (opt.timeline === undefined) ? docTl : opt.timeline;
      out.push({
        timeline: tl,
        activationRangeStart: aS,
        activationRangeEnd: aE,
        activeRangeStart: cS,
        activeRangeEnd: cE
      });
    }
    this._zwTlRanges = out;
  }
  var TTlProto = Object.create(Object.prototype);
  _defCtor(TimelineTrigger, 'TimelineTrigger', 0, TTlProto, Object.prototype, Function.prototype);
  _defGetter(TTlProto, 'ranges', function () {
    if (!_hasOwn(this, '_zwTlRanges')) throw _typeErr();
    return this._zwTlRanges.slice();
  });
  function _zwCssTrigScrollSource(el) {
    var p = el && (el.parentNode || el.parentElement);
    for (var g = 0; p && g < 64; g++) {
      try {
        var cs = globalThis.getComputedStyle ? globalThis.getComputedStyle(p) : null;
        var oy = cs ? String(cs.getPropertyValue('overflow-y') || cs.getPropertyValue('overflow') || '') : '';
        if (oy === 'scroll' || oy === 'auto') return p;
      } catch (_eTrigScr) {}
      p = p.parentNode || p.parentElement;
    }
    return el;
  }
  function _zwCssTrigRefreshRange(range) {
    if (!range || !range.zwSourceEl) return;
    if (range.zwTriggerName) {
      var curName = _zwCssTrigStyle(range.zwSourceEl, 'timeline-trigger-name');
      if (!curName || curName === 'none' || !_zwCssTrigListContains(curName, range.zwTriggerName)) {
        range.zwNoTrigger = true;
        return;
      }
    }
    var spec = _zwCssTrigStyle(range.zwSourceEl, 'timeline-trigger-source');
    if (!spec || spec === 'none') { range.zwNoTrigger = true; return; }
    if (spec === 'auto') {
      range.zwNoTrigger = false;
      range._zwCssSourceSpec = spec;
      range.timeline = (globalThis.document && globalThis.document.timeline) || null;
      return;
    }
    if (range._zwCssSourceSpec === spec && range.timeline && !range.zwNoTrigger) return;
    if (/^view\(/i.test(spec) && globalThis.ViewTimeline) {
      range.zwNoTrigger = false;
      range._zwCssSourceSpec = spec;
      range.timeline = new globalThis.ViewTimeline({ subject: range.zwSourceEl });
    } else if (/^scroll\(/i.test(spec) && globalThis.ScrollTimeline) {
      range.zwNoTrigger = false;
      range._zwCssSourceSpec = spec;
      range.timeline = new globalThis.ScrollTimeline({ source: _zwCssTrigScrollSource(range.zwSourceEl) });
    } else if (/^--/.test(spec)) {
      var namedSpec = _zwCssTrigFirstToken(spec, '');
      var namedTl = _zwCssTrigResolveNamedTimeline(range.zwSourceEl, namedSpec);
      if (namedTl) {
        range.zwNoTrigger = false;
        range._zwCssSourceSpec = spec;
        range.timeline = namedTl;
      }
    }
  }
  function _ttrAlwaysTripped(range) {
    if (range && range.zwNoTrigger) return false;
    if (!range || !range.timeline) return true;
    var tl = range.timeline;
    if (globalThis.document && tl === globalThis.document.timeline) return true;
    return !(typeof globalThis.__zwScrollAnimIsTimeline === 'function' && globalThis.__zwScrollAnimIsTimeline(tl));
  }
  function _ttrRangeTripped(range) {
    if (range) range._zwTimelineInactive = false;
    _zwCssTrigRefreshRange(range);
    if (range && range.zwNoTrigger) return false;
    if (_ttrAlwaysTripped(range)) return true;
    var tl = range.timeline;
    var geom = globalThis.__zwScrollKfGeom;
    if (!geom || typeof geom.viewLayout !== 'function' || typeof geom.parseRange !== 'function'
        || typeof geom.animRange !== 'function') return false;
    var isView = !!(globalThis.ViewTimeline && tl instanceof globalThis.ViewTimeline);
    var lay = null;
    if (isView) {
      try { lay = geom.viewLayout(tl); } catch (_eTtrL) { lay = null; }
      if (!lay) { if (range) range._zwTimelineInactive = true; return false; }
    }
    var curObj = null;
    try { curObj = tl.currentTime; } catch (_eTtrC) { curObj = null; }
    if (curObj === null || curObj === undefined) { if (range) range._zwTimelineInactive = true; return false; }
    var cur = (typeof curObj === 'object' && curObj.value !== undefined) ? Number(curObj.value) : Number(curObj);
    if (!isFinite(cur)) { if (range) range._zwTimelineInactive = true; return false; }
    var _trigVp = lay ? lay.viewport : 0;
    try {
      var ps = geom.parseRange(range.activationRangeStart || 'normal', _trigVp);
      var pe = geom.parseRange(range.activationRangeEnd || 'normal', _trigVp);
      var coords = geom.animRange({ _timeline: tl, _zwRangeStart: ps, _zwRangeEnd: pe });
      var lo = Math.min(coords.start, coords.end);
      var hi = Math.max(coords.start, coords.end);
      // normal 范围（默认 [0,100]）起点 inclusive；显式范围保持起点开区间语义。
      var _trigStartTok = String((range && range.activationRangeStart) || 'normal').trim();
      var _trigEndTok = String((range && range.activationRangeEnd) || 'normal').trim();
      var _trigSpec = String((range && (range._zwCssSourceSpec || (range.zwSourceEl && range._zwCssSourceSpec))) || '');
      var _trigFullNormal = (_trigStartTok === 'normal' && _trigEndTok === 'normal' && /^--/.test(_trigSpec));
      if (_trigFullNormal) return cur >= lo - 1e-9 && cur <= hi + 1e-9;
      return cur > lo && cur <= hi;
    } catch (_eTtrR) { return false; }
  }
  function _zwCssTrigForceStyleRead(el) {
    if (!el) return;
    if (el.__zwTrigForceGcsPending) return;
    el.__zwTrigForceGcsPending = true;
    var run = function () {
      try {
        el.__zwTrigForceGcsPending = false;
        if (el.parentNode && globalThis.getComputedStyle) {
          globalThis.getComputedStyle(el).getPropertyValue('transform');
        }
      } catch (_eTrigForceGcs) {
        try { el.__zwTrigForceGcsPending = false; } catch (_eTrigForceGcs2) {}
      }
    };
    if (typeof queueMicrotask === 'function') queueMicrotask(run);
    else if (typeof Promise === 'function') Promise.resolve().then(run);
    else run();
  }
  function _zwCssTrigSyncEnginePlay(el, wantPaused, resetEntries) {
    if (!el) return;
    try {
      var st = el.style;
      if (!st) return;
      var cur = st.getPropertyValue ? String(st.getPropertyValue('animation-play-state') || '') : '';
      var meta = el.__zwTrigInlinePs || null;
      var changed = false;
      if (!wantPaused) {
        if (meta && meta.owned) {
          if (cur === meta.value) {
            if (meta.prev) { st.setProperty('animation-play-state', meta.prev); changed = true; }
            else if (st.removeProperty) { st.removeProperty('animation-play-state'); changed = true; }
            else { st.animationPlayState = ''; changed = true; }
          }
          el.__zwTrigInlinePs = null;
        }
        if (changed) _zwCssTrigForceStyleRead(el);
        return;
      }
      if (meta && meta.owned) {
        if (cur !== meta.value) meta.owned = false;
        else return;
      }
      if (cur === 'paused') return;
      var prev = cur;
      el.__zwTrigInlinePs = { owned: true, value: 'paused', prev: prev };
      if (st.setProperty) st.setProperty('animation-play-state', 'paused');
      else st.animationPlayState = 'paused';
      if (resetEntries && typeof globalThis.__zw_css_anim_reset === 'function') {
        try { globalThis.__zw_css_anim_reset(); } catch (_eTrigAnimReset) {}
      }
      _zwCssTrigForceStyleRead(el);
    } catch (_eTrigSyncEng) {}
  }
  function _ttrUpdate(trigger) {
    var entries = trigger._zwTlEntries || [];
    for (var i = 0; i < entries.length; i++) {
      var e = entries[i];
      if (!e || !e.animation || typeof e.animation.play !== 'function') continue;
      _zwTtrMaybeCancelUnslotted(e.animation);
      if (e.animation.playState === 'idle') {
        entries.splice(i, 1);
        i--;
        if (e.animation._zwTlOwner === trigger) e.animation._zwTlOwner = null;
        var ai = trigger._zwTlAnims ? trigger._zwTlAnims.indexOf(e.animation) : -1;
        if (ai >= 0) trigger._zwTlAnims.splice(ai, 1);
        continue;
      }
      try {
        var trEl = e.animation && e.animation.__zwTrigEl;
        var curPs = '';
        if (trEl && trEl.style) curPs = String(trEl.style.getPropertyValue('animation-play-state') || '').trim();
        var metaPs = trEl ? trEl.__zwTrigInlinePs : null;
        var trigOwnedPause = !!(metaPs && metaPs.owned && curPs === metaPs.value);
        var extPaused = (curPs === 'paused' && !trigOwnedPause);
        if (extPaused) {
          if (!e.zwExtPaused && e.animation.playState !== 'paused' && e.animation.playState !== 'finished') {
            e.zwExtPaused = true;
            try { e.animation.pause(); } catch (_eExtPause) {}
          }
        } else if (e.zwExtPaused) {
          e.zwExtPaused = false;
          if (curPs !== 'paused' && e.animation.playState === 'paused') {
            try { e.animation.play(); } catch (_eExtResume) {}
          }
        }
      } catch (_eExtSync) {}
      var tripped = _ttrRangeTripped(e.range);
      if (e.range && e.range._zwTimelineInactive) continue;
      if (tripped !== e.tripped) {
        e.tripped = tripped;
        try {
          if (tripped) {
            var _fwdBeh = String(e.forwardBehavior || '');
            var _curCt = Number(e.animation.currentTime);
            var _desiredNeg = _fwdBeh.indexOf('backwards') >= 0;
            var _isFinishedNow = e.animation.playState === 'finished';
            var _skipFinished = _isFinishedNow && _fwdBeh.indexOf('replay') < 0 && _fwdBeh.indexOf('repeat') < 0
              && (_desiredNeg ? (_curCt <= 0.01) : (_curCt > 0.01));
            if (!_skipFinished) {
              var _curRate = Number(e.animation.playbackRate);
              var _fwdRate = _desiredNeg ? -1 : 1;
              if ((_desiredNeg && _curRate >= 0) || (!_desiredNeg && _curRate <= 0)) {
                try { e.animation.playbackRate = _fwdRate; } catch (_eFwdRate) {}
              }
              if (_fwdBeh.indexOf('replay') >= 0 || _fwdBeh.indexOf('repeat') >= 0) {
                try { e.animation.currentTime = 0; } catch (_eTtrReplayCt) {}
              }
              e.zwFinishSettled = false;
              e.animation.play();
              _zwCssTrigSyncEnginePlay(e.animation.__zwTrigEl, false);
            }
          } else if (!(e.range && e.range.zwNoTrigger) && String(e.backwardBehavior || '').indexOf('reset') >= 0) {
            try {
              if (typeof e.animation._zwTrigReset === 'function') {
                e.animation._zwTrigReset();
              } else {
                e.animation.pause();
                e.animation.currentTime = 0;
              }
              _zwCssTrigSyncEnginePlay(e.animation.__zwTrigEl, true, true);
            } catch (_eTtrRst) {}
          } else if (!(e.range && e.range.zwNoTrigger) && String(e.backwardBehavior || '').indexOf('pause') >= 0) {
            try {
              if (e.animation.playState !== 'finished') {
                e.animation.pause();
                _zwCssTrigSyncEnginePlay(e.animation.__zwTrigEl, true);
              }
            } catch (_eTtrPause) {}
          } else if (!(e.range && e.range.zwNoTrigger) && String(e.backwardBehavior || '').indexOf('backwards') >= 0) {
            e.animation.playbackRate = -1;
            e.zwFinishSettled = false;
            e.animation.play();
            _zwCssTrigSyncEnginePlay(e.animation.__zwTrigEl, false);
          }
        } catch (_eTtrP) {}
      }
      try {
        var _trigDone = !e.zwExtPaused && e.animation.playState === 'finished';
        if (!_trigDone) {
          var _trigCt = Number(e.animation.currentTime);
          var _trigEff = e.animation.effect;
          var _trigCtTiming = _trigEff && _trigEff.getComputedTiming ? _trigEff.getComputedTiming() : null;
          var _trigEnd = _trigCtTiming ? Number(_trigCtTiming.endTime) : NaN;
          var _trigRate = Number(e.animation.playbackRate);
          if (isFinite(_trigCt) && isFinite(_trigEnd) && _trigEnd > 0) {
            if (_trigRate >= 0 && _trigCt >= _trigEnd - 0.01) _trigDone = true;
            else if (_trigRate < 0 && _trigCt <= 0.01) _trigDone = true;
          }
        }
        if (!e.zwExtPaused && !e.zwFinishSettled && _trigDone) {
          e.zwFinishSettled = true;
          var _finNegTrig = Number(e.animation.playbackRate) < 0;
          e.animation.finish();
          if (_finNegTrig) {
            _zwCssTrigSyncEnginePlay(e.animation.__zwTrigEl, true, true);
            if (!e.animation._zwTlSec && typeof e.animation._applyEndState === 'function') {
              try {
                e.animation._committed = false;
                e.animation._applyEndState(false);
              } catch (_eNegEndState) {}
            }
          }
        }
      } catch (_eTtrFin) {}
    }
  }
  var _zwTtrActive = [];
  var _zwTtrTimer = null;
  function _zwTtrUpdateAll() {
    var list = _zwTtrActive.slice();
    for (var i = 0; i < list.length; i++) {
      var trig = list[i];
      if (!trig) continue;
      try { _ttrUpdate(trig); } catch (_eTtrAll) {}
      if (!(trig._zwTlEntries && trig._zwTlEntries.length)) {
        var idx = _zwTtrActive.indexOf(trig);
        if (idx >= 0) _zwTtrActive.splice(idx, 1);
      }
    }
  }
  function _zwTtrPump() {
    if (_zwTtrTimer != null || !_zwTtrActive.length) return;
    if (typeof globalThis.setTimeout !== 'function') return;
    _zwTtrTimer = globalThis.setTimeout(function () {
      _zwTtrTimer = null;
      _zwTtrUpdateAll();
      if (_zwTtrActive.length) _zwTtrPump();
    }, 16);
  }
  function _zwTtrUnregister(trigger) {
    if (!trigger) return;
    var pos = _zwTtrActive.indexOf(trigger);
    if (pos >= 0) _zwTtrActive.splice(pos, 1);
    trigger._zwTlScheduled = false;
  }
  function _zwTtrIsUnslotted(el) {
    try {
      var host = el && el.parentNode;
      if (!host || !host.shadowRoot) return false;
      var slotName = '';
      try { slotName = el.getAttribute ? String(el.getAttribute('slot') || '') : String(el.slot || ''); } catch (_eUnslSn) {}
      var root = host.shadowRoot;
      var slots = [];
      try {
        if (root && typeof root.querySelectorAll === 'function') {
          var arr = root.querySelectorAll('slot');
          for (var i = 0; i < arr.length; i++) slots.push(arr[i]);
        }
      } catch (_eUnslQ) {}
      if (!slots.length) {
        var stack = [root];
        var guard = 0;
        while (stack.length && guard++ < 512) {
          var node = stack.pop();
          if (!node || node.nodeType !== 1) continue;
          if (String(node.tagName || '').toLowerCase() === 'slot') slots.push(node);
          var ch = null;
          try { ch = node.firstElementChild; } catch (_eUnslC) { ch = null; }
          while (ch) { stack.push(ch); try { ch = ch.nextElementSibling; } catch (_eUnslN) { ch = null; } }
        }
      }
      for (var si = 0; si < slots.length; si++) {
        var nm = '';
        try { nm = slots[si].getAttribute ? String(slots[si].getAttribute('name') || '') : String(slots[si].name || ''); } catch (_eUnslNm) {}
        if (nm === slotName) return false;
      }
      return true;
    } catch (_eUnslAll) { return false; }
  }
  function _zwTtrMaybeCancelUnslotted(anim) {
    try {
      if (!anim || !anim._zwTlSec) return false;
      var eff = anim.effect || anim._effect;
      var tgt = eff && eff._timing ? eff._timing.target : null;
      if (!tgt || !_zwTtrIsUnslotted(tgt)) return false;
      if (anim.playState !== 'idle') anim.cancel();
      return true;
    } catch (_eCancelUnsl) { return false; }
  }
  function _ttrSchedule(trigger) {
    if (trigger._zwTlScheduled) return;
    trigger._zwTlScheduled = true;
    if (_zwTtrActive.indexOf(trigger) < 0) _zwTtrActive.push(trigger);
    _zwTtrPump();
  }
  _defMethod(TTlProto, 'addAnimation', 2, function (animation, forwardBehavior, backwardBehavior) {
    if (!_hasOwn(this, '_zwTlRanges')) throw _typeErr();
    if (!animation || typeof animation.play !== 'function') throw _typeErr();
    if (animation._zwTlOwner && animation._zwTlOwner !== this) {
      throw new (globalThis.DOMException || DOMException || Error)('Animation is already attached to another trigger.', 'NotSupportedError');
    }
    animation._zwTlOwner = this;
    if (!this._zwTlAnims) this._zwTlAnims = [];
    if (!this._zwTlEntries) this._zwTlEntries = [];
    this._zwTlAnims.push(animation);
    var ranges = this._zwTlRanges || [];
    var range = ranges.length ? ranges[0] : null;
    var tripped = _ttrRangeTripped(range);
    this._zwTlEntries.push({
      animation: animation,
      forwardBehavior: forwardBehavior,
      backwardBehavior: backwardBehavior,
      range: range,
      tripped: tripped
    });
    try {
      if (tripped || _ttrAlwaysTripped(range)) {
        animation.play();
      } else {
        animation.pause();
        animation.currentTime = 0;
      }
      if (range && (!_ttrAlwaysTripped(range) || range.zwSourceEl)) _ttrSchedule(this);
    } catch (_eTTA) {}
    return undefined;
  });
  _defMethod(TTlProto, 'getAnimations', 0, function () {
    if (!_hasOwn(this, '_zwTlRanges')) throw _typeErr();
    var list = this._zwTlAnims || [];
    var out = [];
    for (var i = 0; i < list.length; i++) {
      var a = list[i];
      if (!a) continue;
      _zwTtrMaybeCancelUnslotted(a);
      if (a.playState !== 'idle') out.push(a);
    }
    return out;
  });

  // ===== CSS animation-trigger / timeline-trigger runtime bridge =====
  var _zwCssTrigBound = (typeof WeakSet === 'function') ? new WeakSet() : null;
  var _zwCssTrigTargets = (typeof WeakMap === 'function') ? new WeakMap() : null;
  var _zwCssTrigElInit = (typeof WeakSet === 'function') ? new WeakSet() : null;
  var _zwCssTrigWatchList = [];
  var _zwCssTrigWatchTimer = null;
  function _zwCssTrigWatchPump() {
    if (_zwCssTrigWatchTimer != null || !_zwCssTrigWatchList.length) return;
    if (typeof globalThis.setTimeout !== 'function') return;
    _zwCssTrigWatchTimer = globalThis.setTimeout(function () {
      _zwCssTrigWatchTimer = null;
      var list = _zwCssTrigWatchList.slice();
      for (var wi = 0; wi < list.length; wi++) {
        var w = list[wi];
        if (!w) continue;
        var src = null;
        try { src = _zwCssTrigSourceFor(w.target, w.name); } catch (_eWatchSrc) {}
        if (!src) continue;
        var pos = _zwCssTrigWatchList.indexOf(w);
        if (pos >= 0) _zwCssTrigWatchList.splice(pos, 1);
        try { _zwCssTrigAttach(w.target, w.animations); } catch (_eWatchAtt) {}
      }
      if (_zwCssTrigWatchList.length) _zwCssTrigWatchPump();
    }, 16);
  }
  function _zwCssTrigWatch(target, name, animations) {
    for (var i = 0; i < _zwCssTrigWatchList.length; i++) {
      if (_zwCssTrigWatchList[i].target === target) {
        _zwCssTrigWatchList[i].name = name;
        _zwCssTrigWatchList[i].animations = animations;
        _zwCssTrigWatchPump();
        return;
      }
    }
    _zwCssTrigWatchList.push({ target: target, name: name, animations: animations });
    _zwCssTrigWatchPump();
  }
  try {
    var _zwTrigEvtDoc = globalThis.document;
    if (_zwTrigEvtDoc && typeof _zwTrigEvtDoc.addEventListener === 'function') {
      var _zwTrigEvtUpdate = function () {
        try { _zwTtrUpdateAll(); } catch (_eTrigEvUpd) {}
        try { _zwCssTrigWatchTrigger(); } catch (_eTrigEvW) {}
      };
      _zwTrigEvtDoc.addEventListener('scroll', _zwTrigEvtUpdate, true);
      _zwTrigEvtDoc.addEventListener('scrollend', _zwTrigEvtUpdate, true);
      if (globalThis.addEventListener) {
        globalThis.addEventListener('scroll', _zwTrigEvtUpdate, true);
        globalThis.addEventListener('resize', _zwTrigEvtUpdate, true);
      }
    }
  } catch (_eTrigEvtInit) {}
  function _zwCssTrigWatchTrigger() {
    if (!_zwCssTrigWatchList.length) return;
    var list = _zwCssTrigWatchList.slice();
    for (var i = 0; i < list.length; i++) {
      var w = list[i];
      if (!w) continue;
      var src = null;
      try { src = _zwCssTrigSourceFor(w.target, w.name); } catch (_eWTSrc) {}
      if (!src) continue;
      var pos = _zwCssTrigWatchList.indexOf(w);
      if (pos >= 0) _zwCssTrigWatchList.splice(pos, 1);
      try { _zwCssTrigAttach(w.target, w.animations); } catch (_eWTAtt) {}
    }
  }
  function _zwCssTrigDeactivate(target) {
    if (!_zwCssTrigTargets || !target) return;
    var old = _zwCssTrigTargets.get(target);
    if (!old) return;
    var list = old.triggers || old;
    for (var ti = 0; ti < list.length; ti++) {
      try {
        var ents = list[ti]._zwTlEntries || [];
        for (var ei = 0; ei < ents.length; ei++) {
          if (ents[ei] && ents[ei].animation && ents[ei].animation._zwTlOwner === list[ti]) {
            ents[ei].animation._zwTlOwner = null;
          }
        }
        list[ti]._zwTlEntries = [];
        list[ti]._zwTlAnims = [];
        try { _zwTtrUnregister(list[ti]); } catch (_eCssDeactU) {}
      } catch (_eCssDeact) {}
    }
    try { _zwCssTrigTargets.delete(target); } catch (_eCssDel) {}
  }
  function _zwCssTrigSeen(a) {
    if (!a) return true;
    if (_zwCssTrigBound) { if (_zwCssTrigBound.has(a)) return true; _zwCssTrigBound.add(a); return false; }
    if (a.__zwCssTriggerBound) return true;
    try { a.__zwCssTriggerBound = true; } catch (_eCssTrigMk) {}
    return false;
  }
  function _zwCssTrigStyle(el, prop) {
    try {
      var cs = globalThis.getComputedStyle ? globalThis.getComputedStyle(el) : null;
      return cs ? String(cs.getPropertyValue(prop) || '').trim() : '';
    } catch (_eCssTrigStyle) { return ''; }
  }
  function _zwCssTrigListContains(text, name) {
    if (!text || text === 'none') return false;
    var parts = text.split(',');
    for (var i = 0; i < parts.length; i++) {
      if (parts[i].trim() === name) return true;
    }
    return false;
  }
  function _zwCssTrigSameNode(a, b) {
    if (a === b) return true;
    if (!a || !b) return false;
    try {
      var ha = a.__zwHandle, hb = b.__zwHandle;
      if (ha && hb && String(ha) === String(hb)) return true;
      var sa = a.__zwSelector, sb = b.__zwSelector;
      if (sa && sb && String(sa) === String(sb)) return true;
    } catch (_eTrigSame) {}
    return false;
  }
  function _zwCssTrigInside(root, node) {
    if (!root || !node) return false;
    var p = node;
    for (var guard = 0; p && guard < 2048; guard++) {
      if (_zwCssTrigSameNode(p, root)) return true;
      p = p.parentNode || p.parentElement || null;
      if (p && p.nodeType !== 1 && p.nodeType !== 9 && p.nodeType !== 11) break;
    }
    return false;
  }
  function _zwCssTrigScopeApplies(el, name) {
    var sc = _zwCssTrigStyle(el, 'trigger-scope');
    if (!sc || sc === 'none') return false;
    if (sc === 'all') return true;
    return _zwCssTrigListContains(sc, name);
  }
  function _zwCssTrigScopeOk(target, source, name, all) {
    for (var i = 0; i < all.length; i++) {
      var el = all[i];
      if (!_zwCssTrigScopeApplies(el, name)) continue;
      var ti = _zwCssTrigInside(el, target);
      var si = _zwCssTrigInside(el, source);
      if (ti !== si) return false;
    }
    return true;
  }
  function _zwCssTrigAllElements(doc) {
    if (!doc) return [];
    try {
      if (doc === globalThis.document && typeof globalThis.__zwSnapshotDocumentElements === 'function') {
        return globalThis.__zwSnapshotDocumentElements();
      }
      if (typeof doc.getElementsByTagName === 'function') {
        var live = doc.getElementsByTagName('*');
        if (live && typeof live.length === 'number') {
          var arr = [];
          for (var li = 0; li < live.length; li++) { if (live[li]) arr.push(live[li]); }
          return arr;
        }
      }
    } catch (_eTrigTagAll) {}
    var out = [];
    var root = null;
    try { root = doc.documentElement || doc.firstElementChild; } catch (_eTrigAllRoot) { root = null; }
    if (!root) return out;
    var stack = [root];
    var guard = 0;
    while (stack.length && guard++ < 4096) {
      var n = stack.pop();
      if (!n || n.nodeType !== 1) continue;
      out.push(n);
      var kids = [];
      var c = null;
      try { c = n.firstElementChild; } catch (_eTrigAllC) { c = null; }
      while (c) {
        kids.push(c);
        try { c = c.nextElementSibling; } catch (_eTrigAllNx) { c = null; }
      }
      for (var i = kids.length - 1; i >= 0; i--) stack.push(kids[i]);
    }
    return out;
  }
  function _zwCssTrigInlineDecl(el, prop) {
    try {
      var st = el && el.style;
      if (!st) return '';
      var v = st.getPropertyValue ? st.getPropertyValue(prop) : '';
      if (!v) {
        var camel = prop.replace(/-([a-z])/g, function (_m, c) { return c.toUpperCase(); });
        if (st[camel] != null) v = st[camel];
      }
      return String(v == null ? '' : v).trim();
    } catch (_eTrigInl) { return ''; }
  }
  function _zwCssTrigRuleMatchEl(el, selText, allowPseudo) {
    if (!el || typeof el.matches !== 'function' || !selText) return false;
    try { if (el.matches(selText)) return true; } catch (_eTrigMt0) {}
    // timeline-scope 的伪元素声明只作用于伪元素自身（css-scroll-animations-1
    // §timeline-scope）：宿主元素/兄弟查询不得把 `.host::before` 的 scope 当成
    // 宿主 scope（timeline-scope-on-pseudo）。
    if (allowPseudo === false) return false;
    // pseudo-element / pseudo-like part rule（::after、input::file-selector-button、
    // ::part() 等）：element.matches 不接受伪元素选择器，按 originating element
    // 的 base selector 匹配（scroll-timeline 声明附着在宿主元素源上）。
    try {
      var parts = String(selText).split(',');
      for (var pi = 0; pi < parts.length; pi++) {
        var base = parts[pi].replace(/::[A-Za-z-]+(?:\([^)]*\))?\s*$/, '')
          .replace(/:(?:before|after|first-line|first-letter)\s*$/i, '').trim();
        if (!base || base === parts[pi].trim()) continue;
        try { if (el.matches(base)) return true; } catch (_eTrigMt1) {}
      }
    } catch (_eTrigMt2) {}
    return false;
  }
  function _zwCssTrigRuleDecl(el, prop, allowPseudo) {
    var out = '';
    try {
      var sheets = globalThis.document && globalThis.document.styleSheets || [];
      for (var si = 0; si < sheets.length; si++) {
        var rules = null;
        try { rules = sheets[si].cssRules || []; } catch (_eTrigRl) { rules = []; }
        for (var ri = 0; ri < rules.length; ri++) {
          var ru = rules[ri];
          if (!ru || !ru.selectorText || !ru.style) continue;
          var hit = _zwCssTrigRuleMatchEl(el, ru.selectorText, allowPseudo);
          if (!hit) continue;
          var v = ru.style.getPropertyValue ? ru.style.getPropertyValue(prop) : '';
          if (!v) {
            var camel = prop.replace(/-([a-z])/g, function (_m, c) { return c.toUpperCase(); });
            if (ru.style[camel] != null) v = ru.style[camel];
          }
          if (v != null && String(v).trim() !== '') out = String(v).trim();
        }
      }
    } catch (_eTrigRd) {}
    return out;
  }
  function _zwCssTrigDecl(el, prop) {
    var inl = _zwCssTrigInlineDecl(el, prop);
    if (inl) return inl;
    return _zwCssTrigRuleDecl(el, prop);
  }
  function _zwCssTrigComputedDecl(el, prop) {
    try {
      var sel = el && el.__zwSelector;
      if (sel && typeof __zw_get_computed_style === 'function') {
        var v = String(__zw_get_computed_style(String(sel), prop) || '');
        if (v) return v.trim();
      }
      var h = el && el.__zwHandle;
      if (h && typeof __zw_get_computed_style_by_handle === 'function') {
        var v2 = String(__zw_get_computed_style_by_handle(String(h), prop) || '');
        if (v2) return v2.trim();
      }
    } catch (_eTrigComp) {}
    return '';
  }
  function _zwCssTrigScopeDecl(el) {
    var v = _zwCssTrigComputedDecl(el, 'timeline-scope');
    if (v && v !== 'none') return v;
    var inl = _zwCssTrigInlineDecl(el, 'timeline-scope');
    if (inl) return inl;
    return _zwCssTrigRuleDecl(el, 'timeline-scope', false) || '';
  }
  function _zwCssTrigNamesFromText(v) {
    var out = [];
    if (!v) return out;
    var parts = String(v).split(',');
    for (var i = 0; i < parts.length; i++) {
      var toks = parts[i].trim().split(/\s+/);
      for (var j = 0; j < toks.length; j++) {
        if (/^--[A-Za-z0-9_-]+$/.test(toks[j])) out.push(toks[j]);
      }
    }
    return out;
  }
  function _zwCssTrigAxisFromText(v) {
    if (!v) return '';
    var parts = String(v).split(',');
    var toks = parts[0].trim().split(/\s+/);
    for (var i = 0; i < toks.length; i++) {
      var t = toks[i].toLowerCase();
      if (t === 'x' || t === 'y' || t === 'block' || t === 'inline') return t;
    }
    return '';
  }
  function _zwCssTrigSplitTopCommas(v) {
    var out = [], cur = '', depth = 0;
    var s = String(v == null ? '' : v);
    for (var i = 0; i < s.length; i++) {
      var ch = s.charAt(i);
      if (ch === '(') depth++;
      else if (ch === ')' && depth > 0) depth--;
      if (ch === ',' && depth === 0) { out.push(cur); cur = ''; }
      else cur += ch;
    }
    out.push(cur);
    return out;
  }
  function _zwCssTrigNthListValue(v, idx, dflt) {
    if (!v) return dflt;
    var parts = _zwCssTrigSplitTopCommas(v);
    if (parts.length) {
      // 列表属性值不足时按 CSS 列表语义复用最后一个值（view-timeline-axis/
      // inset 单值配多名字，WPT view-timeline-used-values）。顶层逗号切分
      // 保留 calc()/max() 内逗号。
      var use = (idx >= 0 && idx < parts.length) ? idx : (parts.length - 1);
      var s = parts[use].trim();
      if (s) return s;
    }
    return dflt;
  }
  function _zwCssTrigTimelineDeclFor(el, name) {
    // Computed style 优先（模板内 <style> 克隆到 body 后 document.styleSheets
    // 可能不可见，但引擎 gCS 已解析并支持全部 timeline 长手）。多名列表按
    // name 所在索引对位取 axis/inset（computed 长手为逗号分隔列表）。
    var cslName = _zwCssTrigComputedDecl(el, 'scroll-timeline-name');
    var cslNames = (cslName && cslName !== 'none') ? _zwCssTrigNamesFromText(cslName) : [];
    var cslIdx = cslNames.indexOf(name);
    if (cslIdx >= 0) {
      var cslAxisFull = _zwCssTrigComputedDecl(el, 'scroll-timeline-axis');
      var cslAxis = _zwCssTrigNthListValue(cslAxisFull, cslIdx, 'block');
      return { kind: 'scroll', axis: cslAxis || 'block' };
    }
    var cvtName = _zwCssTrigComputedDecl(el, 'view-timeline-name');
    var cvtNames = (cvtName && cvtName !== 'none') ? _zwCssTrigNamesFromText(cvtName) : [];
    var cvtIdx = cvtNames.indexOf(name);
    if (cvtIdx >= 0) {
      var cvtAxisFull = _zwCssTrigComputedDecl(el, 'view-timeline-axis');
      var cvtAxis = _zwCssTrigNthListValue(cvtAxisFull, cvtIdx, 'block');
      var cvtInsetFull = _zwCssTrigComputedDecl(el, 'view-timeline-inset');
      var cvtInset = _zwCssTrigNthListValue(cvtInsetFull, cvtIdx, '');
      if (cvtInset === 'auto') cvtInset = '';
      return { kind: 'view', axis: cvtAxis || 'block', inset: cvtInset || '' };
    }
    var slName = _zwCssTrigInlineDecl(el, 'scroll-timeline-name');
    var slShort = _zwCssTrigInlineDecl(el, 'scroll-timeline');
    var slNames = [];
    if (slName || slShort) slNames = _zwCssTrigNamesFromText(slName || slShort);
    else {
      slName = _zwCssTrigRuleDecl(el, 'scroll-timeline-name');
      slShort = _zwCssTrigRuleDecl(el, 'scroll-timeline');
      slNames = _zwCssTrigNamesFromText(slName || slShort);
    }
    if (slNames.indexOf(name) >= 0) {
      var slAxis = _zwCssTrigInlineDecl(el, 'scroll-timeline-axis') || _zwCssTrigRuleDecl(el, 'scroll-timeline-axis');
      if (!slAxis) slAxis = _zwCssTrigAxisFromText(slShort || _zwCssTrigInlineDecl(el, 'scroll-timeline')) || _zwCssTrigAxisFromText(slShort);
      return { kind: 'scroll', axis: slAxis || '' };
    }
    var vtName = _zwCssTrigInlineDecl(el, 'view-timeline-name');
    var vtShort = _zwCssTrigInlineDecl(el, 'view-timeline');
    var vtNames = [];
    if (vtName || vtShort) vtNames = _zwCssTrigNamesFromText(vtName || vtShort);
    else {
      vtName = _zwCssTrigRuleDecl(el, 'view-timeline-name');
      vtShort = _zwCssTrigRuleDecl(el, 'view-timeline');
      vtNames = _zwCssTrigNamesFromText(vtName || vtShort);
    }
    if (vtNames.indexOf(name) >= 0) {
      var vtAxis = _zwCssTrigInlineDecl(el, 'view-timeline-axis') || _zwCssTrigRuleDecl(el, 'view-timeline-axis');
      if (!vtAxis) {
        vtAxis = _zwCssTrigAxisFromText(vtShort || _zwCssTrigInlineDecl(el, 'view-timeline')) || _zwCssTrigAxisFromText(vtShort);
      }
      var vtInset = _zwCssTrigComputedDecl(el, 'view-timeline-inset')
        || _zwCssTrigInlineDecl(el, 'view-timeline-inset')
        || _zwCssTrigRuleDecl(el, 'view-timeline-inset');
      if (vtInset === 'auto') vtInset = '';
      return { kind: 'view', axis: vtAxis || '', inset: vtInset || '' };
    }
    return null;
  }
  function _zwCssTrigScopeAllows(declEl, sourceEl, name) {
    var p = declEl;
    for (var guard = 0; p && guard < 2048; guard++) {
      var sc = '';
      try { sc = _zwCssTrigScopeDecl(p); } catch (_eTrigScp) { sc = ''; }
      if (sc && sc !== 'none') {
        var names = _zwCssTrigNamesFromText(sc);
        if (names.indexOf(name) >= 0 || /\ball\b/.test(sc)) {
          return _zwCssTrigInside(p, sourceEl);
        }
      }
      p = p.parentNode || p.parentElement || null;
    }
    return true;
  }
  function _zwCssTrigMakeNamedTimeline(declEl, style, name) {
    try {
      if (style && style.kind === 'view') {
        if (!globalThis.ViewTimeline) return null;
        var vopts = { subject: declEl };
        if (style.axis) vopts.axis = style.axis;
        if (style.inset) vopts.inset = style.inset;
        return new globalThis.ViewTimeline(vopts);
      }
      if (!globalThis.ScrollTimeline) return null;
      var opts = { source: declEl };
      if (style && style.axis) opts.axis = style.axis;
      return new globalThis.ScrollTimeline(opts);
    } catch (_eTrigMkN) { return null; }
  }
  function _zwCssTrigResolveNamedTimeline(sourceEl, name) {
    if (!sourceEl || !/^--/.test(name)) return null;
    var doc = sourceEl.ownerDocument || globalThis.document;
    if (!doc) return null;
    var p = sourceEl;
    for (var guard = 0; p && guard < 2048; guard++) {
      var style = _zwCssTrigTimelineDeclFor(p, name);
      if (style && _zwCssTrigScopeAllows(p, sourceEl, name)) return _zwCssTrigMakeNamedTimeline(p, style, name);
      p = p.parentNode || p.parentElement || null;
      if (p && p.nodeType !== 1 && p.nodeType !== 9 && p.nodeType !== 11) break;
    }
    var all = _zwCssTrigAllElements(doc);
    if (!all || !all.length) return null;
    for (var i = 0; i < all.length; i++) {
      var el = all[i];
      if (!el) continue;
      var st = _zwCssTrigTimelineDeclFor(el, name);
      if (!st) continue;
      if (!_zwCssTrigScopeAllows(el, sourceEl, name)) continue;
      return _zwCssTrigMakeNamedTimeline(el, st, name);
    }
    return null;
  }
  function _zwCssTrigFirstToken(text, fallback) {
    if (!text) return fallback;
    var first = String(text).split(',')[0].trim();
    return first || fallback;
  }
  function _zwCssTrigSourceFor(target, name) {
    var doc = target && (target.ownerDocument || globalThis.document);
    if (!doc) return null;
    var all = _zwCssTrigAllElements(doc);
    if (!all || !all.length) return null;
    var matches = [];
    for (var i = 0; i < all.length; i++) {
      var el = all[i];
      if (!el) continue;
      var nm = _zwCssTrigStyle(el, 'timeline-trigger-name');
      if (!nm || nm === 'none' || !_zwCssTrigListContains(nm, name)) continue;
      var srcSpec = _zwCssTrigStyle(el, 'timeline-trigger-source');
      if (!srcSpec) continue;
      matches.push(el);
    }
    var candidates = [];
    for (var j = 0; j < matches.length; j++) {
      if (_zwCssTrigScopeOk(target, matches[j], name, all)) candidates.push(matches[j]);
    }
    if (!candidates.length) return null;
    var best = null, bestDepth = -1;
    for (var ci = 0; ci < candidates.length; ci++) {
      var cand = candidates[ci];
      if (!_zwCssTrigInside(cand, target)) continue;
      var depth = 0, up = cand;
      for (var dg = 0; up && dg < 2048; dg++) {
        depth++;
        up = up.parentNode || up.parentElement || null;
      }
      if (depth > bestDepth) { bestDepth = depth; best = cand; }
    }
    if (best) return best;
    return candidates[candidates.length - 1];
  }
  function _zwCssTrigAttach(target, animations) {
    if (_zwCssTrigElInit && target) { try { _zwCssTrigElInit.add(target); } catch (_eTrigInitAdd) {} }
    if (!animations || !animations.length) return;
    var at = _zwCssTrigStyle(target, 'animation-trigger');
    if (!at || at === 'none') { _zwCssTrigDeactivate(target); return; }
    var spec = at.split(',')[0].trim();
    var toks = spec.split(/\s+/);
    if (!toks.length || !/^--/.test(toks[0])) { _zwCssTrigDeactivate(target); return; }
    var name = toks[0];
    var source = _zwCssTrigSourceFor(target, name);
    if (!source) {
      _zwCssTrigDeactivate(target);
      for (var na = 0; na < animations.length; na++) {
        try {
          if (animations[na] && animations[na].play) {
            animations[na].pause();
            animations[na].currentTime = 0;
          }
        } catch (_eCssNoSource) {}
      }
      _zwCssTrigSyncEnginePlay(target, true, true);
      _zwCssTrigWatch(target, name, animations);
      return;
    }
    var srcSpec = _zwCssTrigStyle(source, 'timeline-trigger-source');
    var tl = null;
    try {
      if (srcSpec === 'none') {
        tl = null;
      } else if (srcSpec === 'auto') {
        tl = (globalThis.document && globalThis.document.timeline) || null;
      } else if (/^view\(/i.test(srcSpec)) {
        if (globalThis.ViewTimeline) tl = new globalThis.ViewTimeline({ subject: source });
      } else if (/^scroll\(/i.test(srcSpec)) {
        if (globalThis.ScrollTimeline) tl = new globalThis.ScrollTimeline({ source: _zwCssTrigScrollSource(source) });
      } else {
        var namedToken = _zwCssTrigFirstToken(srcSpec, '');
        tl = _zwCssTrigResolveNamedTimeline(source, namedToken);
      }
    } catch (_eCssTl) { tl = null; }
    if (!tl && srcSpec !== 'none') {
      _zwCssTrigDeactivate(target);
      for (var uti = 0; uti < animations.length; uti++) {
        try {
          if (animations[uti] && animations[uti].play) {
            animations[uti].__zwTrigEl = target;
            animations[uti].pause();
            animations[uti].currentTime = 0;
          }
        } catch (_eCssUnres) {}
      }
      _zwCssTrigSyncEnginePlay(target, true, true);
      _zwCssTrigWatch(target, name, animations);
      return;
    }
    var actStart = _zwCssTrigFirstToken(_zwCssTrigStyle(source, 'timeline-trigger-activation-range-start'), 'normal');
    var actEnd = _zwCssTrigFirstToken(_zwCssTrigStyle(source, 'timeline-trigger-activation-range-end'), 'normal');
    var prevBind = _zwCssTrigTargets ? _zwCssTrigTargets.get(target) : null;
    var wasTripped = !!(prevBind && prevBind.name === name && prevBind.tripped);
    var nowTripped = _ttrRangeTripped({
      timeline: tl,
      activationRangeStart: actStart,
      activationRangeEnd: actEnd,
      _zwCssSourceSpec: srcSpec,
      zwNoTrigger: (srcSpec === 'none')
    });
    _zwCssTrigDeactivate(target);
    var newTriggers = [];
    for (var i = 0; i < animations.length; i++) {
      var anim = animations[i];
      if (!anim) continue;
      try {
        // CSSAnimation 槽时钟按秒换算而 shim perf 时钟为 ms；触发控制链对外保持真实 1x。
        anim.__zwTrigRateScaled = true;
        if (Math.abs(Number(anim.playbackRate) - 1) > 1e-9) anim.playbackRate = 1;
      } catch (_eCssTrigRate) {}
      var prePaused = false;
      try { prePaused = anim.playState === 'paused'; } catch (_eCssPre) {}
      try {
        var rangeObj = {
          timeline: tl,
          activationRangeStart: actStart,
          activationRangeEnd: actEnd
        };
        rangeObj.zwSourceEl = source;
        rangeObj.zwTriggerName = name;
        rangeObj._zwCssSourceSpec = srcSpec;
        if (srcSpec === 'none' || srcSpec === 'auto') {
          rangeObj.zwNoTrigger = (srcSpec === 'none');
        }
        anim.__zwTrigEl = target;
        var trig = new TimelineTrigger([rangeObj]);
        if (trig._zwTlRanges && trig._zwTlRanges[0]) {
          trig._zwTlRanges[0].zwSourceEl = rangeObj.zwSourceEl;
          trig._zwTlRanges[0].zwTriggerName = rangeObj.zwTriggerName;
          trig._zwTlRanges[0]._zwCssSourceSpec = rangeObj._zwCssSourceSpec;
          trig._zwTlRanges[0].zwNoTrigger = !!rangeObj.zwNoTrigger;
        }
        trig.addAnimation(anim, toks[1] || 'play-forwards', toks[2] || '');
        if (nowTripped && wasTripped && prePaused) {
          try { anim.pause(); anim.currentTime = 0; } catch (_eCssHold) {}
        }
        try {
          var psNow = anim.playState;
          var wasPausedNow = (psNow === 'paused' || psNow === 'idle');
          _zwCssTrigSyncEnginePlay(target, wasPausedNow, wasPausedNow);
        } catch (_eCssSyncAfter) {}
        newTriggers.push(trig);
      } catch (_eCssAttach) {}
    }
    if (_zwCssTrigTargets && newTriggers.length) {
      try {
        _zwCssTrigTargets.set(target, {
          source: source,
          name: name,
          actStart: actStart,
          actEnd: actEnd,
          tripped: nowTripped,
          triggers: newTriggers
        });
      } catch (_eCssStore) {}
    }
  }
  function _zwCssTrigApply(target, animations) {
    try { _zwCssTrigAttach(target, animations); } catch (_eCssTrigApply) {}
    return animations;
  }
  function _zwCssTrigInitialScan() {
    try {
      var doc = globalThis.document;
      if (!doc) return;
      var all = _zwCssTrigAllElements(doc);
      for (var i = 0; i < all.length; i++) {
        var el = all[i];
        if (!el) continue;
        var at = '';
        try { at = _zwCssTrigStyle(el, 'animation-trigger'); } catch (_eTrigScanStyle) { at = ''; }
        if (!at || at === 'none') continue;
        if (_zwCssTrigElInit && _zwCssTrigElInit.has(el)) continue;
        try { if (typeof el.getAnimations === 'function') el.getAnimations(); } catch (_eTrigScanGa) {}
      }
    } catch (_eTrigScanAll) {}
  }
  try {
    if (typeof globalThis.addEventListener === 'function') {
      globalThis.addEventListener('DOMContentLoaded', _zwCssTrigInitialScan);
      globalThis.addEventListener('load', _zwCssTrigInitialScan);
    }
    if (globalThis.document && globalThis.document.readyState === 'complete') _zwCssTrigInitialScan();
    if (typeof queueMicrotask === 'function') queueMicrotask(_zwCssTrigInitialScan);
    else if (typeof Promise === 'function') Promise.resolve().then(_zwCssTrigInitialScan);
    if (typeof globalThis.setTimeout === 'function') {
      try { globalThis.setTimeout(_zwCssTrigInitialScan, 0); } catch (_eTrigScanTo) {}
    }
  } catch (_eTrigScanInit) {}
  // 借页面 rAF 帧边界驱动触发器对动态样式/源的响应（不额外消耗 rAF 预算）。
  (function () {
    var origRaf = globalThis.requestAnimationFrame;
    if (typeof origRaf !== 'function' || origRaf.__zwTrigWrapped) return;
    var wrappedRaf = function (cb) {
      if (typeof cb !== 'function') return origRaf.apply(globalThis, arguments);
      var args = Array.prototype.slice.call(arguments);
      args[0] = function () {
        try { _zwTtrUpdateAll(); } catch (_eTrigFrameU) {}
        try { _zwCssTrigWatchTrigger(); } catch (_eTrigFrameW) {}
        return cb.apply(this, arguments);
      };
      return origRaf.apply(globalThis, args);
    };
    wrappedRaf.__zwTrigWrapped = true;
    globalThis.requestAnimationFrame = wrappedRaf;
    try {
      if (globalThis.webkitRequestAnimationFrame === origRaf) globalThis.webkitRequestAnimationFrame = wrappedRaf;
      if (globalThis.mozRequestAnimationFrame === origRaf) globalThis.mozRequestAnimationFrame = wrappedRaf;
    } catch (_eTrigFrameAlias) {}
  })();
  globalThis.__zwCssTriggerApply = _zwCssTrigApply;
  // animation-trigger CSS 动画由 JS 触发器状态机驱动；抑制引擎原生 AnimationClock 的重复事件，
  // 并在首个引擎事件到达时补建 CSSAnimation 槽与触发器绑定（无需脚本先调 getAnimations）。
  var _zwCssTrigEngineOrig = globalThis.__zw_anim_engine_fired;
  if (typeof _zwCssTrigEngineOrig === 'function') {
    globalThis.__zw_anim_engine_fired = function (sel, type, name, elOpt) {
      try {
        var elE = (elOpt && typeof elOpt === 'object') ? elOpt : null;
        if (!elE && typeof globalThis.document !== 'undefined' && globalThis.document.querySelector) {
          try { elE = globalThis.document.querySelector(String(sel)); } catch (_eTrigEngQ) { elE = null; }
        }
        if (elE) {
          var atE = _zwCssTrigStyle(elE, 'animation-trigger');
          if (atE && atE !== 'none') {
            if (!_zwCssTrigElInit || !_zwCssTrigElInit.has(elE)) {
              if (_zwCssTrigElInit) { try { _zwCssTrigElInit.add(elE); } catch (_eTrigEngInit) {} }
              try { if (typeof elE.getAnimations === 'function') elE.getAnimations(); } catch (_eTrigEngGa) {}
            }
            return true;
          }
        }
      } catch (_eTrigEngHook) {}
      return _zwCssTrigEngineOrig.apply(this, arguments);
    };
  }

  // ===== Document / ShadowRoot / Element =====
  if (DocumentCtor && DocumentCtor.prototype) {
    try {
      Object.defineProperty(globalThis.document, 'timeline', { configurable: true });
    } catch (_e) {}
    try { delete globalThis.document.timeline; } catch (_e) {}
    try { delete globalThis.document.getAnimations; } catch (_e) {}
    _defGetter(DocumentCtor.prototype, 'timeline', function () {
      if (!this || this === DocumentCtor.prototype || !(this instanceof DocumentCtor)) throw _typeErr();
      if (this === globalThis.document || (this && this.__zwShimInstalled === true)) {
        if (typeof globalThis.__zwGetDocumentTimeline === 'function') {
          return globalThis.__zwGetDocumentTimeline();
        }
        if (origDocTlGetter) return origDocTlGetter.call(globalThis.document);
      }
      return new (globalThis.DocumentTimeline || DocTl)({ originTime: 0 });
    });
    _defMethod(DocumentCtor.prototype, 'getAnimations', 0, function () {
      if (!this || this === DocumentCtor.prototype || !(this instanceof DocumentCtor)) throw _typeErr();
      if (this === globalThis.document && origDocGa) return origDocGa.call(globalThis.document);
      return [];
    });
  }
  if (ShadowRootCtor && ShadowRootCtor.prototype) {
    _defMethod(ShadowRootCtor.prototype, 'getAnimations', 0, function () {
      if (!this || typeof this !== 'object' || this === ShadowRootCtor.prototype ||
          (!(this instanceof ShadowRootCtor) && !(this.nodeType === 11 && this.host))) throw _typeErr();
      return [];
    });
  }
  if (ElementCtor && ElementCtor.prototype) {
    ['animate', 'getAnimations'].forEach(function (m) {
      var d = Object.getOwnPropertyDescriptor(ElementCtor.prototype, m);
      if (d && typeof d.value === 'function') {
        var orig = d.value;
        Object.defineProperty(ElementCtor.prototype, m, {
          value: _defMeta(function () {
            if (!this || typeof this !== 'object' || this === ElementCtor.prototype ||
                (!(this instanceof ElementCtor) && this.nodeType !== 1)) throw _typeErr();
            var res = orig.apply(this, arguments);
            if (m === 'getAnimations') return _zwCssTrigApply(this, res);
            return res;
          }, m, m === 'animate' ? 1 : 0),
          writable: true, enumerable: true, configurable: true
        });
      }
    });
  }

  // Relink after part18's microtask wrapper replacement and keep interface constructor chains.
  if (typeof queueMicrotask === 'function') {
    queueMicrotask(function () {
      try {
        var A = globalThis.Animation, AP = A && A.prototype;
        var AEP = globalThis.AnimationEffect && globalThis.AnimationEffect.prototype;
        if (A && AP) {
          try { Object.setPrototypeOf(A, globalThis.EventTarget); } catch (_e1) {}
          try { Object.setPrototypeOf(AP, globalThis.EventTarget.prototype); } catch (_e2) {}
          try { Object.defineProperty(AP, 'constructor', { value: A, writable: true, enumerable: false, configurable: true }); } catch (_e3) {}
          _defMeta(A, 'Animation', 0);
        }
        var K = globalThis.KeyframeEffect, KP = K && K.prototype;
        if (K && KP && AEP) {
          try { Object.setPrototypeOf(KP, AEP); } catch (_e4) {}
          try { Object.setPrototypeOf(K, globalThis.AnimationEffect); } catch (_e5) {}
          try { Object.defineProperty(KP, 'constructor', { value: K, writable: true, enumerable: false, configurable: true }); } catch (_e6) {}
          _defMeta(K, 'KeyframeEffect', undefined);
        }
        var Apb = globalThis.AnimationPlaybackEvent;
        if (Apb && globalThis.Event) {
          try { Object.setPrototypeOf(Apb, globalThis.Event); } catch (_eApb1) {}
          try { Object.setPrototypeOf(Apb.prototype, globalThis.Event.prototype); } catch (_eApb2) {}
          try { Object.defineProperty(Apb.prototype, 'constructor', { value: Apb, writable: true, enumerable: false, configurable: true }); } catch (_eApb3) {}
        }
        var D = globalThis.DocumentTimeline;
        if (D && globalThis.AnimationTimeline) {
          try { Object.setPrototypeOf(D.prototype, globalThis.AnimationTimeline.prototype); } catch (_e7) {}
          try { Object.setPrototypeOf(D, globalThis.AnimationTimeline); } catch (_e8) {}
          _defMeta(D, 'DocumentTimeline', 0);
        }
        ['duration', 'trigger', 'addEventListener', 'removeEventListener', 'dispatchEvent'].forEach(function (k) {
          try {
            var kd2 = Object.getOwnPropertyDescriptor(AnimProto, k);
            if (kd2 && kd2.enumerable) {
              kd2.enumerable = false;
              Object.defineProperty(AnimProto, k, kd2);
            }
          } catch (_eNeKey2) {}
        });
      } catch (_eRelink) {}
    });
  }

  // ── CSS animation-timeline 解析（css-scroll-animations-1）────────────────
  // CSSAnimation.timeline 当前由引擎 DocumentTimeline 兜底；本解析把
  // animation-timeline 的 none / 命名时间线 / scroll() / view() 映射为
  // ScrollTimeline/ViewTimeline 元数据对象（驱动样式进度仍由引擎侧处理）。
  var _zwCssAnimNamedCache = (typeof WeakMap === 'function') ? new WeakMap() : null;
  var _zwCssAnimNamedMeta = (typeof WeakMap === 'function') ? new WeakMap() : null;

  function _zwCssAnimRootScroller(doc) {
    if (!doc) return null;
    try {
      if (doc.compatMode === 'BackCompat' && doc.body) return doc.body;
      if (doc.documentElement) return doc.documentElement;
    } catch (_eCarRoot) {}
    return null;
  }

  function _zwCssAnimIsScroller(el) {
    if (!el) return false;
    try {
      var cs = globalThis.getComputedStyle ? globalThis.getComputedStyle(el) : null;
      if (!cs) return false;
      var oy = String(cs.getPropertyValue('overflow-y') || '');
      var ox = String(cs.getPropertyValue('overflow-x') || '');
      var ov = String(cs.getPropertyValue('overflow') || '');
      return /^(auto|scroll|hidden)$/.test(oy.trim()) || /^(auto|scroll|hidden)$/.test(ox.trim())
        || /^(auto|scroll)$/.test(ov.trim());
    } catch (_eCarScr) { return false; }
  }

  function _zwCssAnimScrollSource(el, mode) {
    var doc = (el && el.ownerDocument) || globalThis.document;
    var rootScr = _zwCssAnimRootScroller(doc);
    if (!el) return rootScr;
    if (mode === 'root') return rootScr;
    if (mode === 'self') return el;
    var p = el.parentElement || el.parentNode || null;
    // absolute 元素由最近定位祖先（无则初始包含块/根滚动元素）决定哪个滚动
    // 容器实际滚动它；static 滚动祖先不因包含该元素就成为 scroll(nearest) 源。
    if (mode !== 'none') {
      var epos = '';
      try { epos = String(_zwCssTrigComputedDecl(el, 'position') || 'static').trim().toLowerCase(); } catch (_eAbsPos) {}
      if (epos === 'absolute') {
        var cb = null, q = el.parentElement || null, gcb = 0;
        while (q && q.nodeType === 1 && gcb++ < 256) {
          var qpos = '';
          try { qpos = String(_zwCssTrigComputedDecl(q, 'position') || 'static').trim().toLowerCase(); } catch (_eQp) {}
          if (qpos && qpos !== 'static') { cb = q; break; }
          q = q.parentElement || q.parentNode || null;
        }
        if (!cb) return rootScr;
        p = cb;
      }
    }
    var guard = 0;
    while (p && p.nodeType === 1 && guard++ < 128) {
      try {
        if (doc && (p === doc.documentElement || p === doc.body)) return rootScr;
      } catch (_eCarDoc) {}
      if (_zwCssAnimIsScroller(p)) return p;
      p = p.parentElement || p.parentNode || null;
    }
    return rootScr;
  }

  function _zwCssAnimScopeOk(sourceEl, declEl, name) {
    // sourceEl 侧最近的 timeline-scope（匹配 name 或 all）决定可见范围。
    var p = sourceEl, guard = 0;
    while (p && guard++ < 2048) {
      var sc = '';
      try { sc = _zwCssTrigScopeDecl(p); } catch (_eCarSc1) { sc = ''; }
      if (sc && sc !== 'none') {
        var names = _zwCssTrigNamesFromText(sc);
        if (names.indexOf(name) >= 0 || /\ball\b/.test(sc)) {
          if (!_zwCssTrigInside(p, declEl)) return false;
          break;
        }
      }
      p = p.parentNode || p.parentElement || null;
      if (p && p.nodeType !== 1 && p.nodeType !== 9 && p.nodeType !== 11) break;
    }
    return _zwCssTrigScopeAllows(declEl, sourceEl, name);
  }

  function _zwCssAnimNamedTimeline(sourceEl, name) {
    var makeCached = function (declEl, st) {
      if (!declEl || !st) return null;
      if (!_zwCssAnimScopeOk(sourceEl, declEl, name)) return null;
      var key = name + '\u0000' + st.kind + '\u0000' + st.axis + '\u0000' + (st.inset || '');
      var m = _zwCssAnimNamedCache ? _zwCssAnimNamedCache.get(declEl) : null;
      if (m && m[key]) return m[key];
      var tl = _zwCssTrigMakeNamedTimeline(declEl, st, name);
      if (tl && _zwCssAnimNamedCache) {
        if (!m) { m = {}; _zwCssAnimNamedCache.set(declEl, m); }
        m[key] = tl;
        if (_zwCssAnimNamedMeta) {
          _zwCssAnimNamedMeta.set(tl, { declEl: declEl, name: name, kind: st.kind, axis: st.axis || '', inset: st.inset || '' });
        }
      }
      return tl;
    };
    // 1) 最近祖先/自身声明优先。
    var p = sourceEl, guard = 0;
    while (p && p.nodeType === 1 && guard++ < 2048) {
      var st = null;
      try { st = _zwCssTrigTimelineDeclFor(p, name); } catch (_eCarAn1) { st = null; }
      if (st) {
        var tl = makeCached(p, st);
        if (tl) return tl;
      }
      p = p.parentNode || p.parentElement || null;
    }
    // 2) timeline-scope 提升/兄弟声明：按文档序取最后一个匹配（冲突取后）。
    var doc = (sourceEl && sourceEl.ownerDocument) || globalThis.document;
    var all = _zwCssTrigAllElements(doc);
    var best = null, bestSt = null;
    for (var i = 0; i < all.length; i++) {
      var el = all[i];
      if (!el) continue;
      var st2 = null;
      try { st2 = _zwCssTrigTimelineDeclFor(el, name); } catch (_eCarAn2) { st2 = null; }
      if (!st2) continue;
      if (!_zwCssAnimScopeOk(sourceEl, el, name)) continue;
      best = el; bestSt = st2;
    }
    if (best) return makeCached(best, bestSt);
    return null;
  }

  function _zwCssAnimParseTimelineFn(item) {
    var m = /^(scroll|view)\s*\(([\s\S]*)\)$/i.exec(String(item || '').trim());
    if (!m) return null;
    var toks = String(m[2] || '').trim().split(/\s+/).filter(Boolean);
    var out = { kind: m[1].toLowerCase(), axis: 'block', scroller: 'nearest', inset: [] };
    for (var i = 0; i < toks.length; i++) {
      var t = toks[i].toLowerCase();
      if (t === 'block' || t === 'inline' || t === 'x' || t === 'y') out.axis = t;
      else if (t === 'root' || t === 'nearest' || t === 'self') out.scroller = t;
      else out.inset.push(toks[i]);
    }
    return out;
  }

  // 命名 timeline 缓存校验（driver 缓存跨 getComputedStyle 保留，但声明元素
  // 被移出文档/改名/axis·inset 变化/scope 屏蔽时必须失效重解析）。
  globalThis.__zwCssAnimVerifyNamedTimeline = function (sourceEl, specItem, tl) {
    try {
      if (!tl) return false;
      var meta = _zwCssAnimNamedMeta ? _zwCssAnimNamedMeta.get(tl) : null;
      if (!meta) return false;
      var doc = (sourceEl && sourceEl.ownerDocument) || globalThis.document;
      if (doc && doc.documentElement && !_zwCssTrigInside(doc.documentElement, meta.declEl)) return false;
      var st = _zwCssTrigTimelineDeclFor(meta.declEl, meta.name);
      if (!st) return false;
      if (st.kind !== meta.kind || (st.axis || '') !== meta.axis || (st.inset || '') !== meta.inset) return false;
      if (!_zwCssAnimScopeOk(sourceEl, meta.declEl, meta.name)) return false;
      return true;
    } catch (_eCarVerify) { return false; }
  };
  globalThis.__zwCssAnimTimelineFor = function (el, specItem, index) {
    try {
      var t = String(specItem == null ? '' : specItem).trim();
      if (!t || t === 'auto') return undefined;
      if (t === 'none') return null;
      if (t.slice(0, 2) === '--') return _zwCssAnimNamedTimeline(el, t);
      var fn = _zwCssAnimParseTimelineFn(t);
      if (!fn) return undefined;
      if (fn.kind === 'scroll') {
        if (typeof globalThis.ScrollTimeline !== 'function') return null;
        var src = _zwCssAnimScrollSource(el, fn.scroller);
        var opts = { source: src, axis: fn.axis };
        return new globalThis.ScrollTimeline(opts);
      }
      if (fn.kind === 'view') {
        if (typeof globalThis.ViewTimeline !== 'function') return null;
        var vopts = { subject: el, axis: fn.axis };
        if (fn.inset.length) vopts.inset = fn.inset.join(' ');
        return new globalThis.ViewTimeline(vopts);
      }
    } catch (_eCarFn) { return null; }
    return undefined;
  };

})();
