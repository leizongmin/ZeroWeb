// part48-scroll-animations.js — W3C Scroll-driven Animations (ScrollTimeline / ViewTimeline).
// Implements the JS interface surface, scroll/view timeline current-time calculation,
// view-timeline offsets/insets, and a lightweight animation binding on top of the
// existing Web Animations shim. Non-scroll timelines keep using the original part03
// implementation unchanged.
(function () {
  'use strict';
  if (typeof globalThis.ScrollTimeline === 'function') return;
  var OrigAnimation = globalThis.Animation;
  var OrigKeyframeEffect = globalThis.KeyframeEffect;
  var CSSUnitValueCtor = globalThis.CSSUnitValue || null;
  var CSSUnitValueProto = CSSUnitValueCtor ? CSSUnitValueCtor.prototype : null;
  var CSSNumericCtor = globalThis.CSSNumericValue || null;
  function _typeErr(msg) { return new TypeError(String(msg)); }
  defErr();
  function defErr() {}
  function _domErr(name, msg) {
    var D = globalThis.DOMException;
    if (typeof D === 'function') return new D(String(msg), String(name));
    var e = new Error(String(msg)); e.name = String(name); return e;
  }
  function _pct(v) {
    if (!isFinite(v)) return null;
    if (CSSUnitValueCtor) {
      try { return new CSSUnitValueCtor(v, 'percent'); } catch (_ePct) {}
    }
    return v;
  }
  function _px(v) {
    if (!isFinite(v)) return null;
    if (CSSUnitValueCtor) {
      try { return new CSSUnitValueCtor(v, 'px'); } catch (_ePx) {}
    }
    return v;
  }
  function _num(v) {
    if (v == null) return null;
    if (typeof v === 'number') return v;
    if (typeof v === 'string') {
      var m = /^\s*(-?(?:\d+\.?\d*|\.\d+))\s*%?\s*$/.exec(v);
      return m ? Number(m[1]) : Number(v);
    }
    if (typeof v === 'object') {
      if (typeof v._zwOmValue === 'number') return v._zwOmValue;
      if (typeof v.value === 'number') return v.value;
      var s = String(v);
      var m2 = /^\s*(-?(?:\d+\.?\d*|\.\d+))\s*%?\s*$/.exec(s);
      if (m2) return Number(m2[1]);
      var n = Number(v);
      if (!isNaN(n)) return n;
    }
    return NaN;
  }
  function _evalCalcText(text, vp) {
    var s = String(text).trim();
    if (/^(auto)$/i.test(s)) return null;
    var m = /^(\d*\.?\d+)([a-z%]+)$/i.exec(s);
    if (m) {
      var val = Number(m[1]), u = m[2].toLowerCase();
      if (u === 'px') return val;
      if (u === '%') return val * vp / 100;
      if (u === 'in') return val * 96;
      if (u === 'cm') return val * 96 / 2.54;
      if (u === 'mm') return val * 96 / 25.4;
      if (u === 'pt') return val * 96 / 72;
      if (u === 'pc') return val * 16;
      throw _typeErr('Relative units are not supported in inset/range');
    }
    if (/^calc\(/i.test(s) || /[+\-*/]/.test(s) || /(?:max|min|clamp)\s*\(/i.test(s)) {
      if (/[a-z]+(?:em|rem|vh|vw|vmin|vmax|ex|ch)/i.test(s) && !/calc\(/i.test(s)) {
        throw _typeErr('Relative units are not supported');
      }
      // Resolve root/relative units in calc as invalid (spec disallows relative).
      if (/\d(?:em|rem|vh|vw|vmin|vmax|ex|ch)\b/i.test(s)) throw _typeErr('Relative units are not supported');
      var expr = s.replace(/^calc\(/i, '').replace(/\)$/i, '');
      expr = expr.replace(/(-?(?:\d+\.?\d*|\.\d+))%/g, function (_m0, n0) { return '(' + (Number(n0) * vp / 100) + 'px)'; });
      expr = expr.replace(/(-?(?:\d+\.?\d*|\.\d+))(px|in|cm|mm|pt|pc)/gi, function (_m1, n1, u1) {
        u1 = u1.toLowerCase();
        var factor = u1 === 'px' ? 1 : u1 === 'in' ? 96 : u1 === 'cm' ? 96 / 2.54 : u1 === 'mm' ? 96 / 25.4 : u1 === 'pt' ? 96 / 72 : u1 === 'pc' ? 16 : 1;
        return '(' + (Number(n1) * factor) + ')';
      });
      expr = expr.replace(/\bmax\s*\(/gi, 'Math.max(').replace(/\bmin\s*\(/gi, 'Math.min(');
      if (!/^[\d\s+\-*/().,A-Za-z]+$/.test(expr)) throw _typeErr('Invalid calc expression');
      try {
        var fn = new Function('return (' + expr + ');');
        var res = fn();
        if (typeof res === 'number' && isFinite(res)) return res;
      } catch (_eCalc) {}
      throw _typeErr('Invalid calc expression');
    }
    throw _typeErr('Invalid numeric value');
  }
  function _toPxNumber(v, vp) {
    if (v == null) return null;
    if (typeof v === 'number') return v;
    if (typeof v === 'string') return _evalCalcText(v, vp);
    if (CSSUnitValueProto && v instanceof CSSUnitValueCtor) {
      var u = String(v._zwOmUnit || v.unit || '').toLowerCase();
      var val = Number(v._zwOmValue);
      if (u === 'px') return val;
      if (u === 'percent') return val * vp / 100;
      if (u === 'in' || u === 'cm' || u === 'mm' || u === 'pt' || u === 'pc') {
        try { return Number(v.to('px')._zwOmValue); } catch (_eTo) {}
      }
      throw _typeErr('Relative units are not supported');
    }
    if (v && typeof v.to === 'function') {
      var str = String(v);
      if (/%/.test(str) || /calc/i.test(str)) return _evalCalcText(str, vp);
      try { return Number(v.to('px')._zwOmValue); } catch (_eTo2) { return _evalCalcText(str, vp); }
    }
    if (v && typeof v.value === 'number') {
      // CSSKeywordValue / CSSUnitValue-like
      if (typeof v.unit === 'string') return _toPxNumber(v.value, vp);
      return null;
    }
    throw _typeErr('Invalid CSS numeric value');
  }
  function _computed(el, prop) {
    try {
      var sel = el && el.__zwSelector;
      var hnd = el && el.__zwHandle;
      if (sel && typeof __zw_get_computed_style === 'function') {
        var hv = String(__zw_get_computed_style(String(sel), prop) || '');
        if (hv) return hv.trim();
      }
      if (hnd && typeof __zw_get_computed_style_by_handle === 'function') {
        var hhv = String(__zw_get_computed_style_by_handle(String(hnd), prop) || '');
        if (hhv) return hhv.trim();
      }
    } catch (_eCh1) {}
    try {
      var cs = globalThis.getComputedStyle(el);
      if (!cs) return '';
      var v = cs.getPropertyValue ? cs.getPropertyValue(prop) : '';
      if (!v && cs[prop] !== undefined) v = cs[prop];
      return String(v == null ? '' : v).trim();
    } catch (_eCs) { return ''; }
  }
  function _isElement(v) {
    return !!v && typeof v === 'object' && v.nodeType === 1;
  }
  // 伪元素包装（ZW-PSEUDO，chrome 内部槽）不得经公开 timeline.source/subject
  // 暴露：返回其 originating element（css-scroll-animations-1 §ScrollTimeline.source）。
  function _zwTimelinePublicEl(el) {
    try {
      if (el && el.nodeType === 1 && String(el.tagName || '').toUpperCase() === 'ZW-PSEUDO') {
        var p = el.parentNode || null;
        if (p && p.nodeType === 1) return p;
      }
    } catch (_eTlPub) {}
    return el;
  }
  function _isConnected(el) {
    try { return el.isConnected !== false; } catch (_eIc) { return false; }
  }
  function _borderPx(el, side) {
    var v = parseFloat(_computed(el, 'border-' + side + '-width'));
    return isFinite(v) ? v : 0;
  }
  function _scrollSize(el, kind) {
    if (!_isElement(el)) return 0;
    var r;
    try { r = el.getBoundingClientRect(); } catch (_eR0) { return 0; }
    if (!r || !(r.width > 0 || r.height > 0)) return 0;
    var clientW = 0, clientH = 0;
    try { clientW = el.clientWidth || 0; clientH = el.clientHeight || 0; } catch (_eCl) {}
    if (!(clientW > 0)) clientW = r.width - _borderPx(el, 'left') - _borderPx(el, 'right');
    if (!(clientH > 0)) clientH = r.height - _borderPx(el, 'top') - _borderPx(el, 'bottom');
    var maxRight = r.left + _borderPx(el, 'left') + clientW;
    var maxBottom = r.top + _borderPx(el, 'top') + clientH;
    var rootPos = '';
    try { rootPos = (_computed(el, 'position') || 'static').toLowerCase(); } catch (_eRp) {}
    function walk(node, depth, hasPosAnc) {
      if (depth > 16 || !node) return;
      var kids = null;
      try { kids = node.children; } catch (_eCh) {}
      if (!kids) return;
      var len = 0;
      try { len = kids.length | 0; } catch (_eLen) {}
      for (var i = 0; i < len; i++) {
        var c = null;
        try { c = kids[i]; } catch (_eK) {}
        if (!c) continue;
        var cpos = 'static';
        try { cpos = (_computed(c, 'position') || 'static').toLowerCase(); } catch (_eCp) {}
        var outOfFlow = (cpos === 'absolute' || cpos === 'fixed');
        // fixed 不参与任意元素滚动溢出；absolute 仅在滚动元素自身/链上存在
        // 定位包含块时计入滚动溢出（否则其包含块在滚动元素外）。
        if (outOfFlow && (cpos === 'fixed' || !hasPosAnc)) continue;
        var cr = null;
        try { cr = c.getBoundingClientRect(); } catch (_eCr) {}
        if (cr) {
          if (cr.right > maxRight && cr.width !== 0) maxRight = cr.right;
          if (cr.height !== 0) {
            var bot = cr.bottom;
            try {
              var mb = _computed(c, 'margin-bottom');
              var mbv = parseFloat(mb);
              if (isFinite(mbv) && mbv > 0) bot += mbv;
            } catch (_eMb) {}
            if (bot > maxBottom) maxBottom = bot;
          }
        }
        // 内嵌滚动容器自身裁剪其内容（css-overflow-3 §3.1）：祖先滚动区只计其
        // 边框盒，不把内层滚动溢出内容传播到外层 scrollWidth/scrollHeight。
        if (!_isScrollContainer(c)) {
          walk(c, depth + 1, hasPosAnc || (cpos !== 'static' && cpos !== ''));
        }
      }
    }
    walk(el, 0, rootPos !== '' && rootPos !== 'static');
    var padLeft = _borderPx(el, 'left'), padTop = _borderPx(el, 'top');
    var sw = Math.max(clientW, maxRight - (r.left + padLeft));
    var sh = Math.max(clientH, maxBottom - (r.top + padTop));
    // Include scroll offset if layout rect ignores active scroll position.
    try { sw += Math.abs(el.scrollLeft || 0) * 0; sh += 0; } catch (_eSc0) {}
    return Math.max(0, Math.round(kind === 'width' ? sw : sh));
  }
  globalThis.__zwScrollAnimScrollSize = function (el, kind) {
    try { return _scrollSize(el, kind); } catch (_eSs) { return 0; }
  };
  function _isScrollContainer(el) {
    if (!_isElement(el) || !_isConnected(el)) return false;
    var disp = _computed(el, 'display').toLowerCase();
    if (disp === 'none' || disp === 'inline' || disp === 'contents') return false;
    var ox = _computed(el, 'overflow-x').toLowerCase() || _computed(el, 'overflow').toLowerCase();
    var oy = _computed(el, 'overflow-y').toLowerCase() || _computed(el, 'overflow').toLowerCase();
    function isScrollerVal(v) { return v === 'auto' || v === 'scroll' || v === 'hidden' || v === 'overlay'; }
    return isScrollerVal(ox) || isScrollerVal(oy);
  }
  function _writingMode(el) {
    return (_computed(el, 'writing-mode') || 'horizontal-tb').toLowerCase();
  }
  function _direction(el) {
    return (_computed(el, 'direction') || 'ltr').toLowerCase();
  }
  function _resolveAxisName(el, axis) {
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
      // direction 只控制行内轴；vertical 下 x 是块轴，仅 rl 模式反向。
      if (!vertical && _direction(el) === 'rtl') return true;
      if (wm === 'vertical-rl' || wm === 'sideways-rl') return true;
      return false;
    }
    if (physical === 'y') {
      if (vertical && _direction(el) === 'rtl') return true;
      if (wm === 'sideways-lr') return true;
      return false;
    }
    return false;
  }
  function _scrollTimelineTimePct(tl) {
    var source = tl.source;
    if (!source || !_isElement(source) || !_isConnected(source)) return null;
    if (!_isScrollContainer(source)) return null;
    var physical = (tl._zwResolvedAxis === 'x' || tl._zwResolvedAxis === 'y') ? tl._zwResolvedAxis : _resolveAxisName(source, tl._zwAxis || 'block');
    if (typeof globalThis.__zwScrollAxisScrollable === 'function' && !globalThis.__zwScrollAxisScrollable(source, physical)) return null;
    var size = physical === 'x' ? _scrollSize(source, 'width') : _scrollSize(source, 'height');
    var client = 0; try { client = physical === 'x' ? (source.clientWidth || 0) : (source.clientHeight || 0); } catch (_eCl2) {}
    var range = size - client;
    if (!(range > 0)) return null;
    var off = 0;
    try { off = physical === 'x' ? (Number(source.scrollLeft) || 0) : (Number(source.scrollTop) || 0); } catch (_eOff) {}
    if (_axisInverted(source, physical)) off = -off;
    return (off / range) * 100;
  }
  function _findScrollAncestor(el) {
    if (!_isElement(el)) return null;
    var p = null, pos = 'static', guard = 0;
    try { pos = (_computed(el, 'position') || 'static').toLowerCase(); p = el.parentElement; } catch (_ePs) {}
    if (pos === 'absolute' || pos === 'fixed') {
      while (p && _isElement(p)) {
        var pp = 'static'; try { pp = (_computed(p, 'position') || 'static').toLowerCase(); } catch (_ePp) {}
        if (pp !== 'static') break;
        try { p = p.parentElement; } catch (_ePp2) { p = null; }
      }
      if (p && _isElement(p)) { if (_isScrollContainer(p)) return p; try { p = p.parentElement; } catch (_ePp3) { p = null; } }
    }
    while (p && _isElement(p) && guard++ < 128) { if (_isScrollContainer(p)) return p; try { p = p.parentElement; } catch (_ePe2) { break; } }
    return (globalThis.document && globalThis.document.scrollingElement) ? globalThis.document.scrollingElement : null;
  }
  function _parseInsetList(inset, viewport) {
    if (inset === undefined) return [ { kind: 'auto' }, { kind: 'auto' } ];
    var items = [];
    if (typeof inset === 'string') {
      var s = String(inset).trim();
      if (!s) throw _typeErr('Invalid inset');
      // Split on whitespace outside parentheses.
      var cur = '', depth = 0;
      for (var i = 0; i < s.length; i++) {
        var ch = s.charAt(i);
        if (ch === '(') depth++;
        else if (ch === ')') depth--;
        if (/\s/.test(ch) && depth === 0) {
          if (cur) { items.push(cur); cur = ''; }
        } else cur += ch;
      }
      if (cur) items.push(cur);
    } else if (Array.isArray(inset)) {
      items = inset.slice();
      if (items.length === 0 || items.length > 2) throw _typeErr('Invalid inset list');
    } else if (inset && typeof inset === 'object') {
      items = [inset];
    } else {
      throw _typeErr('Invalid inset');
    }
    if (items.length === 0 || items.length > 2) throw _typeErr('Invalid inset list');
    var parsed = items.map(function (it) {
      if (it === null || it === undefined) throw _typeErr('Invalid inset');
      if (typeof it === 'string') {
        var ts = it.trim();
        if (/^auto$/i.test(ts)) return { kind: 'auto' };
        if (/em|rem|vh|vw|vmin|vmax|ex|ch/i.test(ts)) throw _typeErr('Relative units are not supported');
        var pm = /^(-?(?:\d+\.?\d*|\.\d+))%$/.exec(ts);
        if (pm) return { kind: 'percent', value: Number(pm[1]) };
        if (/calc\(/i.test(ts) || /(?:max|min|clamp)\s*\(/i.test(ts)) return { kind: 'raw', text: ts };
        var px = _toPxNumber(ts, viewport);
        return { kind: 'px', value: px };
      }
      if (typeof it === 'number') throw _typeErr('Inset must be CSSNumericValue or keyword');
      if (it && typeof it === 'object') {
        if (it instanceof (globalThis.CSSKeywordValue || function () {})) {
          if (String(it.value).toLowerCase() === 'auto') return { kind: 'auto' };
          throw _typeErr('Invalid inset keyword');
        }
        var str = String(it);
        if (/rad|em|rem|vh|vw|vmin|vmax|ex|ch/i.test(str)) throw _typeErr('Relative units are not supported');
        if (CSSUnitValueCtor && it instanceof CSSUnitValueCtor) {
          var iu = String(it._zwOmUnit || it.unit || '').toLowerCase();
          if (iu === 'percent') return { kind: 'percent', value: Number(it._zwOmValue) };
          return { kind: 'px', value: _toPxNumber(it, viewport) };
        }
        var n = _toPxNumber(it, viewport);
        return { kind: 'px', value: n };
      }
      throw _typeErr('Invalid inset');
    });
    if (parsed.length === 1) return [parsed[0], parsed[0]];
    return parsed;
  }
  function _resolveInsetPx(spec, viewport, fallback) {
    if (!spec || spec.kind === 'auto') return fallback;
    if (spec.kind === 'px') return spec.value;
    if (spec.kind === 'percent') return spec.value * viewport / 100;
    if (spec.kind === 'raw') {
      try {
        var rv = _toPxNumber(spec.text, viewport);
        if (rv != null && isFinite(rv)) return rv;
      } catch (_eRip) {}
      return fallback;
    }
    return 0;
  }
  function _viewTimelineLayoutUncached(tl) {
    var subject = tl._zwSubject;
    if (!subject || !_isElement(subject) || !_isConnected(subject)) return null;
    if (_computed(subject, 'display').toLowerCase() === 'none') return null;
    var _resolved = (typeof globalThis.__zwScrollResolveAncestorSource === 'function') ? globalThis.__zwScrollResolveAncestorSource(subject, tl._zwAxis || 'block') : null;
    var scroller = _resolved ? _resolved.source : _findScrollAncestor(subject);
    if (!scroller) return null;
    var physical = _resolved ? _resolved.physical : _resolveAxisName(scroller, tl._zwAxis || 'block');
    var sRect, tRect;
    try { sRect = scroller.getBoundingClientRect(); tRect = subject.getBoundingClientRect(); } catch (_eVr) { return null; }
    if (!sRect || !tRect) return null;
    var viewport = 0, targetPos = 0, targetSize = 0, insetStart = 0, insetEnd = 0;
    var axis = physical;
    if (axis === 'x') {
      viewport = scroller.clientWidth || (sRect.width - _borderPx(scroller, 'left') - _borderPx(scroller, 'right'));
      targetSize = tRect.width;
      targetPos = tRect.left - sRect.left - _borderPx(scroller, 'left');
      // rtl/vertical-rl 负向滚动坐标：布局把溢出内容左移（raw target 为负），
      // 视图时间线偏移坐标应加 max scroll range 归一到正向 scrollOff 坐标。
      if (_axisInverted(scroller, 'x')) {
        var _mxSzInv = (typeof globalThis.__zwScrollAnimScrollSize === 'function')
          ? globalThis.__zwScrollAnimScrollSize(scroller, 'width') : _scrollSize(scroller, 'width');
        targetPos = targetPos + (_mxSzInv - viewport);
      }
    } else {
      viewport = scroller.clientHeight || (sRect.height - _borderPx(scroller, 'top') - _borderPx(scroller, 'bottom'));
      targetSize = tRect.height;
      targetPos = tRect.top - sRect.top - _borderPx(scroller, 'top');
    }
    var flag = tl._zwInsetSpecs || [{ kind: 'auto' }, { kind: 'auto' }];
    // For auto inset, use scroll-padding on the scroll container.
    function autoPad(side) {
      return (typeof globalThis.__zwScrollAutoPad === 'function') ? globalThis.__zwScrollAutoPad(scroller, side, physical, viewport) : 0;
    }
    var startSide = _resolveInsetPx(flag[0], viewport, autoPad('start'));
    var endSide = _resolveInsetPx(flag[1], viewport, autoPad('end'));
    return {
      scroller: scroller, axis: axis, viewport: viewport, targetPos: targetPos,
      targetSize: targetSize, startInset: startSide, endInset: endSide,
      startOffset: targetPos - viewport + endSide,
      endOffset: targetPos + targetSize - startSide
    };
  }
  var _zwViewLayCache = null;
  function _viewTimelineLayout(tl) {
    if (_zwViewLayCache && _zwViewLayCache.has(tl)) return _zwViewLayCache.get(tl);
    var r = _viewTimelineLayoutUncached(tl);
    if (_zwViewLayCache) _zwViewLayCache.set(tl, r);
    return r;
  }
  function _setProto(ctor, name, parentProto, parentCtor, length) {
    try { Object.setPrototypeOf(ctor.prototype, parentProto || Object.prototype); } catch (_e1) {}
    try { Object.setPrototypeOf(ctor, parentCtor || Function.prototype); } catch (_e2) {}
    try { Object.defineProperty(ctor.prototype, 'constructor', { value: ctor, writable: true, enumerable: false, configurable: true }); } catch (_e3) {}
    try { Object.defineProperty(ctor, 'prototype', { writable: false, enumerable: false, configurable: false }); } catch (_e4) {}
    try { Object.defineProperty(ctor, 'name', { value: name, configurable: true }); } catch (_e5) {}
    if (length !== undefined) { try { Object.defineProperty(ctor, 'length', { value: length, configurable: true }); } catch (_e6) {} }
    try { if (typeof Symbol === 'function' && Symbol.toStringTag) Object.defineProperty(ctor.prototype, Symbol.toStringTag, { value: name, writable: false, enumerable: false, configurable: true }); } catch (_e7) {}
  }
  function _expose(name, ctor) {
    Object.defineProperty(globalThis, name, { value: ctor, writable: true, enumerable: false, configurable: true });
  }
  function _defGetter(proto, name, fn) {
    try { Object.defineProperty(fn, 'name', { value: 'get ' + name, configurable: true }); } catch (_eN) {}
    try { Object.defineProperty(fn, 'length', { value: 0, configurable: true }); } catch (_eL) {}
    Object.defineProperty(proto, name, { get: fn, enumerable: true, configurable: true });
  }
  function _brand(obj, Ctor, name) {
    if (obj === null || obj === undefined || typeof obj !== 'object' || !(obj instanceof Ctor)) {
      throw _typeErr("Failed to execute '" + name + "': Illegal invocation");
    }
  }
  // ---------- AnimationTimeline base (if absent) ----------
  var AnimationTimelineCtor = globalThis.AnimationTimeline;
  if (typeof AnimationTimelineCtor !== 'function') {
    AnimationTimelineCtor = function AnimationTimeline() { throw _typeErr('Illegal constructor'); };
    _setProto(AnimationTimelineCtor, 'AnimationTimeline', Object.prototype, Function.prototype, 0);
    _expose('AnimationTimeline', AnimationTimelineCtor);
  }
  // Link existing DocumentTimeline to AnimationTimeline when imported.
  try {
    if (globalThis.DocumentTimeline && globalThis.DocumentTimeline.prototype &&
        Object.getPrototypeOf(globalThis.DocumentTimeline.prototype) === Object.prototype) {
      Object.setPrototypeOf(globalThis.DocumentTimeline.prototype, AnimationTimelineCtor.prototype);
      if (Object.getPrototypeOf(globalThis.DocumentTimeline) === Function.prototype) {
        Object.setPrototypeOf(globalThis.DocumentTimeline, AnimationTimelineCtor);
      }
    }
  } catch (_eLinkDt) {}
  function _defaultScrollSource() {
    try {
      var doc = globalThis.document;
      if (!doc) return null;
      var se = doc.scrollingElement;
      if (_isElement(se) && _isConnected(se)) {
        if (doc.compatMode === 'BackCompat' && se.id) {
          try { var _nm = globalThis[se.id]; if (_isElement(_nm) && _nm.tagName === se.tagName) return _nm; } catch (_eNmS) {}
        }
        return se;
      }
      return null;
    } catch (_eDss) { return null; }
  }
  function _parseAxisEnum(v) {
    var s = String(v);
    if (s !== 'block' && s !== 'inline' && s !== 'x' && s !== 'y') throw _typeErr('Invalid ScrollAxis value');
    return s;
  }
  function ScrollTimeline(options) {
    if (!(this instanceof ScrollTimeline)) throw _typeErr("Failed to construct 'ScrollTimeline': Please use the 'new' operator.");
    var opts = (options === undefined || options === null) ? {} : options;
    if (typeof opts !== 'object') throw _typeErr('ScrollTimelineOptions must be a dictionary');
    var source;
    if (Object.prototype.hasOwnProperty.call(opts, 'source') && opts.source !== undefined) source = opts.source;
    else source = _defaultScrollSource();
    if (source !== null && source !== undefined && !_isElement(source)) throw _typeErr('source must be an Element or null');
    if (source === undefined) source = null;
    var axis = (opts.axis !== undefined) ? _parseAxisEnum(opts.axis) : 'block';
    this._zwSource = source;
    this._zwAxis = axis;
  }
  _setProto(ScrollTimeline, 'ScrollTimeline', AnimationTimelineCtor.prototype, AnimationTimelineCtor, 0);
  _defGetter(ScrollTimeline.prototype, 'source', function () {
    _brand(this, ScrollTimeline, 'source');
    return _zwTimelinePublicEl(this._zwSource) || null;
  });
  _defGetter(ScrollTimeline.prototype, 'axis', function () {
    _brand(this, ScrollTimeline, 'axis');
    return this._zwAxis || 'block';
  });
  _defGetter(AnimationTimelineCtor.prototype, 'currentTime', function () {
    if (this && this instanceof ScrollTimeline) {
      var pct = _scrollTimelineTimePct(this);
      return pct === null ? null : _pct(pct);
    }
    return null;
  });
  _defGetter(AnimationTimelineCtor.prototype, 'duration', function () {
    return (this && this instanceof ScrollTimeline) ? _pct(100) : null;
  });
  Object.defineProperty(ScrollTimeline.prototype, 'duration', {
    get: function () { _brand(this, ScrollTimeline, 'duration'); return _pct(100); },
    enumerable: true, configurable: true
  });
  _expose('ScrollTimeline', ScrollTimeline);
  function ViewTimeline(options) {
    if (!(this instanceof ViewTimeline)) throw _typeErr("Failed to construct 'ViewTimeline': Please use the 'new' operator.");
    if (options === undefined || options === null) options = {};
    if (typeof options !== 'object') throw _typeErr('ViewTimelineOptions required');
    if (Object.prototype.hasOwnProperty.call(options, 'subject') && !_isElement(options.subject)) {
      throw _typeErr('ViewTimeline requires a subject Element');
    }
    var axis = (options.axis !== undefined) ? _parseAxisEnum(options.axis) : 'block';
    this._zwSubject = options.subject || null;
    this._zwAxis = axis;
    this._zwInsetSpecs = _parseInsetList(options.inset, 0);
  }
  _setProto(ViewTimeline, 'ViewTimeline', ScrollTimeline.prototype, ScrollTimeline, 1);
  // ViewTimeline source is derived dynamically from subject ancestors.
  _defGetter(ViewTimeline.prototype, 'source', function () {
    _brand(this, ViewTimeline, 'source');
    var lay = _viewTimelineLayout(this);
    if (!lay) return null;
    return lay.scroller || null;
  });
  _defGetter(ViewTimeline.prototype, 'subject', function () {
    _brand(this, ViewTimeline, 'subject');
    return _zwTimelinePublicEl(this._zwSubject) || null;
  });
  _defGetter(ViewTimeline.prototype, 'axis', function () {
    _brand(this, ViewTimeline, 'axis');
    return this._zwAxis || 'block';
  });
  _defGetter(ViewTimeline.prototype, 'startOffset', function () {
    _brand(this, ViewTimeline, 'startOffset');
    var lay = _viewTimelineLayout(this);
    if (!lay) return _px(0);
    return _px(lay.startOffset);
  });
  _defGetter(ViewTimeline.prototype, 'endOffset', function () {
    _brand(this, ViewTimeline, 'endOffset');
    var lay = _viewTimelineLayout(this);
    if (!lay) return _px(0);
    return _px(lay.endOffset);
  });
  function _viewScrollOffset(lay) {
    var sc = lay.scroller, isX = lay.axis === 'x';
    var off = 0;
    try { off = isX ? (Number(sc.scrollLeft) || 0) : (Number(sc.scrollTop) || 0); } catch (_eVso) {}
    if (_axisInverted(sc, isX ? 'x' : 'y')) off = -off;
    var szFn = (typeof globalThis.__zwScrollAnimScrollSize === 'function') ? globalThis.__zwScrollAnimScrollSize : _scrollSize;
    var mx = szFn(sc, isX ? 'width' : 'height') - (isX ? (Number(sc.clientWidth) || 0) : (Number(sc.clientHeight) || 0));
    if (mx >= 0) off = Math.max(0, Math.min(off, mx));
    return off;
  }
  _defGetter(ViewTimeline.prototype, 'currentTime', function () {
    _brand(this, ViewTimeline, 'currentTime');
    var lay = _viewTimelineLayout(this);
    if (!lay) return null;
    if (!(lay.viewport > 0)) return null;
    var range = lay.endOffset - lay.startOffset;
    if (!(range > 0)) return null;
    var scrollOff = _viewScrollOffset(lay);
    var pct = ((scrollOff - lay.startOffset) / range) * 100;
    return _pct(pct);
  });
  // Make ScrollTimeline currentTime use the timeline prototype getter (brand check happens inside).
  _expose('ViewTimeline', ViewTimeline);
  globalThis.__zwScrollAnimIsTimeline = function (t) {
    return (typeof ScrollTimeline === 'function' && t instanceof ScrollTimeline) ||
      (typeof ViewTimeline === 'function' && t instanceof ViewTimeline);
  };
  function _timelineTimeNum(tl) {
    if (!tl) return null;
    try {
      if (tl instanceof ViewTimeline) {
        var lay = _viewTimelineLayout(tl);
        if (!lay) return null;
        var range = lay.endOffset - lay.startOffset;
        if (!(range > 0)) return null;
        var scrollOff = _viewScrollOffset(lay);
        return ((scrollOff - lay.startOffset) / range) * 100;
      }
      return _scrollTimelineTimePct(tl);
    } catch (_eTt) { return null; }
  }
  // ---------- Scroll animation state & Animation patching ----------
  var _scrollAnims = [];
  function _isScrollAnim(anim) {
    return !!(anim && anim._zwScrollEnabled && (anim._timeline instanceof ScrollTimeline));
  }
  function _timelineSource(tl) {
    try { return tl && tl.source; } catch (_eTs) { return null; }
  }
  function _ensureAnimListeners(anim) {
    var tl = anim._timeline;
    var src = _timelineSource(tl);
    if (!src || !src.addEventListener) return;
    if (anim._zwScrollListenerSrc === src) return;
    if (anim._zwScrollListenerSrc && anim._zwScrollListener) {
      try { anim._zwScrollListenerSrc.removeEventListener('scroll', anim._zwScrollListener); } catch (_eRl) {}
    }
    anim._zwScrollListenerSrc = src;
    anim._zwScrollListener = function () { _updateOneScrollAnim(anim); };
    try { src.addEventListener('scroll', anim._zwScrollListener); } catch (_eAl) {}
    try { globalThis.addEventListener('scroll', anim._zwScrollListener, true); } catch (_eAlw) {}
  }
  function _initScrollAnim(anim) {
    if (!anim || anim._zwScrollEnabled) return;
    anim._zwScrollEnabled = true;
    anim._zwPausedCur = null;
    anim._zwStartVal = null;
    anim._zwStartSet = false;
    anim._zwCurExplicit = null;
    anim._zwPausePending = false;
    anim._zwNonScrollStart = null;
    anim._zwReadyResolve = null;
    anim._zwReadyReject = null;
    anim._zwReadyPending = false;
    anim._zwFinishedResolve = null;
    anim._zwFinishedReject = null;
    anim._zwLastTiming = null;
    anim._finishedP = new Promise(function (res, rej) { anim._zwFinishedResolve = res; anim._zwFinishedReject = rej; });
    anim._zwFinishEventScheduled = false;
    anim._readyP = Promise.resolve(anim);
    anim._zwPendingRate = null;
    anim._zwPauseHoldCur = null;
    anim._zwHoldCur = null;
    if (anim._zwRangeStart === undefined) {
      anim._zwRangeStart = { rangeName: 'normal', offset: null };
      anim._zwRangeEnd = { rangeName: 'normal', offset: null };
      anim._zwRangeStartRaw = 'normal';
      anim._zwRangeEndRaw = 'normal';
    }
    if (!Object.prototype.hasOwnProperty.call(anim, 'rangeStart')) {
      var _mkRng = function (which) {
        return {
          get: function () { return _rangePublic(which === 'start' ? this._zwRangeStartRaw : this._zwRangeEndRaw, which === 'start' ? this._zwRangeStart : this._zwRangeEnd); },
          set: function (v) {
            var parsed = _parseRangeOption(v, 0);
            if (which === 'start') { this._zwRangeStart = parsed; this._zwRangeStartRaw = v; }
            else { this._zwRangeEnd = parsed; this._zwRangeEndRaw = v; }
            _syncRangeStartTime(this);
            _updateOneScrollAnim(this);
          },
          enumerable: true, configurable: true
        };
      };
      try { Object.defineProperty(anim, 'rangeStart', _mkRng('start')); } catch (_eRs1) {}
      try { Object.defineProperty(anim, 'rangeEnd', _mkRng('end')); } catch (_eRe1) {}
    }
    try {
      var _pr0 = (typeof anim.playbackRate === 'number') ? anim.playbackRate : 1;
      anim._zwPlaybackRate = _pr0;
      Object.defineProperty(anim, 'playbackRate', {
        get: function () { return this._zwPlaybackRate; },
        set: function (v) {
          var nv = Number(v);
          if (!isFinite(nv)) nv = 1;
          var oldRate = this._zwPlaybackRate;
          this._zwPlaybackRate = nv;
          if (_isScrollAnim(this) && oldRate !== nv) {
            try { _onPlaybackRateChanged(this, nv, oldRate); } catch (_ePrc) {}
          }
        },
        enumerable: true, configurable: true
      });
    } catch (_ePrDef) {}
    try {
      Object.defineProperty(anim, 'startTime', {
        get: function () {
          if (!(this._timeline instanceof ScrollTimeline)) return this._zwNonScrollStart;
          if (this._playState === 'idle' || this._cancelled) return null;
          if (this._zwStartVal == null) return null;
          return _pct(this._zwStartVal);
        },
        set: function (v) {
          if (!(this._timeline instanceof ScrollTimeline)) { this._zwNonScrollStart = v; return; }
          if (v === null || v === undefined) {
            var tlN = _timelineTimeNum(this._timeline);
            var curNow = _curNum(this);
            this._zwStartVal = null;
            this._zwStartSet = false;
            if (this._zwReadyPending && !this._zwPausePending) {
              this._playState = 'idle';
              this._pending = false;
              this._zwReadyPending = false;
              this._zwCurExplicit = null;
              this._playState = 'idle';
              this._readyP = Promise.resolve(this);
              this._zwReadyResolve = null;
              this._zwReadyReject = null;
              return;
            }
            if (this._zwReadyPending && this._zwPausePending) {
              var rr = this._zwReadyResolve;
              this._zwReadyPending = false;
              this._pending = false;
              this._zwPausePending = false;
              this._readyP = Promise.resolve(this);
              this._zwReadyResolve = null;
              this._zwReadyReject = null;
              this._playState = tlN == null ? 'idle' : 'paused';
              if (rr) { try { rr(this); } catch (_eRrSt) {} }
              return;
            }
            if (this._playState === 'running') {
              if (tlN == null) {
                this._playState = 'idle';
                this._zwPausedCur = null;
                this._zwCurExplicit = null;
              } else {
                this._playState = 'paused';
                this._zwPausedCur = curNow;
                this._zwCurExplicit = curNow;
              }
            }
            return;
          }
          var n = _percentNumeric(v);
          if (!isFinite(n)) throw _typeErr('Invalid startTime for progress-based timeline');
          if (this._zwPendingRate != null) {
            this._zwPlaybackRate = this._zwPendingRate;
            this._zwPendingRate = null;
          }
          this._zwStartVal = n;
          this._zwStartSet = true;
          this._zwPausedCur = null;
          this._zwCurExplicit = null;
          if (this._playState === 'idle' || this._playState === 'paused') this._playState = 'running';
          var tlNow = _timelineTimeNum(this._timeline);
          if (tlNow != null) {
            var rt = (typeof this._zwPlaybackRate === 'number' && isFinite(this._zwPlaybackRate) && this._zwPlaybackRate !== 0) ? this._zwPlaybackRate : 1;
            var computedCur = (tlNow - n) * rt;
            if ((rt > 0 && computedCur >= 100) || (rt < 0 && computedCur <= 0)) {
              this._playState = 'finished';
              this._zwHoldCur = computedCur;
              _resolveFinishedAnim(this);
            } else if (rt > 0 && computedCur < 100) {
              this._playState = 'running';
              this._zwHoldCur = null;
            } else if (rt < 0 && computedCur > 0) {
              this._playState = 'running';
              this._zwHoldCur = null;
            }
          }
          if (this._zwReadyPending) _resolveReadyNow(this);
        },
        enumerable: true, configurable: true
      });
    } catch (_eDefSt) {}
    _scrollAnims.push(anim);
    _ensureAnimListeners(anim);
  }
  function _rawCurNum(anim) {
    if (!anim) return null;
    var tl = _timelineTimeNum(anim._timeline);
    if (tl == null || anim._zwStartVal == null) return null;
    var rate = (typeof anim._zwPlaybackRate === 'number' && isFinite(anim._zwPlaybackRate)) ? anim._zwPlaybackRate : 1;
    return (tl - anim._zwStartVal) * rate;
  }
  function _curNum(anim) {
    if (!anim || anim._playState === 'idle' || anim._cancelled) return null;
    if (anim._playState === 'paused') {
      return anim._zwPausedCur == null ? null : anim._zwPausedCur;
    }
    if (anim._playState === 'finished') {
      if (anim._zwHoldCur != null) return anim._zwHoldCur;
      var rawC = _rawCurNum(anim);
      if (rawC == null) return anim._zwStartVal == null ? 100 : 100;
      if (rawC < 0) rawC = 0;
      var endPct = _scrollEffectEndPct(anim);
      if (rawC > endPct) rawC = endPct;
      return rawC;
    }
    if (anim._playState === 'running') {
      if (anim._zwReadyPending) {
        if (anim._zwCurExplicit != null) return anim._zwCurExplicit;
        return null;
      }
      var r2 = (typeof anim._zwPlaybackRate === 'number' && isFinite(anim._zwPlaybackRate)) ? anim._zwPlaybackRate : 1;
      if (r2 === 0) {
        return anim._zwCurExplicit != null ? anim._zwCurExplicit : 0;
      }
      var tl = _timelineTimeNum(anim._timeline);
      if (tl == null) return null;
      if (anim._zwStartVal == null) {
        anim._zwStartVal = r2 === 0 ? 0 : _rangeStartFor(anim, r2);
      }
      return (tl - anim._zwStartVal) * r2;
    }
    return null;
  }
  function _percentNumeric(v) {
    if (v === null || v === undefined) return null;
    if (typeof v === 'number') return isFinite(v) ? v : NaN;
    if (typeof v === 'string') {
      var ms = /^\s*(-?(?:\d+\.?\d*|\.\d+))%\s*$/.exec(v);
      return ms ? Number(ms[1]) : NaN;
    }
    if (CSSUnitValueCtor && v instanceof CSSUnitValueCtor) {
      var u = String(v._zwOmUnit || v.unit || '').toLowerCase();
      if (u !== 'percent') return NaN;
      var val = Number(v._zwOmValue);
      return isFinite(val) ? val : NaN;
    }
    if (v && typeof v === 'object') {
      var str = String(v);
      if (/%/.test(str)) return _num(v);
    }
    return NaN;
  }
  function _cssPercentToNum(v) {
    if (v && typeof v === 'object') {
      if (typeof v._zwOmValue === 'number' || typeof v.value === 'number') return _num(v);
      var pct = _pctValue(v);
      if (pct !== null) return pct;
    }
    return _num(v);
  }
  function _onPlaybackRateChanged(anim, nv, oldRate) {
    if (anim._zwReadyPending && !anim._zwPausePending) return;
    var st = anim._playState;
    if (st !== 'running' && st !== 'finished') return;
    var start = anim._zwStartVal;
    var tl = _timelineTimeNum(anim._timeline);
    var signFlip = (oldRate > 0 && nv < 0) || (oldRate < 0 && nv > 0);
    if (signFlip && start != null && tl != null) {
      var clamped = Math.max(0, Math.min(100, start));
      var mapped = 100 - clamped;
      anim._zwStartVal = mapped;
      start = mapped;
    }
    if (st === 'finished' && start != null && tl != null) {
      var cNew = (tl - start) * nv;
      if ((nv > 0 && cNew < 100) || (nv < 0 && cNew > 0)) {
        anim._playState = 'running';
        anim._zwHoldCur = null;
        anim._zwPausedCur = null;
        anim._zwCurExplicit = null;
        _finishDeferred(anim);
      }
    }
    _updateOneScrollAnim(anim);
  }
  // Patch Animation.currentTime accessor.
  var curDesc = Object.getOwnPropertyDescriptor(OrigAnimation.prototype, 'currentTime');
  if (curDesc && curDesc.configurable) {
    Object.defineProperty(OrigAnimation.prototype, 'currentTime', {
      get: function () {
        if (_isScrollAnim(this)) {
          var n = _curNum(this);
          if (n == null) return null;
          return _pct(n);
        }
        return curDesc.get.call(this);
      },
      set: function (v) {
        if (_isScrollAnim(this)) {
          if (v === null || v === undefined) throw _typeErr('currentTime cannot be null for a scroll timeline animation');
          var n = _percentNumeric(v);
          if (!isFinite(n)) throw _typeErr('Invalid currentTime for progress-based timeline');
          var rate = (typeof this._zwPlaybackRate === 'number' && isFinite(this._zwPlaybackRate)) ? this._zwPlaybackRate : 1;
          if (this._playState === 'idle' && this._zwStartVal == null) {
            this._cancelled = false;
            this._zwCurExplicit = n;
            this._zwPausedCur = n;
            this._playState = 'paused';
            this._pending = false;
          } else if (this._zwReadyPending || this._playState === 'paused') {
            this._zwCurExplicit = n;
            this._zwPausedCur = n;
          } else if (rate === 0) {
            this._zwCurExplicit = n;
            this._zwPausedCur = n;
            this._zwHoldCur = null;
            if (this._playState === 'finished') { this._playState = 'running'; _finishDeferred(this); }
          } else {
            var tl = _timelineTimeNum(this._timeline);
            if (tl == null) {
              this._playState = 'paused';
              this._zwPausedCur = n;
              this._zwCurExplicit = n;
              this._zwStartVal = null;
              this._zwStartSet = false;
            } else {
              var wasFinished = this._playState === 'finished';
              this._zwStartVal = tl - n / rate;
              this._zwStartSet = true;
              this._zwCurExplicit = n;
              var pastEnd = (rate > 0 && n >= 100) || (rate < 0 && n <= 0);
              if (pastEnd) {
                this._playState = 'finished';
                this._zwHoldCur = n;
                if (n !== 100 && n !== 0) _resolveFinishedAnim(this);
                else if (wasFinished) _resolveFinishedAnim(this);
              } else {
                this._playState = 'running';
                this._zwHoldCur = null;
                if (wasFinished) _finishDeferred(this);
              }
            }
          }
          _updateOneScrollAnim(this);
          return;
        }
        curDesc.set.call(this, v);
      },
      enumerable: true, configurable: true
    });
  }
  // Patch timeline setter to enhance when switching to/from scroll timelines.
  var tlDesc = Object.getOwnPropertyDescriptor(OrigAnimation.prototype, 'timeline');
  if (tlDesc && tlDesc.configurable) {
    Object.defineProperty(OrigAnimation.prototype, 'timeline', {
      get: function () { return tlDesc.get.call(this); },
      set: function (v) {
        var prevState = this._playState;
        var prevTimeline = tlDesc.get.call(this);
        var wasScroll = this._zwScrollEnabled && (prevTimeline instanceof ScrollTimeline);
        var prevCur = wasScroll ? _curNum(this) : null;
        var prevRate = wasScroll ? (this._zwPlaybackRate || 1) : Number(this.playbackRate || 1);
        var pauseWasPending = !!this._zwOrigPausePending;
        tlDesc.set.call(this, v);
        if (v instanceof ScrollTimeline) {
          if (!this._zwScrollEnabled) {
            _initScrollAnim(this);
            _ensureAnimListeners(this);
            if (prevState === 'running' || prevState === 'finished') {
              this._playState = 'running';
              this._pending = true;
              this._zwStartSet = false;
              this._zwStartVal = null;
              this._zwCurExplicit = null;
              _setupReadyPromise(this);
              _resolveReadySoon(this);
            } else if (prevState === 'paused') {
              var prevPct = null;
              try {
                var pv = curDesc.get.call(this);
                var pt = this._effect && this._effect._timing;
                var pd = pt && pt.duration;
                var pms = (pd !== 'auto' && pd != null && isFinite(Number(pd))) ? Number(pd) : 1000;
                if (pv != null && isFinite(Number(pv)) && pms > 0) prevPct = (Number(pv) / pms) * 100;
              } catch (_ePctTr) {}
              if (pauseWasPending) {
                var pp0 = prevPct != null ? prevPct : 0;
                this._zwPauseHoldCur = pp0;
                this._zwPausedCur = pp0;
                this._zwCurExplicit = pp0;
                this._zwPausePending = true;
                this._pending = true;
                this._playState = 'paused';
                _setupReadyPromise(this);
                _resolveReadySoon(this);
              } else {
                if (prevRate < 0 && !pauseWasPending && !(prevPct > 0)) prevPct = 100;
                var pcur = prevPct != null ? prevPct : (prevRate < 0 ? 100 : 0);
                this._zwPausedCur = pcur;
                this._zwCurExplicit = pcur;
                this._zwPausePending = false;
                this._zwPauseHoldCur = pcur;
                this._pending = false;
                this._playState = 'paused';
                this._zwStartVal = null;
                this._zwStartSet = false;
                this._readyP = Promise.resolve(this);
                this._zwReadyPending = false;
                this._zwReadyResolve = null;
                this._zwReadyReject = null;
              }
            } else if (prevState === 'idle') {
              this._playState = 'idle';
              this._pending = false;
              this._readyP = Promise.resolve(this);
            }
          } else {
            _ensureAnimListeners(this);
            if (wasScroll && v !== prevTimeline && (this._playState === 'running' || this._playState === 'finished')) {
              this._playState = 'running'; this._pending = true; this._zwStartSet = false; this._zwStartVal = null; this._zwCurExplicit = null;
              if (!this._zwReadyPending) _setupReadyPromise(this);
              _resolveReadySoon(this);
            } else {
              if (this._zwStartVal != null) this._zwStartSet = true;
              _syncRangeStartTime(this);
            }
          }
          _updateOneScrollAnim(this);
        } else if (wasScroll) {
          // Preserve progress as a document-timeline millisecond currentTime.
          try { _restoreScrollEffectStyle(this, (this._effect && this._effect._timing && this._effect._timing.target) || this._zwTarget || null); } catch (_eLsr) {}
          var dur = 1000;
          try {
            if (this._effect && this._effect._timing) {
              var dv = this._effect._timing.duration;
              if (dv !== 'auto' && dv != null && isFinite(Number(dv))) dur = Number(dv);
            }
          } catch (_eDurTr) {}
          var ms = (prevCur == null) ? null : (prevCur / 100) * dur;
          try { curDesc.set.call(this, ms); } catch (_eCurTr) {
            try { this._currentTime = ms; } catch (_eCurTr2) {}
          }
          if (this._zwReadyPending) {
            this._zwReadyPending = false;
            this._pending = false;
            var rrT = this._zwReadyResolve;
            this._zwReadyResolve = null;
            this._zwReadyReject = null;
            if (rrT) { try { rrT(this); } catch (_eRrTr) {} }
          } else {
            this._pending = false;
          }
          this._readyP = Promise.resolve(this);
          this._zwOrigPausePending = false;
        }
      },
      enumerable: true, configurable: true
    });
  }
  function _setupReadyPromise(anim) {
    var self = anim;
    anim._readyP = new Promise(function (resolve, reject) {
      self._zwReadyResolve = resolve;
      self._zwReadyReject = reject;
    });
    anim._zwReadyPending = true;
  }
  function _resolveReadyNow(anim) {
    if (!anim._zwReadyPending || !anim._zwReadyResolve) return;
    var tl = _timelineTimeNum(anim._timeline);
    var rate = (typeof anim._zwPlaybackRate === 'number' && isFinite(anim._zwPlaybackRate)) ? anim._zwPlaybackRate : 1;
    if (anim._zwPausePending) {
      if (tl == null) return;
      var curP = anim._zwPauseHoldCur;
      if (curP == null && tl != null) {
        var pr = (typeof anim._zwPlaybackRate === 'number' && isFinite(anim._zwPlaybackRate) && anim._zwPlaybackRate !== 0) ? anim._zwPlaybackRate : 1;
        curP = tl * pr;
      }
      anim._zwPausedCur = curP;
      anim._zwCurExplicit = curP;
      anim._zwStartVal = null;
      anim._zwStartSet = false;
      anim._zwPausePending = false;
    } else {
      if (anim._zwPendingRate != null) {
        anim._zwPlaybackRate = anim._zwPendingRate;
        anim._zwPendingRate = null;
        rate = (typeof anim._zwPlaybackRate === 'number' && isFinite(anim._zwPlaybackRate)) ? anim._zwPlaybackRate : 1;
      }
      if (tl != null && anim._zwCurExplicit != null && rate !== 0) {
        anim._zwStartVal = tl - anim._zwCurExplicit / rate;
        anim._zwStartSet = true;
      } else if (!anim._zwStartSet) {
        if (tl == null && anim._zwCurExplicit == null) return;
        if (anim._zwCurExplicit != null && tl != null && rate === 0) {
          anim._zwStartVal = 0;
        } else {
          anim._zwStartVal = _rangeStartFor(anim, rate);
        }
      }
    }
    anim._zwReadyPending = false;
    anim._pending = false;
    var r = anim._zwReadyResolve;
    anim._zwReadyResolve = null;
    anim._zwReadyReject = null;
    anim._zwCurExplicit = null;
    try { r(anim); } catch (_eRdy) {}
    _updateOneScrollAnim(anim);
  }
  function _resolveReadySoon(anim) {
    if (anim._zwResolveScheduled) return;
    anim._zwResolveScheduled = true;
    var run = function () {
      anim._zwResolveScheduled = false;
      _resolveReadyNow(anim);
    };
    if (typeof queueMicrotask === 'function') queueMicrotask(run);
    else if (typeof Promise === 'function') Promise.resolve().then(run);
    else setTimeout(run, 0);
  }
  // Patch play/pause/cancel/finish/reverse/updatePlaybackRate with conditional delegation.
  var origPlay = OrigAnimation.prototype.play;
  var origPause = OrigAnimation.prototype.pause;
  var origCancel = OrigAnimation.prototype.cancel;
  var origFinish = OrigAnimation.prototype.finish;
  var origReverse = OrigAnimation.prototype.reverse;
  var origUpdateRate = OrigAnimation.prototype.updatePlaybackRate;
  function _rejectScrollPromises(anim, err) {
    if (!anim) return;
    if (anim._zwReadyPending && anim._zwReadyReject) {
      anim._zwReadyPending = false;
      anim._pending = false;
      var rej = anim._zwReadyReject;
      anim._zwReadyReject = null;
      anim._zwReadyResolve = null;
      try { rej(err); } catch (_eR) {}
    }
    if (anim._zwFinishedReject) {
      var fr = anim._zwFinishedReject;
      anim._zwFinishedReject = null;
      anim._zwFinishedResolve = null;
      try { fr(err); } catch (_eFr) {}
    }
  }
  OrigAnimation.prototype.play = function () {
    if (!(this._timeline instanceof ScrollTimeline)) {
      var r = origPlay.apply(this, arguments);
      return r;
    }
    if (!this._zwScrollEnabled) _initScrollAnim(this);
    _ensureAnimListeners(this);
    var wasFinishedP = this._playState === 'finished';
    this._cancelled = false;
    this._playState = 'running';
    if (wasFinishedP) _finishDeferred(this);
    this._pending = true;
    this._zwPausePending = false;
    this._zwPausedCur = null;
    this._zwHoldCur = null;
    this._zwStartSet = false;
    this._zwStartVal = null;
    this._zwCurExplicit = null;
    if (!this._zwReadyPending) _setupReadyPromise(this);
    _resolveReadySoon(this);
    return undefined;
  };
  OrigAnimation.prototype.pause = function () {
    if (!(this._timeline instanceof ScrollTimeline)) {
      this._zwOrigPausePending = true;
      var selfNP = this;
      if (typeof Promise === 'function') Promise.resolve().then(function () { selfNP._zwOrigPausePending = false; });
      return origPause.apply(this, arguments);
    }
    if (!this._zwScrollEnabled) _initScrollAnim(this);
    var tl = _timelineTimeNum(this._timeline);
    var cur = null;
    if (this._playState === 'running' || this._playState === 'paused') cur = _curNum(this);
    if (cur == null) {
      var rp = (typeof this._zwPlaybackRate === 'number' && isFinite(this._zwPlaybackRate)) ? this._zwPlaybackRate : 1;
      cur = this._zwCurExplicit != null ? this._zwCurExplicit : (tl == null ? null : (rp < 0 ? 100 - tl : (rp === 0 ? 0 : tl)));
    }
    this._cancelled = false;
    this._zwPauseHoldCur = cur;
    this._zwPausedCur = cur;
    this._playState = 'paused';
    this._pending = true;
    this._zwPausePending = true;
    if (!this._zwReadyPending) _setupReadyPromise(this);
    _resolveReadySoon(this);
    _updateOneScrollAnim(this);
    return undefined;
  };
  OrigAnimation.prototype.cancel = function () {
    if (!(this._timeline instanceof ScrollTimeline)) return origCancel.apply(this, arguments);
    if (!this._zwScrollEnabled) _initScrollAnim(this);
    var wasIdle = this._playState === 'idle' && !this._pending;
    var err = _domErr('AbortError', 'The animation was cancelled.');
    if (!wasIdle) _rejectScrollPromises(this, err);
    try {
      var tgC = (this._effect && this._effect._timing && this._effect._timing.target) || this._zwTarget || null;
      _restoreScrollEffectStyle(this, tgC);
      this._zwOrigInlineStyle = {};
    } catch (_eCrs) {}
    this._cancelled = true;
    this._playState = 'idle';
    this._zwHoldCur = null;
    this._zwStartVal = null;
    this._zwStartSet = false;
    this._zwCurExplicit = null;
    this._zwPausedCur = null;
    this._zwPausePending = false;
    this._pending = false;
    // New resolved ready promise, new pending finished promise.
    this._readyP = Promise.resolve(this);
    var self = this;
    this._finishedP = new Promise(function (res, rej) { self._zwFinishedResolve = res; self._zwFinishedReject = rej; });
    if (this._zwRegId != null && typeof __zw_js_anim_cancel === 'function') {
      try { __zw_js_anim_cancel(this._zwRegId); } catch (_eCxl) {}
    }
    this._zwRegId = null;
    if (!wasIdle) {
      var selfC = this;
      var fireCancel = function () {
        try {
          var cev = _trustedAnimEvent('cancel', selfC);
          try {
            var cc = _curNum(selfC);
            Object.defineProperty(cev, 'currentTime', { value: cc == null ? null : _pct(cc), enumerable: true, configurable: true });
            var ct = _timelineTimeNum(selfC._timeline);
            Object.defineProperty(cev, 'timelineTime', { value: ct == null ? null : _pct(ct), enumerable: true, configurable: true });
          } catch (_eCef) {}
          _animDispatchEvent(selfC, cev);
        } catch (_eCev) {}
      };
      if (typeof Promise === 'function') Promise.resolve().then(fireCancel);
      else setTimeout(fireCancel, 0);
    }
    _updateOneScrollAnim(this);
    return undefined;
  };
  function _dispatchAnimEvent(anim, type, curSnap, tlSnap) {
    var ev = _trustedAnimEvent(type, anim);
    try {
      Object.defineProperty(ev, 'currentTime', { value: curSnap == null ? null : _pct(curSnap), enumerable: true, configurable: true });
      Object.defineProperty(ev, 'timelineTime', { value: tlSnap == null ? null : _pct(tlSnap), enumerable: true, configurable: true });
    } catch (_eEvProps) {}
    _animDispatchEvent(anim, ev);
  }
  function _scheduleFinishEvent(anim, curSnap, tlSnap, micro) {
    if (anim._zwFinishEventScheduled) return;
    anim._zwFinishEventScheduled = true;
    var fire = function () {
      anim._zwFinishEventScheduled = false;
      _dispatchAnimEvent(anim, 'finish', curSnap, tlSnap);
    };
    if (micro && typeof Promise === 'function') Promise.resolve().then(fire);
    else if (typeof setTimeout === 'function') setTimeout(fire, 0);
    else if (typeof Promise === 'function') Promise.resolve().then(fire);
  }
  OrigAnimation.prototype.finish = function () {
    if (!(this._timeline instanceof ScrollTimeline)) return origFinish.apply(this, arguments);
    if (!this._zwScrollEnabled) _initScrollAnim(this);
    var effRate = (this._zwPendingRate != null) ? this._zwPendingRate : this._zwPlaybackRate;
    if (typeof effRate !== 'number' || !isFinite(effRate) || effRate === 0) {
      throw _domErr('InvalidStateError', 'Cannot finish Animation with a negative or zero playbackRate');
    }
    if (this._zwPendingRate != null) {
      this._zwPlaybackRate = this._zwPendingRate;
      this._zwPendingRate = null;
    }
    var rate = this._zwPlaybackRate;
    var tl = _timelineTimeNum(this._timeline);
    var target = rate > 0 ? 100 : 0;
    this._cancelled = false;
    this._zwPausePending = false;
    this._zwPausedCur = null;
    this._zwCurExplicit = null;
    if (tl == null) {
      if (this._pending && this._zwReadyPending) {
        this._playState = 'finished';
        this._zwHoldCur = 100;
        this._zwStartVal = null;
        this._zwStartSet = false;
        if (this._zwFinishedResolve) {
          var frI = this._zwFinishedResolve; this._zwFinishedResolve = null; this._zwFinishedReject = null;
          try { frI(this); } catch (_eFrI) {}
        }
        return undefined;
      }
      this._playState = 'paused';
      this._pending = false;
      this._zwPausedCur = 100;
      this._zwStartVal = null;
      this._zwStartSet = false;
      return undefined;
    }
    this._zwStartVal = tl - target / rate;
    this._zwStartSet = true;
    this._zwHoldCur = target;
    this._playState = 'finished';
    this._pending = false;
    if (this._zwReadyPending && this._zwReadyResolve) {
      this._zwReadyPending = false;
      var rr = this._zwReadyResolve; this._zwReadyResolve = null; this._zwReadyReject = null;
      try { rr(this); } catch (_eRr) {}
    }
    var curSnap = target;
    var tlSnap = tl;
    if (this._zwFinishedResolve) {
      var fr = this._zwFinishedResolve; this._zwFinishedResolve = null; this._zwFinishedReject = null;
      try { fr(this); } catch (_eFr) {}
    }
    _scheduleFinishEvent(this, curSnap, tlSnap);
    _updateOneScrollAnim(this);
    return undefined;
  };
  OrigAnimation.prototype.reverse = function () {
    if (!(this._timeline instanceof ScrollTimeline)) return origReverse.apply(this, arguments);
    if (!this._zwScrollEnabled) _initScrollAnim(this);
    var tl = _timelineTimeNum(this._timeline);
    if (tl == null) {
      throw _domErr('InvalidStateError', 'Cannot reverse an animation with an inactive timeline');
    }
    var effective = (this._zwPendingRate != null) ? this._zwPendingRate : this._zwPlaybackRate;
    var targetRate = (effective === 0) ? 0 : -effective;
    this._cancelled = false;
    this._zwPendingRate = targetRate;
    this._playState = 'running';
    this._pending = true;
    this._zwPausePending = false;
    this._zwPausedCur = null;
    this._zwHoldCur = null;
    this._zwStartSet = false;
    this._zwStartVal = null;
    this._zwCurExplicit = null;
    if (!this._zwReadyPending) _setupReadyPromise(this);
    _resolveReadySoon(this);
    return this;
  };
  OrigAnimation.prototype.updatePlaybackRate = function (rate) {
    if (!(this._timeline instanceof ScrollTimeline)) {
      return origUpdateRate.apply(this, arguments);
    }
    var newRate = Number(rate);
    if (!isFinite(newRate)) newRate = 1;
    var st = this._playState;
    if (st === 'idle' || this._cancelled) {
      this._zwPlaybackRate = newRate;
      this._pending = false;
      return undefined;
    }
    if (st === 'paused') {
      this._zwPlaybackRate = newRate;
      return undefined;
    }
    if (st === 'finished') {
      var hold = _curNum(this);
      this._zwPlaybackRate = newRate;
      this._zwHoldCur = hold;
      this._pending = false;
      _updateOneScrollAnim(this);
      return undefined;
    }
    var cur = _curNum(this);
    if (cur != null) this._zwCurExplicit = cur;
    this._zwPendingRate = newRate;
    this._pending = true;
    if (!this._zwReadyPending) {
      _setupReadyPromise(this);
      _resolveReadySoon(this);
    }
    return undefined;
  };
  // ---------- Animation EventTarget methods / scroll even triggers ----------
  function _animETInit(a) {
    if (!a._zwAnimListeners) a._zwAnimListeners = {};
  }
  function _animDispatch(a, type) {
    _animETInit(a);
    var ev = _trustedAnimEvent(type, a);
    var ls = (a._zwAnimListeners[type] || []).slice();
    for (var i = 0; i < ls.length; i++) {
      try { ls[i].call(a, ev); } catch (_eAdL) {}
    }
    var prop = 'on' + type;
    if (typeof a[prop] === 'function') {
      try { a[prop].call(a, ev); } catch (_eAdP) {}
    }
  }
  function _animDispatchEvent(a, ev) {
    _animETInit(a);
    var type = String(ev.type);
    var ls = (a._zwAnimListeners[type] || []).slice();
    for (var i = 0; i < ls.length; i++) {
      try { ls[i].call(a, ev); } catch (_eAdLE) {}
    }
    var prop = 'on' + type;
    if (typeof a[prop] === 'function') {
      try { a[prop].call(a, ev); } catch (_eAdPE) {}
    }
  }
  function _trustedAnimEvent(type, target) {
    var ev;
    try { ev = new (globalThis.Event || Event)(String(type)); } catch (_eEv) { ev = { type: String(type) }; }
    try { ev._zwTrustedV = true; ev._zwUaDispatch = true; } catch (_eT) {}
    try { Object.defineProperty(ev, 'target', { value: target, writable: true, configurable: true, enumerable: true }); } catch (_eTg) {}
    try { Object.defineProperty(ev, 'currentTarget', { value: target, writable: true, configurable: true, enumerable: true }); } catch (_eCt) {}
    return ev;
  }
  function _ensureAnimET() {
    if (OrigAnimation.prototype.addEventListener) return;
    OrigAnimation.prototype.addEventListener = function (type, cb) {
      if (typeof cb !== 'function' && !(cb && typeof cb.handleEvent === 'function')) return;
      _animETInit(this);
      var k = String(type);
      var arr = this._zwAnimListeners[k] || (this._zwAnimListeners[k] = []);
      if (arr.indexOf(cb) < 0) arr.push(cb);
    };
    OrigAnimation.prototype.removeEventListener = function (type, cb) {
      _animETInit(this);
      var arr = this._zwAnimListeners[String(type)];
      if (!arr) return;
      var i = arr.indexOf(cb);
      if (i >= 0) arr.splice(i, 1);
    };
    OrigAnimation.prototype.dispatchEvent = function (ev) {
      _animETInit(this);
      if (!ev || typeof ev.type !== 'string') return false;
      var ls = (this._zwAnimListeners[ev.type] || []).slice();
      for (var i = 0; i < ls.length; i++) { try { ls[i].call(this, ev); } catch (_eDp) {} }
      var prop = 'on' + ev.type;
      if (typeof this[prop] === 'function') { try { this[prop].call(this, ev); } catch (_eDp2) {} }
      return !ev.defaultPrevented;
    };
  }
  // Prevent the legacy immediate-finish microtask from finishing scroll animations.
  try {
    var _origFinishNow = OrigAnimation.prototype._finishNow;
    if (typeof _origFinishNow === 'function') {
      OrigAnimation.prototype._finishNow = function () {
        if (this && this._timeline instanceof ScrollTimeline) return;
        return _origFinishNow.apply(this, arguments);
      };
    }
  } catch (_eFnGuard) {}
  // ---------- Effect timing computation for scroll-linked animations ----------
  function _scaledTime(v) {
    if (v === undefined || v === null) return 0;
    var n = Number(v);
    if (!isFinite(n)) return 0;
    return n * 0.1; // 1000ms corresponds to 100% timeline range
  }
  function _normalizeEasing(e) {
    var s = String(e == null ? 'linear' : e).trim();
    if (s === 'step-start') return 'steps(1, start)';
    if (s === 'step-end') return 'steps(1)';
    var m = /^steps\(\s*(\d+)\s*(?:,\s*(start|end)\s*)?\)$/i.exec(s);
    if (m) {
      var n = Number(m[1]);
      var pos = (m[2] || 'end').toLowerCase();
      return pos === 'end' ? ('steps(' + n + ')') : ('steps(' + n + ', start)');
    }
    return s;
  }
  function _cubicBezierEval(x, x1, y1, x2, y2) {
    var xForT = function (t) { var omt = 1 - t; return 3 * omt * omt * t * x1 + 3 * omt * t * t * x2 + t * t * t; };
    var yForT = function (t) { var omt = 1 - t; return 3 * omt * omt * t * y1 + 3 * omt * t * t * y2 + t * t * t; };
    var lo = 0, hi = 1;
    for (var i = 0; i < 40; i++) {
      var mid = (lo + hi) / 2;
      if (x < xForT(mid)) hi = mid; else lo = mid;
    }
    return yForT((lo + hi) / 2);
  }
  function _evalEasing(e, p) {
    var s = _normalizeEasing(e);
    if (s === 'linear') return p;
    if (s === 'ease') return _cubicBezierEval(p, 0.25, 0.1, 0.25, 1);
    if (s === 'ease-in') return _cubicBezierEval(p, 0.42, 0, 1, 1);
    if (s === 'ease-out') return _cubicBezierEval(p, 0, 0, 0.58, 1);
    if (s === 'ease-in-out') return _cubicBezierEval(p, 0.42, 0, 0.58, 1);
    var sm = /^steps\((\d+)(?:,\s*(start|end))?\)$/.exec(s);
    if (sm) {
      var n = Number(sm[1]);
      if (!(n > 0)) return p;
      var isStart = (sm[2] || 'end') === 'start';
      var r = isStart ? Math.floor(p * n + 1) / n : Math.floor(p * n) / n;
      return Math.min(1, r);
    }
    var cb = /^cubic-bezier\(\s*([+-]?[\d.]+)\s*,\s*([+-]?[\d.]+)\s*,\s*([+-]?[\d.]+)\s*,\s*([+-]?[\d.]+)\s*\)$/.exec(s);
    if (cb) return _cubicBezierEval(p, Number(cb[1]), Number(cb[2]), Number(cb[3]), Number(cb[4]));
    return p;
  }
  function _scrollTimingProportions(anim) {
    var eff = anim && anim._effect;
    var t = eff && eff._timing;
    if (!t) return null;
    var rg = _animRangeCoords(anim) || { start: 0, end: 100, span: 100 };
    var rangeSpan = (isFinite(rg.span) && rg.span > 0) ? rg.span : 100;
    var rawDelay = Number(t.delay) || 0;
    var rawEndDelay = Number(t.endDelay) || 0;
    var iterations = (t.iterations === undefined) ? 1 : Number(t.iterations);
    var duration, activeDuration, delay, endDelay;
    var rawDurVal = (t.duration === 'auto' || t.duration === undefined || t.duration === null) ? NaN : Number(t.duration);
    if (iterations === 0) {
      duration = 0;
      activeDuration = 0;
      var d0tot = rawDelay + rawEndDelay;
      var d0scale = (isFinite(rawDurVal) && rawDurVal > 0 && rawDurVal + d0tot > 0) ? (rangeSpan / (rawDurVal + d0tot)) : 1;
      delay = rawDelay * d0scale;
      endDelay = rawEndDelay * d0scale;
    } else if (iterations === Infinity) { duration = 0; activeDuration = 0; delay = rawDelay; endDelay = rawEndDelay;
    } else if (isNaN(rawDurVal) || rawDurVal === Infinity) {
      activeDuration = rangeSpan;
      duration = rangeSpan / iterations;
      var atot = rangeSpan + (isFinite(rawDurVal) ? rawDelay : 0) + (isFinite(rawDurVal) ? rawEndDelay : 0);
      var ascale = (atot > 0) ? (rangeSpan / atot) : 1;
      delay = (isFinite(rawDurVal) ? rawDelay : 0) * ascale;
      endDelay = (isFinite(rawDurVal) ? rawEndDelay : 0) * ascale;
    } else {
      var total = rawDurVal * iterations + rawDelay + rawEndDelay;
      var scale = (total > 0) ? (rangeSpan / total) : 1;
      duration = rawDurVal * scale;
      activeDuration = duration * iterations;
      delay = rawDelay * scale;
      endDelay = rawEndDelay * scale;
    }
    return {
      t: t, rawEndDelay: rawEndDelay, iterations: iterations,
      duration: duration, activeDuration: activeDuration, delay: delay, endDelay: endDelay,
    };
  }
  function _scrollEffectEndPct(anim) {
    var p = _scrollTimingProportions(anim);
    if (!p) return 100;
    var et = Math.max(p.delay + p.activeDuration + p.endDelay, 0);
    return isFinite(et) ? et : 100;
  }
  function _computeScrollTiming(anim) {
    var prop = _scrollTimingProportions(anim);
    if (!prop) return null;
    var t = prop.t;
    var rawEndDelay = prop.rawEndDelay;
    var iterations = prop.iterations;
    var duration = prop.duration;
    var activeDuration = prop.activeDuration;
    var delay = prop.delay;
    var endDelay = prop.endDelay;
    var cur = _curNum(anim);
    var rawCur = cur;
    if (anim._playState === 'finished' && anim._zwHoldCur == null) {
      var rc = _rawCurNum(anim);
      if (rc != null) rawCur = rc;
    }
    var easingNorm = _normalizeEasing(t.easing);
    var fillNull = (t.fill === 'auto') ? 'none' : t.fill;
    if (cur === null) return {
      startTime: _pct(0), endTime: _pct(Math.max(delay + activeDuration + endDelay, 0)),
      activeDuration: _pct(activeDuration), delay: t.delay, endDelay: t.endDelay, fill: fillNull,
      iterationStart: t.iterationStart || 0, iterations: iterations,
      duration: _pct(duration), direction: t.direction, easing: easingNorm,
      progress: null, currentIteration: null, phase: 'idle', localTime: null
    };
    var endTime = Math.max(delay + activeDuration + endDelay, 0);
    var fill = (t.fill === 'auto') ? 'none' : t.fill;
    var localTime = (rawCur != null ? rawCur : cur);
    var activeTime = null;
    var activeEnd = delay + activeDuration;
    var inclusiveEnd = rawEndDelay <= 0 && _scrollSourceAtEnd(anim._timeline);
    if (localTime < delay) {
      if (fill === 'backwards' || fill === 'both') activeTime = 0;
    } else if (localTime < activeEnd || (localTime === activeEnd && inclusiveEnd)) {
      activeTime = Math.min(localTime - delay, activeDuration);
      if (activeTime < 0) activeTime = 0;
    } else {
      if (fill === 'forwards' || fill === 'both') activeTime = activeDuration;
    }
    var progress = null, currentIteration = null;
    if (activeTime !== null) {
      var isAfter = (localTime > activeEnd) || (localTime === activeEnd && !inclusiveEnd);
      var overall;
      var floatIter = iterations + (t.iterationStart || 0);
      if (localTime < delay) overall = t.iterationStart || 0;
      else if (isAfter) overall = floatIter;
      else overall = (duration === 0 ? 0 : activeTime / duration) + (t.iterationStart || 0);
      if (isAfter && iterations === 0) overall = t.iterationStart || 0;
      if (overall >= floatIter && iterations !== Infinity) overall = floatIter;
      var idx = Math.floor(overall);
      var frac = overall - idx;
      if (idx >= floatIter && floatIter > 0 && overall >= floatIter) {
        idx = Math.max(0, Math.ceil(floatIter) - 1);
        frac = 1;
      }
      var directed = frac;
      if (t.direction === 'reverse') directed = 1 - frac;
      else if (t.direction === 'alternate' || t.direction === 'alternate-reverse') {
        var even = (idx % 2 === 0);
        directed = t.direction === 'alternate' ? (even ? frac : 1 - frac) : (even ? 1 - frac : frac);
      }
      progress = (frac === 0 && overall > 0 && overall < floatIter) ? (t.direction === 'reverse' || t.direction === 'alternate-reverse' ? 0 : 1) : directed;
      if (isAfter) currentIteration = iterations === 0 ? Math.floor(t.iterationStart || 0) : Math.max(0, Math.ceil(floatIter) - 1);
      else currentIteration = idx;
    }
    if (progress !== null) progress = _evalEasing(easingNorm, progress);
    var phase = 'idle';
    if (localTime < delay) phase = 'before';
    else if (localTime < activeEnd || (localTime === activeEnd && inclusiveEnd)) phase = 'active';
    else phase = 'after';
    return {
      startTime: _pct(0),
      endTime: _pct(endTime), activeDuration: _pct(activeDuration),
      delay: t.delay, endDelay: t.endDelay, fill: fill,
      iterationStart: t.iterationStart || 0, iterations: iterations,
      duration: _pct(duration), direction: t.direction, easing: easingNorm,
      progress: progress, currentIteration: currentIteration,
      phase: phase, localTime: _pct(localTime)
    };
  }
  if (OrigKeyframeEffect && OrigKeyframeEffect.prototype) {
    var origGetTiming = OrigKeyframeEffect.prototype.getTiming;
    OrigKeyframeEffect.prototype.getTiming = function () {
      var res = origGetTiming.call(this);
      var a = this && this._timing && this._timing._animation;
      if (a && _isScrollAnim(a) && res) {
        try { res.easing = _normalizeEasing(res.easing); } catch (_eNG) {}
      }
      return res;
    };
    var origUpdateTiming = OrigKeyframeEffect.prototype.updateTiming;
    OrigKeyframeEffect.prototype.updateTiming = function (opts) {
      var a = this && this._timing && this._timing._animation;
      if (a && _isScrollAnim(a)) {
        var r;
        if (opts && typeof opts === 'object' && opts.easing != null) {
          var copy = {};
          for (var k in opts) { if (Object.prototype.hasOwnProperty.call(opts, k)) copy[k] = opts[k]; }
          copy.easing = _normalizeEasing(opts.easing);
          r = origUpdateTiming.call(this, copy);
        } else {
          r = origUpdateTiming.apply(this, arguments);
        }
        _updateOneScrollAnim(a);
        return r;
      }
      return origUpdateTiming.apply(this, arguments);
    };
    var origGct = OrigKeyframeEffect.prototype.getComputedTiming;
    OrigKeyframeEffect.prototype.getComputedTiming = function () {
      var a = this && this._timing && this._timing._animation;
      if (a && _isScrollAnim(a)) {
        var res = _computeScrollTiming(a);
        if (res) { a._zwLastTiming = res; return res; }
      }
      return origGct.call(this);
    };
    // Keep getTiming numeric values from part03 intact for tests checking updateTiming.
  }
  function _kebabProp(p) {
    return String(p).replace(/^-[a-z]/, function (m) { return m; }).replace(/([A-Z])/g, '-$1').toLowerCase();
  }
  function _interpScalar(a, b, p) {
    if (typeof a === 'number' && typeof b === 'number') return a + (b - a) * p;
    var sa = String(a), sb = String(b);
    var ma = /^(-?(?:\d+\.?\d*|\.\d+))([a-z%]*)$/i.exec(sa.trim());
    var mb = /^(-?(?:\d+\.?\d*|\.\d+))([a-z%]*)$/i.exec(sb.trim());
    if (ma && mb && ma[2] === mb[2]) {
      var n = Number(ma[1]) + (Number(mb[1]) - Number(ma[1])) * p;
      return String(Number(n.toFixed(6))) + ma[2];
    }
    // rgb/rgba color interpolation
    var ca = /^rgba?\(([^)]+)\)$/i.exec(sa.trim());
    var cb = /^rgba?\(([^)]+)\)$/i.exec(sb.trim());
    if (ca && cb) {
      var pa = ca[1].split(',').map(Number), pb = cb[1].split(',').map(Number);
      if (pa.length >= 3 && pb.length >= 3) {
        var out = [];
        for (var i = 0; i < 3; i++) out.push(Math.round(pa[i] + (pb[i] - pa[i]) * p));
        if (pa.length > 3 || pb.length > 3) out.push((pa[3] != null ? pa[3] : 1) + ((pb[3] != null ? pb[3] : 1) - (pa[3] != null ? pa[3] : 1)) * p);
        return 'rgb(' + out.join(',') + ')';
      }
    }
    return p < 0.5 ? sa : sb;
  }
  function _rangeBasePx(lay, rn) {
    var vp = lay.viewport, tp = lay.targetPos, ts = lay.targetSize, si = lay.startInset, ei = lay.endInset;
    if (!rn || rn === 'cover' || rn === 'normal') return [lay.startOffset, lay.endOffset];
    if (rn === 'scroll') {
      var scp = lay.scroller, phy = lay.axis, fsz = _scrollSize(scp, phy === 'x' ? 'width' : 'height');
      return [0, Math.max(0, fsz - (phy === 'x' ? (Number(scp.clientWidth) || 0) : (Number(scp.clientHeight) || 0)))];
    }
    var a, b; if (rn === 'contain') { a = tp - vp + ts + ei; b = tp - si; }
    else if (rn === 'entry') { a = tp - vp + ei; b = Math.min(tp - vp + ts + ei, tp - si); }
    else if (rn === 'entry-crossing') { a = tp - vp + ei; b = tp - vp + ts + ei; }
    else if (rn === 'exit') { a = Math.max(tp - si, tp - vp + ts + ei); b = tp + ts - si; }
    else if (rn === 'exit-crossing') { a = tp - si; b = tp + ts - si; } else return [lay.startOffset, lay.endOffset];
    return a <= b ? [a, b] : [b, a];
  }
  function _rangeOffsetPx(off, span, vp) {
    if (off == null) return 0;
    if (typeof off === 'number') return off;
    if (typeof off === 'string') return _rangeOffsetTextPx(off, span);
    if (off && typeof off === 'object') {
      if (CSSUnitValueCtor && off instanceof CSSUnitValueCtor) {
        var u = String(off._zwOmUnit || off.unit || '').toLowerCase();
        var val = (typeof off._zwOmValue === 'number') ? off._zwOmValue : Number(off.value);
        if (u === 'percent') return val * span / 100;
        if (u === 'px') return val;
        try { var c = off.to('px'); return Number(typeof c._zwOmValue === 'number' ? c._zwOmValue : c.value); } catch (_eRo1) {}
        return _toPxNumber(off, vp || 0);
      }
      if (typeof off._zwOmValue === 'number') {
        var u2 = String(off._zwOmUnit || '').toLowerCase();
        if (u2 === 'percent') return off._zwOmValue * span / 100;
        return _toPxNumber(off, vp || 0);
      }
      return _rangeOffsetTextPx(String(off), span);
    }
    return 0;
  }
  function _rangeOffsetTextPx(text, span) {
    var str = String(text).trim();
    if (/em|rem|vh|vw|vmin|vmax|ex|ch/i.test(str)) throw _typeErr('Relative units are not supported');
    var expr = str.replace(/^calc\(/i, '').replace(/\)$/i, '');
    // Evaluate simple sign() helpers used by CSS calc() range tests.
    var guard = 0;
    while (/sign\(/i.test(expr) && guard++ < 8) {
      expr = expr.replace(/sign\(([^()]*)\)/gi, function (_m, inner) {
        var sub = _rangeOffsetTextPx(inner, span);
        return String(sub > 0 ? 1 : (sub < 0 ? -1 : 0));
      });
    }
    expr = expr.replace(/(-?(?:\d+\.?\d*|\.\d+))%/g, function (_m0, n0) { return '(' + (Number(n0) * span / 100) + ')'; });
    expr = expr.replace(/(-?(?:\d+\.?\d*|\.\d+))(px|in|cm|mm|pt|pc)/gi, function (_m1, n1, u3) {
      u3 = u3.toLowerCase();
      var factor = u3 === 'px' ? 1 : u3 === 'in' ? 96 : u3 === 'cm' ? 96 / 2.54 : u3 === 'mm' ? 96 / 25.4 : u3 === 'pt' ? 96 / 72 : u3 === 'pc' ? 16 : 1;
      return '(' + (Number(n1) * factor) + ')';
    });
    if (/^[\d\s+\-*/().]+$/.test(expr)) {
      try { var res = (new Function('return (' + expr + ');'))(); if (isFinite(res)) return res; } catch (_eRo2) {}
    }
    throw _typeErr('Invalid range offset');
  }
  function _scrollSourceAtEnd(tl) { return !!(globalThis.__zwScrollSourceAtEnd && globalThis.__zwScrollSourceAtEnd(tl)); }
  function _rangeStartFor(anim, rate) { var rg = _animRangeCoords(anim) || {}, v = rate < 0 ? rg.end : rg.start; return isFinite(v) ? v : (rate < 0 ? 100 : 0); }
  function _syncRangeStartTime(anim) {
    if (!anim || !anim._zwScrollEnabled || anim._playState !== 'running') return;
    anim._zwStartVal = _rangeStartFor(anim, (typeof anim._zwPlaybackRate === 'number' && isFinite(anim._zwPlaybackRate)) ? anim._zwPlaybackRate : 1); anim._zwStartSet = true;
  }
  function _animRangeCoords(anim) {
    var tl = anim && anim._timeline;
    var rs = anim && anim._zwRangeStart;
    var re = anim && anim._zwRangeEnd;
    if (tl instanceof ViewTimeline) {
      var lay = _viewTimelineLayout(tl);
      if (!lay) return { start: 0, end: 100, span: 100 };
      var cover = lay.endOffset - lay.startOffset;
      if (!(cover > 0)) return { start: 0, end: 100, span: 100 };
      var baseS = _rangeBasePx(lay, (rs && rs.rangeName) || 'normal');
      var baseE = _rangeBasePx(lay, (re && re.rangeName) || 'normal');
      var ps = baseS[0] + ((rs && rs.offset != null) ? _rangeOffsetPx(rs.offset, baseS[1] - baseS[0], lay.viewport) : 0);
      var pe = (re && re.offset != null) ? baseE[0] + _rangeOffsetPx(re.offset, baseE[1] - baseE[0], lay.viewport) : baseE[1];
      var sPct = ((ps - lay.startOffset) / cover) * 100;
      var ePct = ((pe - lay.startOffset) / cover) * 100;
      return { start: sPct, end: ePct, span: ePct - sPct };
    }
    var fullPx = 0;
    try {
      var source = tl && tl.source;
      if (source && _isElement(source) && _isConnected(source)) {
        var ph = (tl._zwResolvedAxis === 'x' || tl._zwResolvedAxis === 'y') ? tl._zwResolvedAxis : _resolveAxisName(source, tl._zwAxis || 'block');
        var sz = ph === 'x' ? _scrollSize(source, 'width') : _scrollSize(source, 'height');
        var cl = ph === 'x' ? (Number(source.clientWidth) || 0) : (Number(source.clientHeight) || 0);
        fullPx = sz - cl;
      }
    } catch (_eArPx) {}
    if (!(fullPx > 0)) fullPx = 1;
    var sOff = (rs && rs.offset != null) ? _rangeOffsetPx(rs.offset, fullPx, 0) : 0;
    var eOff = (re && re.offset != null) ? _rangeOffsetPx(re.offset, fullPx, 0) : fullPx;
    var sP = (sOff / fullPx) * 100;
    var eP = (eOff / fullPx) * 100;
    return { start: sP, end: eP, span: eP - sP };
  }
  function _rememberInlineStyle(anim, target, prop) {
    if (!anim._zwOrigInlineStyle) anim._zwOrigInlineStyle = {};
    if (Object.prototype.hasOwnProperty.call(anim._zwOrigInlineStyle, prop)) return;
    var val = '', pri = '';
    try { val = target.style.getPropertyValue(prop) || ''; pri = target.style.getPropertyPriority(prop) || ''; } catch (_eRs) {}
    anim._zwOrigInlineStyle[prop] = { value: val, priority: pri };
  }
  function _restoreScrollEffectStyle(anim, target) {
    var map = anim._zwOrigInlineStyle;
    if (!map || !target || !target.style) return;
    for (var prop in map) {
      if (!Object.prototype.hasOwnProperty.call(map, prop)) continue;
      var orig = map[prop];
      try {
        if (orig.value) target.style.setProperty(prop, orig.value, orig.priority);
        else target.style.removeProperty(prop);
      } catch (_eRest) {}
    }
  }
  function _applyScrollEffect(anim) {
    var eff = anim._effect;
    var timing = _computeScrollTiming(anim);
    if (!timing) return;
    anim._zwLastTiming = timing;
    var target = (eff && eff._timing && eff._timing.target) || anim._zwTarget || null;
    if (!target || !target.style) return;
    var kfs = null;
    try { kfs = eff._keyframes; } catch (_eK) {}
    if (!Array.isArray(kfs) || !kfs.length) return;
    var p = timing.progress;
    if (p == null) {
      _restoreScrollEffectStyle(anim, target);
      return;
    }
    var kf0 = null, kf1 = null;
    for (var i = 0; i < kfs.length; i++) {
      var k = kfs[i] || {};
      var off = (typeof k.computedOffset === 'number' && isFinite(k.computedOffset)) ? k.computedOffset : (k.offset != null ? Number(k.offset) : null);
      if (off == null) continue;
      if (off <= p + 1e-9) { kf0 = { k: k, off: off }; }
      if (off >= p - 1e-9) { kf1 = { k: k, off: off }; break; }
    }
    if (!kf0 && kfs[0]) kf0 = { k: kfs[0], off: 0 };
    if (!kf1 && kfs[kfs.length - 1]) kf1 = { k: kfs[kfs.length - 1], off: 1 };
    if (!kf0) return;
    if (!kf1) kf1 = kf0;
    var span = kf1.off - kf0.off;
    var local = span > 1e-9 ? Math.max(0, Math.min(1, (p - kf0.off) / span)) : 1;
    for (var prop in kf0.k) {
      if (!Object.prototype.hasOwnProperty.call(kf0.k, prop)) continue;
      if (prop === 'offset' || prop === 'computedOffset' || prop === 'easing' || prop === 'composite') continue;
      var a = kf0.k[prop];
      var b = (kf1.k[prop] !== undefined) ? kf1.k[prop] : a;
      if (a && typeof a === 'object' && a.value != null) a = a.value;
      if (b && typeof b === 'object' && b.value != null) b = b.value;
      if (a === undefined) continue;
      var val = _interpScalar(a, b, local);
      var kprop = _kebabProp(prop);
      _rememberInlineStyle(anim, target, kprop);
      try { target.style.setProperty(kprop, String(val)); } catch (_eSetP) {}
    }
  }
  function _finishDeferred(anim) {
    if (!anim._finishedP) return;
    anim._finishedP = new Promise(function (res, rej) {
      anim._zwFinishedResolve = res;
      anim._zwFinishedReject = rej;
    });
  }
  function _resolveFinishedAnim(anim) {
    if (anim._zwFinishedResolve) {
      var fr = anim._zwFinishedResolve;
      anim._zwFinishedResolve = null;
      anim._zwFinishedReject = null;
      try { fr(anim); } catch (_eFrs) {}
    }
    var curSnap = null;
    try { curSnap = _curNum(anim); } catch (_eCs) {}
    var tlSnap = _timelineTimeNum(anim._timeline);
    _scheduleFinishEvent(anim, curSnap, tlSnap, true);
  }
  function _updateOneScrollAnim(anim) {
    if (!_isScrollAnim(anim)) return;
    if (anim._playState === 'idle' || anim._cancelled) return;
    _ensureAnimListeners(anim);
    var cur = _curNum(anim);
    var rate = (typeof anim._zwPlaybackRate === 'number' && isFinite(anim._zwPlaybackRate)) ? anim._zwPlaybackRate : 1;
    if (anim._playState === 'running' && !anim._zwReadyPending && cur != null && rate !== 0) {
      var endPct = rate > 0 ? _scrollEffectEndPct(anim) : 100;
      if ((rate > 0 && cur >= endPct) || (rate < 0 && cur <= 0)) {
        if (anim._zwStartVal == null && rate > 0) anim._zwStartVal = 0;
        anim._playState = 'finished';
        anim._zwHoldCur = null;
        _resolveFinishedAnim(anim);
      }
    } else if (anim._playState === 'finished' && anim._zwHoldCur == null && !anim._zwReadyPending) {
      var rawC = _rawCurNum(anim);
      var endPctRevive = rate > 0 ? _scrollEffectEndPct(anim) : 100;
      if (rawC != null && ((rate > 0 && rawC < endPctRevive) || (rate < 0 && rawC > 0))) {
        anim._playState = 'running';
        anim._zwHoldCur = null;
        _finishDeferred(anim);
      }
    }
    try { _applyScrollEffect(anim); } catch (_eUpOne) {}
  }
  function _tickScrollAnims() {
    for (var i = 0; i < _scrollAnims.length; i++) {
      var a = _scrollAnims[i];
      try {
        if (a && a._zwReadyPending) _resolveReadyNow(a);
        _updateOneScrollAnim(a);
      } catch (_eTick) {}
    }
  }
  globalThis.__zwScrollAnimTick = _tickScrollAnims;
  // Hook scroll events on window (capture) to update animations promptly.
  try { globalThis.addEventListener('scroll', function () { _tickScrollAnims(); }, true); } catch (_eGSc) {}
  // Hook requestAnimationFrame so animation updates happen on frame.
  var _origRaf = globalThis.requestAnimationFrame;
  if (typeof _origRaf === 'function') {
    globalThis.requestAnimationFrame = function (cb) {
      var args = Array.prototype.slice.call(arguments);
      args[0] = function () {
        _tickScrollAnims();
        if (typeof cb === 'function') return cb.apply(this, arguments);
      };
      return _origRaf.apply(this, args);
    };
  }
  // ---------- Element.animate hook for scroll timelines ----------
  function _rangePublic(raw, parsed) {
    if (raw === 'normal') return 'normal';
    if (typeof raw === 'string') {
      if (parsed && parsed.rangeName) return { rangeName: parsed.rangeName, offset: parsed.offset };
      return raw;
    }
    if (raw && typeof raw === 'object' && parsed) {
      var out = {};
      if (raw.rangeName !== undefined && raw.rangeName !== null) out.rangeName = String(raw.rangeName);
      if (parsed.offset !== null && parsed.offset !== undefined) out.offset = parsed.offset;
      return out;
    }
    return raw;
  }
  function _parseRangeOption(v, vp) {
    if (v === undefined || v === null) return null;
    if (typeof v === 'string') {
      var s = v.trim();
      if (!s) throw _typeErr('Invalid range');
      if (/^normal$/i.test(s)) return { rangeName: 'normal', offset: null };
      var m = /^(cover|contain|entry|exit|entry-crossing|exit-crossing|scroll)\s*(.*)$/.exec(s);
      if (!m) {
        if (/^calc\(/i.test(s) || /^-?(?:\d+\.?\d*|\.\d+)(?:%|px|in|cm|mm|pt|pc)$/i.test(s)) {
          return { rangeName: null, offset: _rangeOffsetValue(s, vp) };
        }
        throw _typeErr('Invalid range name');
      }
      var rest = (m[2] || '').trim();
      if (!rest) return { rangeName: m[1], offset: null };
      if (/em|rem|vh|vw|vmin|vmax|ex|ch/i.test(rest)) throw _typeErr('Relative units are not supported');
      return { rangeName: m[1], offset: _rangeOffsetValue(rest, vp) };
    }
    if (typeof v === 'object') {
      if (v instanceof CSSNumericCtor) {
        return { rangeName: null, offset: _rangeOffsetValue(v, vp) };
      }
      if (CSSUnitValueCtor && v instanceof CSSUnitValueCtor) {
        return { rangeName: null, offset: _rangeOffsetValue(v, vp) };
      }
      var rn = (v.rangeName !== undefined && v.rangeName !== null) ? String(v.rangeName) : null;
      if (rn && !/^(cover|contain|entry|exit|entry-crossing|exit-crossing|scroll)$/.test(rn)) throw _typeErr('Invalid range name');
      var off = (v.offset !== undefined && v.offset !== null) ? _rangeOffsetValue(v.offset, vp) : null;
      return { rangeName: rn, offset: off };
    }
    throw _typeErr('Invalid range option');
  }
  function _rangeOffsetValue(v, vp) {
    if (typeof v === 'string') {
      if (/em|rem|vh|vw|vmin|vmax|ex|ch/i.test(v)) throw _typeErr('Relative units are not supported');
      var s = v.trim();
      if (/^calc\(/i.test(s)) {
        var ce = s.replace(/^calc\(/i, '').replace(/\)$/i, '');
        if (/^[\d\s+\-*/()%.]+$/.test(ce)) {
          var cev = ce.replace(/(-?(?:\d+\.?\d*|\.\d+))%/g, function (_m, n0) { return '(' + Number(n0) + ')'; });
          try { var cnum = (new Function('return (' + cev + ');'))(); if (typeof cnum === 'number' && isFinite(cnum)) return _pct(cnum); } catch (_eCp) {}
        }
        return s;
      }
      if (/%$/.test(s)) {
        var n = parseFloat(s);
        if (!isFinite(n)) throw _typeErr('Invalid offset');
        return _pct(n);
      }
      var px = _toPxNumber(v, vp || 0);
      return _px(px);
    }
    if (typeof v === 'number') {
      // string/numeric handling: numbers interpreted as pixels? CSSNumberish offset
      return _px(v);
    }
    if (v && typeof v === 'object') {
      var text = String(v);
      if (/em|rem|vh|vw|vmin|vmax|ex|ch/i.test(text)) throw _typeErr('Relative units are not supported');
      if (CSSUnitValueCtor && v instanceof CSSUnitValueCtor) {
        var unit = String(v._zwOmUnit || v.unit || '');
        if (unit === 'percent') return _pct(Number(v._zwOmValue));
        if (unit === 'px') return _px(Number(v._zwOmValue));
        try { var conv = v.to('px'); return _px(Number(conv._zwOmValue)); } catch (_eConv) {}
        return _px(_toPxNumber(v, vp || 0));
      }
      if (/%/.test(text) || /^calc\(/i.test(text)) return v;
      try {
        var pxv = _toPxNumber(v, vp || 0);
        return _px(pxv);
      } catch (_eRv) {
        throw _typeErr('Invalid range offset');
      }
    }
    throw _typeErr('Invalid range offset');
  }
  function _pctValue(v) {
    if (!v || typeof v !== 'object') return null;
    var s = String(v);
    if (/^[\s-]*\d+(?:\.\d+)?%$/.test(s)) return parseFloat(s);
    // CSSMathSum(percent, px) etc: inspect string calc for % token if simple.
    var m = /^calc\(([^)]*)\)$/.exec(s);
    if (m) {
      var pm = /(-?(?:\d+\.?\d*|\.\d+))%/.exec(m[1]);
      if (pm) return Number(pm[1]);
    }
    return null;
  }
  globalThis.__zwScrollAnimAnimate = function (target, keyframes, options, sel, handle) {
    var tl = options.timeline;
    if (!(tl instanceof ScrollTimeline)) throw _typeErr('Invalid timeline');
    var timing = {};
    for (var k in options) {
      if (!Object.prototype.hasOwnProperty.call(options, k)) continue;
      if (k === 'timeline' || k === 'rangeStart' || k === 'rangeEnd' || k === 'id' || k === 'trigger') continue;
      timing[k] = options[k];
    }
    var eff = (typeof globalThis.__zwScrollKfCreateEffect === 'function') ? globalThis.__zwScrollKfCreateEffect(target, keyframes, timing) : new OrigKeyframeEffect(target, keyframes, timing);
    var anim = new OrigAnimation(eff, tl);
    anim._zwTarget = target;
    anim._sel = sel;
    anim._handle = handle;
    if (options.id != null) anim.id = String(options.id);
    try {
      var rangeStartRaw = (options.rangeStart !== undefined) ? options.rangeStart : 'normal';
      var rangeEndRaw = (options.rangeEnd !== undefined) ? options.rangeEnd : 'normal';
      var rangeStart = _parseRangeOption(rangeStartRaw, 0);
      var rangeEnd = _parseRangeOption(rangeEndRaw, 0);
      anim._zwRangeStart = rangeStart;
      anim._zwRangeEnd = rangeEnd;
      anim._zwRangeStartRaw = rangeStartRaw;
      anim._zwRangeEndRaw = rangeEndRaw;
      var rangeProp = function (which) {
        return {
          get: function () {
            if (which === 'start') return _rangePublic(this._zwRangeStartRaw, this._zwRangeStart);
            return _rangePublic(this._zwRangeEndRaw, this._zwRangeEnd);
          },
          set: function (v) {
            var parsed = _parseRangeOption(v, 0);
            if (which === 'start') { this._zwRangeStart = parsed; this._zwRangeStartRaw = v; }
            else { this._zwRangeEnd = parsed; this._zwRangeEndRaw = v; }
            _syncRangeStartTime(this);
            _updateOneScrollAnim(this);
          },
          enumerable: true, configurable: true
        };
      };
      Object.defineProperty(anim, 'rangeStart', rangeProp('start'));
      Object.defineProperty(anim, 'rangeEnd', rangeProp('end'));
    } catch (_eRng) { throw _eRng; }
    _initScrollAnim(anim);
    anim.play();
    return anim;
  };
  // Validate KeyframeEffect constructor timing values (progress-based WPT checks).
  try {
    if (typeof OrigKeyframeEffect === 'function' && globalThis.KeyframeEffect === OrigKeyframeEffect) {
      var ScrollAwareKeyframeEffect = function KeyframeEffect(target, keyframes, options) {
        if (!(this instanceof ScrollAwareKeyframeEffect)) {
          throw _typeErr("Failed to construct 'KeyframeEffect': Please use the 'new' operator.");
        }
        var args = Array.prototype.slice.call(arguments);
        var opt = args[2];
        if (args.length >= 3 && opt && typeof opt === 'object') {
          if (Object.prototype.hasOwnProperty.call(opt, 'duration') && opt.duration !== undefined) {
            if (opt.duration !== 'auto') {
              if (typeof opt.duration !== 'number' || isNaN(opt.duration) || opt.duration < 0) {
                throw _typeErr('Invalid duration');
              }
            }
          }
        }
        var eff;
        if (typeof Reflect === 'object' && Reflect && typeof Reflect.construct === 'function') {
          eff = Reflect.construct(OrigKeyframeEffect, args, ScrollAwareKeyframeEffect);
        } else {
          eff = new OrigKeyframeEffect(args[0], args[1], args[2]);
        }
        return eff;
      };
      try { Object.defineProperty(ScrollAwareKeyframeEffect, 'length', { value: 1, configurable: true }); } catch (_eKfL) {}
      Object.defineProperty(ScrollAwareKeyframeEffect, 'prototype', { value: OrigKeyframeEffect.prototype, writable: false, enumerable: false, configurable: false });
      try { Object.defineProperty(OrigKeyframeEffect.prototype, 'constructor', { value: ScrollAwareKeyframeEffect, writable: true, enumerable: false, configurable: true }); } catch (_eKfC) {}
      _expose('KeyframeEffect', ScrollAwareKeyframeEffect);
    }
  } catch (_eKfWrap) {}
  _ensureAnimET();
  // Wrap global Animation so scroll-timeline animations are initialized at construction.
  try {
    if (typeof OrigAnimation === 'function' && globalThis.Animation === OrigAnimation) {
      var ScrollAwareAnimation = function Animation(effect, timeline) {
        if (!(this instanceof ScrollAwareAnimation)) {
          throw _typeErr("Failed to construct 'Animation': Please use the 'new' operator.");
        }
        var anim;
        if (typeof Reflect === 'object' && Reflect && typeof Reflect.construct === 'function') {
          anim = Reflect.construct(OrigAnimation, [effect, timeline], ScrollAwareAnimation);
        } else {
          anim = new OrigAnimation(effect, timeline);
        }
        if (timeline instanceof ScrollTimeline) _initScrollAnim(anim);
        return anim;
      };
      try { Object.defineProperty(ScrollAwareAnimation, 'name', { value: 'Animation', configurable: true }); } catch (_eWn) {}
      try { Object.defineProperty(ScrollAwareAnimation, 'length', { value: 0, configurable: true }); } catch (_eWl) {}
      Object.defineProperty(ScrollAwareAnimation, 'prototype', { value: OrigAnimation.prototype, writable: false, enumerable: false, configurable: false });
      try { Object.defineProperty(OrigAnimation.prototype, 'constructor', { value: ScrollAwareAnimation, writable: true, enumerable: false, configurable: true }); } catch (_eCtor) {}
      _expose('Animation', ScrollAwareAnimation);
    }
  } catch (_eWrap) {}
  globalThis.__zwScrollKfGeom = { animRange: _animRangeCoords, viewLayout: _viewTimelineLayout, basePx: _rangeBasePx, parseRange: _parseRangeOption,
    beginViewCache: function () { _zwViewLayCache = (typeof Map === 'function') ? new Map() : null; },
    endViewCache: function () { _zwViewLayCache = null; } };
  // Expose constructors non-enumerably.
  _expose('ScrollTimeline', ScrollTimeline);
  _expose('ViewTimeline', ViewTimeline);
})();
