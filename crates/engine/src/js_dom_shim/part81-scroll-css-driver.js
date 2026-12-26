// part81-scroll-css-driver.js — CSS scroll/view timeline animation progress driver.
(function () {
  'use strict';
  // ── CSS scroll/view timeline 动画进度驱动（CSSA 仍按 DocumentTimeline 计算，
  //    以 inline animation-play-state:paused + 负 animation-delay 将每项动画定格
  //    在时间线映射后的局部时刻；驱动前在 getComputedStyle 入口同步刷新）──
  var _zwDrv = { busy: false, states: (typeof WeakMap === 'function') ? new WeakMap() : null,
    timelines: (typeof WeakMap === 'function') ? new WeakMap() : null };
  function _zwDrvTimeline(elt, spec, idx) {
    var m = _zwDrv.timelines ? _zwDrv.timelines.get(elt) : null;
    if (m && Object.prototype.hasOwnProperty.call(m, spec)) return m[spec];
    var tl = globalThis.__zwCssAnimTimelineFor(elt, spec, idx);
    if (_zwDrv.timelines) {
      if (!m) { m = {}; _zwDrv.timelines.set(elt, m); }
      m[spec] = tl;
    }
    return tl;
  }
  function _zwDrvGet(sel, handle, prop) {
    try {
      if (sel && typeof __zw_get_computed_style === 'function') {
        var v = String(__zw_get_computed_style(String(sel), prop) || '');
        if (v !== '') return v;
      }
      if (handle && typeof __zw_get_computed_style_by_handle === 'function') {
        var v2 = String(__zw_get_computed_style_by_handle(String(handle), prop) || '');
        if (v2 !== '') return v2;
      }
    } catch (_eDrvGet) {}
    return '';
  }
  function _zwDrvSplit(v) {
    return String(v == null ? '' : v).split(',').map(function (s) { return s.trim(); });
  }
  function _zwDrvTimeMs(v) {
    var s = String(v == null ? '' : v).trim();
    var m = /^(-?(?:\d+\.?\d*|\.\d+))(ms|s)$/i.exec(s);
    if (!m) return 0;
    var n = Number(m[1]);
    return /^ms$/i.test(m[2]) ? n : n * 1000;
  }
  function _zwDrvFormatSec(ms) {
    if (!isFinite(ms)) return '0s';
    var sec = ms / 1000;
    if (Math.abs(sec) < 1e-12) return '0s';
    return String(sec) + 's';
  }
  function _zwDrvPick(arr, i, dflt) {
    return (arr && arr.length) ? arr[i % arr.length] : dflt;
  }
  function _zwDrvRestore(elt, state) {
    if (!elt || !state) return;
    try {
      var needsDelay = state.orig.delay !== '';
      if (!needsDelay) elt.style.removeProperty('animation-delay');
      else elt.style.setProperty('animation-delay', state.orig.delay, state.orig.delayPri || '');
      var needsPlay = state.orig.play !== '';
      if (!needsPlay) elt.style.removeProperty('animation-play-state');
      else elt.style.setProperty('animation-play-state', state.orig.play, state.orig.playPri || '');
      if (state.durOwned) {
        if (state.orig.dur) elt.style.setProperty('animation-duration', state.orig.dur, state.orig.durPri || '');
        else elt.style.removeProperty('animation-duration');
      }
    } catch (_eDrvRest) {}
    if (_zwDrv.states) _zwDrv.states.delete(elt);
  }
  globalThis.__zwDriveScrollCssAnimFor = function (elt, sel, handle, pseudo) {
    if (_zwDrv.busy || !elt || pseudo) return;
    _zwDrv.busy = true;
    try {
      try {
        var _g0 = globalThis.__zwScrollKfGeom;
        if (_g0 && _g0.beginViewCache) _g0.beginViewCache();
      } catch (_eDrvCache0) {}
      var atRaw = _zwDrvGet(sel, handle, 'animation-timeline');
      var ats = _zwDrvSplit(atRaw);
      var hasNonAuto = false;
      for (var ai = 0; ai < ats.length; ai++) {
        if (ats[ai] && ats[ai] !== 'auto') { hasNonAuto = true; break; }
      }
      var state = _zwDrv.states ? _zwDrv.states.get(elt) : (elt.__zwDrvSt || null);
      if (!hasNonAuto) {
        if (state && state.owned) _zwDrvRestore(elt, state);
        return;
      }
      var names = _zwDrvSplit(_zwDrvGet(sel, handle, 'animation-name'));
      var anyName = false;
      for (var ni = 0; ni < names.length; ni++) {
        if (names[ni] && names[ni] !== 'none') { anyName = true; break; }
      }
      if (!anyName) {
        if (state && state.owned) _zwDrvRestore(elt, state);
        return;
      }
      var foundName = false;
      for (var fi = 0; fi < names.length; fi++) {
        if (names[fi] && names[fi] !== 'none') { foundName = true; break; }
      }
      var durs = _zwDrvSplit(_zwDrvGet(sel, handle, 'animation-duration'));
      var delays = _zwDrvSplit(_zwDrvGet(sel, handle, 'animation-delay'));
      var plays = _zwDrvSplit(_zwDrvGet(sel, handle, 'animation-play-state'));
      var iters = _zwDrvSplit(_zwDrvGet(sel, handle, 'animation-iteration-count'));
      var rangeSs = _zwDrvSplit(_zwDrvGet(sel, handle, 'animation-range-start'));
      var rangeEs = _zwDrvSplit(_zwDrvGet(sel, handle, 'animation-range-end'));
      var rawDurInline = '';
      try { rawDurInline = String(elt.style.getPropertyValue('animation-duration') || ''); } catch (_eDrvRawDur) {}
      var usingOwnedDur = false;
      if (state && state.durOwned && rawDurInline === state.lastDurStr) {
        rawDurInline = state.orig.dur || '';
        usingOwnedDur = true;
      }
      var rawDurs = _zwDrvSplit(rawDurInline);
      var geom = globalThis.__zwScrollKfGeom;
      var outD = [], outP = [], outDur = [];
      var needDur = false;
      var autoDurMap = {};
      for (var i = 0; i < names.length; i++) {
        var spec = _zwDrvPick(ats, i, 'auto');
        var origDelay = _zwDrvPick(delays, i, '0s');
        var origPlay = _zwDrvPick(plays, i, 'running');
        var durTok = _zwDrvPick(durs, i, '0s');
        var rawDurTok = _zwDrvPick(rawDurs, i, '');
        if (!spec || spec === 'auto') {
          outD.push(origDelay);
          outP.push(origPlay);
          outDur.push(durTok);
          continue;
        }
        if (spec === 'none') {
          outD.push('0s');
          outP.push('paused');
          outDur.push(durTok);
          continue;
        }
        var tl = _zwDrvTimeline(elt, spec, i);
        if (!tl) {
          outD.push('100000s');
          outP.push('paused');
          outDur.push(durTok);
          continue;
        }
        var pct = null;
        try {
          var ct = tl.currentTime;
          if (ct != null) {
            if (typeof ct === 'object' && ct.value != null) pct = Number(ct.value);
            else pct = parseFloat(String(ct));
          }
        } catch (_eDrvCt) { pct = null; }
        var p = -0.001;
        if (pct != null && isFinite(pct) && geom && typeof geom.animRange === 'function') {
          var vp = 0;
          try {
            if (geom.viewLayout && typeof globalThis.ViewTimeline === 'function' && tl instanceof globalThis.ViewTimeline) {
              var lay = geom.viewLayout(tl);
              if (lay) vp = Number(lay.viewport) || 0;
            }
          } catch (_eDrvLay) {}
          var rsRaw = _zwDrvPick(rangeSs, i, 'normal');
          var reRaw = _zwDrvPick(rangeEs, i, 'normal');
          var ps = (typeof geom.parseRange === 'function') ? geom.parseRange(rsRaw, vp) : { rangeName: 'normal', offset: null };
          var pe = (typeof geom.parseRange === 'function') ? geom.parseRange(reRaw, vp) : { rangeName: 'normal', offset: null };
          var rg = geom.animRange({ _timeline: tl, _zwRangeStart: ps, _zwRangeEnd: pe });
          if (rg && isFinite(rg.span) && Math.abs(rg.span) > 1e-9) p = (pct - rg.start) / rg.span;
          else if (rg) p = pct >= rg.start ? 1 : -1;
        }
        var autoDur = !!(usingOwnedDur && state && state.autoDurMap && state.autoDurMap[i])
          || /^auto$/i.test(rawDurTok)
          || (_zwDrvTimeMs(durTok) === 0 && !/^0(?:\.0+)?m?s$/i.test(String(rawDurTok || '').trim()));
        if (autoDur) autoDurMap[i] = true;
        var durMs = autoDur ? 1000 : _zwDrvTimeMs(durTok);
        if (autoDur) needDur = true;
        outDur.push(autoDur ? '1s' : durTok);
        var iterTok = String(_zwDrvPick(iters, i, '1'));
        var iterV = /^infinite$/i.test(iterTok) ? 1 : (parseFloat(iterTok) || 0);
        if (iterV === 0) {
          outD.push('0s');
          outP.push('paused');
          continue;
        }
        var activeDur = durMs > 0 ? durMs * iterV : 0;
        var localMs = p * activeDur;
        outD.push(_zwDrvFormatSec(-localMs));
        outP.push('paused');
      }
      var dStr = outD.join(', ');
      var pStr = outP.join(', ');
      var durStr = outDur.join(', ');
      var sig = dStr + '|' + pStr + '|' + (needDur ? durStr : '');
      if (!state) {
        state = { orig: {}, owned: false, sig: '' };
        if (_zwDrv.states) _zwDrv.states.set(elt, state);
        else elt.__zwDrvSt = state;
      }
      if (state.sig === sig && state.owned) return;
      if (!state.owned) {
        try {
          state.orig.delay = elt.style.getPropertyValue('animation-delay');
          state.orig.delayPri = elt.style.getPropertyPriority('animation-delay');
          state.orig.play = elt.style.getPropertyValue('animation-play-state');
          state.orig.playPri = elt.style.getPropertyPriority('animation-play-state');
          state.orig.dur = elt.style.getPropertyValue('animation-duration');
          state.orig.durPri = elt.style.getPropertyPriority('animation-duration');
        } catch (_eDrvOrig) { state.orig = { delay: '', delayPri: '', play: '', playPri: '', dur: '', durPri: '' }; }
        state.owned = true;
      }
      try {
        if (needDur) {
          if (elt.style.getPropertyValue('animation-duration') !== durStr) elt.style.setProperty('animation-duration', durStr);
          state.lastDurStr = durStr;
        } else if (state.durOwned) {
          try {
            if (state.orig.dur) elt.style.setProperty('animation-duration', state.orig.dur, state.orig.durPri || '');
            else elt.style.removeProperty('animation-duration');
          } catch (_eDrvDurRest) {}
          state.durOwned = false;
          state.lastDurStr = '';
        }
        if (elt.style.getPropertyValue('animation-delay') !== dStr) elt.style.setProperty('animation-delay', dStr);
        if (elt.style.getPropertyValue('animation-play-state') !== pStr) elt.style.setProperty('animation-play-state', pStr);
      } catch (_eDrvSet) {}
      state.durOwned = needDur;
      state.autoDurMap = autoDurMap;
      state.sig = sig;
    } catch (_eDrvAll) {} finally {
      try {
        var _g1 = globalThis.__zwScrollKfGeom;
        if (_g1 && _g1.endViewCache) _g1.endViewCache();
      } catch (_eDrvCache1) {}
      _zwDrv.busy = false;
    }
  };
})();
