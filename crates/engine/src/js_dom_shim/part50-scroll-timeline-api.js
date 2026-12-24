// part50-scroll-timeline-api.js — ScrollTimeline writing-mode progress, full scroll extents,
// and ViewTimeline.getCurrentTime(rangeName).
(function () {
  'use strict';
  var ST = globalThis.ScrollTimeline;
  var VT = globalThis.ViewTimeline;
  var PrevSize = globalThis.__zwScrollAnimScrollSize;
  var _stCache = new WeakMap(), _microEpoch = 0, _epochScheduled = false;
  function _timelineFrameKey() {
    if (!_epochScheduled) {
      _epochScheduled = true;
      if (typeof Promise === 'function') Promise.resolve().then(function () { _epochScheduled = false; _microEpoch++; });
      else _microEpoch++;
    }
    return _microEpoch;
  }

  function _isEl(v) { return !!(v && typeof v === 'object' && (v.nodeType === 1 || v.nodeType === 9)); }
  function _cs(el, prop) {
    try { return String(globalThis.getComputedStyle(el).getPropertyValue(prop) || ''); } catch (_eCs) { return ''; }
  }
  function _pxProp(el, prop) {
    var v = parseFloat(_cs(el, prop));
    return isFinite(v) ? v : 0;
  }
  function _writingMode(el) {
    var inline = '';
    try { inline = String(el.style && (el.style.writingMode || el.style.getPropertyValue('writing-mode')) || '').trim().toLowerCase(); } catch (_eWmI) {}
    if (inline) return inline;
    return (_cs(el, 'writing-mode') || 'horizontal-tb').toLowerCase();
  }
  function _direction(el) { return (_cs(el, 'direction') || 'ltr').toLowerCase(); }
  function _resolveAxis(el, axis) {
    var wm = _writingMode(el);
    var vertical = wm.indexOf('vertical') === 0 || wm.indexOf('sideways') === 0;
    if (axis === 'x') return 'x';
    if (axis === 'y') return 'y';
    if (axis === 'block') return vertical ? 'x' : 'y';
    if (axis === 'inline') return vertical ? 'y' : 'x';
    return 'y';
  }
  function _axisInverted(el, physical) {
    var wm = _writingMode(el);
    var vertical = wm.indexOf('vertical') === 0 || wm.indexOf('sideways') === 0;
    if (physical === 'x') {
      if (!vertical && _direction(el) === 'rtl') return true;
      if (wm === 'vertical-rl' || wm === 'sideways-rl') return true;
      return false;
    }
    if (physical === 'y') {
      if (wm === 'sideways-lr') return true;
      return false;
    }
    return false;
  }
  function _isScroller(el) {
    if (!_isEl(el) || !el.isConnected) return false;
    try { if (globalThis.document && el === globalThis.document.scrollingElement) return true; } catch (_eRootSc) {}
    var disp = _cs(el, 'display').toLowerCase();
    if (disp === 'none' || disp === 'inline' || disp === 'contents') return false;
    var ox = _cs(el, 'overflow-x').toLowerCase() || _cs(el, 'overflow').toLowerCase();
    var oy = _cs(el, 'overflow-y').toLowerCase() || _cs(el, 'overflow').toLowerCase();
    function ok(v) { return v === 'auto' || v === 'scroll' || v === 'hidden' || v === 'overlay'; }
    return ok(ox) || ok(oy);
  }
  function _fullSize(el, kind) {
    if (!_isEl(el)) return 0;
    if (el.nodeType !== 1) return PrevSize ? PrevSize(el, kind) : 0;
    var r;
    try { r = el.getBoundingClientRect(); } catch (_eR) { return 0; }
    if (!r || !(r.width > 0 || r.height > 0)) return 0;
    var bl = _pxProp(el, 'border-left-width'), br = _pxProp(el, 'border-right-width');
    var bt = _pxProp(el, 'border-top-width'), bb = _pxProp(el, 'border-bottom-width');
    var cw = Number(el.clientWidth) || 0, ch = Number(el.clientHeight) || 0;
    if (!(cw > 0)) cw = Math.max(0, r.width - bl - br);
    if (!(ch > 0)) ch = Math.max(0, r.height - bt - bb);
    var maxRight = r.left + bl + cw, maxBottom = r.top + bt + ch;
    var minLeft = maxRight, minTop = maxBottom;
    function walk(node, depth) {
      if (depth > 16 || !node) return;
      var kids = null;
      try { kids = node.children; } catch (_eK) {}
      if (!kids) return;
      var len = 0;
      try { len = kids.length | 0; } catch (_eL) {}
      for (var i = 0; i < len; i++) {
        var c = null;
        try { c = kids[i]; } catch (_eCi) {}
        if (!c) continue;
        var cr = null;
        try { cr = c.getBoundingClientRect(); } catch (_eCr) {}
        if (cr) {
          if (cr.width !== 0) {
            var right = cr.right + Math.max(0, parseFloat(_cs(c, 'margin-right')) || 0);
            if (right > maxRight) maxRight = right;
            if (cr.left < minLeft) minLeft = cr.left;
          }
          if (cr.height !== 0) {
            var bottom = cr.bottom + Math.max(0, parseFloat(_cs(c, 'margin-bottom')) || 0);
            if (bottom > maxBottom) maxBottom = bottom;
            if (cr.top < minTop) minTop = cr.top;
          }
        }
        walk(c, depth + 1);
      }
    }
    walk(el, 0);
    var sw = Math.max(cw, maxRight - (r.left + bl), (r.left + bl + cw) - minLeft, r.width);
    var sh = Math.max(ch, maxBottom - (r.top + bt), (r.top + bt + ch) - minTop, r.height);
    try {
      if (globalThis.document && (el === globalThis.document.scrollingElement || el === globalThis.document.documentElement)) {
        sw = Math.max(sw, cw + _pxProp(el, 'padding-left') + _pxProp(el, 'padding-right'));
        sh = Math.max(sh, ch + _pxProp(el, 'padding-top') + _pxProp(el, 'padding-bottom'));
      }
    } catch (_eRootSz) {}
    return Math.max(0, Math.round(kind === 'width' ? sw : sh));
  }
  globalThis.__zwScrollSourceAtEnd = function (tl) {
    try {
      var src = tl && tl.source;
      if (!_isScroller(src)) return false;
      var physical = _resolveAxis(src, tl.axis || 'block');
      var size = _fullSize(src, physical === 'x' ? 'width' : 'height');
      var client = physical === 'x' ? (Number(src.clientWidth) || 0) : (Number(src.clientHeight) || 0);
      var max = size - client, off = physical === 'x' ? (Number(src.scrollLeft) || 0) : (Number(src.scrollTop) || 0);
      if (_axisInverted(src, physical)) off = -off;
      return max > 0 && off >= max - 1;
    } catch (_eAtEnd) { return false; }
  };
  globalThis.__zwScrollAnimScrollSize = _fullSize;

  function _pct(v) {
    if (!isFinite(v)) return null;
    var UV = globalThis.CSSUnitValue;
    if (typeof UV === 'function') { try { return new UV(v, 'percent'); } catch (_eP) {} }
    return { value: v, unit: 'percent' };
  }
  function _scrollPct(tl) {
    if (!ST || !(tl instanceof ST) || (VT && tl instanceof VT)) return null;
    var source = tl.source;
    if (!_isScroller(source)) return null;
    var physical = _resolveAxis(source, tl.axis || 'block');
    var size = _fullSize(source, physical === 'x' ? 'width' : 'height');
    var client = physical === 'x' ? (Number(source.clientWidth) || 0) : (Number(source.clientHeight) || 0);
    var range = size - client;
    if (!(range > 0)) return 0;
    var off = physical === 'x' ? (Number(source.scrollLeft) || 0) : (Number(source.scrollTop) || 0);
    if (_axisInverted(source, physical)) off = -off;
    return (off / range) * 100;
  }
  try {
    var Kf = globalThis.KeyframeEffect;
    var prevUT = Kf && Kf.prototype && Kf.prototype.updateTiming;
    if (typeof prevUT === 'function') {
      Kf.prototype.updateTiming = function (opts) {
        if (opts && typeof opts === 'object' && opts.iterations === Infinity) {
          var a = this && this._timing && this._timing._animation;
          var isScrollNow = !!(a && ST && a._timeline instanceof ST);
          if (!isScrollNow) {
            var cp = {};
            for (var k in opts) { if (Object.prototype.hasOwnProperty.call(opts, k) && k !== 'iterations') cp[k] = opts[k]; }
            prevUT.call(this, cp);
            this._timing.iterations = Infinity;
            try { if (this._timing._zwOvr) this._timing._zwOvr.iterations = 1; } catch (_eOvr) {}
            return this.getTiming();
          }
        }
        return prevUT.apply(this, arguments);
      };
    }
  } catch (_eUtWrap) {}
  function _scrollPctCached(tl) {
    var key = _timelineFrameKey();
    var hit = _stCache.get(tl);
    if (hit && hit.k === key) return hit.v;
    var val = _scrollPct(tl);
    _stCache.set(tl, { k: key, v: val });
    return val;
  }
  try {
    var _animProto = globalThis.Animation && globalThis.Animation.prototype;
    if (_animProto && !Object.getOwnPropertyDescriptor(_animProto, 'startTime')) {
      var _stVals = new WeakMap();
      Object.defineProperty(_animProto, 'startTime', {
        get: function () { return _stVals.has(this) ? _stVals.get(this) : null; },
        set: function (v) {
          var val = (v === undefined || v === null) ? null : Number(v);
          _stVals.set(this, val);
          try { if (val !== null && this._timeline === null && this._playState === 'idle') this._playState = 'running'; } catch (_eStSet) {}
        },
        enumerable: true, configurable: true
      });
    }
  } catch (_eStWrap) {}
  if (ST && ST.prototype) {
    try {
      Object.defineProperty(ST.prototype, 'currentTime', {
        get: function () {
          if (!(this instanceof ST)) throw new TypeError("Failed to execute 'currentTime': Illegal invocation");
          if (VT && this instanceof VT) return null;
          var pct = _scrollPctCached(this);
          return pct == null ? null : _pct(pct);
        },
        enumerable: true, configurable: true
      });
    } catch (_eStCt) {}
  }
  if (VT && VT.prototype) {
    var _getCurrentTime = function getCurrentTime(rangeName) {
      if (!(this instanceof VT)) throw new TypeError("Failed to execute 'getCurrentTime': Illegal invocation");
      if (arguments.length === 0 || rangeName === undefined || rangeName === null) return this.currentTime;
      var rn = String(rangeName);
      var lay0 = null;
      try { lay0 = globalThis.__zwScrollKfGeom && globalThis.__zwScrollKfGeom.viewLayout ? globalThis.__zwScrollKfGeom.viewLayout(this) : null; } catch (_eL0) {}
      if (!lay0 || !((lay0.endOffset - lay0.startOffset) > 0)) return null;
      if (rn === 'scroll') {
        var src = this.source;
        if (!_isScroller(src)) return null;
        var axis = lay0.axis;
        var size = _fullSize(src, axis === 'x' ? 'width' : 'height');
        var client = axis === 'x' ? (Number(src.clientWidth) || 0) : (Number(src.clientHeight) || 0);
        var range0 = size - client;
        if (!(range0 > 0)) return null;
        var off0 = axis === 'x' ? (Number(src.scrollLeft) || 0) : (Number(src.scrollTop) || 0);
        if (_axisInverted(src, axis)) off0 = -off0;
        return _pct((off0 / range0) * 100);
      }
      if (!/^(cover|contain|entry|exit|entry-crossing|exit-crossing)$/.test(rn)) return null;
      var G = globalThis.__zwScrollKfGeom;
      var lay = null;
      try { lay = G && G.viewLayout ? G.viewLayout(this) : null; } catch (_eLay) {}
      if (!lay) return null;
      var base = G.basePx(lay, rn);
      var span = base[1] - base[0];
      if (!(span > 0)) return null;
      var sc = lay.scroller, ax = lay.axis;
      var off = ax === 'x' ? (Number(sc.scrollLeft) || 0) : (Number(sc.scrollTop) || 0);
      if (ax === 'x' && _axisInverted(sc, 'x')) off = -off;
      return _pct(((off - base[0]) / span) * 100);
    };
    try {
      Object.defineProperty(VT.prototype, 'getCurrentTime', {
        value: _getCurrentTime, writable: true, enumerable: false, configurable: true
      });
    } catch (_eGct) {}
  }
})();
