// part49-scroll-keyframes.js — timeline-offset keyframe parsing for scroll/view timelines.
// Accepts `<range-name> <percentage>` / typed timeline offsets in programmatic keyframes,
// computes public getKeyframes() offsets and runtime computedOffsets from the animation's
// current timeline range, and leaves non-scroll timelines on their normal computedOffset=null path.
(function () {
  'use strict';

  var PrevKf = globalThis.KeyframeEffect;
  if (typeof PrevKf !== 'function') return;
  var CSSUnitValueCtor = globalThis.CSSUnitValue || null;
  var RangeNames = { cover: 1, contain: 1, entry: 1, exit: 1, 'entry-crossing': 1, 'exit-crossing': 1 };

  function _err(msg) { return new TypeError(String(msg)); }
  function _pctUnit(n) {
    try { if (globalThis.CSS && typeof globalThis.CSS.percent === 'function') return globalThis.CSS.percent(n); } catch (_eCssPct) {}
    if (CSSUnitValueCtor) { try { return new CSSUnitValueCtor(n, 'percent'); } catch (_eCu) {} }
    return { value: n, unit: 'percent' };
  }
  function _evalCalcPct(text) {
    var expr = String(text).trim().replace(/^calc\(/i, '').replace(/\)$/i, '');
    expr = expr.replace(/(-?(?:\d+\.?\d*|\.\d+))%/g, function (_m, n) { return '(' + (Number(n) / 100) + ')'; });
    if (!/^[\d\s+\-*/().]+$/.test(expr)) throw _err('Invalid offset');
    try {
      var v = (new Function('return (' + expr + ');'))();
      if (typeof v === 'number' && isFinite(v)) return v;
    } catch (_eCalc) {}
    throw _err('Invalid offset');
  }
  function _numOrNull(raw) {
    if (raw == null) return null;
    if (typeof raw === 'number') {
      if (!isFinite(raw)) throw _err('Invalid offset');
      return raw;
    }
    if (typeof raw === 'string') {
      var s = raw.trim();
      if (!s) throw _err('Invalid offset');
      if (/^calc\(/i.test(s)) return _evalCalcPct(s);
      if (/^[+-]?(?:\d+\.?\d*|\.\d+)%$/.test(s)) return Number(s.slice(0, -1)) / 100;
      if (/^[+-]?(?:\d+\.?\d*|\.\d+)$/.test(s)) return Number(s);
      throw _err('Invalid offset');
    }
    if (raw && typeof raw === 'object') {
      if (typeof raw.value === 'number' && raw.unit === 'percent') return raw.value / 100;
      if (typeof raw._zwOmValue === 'number' && String(raw._zwOmUnit || '') === 'percent') return raw._zwOmValue / 100;
    }
    throw _err('Invalid offset');
  }
  function _parseOffset(raw) {
    if (raw == null) return { kind: 'null' };
    if (typeof raw === 'object' && raw.rangeName !== undefined && raw.rangeName !== null) {
      var rn = String(raw.rangeName);
      if (!RangeNames[rn]) throw _err('Invalid range name');
      if (raw.offset == null) return { kind: 'timeline', rangeName: rn, percent: 0 };
      var pv = null;
      try {
        if (typeof raw.offset === 'object' && (raw.offset.unit != null || raw.offset._zwOmUnit != null)) {
          var u = String(raw.offset._zwOmUnit || raw.offset.unit || '').toLowerCase();
          if (u !== 'percent') throw _err('Invalid timeline offset');
          pv = Number(raw.offset.value != null ? raw.offset.value : raw.offset._zwOmValue);
        } else {
          pv = _numOrNull(raw.offset) * 100;
        }
      } catch (_ePv) { throw _err('Invalid timeline offset'); }
      if (!isFinite(pv)) throw _err('Invalid timeline offset');
      return { kind: 'timeline', rangeName: rn, percent: pv };
    }
    if (typeof raw === 'string') {
      var s = raw.trim();
      var m = /^(cover|contain|entry|exit|entry-crossing|exit-crossing)\s+([+-]?(?:\d+\.?\d*|\.\d+))%$/.exec(s);
      if (m) return { kind: 'timeline', rangeName: m[1], percent: Number(m[2]) };
      if (/(cover|contain|entry|exit|entry-crossing|exit-crossing)\b/.test(s)) throw _err('Invalid timeline offset');
    }
    var plain = _numOrNull(raw);
    if (!isFinite(plain) || plain < 0 || plain > 1) throw _err('offset must be in the range [0, 1]');
    return { kind: 'plain', value: plain };
  }
  function _propText(v) {
    if (v == null) return String(v);
    if (typeof v === 'string' || typeof v === 'number') return String(v);
    return String(v);
  }
  function _baseFrame(src) {
    var props = {};
    var k;
    for (k in src) {
      if (!Object.prototype.hasOwnProperty.call(src, k)) continue;
      if (k === 'offset' || k === 'easing' || k === 'composite') continue;
      props[k] = _propText(src[k]);
    }
    return {
      props: props,
      offset: _parseOffset(src.offset),
      easing: (src.easing != null) ? String(src.easing) : 'linear',
      composite: (src.composite != null) ? String(src.composite) : 'auto'
    };
  }
  function _parseKeyframes(keyframes) {
    if (keyframes == null) return null;
    if (Array.isArray(keyframes)) {
      return { frames: keyframes.map(function (src) { return _baseFrame((src && typeof src === 'object') ? src : {}); }) };
    }
    if (typeof keyframes !== 'object') return null;
    var hasArray = false;
    for (var k in keyframes) {
      if (!Object.prototype.hasOwnProperty.call(keyframes, k)) continue;
      if (Array.isArray(keyframes[k])) { hasArray = true; break; }
    }
    if (!hasArray) return { frames: [_baseFrame(keyframes)] };
    var spans = 0;
    for (var kp in keyframes) {
      if (!Object.prototype.hasOwnProperty.call(keyframes, kp)) continue;
      if (kp === 'offset' || kp === 'easing' || kp === 'composite') continue;
      spans = Math.max(spans, Array.isArray(keyframes[kp]) ? keyframes[kp].length : 1);
    }
    if (Array.isArray(keyframes.offset)) spans = Math.max(spans, keyframes.offset.length);
    if (spans === 0) spans = 1;
    var frames = [];
    for (var i = 0; i < spans; i++) {
      var props = {};
      for (var p in keyframes) {
        if (!Object.prototype.hasOwnProperty.call(keyframes, p)) continue;
        if (p === 'offset' || p === 'easing' || p === 'composite') continue;
        var raw = keyframes[p];
        var val = Array.isArray(raw) ? raw[Math.min(i, raw.length - 1)] : raw;
        props[p] = _propText(val);
      }
      var oRaw = Array.isArray(keyframes.offset) ? keyframes.offset[i] : keyframes.offset;
      var eRaw = Array.isArray(keyframes.easing) ? keyframes.easing[i] : keyframes.easing;
      var cRaw = Array.isArray(keyframes.composite) ? keyframes.composite[i] : keyframes.composite;
      frames.push({
        props: props,
        offset: _parseOffset(oRaw),
        easing: (eRaw != null) ? String(eRaw) : 'linear',
        composite: (cRaw != null) ? String(cRaw) : 'auto'
      });
    }
    return { frames: frames };
  }
  function _safeKeyframes(frames) {
    return frames.map(function (f) {
      var out = { offset: null };
      for (var p in f.props) {
        if (Object.prototype.hasOwnProperty.call(f.props, p)) out[p] = f.props[p];
      }
      out.easing = f.easing;
      out.composite = f.composite;
      return out;
    });
  }
  function _timelineComputed(anim, desc) {
    var G = globalThis.__zwScrollKfGeom;
    var tl = anim && anim._timeline;
    if (!G || !(tl instanceof globalThis.ScrollTimeline)) return null;
    var rg = G.animRange(anim);
    if (!rg || !(rg.span > 0)) return null;
    if (tl instanceof globalThis.ViewTimeline) {
      var lay = G.viewLayout(tl);
      if (!lay) return null;
      var cover = lay.endOffset - lay.startOffset;
      if (!(cover > 0)) return null;
      var base = G.basePx(lay, desc.rangeName);
      var pos = base[0] + (desc.percent / 100) * (base[1] - base[0]);
      var tp = ((pos - lay.startOffset) / cover) * 100;
      return (tp - rg.start) / rg.span;
    }
    var tpos = (desc.rangeName === 'normal' || desc.rangeName === 'cover') ? desc.percent : desc.percent;
    return (tpos - rg.start) / rg.span;
  }
  function _fillNormalOffsets(indices, vals, computed) {
    var n = indices.length;
    if (n === 0) return;
    var lastAnchor = -1;
    for (var i = 0; i < n; i++) {
      if (vals[i] == null) continue;
      var gap = i - lastAnchor;
      for (var j = lastAnchor + 1; j < i; j++) {
        vals[j] = (lastAnchor < 0) ? 0 : vals[lastAnchor] + (vals[i] - vals[lastAnchor]) * (j - lastAnchor) / gap;
      }
      lastAnchor = i;
    }
    if (lastAnchor === -1) {
      for (var a = 0; a < n; a++) vals[a] = (n === 1) ? 1 : a / (n - 1);
    } else {
      var tailGap = n - 1 - lastAnchor;
      for (var b = lastAnchor + 1; b < n; b++) {
        vals[b] = vals[lastAnchor] + (1 - vals[lastAnchor]) * (b - lastAnchor) / Math.max(tailGap, 1);
      }
    }
    if (vals[0] == null) vals[0] = 0;
    for (var c = 0; c < n; c++) computed[indices[c]] = vals[c];
  }
  function _buildFrames(eff) {
    var meta = eff._zwScrollKfMeta;
    if (!meta) return eff._zwScrollKfBacking || [];
    var anim = eff._timing && eff._timing._animation;
    var frames = meta.frames;
    var n = frames.length;
    var computed = new Array(n);
    var normIdx = [];
    var vals = [];
    for (var i = 0; i < n; i++) {
      var od = frames[i].offset;
      if (od && od.kind === 'timeline') {
        computed[i] = _timelineComputed(anim, od);
      } else {
        normIdx.push(i);
        vals.push(od && od.kind === 'plain' ? od.value : null);
      }
    }
    _fillNormalOffsets(normIdx, vals, computed);
    var out = [];
    for (var j = 0; j < n; j++) {
      var f = frames[j];
      var kf = {};
      for (var p in f.props) {
        if (Object.prototype.hasOwnProperty.call(f.props, p)) kf[p] = f.props[p];
      }
      var od2 = f.offset;
      if (!od2 || od2.kind === 'null') kf.offset = null;
      else if (od2.kind === 'plain') kf.offset = od2.value;
      else kf.offset = { rangeName: od2.rangeName, offset: _pctUnit(od2.percent) };
      kf.computedOffset = computed[j] == null ? null : computed[j];
      kf.easing = f.easing;
      kf.composite = f.composite;
      out.push(kf);
    }
    return out;
  }
  function _attachMeta(eff, parsed) {
    if (!parsed) return;
    try {
      Object.defineProperty(eff, '_zwScrollKfMeta', { value: parsed, writable: true, configurable: true, enumerable: false });
      Object.defineProperty(eff, '_keyframes', {
        configurable: true, enumerable: false,
        get: function () { return _buildFrames(this); },
        set: function (v) { this._zwScrollKfBacking = v; }
      });
    } catch (_eAttach) {}
  }
  globalThis.__zwScrollKfCreateEffect = function (target, keyframes, options) {
    var parsed = null;
    try { parsed = _parseKeyframes(keyframes); } catch (eParse) { throw eParse; }
    if (!parsed) return new PrevKf(target, keyframes, options);
    var eff = new PrevKf(target, _safeKeyframes(parsed.frames), options);
    _attachMeta(eff, parsed);
    return eff;
  };
  function _offsetHasTimeline(v) {
    if (v == null) return false;
    if (Array.isArray(v)) { for (var i = 0; i < v.length; i++) if (_offsetHasTimeline(v[i])) return true; return false; }
    if (typeof v === 'string') return /^(cover|contain|entry|exit|entry-crossing|exit-crossing)\s+/.test(v.trim());
    if (typeof v === 'object') return v.rangeName !== undefined && v.rangeName !== null;
    return false;
  }
  function _dataOffset(f) {
    if (!f || typeof f !== 'object') return undefined;
    var d = null;
    try { d = Object.getOwnPropertyDescriptor(f, 'offset'); } catch (_eDo) { return undefined; }
    if (!d) return undefined;
    if (d.get || d.set) return undefined;
    return d.value;
  }
  function _hasTimelineOffsets(keyframes) {
    if (keyframes == null) return false;
    if (Array.isArray(keyframes)) {
      for (var i = 0; i < keyframes.length; i++) {
        var f = keyframes[i];
        if (f && typeof f === 'object' && _offsetHasTimeline(_dataOffset(f))) return true;
      }
      return false;
    }
    if (typeof keyframes === 'object') return _offsetHasTimeline(_dataOffset(keyframes));
    return false;
  }
  function ScrollKeyframeEffect(target, keyframes, options) {
    if (!(this instanceof ScrollKeyframeEffect)) throw _err("Failed to construct 'KeyframeEffect': Please use the 'new' operator.");
    if (!_hasTimelineOffsets(keyframes)) return new PrevKf(target, keyframes, options);
    return globalThis.__zwScrollKfCreateEffect(target, keyframes, options);
  }
  try { Object.defineProperty(ScrollKeyframeEffect, 'length', { value: 1, configurable: true }); } catch (_eLen) {}
  try {
    Object.defineProperty(ScrollKeyframeEffect, 'prototype', { value: PrevKf.prototype, writable: false, enumerable: false, configurable: false });
    Object.defineProperty(PrevKf.prototype, 'constructor', { value: ScrollKeyframeEffect, writable: true, enumerable: false, configurable: true });
  } catch (_eProto) {}
  try { Object.defineProperty(globalThis, 'KeyframeEffect', { value: ScrollKeyframeEffect, writable: true, enumerable: false, configurable: true }); } catch (_eGlobal) {}

  globalThis.__zwScrollKfShouldHandle = function (keyframes, options) {
    if (!options || typeof options !== 'object') return false;
    if (options.timeline) {
      try { if (typeof globalThis.__zwScrollAnimIsTimeline === 'function' && globalThis.__zwScrollAnimIsTimeline(options.timeline)) return false; } catch (_eSh1) {}
    }
    return options.rangeStart != null || options.rangeEnd != null;
  };
  globalThis.__zwScrollKfAnimate = function (target, keyframes, options, sel, handle) {
    var timing = {};
    for (var k in options) {
      if (!Object.prototype.hasOwnProperty.call(options, k)) continue;
      if (k === 'timeline' || k === 'rangeStart' || k === 'rangeEnd' || k === 'id' || k === 'trigger') continue;
      timing[k] = options[k];
    }
    var eff = globalThis.__zwScrollKfCreateEffect(target, keyframes, timing);
    var tl = (options.timeline !== undefined) ? options.timeline : null;
    var anim = new globalThis.Animation(eff, tl);
    anim._zwTarget = target;
    anim._sel = sel;
    anim._handle = handle;
    if (options.id != null) anim.id = String(options.id);
    try {
      var G = globalThis.__zwScrollKfGeom;
      var rsRaw = (options.rangeStart !== undefined) ? options.rangeStart : 'normal';
      var reRaw = (options.rangeEnd !== undefined) ? options.rangeEnd : 'normal';
      anim._zwRangeStart = G && G.parseRange ? G.parseRange(rsRaw, 0) : { rangeName: 'normal', offset: null };
      anim._zwRangeEnd = G && G.parseRange ? G.parseRange(reRaw, 0) : { rangeName: 'normal', offset: null };
      anim._zwRangeStartRaw = rsRaw;
      anim._zwRangeEndRaw = reRaw;
    } catch (_eRange) {}
    anim.play();
    return anim;
  };
})();
