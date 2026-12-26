// part81-scroll-css-driver.js — CSS scroll/view timeline animation progress driver.
(function () {
  'use strict';
  // ── CSS scroll/view timeline 动画进度驱动（CSSA 仍按 DocumentTimeline 计算，
  //    以 inline animation-play-state:paused + 负 animation-delay 将每项动画定格
  //    在时间线映射后的局部时刻；驱动前在 getComputedStyle 入口同步刷新）──
  //    时间线进度 p 按 effect end（delay + active duration）映射为 local time，
  //    active time = local time - delay（css-animations-2 §animation-delay）。
  //    活动期边界加极小正 epsilon，避免引擎把迭代端点归到上一迭代末帧。
  var _zwDrv = { busy: false, states: (typeof WeakMap === 'function') ? new WeakMap() : null,
    timelines: (typeof WeakMap === 'function') ? new WeakMap() : null, stamp: '',
    frameStamp: null, byKey: (typeof Map === 'function') ? new Map() : null };
  try {
    if (typeof __zw_dom_view_stamp === 'function') _zwDrv.frameStamp = String(__zw_dom_view_stamp() || '');
  } catch (_eDrvInitStamp) {}
  globalThis.__zwDrvFrameTick = function () {
    try {
      if (typeof __zw_dom_view_stamp === 'function') _zwDrv.frameStamp = String(__zw_dom_view_stamp() || '');
    } catch (_eDrvFrameStamp) {}
  };
  globalThis.__zwDrvSyncStampAfterInternalMutation = function (preStamp) {
    try {
      if (typeof __zw_dom_view_stamp !== 'function') return;
      if (_zwDrv.frameStamp != null && String(preStamp || '') === _zwDrv.frameStamp) {
        var nowStamp = String(__zw_dom_view_stamp() || '');
        _zwDrv.frameStamp = nowStamp;
        _zwDrv.stamp = nowStamp;
      }
    } catch (_eDrvIntMut) {}
  };
  function _zwDrvKey(sel, handle) {
    return handle ? ('@' + String(handle)) : String(sel == null ? '' : sel);
  }
  globalThis.__zwDrvBaseTimingFor = function (sel, handle, prop) {
    try {
      if (!_zwDrv.byKey) return null;
      var k = _zwDrvKey(sel, handle);
      var st = _zwDrv.byKey.get(k);
      if (!st) return null;
      if (prop === 'animation-duration' && st.baseDurs) return st.baseDurs.join(', ');
      if (prop === 'animation-delay' && st.baseDelays) return st.baseDelays.join(', ');
      if (prop === 'animation-play-state' && st.basePlays) return st.basePlays.join(', ');
      if (prop === 'animation-fill-mode' && st.baseFills) return st.baseFills.join(', ');
    } catch (_eBaseTiming) {}
    return null;
  };
  var _ZW_DRV_EPS_MS = 0.0001;
  function _zwDrvTimeline(elt, spec, idx) {
    // DOM 视图戳不变时复用 timeline 对象（滚动本身不产生 mutation，时间线
    // currentTime 动态读取）；戳变化（类名/inline/timeline-scope 增删）后由
    // 调用入口重置 WeakMap 重解析。
    var m = (_zwDrv.stamp && _zwDrv.timelines) ? _zwDrv.timelines.get(elt) : null;
    if (m && Object.prototype.hasOwnProperty.call(m, spec)) return m[spec];
    var tl = globalThis.__zwCssAnimTimelineFor(elt, spec, idx);
    // 不缓存 null 未解析结果：同一帧后段布局/样式就绪或下一帧应能重新解析；
    // 已解析时间线对象在 DOM/样式 mutation 改戳时整体失效重建。
    if (tl != null && _zwDrv.stamp && _zwDrv.timelines) {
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
  function _zwDrvReadInline(elt, prop) {
    try { return String(elt.style.getPropertyValue(prop) || ''); } catch (_eDrvIn) { return ''; }
  }
  function _zwDrvReadInlinePri(elt, prop) {
    try { return String(elt.style.getPropertyPriority(prop) || ''); } catch (_eDrvInPri) { return ''; }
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
      if (state.fillOwned) {
        if (state.orig.fill) elt.style.setProperty('animation-fill-mode', state.orig.fill, state.orig.fillPri || '');
        else elt.style.removeProperty('animation-fill-mode');
      }
    } catch (_eDrvRest) {}
    if (_zwDrv.states) _zwDrv.states.delete(elt);
    try { if (state.key && _zwDrv.byKey) _zwDrv.byKey.delete(state.key); } catch (_eBykDel) {}
  }
  globalThis.__zwDriveScrollCssAnimFor = function (elt, sel, handle, pseudo) {
    if (_zwDrv.busy || !elt || pseudo) return;
    _zwDrv.busy = true;
    var _drvPending = false;
    try {
      var _drvStamp = '';
      try {
        if (typeof __zw_dom_view_stamp === 'function') {
          _drvStamp = String(__zw_dom_view_stamp() || '');
          if (_drvStamp !== _zwDrv.stamp) {
            _zwDrv.stamp = _drvStamp;
            _zwDrv.timelines = (typeof WeakMap === 'function') ? new WeakMap() : null;
          }
        }
      } catch (_eDrvStamp) {}
      // 帧快照语义：DOM/style mutation 与上次 rAF tick 之间，时间线保持上一帧
      // 快照。已有驱动状态直接冻结（保留 inline 定时），新元素/新时间线按未解析
      // 处理（无动画效果），下一帧 tick 后恢复实时求值。
      _drvPending = _zwDrv.frameStamp != null && _drvStamp !== _zwDrv.frameStamp;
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
      if (state && elt) { try { elt.__zwDrvSt = state; } catch (_eDrvStSync) {} }
      if (_drvPending && state) {
        // 帧快照冻结仅适用于 driver 自写 inline animation-* 仍完整在场时；
        // 作者 style='' / style.animationPlayState 等在帧内重写 inline 覆盖时
        // 旧冻结值已失效（会被清空或优先级变化），立即按新样式重算而非提前返回。
        var _ownedIntact = true;
        if (state.owned) {
          try {
            if (state.lastDelayStr != null
                && _zwDrvReadInline(elt, 'animation-delay') !== state.lastDelayStr) _ownedIntact = false;
            if (state.lastPlayStr != null
                && (_zwDrvReadInline(elt, 'animation-play-state') !== state.lastPlayStr
                    || _zwDrvReadInlinePri(elt, 'animation-play-state') !== (state.lastPlayPri || 'important'))) {
              _ownedIntact = false;
            }
            if (state.durOwned && state.lastDurStr != null
                && _zwDrvReadInline(elt, 'animation-duration') !== state.lastDurStr) _ownedIntact = false;
            if (state.fillOwned && state.lastFillStr != null
                && _zwDrvReadInline(elt, 'animation-fill-mode') !== state.lastFillStr) _ownedIntact = false;
          } catch (_eDrvIntChk) {}
        }
        if (_ownedIntact) return;
        _drvPending = false;
      }
      if (!hasNonAuto) {
        if (state && state.activePrev) {
          // scroll/view/none timeline -> document timeline：保留旧时间线的当前
          // 进度为文档时间线局部时间（负 animation-delay 冻结起点后自然续播）。
          var _rkAuto = state.lastKinds || [];
          var _rmAuto = state.lastActiveMs || [];
          var _baseD = state.baseDelays ? state.baseDelays.slice() : null;
          var _baseP = state.basePlays ? state.basePlays.slice() : null;
          var _baseF = state.baseFills ? state.baseFills.slice() : null;
          var _baseDur = state.baseDurs ? state.baseDurs.slice() : null;
          _zwDrvRestore(elt, state);
          var _resumeVals = [], _anyResume = false;
          for (var _riAuto = 0; _riAuto < _rmAuto.length; _riAuto++) {
            if (_rkAuto[_riAuto] === 'progress' && _rmAuto[_riAuto] != null && isFinite(_rmAuto[_riAuto])) {
              _resumeVals.push(_zwDrvFormatSec(-_rmAuto[_riAuto]));
              _anyResume = true;
            } else {
              _resumeVals.push(_baseD && _baseD[_riAuto] ? _baseD[_riAuto] : '0s');
            }
          }
          if (_anyResume) {
            var _resumeStr = _resumeVals.join(', ');
            try { elt.style.setProperty('animation-delay', _resumeStr); } catch (_eResumeSet) {}
            state.autoResumeOwned = true;
            state.autoResumeStr = _resumeStr;
            state.activePrev = false;
            state.owned = false;
            state.durOwned = false;
            state.fillOwned = false;
            state.key = _zwDrvKey(sel, handle);
            if (_baseD) state.baseDelays = _baseD;
            if (_baseP) state.basePlays = _baseP;
            if (_baseF) state.baseFills = _baseF;
            if (_baseDur) state.baseDurs = _baseDur;
            try { if (_zwDrv.states) _zwDrv.states.set(elt, state); } catch (_eResumeSt) {}
            try { if (_zwDrv.byKey) _zwDrv.byKey.set(state.key, state); } catch (_eResumeBk) {}
            try { elt.__zwDrvSt = state; } catch (_eResumeEl) {}
          }
          return;
        }
        if (state && state.autoResumeOwned) {
          var _curD = _zwDrvReadInline(elt, 'animation-delay');
          if (_curD !== state.autoResumeStr) {
            try { if (state.key && _zwDrv.byKey) _zwDrv.byKey.delete(state.key); } catch (_eArDel1) {}
            try { if (_zwDrv.states) _zwDrv.states.delete(elt); } catch (_eArDel2) {}
            try { delete elt.__zwDrvSt; } catch (_eArDel3) {}
          }
          return;
        }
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
      // 读取基础 timing 列表；driver 自身写入的 inline 值（按上次原串识别）不当作
      // 原作者值，改用首次占有前缓存的基础计算列表（用户后来改写 inline 则刷新）。
      var _wasAutoResume = false;
      if (state && state.autoResumeOwned) {
        var _arRaw = _zwDrvReadInline(elt, 'animation-delay');
        if (_arRaw === state.autoResumeStr) {
          try { elt.style.removeProperty('animation-delay'); } catch (_eArRm) {}
        }
        state.autoResumeOwned = false;
        state.autoResumeStr = null;
        _wasAutoResume = true;
      }
      var rawDelayInline = _zwDrvReadInline(elt, 'animation-delay');
      var rawPlayInline = _zwDrvReadInline(elt, 'animation-play-state');
      var rawPlayPri = _zwDrvReadInlinePri(elt, 'animation-play-state');
      var rawFillInline = _zwDrvReadInline(elt, 'animation-fill-mode');
      var ownedDelay = !!(state && state.owned && state.lastDelayStr != null && rawDelayInline === state.lastDelayStr);
      var ownedPlay = !!(state && state.owned && state.lastPlayStr != null && rawPlayInline === state.lastPlayStr
        && rawPlayPri === (state.lastPlayPri || ''));
      var ownedFill = !!(state && state.owned && state.lastFillStr != null && rawFillInline === state.lastFillStr);
      var delays = ((ownedDelay || _wasAutoResume) && state.baseDelays)
        ? state.baseDelays.slice() : _zwDrvSplit(_zwDrvGet(sel, handle, 'animation-delay'));
      var plays = ((ownedPlay || _wasAutoResume) && state.basePlays)
        ? state.basePlays.slice() : _zwDrvSplit(_zwDrvGet(sel, handle, 'animation-play-state'));
      var fills = ((ownedFill || _wasAutoResume) && state.baseFills)
        ? state.baseFills.slice() : _zwDrvSplit(_zwDrvGet(sel, handle, 'animation-fill-mode'));
      if (state && state.owned) {
        if (!ownedDelay) { state.orig.delay = rawDelayInline; state.orig.delayPri = _zwDrvReadInlinePri(elt, 'animation-delay'); }
        if (!ownedPlay) {
          state.orig.play = rawPlayInline;
          state.orig.playPri = rawPlayPri;
          state.sig = '';
        }
        if (!ownedFill) { state.orig.fill = rawFillInline; state.orig.fillPri = _zwDrvReadInlinePri(elt, 'animation-fill-mode'); }
      }
      var durs = (_wasAutoResume && state && state.baseDurs)
        ? state.baseDurs.slice() : _zwDrvSplit(_zwDrvGet(sel, handle, 'animation-duration'));
      var dirs = _zwDrvSplit(_zwDrvGet(sel, handle, 'animation-direction'));
      var eases = _zwDrvSplit(_zwDrvGet(sel, handle, 'animation-timing-function'));
      var iters = _zwDrvSplit(_zwDrvGet(sel, handle, 'animation-iteration-count'));
      var rangeSs = _zwDrvSplit(_zwDrvGet(sel, handle, 'animation-range-start'));
      var rangeEs = _zwDrvSplit(_zwDrvGet(sel, handle, 'animation-range-end'));
      var rawDurInline = _zwDrvReadInline(elt, 'animation-duration');
      var usingOwnedDur = false;
      if (state && state.durOwned && rawDurInline === state.lastDurStr) {
        rawDurInline = state.orig.dur || '';
        usingOwnedDur = true;
      } else if (state && state.durOwned) {
        state.orig.dur = rawDurInline;
        state.orig.durPri = _zwDrvReadInlinePri(elt, 'animation-duration');
      }
      var rawDurs = _zwDrvSplit(rawDurInline);
      var geom = globalThis.__zwScrollKfGeom;
      var outD = [], outP = [], outDur = [], outFill = [];
      var needDur = false;
      var autoDurMap = {};
      var zeroDurMap = {};
      var anyFillOvr = false;
      var newFreezeP = {};
      var itemKinds = [], itemActiveMs = [], itemP = [];
      var wasDurOwnedBefore = !!(state && state.durOwned && usingOwnedDur);
      for (var i = 0; i < names.length; i++) {
        itemKinds[i] = 'auto';
        itemActiveMs[i] = null;
        itemP[i] = null;
        var spec = _zwDrvPick(ats, i, 'auto');
        var origDelay = _zwDrvPick(delays, i, '0s');
        var origPlay = _zwDrvPick(plays, i, 'running');
        var baseFill = _zwDrvPick(fills, i, 'none');
        var apiFill = '';
        var apiDelayRaw = '';
        var apiEndDelayRaw = '';
        try {
          if (typeof globalThis.__zwCssAnimApiTimingOverride === 'function') {
            apiFill = String(globalThis.__zwCssAnimApiTimingOverride(sel, handle, i, 'fill') || '');
            apiDelayRaw = String(globalThis.__zwCssAnimApiTimingOverride(sel, handle, i, 'delay') || '');
            apiEndDelayRaw = String(globalThis.__zwCssAnimApiTimingOverride(sel, handle, i, 'endDelay') || '');
          }
        } catch (_eDrvApiFill) {}
        var apiDelayPct = /%$/.test(apiDelayRaw) ? parseFloat(apiDelayRaw) : null;
        var apiEndDelayPct = /%$/.test(apiEndDelayRaw) ? parseFloat(apiEndDelayRaw) : null;
        var hasPctDelay = (apiDelayPct != null && isFinite(apiDelayPct))
          || (apiEndDelayPct != null && isFinite(apiEndDelayPct));
        if (apiFill === 'auto') apiFill = 'none';
        if (apiFill) anyFillOvr = true;
        outFill.push(apiFill || baseFill);
        var durTok = _zwDrvPick(durs, i, '0s');
        var rawDurTok = _zwDrvPick(rawDurs, i, '');
        var autoDur = !!(usingOwnedDur && state && state.autoDurMap && state.autoDurMap[i])
          || /^auto$/i.test(rawDurTok)
          || (_zwDrvTimeMs(durTok) === 0 && !/^0(?:\.0+)?m?s$/i.test(String(rawDurTok || '').trim()));
        var zeroDur = !!(usingOwnedDur && state && state.zeroDurMap && state.zeroDurMap[i])
          || (!autoDur && _zwDrvTimeMs(durTok) === 0);
        if (autoDur) autoDurMap[i] = true;
        if (zeroDur) zeroDurMap[i] = true;
        if (autoDur || zeroDur) needDur = true;
        outDur.push(autoDur ? '1s' : (zeroDur ? '1ms' : durTok));
        var _apiTlInfo = undefined;
        try {
          if (typeof globalThis.__zwCssAnimApiTimelineOverride === 'function') {
            _apiTlInfo = globalThis.__zwCssAnimApiTimelineOverride(sel, handle, i);
          }
        } catch (_eDrvApiTl) { _apiTlInfo = undefined; }
        if (!_apiTlInfo && (!spec || spec === 'auto')) {
          itemKinds[i] = 'auto';
          outD.push(origDelay);
          outP.push(origPlay);
          continue;
        }
        if (_drvPending) {
          itemKinds[i] = 'unresolved';
          outD.push('100000s');
          outP.push('paused');
          outFill[i] = 'none';
          anyFillOvr = true;
          continue;
        }
        var _noneSpec = false;
        if (!_apiTlInfo && spec === 'none') {
          // animation-timeline:none：时间线无关（无关联时间线）但动画仍以
          // currentTime=0 保持首帧（css-animations-2 §animation-timeline；
          // WPT animation-timeline-none「holds current time at zero」）；后续按
          // progress p=0 冻结到 0 相位，不进入 unresolved 无效果分支。
          _noneSpec = true;
        }
        var tl = null;
        if (_apiTlInfo && _apiTlInfo.mode === 'timeline') tl = _apiTlInfo.tl;
        else if (!_apiTlInfo && !_noneSpec) tl = _zwDrvTimeline(elt, spec, i);
        if (!tl && !_noneSpec && !(_apiTlInfo && _apiTlInfo.mode === 'frozen')) {
          itemKinds[i] = 'unresolved';
          outD.push('100000s');
          outP.push('paused');
          outFill[i] = 'none';
          anyFillOvr = true;
          continue;
        }
        var pct = null;
        try {
          if (tl) {
            var ct = tl.currentTime;
            if (ct != null) {
              if (typeof ct === 'object' && ct.value != null) pct = Number(ct.value);
              else pct = parseFloat(String(ct));
            }
          }
        } catch (_eDrvCt) { pct = null; }
        var p = _noneSpec ? 0 : -0.001;
        if (_noneSpec) {
          // hold at currentTime 0（不应用时间线范围）。
        } else if (_apiTlInfo && _apiTlInfo.mode === 'frozen') {
          p = Number(_apiTlInfo.p);
          if (!isFinite(p)) p = 0;
        } else if (pct != null && isFinite(pct) && geom && typeof geom.animRange === 'function') {
          var vp = 0;
          try {
            if (geom.viewLayout && typeof globalThis.ViewTimeline === 'function' && tl instanceof globalThis.ViewTimeline) {
              var lay = geom.viewLayout(tl);
              if (lay) vp = Number(lay.viewport) || 0;
            }
          } catch (_eDrvLay) {}
          var apiRsRaw = '';
          var apiReRaw = '';
          try {
            if (typeof globalThis.__zwCssAnimRangeFor === 'function') {
              apiRsRaw = String(globalThis.__zwCssAnimRangeFor(sel, handle, i, 'start') || '');
              apiReRaw = String(globalThis.__zwCssAnimRangeFor(sel, handle, i, 'end') || '');
            }
          } catch (_eDrvRangeFor) {}
          var rsRaw = apiRsRaw || _zwDrvPick(rangeSs, i, 'normal');
          var reRaw = apiReRaw || _zwDrvPick(rangeEs, i, 'normal');
          var ps = (typeof geom.parseRange === 'function') ? geom.parseRange(rsRaw, vp) : { rangeName: 'normal', offset: null };
          var pe = (typeof geom.parseRange === 'function') ? geom.parseRange(reRaw, vp) : { rangeName: 'normal', offset: null };
          var rg = geom.animRange({ _timeline: tl, _zwRangeStart: ps, _zwRangeEnd: pe });
          if (rg && isFinite(rg.span) && Math.abs(rg.span) > 1e-9) p = (pct - rg.start) / rg.span;
          else if (rg) p = pct >= rg.start ? 1 : -1;
        }
        // 源 CSS animation-play-state:paused 冻结进度（scroll 变化不改宽度/当前值）。
        var basePlayI = String(_zwDrvPick(plays, i, 'running')).trim();
        if (basePlayI === 'paused') {
          if (state && state.freezeP && typeof state.freezeP[i] === 'number') p = state.freezeP[i];
          else if (state && state.lastP && typeof state.lastP[i] === 'number') {
            // 作者在帧内把 animation-play-state 改成 paused（帧戳 pending 冻结
            // 期结束后才求值）：保留上一显示进度的 p，不能冻结到新滚动位置。
            p = state.lastP[i];
            newFreezeP[i] = p;
          } else newFreezeP[i] = p;
        } else if (state && state.freezeP && Object.prototype.hasOwnProperty.call(state.freezeP, i)) {
          try { delete state.freezeP[i]; } catch (_eFrzDel) {}
        }
        itemP[i] = p;
        var iterTok = String(_zwDrvPick(iters, i, '1'));
        var iterInfinite = /^infinite$/i.test(iterTok);
        var iterV = iterInfinite ? Infinity : (parseFloat(iterTok) || 0);
        if (iterV === 0) {
          // 0 iterations：forwards/both 的终值应为迭代 0 进度（首帧）；引擎在
          // 活动期 0 + forwards 下取末帧，改以 before 相位 + backwards 取首帧。
          if (outFill[i] === 'forwards' || outFill[i] === 'both') {
            outFill[i] = 'both';
            anyFillOvr = true;
            outD.push('1s');
          } else {
            outD.push('0s');
          }
          outP.push('paused');
          continue;
        }
        var effDurMs = autoDur ? 1000 : (zeroDur ? 1 : _zwDrvTimeMs(durTok));
        var baseDurMs = autoDur ? 1000 : (zeroDur ? 0 : effDurMs);
        var activeTimeMs;
        if (iterInfinite) {
          // infinite iterations：活动期无界，时间线进度 p>0 落到首轮迭代末
          //（引擎无法以有限 delay 表示无穷活动期；WPT progress 用例期望终态）。
          activeTimeMs = (p > 0) ? (baseDurMs - _ZW_DRV_EPS_MS) : 0;
        } else if (zeroDur) {
          // 0s duration：合成 1ms 活动期，p>=0 落入 after 相位（fill forwards 取末帧）。
          activeTimeMs = (p >= 0) ? (1 + _ZW_DRV_EPS_MS) : -_ZW_DRV_EPS_MS;
        } else if (hasPctDelay) {
          // progress-based delay/endDelay 百分比（updateTiming CSSNumberish）：
          // 时间线范围进度 p→local 0..100%；auto duration 活动期 = 100% −
          // delay% − endDelay%（下限 0）。映射到合成 1s 引擎时长，保留
          // before/after 相位供 fill 模式决定回退或端点。
          var localPct = p * 100;
          var delayPct = (apiDelayPct != null && isFinite(apiDelayPct)) ? apiDelayPct
            : (_zwDrvTimeMs(origDelay) / 10);
          var endDelayPct = (apiEndDelayPct != null && isFinite(apiEndDelayPct)) ? apiEndDelayPct : 0;
          var activeDurPct = 100 - delayPct - endDelayPct;
          if (!(activeDurPct > 0)) {
            activeTimeMs = (localPct < delayPct) ? -1 : (1000 + 1);
          } else {
            var activePct = localPct - delayPct;
            if (activePct < 0) activeTimeMs = -1;
            else if (activePct > activeDurPct) activeTimeMs = 1000 + 1;
            else {
              activeTimeMs = (activePct / activeDurPct) * 1000;
              if (activeTimeMs >= 0 && activeTimeMs < 1000 - 1e-9) activeTimeMs += _ZW_DRV_EPS_MS;
              else if (Math.abs(activeTimeMs - 1000) <= 1e-9) activeTimeMs -= _ZW_DRV_EPS_MS;
            }
          }
        } else {
          var delayMs = (apiDelayRaw && !/%$/.test(apiDelayRaw) && isFinite(Number(apiDelayRaw)))
            ? Number(apiDelayRaw) : _zwDrvTimeMs(origDelay);
          var activeDurMs = effDurMs * iterV;
          var totalMs = delayMs + activeDurMs;
          var localMs = p * totalMs;
          activeTimeMs = localMs - delayMs;
          // 内部活动期加 epsilon 使精确迭代边界归入下一迭代 0%；活动期末
          // （p==1）保持精确时长并在无 forwards/both 时临时补 forwards，
          // 使 fill:none 端点仍取末帧（引擎时间精度约 0.1ms，微小 epsilon
          // 会被舍入成 after 相位；p>1 不补 fill、保持无效果）。
          var _dirTok = String(_zwDrvPick(dirs, i, 'normal')).trim().toLowerCase();
          // 反向动画的 engine 时间精度 0.1ms：正 epsilon 会把 steps() 边界向下
          // 舍入到上一格（reverse 20% steps(10,end) 得 170 而非 180）；负向
          // 0.1ms 对齐边界且保留 p=0/p=1 的相位端点。
          var _epsMs = (/reverse$/.test(_dirTok)) ? -0.1 : _ZW_DRV_EPS_MS;
          if (/reverse$/.test(_dirTok)) {
            if (activeTimeMs > 0 && activeTimeMs < activeDurMs - 1e-9) activeTimeMs += _epsMs;
            else if (activeTimeMs >= 0 && activeTimeMs < activeDurMs - 1e-9 && _epsMs > 0) activeTimeMs += _epsMs;
          } else if (activeTimeMs > 0 && activeTimeMs < activeDurMs - 1e-9 && iterV > 1 && effDurMs > 0) {
            // 正向仅迭代内部边界需要正 epsilon（引擎 iteration_progress 整点 fract==0
            // 会归到上一迭代末帧）；单迭代/非边界保持精确 local time，避免布局
            // 1/64px 量子化把整像素动画值上取整（如 40px -> 40.015625px）。
            var _iterAt = activeTimeMs / effDurMs;
            var _iterNear = Math.abs(_iterAt - Math.round(_iterAt)) * effDurMs;
            if (Math.round(_iterAt) > 0 && _iterNear < 1e-6) activeTimeMs += _epsMs;
            else if (activeTimeMs > _ZW_DRV_EPS_MS * 2) {
              var _easeTok = String(_zwDrvPick(eases, i, 'ease')).trim().toLowerCase();
              if (!/^(steps\(|step-start|step-end)/.test(_easeTok)) activeTimeMs -= _ZW_DRV_EPS_MS;
            }
          } else if (activeTimeMs > _ZW_DRV_EPS_MS * 2 && activeTimeMs < activeDurMs - 1e-9) {
            // 非 steps 缓动：f64 二进制时间表示可能略高于整数像素对应进度
            // （如 0.2s 表示 > 精确 200ms），布局 1/64px ceil 会多出 0.015625px；
            // 减 0.0001ms 使整像素值落在网格内且不改变 z-index 等舍入结果。
            var _easeTok2 = String(_zwDrvPick(eases, i, 'ease')).trim().toLowerCase();
            if (!/^(steps\(|step-start|step-end)/.test(_easeTok2)) activeTimeMs -= _ZW_DRV_EPS_MS;
          }
          if (Math.abs(activeTimeMs - activeDurMs) <= 1e-9) {
            var _endFill = String(outFill[i] || baseFill || 'none').toLowerCase();
            if (_endFill.indexOf('forwards') < 0 && _endFill.indexOf('both') < 0) {
              outFill[i] = 'forwards';
              anyFillOvr = true;
            }
          }
        }
        itemKinds[i] = 'progress';
        itemActiveMs[i] = activeTimeMs;
        outD.push(_zwDrvFormatSec(-activeTimeMs));
        outP.push('paused');
      }
      var dStr = outD.join(', ');
      var pStr = outP.join(', ');
      var durStr = outDur.join(', ');
      var fillStr = outFill.join(', ');
      var sig = dStr + '|' + pStr + '|' + (needDur ? durStr : '') + '|' + (anyFillOvr ? fillStr : '');
      if (state && state.sig === sig && state.owned) return;
      if (!state) {
        state = { orig: {}, owned: false, sig: '' };
        if (_zwDrv.states) _zwDrv.states.set(elt, state);
        else elt.__zwDrvSt = state;
      }
      if (!state.owned) {
        state.orig.delay = rawDelayInline;
        state.orig.delayPri = _zwDrvReadInlinePri(elt, 'animation-delay');
        state.orig.play = rawPlayInline;
        state.orig.playPri = _zwDrvReadInlinePri(elt, 'animation-play-state');
        state.orig.dur = _zwDrvReadInline(elt, 'animation-duration');
        state.orig.durPri = _zwDrvReadInlinePri(elt, 'animation-duration');
        state.orig.fill = rawFillInline;
        state.orig.fillPri = _zwDrvReadInlinePri(elt, 'animation-fill-mode');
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
          state.lastDurStr = null;
        }
        if (anyFillOvr) {
          if (elt.style.getPropertyValue('animation-fill-mode') !== fillStr) elt.style.setProperty('animation-fill-mode', fillStr);
          state.fillOwned = true;
          state.lastFillStr = fillStr;
        } else if (state.fillOwned) {
          try {
            if (state.orig.fill) elt.style.setProperty('animation-fill-mode', state.orig.fill, state.orig.fillPri || '');
            else elt.style.removeProperty('animation-fill-mode');
          } catch (_eDrvFillRest) {}
          state.fillOwned = false;
          state.lastFillStr = null;
        }
        if (elt.style.getPropertyValue('animation-delay') !== dStr) elt.style.setProperty('animation-delay', dStr);
        if (elt.style.getPropertyValue('animation-play-state') !== pStr
            || elt.style.getPropertyPriority('animation-play-state') !== 'important') {
          elt.style.setProperty('animation-play-state', pStr, 'important');
        }
      } catch (_eDrvSet) {}
      try {
        if (typeof globalThis.__zw_css_anim_reset === 'function') globalThis.__zw_css_anim_reset();
      } catch (_eDrvAnimReset) {}
      state.durOwned = needDur;
      state.autoDurMap = autoDurMap;
      state.zeroDurMap = zeroDurMap;
      state.baseDelays = delays;
      state.basePlays = plays;
      state.baseFills = fills;
      state.activePrev = true;
      state.lastKinds = itemKinds;
      state.lastActiveMs = itemActiveMs;
      state.lastP = itemP;
      if (!state.baseDurs || !wasDurOwnedBefore) state.baseDurs = durs.slice();
      state.key = _zwDrvKey(sel, handle);
      try { if (_zwDrv.byKey) _zwDrv.byKey.set(state.key, state); } catch (_eBykSet) {}
      state.lastDelayStr = dStr;
      state.lastPlayStr = pStr;
      state.lastPlayPri = 'important';
      if (!state.freezeP) state.freezeP = {};
      for (var _fzk in newFreezeP) {
        if (Object.prototype.hasOwnProperty.call(newFreezeP, _fzk)) state.freezeP[_fzk] = newFreezeP[_fzk];
      }
      try { elt.__zwDrvSt = state; } catch (_eDrvStSet) {}
      state.sig = sig;
    } catch (_eDrvAll) {} finally {
      // driver 自写 inline animation-* 会推进 DOM 戳；本次进入时并无外部
      // mutation（!_drvPending）时同步帧戳，避免同一帧后续 gCS/API 把自身
      // 写入误判成外部 mutation 而冻结旧 inline 定时。
      if (!_drvPending) {
        try {
          if (typeof __zw_dom_view_stamp === 'function') {
            var _drvOwnNow = String(__zw_dom_view_stamp() || '');
            if (_drvOwnNow !== _drvStamp) {
              _zwDrv.frameStamp = _drvOwnNow;
              _zwDrv.stamp = _drvOwnNow;
            }
          }
        } catch (_eDrvOwnSync) {}
      }
      try {
        var _g1 = globalThis.__zwScrollKfGeom;
        if (_g1 && _g1.endViewCache) _g1.endViewCache();
      } catch (_eDrvCache1) {}
      _zwDrv.busy = false;
    }
  };
})();
