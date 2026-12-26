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
    } catch (_eCs0) {}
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
    return _resolveAxisWithWM(axis, _writingModeFull(el));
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
      if (vertical && _direction(el) === 'rtl') return true;
      if (wm === 'sideways-lr') return true;
      return false;
    }
    return false;
  }
  // Logical overflow / single-axis scroll container helpers. CSSOM may not expose
  // overflow-block/overflow-inline via computed style, so fall back to inline and
  // matched CSSStyleRule declarations (same strategy as scroll-padding lookup).
  function _inlineDecl(el, prop) {
    try {
      var st = el && el.style;
      if (!st) return '';
      var v = st.getPropertyValue ? st.getPropertyValue(prop) : '';
      if (!v) {
        var camel = prop.replace(/-([a-z])/g, function (_m, c) { return c.toUpperCase(); });
        if (st[camel] != null) v = st[camel];
      }
      return String(v == null ? '' : v).trim();
    } catch (_eInl) { return ''; }
  }
  var _ruleDeclCache = new WeakMap(), _effOverflowCache = new WeakMap();
  function _elDeclKey(el) {
    try { return String(el.className || '') + '|' + String(el.id || '') + '|' + String(el.style && el.style.cssText || ''); } catch (_eDk) { return ''; }
  }
  function _ruleDecl(el, prop) {
    if (!el || typeof el !== 'object') return '';
    var key0 = _elDeclKey(el);
    var ent = _ruleDeclCache.get(el);
    if (!ent) { ent = Object.create(null); _ruleDeclCache.set(el, ent); }
    var hit = ent[prop];
    if (hit && hit.k === key0) return hit.v;
    var val = '';
    try {
      var sheets = globalThis.document && globalThis.document.styleSheets || [];
      for (var si = 0; si < sheets.length; si++) {
        var rules = null;
        try { rules = sheets[si].cssRules || []; } catch (_eRl) { rules = []; }
        for (var ri = 0; ri < rules.length; ri++) {
          var ru = rules[ri], rs = ru && ru.style;
          if (!ru || !rs || !ru.selectorText || !_ruleMatchesEl(el, ru.selectorText)) continue;
          var rv = rs.getPropertyValue ? rs.getPropertyValue(prop) : '';
          if (!rv) {
            var camel = prop.replace(/-([a-z])/g, function (_m, c) { return c.toUpperCase(); });
            if (rs[camel] != null) rv = rs[camel];
          }
          if (rv != null && String(rv).trim() !== '') val = String(rv).trim();
        }
      }
    } catch (_eRuleScan) {}
    ent[prop] = { k: key0, v: val };
    return val;
  }
  function _writingModeFull(el) {
    var inline = _inlineDecl(el, 'writing-mode').toLowerCase();
    if (inline) return inline;
    var comp = _cs(el, 'writing-mode').toLowerCase();
    if (comp) return comp;
    var rv = _ruleDecl(el, 'writing-mode').toLowerCase();
    return rv || 'horizontal-tb';
  }
  function _isRootScrollEl(el) {
    try {
      var doc = globalThis.document;
      return !!(doc && el && (el === doc.scrollingElement || el === doc.documentElement));
    } catch (_eRootChk) { return false; }
  }
  function _effectiveOverflow(el, physical) {
    var key0 = _elDeclKey(el);
    var ent = _effOverflowCache.get(el);
    if (!ent) { ent = Object.create(null); _effOverflowCache.set(el, ent); }
    var hit0 = ent[physical];
    if (hit0 && hit0.k === key0) return hit0.v;
    var res = _effectiveOverflowUncached(el, physical);
    ent[physical] = { k: key0, v: res };
    return res;
  }
  function _effectiveOverflowUncached(el, physical) {
    var wm = _writingModeFull(el);
    var vertical = wm.indexOf('vertical') === 0 || wm.indexOf('sideways') === 0;
    var lprop = physical === 'x'
      ? (vertical ? 'overflow-block' : 'overflow-inline')
      : (vertical ? 'overflow-inline' : 'overflow-block');
    var lv = _inlineDecl(el, lprop) || _ruleDecl(el, lprop) || _cs(el, lprop);
    if (lv) return String(lv).trim().toLowerCase();
    var pp = 'overflow-' + physical;
    var pv = _inlineDecl(el, pp) || _ruleDecl(el, pp) || _cs(el, pp);
    if (!pv) {
      var sh = _inlineDecl(el, 'overflow') || _ruleDecl(el, 'overflow') || _cs(el, 'overflow');
      if (sh) {
        var toks = String(sh).trim().toLowerCase().split(/\s+/);
        pv = toks.length > 1 ? (physical === 'x' ? toks[0] : toks[1]) : toks[0];
      }
    }
    return String(pv || '').trim().toLowerCase();
  }
  function _scrollValueOk(v, isRoot) {
    return v === 'auto' || v === 'scroll' || v === 'hidden' || v === 'overlay' || (isRoot && (v === 'visible' || v === ''));
  }
  function _boxScrollEligible(el) {
    if (!_isEl(el) || !el.isConnected) return false;
    if (_isRootScrollEl(el)) return true;
    var disp = _cs(el, 'display').toLowerCase();
    return !(disp === 'none' || disp === 'inline' || disp === 'contents');
  }
  function _axisScrollable(el, physical) {
    if (!_boxScrollEligible(el)) return false;
    return _scrollValueOk(_effectiveOverflow(el, physical), _isRootScrollEl(el));
  }
  function _isScroller(el) {
    if (!_boxScrollEligible(el)) return false;
    var isRoot = _isRootScrollEl(el);
    return _scrollValueOk(_effectiveOverflow(el, 'x'), isRoot) ||
      _scrollValueOk(_effectiveOverflow(el, 'y'), isRoot);
  }
  function _resolveAxisWithWM(axis, wm) {
    var vertical = wm.indexOf('vertical') === 0 || wm.indexOf('sideways') === 0;
    if (axis === 'x') return 'x';
    if (axis === 'y') return 'y';
    if (axis === 'block') return vertical ? 'x' : 'y';
    if (axis === 'inline') return vertical ? 'y' : 'x';
    return 'y';
  }
  function _containBlocksPropagation(body) {
    var c = _inlineDecl(body, 'contain') || _ruleDecl(body, 'contain') || _cs(body, 'contain');
    var toks = String(c || '').toLowerCase().split(/\s+/);
    for (var i = 0; i < toks.length; i++) {
      if (toks[i] === 'style' || toks[i] === 'layout' || toks[i] === 'paint' || toks[i] === 'content' || toks[i] === 'strict') return true;
    }
    return false;
  }
  function _viewportWritingMode() {
    var doc = globalThis.document, html = doc && doc.documentElement, body = doc && doc.body;
    var hwm = html ? _writingModeFull(html) : 'horizontal-tb';
    if (hwm === 'horizontal-tb' && body && !_containBlocksPropagation(body)) {
      var bwm = _writingModeFull(body);
      if (bwm && bwm !== 'horizontal-tb') return bwm;
    }
    return hwm;
  }
  function _ancestorChainStart(el) {
    var p = null;
    try { p = el.parentElement; } catch (_ePa) {}
    if (!p) return null;
    var pos = _cs(el, 'position').toLowerCase();
    if (pos === 'absolute' || pos === 'fixed') {
      while (p) {
        var pp = _cs(p, 'position').toLowerCase();
        if (pp && pp !== 'static') break;
        try { p = p.parentElement; } catch (_ePa2) { p = null; }
      }
    }
    return p;
  }
  function _resolveAncestorSource(subject, axis) {
    if (!_isEl(subject)) return null;
    var start = _ancestorChainStart(subject);
    var anchor = null, p = start, guard = 0;
    while (p && guard++ < 128) {
      if (_isScroller(p)) { anchor = p; break; }
      try { p = p.parentElement; } catch (_eA1) { p = null; }
    }
    var physical;
    if (axis === 'x' || axis === 'y') physical = axis;
    else if (anchor) {
      var wm = _isRootScrollEl(anchor) ? _viewportWritingMode() : _writingModeFull(anchor);
      physical = _resolveAxisWithWM(axis || 'block', wm);
    } else {
      physical = _resolveAxisWithWM(axis || 'block', _viewportWritingMode());
    }
    var source = null;
    p = start; guard = 0;
    while (p && guard++ < 128) {
      if (_isScroller(p) && _axisScrollable(p, physical)) { source = p; break; }
      try { p = p.parentElement; } catch (_eA2) { p = null; }
    }
    if (!source) {
      try { source = globalThis.document && (globalThis.document.scrollingElement || globalThis.document.documentElement); } catch (_eA3) { source = null; }
    }
    return { source: source || null, physical: physical, anchor: anchor };
  }
  globalThis.__zwScrollAxisScrollable = _axisScrollable;
  globalThis.__zwScrollResolveAncestorSource = _resolveAncestorSource;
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
    var rootPos50 = '';
    try { rootPos50 = String(_cs(el, 'position') || 'static').toLowerCase(); } catch (_eRp50) {}
    function walk(node, depth, hasPosAnc) {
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
        var cpos50 = 'static';
        try { cpos50 = String(_cs(c, 'position') || 'static').toLowerCase(); } catch (_eCp50) {}
        var out50 = (cpos50 === 'absolute' || cpos50 === 'fixed');
        if (out50 && (cpos50 === 'fixed' || !hasPosAnc)) continue;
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
        // 内嵌滚动容器自身裁剪其内容（css-overflow-3 §3.1）：祖先滚动区只计其
        // 边框盒，不把内层 overflow 内容传播到外层 scrollWidth/scrollHeight。
        if (!_isScroller(c)) {
          walk(c, depth + 1, hasPosAnc || (cpos50 !== 'static' && cpos50 !== ''));
        }
      }
    }
    walk(el, 0, rootPos50 !== '' && rootPos50 !== 'static');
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
  var _autoPadCache = new WeakMap();
  function _evalPadCalc(expr, viewport, fontSize) {
    var s = String(expr || '').trim();
    if (!/^calc\(/i.test(s) || s.charAt(s.length - 1) !== ')') return null;
    s = s.slice(5, -1).trim();
    var i = 0, n = s.length, total = 0, first = true;
    while (i < n) {
      while (i < n && /\s/.test(s.charAt(i))) i++;
      if (i >= n) break;
      var sign = 1;
      if (s.charAt(i) === '+' || s.charAt(i) === '-') {
        if (s.charAt(i) === '-') sign = -1;
        i++;
        while (i < n && /\s/.test(s.charAt(i))) i++;
      } else if (!first) return null;
      first = false;
      var m = /^(\d+(?:\.\d+)?|\.\d+)(px|%|em|rem)/i.exec(s.slice(i));
      if (!m) return null;
      var num = Number(m[1]), unit = m[2].toLowerCase();
      i += m[0].length;
      var term = unit === '%' ? num * (viewport || 0) / 100
        : (unit === 'em' || unit === 'rem') ? num * (fontSize || 16) : num;
      total += sign * term;
    }
    return first ? null : total;
  }
  function _padPx(token, viewport, fontSize) {
    var txt = String(token || '').trim();
    var m = /^(-?(?:\d+\.?\d*|\.\d+))(px|%)$/i.exec(txt);
    if (m) return m[2] === '%' ? Number(m[1]) * (viewport || 0) / 100 : Number(m[1]);
    if (/^calc\(/i.test(txt)) return _evalPadCalc(txt, viewport, fontSize);
    return null;
  }
  function _padTokenFromText(text, side, viewport, fontSize) {
    var src = String(text || '').trim(), toks = [], cur = '', depth = 0;
    for (var ti = 0; ti < src.length; ti++) {
      var tc = src.charAt(ti);
      if (tc === '(') depth++;
      else if (tc === ')' && depth > 0) depth--;
      if (/\s/.test(tc) && depth === 0) {
        if (cur) { toks.push(cur); cur = ''; }
      } else cur += tc;
    }
    if (cur) toks.push(cur);
    if (!toks.length || !toks[0]) return null;
    return _padPx(side === 'start' ? toks[0] : (toks[1] || toks[0]), viewport, fontSize);
  }
  function _ruleMatchesEl(el, sel) {
    try { if (typeof el.matches === 'function') return el.matches(sel); } catch (_eM) {}
    try {
      var cls = sel.match(/\.([A-Za-z0-9_-]+)/g) || [];
      for (var i = 0; i < cls.length; i++) {
        if (!el.classList || !el.classList.contains(cls[i].slice(1))) return false;
      }
      return cls.length > 0;
    } catch (_eM2) { return false; }
  }
  function _padFromStyleElementText(scroller, logical, side, props, viewport, fontSize) {
    var val = null;
    try {
      var styles = (globalThis.document && globalThis.document.querySelectorAll)
        ? globalThis.document.querySelectorAll('style') : [];
      for (var si = 0; si < styles.length; si++) {
        var txt = String((styles[si] && styles[si].textContent) || '').replace(/\/\*[\s\S]*?\*\//g, '');
        if (!/scroll-padding/.test(txt)) continue;
        var re = /([^{}]+)\{([^{}]*)\}/g;
        var m;
        while ((m = re.exec(txt))) {
          var sels = String(m[1] || '').split(',');
          var hit = false;
          for (var s = 0; s < sels.length; s++) {
            var sel = sels[s].trim();
            if (!sel || sel.charAt(0) === '@') continue;
            if (_ruleMatchesEl(scroller, sel)) { hit = true; break; }
          }
          if (!hit) continue;
          var decls = String(m[2] || '').split(';');
          for (var di = 0; di < decls.length; di++) {
            var ci = decls[di].indexOf(':');
            if (ci <= 0) continue;
            var prop = decls[di].slice(0, ci).trim().toLowerCase();
            var raw = decls[di].slice(ci + 1).trim();
            if (!raw || raw === 'auto') continue;
            if (prop === 'scroll-padding-' + logical) val = _padTokenFromText(raw, side, viewport, fontSize);
            else if (prop === 'scroll-padding-' + logical + '-' + side) val = _padPx(raw, viewport, fontSize);
            else if (prop === props[0] || prop === props[1]) val = _padPx(raw, viewport, fontSize);
          }
        }
      }
    } catch (_ePadStyle) {}
    return val;
  }
  function _computeAutoPad(scroller, side, physical, viewport) {
    var wm = _writingMode(scroller);
    var vertical = wm.indexOf('vertical') === 0 || wm.indexOf('sideways') === 0;
    var logical = (physical === 'x') ? (vertical ? 'block' : 'inline') : (vertical ? 'inline' : 'block');
    var physSide = physical === 'x'
      ? (side === 'start' ? 'left' : 'right')
      : (side === 'start' ? 'top' : 'bottom');
    var props = ['scroll-padding-' + logical + '-' + side, 'scroll-padding-' + physSide];
    var fontSize = parseFloat(_cs(scroller, 'font-size')) || 16;
    var val = null;
    for (var pi = 0; pi < props.length && val == null; pi++) {
      var raw = _cs(scroller, props[pi]);
      if (raw && raw !== 'auto') val = _padPx(raw, viewport, fontSize);
      if (val == null) {
        try { var inl = scroller.style.getPropertyValue(props[pi]); if (inl && inl !== 'auto') val = _padPx(inl, viewport, fontSize); } catch (_eIp) {}
      }
    }
    if (val == null) {
      var sh1 = _cs(scroller, 'scroll-padding-' + logical);
      if (sh1) val = _padTokenFromText(sh1, side, viewport, fontSize);
      if (val == null) {
        try { var shI = scroller.style.getPropertyValue('scroll-padding-' + logical); if (shI) val = _padTokenFromText(shI, side, viewport, fontSize); } catch (_eShI) {}
      }
      if (val == null) {
        try { var sh = scroller.style.getPropertyValue('scroll-padding'); if (sh) val = _padTokenFromText(sh, side, viewport, fontSize); } catch (_eSh) {}
      }
    }
    if (val == null) {
      try {
        var sheets = globalThis.document && globalThis.document.styleSheets || [];
        for (var si = 0; si < sheets.length; si++) {
          var rules = sheets[si].cssRules || [];
          for (var ri = 0; ri < rules.length; ri++) {
            var ru = rules[ri], rs = ru && ru.style;
            if (!ru || !rs || !ru.selectorText || !_ruleMatchesEl(scroller, ru.selectorText)) continue;
            var rv = rs.getPropertyValue('scroll-padding-' + logical);
            if (rv && rv !== 'auto') val = _padTokenFromText(rv, side, viewport, fontSize);
            var rs1 = rs.getPropertyValue('scroll-padding-' + logical + '-' + side);
            if (rs1 && rs1 !== 'auto') val = _padPx(rs1, viewport, fontSize);
            var rp1 = rs.getPropertyValue(props[0]), rp2 = rs.getPropertyValue(props[1]);
            if (rp1 && rp1 !== 'auto') val = _padPx(rp1, viewport, fontSize);
            if (rp2 && rp2 !== 'auto') val = _padPx(rp2, viewport, fontSize);
          }
        }
      } catch (_eRules) {}
    }
    if (val == null) val = _padFromStyleElementText(scroller, logical, side, props, viewport, fontSize);
    return val == null ? 0 : val;
  }
  globalThis.__zwScrollAutoPad = function (scroller, side, physical, viewport) {
    var key = '';
    try { key = String(scroller.className || '') + '|' + String(scroller.style && scroller.style.cssText || ''); } catch (_ePdKey) {}
    var hit = _autoPadCache.get(scroller);
    if (hit && hit.key === key) return side === 'start' ? hit.start : hit.end;
    var startV = _computeAutoPad(scroller, 'start', physical, viewport);
    var endV = _computeAutoPad(scroller, 'end', physical, viewport);
    _autoPadCache.set(scroller, { key: key, start: startV, end: endV });
    return side === 'start' ? startV : endV;
  };
  function _scrollClientPx(el, physical) {
    var v = 0;
    try { v = physical === 'x' ? (Number(el.clientWidth) || 0) : (Number(el.clientHeight) || 0); } catch (_eScCli0) {}
    try {
      var doc = globalThis.document;
      if (doc && doc.compatMode === 'BackCompat' && el === doc.body && doc.documentElement) {
        var rv = physical === 'x' ? (Number(doc.documentElement.clientWidth) || 0)
          : (Number(doc.documentElement.clientHeight) || 0);
        if (rv > 0) return rv;
      }
    } catch (_eScCli1) {}
    return v;
  }
  globalThis.__zwScrollSourceAtEnd = function (tl) {
    try {
      var src = tl && tl.source;
      if (!_isScroller(src)) return false;
      var physical = _resolveAxis(src, tl.axis || 'block');
      var size = _fullSize(src, physical === 'x' ? 'width' : 'height');
      var client = _scrollClientPx(src, physical);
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
    var physical = (tl._zwResolvedAxis === 'x' || tl._zwResolvedAxis === 'y')
      ? tl._zwResolvedAxis : _resolveAxis(source, tl.axis || 'block');
    if (!_axisScrollable(source, physical)) return null;
    var size = _fullSize(source, physical === 'x' ? 'width' : 'height');
    var client = _scrollClientPx(source, physical);
    var range = size - client;
    if (!(range > 0)) return null;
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
