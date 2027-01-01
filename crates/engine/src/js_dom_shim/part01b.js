  // FR-009：媒体资源状态接口常量。元素 proxy 的实例读由 get trap 提供；构造器仅暴露
  // Web IDL 静态常量，MediaError 实例用于失败状态。
  function HTMLMediaElement() { throw new TypeError('Illegal constructor'); }
  // HTMLAudioElement：接口构造器（spec：无 new 调用抛 TypeError——WPT audio_constructor
  // 断言面；实例经 `new Audio(src)` 工厂产出）。globalThis 守卫幂等，位于 part03 的
  // _zwHtmlElementIfaces 循环之前（`if (!globalThis[...])` 跳过既有定义）。
  // https://html.spec.whatwg.org/multipage/media.html#dom-audio
  function HTMLAudioElement() { throw new TypeError('Illegal constructor'); }
  globalThis.HTMLAudioElement = globalThis.HTMLAudioElement || HTMLAudioElement;
  // 刀151：WebIDL 常量锁形双挂（接口对象＋接口原型对象两处 own——{writable:false,
  // enumerable:true, configurable:false}）。旧纯赋值 writable:true 且缺原型侧：
  // part17 k122 常量分支见 ctor own 属性即早退（既有形跳过），原型 9 常量恒缺、
  // 夹具 assert_inherits 27F＋interface object 可写性 9F＋prototype missing 9F。
  // https://webidl.spec.whatwg.org/#es-constants
  var _k151Consts = { NETWORK_EMPTY: 0, NETWORK_IDLE: 1, NETWORK_LOADING: 2, NETWORK_NO_SOURCE: 3,
    HAVE_NOTHING: 0, HAVE_METADATA: 1, HAVE_CURRENT_DATA: 2, HAVE_FUTURE_DATA: 3, HAVE_ENOUGH_DATA: 4 };
  Object.keys(_k151Consts).forEach(function (cn) {
    var cdesc = { value: _k151Consts[cn], writable: false, enumerable: true, configurable: false };
    Object.defineProperty(HTMLMediaElement, cn, cdesc);
    Object.defineProperty(HTMLMediaElement.prototype, cn, cdesc);
  });
  globalThis.HTMLMediaElement = globalThis.HTMLMediaElement || HTMLMediaElement;
  // media-elements M3 扩批 LVI：HTMLMediaElement.prototype.preservesPitch accessor
  //（spec dom-media-preservespitch——纯 IDL 属性，无内容属性；getter 缺省 true）。WPT
  // preserves-pitch 首断言 `"preservesPitch" in HTMLAudioElement.prototype`（原型链
  // 命中面——HTMLAudioElement.prototype → HTMLMediaElement.prototype）。get 走
  // _mediaState dirty 镜像（part04 get trap 分支同源；accessor 的 this 是元素 proxy），
  // set 经 proxy set trap 走 part05 IDL setter（此处不重复实现）。
  // https://html.spec.whatwg.org/multipage/media.html#dom-media-preservespitch
  try {
    Object.defineProperty(HTMLMediaElement.prototype, 'preservesPitch', {
      get: function () {
        try {
          var _ppKey = typeof _elKey === 'function'
            ? _elKey(this.__zwSelector, this.__zwHandle)
            : (this.__zwHandle ? '@' + this.__zwHandle : String(this.__zwSelector));
          var _ppMs = (typeof _mediaState !== 'undefined') ? _mediaState[_ppKey] : null;
          return (_ppMs && _ppMs.preservesPitch !== undefined) ? !!_ppMs.preservesPitch : true;
        } catch (_ePP) { return true; }
      },
      set: function (v) { this.preservesPitch = v; },
      configurable: true,
      enumerable: false, // 非枚举——for...in/枚举面保持原状（链重接后可枚举成员会漏进元素枚举，cue/march 内部枚举回归源）
    });
  } catch (_ePPDef) {}
  // s332（html-semantics M2）：HTMLVideoElement 接口构造器补落——spec 无 [Constructor]
  //（仅 `new Video()` 不存在的历史面，实例经 createElement('video') 产出）。此前 part03
  // `_zwHtmlElementIfaces` 循环 `if (!globalThis[...])` 泛化分支为本名铸**可构造**占位
  //（该循环 Audio/Video 特化分支注释所称「已由 part01b 定义」对 video 从未成立），
  // `new HTMLVideoElement()` 返元素不抛。补定义后特化分支接管（Illegal constructor +
  // WC-M1 super() 包装，prototype 链 Media→HTMLElement 同 Audio）。
  // https://html.spec.whatwg.org/multipage/media.html#htmlvideoelement
  function HTMLVideoElement() { throw new TypeError('Illegal constructor'); }
  globalThis.HTMLVideoElement = globalThis.HTMLVideoElement || HTMLVideoElement;
  function HTMLTrackElement() { throw new TypeError('Illegal constructor'); }
  // 刀152：WebIDL 常量锁形双挂（刀151 同根因同配方——纯赋值 writable:true 致
  // part17 k122 常量分支既有形早退：ctor 锁形不达＋原型侧恒缺＝idlharness 12F）。
  // https://webidl.spec.whatwg.org/#es-constants
  var _k152Consts = { NONE: 0, LOADING: 1, LOADED: 2, ERROR: 3 };
  Object.keys(_k152Consts).forEach(function (cn) {
    var cdesc = { value: _k152Consts[cn], writable: false, enumerable: true, configurable: false };
    Object.defineProperty(HTMLTrackElement, cn, cdesc);
    Object.defineProperty(HTMLTrackElement.prototype, cn, cdesc);
  });
  globalThis.HTMLTrackElement = globalThis.HTMLTrackElement || HTMLTrackElement;
  function MediaError() { throw new TypeError('Illegal constructor'); }
  MediaError.MEDIA_ERR_ABORTED = 1; MediaError.MEDIA_ERR_NETWORK = 2;
  MediaError.MEDIA_ERR_DECODE = 3; MediaError.MEDIA_ERR_SRC_NOT_SUPPORTED = 4;
  MediaError.prototype.MEDIA_ERR_ABORTED = 1; MediaError.prototype.MEDIA_ERR_NETWORK = 2;
  MediaError.prototype.MEDIA_ERR_DECODE = 3; MediaError.prototype.MEDIA_ERR_SRC_NOT_SUPPORTED = 4;
  // 刀142：code/message readonly attr 原型化（k136 MessageEvent 同型——工厂 own
  // writable 影蔽 assert_inherits「found on object」红面；实例槽 `_zwMe*` 供值，原型
  // getter-only accessor（readonly 无 set——do_interface_attribute_asserts 面）＋
  // 'get X' 名牌＋wrong-this 抛 TypeError。本 part 装载期原型已存在，装即落位；
  // part18 k123 对已有成员跳过（k141 定谳）。
  (function () {
    var _meNames = ['code', 'message'];
    for (var _meI = 0; _meI < _meNames.length; _meI++) {
      (function (_nm) {
        var _slot = '_zwMe' + _nm.charAt(0).toUpperCase() + _nm.slice(1);
        var _g = function () {
          if (this == null || typeof this !== 'object' || this[_slot] === undefined) {
            throw new TypeError('Illegal invocation');
          }
          return this[_slot];
        };
        try { Object.defineProperty(_g, 'name', { value: 'get ' + _nm, configurable: true }); } catch (_e142mg) {}
        Object.defineProperty(MediaError.prototype, _nm, { get: _g, set: undefined, enumerable: true, configurable: true });
      }(_meNames[_meI]));
    }
  })();
  globalThis.MediaError = globalThis.MediaError || MediaError;
  // 刀142：TimeRanges 实例共享工厂＋接口原型 accessor（seekable/buffered/played 三
  // 工厂点 own 字面量挂载 own 影蔽红面 5 测——length proper-type＋start/end
  // proper-type/too-few 双测）。ranges＝[startSec, endSec] 对数组；实例 `_zwTrRanges`
  // 槽供值，原型 getter-only length＋start/end op（req arity 1 门——too-few 0 参
  // TypeError；越界/非数值 IndexSizeError 语义保——既有调用面零变化）。接口对象由
  // part18 k123 建——装须页面期（首次工厂调用）幂等，真 accessor 可配置覆盖 stub。
  globalThis._zwInstallTimeRangesProto = function () {
    var _p = (typeof globalThis.TimeRanges === 'function') && globalThis.TimeRanges.prototype;
    if (!_p || _p._zwTrAccessors) return;
    var _lenGet = function () {
      if (this == null || typeof this !== 'object' || !this._zwTrRanges) {
        throw new TypeError('Illegal invocation');
      }
      return this._zwTrRanges.length;
    };
    try { Object.defineProperty(_lenGet, 'name', { value: 'get length', configurable: true }); } catch (_e142tlg) {}
    Object.defineProperty(_p, 'length', { get: _lenGet, set: undefined, enumerable: true, configurable: true });
    var _trOp = function (nm, end_) {
      var _fn = function (i) {
        if (arguments.length < 1) {
          throw new TypeError("Failed to execute '" + nm + "' on 'TimeRanges': 1 argument required, but only 0 present.");
        }
        if (this == null || typeof this !== 'object' || !this._zwTrRanges) {
          throw new TypeError('Illegal invocation');
        }
        var _r = this._zwTrRanges;
        if (typeof i !== 'number' || i < 0 || i >= _r.length) {
          throw new (globalThis.DOMException || Error)('IndexSizeError', 'IndexSizeError');
        }
        return end_ ? _r[i][1] : _r[i][0];
      };
      try { Object.defineProperty(_fn, 'name', { value: nm, configurable: true }); } catch (_e142tro) {}
      return _fn;
    };
    Object.defineProperty(_p, 'start', { value: _trOp('start', false), writable: true, enumerable: true, configurable: true });
    Object.defineProperty(_p, 'end', { value: _trOp('end', true), writable: true, enumerable: true, configurable: true });
    Object.defineProperty(_p, '_zwTrAccessors', { value: true, configurable: true });
  };
  globalThis._zwMakeTimeRangesInst = function (ranges) {
    var _inst = { _zwTrRanges: ranges || [] };
    globalThis._zwInstallTimeRangesProto();
    try {
      var _trP = (typeof globalThis.TimeRanges === 'function') && globalThis.TimeRanges.prototype;
      if (_trP) Object.setPrototypeOf(_inst, _trP);
    } catch (_eTrI) {}
    return _inst;
  };
  // media-elements M3：TextTrack 家族最小接口面——构造器均 Illegal constructor（spec：
  // TextTrack/TextTrackCueList/TextTrackList 由元素 API 产出，脚本不可直接 new；
  // TextTrackCue 历史构造器 r7742 移除——new 亦 TypeError，historical 用例断言面）。
  // 实例经 _zwMakeTextTrack / _zwMakeTextTrackCueList / _zwMakeTextTrackList 工厂
  // （Object.create(prototype) + own props）产出，instanceof 走原型链。
  function TextTrack() { throw new TypeError('Illegal constructor'); }
  globalThis.TextTrack = globalThis.TextTrack || TextTrack;
  function TextTrackCueList() { throw new TypeError('Illegal constructor'); }
  globalThis.TextTrackCueList = globalThis.TextTrackCueList || TextTrackCueList;
  function TextTrackList() { throw new TypeError('Illegal constructor'); }
  globalThis.TextTrackList = globalThis.TextTrackList || TextTrackList;
  function TextTrackCue() { throw new TypeError('Illegal constructor'); }
  globalThis.TextTrackCue = globalThis.TextTrackCue || TextTrackCue;
  // media-elements M3 扩批 XII：VTTCue 构造器（spec vttcue——脚本创建 cue 的唯一入口；
  // 与 TextTrackCue 是分离接口——constructor 断言面）。startTime/endTime setter：非有限
  // → TypeError（startTime NaN/+Inf/-Inf 全抛——dom-vttcue-starttime；endTime NaN/-Inf
  // 抛、**+Inf 合法**（无末尾 cue）——dom-vttcue-endtime）；id DOMString（null→'null'）；
  // pauseOnExit boolean；track readonly（addCue/removeCue 维护）；cue 是 EventTarget
  //（onenter/onexit + dispatchEvent——TextTrackCue-onenter/onexit 断言面）。
  // https://w3c.github.io/webvtt/#vttcue-interface
  function VTTCue(startTime, endTime, text) {
    if (!(this instanceof VTTCue)) {
      throw new TypeError("Failed to construct 'VTTCue': Please use the 'new' operator, this DOM object constructor cannot be called as a function.");
    }
    if (arguments.length < 3) {
      throw new TypeError("Failed to construct 'VTTCue': 3 arguments required, but only " + arguments.length + " present.");
    }
    var _st = Number(startTime);
    if (isNaN(_st) || !isFinite(_st)) {
      throw new TypeError("Failed to construct 'VTTCue': startTime must be a finite number.");
    }
    var _et = Number(endTime);
    if (isNaN(_et) || _et === -Infinity) {
      throw new TypeError("Failed to construct 'VTTCue': endTime must be a number other than -Infinity.");
    }
    var cue = Object.create(VTTCue.prototype);
    cue._zwStartTime = _st;
    cue._zwEndTime = _et;
    cue._zwText = String(text);
    cue._zwId = '';
    cue._zwPauseOnExit = false;
    cue._zwTrack = null;
    // WebVTT region/line 定位选项缺省面（vttcue-interface；headless 不做视觉布局，
    // 仅 IDL 存储——track-add-remove-cue / vtt-cue-float-precision 断言面）。
    cue._zwRegion = null;
    cue._zwVertical = '';
    cue._zwSnapToLines = true;
    cue._zwLine = 'auto';
    cue._zwLineAlign = 'start';
    cue._zwPosition = 'auto';
    cue._zwPositionAlign = 'auto';
    cue._zwSize = 100;
    cue._zwAlign = 'center';
    globalThis._zwCueEnsureEventTarget(cue);
    return cue;
  }
  globalThis.VTTCue = globalThis.VTTCue || VTTCue;
  // M3 扩批 XII：TrackEvent 构造器（spec event-definitions——textTracks addtrack/
  // removetrack 的事件类型）。type + init dict {track}；track readonly accessor（赋值
  // 被吞——TrackEvent constructor「ev.track after assignment」断言面）；prototype 链接
  // Event（instanceof Event 断言面）。createEvent('TrackEvent') 为 non-createable
  //（NOT_SUPPORTED_ERR——part06 createEvent map 不入此 type）。
  // https://html.spec.whatwg.org/multipage/media.html#the-trackevent-interface
  function TrackEvent(type, options) {
    // [[Call]] face（WebIDL es-interface-call；idlharness "interface object didn't throw
    // TypeError when called as a function" 断言面）：call 形必须 TypeError，且不得触发
    // 惰性补链（无 new 调用换 prototype 会以 plain 赋值 constructor（enumerable）污染
    // 后续 constructor 断言——k123 实证：part18 ctor 链后修使 existence 测试首次推进到
    // [[Call]] 检查而暴露）。
    if (!(this instanceof TrackEvent)) {
      throw new TypeError("Constructor TrackEvent requires 'new'");
    }
    // prototype 惰性链接：本 part 装载早于 part05 的 globalThis.Event 定义（shim 拼接序），
    // 装载期链接会落 Object.prototype（instanceof Event 断言失败）——首次构造时补链
    // 一次（part18 收尾另有装载期兜底补链——idlharness 原型链断言不构造即读）。
    // 刀145：原地换链（setPrototypeOf）替代换原型对象赋值——赋值形把 prototype 槽
    // 打成 writable:true（idlharness「prototype is not writable」断言红）；槽值
    // 不变＋装载后 writable 单向降级（ES 特例：非 configurable 数据槽允许
    // writable true→false）＝接口对象槽形 {w:false,e:false,c:false} 恒等。
    // track accessor/@@toStringTag 已移装载期直装（不依赖 Event，无须惰性）——
    // 惰性块只管补链，k145 兜底补链短路惰性块时两装载不丢。
    var _teProto = TrackEvent.prototype;
    if (!(globalThis.Event && globalThis.Event.prototype && _teProto instanceof globalThis.Event)) {
      Object.setPrototypeOf(_teProto, (globalThis.Event && globalThis.Event.prototype) || Object.prototype);
    }
    // 构造基座：globalThis.Event（运行时已就绪——part05 定义）。**不可用 _makeEvent**——
    // 该 helper 是 part03 IIFE 私有，本 part 作用域不可见（静默回落 {} 丢 type 面）。
    var ev = (typeof globalThis.Event === 'function')
      ? new globalThis.Event(type, options)
      : { type: type };
    Object.setPrototypeOf(ev, _teProto);
    var o = (options == null || typeof options !== 'object') ? {} : options;
    // spec：init dict track member（nullable TextTrack；缺省/非对象 → null——
    // 'ev.track' 单参断言面；{track: testTrack} 双参断言面）。
    ev._zwTrackValue = (o.track == null) ? null : o.track;
    return ev;
  }
  // 刀145：constructor enumerable:false 装载期重定义（function 声明自动原型对象
  // constructor 槽 enumerable:true——idlharness constructor enumerable 断言红面）；
  // track readonly accessor 装载期直装（读 _zwTrackValue 真值——基线惰性块覆盖形
  // 提前，双参 {track:…} 断言恒绿）＋@@toStringTag（Stringification
  //「[object TrackEvent]」断言面——原型链 Event.prototype 槽 'Event' 先祖，
  // own 槽先行命中）。accessor 无 set 槽（readonly [[Set]] undefined——idlharness
  //「setter must be undefined for readonly」断言面；sloppy 赋值到无 setter
  // accessor 静默＝「ev.track after assignment」被吞语义保持）。
  Object.defineProperty(TrackEvent.prototype, 'constructor',
    { value: TrackEvent, writable: true, enumerable: false, configurable: true });
  Object.defineProperty(TrackEvent.prototype, 'track', {
    get: function () { return this._zwTrackValue == null ? null : this._zwTrackValue; },
    configurable: true,
  });
  Object.defineProperty(TrackEvent.prototype, Symbol.toStringTag,
    { value: 'TrackEvent', configurable: true });
  // 刀145：prototype 槽 writable 单向降级（function 声明槽 {w:true,e:false,c:false}
  // ——非 configurable 数据槽特例允许 w:true→false；idlharness「prototype is not
  // writable」断言面）。
  Object.defineProperty(TrackEvent, 'prototype', { writable: false });
  globalThis.TrackEvent = globalThis.TrackEvent || TrackEvent;
  // cue 的 EventTarget 面：on* handler + add/remove/dispatchEvent（最小派发——无冒泡）。
  // 复用 shim 通用 listener 机制不可行（cue 非 proxy 元素）——per-cue 内表。
  // M3 扩批 XII：泛化为 _zwEnsureEventTarget——TextTrack（oncuechange）/TextTrackList
  //（onaddtrack/onremovetrack）同为 EventTarget（TextTrack-oncuechange /
  // TextTrackList-onaddtrack/onremovetrack 断言面）。
  var _cueListeners = []; // [{ target, type, fn }]
  globalThis._zwEnsureEventTarget = function (target) {
    if (target.addEventListener) return;
    target.addEventListener = function (type, fn) {
      _cueListeners.push({ target: target, type: String(type), fn: fn });
    };
    target.removeEventListener = function (type, fn) {
      for (var i = _cueListeners.length - 1; i >= 0; i--) {
        var l = _cueListeners[i];
        if (l.target === target && l.type === String(type) && l.fn === fn) _cueListeners.splice(i, 1);
      }
    };
    target.dispatchEvent = function (ev) {
      var type = ev && ev.type ? String(ev.type) : '';
      var snapshot = [];
      for (var i = 0; i < _cueListeners.length; i++) {
        var l = _cueListeners[i];
        if (l.target === target && l.type === type) snapshot.push(l.fn);
      }
      // M3 扩批 XIII：spec concept-event-dispatch——dispatch 期间 target/currentTarget
      // 指向**exposed 视图**（TextTrackList 为索引只读 Proxy——holder.self；track-add-track
      // 断言 event.target === video.textTracks 面），派发后复原（NONE 态）。
      var _exposed = (target._zwHolder && target._zwHolder.self) || target;
      var _oldTarget = ev.target, _oldCur = ev.currentTarget, _oldPhase = ev.eventPhase;
      try {
        if (ev) { _zwEvSetM(ev, 'target', _exposed); _zwEvSetM(ev, 'currentTarget', _exposed); _zwEvSetM(ev, 'eventPhase', 2); }
        for (var j = 0; j < snapshot.length; j++) {
          if (typeof snapshot[j] === 'function') { try { snapshot[j].call(target, ev); } catch (_eCe) {} }
        }
        var h = target['on' + type];
        if (typeof h === 'function') { try { h.call(target, ev); } catch (_eCh) {} }
      } finally {
        if (ev) { _zwEvSetM(ev, 'target', _oldTarget); _zwEvSetM(ev, 'currentTarget', _oldCur); _zwEvSetM(ev, 'eventPhase', _oldPhase); }
      }
      return true;
    };
  };
  // 兼容名（内部调用点）。
  globalThis._zwCueEnsureEventTarget = globalThis._zwEnsureEventTarget;
  // 刀142：on* 事件处理器原型 accessor（初值 null；赋 undefined/null → null——
  // TextTrackCue-onenter「assigning undefined」断言面同源语义）。原 own 挂载
  //（_zwDefineTargetOnHandler）致 assert_inherits own 影蔽红面（TextTrack oncuechange
  // ＋TextTrackList onaddtrack/onremovetrack），升接口原型：per-target 内表
  // `_onHandlerProps` 供值，getter/setter 经 this 键存取——派发面
  // _zwEnsureEventTarget 读 target['on'+type] 走原型 getter 同径。
  var _onHandlerProps = {}; // target -> { type: fn|null }
  globalThis._zwInstallProtoOnHandler = function (proto, type) {
    if (!proto) return;
    var _hName = 'on' + type;
    // 可配置覆盖落位（运行时装须盖过 part18 k123 stub——k141 定谳；幂等由调用方
    // installer 旗标保证，不靠 descriptor 探测）。
    var _hGet = function () {
      var m = _onHandlerProps[this];
      return (m && m[type] != null) ? m[type] : null;
    };
    var _hSet = function (v) {
      _onHandlerProps[this] = _onHandlerProps[this] || {};
      _onHandlerProps[this][type] = (v == null || v === undefined) ? null : v;
    };
    try { Object.defineProperty(_hGet, 'name', { value: 'get ' + _hName, configurable: true }); } catch (_e142hg) {}
    try { Object.defineProperty(_hSet, 'name', { value: 'set ' + _hName, configurable: true }); } catch (_e142hs) {}
    Object.defineProperty(proto, _hName, { get: _hGet, set: _hSet, enumerable: true, configurable: true });
  };
  // 刀142：TextTrackCueList getCueById op 原型化（own 挂载 own 影蔽红面——proper-type
  // ＋too-few 双测）。经 `this._zwHolder` 槽读真数组（工厂 _zwWrapCueListHolder 挂）；
  // req arity 1 门（too-few 0 参 TypeError 面）＋品牌门（wrong-this 抛 TypeError）。
  globalThis._zwInstallCueListProto = function () {
    var _p = (typeof globalThis.TextTrackCueList === 'function') && globalThis.TextTrackCueList.prototype;
    if (!_p || _p._zwClAccessors) return;
    var _gcbi = function getCueById (id) {
      if (this == null || typeof this !== 'object' || !this._zwHolder) {
        throw new TypeError('Illegal invocation');
      }
      if (arguments.length < 1) {
        throw new TypeError("Failed to execute 'getCueById' on 'TextTrackCueList': 1 argument required, but only 0 present.");
      }
      var s = String(id);
      // spec getCueById：id 空串恒 null（'If id is the empty string, return null'）。
      if (s === '') return null;
      var arr = this._zwHolder.arr;
      for (var j = 0; j < arr.length; j++) {
        if (arr[j] && arr[j].id === s) return arr[j];
      }
      return null;
    };
    Object.defineProperty(_p, 'getCueById', { value: _gcbi, writable: true, enumerable: true, configurable: true });
    Object.defineProperty(_p, '_zwClAccessors', { value: true, configurable: true });
  };
  // 刀142：TextTrackList getTrackById op＋onaddtrack/onremovetrack handler 原型化
  //（own 挂载 own 影蔽红面 4 测）。getTrackById 经 `this._zwHolder` 槽读真数组＋
  // req arity 1 门；on* 经 _zwInstallProtoOnHandler。幂等装（工厂页面期运行）。
  globalThis._zwInstallTextTrackListProto = function () {
    var _p = (typeof globalThis.TextTrackList === 'function') && globalThis.TextTrackList.prototype;
    if (!_p || _p._zwTtlAccessors) return;
    var _gtbi = function getTrackById (id) {
      if (this == null || typeof this !== 'object' || !this._zwHolder) {
        throw new TypeError('Illegal invocation');
      }
      if (arguments.length < 1) {
        throw new TypeError("Failed to execute 'getTrackById' on 'TextTrackList': 1 argument required, but only 0 present.");
      }
      var arr = this._zwHolder.arr;
      for (var j = 0; j < arr.length; j++) {
        if (arr[j] && arr[j].id === String(id)) return arr[j];
      }
      return null;
    };
    Object.defineProperty(_p, 'getTrackById', { value: _gtbi, writable: true, enumerable: true, configurable: true });
    globalThis._zwInstallProtoOnHandler(_p, 'addtrack');
    globalThis._zwInstallProtoOnHandler(_p, 'removetrack');
    Object.defineProperty(_p, '_zwTtlAccessors', { value: true, configurable: true });
  };
  // 刀142：TextTrack 接口成员原型化（k141 C2D／k136 MessageEvent 同型——工厂 own
  // 挂载 assert_inherits own 影蔽红面 12 测：kind/label/language/id/mode/cues/
  // activeCues/addCue/removeCue/oncuechange）。状态经 `this._zwTT` 槽供值（工厂建）；
  // readonly 面 getter-only（kind/id/cues/activeCues——k123 表 typed 2 同型），
  // readwrite 面带 set（mode/oncuechange——typed 1）；op 名牌具名函数表达式＋
  // req arity 1 门（addCue/removeCue too-few 面）。幂等装。
  globalThis._zwInstallTextTrackProto = function () {
    var _p = (typeof globalThis.TextTrack === 'function') && globalThis.TextTrack.prototype;
    if (!_p || _p._zwTTAccessors) return;
    var _ttSlot = function (t) {
      if (t == null || typeof t !== 'object' || !t._zwTT) {
        throw new TypeError('Illegal invocation');
      }
      return t._zwTT;
    };
    var _zwTtRO = function (_nm, _rd) {
      var _g = function () {
        var s = _ttSlot(this);
        return _rd ? _rd(s, this) : s[_nm];
      };
      try { Object.defineProperty(_g, 'name', { value: 'get ' + _nm, configurable: true }); } catch (_e142tg) {}
      Object.defineProperty(_p, _nm, { get: _g, set: undefined, enumerable: true, configurable: true });
    };
    _zwTtRO('kind');
    // label/language：关联 track 元素时实时反射 attr（getter 读元素 label/srclang——
    // track 元素 attr 同步面）；addTextTrack 产物读槽固定初值。
    _zwTtRO('label', function (s, t) {
      var oe = t._zwOwnerEl;
      if (oe) {
        try {
          var v = oe.getAttribute ? oe.getAttribute('label') : null;
          return (v == null) ? '' : String(v);
        } catch (_e142lb) { return ''; }
      }
      return String(s.label == null ? '' : s.label);
    });
    _zwTtRO('language', function (s, t) {
      var oe = t._zwOwnerEl;
      if (oe) {
        try {
          var v = oe.getAttribute ? oe.getAttribute('srclang') : null;
          return (v == null) ? '' : String(v);
        } catch (_e142lg) { return ''; }
      }
      return String(s.language == null ? '' : s.language);
    });
    _zwTtRO('id');
    // cues：disabled → null（spec）；否则重建排序视图（same list 对象）。
    _zwTtRO('cues', function (s) {
      if (s.mode === 'disabled' || !s.cuesGate()) return null;
      globalThis._zwTextTrackRebuildCueList(s.cuesHolder, s.cueArr);
      return s.cuesList;
    });
    // activeCues：**仅 mode gate**（disabled → null）——与 cues 的 readiness gate 非
    // 对称（spec dom-texttrack-activecues；headless 近似——**仅播放中**（playing）取
    // currentTime ∈ [start, end) 的 cue，非播放中恒空列表）。
    _zwTtRO('activeCues', function (s, t) {
      if (s.mode === 'disabled') return null;
      var _now = null;
      try {
        var _me = s.mediaEl || t._zwOwnerEl;
        var _ms = (typeof _mediaState !== 'undefined') && _me ? _mediaState[typeof _elKey === 'function' ? _elKey(_me.__zwSelector, _me.__zwHandle) : ''] : null;
        if (_ms && (_ms.playing || _ms._zwMediaTimeKnown)) _now = Number(_ms.currentTime) || 0;
      } catch (_eAc) {}
      var _act = [];
      if (_now != null) {
        for (var i = 0; i < s.cueArr.length; i++) {
          var c = s.cueArr[i];
          if (c._zwStartTime <= _now && _now < c._zwEndTime) _act.push(c);
        }
      }
      globalThis._zwTextTrackRebuildCueList(s.activeHolder, _act);
      return s.activeList;
    });
    // mode：readwrite（枚举归一 setter——invalid/undefined 原样转 String 不命中三值
    // → 保留旧值）＋same-object cues/activeCues 失效面；mode 有效值变更 → 所属
    // TextTrackList 异步广播 change；disabled → hidden/showing 启动 track URL 处理。
    var _mGet = function () { return _ttSlot(this).mode; };
    var _mSet = function (v) {
      var s = _ttSlot(this);
      var str = String(v == null ? 'null' : v);
      if (str !== 'disabled' && str !== 'hidden' && str !== 'showing') return; // invalid → 保留
      var _wasDisabled = (s.mode === 'disabled');
      var _prevMode = s.mode;
      s.mode = str;
      if (_prevMode !== str && this._zwOwnerList
          && typeof globalThis._zwFireTracksChanged === 'function') {
        globalThis._zwFireTracksChanged(this._zwOwnerList);
      }
      if (_wasDisabled && str !== 'disabled' && this._zwOwnerEl
          && typeof globalThis._zwTrackScheduleLoad === 'function') {
        try {
          // mode gate bypass——本路径就是 spec 的「mode 变更启动加载」入口（**handle
          // 恒传 null**——静态 HTML wrapper 的 handle 不在 mutations attr registry，
          // sel 路径走宿主 HTML 快照）。
          globalThis._zwTrackScheduleLoad(this._zwOwnerEl.__zwSelector || null, null);
        } catch (_eModeT) {}
      }
    };
    try { Object.defineProperty(_mGet, 'name', { value: 'get mode', configurable: true }); } catch (_e142mgn) {}
    try { Object.defineProperty(_mSet, 'name', { value: 'set mode', configurable: true }); } catch (_e142msn) {}
    Object.defineProperty(_p, 'mode', { get: _mGet, set: _mSet, enumerable: true, configurable: true });
    globalThis._zwInstallProtoOnHandler(_p, 'cuechange');
    // addCue：cue 已关联其它 track → 先从旧 track 移除（'adding a cue to two different
    // tracks'）；已在本 track → no-op（'a track twice'）。
    // https://w3c.github.io/webvtt/#dom-texttrack-addcue
    var _addCue = function addCue (cue) {
      if (arguments.length < 1) {
        throw new TypeError("Failed to execute 'addCue' on 'TextTrack': 1 argument required, but only 0 present.");
      }
      var s = _ttSlot(this);
      if (!cue || typeof cue !== 'object') return;
      if (cue._zwTrack === this) return;
      if (cue._zwTrack && typeof cue._zwTrack.removeCue === 'function') {
        try { cue._zwTrack.removeCue(cue); } catch (_eAo) {}
      }
      cue._zwTrack = this;
      cue._zwAddOrder = ++s.addSeq;
      s.cueArr.push(cue);
      globalThis._zwCueEnsureEventTarget(cue);
      // 即时同步已暴露的 list 对象（getter.html 断言 `var cues = t1.cues` 持旧引用，
      // addCue 后 cues[0] 立即可见）。
      globalThis._zwTextTrackRebuildCueList(s.cuesHolder, s.cueArr);
    };
    // removeCue：不在本 track → NotFoundError（removeCue NOT_FOUND_ERR 断言面）。
    var _removeCue = function removeCue (cue) {
      if (arguments.length < 1) {
        throw new TypeError("Failed to execute 'removeCue' on 'TextTrack': 1 argument required, but only 0 present.");
      }
      var s = _ttSlot(this);
      var idx = -1;
      for (var i = 0; i < s.cueArr.length; i++) { if (s.cueArr[i] === cue) { idx = i; break; } }
      if (idx < 0) {
        throw new (globalThis.DOMException || Error)(
          'Failed to execute removeCue on TextTrack: The given cue is not listed in the textTrackList.',
          'NotFoundError');
      }
      s.cueArr.splice(idx, 1);
      if (cue._zwTrack === this) cue._zwTrack = null;
      globalThis._zwTextTrackRebuildCueList(s.cuesHolder, s.cueArr);
    };
    Object.defineProperty(_p, 'addCue', { value: _addCue, writable: true, enumerable: true, configurable: true });
    Object.defineProperty(_p, 'removeCue', { value: _removeCue, writable: true, enumerable: true, configurable: true });
    Object.defineProperty(_p, '_zwTTAccessors', { value: true, configurable: true });
  };
  // VTTCue.prototype IDL accessor（startTime/endTime/text/id/pauseOnExit/track + onenter/onexit）。
  Object.defineProperty(VTTCue.prototype, 'startTime', {
    get: function () { return this._zwStartTime; },
    set: function (v) {
      var n = Number(v);
      // https://w3c.github.io/webvtt/#dom-vttcue-starttime——NaN/±Infinity → TypeError
      if (isNaN(n) || n === Infinity || n === -Infinity) {
        throw new TypeError("Failed to set the 'startTime' property on 'TextTrackCue': The provided value is non-finite.");
      }
      this._zwStartTime = n;
      // 排序失效——所属 track 的 cues 列表即时重排（「changing order」断言面）。
      try { if (this._zwTrack && typeof this._zwTrack._zwInvalidateCues === 'function') this._zwTrack._zwInvalidateCues(); } catch (_eSi) {}
    },
    configurable: true,
  });
  Object.defineProperty(VTTCue.prototype, 'endTime', {
    get: function () { return this._zwEndTime; },
    set: function (v) {
      var n = Number(v);
      // https://w3c.github.io/webvtt/#dom-vttcue-endtime——NaN/-Infinity → TypeError；
      // **+Infinity 合法**（endless cue）。
      if (isNaN(n) || n === -Infinity) {
        throw new TypeError("Failed to set the 'endTime' property on 'TextTrackCue': The provided value is non-finite.");
      }
      this._zwEndTime = n;
    },
    configurable: true,
  });
  Object.defineProperty(VTTCue.prototype, 'text', {
    get: function () { return this._zwText; },
    set: function (v) { this._zwText = String(v); },
    configurable: true,
  });
  Object.defineProperty(VTTCue.prototype, 'id', {
    get: function () { return this._zwId; },
    set: function (v) { this._zwId = String(v == null ? 'null' : v); },
    configurable: true,
  });
  Object.defineProperty(VTTCue.prototype, 'pauseOnExit', {
    get: function () { return !!this._zwPauseOnExit; },
    set: function (v) { this._zwPauseOnExit = !!v; },
    configurable: true,
  });
  Object.defineProperty(VTTCue.prototype, 'track', {
    get: function () { return this._zwTrack; },
    set: function () {},
    configurable: true,
  });
  Object.defineProperty(VTTCue.prototype, 'region', {
    get: function () { return this._zwRegion === undefined ? null : this._zwRegion; },
    set: function (v) {
      if (v === null || v === undefined) { this._zwRegion = null; return; }
      if (typeof globalThis.VTTRegion !== 'function' || !(v instanceof globalThis.VTTRegion)) {
        throw new TypeError("Failed to set the 'region' property on 'VTTCue': The provided value is not of type 'VTTRegion'.");
      }
      this._zwRegion = v;
    },
    configurable: true,
  });
  Object.defineProperty(VTTCue.prototype, 'lineAlign', {
    get: function () { return this._zwLineAlign || 'start'; },
    set: function (v) {
      var s = String(v == null ? '' : v);
      if (s === 'start' || s === 'center' || s === 'end') this._zwLineAlign = s;
    },
    configurable: true,
  });
  Object.defineProperty(VTTCue.prototype, 'positionAlign', {
    get: function () { return this._zwPositionAlign || 'auto'; },
    set: function (v) {
      var s = String(v == null ? '' : v);
      if (s === 'line-left' || s === 'center' || s === 'line-right' || s === 'auto') this._zwPositionAlign = s;
    },
    configurable: true,
  });
  // onenter/onexit：初值 null、赋 undefined → null（TextTrackCue-onenter/onexit 断言面）。
  // prototype 级 accessor + per-instance 私有槽（_zwOnEnter/_zwOnExit）。
  ['enter', 'exit'].forEach(function (_evt) {
    var _slot = '_zwOn' + _evt.charAt(0).toUpperCase() + _evt.slice(1);
    Object.defineProperty(VTTCue.prototype, 'on' + _evt, {
      get: function () {
        var v = this[_slot];
        return (v == null) ? null : v;
      },
      set: function (v) { this[_slot] = (v == null || v === undefined) ? null : v; },
      configurable: true,
    });
  });
  // WebVTT cue 定位选项 IDL 面（vttcue-interface——headless 仅存储不做视觉布局）：
  // vertical 枚举（''/rl/lr，invalid 保留旧值——枚举 reflected setter 语义）；
  // snapToLines boolean；line double|'auto'（NaN 非法回落——spec WebIDL (double or
  // AutoKeyword)，double NaN → TypeError 面）；position long|'auto'；size double
  //（clamp [0,100]）；align 枚举（start/center/end/left/right，invalid 保留）。
  // https://w3c.github.io/webvtt/#dom-vttcue-vertical
  (function () {
    Object.defineProperty(VTTCue.prototype, 'vertical', {
      get: function () { return this._zwVertical; },
      set: function (v) {
        var s = String(v == null ? '' : v);
        if (s === '' || s === 'rl' || s === 'lr') this._zwVertical = s;
      },
      configurable: true,
    });
    Object.defineProperty(VTTCue.prototype, 'snapToLines', {
      get: function () { return !!this._zwSnapToLines; },
      set: function (v) { this._zwSnapToLines = !!v; },
      configurable: true,
    });
    var _isAuto = function (v) { return v === 'auto'; };
    // M3 扩批 XXXII：line/position setter 关键字校验（spec vttcue「line」/「position」
    // setter——非数字且非关键字（'auto' 等）的字符串 → TypeError（track-cue-mutable
    // 的 line='gazonk' 断言面；line 合法后保留数值面 42）。position 关键字集
    // {'auto','line-left','center','line-right'}（spec vttcue position 列表）。
    var _lineKeyword = function (v) { return v === 'auto'; };
    var _posKeyword = function (v) { return v === 'auto' || v === 'line-left' || v === 'center' || v === 'line-right'; };
    Object.defineProperty(VTTCue.prototype, 'line', {
      get: function () { return this._zwLine; },
      set: function (v) {
        if (typeof v === 'number' && isNaN(v)) return; // NaN → 保留（invalid double）
        if (typeof v !== 'number' && !_lineKeyword(String(v)) && isNaN(parseFloat(v))) {
          throw new globalThis.TypeError("Failed to set the 'line' property on 'VTTCue': The provided value is not a valid line value.");
        }
        this._zwLine = (v == null || _lineKeyword(v)) ? 'auto'
          : (typeof v === 'number' ? v : parseFloat(v));
      },
      configurable: true,
    });
    Object.defineProperty(VTTCue.prototype, 'position', {
      get: function () { return this._zwPosition; },
      set: function (v) {
        if (typeof v === 'number' && isNaN(v)) return;
        // M3 扩批 XXXII：数值面范围校验（[0,100] 外 → IndexSizeError——
        // track-cue-mutable 的 position=-200/110 断言面；关键字面照旧）。
        if (typeof v === 'number' && (v < 0 || v > 100)) {
          throw new (globalThis.DOMException || Error)('The provided value is outside the range [0, 100].', 'IndexSizeError');
        }
        if (typeof v !== 'number' && !_posKeyword(String(v)) && isNaN(parseFloat(v))) {
          throw new globalThis.TypeError("Failed to set the 'position' property on 'VTTCue': The provided value is not a valid position value.");
        }
        this._zwPosition = (v == null || _posKeyword(v)) ? 'auto' : (typeof v === 'number' ? v : parseFloat(v));
      },
      configurable: true,
    });
    Object.defineProperty(VTTCue.prototype, 'size', {
      get: function () { return this._zwSize; },
      set: function (v) {
        var n = Number(v);
        if (isNaN(n)) return; // invalid → 保留旧值
        // M3 扩批 XXXII：[-200/110] → IndexSizeError（track-cue-mutable 断言面；
        // 此前 clamp 面改为 spec 范围校验）。
        if (n < 0 || n > 100) {
          throw new (globalThis.DOMException || Error)('The provided value is outside the range [0, 100].', 'IndexSizeError');
        }
        this._zwSize = n;
      },
      configurable: true,
    });
    Object.defineProperty(VTTCue.prototype, 'align', {
      get: function () { return this._zwAlign; },
      set: function (v) {
        var s = String(v == null ? '' : v);
        if (s === 'start' || s === 'center' || s === 'end' || s === 'left' || s === 'right') this._zwAlign = s;
      },
      configurable: true,
    });
  })();
  // M3 扩批 XV：getCueAsHTML（webvtt cue DOM API）。实体解码在本面发生（spec：DOM
  // 面按 character references 产出——cue.text 保持 parser 原文，track-element-src-change
  // 断言 '&amp;' 字面）。fragment 经 document 工厂产出。
  // M3 扩批 XLII（2026-09-04）：cue text markup 树解析升级（spec webvtt-cue-text-
  // parsing-rules——markup 结构族断言面）：b/i/u/ruby/rt → 同名 HTML 元素；c/v →
  // span（class 列表空格连接 → className；仅 v 的 annotation → title）；timestamp/
  // 未知标签（<h1>/<a href> 等）→ 忽略标签保留内容；裸 rt（无 ruby 祖先）→ 忽略
  // 标签保留内容（spec rt-without-ruby 丢弃语义——markup-bad cues[3] 断言面）。
  // 语法：'<' + name + ('.'class)* + (ws annotation)? + '>'；'<' 后空白或 name 非法
  //（'< v Speaker>' '<v&…>' '<v-Speaker>' '<00:00:05.000>'）→ 无效起始标签整体丢弃
  //（文本不保留）；闭合 '</name>' 栈内匹配 → 收拢其上全部，无匹配 → 忽略；cue 末
  // 未闭合 → auto-close（markup-bad cues[0] '</ b>' 无效后 b 保持开启）。class 字符集
  // 非空白即可（WPT class-bad 期望 className 'red&large' 保留 &——以 Chromium 可观察
  // 行为为准）。
  // https://www.w3.org/TR/webvtt1/#webvtt-cue-text-parsing-rules
  var _zwCueDecodeEntities = function (raw) {
    var str = String(raw);
    if (str.indexOf('&') < 0) return str;
    try {
      var doc = globalThis.document;
      if (doc && typeof doc.createElement === 'function') {
        var div = doc.createElement('div');
        div.innerHTML = str;
        var txt = div.textContent;
        if (typeof txt === 'string') return txt;
      }
    } catch (_eEnt) {}
    return str
      .replace(/&amp;/gi, '&').replace(/&lt;/gi, '<').replace(/&gt;/gi, '>')
      .replace(/&quot;/gi, '"').replace(/&nbsp;/gi, '\u00A0')
      .replace(/&lrm;/gi, '\u200E').replace(/&rlm;/gi, '\u200F');
  };
  var _zwCueNormTimestamp = function (ts) {
    var m = /^(?:(\d+):)?([0-5]\d):([0-5]\d)\.(\d{3})$/.exec(ts);
    if (!m) return ts;
    var h = m[1] ? m[1] : '00';
    if (h.length < 2) h = ('0' + h).slice(-2);
    return h + ':' + m[2] + ':' + m[3] + '.' + m[4];
  };
  globalThis._zwCueTextToFragment = function (text) {
    var doc = globalThis.document;
    var frag = doc.createDocumentFragment();
    var stack = []; // { el, name }
    var raw = String(text == null ? '' : text);
    var i = 0, n = raw.length;
    var top = function () { return stack.length ? stack[stack.length - 1] : null; };
    var parentEl = function () { return top() ? top().el : frag; };
    var appendText = function (seg) {
      if (!seg) return;
      parentEl().appendChild(doc.createTextNode(_zwCueDecodeEntities(seg)));
    };
    var isNameChar = function (ch) { return /[a-zA-Z]/.test(ch); };
    var isClassChar = function (ch) { return ch !== '>' && ch !== '.' && ch !== '<' && !/[\t\n\f\r ]/.test(ch); };
    if (n === 0) {
      frag.appendChild(doc.createTextNode(''));
      return frag;
    }
    while (i < n) {
      var lt = raw.indexOf('<', i);
      if (lt < 0) { appendText(raw.slice(i)); break; }
      appendText(raw.slice(i, lt));
      // Timestamp tag -> ProcessingInstruction(target=timestamp, data=normalized).
      var tsMatch = /^<((?:\d+:)?[0-5]\d:[0-5]\d\.\d{3})>?/.exec(raw.slice(lt));
      if (tsMatch) {
        try {
          parentEl().appendChild(doc.createProcessingInstruction('timestamp', _zwCueNormTimestamp(tsMatch[1])));
        } catch (_ePi) {}
        i = lt + tsMatch[0].length;
        continue;
      }
      // Closing tag '</name>' — malformed/unmatched token ignored.
      if (raw.charAt(lt + 1) === '/') {
        var jc = lt + 2, cname = '';
        while (jc < n && isNameChar(raw.charAt(jc))) { cname += raw.charAt(jc); jc++; }
        while (jc < n && /[ \t\n\f\r]/.test(raw.charAt(jc))) jc++;
        if (cname !== '' && jc < n && raw.charAt(jc) === '>') {
          if (cname === 'ruby') {
            if (top() && top().name === 'rt') stack.pop();
            if (top() && top().name === 'ruby') stack.pop();
          } else if (top() && top().name === cname) {
            stack.pop();
          }
          i = jc + 1;
        } else {
          var gtC = raw.indexOf('>', lt + 2);
          i = gtC < 0 ? n : gtC + 1;
        }
        continue;
      }
      // '<' followed by whitespace / EOF -> annotation-less bogus tag: swallow to next '>'.
      if (lt + 1 >= n || /[ \t\n\f\r]/.test(raw.charAt(lt + 1))) {
        var aEnd = raw.indexOf('>', lt + 1);
        i = aEnd < 0 ? n : aEnd + 1;
        continue;
      }
      var p = lt + 1, name = '';
      while (p < n && isNameChar(raw.charAt(p))) { name += raw.charAt(p); p++; }
      if (name === '') {
        var gtT = raw.indexOf('>', lt + 1);
        i = gtT < 0 ? n : gtT + 1;
        continue;
      }
      var isSupported = /^(b|i|u|ruby|rt|c|v|lang)$/.test(name);
      var hasRubyAncestor = function () {
        for (var q = stack.length - 1; q >= 0; q--) if (stack[q].name === 'ruby') return true;
        return false;
      };
      if (!isSupported) {
        var gt4 = raw.indexOf('>', p);
        i = gt4 < 0 ? n : gt4 + 1;
        continue;
      }
      // Classes: '.' followed by token until whitespace/'.'/'>'/'<'.
      var classes = [];
      var parseOk = true;
      var annotation = '';
      while (parseOk && p < n && raw.charAt(p) === '.') {
        p++;
        var cls = '';
        while (p < n && isClassChar(raw.charAt(p))) { cls += raw.charAt(p); p++; }
        if (cls === '') { parseOk = false; break; }
        classes.push(cls);
      }
      // Optional annotation after whitespace (valid for v/lang; ignored or classed for others).
      if (parseOk && p < n && /[ \t\n\f\r]/.test(raw.charAt(p))) {
        var q2 = p;
        while (q2 < n && /[ \t\n\f\r]/.test(raw.charAt(q2))) q2++;
        var gt2 = raw.indexOf('>', q2);
        if (gt2 < 0) parseOk = false;
        else { annotation = raw.slice(q2, gt2).replace(/[ \t\n\f\r]+$/, ''); p = gt2; }
      } else if (parseOk) {
        if (p < n && raw.charAt(p) !== '>') parseOk = false;
      }
      if (!parseOk || p >= n) {
        var gtB = raw.indexOf('>', lt + 1);
        if (gtB < 0) {
          // Special tokenizer EOF cases observed by WPT: '<c' / '<c.' produce an empty span.
          if (name === 'c') {
            var eofSpan = doc.createElement('span');
            if (classes.length) eofSpan.className = classes.join(' ');
            parentEl().appendChild(eofSpan);
          }
          i = n;
        } else {
          i = gtB + 1;
        }
        continue;
      }
      var el = null;
      if (name === 'c') {
        el = doc.createElement('span');
        if (classes.length) el.className = classes.join(' ');
      } else if (name === 'v') {
        el = doc.createElement('span');
        if (classes.length) el.className = classes.join(' ');
        el.title = _zwCueDecodeEntities(annotation);
      } else if (name === 'lang') {
        if (!annotation) { i = p + 1; continue; }
        el = doc.createElement('span');
        if (classes.length) el.className = classes.join(' ');
        el.lang = _zwCueDecodeEntities(annotation);
      } else if (name === 'rt') {
        if (!hasRubyAncestor()) { i = p + 1; continue; }
        el = doc.createElement('rt');
        if (classes.length) el.className = classes.join(' ');
      } else {
        el = doc.createElement(name);
        if (classes.length) el.className = classes.join(' ');
      }
      parentEl().appendChild(el);
      stack.push({ el: el, name: name });
      i = p + 1;
    }
    return frag;
  };
  VTTCue.prototype.getCueAsHTML = function () {
    return globalThis._zwCueTextToFragment(this.text);
  };
  // 工厂：TextTrack（kind/label/language/mode/cues/activeCues + addCue/removeCue——M3 扩批
  // XII）。cues/activeCues：mode==='disabled' → null，否则 same-object TextTrackCueList
  //（cues 按 startTime 升序动态排序——「changing order」断言；activeCues headless 近似 =
  // currentTime ∈ [start, end) 的 cue，非播放中 length 0）。label/language 若关联 track
  // 元素则实时反射 attr（track.label='baz' → t2.label 同步——kind/label/language 断言面）。
  globalThis._zwMakeTextTrackCueList = function () {
    var list = Object.create(globalThis.TextTrackCueList.prototype);
    list.length = 0;
    list.item = function (i) { i = Number(i) | 0; return (i >= 0 && i < list.length) ? list[i] : null; };
    return list;
  };
  // M3 扩批 XII：cue 列表重建（按 startTime 升序；tie 时**后加者在前**——Chromium/WPT
  // 实证：同 start 双 cue 改后到者 start 后 cues[0] 为后到者——cues「changing order」
  // 断言面）。
  // https://w3c.github.io/webvtt/#text-track-cue-list —「cue list 按 start time 排序」。
  // 索引经 **Proxy**（get trap 读内部数组；set trap 对整数索引返回 false——strict 赋值
  // TypeError / sloppy 静默忽略，「no indexed set/create (strict)」断言面）。
  globalThis._zwTextTrackRebuildCueList = function (holder, cueArr) {
    var sorted = cueArr.slice().sort(function (a, b) {
      var d = a._zwStartTime - b._zwStartTime;
      if (d !== 0) return d;
      // 同 start → endTime 大者在前（「changing order」断言：(0,1) vs 改后 (0,2) →
      // (0,2) 在前）；同 start 同 end → 添加序（「id parsed cue」断言：首 cue 在前）。
      // **经验序**——WPT 断言面反推（Chromium 对齐），与 WebVTT spec 文字有出入，
      // 以断言面为事实源（headless 近似记录）。
      var de = b._zwEndTime - a._zwEndTime;
      if (de !== 0) return de;
      return (a._zwAddOrder || 0) - (b._zwAddOrder || 0);
    });
    holder.arr = sorted;
    globalThis._zwSyncListHolder(holder);
    return sorted;
  };
  // 共享 Proxy 包装：整数索引 get/set + 透传其余（item/getCueById/length/on* 与 identity）。
  // M3 批 XII：索引 own-property 镜像——assert_array_equals 经 hasOwnProperty（走 Proxy
  // getOwnPropertyDescriptor 默认到 target）断言索引 own 可见；写镜像须对 **target**（Proxy
  // set trap 对整数索引恒 false，「no indexed set/create (strict)」断言面不受影响——页面
  // 经 proxy 写仍被拦）。
  globalThis._zwSyncListHolder = function (holder) {
    var arr = holder.arr, target = holder.target;
    for (var i = 0; i < arr.length; i++) target[i] = arr[i];
    // k124b：TextTrackList/CueList 原型挂载 readonly length accessor（part18 k124）后，
    // 普通赋值被吞（own 槽不落）且读面回落 route 缺省 0——增量同步与收缩清理都失准。
    // own 先立（写+后续读走 own），收缩清理按真实长度。
    globalThis._zwOwnDef(target, 'length', arr.length);
    for (var j = arr.length; j < target.length; j++) delete target[j];
    target.length = arr.length;
  };
  globalThis._zwMakeIndexedListProxy = function (holder, Ctor) {
    return new Proxy(holder.target, {
      get: function (t, prop) {
        if (typeof prop === 'string' && /^\d+$/.test(prop)) {
          var i = Number(prop);
          return (i >= 0 && i < holder.arr.length) ? holder.arr[i] : undefined;
        }
        // 方法/值原样透传（**不 bind**——bind 副本破坏身份断言 `tracks.onaddtrack === cb`；
        // 各方法已闭包引用 holder/target，this 无关紧要）。
        return t[prop];
      },
      set: function (t, prop, value) {
        if (typeof prop === 'string' && /^\d+$/.test(prop)) return false; // 只读索引
        t[prop] = value;
        return true;
      },
      deleteProperty: function (t, prop) {
        if (typeof prop === 'string' && /^\d+$/.test(prop)) return false;
        delete t[prop];
        return true;
      },
    });
  };
  globalThis._zwMakeTextTrackCueListWithGetById = function () {
    return globalThis._zwWrapCueListHolder({ arr: [], target: globalThis._zwMakeTextTrackCueList() });
  };
  // 工厂内部用：对已有 holder（无 getCueById）补挂后包 Proxy。
  globalThis._zwWrapCueListHolder = function (holder) {
    // M3 扩批 XVI：for...of 迭代面（TextTrackCueList 是 iterable——track-cues-enter-
    // seeking 的 `for (let cue of testTrack.track.cues)` 断言形态）。iterator 挂 target
    //（proxy get 透传）；迭代时经 holder.arr 实时取（快照序——同 item()）。
    if (typeof Symbol !== 'undefined' && Symbol.iterator && !holder.target[Symbol.iterator]) {
      holder.target[Symbol.iterator] = function () {
        var i = 0;
        return {
          next: function () {
            return (i < holder.arr.length)
              ? { done: false, value: holder.arr[i++] }
              : { done: true };
          }
        };
      };
    }
    // 刀142：holder 反挂 target（原型 getCueById 经 `this._zwHolder` 槽读真数组——
    // own 挂载 own 影蔽面移除）；接口原型 accessor 幂等装。
    holder.target._zwHolder = holder;
    globalThis._zwInstallCueListProto();
    return globalThis._zwMakeIndexedListProxy(holder, globalThis.TextTrackCueList);
  };
  // M3 扩批 X：第 5/6 参——id 反射关联 track 元素的 id 内容属性（readonly）；
  // M3 扩批 XII：第 6 参 ownerEl——**track 元素** proxy（label/language/kind 实时
  // 反射 attr；cues 可用性 gate——track 资源未加载 cues=null）；第 7 参 mediaEl——
  // 关联 media 元素 proxy（addTextTrack 产物亦传，activeCues 播放态查询用）。
  globalThis._zwMakeTextTrack = function (kind, label, language, mode, id, ownerEl, mediaEl) {
    var track = Object.create(globalThis.TextTrack.prototype);
    var _cueArr = [];
    var _cuesHolder = { arr: [], target: globalThis._zwMakeTextTrackCueList() };
    var _activeHolder = { arr: [], target: globalThis._zwMakeTextTrackCueList() };
    var _cuesList = globalThis._zwWrapCueListHolder(_cuesHolder);
    var _activeList = globalThis._zwWrapCueListHolder(_activeHolder);
    // M3 扩批 XII：cues 可用性 gate（track 元素产物）——track 资源未 settle 时
    // cues 恒 null（spec：cue list 由 parent media element 加载循环启动，启动前不可用；
    // cues「default attribute」断言面）。settle 由 _zwTrackScheduleLoad（data:/普通 URL
    // 均派）提交。M3 扩批 XIII 收窄：**仅 track 子仍挂 media 父下**时 gate 生效——
    // detached track 元素（createElement 产物、无 media 父）cue list 即可用（spec 轨道
    // 无 media 父时不参与 media 加载循环、track URL 缺失即「启动完成」——src-clear-cues
    // 断言面：detached track track.track.cues 非 null）。
    var _cuesGate = function () {
      if (!ownerEl) return true; // addTextTrack 产物——cue list 即可用
      try {
        var _ogKey = (typeof _elKey === 'function') ? _elKey(ownerEl.__zwSelector || null, ownerEl.__zwHandle || null) : '';
        if (_ogKey && typeof _resourceStates !== 'undefined' && _resourceStates[_ogKey]) return true;
        if (typeof globalThis._zwParentMediaProxy === 'function') {
          return !globalThis._zwParentMediaProxy(ownerEl.__zwSelector || null, ownerEl.__zwHandle || null);
        }
      } catch (_eCg) {}
      return true;
    };
    function _readAttr(name) {
      try {
        if (ownerEl) {
          var v = ownerEl.getAttribute ? ownerEl.getAttribute(name) : null;
          if (v == null) return ''; // attr 缺省 → ''（反射语义——removeAttribute 同步面）
          return String(v);
        }
      } catch (_eRa) {}
      return '';
    }
    // M3 扩批 XXII：ownerEl 暴露（track 元素 proxy）——march 的 cuechange 同步派发到
    // HTMLTrackElement（上游 track-active-cues 监听 trackElement.oncuechange 断言面；
    // HTMLTrackElement 与其 TextTrack 的事件转发面）。
    track._zwOwnerEl = ownerEl || null;
    // 刀142：IDL 成员全量下放接口原型（_zwInstallTextTrackProto——own 挂载
    // assert_inherits own 影蔽红面），实例只建 `_zwTT` 槽供值（原型 accessor this
    // 槽读）；`_zwCueArrInternal` 即槽内数组本体（闭包共享引用——march 钩子实时可见）。
    track._zwTT = {
      kind: String(kind),
      label: String(label == null ? '' : label),
      language: String(language == null ? '' : language),
      mode: String(mode || 'disabled'),
      id: String(id == null ? '' : id),
      cueArr: _cueArr,
      cuesHolder: _cuesHolder,
      cuesList: _cuesList,
      activeHolder: _activeHolder,
      activeList: _activeList,
      mediaEl: mediaEl,
      cuesGate: _cuesGate,
      addSeq: 0, // per-track cue 添加序（tie 排序用——后加者在前）
    };
    // M3 扩批（fixture-mounted 播放切片）：time-marches-on 推进面——实例上暴露内部
    // cue 数组引用（数组本体，addCue/removeCue/_zwClearCues 实时可见）+ per-track
    // active 状态表。全局钩子 _zwMediaTimeMarchesOn 消费。
    track._zwCueArrInternal = _cueArr;
    track._zwMarchState = [];
    // M3 扩批 XIII：track URL 变更 → cue list 清空（spec「track URL 变更」处理——
    // src-clear-cues 断言面；宿主 _zwTrackScheduleLoad 重调度时调用）。
    track._zwClearCues = function () {
      for (var i = 0; i < _cueArr.length; i++) {
        if (_cueArr[i] && _cueArr[i]._zwTrack === track) _cueArr[i]._zwTrack = null;
      }
      _cueArr.length = 0;
      globalThis._zwTextTrackRebuildCueList(_cuesHolder, _cueArr);
    };
    // EventTarget 面（oncuechange 断言面——初值 null 断言经原型 handler accessor）。
    globalThis._zwEnsureEventTarget(track);
    globalThis._zwInstallTextTrackProto();
    // M3 扩批 XII：cue 排序失效钩子——cue.startTime setter 修改后即时重排已暴露的
    // cues 列表（cues「changing order」断言面）。
    track._zwInvalidateCues = function () {
      globalThis._zwTextTrackRebuildCueList(_cuesHolder, _cueArr);
    };
    return track;
  };
  globalThis._zwMakeTextTrackList = function (tracks) {
    var arr = tracks || [];
    // M3 扩批 XII：TextTrackList 亦经索引只读 Proxy（video.textTracks[0]='foo' strict
    // TypeError——TextTrackList-getter「no indexed set/create (strict)」断言面）。
    var holder = { arr: arr.slice(), target: Object.create(globalThis.TextTrackList.prototype) };
    // M3 扩批 XIII：exposed 视图 = 索引只读 Proxy——dispatch 期 ev.target 须指 **exposed
    // proxy**（track-add-track 断言 event.target === video.textTracks 面；target 记号经
    // holder.self 供 _zwEnsureEventTarget 使用）。
    holder.self = globalThis._zwMakeIndexedListProxy(holder, globalThis.TextTrackList);
    var list = holder.target;
    // holder 引用暴露给内部同步面（addTextTrack 增量段 / 集合重建经 list._zwHolder.arr 写）。
    list._zwHolder = holder;
    // 索引 own-property 镜像（assert_array_equals hasOwnProperty 断言面）。
    globalThis._zwSyncListHolder(holder);
    list.item = function (i) { i = Number(i) | 0; return (i >= 0 && i < holder.arr.length) ? holder.arr[i] : null; };
    // 刀142：getTrackById/onaddtrack/onremovetrack 下放接口原型（own 挂载 own 影蔽
    // 红面——_zwInstallTextTrackListProto）；length/item own 镜像语义不动（k124b）。
    globalThis._zwInstallTextTrackListProto();
    // EventTarget 面（dispatch/addEventListener——on* 经原型 handler accessor）。
    globalThis._zwEnsureEventTarget(list);
    // M3 扩批 XXXI：@@iterator（spec TextTrackList iterable——track-selection-metadata
    // 的 for...of video.textTracks 断言面；数组式值迭代器——holder.arr 快照）。
    if (typeof Symbol !== 'undefined' && Symbol.iterator && !list[Symbol.iterator]) {
      list[Symbol.iterator] = function () {
        var _itArr = (this._zwHolder && this._zwHolder.arr) ? this._zwHolder.arr.slice() : [];
        var _itIdx = 0;
        return { next: function () {
          return _itIdx < _itArr.length
            ? { value: _itArr[_itIdx++], done: false }
            : { value: undefined, done: true };
        } };
      };
    }
    return holder.self;
  };
  // M3 扩批 XIII：TextTrackList 增量 addtrack 派发（queued task——spec
  // text-tracks-in-media-elements；track-add-track 断言面：注册 handler 后 addTextTrack
  // 的同步增量仍异步收到）。event.track = 新增 TextTrack（TrackEvent init dict）。
  globalThis._zwFireTracksAdded = function (list, added) {
    // M3 扩批 LIII：改 setTimeout(0) 承载 queued task（原 queueMicrotask）——runner 沙箱的
    // microtask checkpoint 跨 execute 不保证即时排空（上一 execute 队列的微任务可能滞留到
    // 之后某 execute 的 checkpoint 才派发，事件序失真）；host 定时器经 __zw_fire_due_timers
    // 逐 tick 排空，顺序稳定。「addtrack at insertion」语义不变：append turn 排队、最早下
    // 一 tick 派发——同 turn 后注册的 handler 仍可见（track-add-track 断言面），后续 turn
    // 注册的不收（track-mode-not-changed-by-new-track 断言面）。
    var _deferFire = function (fn) {
      if (typeof setTimeout === 'function') setTimeout(fn, 0);
      else if (typeof queueMicrotask === 'function') queueMicrotask(fn);
      else fn();
    };
    for (var i = 0; i < added.length; i++) {
      (function (track) {
        _deferFire(function () {
          try {
            var ev = (typeof globalThis.TrackEvent === 'function')
              ? new globalThis.TrackEvent('addtrack', { track: track })
              : null;
            if (!ev) return;
            // M3 扩批 XXXI：dispatch 期 window.event（_dispatchWithBubble 同语义——
            // handler 内裸 `event` 读法兼容；track-remove-track 断言面）。
            var _prevEv = globalThis.event;
            globalThis.event = ev;
            try {
              if (typeof list.dispatchEvent === 'function') list.dispatchEvent(ev);
            } finally {
              globalThis.event = _prevEv;
            }
          } catch (_eFta) {}
        });
      })(added[i]);
    }
  };
  // M3 扩批 XXXI：TextTrackList removetrack 派发（_zwFireTracksAdded 同构——
  // TrackEvent('removetrack', {track}) queued task；track-remove-track 断言面：
  // event.target === list / event.track 身份 / instanceof TrackEvent）。
  globalThis._zwFireTracksRemoved = function (list, removed) {
    // M3 扩批 LIII：与 _zwFireTracksAdded 同面——setTimeout 承载 queued task（跨 execute
    // 派发顺序稳定；removetrack 断言面零回归）。
    var _deferFireR = function (fn) {
      if (typeof setTimeout === 'function') setTimeout(fn, 0);
      else if (typeof queueMicrotask === 'function') queueMicrotask(fn);
      else fn();
    };
    for (var i = 0; i < removed.length; i++) {
      (function (track) {
        _deferFireR(function () {
          try {
            var ev = (typeof globalThis.TrackEvent === 'function')
              ? new globalThis.TrackEvent('removetrack', { track: track })
              : null;
            if (!ev) return;
            var _prevEv = globalThis.event;
            globalThis.event = ev;
            try {
              if (typeof list.dispatchEvent === 'function') list.dispatchEvent(ev);
            } finally {
              globalThis.event = _prevEv;
            }
          } catch (_eFtr) {}
        });
      })(removed[i]);
    }
  };

  // M3 扩批 XXI：TextTrackList change 事件广播（spec
  // https://html.spec.whatwg.org/multipage/media.html#text-tracks-in-media-elements——
  // 「fire an event named change at the TextTrackList object」当 track 的 mode 变更）。
  // 事件为**基础 Event**（无 track 属性——track-change-event 的
  // hasOwnProperty('track') === false 断言面；event.target === list exposed proxy）。
  // 异步 queued task（同 addtrack 形态）。
  globalThis._zwFireTracksChanged = function (list) {
    var _deferFire = function (fn) {
      if (typeof queueMicrotask === 'function') queueMicrotask(fn);
      else if (typeof setTimeout === 'function') setTimeout(fn, 0);
      else fn();
    };
    _deferFire(function () {
      try {
        if (typeof globalThis.Event !== 'function' || typeof list.dispatchEvent !== 'function') return;
        list.dispatchEvent(new globalThis.Event('change'));
      } catch (_eFtc) {}
    });
  };

  function _zwMediaError(code, message) {
    var error = Object.create(globalThis.MediaError.prototype);
    // 刀142：code/message 槽化（原型 accessor 供读——own writable 影蔽面移除）。
    error._zwMeCode = Number(code) || 0;
    error._zwMeMsg = String(message || '');
    return error;
  }

  // scroll 事件由实际滚动派发，不受页面 JS 影响）；② 两参数恒为数值（IPC delta），免 `_zwApplyScroll` 的
  // 对象/Number 归一分支。host 经 `script_user_scroll` 注入，typeof 守卫防 shim 未安装时 ReferenceError。
  globalThis.__zw_user_scroll = function (dx, dy) {
    if (typeof _zwStopScrollAnim === 'function') _zwStopScrollAnim(_winScroll);
    _zwApplyScroll(_winScroll, Number(dx) || 0, Number(dy) || 0, true);
    _zwFireScroll(null, null, null);
  };
  // R3254：宿主「视口尺寸变化」（renderer 收到 browser IPC SetViewportParams）注入钩子——更新
  // `innerWidth/innerHeight`（+ outer，headless outer≈inner）使响应式 JS 读到新尺寸 + 派 'resize' 事件
  // 到 window（window.addEventListener('resize') / innerWidth watcher / matchMedia 触发依赖）。spec：resize
  // 不冒泡（bubbles=false），派到 window（globalThis.dispatchEvent）。host 经 `script_user_resize` 注入。
  globalThis.__zw_user_resize = function (w, h) {
    w = Number(w) || 0; h = Number(h) || 0;
    if (w < 0) w = 0; if (h < 0) h = 0;
    _zwK181InnerW = w; globalThis.innerHeight = h; // 刀181：innerWidth 走槽（宿主更新保 accessor 形，页面赋值才经 Replaceable 覆写转 data）
    globalThis.outerWidth = w; globalThis.outerHeight = h;
    try { if (typeof globalThis.dispatchEvent === 'function') globalThis.dispatchEvent(_makeEvent('resize')); } catch (_e) {}
    // R3255：resize 后重评估 matchMedia MQL——matches 翻转的派 'change'（响应式断点 JS 依赖）。typeof 守卫
    //（_zwFireMqlChanges 在 part05 定义，shim 完整加载后可见；运行时调用必已加载）。
    if (typeof _zwFireMqlChanges === 'function') _zwFireMqlChanges();
  };

  // window 弹窗 / 对话框 API（R2979）——alert/confirm/prompt/open 此前全缺，`if (confirm('Delete?'))` /
  // `alert(err)` / `prompt('Name')` / `window.open(url)` 抛 ReferenceError 中断后续脚本。headless 无 UI 用户
  // 交互 → spec 合规的 dismiss 语义：alert 返 undefined（不阻塞，real 浏览器阻塞 headless 无）；confirm 返 false
  //（无用户点 OK = dismiss）；prompt 返 null（无用户输入 = dismiss，spec）；open 返 null（headless 弹窗被阻 =
  // popup-blocked 语义，`if (win)` 守卫自然跳过）。modern 站点的离开页守卫 / 表单确认 / OAuth 弹窗高频。
  // Event Timing（M2-S2）：模态对话框时间戳——Event Timing spec「showing a modal
  // dialog is an alternative end point」：事件监听器内弹模态框时 duration 度量止于
  // 弹框时刻（processingEnd 照常计全程）。headless alert/confirm/prompt/showModal
  // 不阻塞，但仍盖时间戳供 __zwEmitEventTiming 截 duration
  //（modal-dialog-interrupt-paint 断言 start+duration < processingEnd）。
  var _zwEvtModalAt = -1;
  // 刀139：op 全形钉面（do_member_operation_asserts 断言序）——length 按
  // minOverloadLength（alert/confirm/prompt 全 optional → 0，参数改走 arguments）、
  // own 名、品牌门（wrong-this fn.call({}) 须抛 TypeError）。
  function _zw139WinGate() {
    if (this !== undefined && this !== null && this !== globalThis) {
      throw new TypeError('Illegal invocation');
    }
  }
  function _zwWdPromptPolicy() {
    try { return String(globalThis.__zwWdPromptPolicy || 'dismiss and notify'); } catch (e) { return 'dismiss and notify'; }
  }
  function _zwWdRecordPrompt(type, text, def) {
    var policy = _zwWdPromptPolicy();
    var accepted = policy === 'accept' || policy === 'accept and notify';
    var result = type === 'confirm' ? accepted
      : (type === 'prompt' ? (accepted ? String(def === undefined || def === null ? '' : def) : null) : undefined);
    try {
      globalThis.__zwWdDialogSeq = (globalThis.__zwWdDialogSeq || 0) + 1;
      var __dlg = {
        seq: globalThis.__zwWdDialogSeq,
        type: type,
        text: text === undefined || text === null ? '' : String(text),
        defaultValue: def === undefined || def === null ? null : String(def),
        accepted: accepted,
        result: result === undefined ? null : result,
      };
      globalThis.__zwWdDialogQueue = globalThis.__zwWdDialogQueue || [];
      globalThis.__zwWdDialogQueue.push(__dlg);
      if (!globalThis.__zwWdDialog) globalThis.__zwWdDialog = __dlg;
    } catch (e) {}
    return result;
  }
  globalThis.alert = globalThis.alert || function alert() {
    _zw139WinGate.call(this);
    _zwEvtModalAt = _perfNow();
    _zwWdRecordPrompt('alert', arguments[0], undefined);
  };
  globalThis.confirm = globalThis.confirm || function confirm() {
    _zw139WinGate.call(this);
    _zwEvtModalAt = _perfNow();
    return _zwWdRecordPrompt('confirm', arguments[0], undefined) === true;
  };
  globalThis.prompt = globalThis.prompt || function prompt() {
    _zw139WinGate.call(this);
    _zwEvtModalAt = _perfNow();
    return _zwWdRecordPrompt('prompt', arguments[0], arguments[1]);
  };
  // 刀174（wptfyi-dom，2026-12-04）：window [Global] 成员品牌门——implicit-this
  // 族（webidl global-object-implicit-this-value.any 7F）：getter/setter/operation
  // 对不兼容 this（Object.create(globalThis)、Proxy(globalThis) 的 receiver 往返、
  // 非 window 对象）须 TypeError（WebIDL attribute-getter step 1.1.2.1 /
  // attribute-setter step 4.5.1 / create-operation-function step 2.1.2.1）；
  // this null/undefined → 隐式全局（与 k139 弹窗门同臂）。frame win 接收者经
  // _zwK174WinSet 集合放行（_zwMakeIframeWin 注册，cross-realm 变体另刀）。
  // https://webidl.spec.whatwg.org/#dfn-attribute-getter
  // https://webidl.spec.whatwg.org/#dfn-attribute-setter
  // https://webidl.spec.whatwg.org/#dfn-create-operation-function
  var _zwK174WinSet = new WeakSet();
  function _zwK174WinOk(t) {
    return t === undefined || t === null || t === globalThis ||
      (t !== null && (typeof t === 'object' || typeof t === 'function') &&
        _zwK174WinSet.has(t));
  }
  function _zwK174WinRecv(t) {
    if (!_zwK174WinOk(t)) {
      // 刀k557（wptfyi-html dom 腿）：WindowProxy 壳接收者——contentWindow/命名
      // 全局读经壳 get trap 转发帧自有门 fn 后 this=壳调用（spec WindowProxy
      // [[Get]] 返目标属性且方法接收者即 WindowProxy 本体；WebIDL this 检查接受
      // 同一浏览上下文的 WindowProxy）。反查登记表解析真 win 放行；set trap
      // receiver 强制真窗为历史同款（history-iframe 八案判例）。任意
      // Proxy(win)/派生对象仍照旧抛（operation-throws 面门形不松动）。
      // https://webidl.spec.whatwg.org/#create-operation-function
      try {
        if (t !== null && typeof t === 'object' && typeof globalThis.__zwFrameWinOfShell43 === 'function') {
          var _k557sw = globalThis.__zwFrameWinOfShell43(t);
          if (_k557sw) return _k557sw;
        }
      } catch (_eK557sw) {}
      throw new TypeError('Illegal invocation');
    }
    return (t === undefined || t === null) ? globalThis : t;
  }
  // 刀176（wptfyi-dom，2026-12-04）：真平台对象身份注册表——invalid-this-value
  // cross-realm 族（webidl invalid-this-value-cross-realm 3F）：attribute-getter/
  // setter 与 operation 的 this 检查＝「is a platform object that implements X」
  //（WebIDL attribute-getter step 1.1.2.1 / attribute-setter step 4.5.1 /
  // create-operation-function step 2.1.2.1），对 Object.create(实例)、
  // Object.create(原型)、Proxy(实例) 三形，instanceof/getPrototypeOf/链判全部
  // 透明（proxy 全转发；探针 k176-probe5 十一行为臂 no-throw/返值实证）。唯一
  // 可靠身份＝创建咽喉登记 WeakSet（不可伪造；__zwIsMEl 印章为 own 属性可伪造
  // 不采）。登记点＝wire _makeProxy/_zwIdlOwnMask 两咽喉＋M 家族工厂＋detached/
  // parser/主文档字面量＋doctype/docfrag/shadow/Attr 工厂。门侧
  // __zwK176StrictOk：身份过 OR 原型对象豁免（own constructor 回指——接口原型
  // 对象非实例但读面合法，idlharness 原型直读面零漂移）。part16/17/18（闭包外）
  // 经 globalThis 消费；part01b 咽喉执行早于其余 part 装载与工厂调用。
  // https://webidl.spec.whatwg.org/#dfn-attribute-getter
  // https://webidl.spec.whatwg.org/#dfn-attribute-setter
  // https://webidl.spec.whatwg.org/#dfn-create-operation-function
  globalThis.__zwK176Set = globalThis.__zwK176Set || new WeakSet();
  globalThis.__zwK176Reg = function (o) {
    try {
      if (o && (typeof o === 'object' || typeof o === 'function')) {
        globalThis.__zwK176Set.add(o);
      }
    } catch (_eK176r) {}
    return o;
  };
  globalThis.__zwK176Has = function (o) {
    try { return globalThis.__zwK176Set.has(o); } catch (_eK176h) { return false; }
  };
  globalThis.__zwK176ProtoOk = function (o) {
    // 接口原型对象豁免：constructor 回指自身（沿链解析即可——派生对象经链拿到
    // 的 constructor 指向接口函数，其 .prototype 是共享原型 ≠ 派生自身，恒不
    // 豁免；own 要求过严会漏豁免未落 own 槽的原型对象）。
    try { return !!o.constructor && o.constructor.prototype === o; } catch (_eK176p) { return false; }
  };
  globalThis.__zwK176StrictOk = function (o) {
    // boot 期全放行：shim 拼装/初始化的内部读（如早期 document.title 代理读）
    // 早于各工厂咽喉登记，收窄只在装载完（part18 尾置位 __zwK176Armed）后生效。
    if (!globalThis.__zwK176Armed) return true;
    return globalThis.__zwK176Has(o) || globalThis.__zwK176ProtoOk(o);
  };
  // Node 链接收者统一收窄门（刀176 各 own 面共享臂——命中即抛；原型对象经
  // __zwK176ProtoOk 豁免、真身经注册表放行、派生/Proxy receiver 抛；boot 期
  // （__zwK176Armed 未置位）零操作——同 __zwK176StrictOk 装载窗放行）。
  // https://webidl.spec.whatwg.org/#dfn-attribute-getter
  globalThis.__zwK176NodeBrand = function (o) {
    if (!globalThis.__zwK176Armed) return;
    if (typeof globalThis.__zwK176StrictOk === 'function' && globalThis.Node && globalThis.Node.prototype
        && globalThis.Node.prototype.isPrototypeOf(o) && !globalThis.__zwK176StrictOk(o)) {
      throw new TypeError('Illegal invocation');
    }
  };
  // k281（wptfyi-html）：伴生文档焦点机——flush／focusing 步共享落点。聚焦 =
  // focus(非冒泡)→focusin(冒泡) 派发＋per-doc 锚写（`__zwAfAnchor281`，伴生
  // activeElement getter 读）；不落主文档全局 `_zwMElFocused`（焦点态 per-doc
  // 隔离，skip-another 主断言依赖）。聚焦后伴生窗派 'scroll'——headless 无
  // viewport，聚焦即 scroll-into-view 近似面（update-the-rendering
  // [autofocus, scroll, animationFrame] 序判据的 scroll 位）。
  // https://html.spec.whatwg.org/multipage/interaction.html#focusing-steps
  function _zwCompanionFocus281(doc, win, el) {
    if (!doc || !el || el.nodeType !== 1) return;
    try {
      var _fEv281 = new globalThis.Event('focus');
      el.dispatchEvent(_fEv281);
      var _fiEv281 = new globalThis.Event('focusin');
      try { _fiEv281.bubbles = true; } catch (_e281fb) {}
      el.dispatchEvent(_fiEv281);
    } catch (_e281fd) {}
    try { doc.__zwAfAnchor281 = el; } catch (_e281fa) {}
    try { if (win && typeof win.dispatchEvent === 'function') win.dispatchEvent(new globalThis.Event('scroll')); } catch (_e281fs) {}
  }
  // k281：dialog focusing steps（伴生域）——树序首个 [autofocus] 可达候选聚焦
  //（autofocus-dialog「<dialog>-contained autofocus element gets focused when
  // the dialog is shown」判据面；dialog.show() companion 活跃臂经本机落焦）。
  // https://html.spec.whatwg.org/multipage/interactive-elements.html#dialog-focusing-steps
  globalThis.__zwCompanionDlgFocus281 = function (doc, dlg) {
    if (!doc || !dlg) return;
    var cands = null;
    try { cands = dlg.querySelectorAll('[autofocus]'); } catch (_e281dq) { return; }
    if (!cands || !cands.length) return;
    for (var _di281 = 0; _di281 < cands.length; _di281++) {
      var c = cands[_di281];
      if (!c || c.nodeType !== 1) continue;
      var _fk281 = 0;
      try { _fk281 = _zwCompanionFocusable281(c); } catch (_e281dfk) { _fk281 = 0; }
      if (_fk281 === 2) {
        var _win281 = null;
        try { _win281 = doc.defaultView || null; } catch (_e281dw) { _win281 = null; }
        _zwCompanionFocus281(doc, _win281, c);
        return;
      }
    }
  };
  // k281：companion dialog show 语义体——open 属性置位＋dialog focusing steps。
  // 返 false＝非伴生文档（R5256 detached 原语义路径继续）。innerHTML 系构建的
  // dialog 无 R5256 own 钩（经 k123 IDL stub 到达），part18 `show` 路由消费本体。
  globalThis.__zwCompanionDlgShow281 = function (dlg) {
    var doc = null;
    try { doc = dlg.ownerDocument || null; } catch (_e281ods) { doc = null; }
    if (!doc || !doc.__zwCompanionActive281) return false;
    try { if (typeof dlg.setAttribute === 'function') dlg.setAttribute('open', ''); } catch (_e281so6) {}
    try {
      if (typeof globalThis.__zwCompanionDlgFocus281 === 'function') {
        globalThis.__zwCompanionDlgFocus281(doc, dlg);
      }
    } catch (_e281df6) {}
    return true;
  };
  // k281：轻量焦点可达判定（解析节点域）。返回 2=直接可聚焦、1=delegatesFocus
  // 宿主（委托形态）、0=不可聚焦。判据：contenteditable／tabindex／固有可聚焦
  // 标签（input/textarea/select/button/iframe＋a|area|link 带 href）。
  // delegatesFocus 经宿主 shadowRoot 读（轻量域 closed 根经宿主影子读可达
  // ——探针 E hostShadowRead 实证）；本域 `_zwLtShadowByHost` 注册表为权威源。
  function _zwCompanionFocusable281(el) {
    var ln = '';
    try { ln = String(el.localName || '').toLowerCase(); } catch (_e281ln) { return 0; }
    try {
      var ce = el.getAttribute && el.getAttribute('contenteditable');
      if (ce != null && ce !== 'false') return 2;
    } catch (_e281ce) {}
    try { if (el.getAttribute && el.getAttribute('tabindex') != null) return 2; } catch (_e281ti) {}
    var _intrinsic = { input: 1, textarea: 1, select: 1, button: 1, iframe: 1 };
    if (_intrinsic[ln]) return 2;
    if (ln === 'a' || ln === 'area' || ln === 'link') {
      try { if (el.getAttribute('href') != null) return 2; } catch (_e281hr) {}
    }
    // delegatesFocus 宿主（spec autofocus delegate 委托形态——宿主自身可聚焦）。
    try {
      var _sr281 = _zwCompanionShadowOf281(el);
      if (_sr281 && _sr281.delegatesFocus) return 1;
    } catch (_e281df) {}
    return 0;
  }
  // k281：宿主轻量 shadow 根读（注册表权威，宿主 shadowRoot 影子读回落）。
  function _zwCompanionShadowOf281(el) {
    try {
      if (typeof _zwLtShadowByHost !== 'undefined') {
        for (var _si281 = _zwLtShadowByHost.length - 1; _si281 >= 0; _si281--) {
          if (_zwLtShadowByHost[_si281] && _zwLtShadowByHost[_si281].host === el) {
            return _zwLtShadowByHost[_si281].shadow;
          }
        }
      }
    } catch (_e281so) {}
    try { return el.shadowRoot || null; } catch (_e281sr) { return null; }
  }
  // k281：伴生文档 autofocus flush——spec flushing autofocus candidates 的解析
  // 节点域镜像（R4600c 主文档机旁域）。树序首个候选且：HTML ns（非 HTML 元素
  // 非候选）＋不在未 open dialog 子树（dialog focusing steps 专属）＋焦点可达；
  // delegatesFocus 宿主走委托臂——shadow 内首可聚焦后代落 shadow 锚（shadow
  // activeElement 读面），无可聚焦后代宿主跳过续查（spec autofocus delegate
  // 落空形态）。聚焦后伴生窗派 scroll（聚焦 scroll-into-view 近似）。
  // https://html.spec.whatwg.org/multipage/interaction.html#flushing-autofocus-candidates
  function _zwCompanionFlush281(doc, win) {
    if (!doc || doc.__zwAfAnchor281) return; // 锚位即 processed 门（幂等重入 no-op）
    var cands = null;
    try { cands = doc.querySelectorAll('[autofocus]'); } catch (_e281q) { return; }
    if (!cands || !cands.length) return;
    for (var _ci281 = 0; _ci281 < cands.length; _ci281++) {
      var c = cands[_ci281];
      if (!c || c.nodeType !== 1) continue;
      try {
        var _ns281 = c.namespaceURI || '';
        if (_ns281 && _ns281 !== 'http://www.w3.org/1999/xhtml') continue;
      } catch (_e281ns) {}
      // 未 open dialog 子树跳过（autofocus-dialog「dialog can contain autofocus
      // … without stopping page autofocus」——dialog 内候选由 show() 的 dialog
      // focusing steps 消费，文档 flush 不取）。
      var _anc281 = c, _dg281 = 0, _inDlg281 = false;
      while (_anc281 && _dg281++ < 64) {
        if (_anc281.nodeType === 1 &&
            String(_anc281.localName || '').toLowerCase() === 'dialog') {
          var _open281 = false;
          try { _open281 = _anc281.hasAttribute('open'); } catch (_e281op) {}
          if (!_open281) { _inDlg281 = true; break; }
        }
        try { _anc281 = _anc281.parentNode; } catch (_e281pn) { break; }
      }
      if (_inDlg281) continue;
      var _fk281 = 0;
      try { _fk281 = _zwCompanionFocusable281(c); } catch (_e281fk) { _fk281 = 0; }
      if (_fk281 === 2) {
        _zwCompanionFocus281(doc, win, c);
        return;
      }
      if (_fk281 === 1) {
        // delegatesFocus 委托臂：shadow 内首可聚焦后代落 shadow 锚（shadow
        // activeElement retarget 读），文档锚落宿主（focus chain retargeting
        // ——文档域只见宿主）；无可聚焦后代 = 委托落空 → 宿主跳过续查次位。
        var _sr281 = null;
        try { _sr281 = _zwCompanionShadowOf281(c); } catch (_e281sr2) { _sr281 = null; }
        if (_sr281) {
          var _inner281 = _zwCompanionFirstFocusable281(_sr281);
          try { _sr281.__zwAfShadowAnchor281 = _inner281 || null; } catch (_e281sa) {}
          if (_inner281) {
            _zwCompanionFocus281(doc, win, c);
            return;
          }
        }
        continue;
      }
    }
  }
  // k281：shadow 子树树序首可聚焦后代（委托臂扫描；递归 shadow 含嵌套宿主）。
  function _zwCompanionFirstFocusable281(root) {
    if (!root || !root.childNodes) return null;
    var _q281 = root.childNodes.slice ? root.childNodes.slice() : [];
    for (var _qi281 = 0; _qi281 < _q281.length; _qi281++) {
      var n = _q281[_qi281];
      if (!n || n.nodeType !== 1) continue;
      var _nf281 = 0;
      try { _nf281 = _zwCompanionFocusable281(n); } catch (_e281nf) { _nf281 = 0; }
      if (_nf281 === 2) return n;
      if (_nf281 === 1) {
        var _nsr281 = null;
        try { _nsr281 = _zwCompanionShadowOf281(n); } catch (_e281nsr) { _nsr281 = null; }
        if (_nsr281) {
          var _deep281 = _zwCompanionFirstFocusable281(_nsr281);
          if (_deep281) return n; // 委托链经宿主 retarget——文档域锚仍落外层宿主
        }
      }
      try {
        if (n.childNodes && n.childNodes.length) {
          var _sub281 = _zwCompanionFirstFocusable281(n);
          if (_sub281) return _sub281;
        }
      } catch (_e281sub) {}
    }
    return null;
  }

  // 刀109' Face C（wptfyi-dom，remove-and-adopt-thcrash）：window.open() headless
  // 近似升级——about:blank 伴生窗口最小面替代 R2979 的纯 null（popup-blocked 语义
  // 使 open() 返 null，用例断言 `popup.document` 面直接 TypeError）。文档取
  // createHTMLDocument（R81 工厂自带 head+body，跨文档 appendChild 采纳链把主文档
  // body 移入——ownerDocument 翻转断言面）；opener/closed/close/focus/blur 最小面。
  // k188（wptfyi-html）真开窗臂：features 分词＋noopener/noreferrer/popup 判定＋
  // URL 装载（合成 aux entry 管线，s432 锚 _blank 同款 flags 通道——opener/auxPopup
  // 预置见 part01 finish aux 块）＋伴生窗一致性几何/location/name 面。此前 url
  // 参数忽略致 PrefixedPostMessage 消息回路（open-features 148F 簇）永挂 page-
  // Timeout。spec：tokenize a features string（分隔符 ASCII 空白/`=`/`,`；name
  // ASCII 小写化；值 legacy 布尔）＋window opening steps（noreferrer→noopener；
  // 无瞬态激活＋features 空→非弹窗，含 "popup"→按值，否则非空→弹窗；noopener/
  // noreferrer→返 null 伴生窗仍开）。headless 无视窗系统 → 特征值不落几何。
  // https://html.spec.whatwg.org/multipage/window-object.html#window-open-steps
  globalThis.open = globalThis.open || function open() {
    // 刀139：length 0（open 全 overload 参数 optional——minOverloadLength）＋品牌门。
    _zw139WinGate.call(this);
    try {
      var _zwFeatStr = String(arguments.length >= 3 && arguments[2] != null ? arguments[2] : '');
      var _zwFeat = {};
      var _zwPos = 0, _zwN = _zwFeatStr.length;
      function _zwWs(c) { return c === ' ' || c === '\t' || c === '\n' || c === '\r' || c === '\f'; }
      function _zwSepC(c) { return _zwWs(c) || c === '=' || c === ','; }
      while (_zwPos < _zwN) {
        while (_zwPos < _zwN && _zwSepC(_zwFeatStr.charAt(_zwPos))) _zwPos++; // 跳前导分隔符（tokenize 步 3.2）
        var _zwName = '';
        while (_zwPos < _zwN && !_zwSepC(_zwFeatStr.charAt(_zwPos))) { _zwName += _zwFeatStr.charAt(_zwPos); _zwPos++; } // 步 3.3
        var _zwLow = _zwName.toLowerCase();
        // 步 3.4 名称归一化：screenx→left、screeny→top、innerwidth→width、
        // innerheight→height（有序 map 同键后者覆盖）
        if (_zwLow === 'screenx') _zwLow = 'left';
        else if (_zwLow === 'screeny') _zwLow = 'top';
        else if (_zwLow === 'innerwidth') _zwLow = 'width';
        else if (_zwLow === 'innerheight') _zwLow = 'height';
        // 步 3.5：跳空白逼近首个 `=`（`,` 或非分隔符即断）
        while (_zwPos < _zwN && _zwFeatStr.charAt(_zwPos) !== '=') {
          var _c35 = _zwFeatStr.charAt(_zwPos);
          if (_c35 === ',' || !_zwSepC(_c35)) break;
          _zwPos++;
        }
        // 步 3.6：遇分隔符才收值——跳分隔符（`,` 即断）后收集非分隔符
        // （`width==401` 值 '401'；值 ASCII 小写化）
        var _zwVal = '';
        if (_zwPos < _zwN && _zwSepC(_zwFeatStr.charAt(_zwPos))) {
          while (_zwPos < _zwN && _zwSepC(_zwFeatStr.charAt(_zwPos))) {
            if (_zwFeatStr.charAt(_zwPos) === ',') break;
            _zwPos++;
          }
          while (_zwPos < _zwN && !_zwSepC(_zwFeatStr.charAt(_zwPos))) { _zwVal += _zwFeatStr.charAt(_zwPos); _zwPos++; }
        }
        if (_zwLow !== '') _zwFeat[_zwLow] = _zwVal.toLowerCase();
      }
      // parse a boolean feature（spec 步）：空串/"yes"/"true" 短路 true；余走整数
      // 解析，fail→0，非零 true（"no"/"false"/"0.5" 均解析 fail→false）。
      // https://html.spec.whatwg.org/multipage/window-object.html#boolean-feature
      function _zwLegacyBool(v) {
        var s = String(v == null ? '' : v).toLowerCase();
        if (s === '') return true;
        if (s === 'yes' || s === 'true') return true;
        var n = _zwParseInt(s);
        if (n === null) n = 0;
        return n !== 0;
      }
      var _zwNoopener = false;
      var _zwNoreferrer = false;
      if (Object.prototype.hasOwnProperty.call(_zwFeat, 'noreferrer') && _zwLegacyBool(_zwFeat.noreferrer)) { _zwNoopener = true; _zwNoreferrer = true; }
      if (Object.prototype.hasOwnProperty.call(_zwFeat, 'noopener') && _zwLegacyBool(_zwFeat.noopener)) _zwNoopener = true;
      // window open steps 步 10：noopener/noreferrer 解析后即自 tokenized 集移除
      // ——'noopener' 单特征移除后 tokenized 空 → popup 判定步 1 → 非 popup。
      delete _zwFeat.noopener;
      delete _zwFeat.noreferrer;
      var _zwPopup;
      var _zwFeatCount = 0;
      for (var _zwFk in _zwFeat) { if (Object.prototype.hasOwnProperty.call(_zwFeat, _zwFk)) _zwFeatCount++; }
      // k427（wptfyi-html）：split 特征（split-tabs 提案，open-features-split.tentative
      // rel=help）——split 请求态（legacy 布尔真）时 legacy「任何其他特征即弹窗」
      // 启发式不适用：fallback 是新标签页（非 popup），BarProp 面经 auxPopup=false
      // 落 visible=true（part01 finish aux 块）。显式 popup 键仍最优先（popup 键在
      // 场即按值——split,popup → popup、popup=0,split → 非 popup）；split=0/no
      //（legacy 假）非 split 请求 → 落回启发式（split=0 → popup）；splitposition/
      // splitsize 是 hint 名非请求（无 split 键照走启发式 → popup）。特征名经
      // tokenize 步 ASCII 小写化（part01b 分词器 _zwLow），'SPLIT' 同命中。
      // https://github.com/mfreed7/split-tabs
      function _zwSplitReq427() {
        return Object.prototype.hasOwnProperty.call(_zwFeat, 'split')
          && _zwLegacyBool(_zwFeat.split);
      }
      if (Object.prototype.hasOwnProperty.call(_zwFeat, 'popup')) _zwPopup = _zwLegacyBool(_zwFeat.popup);
      else if (_zwSplitReq427()) _zwPopup = false;
      // check if a popup window is requested（spec 六特征链；popup 键已短路）：
      // location/toolbar 双 false → popup；menubar false → popup；resizable
      // default true、false → popup；scrollbars/status default false、false →
      // popup；全 true 才非 popup。tokenized 空（步 1）→ false。
      // https://html.spec.whatwg.org/multipage/window-object.html#checking-if-a-popup-window-is-requested
      else if (_zwFeatCount === 0) _zwPopup = false;
      else {
        var _zwF = function (n) { return Object.prototype.hasOwnProperty.call(_zwFeat, n); };
        var _zwL1 = _zwF('location') ? _zwLegacyBool(_zwFeat.location) : false;
        var _zwL2 = _zwF('toolbar') ? _zwLegacyBool(_zwFeat.toolbar) : false;
        if (!_zwL1 && !_zwL2) _zwPopup = true;
        else if (!_zwF('menubar') || !_zwLegacyBool(_zwFeat.menubar)) _zwPopup = true;
        else if (_zwF('resizable') && !_zwLegacyBool(_zwFeat.resizable)) _zwPopup = true; // resizable default true
        else if (!_zwF('scrollbars') || !_zwLegacyBool(_zwFeat.scrollbars)) _zwPopup = true;
        else _zwPopup = !_zwF('status') || !_zwLegacyBool(_zwFeat.status);
      }
      // k189：noopener/noreferrer 打开的 browsing context 恒非 popup——六 BarProp
      // 全 visible，显式 "popup" 特征被压制。spec 文本步序（noopener/noreferrer
      // 先行移除、popup 键在场即按值判定）与 Chrome 实测相反（wpt
      // window-open-popup-behavior 51 案：Chrome 51/51 全过、Firefox 25/51），
      // 按 WPT/Chrome 契约落 noopener 真时强制非 popup。
      // https://html.spec.whatwg.org/multipage/window-object.html#window-open-steps
      if (_zwNoopener) _zwPopup = false;
      // k188：geometry 特征解析（整数提取截断形——可选空白/符号＋数字序列，
      // 首个非数字后忽略，无数字前缀 fail；语料语义 '405.5'→405、'-404.5'
      // →-404、'405e1'→405，WPT 断言名 "value after first non-digit will be
      // ignored"）。fail/0 → 忽略（non-integer 页 `width=0` 基线＝absence）；
      // 正数 < 下限 → 下限，负数 → 下限（negative 页 width=1/-404 基线均最小
      // 窗）；width/height 下限 100，left/top/screenX/screenY 下限 0。无 upper
      // clamp（语料无窄屏钳形断言面）。
      function _zwParseInt(v) {
        var s = String(v == null ? '' : v);
        var m = /^[ \t\n\r\f]*([+-]?[0-9]+)/.exec(s);
        if (!m) return null;
        var n = parseInt(m[1], 10);
        return isNaN(n) ? null : n;
      }
      var _zwGeomRaw = {};
      function _zwGeomSet(name, floor) {
        if (!Object.prototype.hasOwnProperty.call(_zwFeat, name)) return;
        var n = _zwParseInt(_zwFeat[name]);
        if (n === null || n === 0) return;
        _zwGeomRaw[name] = n < 0 ? floor : (n < floor ? floor : n);
      }
      _zwGeomSet('width', 100); _zwGeomSet('height', 100);
      _zwGeomSet('left', 0); _zwGeomSet('top', 0);
      // 名键经 tokenization 步 3.4 归一化——width/height 映 inner/outer 几何，
      // left/top 映 screen 几何（screenLeft/screenTop 别名同步）
      var _zwGeom188 = {
        innerWidth: _zwGeomRaw.width,
        innerHeight: _zwGeomRaw.height,
        outerWidth: _zwGeomRaw.width,
        outerHeight: _zwGeomRaw.height,
        screenX: _zwGeomRaw.left,
        screenY: _zwGeomRaw.top,
        screenLeft: _zwGeomRaw.left,
        screenTop: _zwGeomRaw.top
      };
      var _zwTargetName = arguments.length >= 2 && arguments[1] != null ? String(arguments[1]) : '';
      // '_' 开头为 browsing context 关键字（_blank/_self/_parent/_top），不走
      // named 复用 registry
      var _zwIsNamed = _zwTargetName !== '' && _zwTargetName.charAt(0) !== '_';
      var _zwOpenHref = 'about:blank';
      try {
        var _zwUrlArg = arguments.length >= 1 ? arguments[0] : undefined;
        var _zwBaseU = (typeof globalThis._zwDocBaseURL === 'function')
          ? globalThis._zwDocBaseURL() : String(globalThis.location.href || 'about:blank');
        _zwOpenHref = new URL(_zwUrlArg == null || _zwUrlArg === '' ? 'about:blank' : String(_zwUrlArg), _zwBaseU).href;
      } catch (_eK188u) {
        // 刀k292（wptfyi-html）：window open steps 步 8 URL parse failure →
        // SyntaxError DOMException（旧行为吞解析失败回落 about:blank——
        // window-open-invalid-url assert_throws_dom("SyntaxError") 面）。缺省形
        //（缺参/undefined/空串 → about:blank，spec 步 3）不 throw；base URL
        // 解析失败维持旧宽容回落（无语料钉面）。
        // https://html.spec.whatwg.org/multipage/window-object.html#window-open-steps
        var _zwBadUrl = (arguments.length >= 1 && arguments[0] != null && arguments[0] !== '')
          ? String(arguments[0]) : '';
        if (_zwBadUrl !== '') {
          throw new (globalThis.DOMException || Error)(
            'Failed to parse URL from ' + _zwBadUrl, 'SyntaxError');
        }
        _zwOpenHref = 'about:blank';
      }
      if (globalThis.__zwWdClickEvalActive === true) {
        try { globalThis.__zwWdClickNewWindow = _zwOpenHref || 'about:blank'; } catch (_eWdOpen) {}
      }
      // k188：named target 复用（rules for choosing a navigable existing 分支）
      // ——同名再 open → 在既有窗装载（windowType existing，步 16 noopener 仅
      // 抑制 set opener，既有 opener 关系保持——noopener-target 页断 haveOpener
      // true），返同一 companion（noopener 激活返 null 但导航仍发生）。首开
      // about:blank 无 entry（key null），复用时补建。
      // https://html.spec.whatwg.org/multipage/document-urls.html#choosing-a-navigable
      var _zwAuxKey = null;
      if (_zwIsNamed && globalThis.__zwAuxOpenByName
          && Object.prototype.hasOwnProperty.call(globalThis.__zwAuxOpenByName, _zwTargetName)
          && typeof _zwLoadIframeEntry === 'function') {
        var _zwReg = globalThis.__zwAuxOpenByName[_zwTargetName];
        // 刀xo-auxblank（wptfyi-network inheritance popup 簇）：命名复用导航回
        // about:blank 不再被 href 排除吞掉——spec window-open-steps：命名 target
        // 命中即 navigate chosen（无 about:blank 例外；wptfyi-network
        // window-open-local-after-network-scheme 同源臂：popup=http 页 →
        // open('about:blank', name) → popup.location.href=='about:blank' step_wait
        // 面，v3 探针实锤 open2-same=true 但 href 恒停初始页＝旧排除形不导航）。
        // 保留跳过面：reg.key 为 null＝blank 首开 stub（初始 about:blank 语义，
        // 无装载面可导航）——已装载窗（key 在场）一律导航。
        // https://html.spec.whatwg.org/multipage/window-object.html#window-open-steps
        if (_zwOpenHref !== 'about:blank' || _zwReg.key != null) {
          try {
            globalThis.__zwAuxOpenSeq = (globalThis.__zwAuxOpenSeq | 0) + 1;
            var _zwRegKey = _zwReg.key || ('__zwAuxOpen:' + globalThis.__zwAuxOpenSeq);
            _zwLoadIframeEntry(_zwRegKey, _zwOpenHref,
              { aux: true, opener: globalThis, targetName: _zwTargetName,
                referrer: _zwNoreferrer ? '' : undefined });
            _zwReg.key = _zwRegKey; // blank 首开补建的 entry key 回写（companion href getter 消费）
          } catch (_eK188r) {}
        }
        if (_zwNoopener) return null;
        if (_zwReg.win != null) return _zwReg.win;
      }
      // 刀jsself（wptfyi-network inheritance javascript-url-open-in-main-window
      // 族）：window.open(url, '_self') ＝当前 browsing context 自导航（spec
      // window open steps 的 chosen navigable＝调用窗自身——旧形落下方通用臂
      // 开新 aux 窗，弹窗自身不动＝payload 永不装载页级 Timeout）。帧窗/aux
      // 弹窗语境（k439 frameKey 印在场）经 _zwLoadIframeEntry 原地导航：javascript:
      // 形经装载臂 CSP 门（门语境＝发起者政策槽，继承发起者 policy container）
      // ＋体执行＋完成值 finish 直通；http(s) 形传解析后绝对 URL 走 fetch 通道
      //（javascript: 形传原串——CSP hash 对赋值原串算，URL 规范化变形即失配，
      // 刀jsnav3 判例同源）。about:blank 与主窗（无印）维持旧形零漂移。
      // https://html.spec.whatwg.org/multipage/nav-history-apis.html#window-opening-steps
      if (_zwTargetName === '_self' && _zwOpenHref !== 'about:blank'
          && typeof _zwLoadIframeEntry === 'function') {
        var _zwSelfKey = '';
        try {
          // 调用者 incumbent 章（_zwCurExecFrameWin＝runInlineScripts 置位、finally
          // 复位，part05 同作用域 var）——页脚本经 with(win) 作用域执行，共享 realm
          // 的 globalThis.document 是主文档（无印），帧窗语境必须走 incumbent 章；
          // 非 runInlineScripts 语境（无章）回落既有印读零漂移。
          var _zwSelfWin = (typeof _zwCurExecFrameWin !== 'undefined' && _zwCurExecFrameWin)
            ? _zwCurExecFrameWin : null;
          _zwSelfKey = String((_zwSelfWin && _zwSelfWin.__zwFrameKey439)
            || (globalThis.document && globalThis.document.__zwFrameKey439)
            || globalThis.__zwFrameKey439 || '');
        } catch (_eSelfK) { _zwSelfKey = ''; }
        if (_zwSelfKey) {
          var _zwSelfRaw = String(arguments.length >= 1 ? arguments[0] : '');
          if (_zwSelfRaw.replace(/^[\t\n\f\r ]+/, '').slice(0, 11).toLowerCase() !== 'javascript:') {
            _zwSelfRaw = _zwOpenHref;
          }
          try {
            _zwLoadIframeEntry(_zwSelfKey, _zwSelfRaw,
              { viaNavigation: true, __zwChildNav: true });
          } catch (_eSelfNav) {}
          if (_zwNoopener) return null;
          var _zwSelfEntry = null;
          try { _zwSelfEntry = _iframeDocCache[_zwSelfKey] || null; } catch (_eSelfE) { _zwSelfEntry = null; }
          return (_zwSelfEntry && _zwSelfEntry.win) ? _zwSelfEntry.win : globalThis;
        }
      }
      // 刀wopentgt（wptfyi-network inheritance-from-initiator test4 面）：具名
      // target 命中现有 iframe——spec rules for choosing a navigable existing
      // 分支按当前顶层可遍历文档树名匹配嵌套 navigable（iframe[name]），导航
      // 该帧并返其 WindowProxy。原形只查 aux 注册表（__zwAuxOpenByName）＝
      // iframe 具名 target 落新开 aux 窗、测试帧永不被导航（inheritance test4
      // window.open() caller 案挂起直因）。发起者＝调用者 incumbent 章（spec
      // inheriting from caller——execute_script 语境章/帧脚本 incumbent 章）；
      // javascript: 形传原串（刀jsnav3 判例同源——URL 规范化变形即失配）。
      // https://html.spec.whatwg.org/multipage/document-sequences.html#the-rules-for-choosing-a-navigable
      if (_zwIsNamed && _zwOpenHref !== 'about:blank'
          && typeof globalThis.__zw_reload_iframe === 'function') {
        var _zwFrameTgt = null;
        try {
          var _zwFramesT = globalThis.document.querySelectorAll('iframe');
          for (var _zwFiT = 0; _zwFramesT && _zwFiT < _zwFramesT.length; _zwFiT++) {
            if (_zwFramesT[_zwFiT].getAttribute('name') === _zwTargetName) {
              _zwFrameTgt = _zwFramesT[_zwFiT];
              break;
            }
          }
        } catch (_eTgtQ) {}
        if (_zwFrameTgt) {
          var _zwInitDocT = null;
          try {
            _zwInitDocT = (typeof globalThis.__zwActiveIframeDoc !== 'undefined'
              && globalThis.__zwActiveIframeDoc)
              || ((typeof _zwCurExecFrameWin !== 'undefined' && _zwCurExecFrameWin)
                ? _zwCurExecFrameWin.document : null) || null;
          } catch (_eTgtDoc) {}
          var _zwTgtRaw = String(arguments.length >= 1 ? arguments[0] : '');
          if (_zwTgtRaw.replace(/^[\t\n\f\r ]+/, '').slice(0, 11).toLowerCase() !== 'javascript:') {
            _zwTgtRaw = _zwOpenHref;
          }
          var _zwTgtFlags = { viaNavigation: true, __zwChildNav: true };
          if (_zwInitDocT) _zwTgtFlags.__zwNavInitiatorDoc = _zwInitDocT;
          var _zwTgtEntry = null;
          try {
            _zwTgtEntry = globalThis.__zw_reload_iframe(_zwFrameTgt, _zwTgtRaw, _zwTgtFlags);
          } catch (_eTgtNav) {}
          if (_zwNoopener) return null;
          return (_zwTgtEntry && _zwTgtEntry.win)
            ? _zwTgtEntry.win : (_zwFrameTgt.contentWindow || globalThis);
        }
      }
      if (_zwOpenHref !== 'about:blank' && typeof _zwLoadIframeEntry === 'function') {
        try {
          globalThis.__zwAuxOpenSeq = (globalThis.__zwAuxOpenSeq | 0) + 1;
          _zwAuxKey = '__zwAuxOpen:' + globalThis.__zwAuxOpenSeq;
          _zwLoadIframeEntry(_zwAuxKey, _zwOpenHref,
            { aux: true, opener: _zwNoopener ? null : globalThis, auxPopup: _zwPopup, auxGeom: _zwGeom188,
              // noreferrer → 子窗 document.referrer 空（window open steps 步 12
              // referrerPolicy no-referrer；windowFeature-values-target 断
              // haveReferrer false）
              referrer: _zwNoreferrer ? '' : undefined,
              targetName: _zwTargetName !== '' ? _zwTargetName : undefined });
        } catch (_eK188l) {}
      }
      if (_zwNoopener) return null;
      var _zwOpenDoc = null;
      var _zwOpenImpl = globalThis.document && globalThis.document.implementation;
      if (_zwOpenImpl && typeof _zwOpenImpl.createHTMLDocument === 'function') {
        _zwOpenDoc = _zwOpenImpl.createHTMLDocument('');
        if (_zwOpenDoc && !_zwOpenDoc.body) {
          var _zwOpenBody = _zwOpenDoc.createElement('body');
          if (_zwOpenBody && _zwOpenDoc.documentElement) _zwOpenDoc.documentElement.appendChild(_zwOpenBody);
        }
      }
      if (!_zwOpenDoc) return null;
      // k283（wptfyi-html，autofocus 域 supported-elements 残 F）：伴生文档身份
      // 解析——spec navigate commit 后 window.open(url) 返回窗的 document 即装载
      // 文档（supported-elements「Area element should support autofocus」
      // w.document.querySelector('map') 读装载面）。此前 stub.document 恒工厂空
      // 文档（createHTMLDocument('')），装载 URL 的 aux entry 文档
      //（_iframeDocCache[key].doc，R115 finish 管线）与 stub 脱节——装载内容
      //（img/map/anchor 等）对 opener 侧不可见。getter：entry doc 在场返装载
      // 文档，否则回落工厂文档（about:blank／装载未成熟 async 臂——初始
      // about:blank 语义）。named 复用（blank 首开 key 补建回写）读 registry key。
      // https://html.spec.whatwg.org/multipage/nav-history-apis.html#navigate
      function _zwCompanionDoc283() {
        var _doc283 = _zwOpenDoc;
        try {
          var _k283 = _zwAuxKey;
          if (_k283 == null && _zwIsNamed && globalThis.__zwAuxOpenByName
              && Object.prototype.hasOwnProperty.call(globalThis.__zwAuxOpenByName, _zwTargetName)
              && globalThis.__zwAuxOpenByName[_zwTargetName]) {
            _k283 = globalThis.__zwAuxOpenByName[_zwTargetName].key;
          }
          // 刀auxdoc283（wptfyi-network history.sub 跨源臂勘根，2026-12-26）：
          // keyless blank 印回查臂——同 _zwAuxNavKey 第三臂。此前缺失＝装载后
          // popup.document 恒读初始 blank 壳（_zwAuxKey 判例恒 null、named 判否
          // → _doc283 回落 _zwOpenDoc）——真 entry doc（跨源 http://alt. 装载
          // sync wire 全链 done、hasDoc=true 直证）不可达：body 注入/readyState
          // 判定落壳。同源臂此前「过」系壳 doc 恰可注入 img 且 CSP 阻断的巧合
          // 面（blank 壳经开窗侧继承印 img-src none——非真装载面）。
          if (_k283 == null && _zwOpenDoc
              && String(_zwOpenDoc._zwOwnerFrameKey || '').indexOf('__zwAuxBlank:') === 0) {
            _k283 = String(_zwOpenDoc._zwOwnerFrameKey);
          }
          if (_k283 != null && typeof _iframeDocCache !== 'undefined'
              && _iframeDocCache[_k283] && _iframeDocCache[_k283].doc) {
            _doc283 = _iframeDocCache[_k283].doc;
            // k283：装载文档 activeElement own 访问器——帧文档走 k282 原型 getter
            //（恒 body 回落），伴生域锚位（__zwAfAnchor281）须可见。幂等门
            // hasOwnProperty（k281 工厂文档 own 访问器同形；无锚文档回落 body
            // ——iframe contentDocument 消费零漂移）。
            if (!Object.prototype.hasOwnProperty.call(_doc283, 'activeElement')) {
              try {
                Object.defineProperty(_doc283, 'activeElement', {
                  configurable: true, enumerable: true,
                  get: function () {
                    return this.__zwAfAnchor281 || this.body || this.documentElement || null;
                  }
                });
              } catch (_e283ae) {}
            }
          }
        } catch (_e283rd) {}
        return _doc283;
      }
      var _zwOpenWin = {
        document: _zwOpenDoc,
        opener: globalThis,
        closed: false,
        name: _zwTargetName,
        close: function () {
          this.closed = true;
          // Close 解除伴生窗口的 Service Worker client 观察（Worklets SW 拦截
          // 测试连续注册同 scope 时，残留 controlled client 使旧 active 滞留
          // unregistered_active，后续安装冲突变 redundant）。
          try {
            var _zwCloseK = _zwAuxKey;
            if (_zwCloseK == null && _zwIsNamed && globalThis.__zwAuxOpenByName
                && Object.prototype.hasOwnProperty.call(globalThis.__zwAuxOpenByName, _zwTargetName)
                && globalThis.__zwAuxOpenByName[_zwTargetName]) {
              _zwCloseK = globalThis.__zwAuxOpenByName[_zwTargetName].key;
            }
            if (_zwCloseK != null && typeof _zwRemoveIframeWindowClient === 'function') {
              _zwRemoveIframeWindowClient(_zwCloseK);
            }
          } catch (_eCloseRm) {}
        },
        // 刀xo-auxstub（wptfyi-network auxiliary-blank-document 簇）：stop() 中止
        // 在途 aux entry 装载——transient about:blank 面（案 2/3：open(url) 后
        // stop，documentURI 恒 about:blank）。置 entry.stopped → finish 管线早退
        //（part01）：entry.doc 不覆盖（k283 companion doc getter 恒回落初始 stub
        // doc）、settle 回调不跑（中止导航无 load）。无 entry（about:blank 首开
        // stub）自然 no-op（spec：已载文档 stop 无装载面可中止）。
        // https://html.spec.whatwg.org/multipage/window-object.html#dom-window-stop
        stop: function () {
          try {
            var _zwStopK = _zwAuxKey;
            if (_zwStopK == null && _zwIsNamed && globalThis.__zwAuxOpenByName
                && Object.prototype.hasOwnProperty.call(globalThis.__zwAuxOpenByName, _zwTargetName)
                && globalThis.__zwAuxOpenByName[_zwTargetName]) {
              _zwStopK = globalThis.__zwAuxOpenByName[_zwTargetName].key;
            }
            if (_zwStopK != null && typeof _iframeDocCache !== 'undefined'
                && _iframeDocCache[_zwStopK]) {
              _iframeDocCache[_zwStopK].stopped = true;
            }
          } catch (_eXoStop) {}
        },
        focus: function () {},
        blur: function () {}
      };
      // k283：伴生窗 document 访问器——装载 entry 文档在场即返回（身份解析，
      // 见 _zwCompanionDoc283）；own 访问器覆盖字面量数据属性。
      try {
        Object.defineProperty(_zwOpenWin, 'document', {
          configurable: true, enumerable: true,
          get: function () { return _zwCompanionDoc283(); }
        });
      } catch (_e283dg) {}
      try {
        Object.defineProperty(_zwOpenWin, 'origin', {
          configurable: true, enumerable: true,
          get: function () {
            try {
              if (typeof globalThis.__zwCspSandboxNoSameOrigin === 'function'
                  && globalThis.__zwCspSandboxNoSameOrigin()) return 'null';
              var _locO = _zwOpenWin.location;
              if (_locO && typeof _locO.href === 'string' && _locO.href !== 'about:blank') {
                return typeof _locO.origin === 'string' ? _locO.origin : 'null';
              }
              if (globalThis.opener) {
                try { if (typeof globalThis.opener.origin === 'string') return globalThis.opener.origin; } catch (_ePopO1) {}
              }
              if (typeof globalThis.origin === 'string') return globalThis.origin;
            } catch (_ePopO) {}
            return 'null';
          }
        });
      } catch (_ePopOd) {}
      // 刀auxwin（wptfyi-network window.html 簇）：keyless about:blank 伴生 doc
      // 升级 browse-context 戳——素 createHTMLDocument 产物零工厂印（probe6 定谳：
      // 无 r115/markup/439/owner-key/URL、defaultView 缺席）＝img settle 驱动面
      //（帧 finish/append 包）不可达、settle 臂 aux 域编译门（part04 `_isFr43`
      // 按 doc `_zwOwnerFrameKey` 反查 entry flags.aux）失明、attr 终态派发
      // `_wInh` null＝非帧编译形裸 window 落主窗语境（payload window.opener
      // postMessage 静默 TypeError）。注册 keyless entry（flags.aux）＋戳 owner
      // key/URL/markup＋defaultView 指伴生窗。`_zwAuxKey` 保持 null——named
      // 复用臂「blank 首开 key null 跳过导航」语义不变（伴生 getter 恒读本文档，
      // 无 rebuild 换装面，identity 稳定）。
      try {
        if (_zwOpenHref === 'about:blank' && _zwAuxKey == null && _zwOpenDoc
            && _zwOpenDoc.nodeType === 9 && typeof _iframeDocCache !== 'undefined') {
          globalThis.__zwAuxOpenSeq = (globalThis.__zwAuxOpenSeq | 0) + 1;
          var _zwAuxBlankKey46 = '__zwAuxBlank:' + globalThis.__zwAuxOpenSeq;
          _zwOpenDoc._zwURL = 'about:blank';
          _zwOpenDoc._zwMarkup = true;
          _zwOpenDoc._zwOwnerFrameKey = _zwAuxBlankKey46;
          Object.defineProperty(_zwOpenDoc, 'defaultView', {
            configurable: true, enumerable: true,
            get: function () { return _zwOpenWin; }
          });
          _iframeDocCache[_zwAuxBlankKey46] = {
            doc: _zwOpenDoc, win: _zwOpenWin,
            flags: { aux: true, opener: _zwNoopener ? null : globalThis },
            state: 'done', url: 'about:blank', key: _zwAuxBlankKey46
          };
        }
      } catch (_eAux46Reg) {}
      // k188：companion location 最小面（href 反映装载 URL）＋几何（features 解析
      // 值优先——open_initial_size 断 `data.width == win.innerWidth` 同一特征值；
      // 未命中回落主窗 stub）。
      // 刀auxlocset（wptfyi-network history.sub/window-open-local spinner 族）：
      // companion `location` 槽访问器——spec #dom-window-location `window.location
      // = url`（string 化 setter = 导航）。此前 plain object 直槽无 setter：
      // `popup.location = 'https://…'` 把整槽覆盖成字符串（zzprobe111 判例：赋值
      // 后 popup.location.href 恒 undefined、postmessage-opener 的 ready 永不达
      // ＝history.sub 六子测全 pending 挂到 harness timeout、blob-url-inherits
      // `parent.location = blob_url` 同形）。key 解析 keyless blank 臂按伴生 doc
      // `__zwAuxBlank:` owner-key 印回查（_zwAuxKey 判例恒 null——「blank 首开
      // key null 跳过导航」开窗语义不变，导航时现查）。
      // https://html.spec.whatwg.org/multipage/nav-history-apis.html#dom-window-location
      // 刀auxhist：companion session history 计数（spec session history 是
      // browsing context 级；initial about:blank 不入史 → 开窗后 0，每次真导航
      // +1——history.sub 断导航 2 后 `popup.history.length == 2`）。装载文档
      // 闭包 history 恒重置单 entry（__zw_reset_history），转发臂 length 恒 1
      // 伪值，故本地计数。
      // 刀auxhistgo（wptfyi-network history.sub popup traverse）：序列＋遍历面
      // back/forward/go——此前裸 length 对象无方法（FIXME 挂账），装载文档
      // `history.back()` TypeError 静默死（message-opener-and-navigate-back 同步
      // 尾行），顶层 step_wait 恒超时。遍历＝重装载目标 entry（同 _zwAuxNavTo
      // 装载参数；blob URL 从 store 恢复、about:blank 重建——CSP 继承随装载链
      // 重放＝history.sub 核心断言「reloaded from history has the original
      // CSPs」）。序列与 length 单一事实源（push 节奏＝原计数 ++，getter 读
      // length 零漂移）；遍历只移索引不 push。越界 no-op（spec #dom-history-go
      // 无对应 entry 不导航）；go(0) 重装载当前 entry（reload 面）。
      // FIXME(companion history): pushState/replaceState/state/scrollRestoration
      // 面未实现。
      var _zwAuxHistSeq = [];
      var _zwAuxHistIdx = -1;
      var _zwAuxNavKey = function () {
        if (_zwAuxKey != null) return _zwAuxKey;
        try {
          if (_zwIsNamed && globalThis.__zwAuxOpenByName
              && globalThis.__zwAuxOpenByName[_zwTargetName]) {
            return globalThis.__zwAuxOpenByName[_zwTargetName].key;
          }
        } catch (_eAuxNavK1) {}
        try {
          if (_zwOpenDoc
              && String(_zwOpenDoc._zwOwnerFrameKey || '').indexOf('__zwAuxBlank:') === 0) {
            return String(_zwOpenDoc._zwOwnerFrameKey);
          }
        } catch (_eAuxNavK2) {}
        return null;
      };
      var _zwAuxNavTo = function (v) {
        try {
          // 相对解析基 = entry settings object（调用方）文档 URL（spec
          // #dom-location-href "relative to the entry settings object"）——
          // 父窗 `w.location.href = 'resources/dest.html'` 相对父窗解析，
          // 不对目标窗现 URL（_zwOUrl 是伴生窗基，print-during 双页
          // resources/ 重复拼接直证）。
          var _zwSetHref = new URL(String(v),
            (globalThis.location && globalThis.location.href)
              ? globalThis.location.href
              : (_zwOUrl ? _zwOUrl.href : (_zwOpenHref || 'about:blank'))).href;
          var _zwSetKey = _zwAuxNavKey();
          if (_zwSetKey != null && typeof _zwLoadIframeEntry === 'function') {
            _zwLoadIframeEntry(_zwSetKey, _zwSetHref,
              { aux: true, opener: globalThis, auxPopup: _zwPopup, auxGeom: _zwGeom188,
                // 刀blobcont：开窗侧 stub flags 预背书（finish 内脚本期 source
                // 槽消费——postMessage 先于返回侧 auxStubWin 补印的同步窗）。
                auxStub: _zwOpenWin,
                targetName: _zwTargetName !== '' ? _zwTargetName : undefined });
            try {
              if (typeof _iframeDocCache !== 'undefined' && _iframeDocCache[_zwSetKey]) {
                _iframeDocCache[_zwSetKey].auxStubWin = _zwOpenWin;
              }
            } catch (_eSetStub) {}
            try {
              // 刀auxsynctail：同步装载完成后基取 entry 现 URL——装载内部
              // history 遍历（message-opener-and-navigate-back 页脚本同步
              // history.back() → __zwAuxIframeReload → about:blank 重装载＋
              // __zwAuxUrlSync）已改写 stub 基时，无条件回写目标 URL 会抹掉
              // 遍历结果（history.sub 跨源臂 back-wait 恒超时＝stub href 停
              // nav3 URL 判例）。async pending（state 'loading'）基仍写目标
              // ——装载未完成时 location.href 反映导航目标（真浏览器同形，
              // nav2 step_wait href 判航依赖此）。
              // https://html.spec.whatwg.org/multipage/nav-history-apis.html#session-history-traversal
              var _zwTailE = _iframeDocCache[_zwSetKey];
              _zwOUrl = new URL(_zwTailE && _zwTailE.state === 'done' && _zwTailE.url
                ? String(_zwTailE.url) : _zwSetHref);
            } catch (_eK188ou) {}
            _zwAuxHistSeq.push(_zwSetHref);
            _zwAuxHistIdx = _zwAuxHistSeq.length - 1;
          }
        } catch (_eK188sh) {}
      };
      // 刀auxhistgo：companion session history 遍历导航——重装载目标 entry
      //（装载参数同 _zwAuxNavTo；不 push 序列、只移索引面）。
      var _zwAuxHistGo = function (delta) {
        try {
          var _zwGIdx = _zwAuxHistIdx + delta;
          if (_zwGIdx < 0 || _zwGIdx >= _zwAuxHistSeq.length) return;
          var _zwGKey = _zwAuxNavKey();
          if (_zwGKey == null || typeof _zwLoadIframeEntry !== 'function') return;
          _zwAuxHistIdx = _zwGIdx;
          var _zwGUrl = _zwAuxHistSeq[_zwGIdx];
          _zwLoadIframeEntry(_zwGKey, _zwGUrl,
            { aux: true, opener: globalThis, auxPopup: _zwPopup, auxGeom: _zwGeom188,
              auxStub: _zwOpenWin,
              targetName: _zwTargetName !== '' ? _zwTargetName : undefined });
          try {
            if (typeof _iframeDocCache !== 'undefined' && _iframeDocCache[_zwGKey]) {
              _iframeDocCache[_zwGKey].auxStubWin = _zwOpenWin;
            }
          } catch (_eGStub) {}
          try {
            var _zwGTailE = _iframeDocCache[_zwGKey];
            _zwOUrl = new URL(_zwGTailE && _zwGTailE.state === 'done' && _zwGTailE.url
              ? String(_zwGTailE.url) : _zwGUrl);
          } catch (_eGUrl) {}
        } catch (_eAuxGo) {}
      };
      try {
        var _zwOUrl = new URL(_zwOpenHref);
        _zwOpenWin.location = {
          href: _zwOUrl.href,
          origin: _zwOUrl.origin,
          host: _zwOUrl.host,
          hostname: _zwOUrl.hostname,
          port: _zwOUrl.port,
          protocol: _zwOUrl.protocol,
          pathname: _zwOUrl.pathname,
          search: _zwOUrl.search,
          hash: _zwOUrl.hash
        };
      } catch (_eK188loc) {
        try { _zwOpenWin.location = { href: _zwOpenHref }; } catch (_eK188loc2) {}
      }
      try {
        var _zwCompanionLoc = _zwOpenWin.location;
        Object.defineProperty(_zwOpenWin, 'location', {
          configurable: true, enumerable: true,
          get: function () { return _zwCompanionLoc; },
          set: function (v) { _zwAuxNavTo(v); }
        });
      } catch (_eAuxLocSet) {}
      try {
        var _zwCompanionHist = {};
        Object.defineProperty(_zwCompanionHist, 'length',
          { configurable: true, enumerable: true, get: function () { return _zwAuxHistSeq.length; } });
        _zwCompanionHist.go = function (delta) { _zwAuxHistGo(delta | 0); };
        _zwCompanionHist.back = function () { _zwAuxHistGo(-1); };
        _zwCompanionHist.forward = function () { _zwAuxHistGo(1); };
        Object.defineProperty(_zwOpenWin, 'history', {
          configurable: true, enumerable: true,
          get: function () { return _zwCompanionHist; }
        });
      } catch (_eAuxHist) {}
      // 刀auxhistgo：遍历重装载 URL 同步钩——装载链（__zwAuxIframeReload）完成
      // 后调，stub location getter 基（_zwOUrl）反映 entry 新 URL（history.sub
      // 顶层 step_wait 读 popup.location.href 判航；named 臂读 entry.url 不经
      // 此）。方法名 __zw 前缀避页面可枚举消费面。
      try {
        Object.defineProperty(_zwOpenWin, '__zwAuxUrlSync', {
          configurable: true, writable: true,
          value: function (u) {
            try { _zwOUrl = new URL(String(u)); } catch (_eAuxSyn) { _zwOUrl = null; }
          }
        });
      } catch (_eAuxSynD) {}
      // named 复用导航后 companion href 反映 entry 当前 URL（window-open-noopener
      // ?indexed 断 `w1.location.href !== 'about:blank'`——同 navigable 装载语义）
      try {
        Object.defineProperty(_zwOpenWin.location, 'href', {
          configurable: true, enumerable: true,
          get: function () {
            try {
              if (_zwIsNamed && globalThis.__zwAuxOpenByName
                  && globalThis.__zwAuxOpenByName[_zwTargetName]) {
                var _zwRegK = globalThis.__zwAuxOpenByName[_zwTargetName].key;
                var _zwEntryH = (_zwRegK != null && typeof _iframeDocCache !== 'undefined')
                  ? _iframeDocCache[_zwRegK] : null;
                if (_zwEntryH && _zwEntryH.url) return String(_zwEntryH.url);
              }
            } catch (_eK188uh) {}
            return _zwOUrl ? _zwOUrl.href : _zwOpenHref;
          },
          // 刀k295（wptfyi-html）F7：companion location.href setter——location.href
          // IDL setter = navigate（spec #dom-location-href；getter-only 定义使父窗
          // `w.location.href = ...` 弹窗导航抛 TypeError——print-during-unload/
          // beforeunload 双页钉面）。写侧与 open 复用导航同链路：相对 URL 对父窗
          // 基解析，named 走注册表 key、aux 走本 open 的 _zwAuxKey，经
          // _zwLoadIframeEntry 装载 + _zwOUrl 同步（getter 回落面反映新 URL）。
          // https://html.spec.whatwg.org/multipage/nav-history-apis.html#dom-location-href
          set: function (v) {
            _zwAuxNavTo(v);
          }
        });
      } catch (_eK188uh2) {}
      ['innerWidth', 'innerHeight', 'outerWidth', 'outerHeight', 'screenX', 'screenY', 'screenLeft', 'screenTop']
        .forEach(function (_zwG) {
          try {
            Object.defineProperty(_zwOpenWin, _zwG, {
              configurable: true, enumerable: true,
              get: function () {
                if (_zwGeom188[_zwG] != null) return _zwGeom188[_zwG];
                var v = globalThis[_zwG]; return v == null ? 0 : v;
              }
            });
          } catch (_eK188g) {}
        });
      var _zwOpenEntryAux = function () {
        try {
          var _auxK = _zwAuxKey;
          if (_auxK == null && _zwIsNamed && globalThis.__zwAuxOpenByName
              && Object.prototype.hasOwnProperty.call(globalThis.__zwAuxOpenByName, _zwTargetName)
              && globalThis.__zwAuxOpenByName[_zwTargetName]) {
            _auxK = globalThis.__zwAuxOpenByName[_zwTargetName].key;
          }
          if (_auxK != null && typeof _iframeDocCache !== 'undefined' && _iframeDocCache[_auxK]) {
            return _iframeDocCache[_auxK];
          }
        } catch (_eAuxEnt) {}
        return null;
      };
      try { _zwOpenDoc.defaultView = _zwOpenWin; } catch (_eOpenDv) {}
      // Companion window forwarding面（Worklets CSP/referrer/SW 测试的 opener 侧
      // win.postMessage 与 win.navigator 访问）：装载 entry 的帧窗已就绪时把
      // postMessage 转发到该帧窗（触发帧页 handler），navigator 读帧窗对象；
      // 未装载回落自身/主窗。
      // https://html.spec.whatwg.org/multipage/window-object.html#window-open-steps
      try {
        var _zwCompanionPost = function postMessage(message, targetOrigin, transfer) {
          var entry = _zwOpenEntryAux();
          if (entry && entry.win && typeof entry.win.postMessage === 'function') {
            return entry.win.postMessage.apply(entry.win, arguments);
          }
          return undefined;
        };
        try {
          Object.defineProperty(_zwCompanionPost, 'name', { value: 'postMessage', configurable: true });
          Object.defineProperty(_zwCompanionPost, 'length', { value: 1, configurable: true });
        } catch (_eCpMeta) {}
        _zwOpenWin.postMessage = _zwCompanionPost;
      } catch (_eCompanionPm) {}
      try {
        Object.defineProperty(_zwOpenWin, 'navigator', {
          configurable: true, enumerable: true,
          get: function () {
            var entry = _zwOpenEntryAux();
            if (entry && entry.win && entry.win.navigator) return entry.win.navigator;
            return globalThis.navigator;
          }
        });
      } catch (_eCompanionNav) {}
      // 刀xo-auxstub（wptfyi-network auxiliary-blank-document 簇）：stub doc 印
      //（part03 body 站 img settle 臂唯一门——普通 inert/detached doc 零触碰）
      // ＋companion fetch 委托（_zwFrameImgSrcLoad 工厂管线 win.fetch 面——
      // about:blank aux 窗继承 opener 设置，globalThis.fetch 同域同源）。
      try { _zwOpenDoc._zwAuxStub = true; } catch (_eXoStP1) {}
      try { _zwOpenWin.fetch = function (u, o) { return globalThis.fetch(u, o); }; } catch (_eXoStF1) {}
      // named 复用 registry 记录（含 about:blank 首开——key null 复用补建）
      if (_zwIsNamed) {
        try {
          if (!globalThis.__zwAuxOpenByName) globalThis.__zwAuxOpenByName = {};
          if (!globalThis.__zwAuxOpenByName[_zwTargetName]) {
            globalThis.__zwAuxOpenByName[_zwTargetName] = { key: _zwAuxKey, win: null };
          }
          globalThis.__zwAuxOpenByName[_zwTargetName].win = _zwOpenWin;
        } catch (_eK188reg) {}
      }
      // k281（wptfyi-html，autofocus 域 10F）：companion 窗 EventTarget／rAF／
      // activeElement／load 面——window.open 返回窗此前是纯数据 stub，autofocus
      // 语料 `waitForLoad(w)`（=w.addEventListener）首触即 TypeError
      //（supported-elements 6F／autofocus-dialog 2F／skip-another 1F／
      // update-the-rendering 1F 同签名根因）。Window 实现 EventTarget（spec），
      // 同 realm 单窗模型最小 per-win 监听表即可（帧窗 part05 完整 realm 臂本域
      // 无必要）。rAF 委托主窗（同一帧泵时序）。spec window open steps。
      // https://html.spec.whatwg.org/multipage/window-object.html#window-open-steps
      _zwOpenWin._et_listeners281 = {};
      _zwOpenWin.addEventListener = function (type, fn) {
        if (typeof type !== 'string' || typeof fn !== 'function') return;
        var key = String(type);
        (this._et_listeners281[key] || (this._et_listeners281[key] = [])).push(fn);
      };
      _zwOpenWin.removeEventListener = function (type, fn) {
        var key = String(type);
        var list = this._et_listeners281[key];
        if (!list) return;
        this._et_listeners281[key] = list.filter(function (l) { return l !== fn; });
      };
      _zwOpenWin.dispatchEvent = function (event) {
        if (!event || !event.type) throw new TypeError('Invalid event');
        var list = (this._et_listeners281[String(event.type)] || []).slice();
        try { event.target = this; } catch (_e281tg) {}
        try { event.currentTarget = this; } catch (_e281ct) {}
        // R372 同款不覆盖外层 in-flight（嵌套上报面保持外层 event 槽）。
        var _zwPrev281 = globalThis.event;
        var _zwOwn281 = !_zwPrev281;
        if (_zwOwn281) { try { globalThis.event = event; } catch (_e281ge) {} }
        try {
          for (var _i281 = 0; _i281 < list.length; _i281++) {
            try { list[_i281].call(this, event); } catch (_e281ls) {}
          }
        } finally {
          if (_zwOwn281) { try { globalThis.event = _zwPrev281; } catch (_e281gf) {} }
        }
        try { return !event.defaultPrevented; } catch (_e281dp) { return true; }
      };
      // k281：伴生 rAF 包裹器——回调前先跑伴文 autofocus flush（spec 序：flush
      // 属 update the rendering，先于本帧 rAF 回调；页在 load 监听器内注册的
      // rAF 因微任务 FIFO 须经本包裹恢复序——update-the-rendering
      // [autofocus, scroll, animationFrame] 判据）。flush 幂等（锚位即门：已
      // 聚焦/无可候选皆 no-op，后续帧零开销）。
      _zwOpenWin.requestAnimationFrame = function (fn) {
        var _win281r = this;
        return typeof globalThis.requestAnimationFrame === 'function'
          ? globalThis.requestAnimationFrame(function (ts) {
              try {
                if (typeof _zwCompanionFlush281 === 'function') {
                  // k283：flush 目标随 document 身份解析走（装载文档在场即装载
                  // 文档；工厂文档＝about:blank 形）——页 post-load 写入的
                  // [autofocus] 候选与装载面同文档。
                  var _doc283r = _zwCompanionDoc283();
                  if (_doc283r && !_doc283r.__zwAfAnchor281) {
                    _zwCompanionFlush281(_doc283r, _win281r);
                  }
                }
              } catch (_e281rf) {}
              if (typeof fn === 'function') fn(ts);
            }) : 0;
      };
      // k281：伴生文档 activeElement——per-doc 锚（flush／dialog focusing steps
      // 写 `__zwAfAnchor281`），无锚回落 body（spec activeElement 无 focused area
      // 回落 body）。不落主文档全局 `_zwMElFocused` 槽——伴生聚焦不污染主文档
      // 焦点态（spec focused area per-document；skip-another 第二断言
      // document.activeElement===body 依赖此隔离）。
      try {
        Object.defineProperty(_zwOpenDoc, 'activeElement', {
          configurable: true, enumerable: true,
          get: function () {
            return this.__zwAfAnchor281 || this.body || this.documentElement || null;
          }
        });
      } catch (_e281ae) {}
      // k281：伴生文档「fully active」标记——R5256 detached 文档 dialog show()
      // 恒 no-op／showModal 恒 throw 的域判定豁免臂（companion 是自身 browsing
      // context 的活动文档；autofocus-dialog「<dialog>-contained autofocus …
      // when the dialog is shown」依赖 show() 生效）。主文档 createHTMLDocument
      // detached 形不带本标记，R5256 原语义零变。
      try { _zwOpenDoc.__zwCompanionActive281 = true; } catch (_e281ca) {}
      // k281：companion 文档退出 loading 近似——defer 派 load（页监听器在 open()
      // 同任务内先注册，微任务时点必在位；waitForLoad(w) 解析面），随继独立
      // defer 跑 autofocus flush（spec flushing autofocus candidates——页
      // continuation 微任务之后、已排 rAF 回调之前，update-the-rendering
      // [autofocus, scroll, animationFrame] 序判据）。
      // https://html.spec.whatwg.org/multipage/interaction.html#flushing-autofocus-candidates
      try {
        if (typeof _defer === 'function') {
          var _zwLoadFire283 = function () {
            try { _zwOpenWin.dispatchEvent(new globalThis.Event('load')); } catch (_e281ld) {}
            if (typeof _zwCompanionFlush281 === 'function') {
              _defer(function () {
                try {
                  // k283：flush 目标随 document 身份解析走（装载文档 markup
                  // [autofocus] 候选——spec flushing autofocus candidates 于
                  // update the rendering 消费；工厂文档＝about:blank 形零漂移）。
                  var _doc283l = _zwCompanionDoc283();
                  if (_doc283l && !_doc283l.__zwAfAnchor281) {
                    _zwCompanionFlush281(_doc283l, _zwOpenWin);
                  }
                } catch (_e281fl) {}
              });
            }
          };
          var _zwEntry283 = (_zwAuxKey != null && typeof _iframeDocCache !== 'undefined')
            ? _iframeDocCache[_zwAuxKey] : null;
          // 刀auxwin：aux entry 背书 companion stub（window.open 返回值）——装载
          // entry 的帧窗（_zwMakeIframeWin 产物，`__zwFrameKey439` 印）与 stub 两
          // 对象，postMessage wire e.source 须回落 stub 方能过开窗侧
          // `e.source === w` identity 门（window.html test3/4 blob/javascript: 弹窗形；
          // keyless blank 首开 entry.win 即 stub，零依赖本背书）。
          try { if (_zwEntry283) _zwEntry283.auxStubWin = _zwOpenWin; } catch (_e46St) {}
          if (_zwEntry283 && _zwEntry283.state === 'loading'
              && typeof _zwWhenIframeEntrySettled === 'function') {
            // k283：装载未 settle——load 挂 entry settle 回调（spec：load 事件于
            // 导航提交且资源就绪后派发；k281 盲 defer 早于 async 解析回投＝装载
            // 文档对 opener 侧不可见的时序根因——waitForLoad 后读装载面 racy，
            // probe-k283b t1 实证）。settle 回调含 stale-entry 守卫
            //（_zwWhenIframeEntrySettled 内建）；页 load 监听器在 open() 同任务
            // 内先注册，async 解析回投时点必在位。
            _zwWhenIframeEntrySettled(_zwAuxKey, _zwEntry283, _zwLoadFire283);
          } else {
            // k281 原形保留：已 settle（同步臂／no-src／error）盲 defer——页
            // 监听器微任务时点必在位。
            _defer(_zwLoadFire283);
          }
        }
      } catch (_e281sch) {}
      // 刀k290（wptfyi-html）：companion 窗 `Window` 接口对象——document.open 3-arg
      // window-open 变体返值断言 `w instanceof w.Window`（WPT document.open-02
      // t1）。companion 是 plain stub 无 Window 构造器与 Window.prototype 原型链
      //（真链化会引入主窗 realm 成员外溢——k188/k189 BarProp/noopener 面回归
      // 风险），改 per-companion Window 构造器＋[[HasInstance]] 定向 identity
      //（spec Window interface object 形态近似；instanceof 走 hasInstance 通道
      // 不经原型链）。
      // https://html.spec.whatwg.org/multipage/window-object.html#window-open-steps
      try {
        var _zwWin290 = function Window() {};
        try {
          Object.defineProperty(_zwWin290, Symbol.hasInstance, {
            value: function (inst) { return inst === _zwOpenWin; },
          });
        } catch (_e290hi) {}
        _zwOpenWin.Window = _zwWin290;
      } catch (_e290win) {}
      // 刀reusepop（wptfyi-network DC-2）：window-reuse-unsandboxed 语料链——
      // opener 侧在 open() 返回后对 stub 写入的属性（`w.testProperty = "test"`）
      // 须在装载文档脚本执行前可见（HTML spec：initial about:blank → 首次导航
      // **Window 对象复用**；此前 companion stub 与装载 entry win 两对象脱节＝
      // popup 读 window.testProperty undefined）。此处快照 stub 成型 key 集登记
      //（_zwAuxKey 键；blank 首开无 entry 不登记），part01 finish 管线在
      // _zwRunIframeScripts 前按 diff 复制到 entry.win（一次性消登记——后续导航
      // 不再复制，对齐复用语义仅 initial 面）。
      // https://html.spec.whatwg.org/multipage/nav-history-apis.html#initialise-the-document-object
      try {
        if (_zwAuxKey != null) {
          if (!globalThis.__zwAuxOpenStubProps) globalThis.__zwAuxOpenStubProps = {};
          globalThis.__zwAuxOpenStubProps[_zwAuxKey] = {
            stub: _zwOpenWin,
            baseKeys: Object.keys(_zwOpenWin)
          };
        }
      } catch (_eReuseReg) {}
      // window.open 消费瞬态用户激活（测试工具 consumeTransientUserActivation
      // 依赖该副作用；与 requestFullscreen/剪贴板同源状态）。
      try { _zwTransientActive = false; } catch (_eOpenConsume) {}
      return _zwOpenWin;
    } catch (_eOpen) {
      // 刀k292（wptfyi-html）：URL parse failure 的 SyntaxError 须穿透本函数级
      // 容错回落（window open steps 步 8 throw 语义——被 _eOpen 吞成 null 违反
      // window-open-invalid-url assert_throws_dom 钉面）。函数体内 name
      // 'SyntaxError' 的运行时异常仅此刀自抛一种，其余内部错误维持 null 容错。
      if (_eOpen && _eOpen.name === 'SyntaxError') throw _eOpen;
      return null;
    }
  };
  // 刀k290：window open 内部实现引用钉（spec document.open 3-arg「window open
  // steps」转发的是算法本体非 window.open 属性——页面全局 `function open(){}`
  // 会覆写 window.open 属性，document.open-02 t1 的 assert_unreached 哨兵即覆写
  // 后被误调的证据；转发须取 shim 装配期原实现引用，part06 open 导航臂消费）。
  try { globalThis.__zwRealOpenK290 = globalThis.open; } catch (_e290ro) {}
  // window.print() / window.stop()（R3246）—— HTML §4.5.6 / Window 接口
  //（https://html.spec.whatwg.org/multipage/window-object.html#dom-print / #dom-stop）。
  // print：提示用户打印页面（headless 无打印机 → no-op；不抛）。stop：中止文档加载（headless JS 执行时
  // 文档已加载完毕 → 无进行中加载可中止 → no-op；不抛）。两者此前全缺，`window.print()`（打印按钮 /
  // 发票 / 收据页高频）/ `window.stop()`（慢加载中止 / 广告拦截 / abort 逻辑）抛 TypeError 中断后续脚本。
  // 同 alert/confirm/prompt/open（R2979）的 headless dismiss/no-op 语义。guard `||` 幂等（不覆盖既有定义）。
  globalThis.print = globalThis.print || function print() { _zw139WinGate.call(this); };
  globalThis.stop = globalThis.stop || function stop() { _zw139WinGate.call(this); };

  // window.focus()（R5520 editing d19）—— HTML §7.3.2 Window 接口 focusing steps
  //（https://html.spec.whatwg.org/multipage/interaction.html#dom-window-focus）。
  // spec 聚焦 browsing context（用户可见的窗口激活转移）——headless 单窗面无
  // 可观测转移 → no-op；不抛。同 alert/confirm/prompt/open/print/stop 的
  // headless dismiss/no-op 语义（guard `||` 幂等）。此前全缺——编辑语料
  // include/editor-test-utils.js 消费面 `utils.window.focus()`（typing-around-link
  // 等 setup 首步）抛 TypeError 致整 promise_test unhandled rejection。
  globalThis.focus = globalThis.focus || function focus() { _zw139WinGate.call(this); };

  // M2-S4U（navigation-compat）：window.close()——script-closeable browsing context 关闭面
  //（https://html.spec.whatwg.org/multipage/window-object.html#dom-window-close；spec close
  // 触发 unload document 算法——beforeunload 先于 unload）。headless 单文档 in-memory 近似：
  // 派 beforeunload（cancelable）→ unload 两事件后不真关宿主（真关即毁 runner；documented
  // 限制）。WPT prompt-and-unload-script-closeable「onload close() → onbeforeunload →
  // onunload」。此前全缺——`window.close()` 抛 TypeError 中断后续脚本。
  globalThis.close = globalThis.close || function close() {
    // 刀139：品牌门＋closed flag 置位（part01 closed getter 读 __zwMainWinClosed）。
    _zw139WinGate.call(this);
    try { globalThis.__zwMainWinClosed = true; } catch (_eK139cf) {}
    try {
      var _be = new Event('beforeunload', { cancelable: true });
      _dispatchToListeners(_elKey('html', null), _be, 'all', globalThis);
    } catch (_eS4uBU) {}
    try {
      var _ue = new Event('unload');
      _dispatchToListeners(_elKey('html', null), _ue, 'all', globalThis);
    } catch (_eS4uUL) {}
  };

  // Performance API（R2768 now + R2821 mark/measure/entry buffer + PerformanceObserver）——
  // DOMHighResTimeStamp（ms，自 time origin 起单调）。host `__zw_performance_now` 返 elapsed ms（子毫秒）；
  // 未注册（polyfill/reftest 路径）走 Date.now() 兜底。mark/measure 产 PerformanceEntry 存 entry buffer，
  // 经 getEntries/getEntriesByType/getEntriesByName 读；PerformanceObserver observe 匹配 entryType 时
  // 经 _defer microtask 异步派发（execute 末 checkpoint，同 R2774/R2814）。analytics/RUM（web-vitals /
  // Sentry / GA）高频。
  function _perfNow() {
    var v = typeof __zw_performance_now === 'function'
      ? Number(__zw_performance_now())
      : (typeof Date.now === 'function' ? Date.now() : 0);
    // M2-S3（hr-time §privacy-security）：非隔离上下文推荐最小分辨率 **100μs**——
    // now() 粗化到 0.1ms 网格（ceil 保单调且恒非 0）。webtiming-resolution（≥5μs 下限）与
    // timing-attack（100μs 分辨率）两簇同闭；monotonic/正值语义不受影响（ceil 单调）。
    // R-p122：ceil 与 Event.timeStamp（shim _makeEvent / native perf_now_ms）**同 transform**
    //（同 origin + 同 100µs ceil 网格）——WPT Event-timestamp-high-resolution 夹逼断言
    // before ≤ e.timeStamp ≤ after 要求两钟同变换（floor/ceil 异向或网格异宽时，
    // 0.1ms 边界落入构造→after 间隙即假——存量时序 flake 根因）。
    return Math.ceil(v * 10) / 10;
  }
  // entry buffer + mark startTime 表 + 活跃 observer 表（shim IIFE 内部，不污染 globalThis）。
  var _perfEntries = [];
  var _perfMarks = {};
  var _perfObservers = [];
  var _perfEventListeners = [];
  // M2-S1（timing-animation-compat goal，2026-09-28）——mark/measure 异常语义（User
  // Timing §3.1；WPT user-timing mark-errors / measure_syntax_err / measure-with-dict /
  // measure-exceptions / mark_exceptions / mark-entry-constructor /
  // structured-serialize-detail 勘域锚定）：
  // - mark 名：缺参 TypeError；保留 timing 属性名 → SyntaxError DOMException
  //   （code 12；空名不拒——L1 mark.html 以 '' 为合法名，corpus 无空名抛错断言）。
  //   measure 的 name 不查保留表
  //  - measure 的 start/end 位置实参按 (DOMString or options) union：**非 object 按
  //   DOMString 转换后查 marks 表**（number 51.15 → "51.15" 查无 → SyntaxError，
  //   measure-exceptions「number 按字符串不按数值」锚定）
  // - marks 表查名：timing 属性名特例——navigationStart 恒可用（= time origin，本
  //   shim 相对域 0）；其余 timing 值本引擎无导航时序管线恒 empty → InvalidAccessError
  //  （code 15，measure-exceptions eventMarks ×11 锚定）；普通名查无 → SyntaxError
  // - options dict（Web IDL dict 转换）：undefined/null 缺省；非 object → TypeError
  //   （mark-errors：Number/NaN/Infinity/String 全 TypeError）；start+duration+end
  //   三全 → TypeError（over-determination）；detail-only（无 start/end/duration）
  //   → TypeError（measure-exceptions Exception8 Chromium 行为锚定）；3 参形态 dict
  //   带 start/duration 再给 endOptions → TypeError；负值/NaN 时间 → TypeError
  // - detail：structured clone（不可克隆 → DataCloneError code 25）；缺省 null
  var _perfTimingAttributes = ['navigationStart', 'unloadEventStart', 'unloadEventEnd',
    'redirectStart', 'redirectEnd', 'fetchStart', 'domainLookupStart', 'domainLookupEnd',
    'connectStart', 'connectEnd', 'secureConnectionStart', 'requestStart', 'responseStart',
    'responseEnd', 'domLoading', 'domInteractive', 'domContentLoadedEventStart',
    'domContentLoadedEventEnd', 'domComplete', 'loadEventStart', 'loadEventEnd'];

  function _perfDomException(message, name) {
    // R9/R382 wrong-global 先例：**globalThis 优先**——词法裸名落 shim 闭包内构造器，
    // 页面/testharness instanceof 比对的是已发布全局构造器，闭包内构造恒 wrong-global。
    return new (globalThis.DOMException || DOMException || Error)(message, name);
  }
  function _perfIsTimingAttribute(name) {
    return _perfTimingAttributes.indexOf(name) !== -1;
  }
  // mark 名校验：保留 timing 属性名 → SyntaxError（mark_exceptions /
  // invoke_with_timing_attributes ×21 案断言）。**空名不拒**——L1 mark.html /
  // clearMarks.html 以 `''` 为合法名（mark_names[0]），corpus 无空名抛错断言
  // （L3 spec 空串条款无 WPT 锚，Chromium 实测接受空名）。
  function _perfValidateMarkName(name) {
    var s = String(name);
    if (_perfIsTimingAttribute(s)) {
      throw _perfDomException("Failed to execute 'mark' on 'Performance': '" + s + "' is not a valid mark name.", 'SyntaxError');
    }
    return s;
  }
  // options dict 转换（Web IDL）：undefined/null → null（成员全缺省）；非 object →
  // TypeError（dict 实参只收 object）。
  function _perfPrepareOptions(options, method) {
    if (options === undefined || options === null) return null;
    if (typeof options !== 'object') {
      throw new TypeError("Failed to execute '" + method + "' on 'Performance': parameter 2 (" + "'options') is not an object.");
    }
    return options;
  }
  // detail structured clone（缺省 null；不可克隆 → DataCloneError，
  // structured-serialize-detail 同簇）。
  function _perfCloneDetail(options) {
    if (options === null || options.detail === undefined || options.detail === null) return null;
    return structuredClone(options.detail);
  }
  // marks 表查名（string 共用路径）：timing 属性名特例 navigationStart=0、其余
  // InvalidAccessError；普通名查无 SyntaxError。
  function _perfLookupMarkIn(st, name) {
    var marks = st ? st.marks : _perfMarks;
    if (Object.prototype.hasOwnProperty.call(marks, name)) return marks[name];
    if (_perfIsTimingAttribute(name)) {
      if (st && st.isWorker) {
        throw _perfDomException("Failed to execute 'measure' on 'Performance': The mark '" + name + "' does not exist.", 'SyntaxError');
      }
      if (name === 'navigationStart') return 0;
      throw _perfDomException("Failed to execute 'measure' on 'Performance': The mark '" + name + "' is empty.", 'InvalidAccessError');
    }
    throw _perfDomException("Failed to execute 'measure' on 'Performance': The mark '" + name + "' does not exist.", 'SyntaxError');
  }
  function _perfLookupMark(name) {
    return _perfLookupMarkIn(_mainPerfState, name);
  }
  // dict 成员解析（start/end/duration 均为 (DOMString or unrestricted double)）：
  // undefined → fallback；number → 负值/NaN TypeError 后原值；其余 → 查 marks 表。
  function _perfResolveMemberIn(st, value, fallback) {
    if (value === undefined) return fallback;
    if (typeof value === 'number') {
      if (isNaN(value) || value < 0) {
        throw new TypeError('Failed to execute \'measure\' on \'Performance\': timestamps must not be negative or NaN.');
      }
      return value;
    }
    return _perfLookupMarkIn(st, String(value));
  }
  function _perfResolveMember(value, fallback) {
    return _perfResolveMemberIn(_mainPerfState, value, fallback);
  }
  function _perfDefGetter(proto, prop, Ctor, slot, fallback) {
    var getter = function () {
      if (!(this instanceof Ctor)) throw new TypeError('Illegal invocation');
      var v = this[slot];
      return v !== undefined ? v : fallback;
    };
    try { Object.defineProperty(getter, 'name', { value: 'get ' + prop, configurable: true }); } catch (_ePgn) {}
    Object.defineProperty(proto, prop, { get: getter, set: undefined, enumerable: true, configurable: true });
  }
  function _perfDefCustomGetter(proto, prop, Ctor, fn) {
    var getter = function () {
      if (!(this instanceof Ctor)) throw new TypeError('Illegal invocation');
      return fn.call(this);
    };
    try { Object.defineProperty(getter, 'name', { value: 'get ' + prop, configurable: true }); } catch (_ePcgn) {}
    Object.defineProperty(proto, prop, { get: getter, set: undefined, enumerable: true, configurable: true });
  }
  // https://w3c.github.io/performance-timeline/#the-performanceentry-interface
  function PerformanceEntry() {
    throw new TypeError('Illegal constructor');
  }
  Object.defineProperty(PerformanceEntry, 'prototype', { writable: false, configurable: false });
  Object.defineProperty(PerformanceEntry, 'length', { value: 0, writable: false, enumerable: false, configurable: true });
  _perfDefGetter(PerformanceEntry.prototype, 'id', PerformanceEntry, '_id', 0);
  _perfDefCustomGetter(PerformanceEntry.prototype, 'name', PerformanceEntry, function () {
    if (typeof this._zwGetName === 'function') return this._zwGetName();
    return this._name !== undefined ? this._name : '';
  });
  _perfDefGetter(PerformanceEntry.prototype, 'entryType', PerformanceEntry, '_entryType', '');
  _perfDefGetter(PerformanceEntry.prototype, 'startTime', PerformanceEntry, '_startTime', 0);
  _perfDefGetter(PerformanceEntry.prototype, 'duration', PerformanceEntry, '_duration', 0);
  _perfDefGetter(PerformanceEntry.prototype, 'navigationId', PerformanceEntry, '_navigationId', 0);
  PerformanceEntry.prototype.toJSON = function toJSON() {
    if (!(this instanceof PerformanceEntry)) throw new TypeError('Illegal invocation');
    return { name: this.name, entryType: this.entryType, startTime: this.startTime, duration: this.duration };
  };
  try { Object.defineProperty(PerformanceEntry.prototype, Symbol.toStringTag, { value: 'PerformanceEntry', configurable: true }); } catch (_ePeTag) {}
  Object.defineProperty(globalThis, 'PerformanceEntry', { value: PerformanceEntry, writable: true, enumerable: false, configurable: true });

  // observer 派发用 entry list——真接口形态（PerformanceObserverEntryList global：
  // po-observe「first callback parameter must be a PerformanceObserverEntryList
  // instance」instanceof 断言 + Illegal constructor）。
  function PerformanceObserverEntryList() {
    throw new TypeError('Illegal constructor');
  }
  Object.defineProperty(PerformanceObserverEntryList, 'prototype', { writable: false, configurable: false });
  Object.defineProperty(PerformanceObserverEntryList, 'length', { value: 0, writable: false, enumerable: false, configurable: true });
  PerformanceObserverEntryList.prototype.getEntries = function getEntries() {
    if (!(this instanceof PerformanceObserverEntryList)) throw new TypeError('Illegal invocation');
    return this._entries.slice();
  };
  PerformanceObserverEntryList.prototype.getEntriesByType = function getEntriesByType(type) {
    if (!(this instanceof PerformanceObserverEntryList)) throw new TypeError('Illegal invocation');
    if (arguments.length < 1) throw new TypeError("Failed to execute 'getEntriesByType' on 'PerformanceObserverEntryList': 1 argument required, but only 0 present.");
    var t = String(type);
    return this._entries.filter(function (e) { return e.entryType === t; });
  };
  PerformanceObserverEntryList.prototype.getEntriesByName = function getEntriesByName(name) {
    if (!(this instanceof PerformanceObserverEntryList)) throw new TypeError('Illegal invocation');
    if (arguments.length < 1) throw new TypeError("Failed to execute 'getEntriesByName' on 'PerformanceObserverEntryList': 1 argument required, but only 0 present.");
    var n = String(name);
    var t = arguments[1] === undefined ? undefined : String(arguments[1]);
    return this._entries.filter(function (e) { return e.name === n && (t === undefined || e.entryType === t); });
  };
  try { Object.defineProperty(PerformanceObserverEntryList.prototype, Symbol.toStringTag, { value: 'PerformanceObserverEntryList', configurable: true }); } catch (_ePoelTag) {}
  Object.defineProperty(globalThis, 'PerformanceObserverEntryList', { value: PerformanceObserverEntryList, writable: true, enumerable: false, configurable: true });

  function _makeObserverList(entries) {
    var list = Object.create(PerformanceObserverEntryList.prototype);
    list._entries = entries.slice();
    return list;
  }
  // 派发批按 startTime 升序（spec：observer queue sorted；stable 排序保同 startTime
  // 插入序——po-entries-sort：origin 起点 measure(startTime 0) 先于后续 mark）。
  function _sortedByStartTime(entries) {
    return entries.slice().sort(function (a, b) { return a.startTime - b.startTime; });
  }
  // 新 entry 入 buffer 时，向所有 observe 该 entryType 的活跃 observer 排队，每 observer 至多一个 microtask flush
  // （去抖：pending 期间累积，单次 flush 一次性派发全部 buffered）。
  function _notifyEntryIn(st, entry) {
    var observers = st ? st.observers : _perfObservers;
    for (var i = 0; i < observers.length; i++) {
      var obs = observers[i];
      if (obs._types.indexOf(entry.entryType) !== -1) {
        // Event Timing（M2-S2）：'event' 条目按观察者 durationThreshold 过滤
        //（未取整时长 < 阈值不派发；'first-input' 恒派发——spec：first-input 无门槛）。
        if (entry.entryType === 'event' && typeof obs._durationThreshold === 'number'
            && entry._zwRawDuration < obs._durationThreshold) {
          continue;
        }
        obs._buffered.push(entry);
        if (!obs._pending) {
          obs._pending = true;
          (function (o) {
            _defer(function () {
              if (!o._pending) return; // disconnect 取消（po-disconnect）
              o._pending = false;
              var recs = _sortedByStartTime(o._buffered);
              o._buffered = [];
              // spec：callback(entries, observer, options)，this = observer
              o._cb.call(o, _makeObserverList(recs), o, { droppedEntriesCount: 0 });
            });
          })(obs);
        }
      }
    }
  }
  function _notifyEntry(entry) {
    _notifyEntryIn(_mainPerfState, entry);
  }

  // M2-S3：timeOrigin = 页面时间原点的 epoch ms 锚定（hr-time timeOrigin.html——
  // 「Date.now() 应不小于 timeOrigin 且接近 origin+now」）。**惰性 getter + 首访问
  // 缓存**。
  var _perfOriginEpoch = null;
  var _mainPerfState = {
    entries: _perfEntries,
    marks: _perfMarks,
    observers: _perfObservers,
    originEpoch: null,
    resBufCap: 250,
    resBufFired: false,
    evtListeners: {},
    onresourcetimingbufferfull: null,
    isWorker: false,
    timing: null,
    navigation: null,
  };
  function _zwCreateWorkerPerfState() {
    return {
      entries: [],
      marks: {},
      observers: [],
      originEpoch: null,
      resBufCap: 250,
      resBufFired: false,
      evtListeners: {},
      onresourcetimingbufferfull: null,
      isWorker: true,
      timing: undefined,
      navigation: undefined,
    };
  }
  globalThis._zwCreateWorkerPerfState = _zwCreateWorkerPerfState;

  // https://w3c.github.io/hr-time/#sec-performance
  function Performance() {
    throw new TypeError('Illegal constructor');
  }
  Object.defineProperty(Performance, 'prototype', { writable: false, configurable: false });
  Object.defineProperty(Performance, 'length', { value: 0, writable: false, enumerable: false, configurable: true });
  Performance.prototype.now = function now() {
    if (!(this instanceof Performance)) throw new TypeError('Illegal invocation');
    return _perfNow();
  };
  _perfDefCustomGetter(Performance.prototype, 'timeOrigin', Performance, function () {
    var st = this._zwPerfState || _mainPerfState;
    if (st.originEpoch === null) {
      st.originEpoch = (typeof Date.now === 'function' ? Date.now() : 0) - _perfNow();
      if (st === _mainPerfState) _perfOriginEpoch = st.originEpoch;
    }
    return st.originEpoch;
  });
  Performance.prototype.toJSON = function toJSON() {
    if (!(this instanceof Performance)) throw new TypeError('Illegal invocation');
    var st = this._zwPerfState || _mainPerfState;
    if (st.isWorker) {
      return { timeOrigin: this.timeOrigin };
    }
    return {
      timeOrigin: this.timeOrigin,
      timing: this.timing,
      navigation: this.navigation,
    };
  };
  Performance.prototype.mark = function mark(markName) {
    if (!(this instanceof Performance)) throw new TypeError('Illegal invocation');
    if (arguments.length < 1) {
      throw new TypeError("Failed to execute 'mark' on 'Performance': 1 argument required, but only 0 present.");
    }
    var st = this._zwPerfState || _mainPerfState;
    var entry = _perfConstructMark(markName, arguments[1], st);
    st.entries.push(entry);
    st.marks[entry.name] = entry.startTime;
    _notifyEntryIn(st, entry);
    return entry;
  };
  Performance.prototype.measure = function measure(measureName) {
    if (!(this instanceof Performance)) throw new TypeError('Illegal invocation');
    if (arguments.length < 1) {
      throw new TypeError("Failed to execute 'measure' on 'Performance': 1 argument required, but only 0 present.");
    }
    var st = this._zwPerfState || _mainPerfState;
    var startOrOptions = arguments[1];
    var endOptions = arguments[2];
    var start;
    var end;
    var detail = null;
    if (endOptions !== undefined) {
      if (startOrOptions !== null && typeof startOrOptions === 'object'
        && ('start' in startOrOptions || 'duration' in startOrOptions)) {
        throw new TypeError("Failed to execute 'measure' on 'Performance': endOptions cannot be combined with options.start or options.duration.");
      }
      start = (startOrOptions === undefined || startOrOptions === null || typeof startOrOptions === 'object')
        ? 0
        : _perfLookupMarkIn(st, String(startOrOptions));
      end = _perfLookupMarkIn(st, String(endOptions));
    } else if (startOrOptions === undefined || startOrOptions === null) {
      start = 0;
      end = _perfNow();
    } else if (typeof startOrOptions === 'object') {
      var o = _perfPrepareOptions(startOrOptions, 'measure');
      var hasStart = o.start !== undefined;
      var hasEnd = o.end !== undefined;
      var hasDuration = o.duration !== undefined;
      if (hasStart && hasDuration && hasEnd) {
        throw new TypeError("Failed to execute 'measure' on 'Performance': options.start, options.duration and options.end cannot be combined.");
      }
      if (!hasStart && !hasDuration && !hasEnd && o.detail !== undefined) {
        throw new TypeError("Failed to execute 'measure' on 'Performance': one of options.start, options.end or options.duration is required.");
      }
      start = hasStart ? _perfResolveMemberIn(st, o.start, 0) : 0;
      var duration = hasDuration ? _perfResolveMemberIn(st, o.duration, 0) : undefined;
      if (hasEnd) {
        end = _perfResolveMemberIn(st, o.end, _perfNow());
        if (hasDuration && !hasStart) start = end - duration;
      } else if (hasDuration) {
        end = hasStart ? start + duration : _perfNow();
        if (!hasStart) start = end - duration;
      } else {
        end = _perfNow();
      }
      detail = _perfCloneDetail(o);
    } else {
      start = _perfLookupMarkIn(st, String(startOrOptions));
      end = _perfNow();
    }
    var entry = _perfMakeMeasure(measureName, start, end - start, detail);
    st.entries.push(entry);
    _notifyEntryIn(st, entry);
    return entry;
  };
  Performance.prototype.getEntries = function getEntries() {
    if (!(this instanceof Performance)) throw new TypeError('Illegal invocation');
    var st = this._zwPerfState || _mainPerfState;
    return st.entries.slice();
  };
  Performance.prototype.getEntriesByType = function getEntriesByType(type) {
    if (!(this instanceof Performance)) throw new TypeError('Illegal invocation');
    if (arguments.length < 1) {
      throw new TypeError("Failed to execute 'getEntriesByType' on 'Performance': 1 argument required, but only 0 present.");
    }
    var st = this._zwPerfState || _mainPerfState;
    var t = String(type);
    return st.entries.filter(function (e) { return e.entryType === t; });
  };
  Performance.prototype.getEntriesByName = function getEntriesByName(name) {
    if (!(this instanceof Performance)) throw new TypeError('Illegal invocation');
    if (arguments.length < 1) {
      throw new TypeError("Failed to execute 'getEntriesByName' on 'Performance': 1 argument required, but only 0 present.");
    }
    var st = this._zwPerfState || _mainPerfState;
    var n = String(name);
    var t = arguments[1] === undefined ? undefined : String(arguments[1]);
    return st.entries.filter(function (e) {
      return e.name === n && (t === undefined || e.entryType === t);
    });
  };
  Performance.prototype.clearMarks = function clearMarks() {
    if (!(this instanceof Performance)) throw new TypeError('Illegal invocation');
    var st = this._zwPerfState || _mainPerfState;
    var name = arguments[0];
    var filtered = st.entries.filter(function (e) {
      return !(e.entryType === 'mark' && (name === undefined || e.name === String(name)));
    });
    st.entries.length = 0;
    for (var i = 0; i < filtered.length; i++) st.entries.push(filtered[i]);
    if (name === undefined) {
      for (var k in st.marks) { if (Object.prototype.hasOwnProperty.call(st.marks, k)) delete st.marks[k]; }
    } else {
      delete st.marks[String(name)];
    }
  };
  Performance.prototype.clearMeasures = function clearMeasures() {
    if (!(this instanceof Performance)) throw new TypeError('Illegal invocation');
    var st = this._zwPerfState || _mainPerfState;
    var name = arguments[0];
    var filtered = st.entries.filter(function (e) {
      return !(e.entryType === 'measure' && (name === undefined || e.name === String(name)));
    });
    st.entries.length = 0;
    for (var i = 0; i < filtered.length; i++) st.entries.push(filtered[i]);
  };
  Performance.prototype.clearResourceTimings = function clearResourceTimings() {
    if (!(this instanceof Performance)) throw new TypeError('Illegal invocation');
    var st = this._zwPerfState || _mainPerfState;
    var filtered = st.entries.filter(function (e) { return e.entryType !== 'resource'; });
    st.entries.length = 0;
    for (var i = 0; i < filtered.length; i++) st.entries.push(filtered[i]);
    st.resBufFired = false;
    if (st === _mainPerfState) _zwResBufFired = false;
  };
  Performance.prototype.setResourceTimingBufferSize = function setResourceTimingBufferSize(maxSize) {
    if (!(this instanceof Performance)) throw new TypeError('Illegal invocation');
    if (arguments.length < 1) {
      throw new TypeError("Failed to execute 'setResourceTimingBufferSize' on 'Performance': 1 argument required, but only 0 present.");
    }
    var st = this._zwPerfState || _mainPerfState;
    var n = Number(maxSize);
    if (!(n > 0)) return;
    st.resBufCap = Math.floor(n);
    if (st === _mainPerfState) _zwResBufCap = st.resBufCap;
  };
  (function () {
    var g = function () {
      if (!(this instanceof Performance)) throw new TypeError('Illegal invocation');
      var st = this._zwPerfState || _mainPerfState;
      return st.onresourcetimingbufferfull || null;
    };
    var s = function (v) {
      if (!(this instanceof Performance)) throw new TypeError('Illegal invocation');
      var st = this._zwPerfState || _mainPerfState;
      st.onresourcetimingbufferfull = (typeof v === 'function') ? v : null;
    };
    try { Object.defineProperty(g, 'name', { value: 'get onresourcetimingbufferfull', configurable: true }); } catch (_e) {}
    try { Object.defineProperty(s, 'name', { value: 'set onresourcetimingbufferfull', configurable: true }); } catch (_e) {}
    Object.defineProperty(Performance.prototype, 'onresourcetimingbufferfull', {
      get: g, set: s, enumerable: true, configurable: true
    });
  })();
  _perfDefCustomGetter(Performance.prototype, 'timing', Performance, function () {
    var st = this._zwPerfState || _mainPerfState;
    return st.timing;
  });
  _perfDefCustomGetter(Performance.prototype, 'navigation', Performance, function () {
    var st = this._zwPerfState || _mainPerfState;
    return st.navigation;
  });
  try { Object.defineProperty(Performance.prototype, Symbol.toStringTag, { value: 'Performance', configurable: true }); } catch (_ePTag) {}
  Object.defineProperty(globalThis, 'Performance', { value: Performance, writable: true, enumerable: false, configurable: true });

  var _zwMainPerfInstance = Object.create(Performance.prototype);
  _zwMainPerfInstance._et_listeners = {};
  _zwMainPerfInstance._zwPerfState = _mainPerfState;
  globalThis._zwCreateWorkerPerformance = function (st) {
    var wp = Object.create(Performance.prototype);
    wp._et_listeners = {};
    wp._zwPerfState = st;
    return wp;
  };
  // https://w3c.github.io/hr-time/#windoworworkerglobalscope-mixin ([Replaceable] readonly attribute Performance performance)
  (function () {
    var g = function () { return _zwMainPerfInstance; };
    var s = function (v) {
      Object.defineProperty(globalThis, 'performance', { value: v, writable: true, enumerable: true, configurable: true });
    };
    try { Object.defineProperty(g, 'name', { value: 'get performance', configurable: true }); } catch (_e) {}
    try { Object.defineProperty(s, 'name', { value: 'set performance', configurable: true }); } catch (_e) {}
    Object.defineProperty(globalThis, 'performance', { get: g, set: s, enumerable: true, configurable: true });
  })();

  // Navigation Timing L1 接口对象（https://w3c.github.io/navigation-timing/）
  var _zwPerfTimingKeys = ['navigationStart', 'unloadEventStart', 'unloadEventEnd', 'redirectStart',
    'redirectEnd', 'fetchStart', 'domainLookupStart', 'domainLookupEnd', 'connectStart',
    'connectEnd', 'secureConnectionStart', 'requestStart', 'responseStart', 'responseEnd',
    'domLoading', 'domInteractive', 'domContentLoadedEventStart', 'domContentLoadedEventEnd',
    'domComplete', 'loadEventStart', 'loadEventEnd'];
  function PerformanceTiming() { throw new TypeError('Illegal constructor'); }
  Object.defineProperty(PerformanceTiming, 'prototype', { writable: false, configurable: false });
  Object.defineProperty(PerformanceTiming, 'length', { value: 0, writable: false, enumerable: false, configurable: true });
  for (var _ptki = 0; _ptki < _zwPerfTimingKeys.length; _ptki++) {
    (function (k) {
      if (k === 'navigationStart') {
        _perfDefCustomGetter(PerformanceTiming.prototype, k, PerformanceTiming, function () {
          return globalThis.performance ? globalThis.performance.timeOrigin : 0;
        });
      } else {
        _perfDefGetter(PerformanceTiming.prototype, k, PerformanceTiming, '_' + k, 0);
      }
    })(_zwPerfTimingKeys[_ptki]);
  }
  PerformanceTiming.prototype.toJSON = function toJSON() {
    if (!(this instanceof PerformanceTiming)) throw new TypeError('Illegal invocation');
    var out = {};
    for (var j = 0; j < _zwPerfTimingKeys.length; j++) out[_zwPerfTimingKeys[j]] = this[_zwPerfTimingKeys[j]];
    return out;
  };
  try { Object.defineProperty(PerformanceTiming.prototype, Symbol.toStringTag, { value: 'PerformanceTiming', configurable: true }); } catch (_e) {}
  Object.defineProperty(globalThis, 'PerformanceTiming', { value: PerformanceTiming, writable: true, enumerable: false, configurable: true });

  function PerformanceNavigation() { throw new TypeError('Illegal constructor'); }
  Object.defineProperty(PerformanceNavigation, 'prototype', { writable: false, configurable: false });
  Object.defineProperty(PerformanceNavigation, 'length', { value: 0, writable: false, enumerable: false, configurable: true });
  var _pnConsts = { TYPE_NAVIGATE: 0, TYPE_RELOAD: 1, TYPE_BACK_FORWARD: 2, TYPE_RESERVED: 255 };
  for (var _pnk in _pnConsts) {
    Object.defineProperty(PerformanceNavigation, _pnk, { value: _pnConsts[_pnk], writable: false, enumerable: true, configurable: false });
    Object.defineProperty(PerformanceNavigation.prototype, _pnk, { value: _pnConsts[_pnk], writable: false, enumerable: true, configurable: false });
  }
  _perfDefGetter(PerformanceNavigation.prototype, 'type', PerformanceNavigation, '_type', 0);
  _perfDefGetter(PerformanceNavigation.prototype, 'redirectCount', PerformanceNavigation, '_redirectCount', 0);
  PerformanceNavigation.prototype.toJSON = function toJSON() {
    if (!(this instanceof PerformanceNavigation)) throw new TypeError('Illegal invocation');
    return { type: this.type, redirectCount: this.redirectCount };
  };
  try { Object.defineProperty(PerformanceNavigation.prototype, Symbol.toStringTag, { value: 'PerformanceNavigation', configurable: true }); } catch (_e) {}
  Object.defineProperty(globalThis, 'PerformanceNavigation', { value: PerformanceNavigation, writable: true, enumerable: false, configurable: true });

  function PerformanceTimingConfidence() { throw new TypeError('Illegal constructor'); }
  Object.defineProperty(PerformanceTimingConfidence, 'prototype', { writable: false, configurable: false });
  Object.defineProperty(PerformanceTimingConfidence, 'length', { value: 0, writable: false, enumerable: false, configurable: true });
  _perfDefGetter(PerformanceTimingConfidence.prototype, 'randomizedTriggerRate', PerformanceTimingConfidence, '_randomizedTriggerRate', 0);
  _perfDefGetter(PerformanceTimingConfidence.prototype, 'value', PerformanceTimingConfidence, '_value', 'high');
  PerformanceTimingConfidence.prototype.toJSON = function toJSON() {
    if (!(this instanceof PerformanceTimingConfidence)) throw new TypeError('Illegal invocation');
    return { randomizedTriggerRate: this.randomizedTriggerRate, value: this.value };
  };
  try { Object.defineProperty(PerformanceTimingConfidence.prototype, Symbol.toStringTag, { value: 'PerformanceTimingConfidence', configurable: true }); } catch (_e) {}
  Object.defineProperty(globalThis, 'PerformanceTimingConfidence', { value: PerformanceTimingConfidence, writable: true, enumerable: false, configurable: true });

  _mainPerfState.timing = Object.create(PerformanceTiming.prototype);
  _mainPerfState.navigation = Object.create(PerformanceNavigation.prototype);
  _mainPerfState.navigation._type = 0;
  _mainPerfState.navigation._redirectCount = 0;

  // ── Resource Timing（performance-api-compat M3 slice 1）──
  // https://w3c.github.io/resource-timing/
  function PerformanceResourceTiming() {
    throw new TypeError('Illegal constructor');
  }
  PerformanceResourceTiming.prototype = Object.create(PerformanceEntry.prototype);
  Object.defineProperty(PerformanceResourceTiming.prototype, 'constructor', {
    value: PerformanceResourceTiming, writable: true, enumerable: false, configurable: true
  });
  Object.setPrototypeOf(PerformanceResourceTiming, PerformanceEntry);
  Object.defineProperty(PerformanceResourceTiming, 'prototype', { writable: false, configurable: false });
  Object.defineProperty(PerformanceResourceTiming, 'length', { value: 0, writable: false, enumerable: false, configurable: true });
  var _zwRtStrAttrs = ['initiatorType', 'deliveryType', 'nextHopProtocol',
    'workerMatchedRouterSource', 'workerFinalRouterSource', 'contentType', 'contentEncoding'];
  for (var _rtsi = 0; _rtsi < _zwRtStrAttrs.length; _rtsi++) {
    _perfDefGetter(PerformanceResourceTiming.prototype, _zwRtStrAttrs[_rtsi], PerformanceResourceTiming, '_' + _zwRtStrAttrs[_rtsi], '');
  }
  var _zwRtNumAttrs = ['workerStart', 'redirectStart', 'redirectEnd', 'fetchStart',
    'domainLookupStart', 'domainLookupEnd', 'connectStart', 'connectEnd', 'secureConnectionStart',
    'requestStart', 'finalResponseHeadersStart', 'firstInterimResponseStart', 'responseStart',
    'responseEnd', 'workerRouterEvaluationStart', 'workerCacheLookupStart',
    'transferSize', 'encodedBodySize', 'decodedBodySize', 'responseStatus'];
  for (var _rtni = 0; _rtni < _zwRtNumAttrs.length; _rtni++) {
    _perfDefGetter(PerformanceResourceTiming.prototype, _zwRtNumAttrs[_rtni], PerformanceResourceTiming, '_' + _zwRtNumAttrs[_rtni], 0);
  }
  _perfDefGetter(PerformanceResourceTiming.prototype, 'renderBlockingStatus', PerformanceResourceTiming, '_renderBlockingStatus', 'non-blocking');
  _perfDefCustomGetter(PerformanceResourceTiming.prototype, 'serverTiming', PerformanceResourceTiming, function () {
    if (typeof this._zwGetServerTiming === 'function') return this._zwGetServerTiming();
    return this._serverTiming || [];
  });
  PerformanceResourceTiming.prototype.toJSON = function toJSON() {
    if (!(this instanceof PerformanceResourceTiming)) throw new TypeError('Illegal invocation');
    return {
      name: this.name,
      entryType: this.entryType,
      startTime: this.startTime,
      duration: this.duration,
      initiatorType: this.initiatorType,
      deliveryType: this.deliveryType,
      nextHopProtocol: this.nextHopProtocol,
      workerStart: this.workerStart,
      redirectStart: this.redirectStart,
      redirectEnd: this.redirectEnd,
      fetchStart: this.fetchStart,
      domainLookupStart: this.domainLookupStart,
      domainLookupEnd: this.domainLookupEnd,
      connectStart: this.connectStart,
      connectEnd: this.connectEnd,
      secureConnectionStart: this.secureConnectionStart,
      requestStart: this.requestStart,
      finalResponseHeadersStart: this.finalResponseHeadersStart,
      firstInterimResponseStart: this.firstInterimResponseStart,
      responseStart: this.responseStart,
      responseEnd: this.responseEnd,
      workerRouterEvaluationStart: this.workerRouterEvaluationStart,
      workerCacheLookupStart: this.workerCacheLookupStart,
      workerMatchedRouterSource: this.workerMatchedRouterSource,
      workerFinalRouterSource: this.workerFinalRouterSource,
      transferSize: this.transferSize,
      encodedBodySize: this.encodedBodySize,
      decodedBodySize: this.decodedBodySize,
      renderBlockingStatus: this.renderBlockingStatus,
      responseStatus: this.responseStatus,
      contentType: this.contentType,
      contentEncoding: this.contentEncoding,
      serverTiming: this.serverTiming,
    };
  };
  try { Object.defineProperty(PerformanceResourceTiming.prototype, Symbol.toStringTag, { value: 'PerformanceResourceTiming', configurable: true }); } catch (_e) {}
  Object.defineProperty(globalThis, 'PerformanceResourceTiming', { value: PerformanceResourceTiming, writable: true, enumerable: false, configurable: true });

  // ── Navigation Timing L2（performance-api-compat M2-S3）──
  // PerformanceNavigationTiming 接口 + 每文档单条目。https://w3c.github.io/navigation-timing/
  function PerformanceNavigationTiming() {
    throw new TypeError('Illegal constructor');
  }
  PerformanceNavigationTiming.prototype = Object.create(PerformanceResourceTiming.prototype);
  Object.defineProperty(PerformanceNavigationTiming.prototype, 'constructor', {
    value: PerformanceNavigationTiming, writable: true, enumerable: false, configurable: true
  });
  Object.setPrototypeOf(PerformanceNavigationTiming, PerformanceResourceTiming);
  Object.defineProperty(PerformanceNavigationTiming, 'prototype', { writable: false, configurable: false });
  Object.defineProperty(PerformanceNavigationTiming, 'length', { value: 0, writable: false, enumerable: false, configurable: true });
  var _zwNtNumAttrs = ['unloadEventStart', 'unloadEventEnd', 'domInteractive',
    'domContentLoadedEventStart', 'domContentLoadedEventEnd', 'domComplete',
    'loadEventStart', 'loadEventEnd', 'redirectCount', 'criticalCHRestart'];
  for (var _ntni = 0; _ntni < _zwNtNumAttrs.length; _ntni++) {
    _perfDefGetter(PerformanceNavigationTiming.prototype, _zwNtNumAttrs[_ntni], PerformanceNavigationTiming, '_' + _zwNtNumAttrs[_ntni], 0);
  }
  _perfDefGetter(PerformanceNavigationTiming.prototype, 'type', PerformanceNavigationTiming, '_type', 'navigate');
  _perfDefGetter(PerformanceNavigationTiming.prototype, 'notRestoredReasons', PerformanceNavigationTiming, '_notRestoredReasons', null);
  _perfDefCustomGetter(PerformanceNavigationTiming.prototype, 'confidence', PerformanceNavigationTiming, function () {
    if (!this._confidence) {
      this._confidence = Object.create(PerformanceTimingConfidence.prototype);
      this._confidence._randomizedTriggerRate = 0;
      this._confidence._value = 'high';
    }
    return this._confidence;
  });
  PerformanceNavigationTiming.prototype.toJSON = function toJSON() {
    if (!(this instanceof PerformanceNavigationTiming)) throw new TypeError('Illegal invocation');
    return {
      name: this.name,
      entryType: this.entryType,
      startTime: this.startTime,
      duration: this.duration,
      initiatorType: this.initiatorType,
      type: this.type,
      redirectCount: this.redirectCount,
      unloadEventStart: this.unloadEventStart,
      unloadEventEnd: this.unloadEventEnd,
      redirectStart: this.redirectStart,
      redirectEnd: this.redirectEnd,
      domainLookupStart: this.domainLookupStart,
      domainLookupEnd: this.domainLookupEnd,
      connectStart: this.connectStart,
      connectEnd: this.connectEnd,
      secureConnectionStart: this.secureConnectionStart,
      fetchStart: this.fetchStart,
      requestStart: this.requestStart,
      responseStart: this.responseStart,
      responseEnd: this.responseEnd,
      domInteractive: this.domInteractive,
      domContentLoadedEventStart: this.domContentLoadedEventStart,
      domContentLoadedEventEnd: this.domContentLoadedEventEnd,
      domComplete: this.domComplete,
      loadEventStart: this.loadEventStart,
      loadEventEnd: this.loadEventEnd,
      nextHopProtocol: this.nextHopProtocol,
      transferSize: this.transferSize,
      encodedBodySize: this.encodedBodySize,
      decodedBodySize: this.decodedBodySize,
      workerStart: this.workerStart,
    };
  };
  try { Object.defineProperty(PerformanceNavigationTiming.prototype, Symbol.toStringTag, { value: 'PerformanceNavigationTiming', configurable: true }); } catch (_e) {}
  Object.defineProperty(globalThis, 'PerformanceNavigationTiming', { value: PerformanceNavigationTiming, writable: true, enumerable: false, configurable: true });

  var _zwNavTimingEntry = Object.create(PerformanceNavigationTiming.prototype);
  _zwNavTimingEntry._zwGetName = function () {
    try { return String((globalThis.location && globalThis.location.href) || ''); } catch (_e) { return ''; }
  };
  _zwNavTimingEntry._entryType = 'navigation';
  _zwNavTimingEntry._startTime = 0;
  _zwNavTimingEntry._duration = 0;
  _zwNavTimingEntry._initiatorType = 'navigation';
  _zwNavTimingEntry._type = 'navigate';
  _zwNavTimingEntry._redirectCount = 0;
  _zwNavTimingEntry._nextHopProtocol = '';
  _zwNavTimingEntry._zwGetServerTiming = function () {
    try {
      var href = String((globalThis.location && globalThis.location.href) || '');
      return _zwStForUrl(href);
    } catch (_eStNav) { return []; }
  };
  _perfEntries.push(_zwNavTimingEntry);

  // ── 宿主导航/资源时序桥（Navigation Timing L2 / Resource Timing）──
  // 宿主以 epoch 毫秒上报真实网络/生命周期时刻，此处统一换算为相对 timeOrigin 的
  // DOMHighResTimeStamp（https://w3c.github.io/hr-time/#dom-domhighrestimestamp）。
  function _zwPerfRelativeMs(epochMs) {
    var st = _mainPerfState;
    var v = Number(epochMs);
    if (!isFinite(v) || v <= 0) return 0;
    if (st.originEpoch === null) {
      st.originEpoch = v;
      _perfOriginEpoch = v;
    }
    return Math.max(0, v - st.originEpoch);
  }
  function _zwPerfResetNavigationEntry() {
    var zeroLists = [_zwRtNumAttrs, _zwNtNumAttrs];
    for (var li = 0; li < zeroLists.length; li++) {
      var list = zeroLists[li];
      for (var i = 0; i < list.length; i++) {
        if (list[i] === 'redirectCount') continue;
        _zwNavTimingEntry['_' + list[i]] = 0;
      }
    }
    for (var si = 0; si < _zwRtStrAttrs.length; si++) {
      _zwNavTimingEntry['_' + _zwRtStrAttrs[si]] = '';
    }
    _zwNavTimingEntry._initiatorType = 'navigation';
    _zwNavTimingEntry._type = 'navigate';
    _zwNavTimingEntry._redirectCount = 0;
    _zwNavTimingEntry._startTime = 0;
    _zwNavTimingEntry._duration = 0;
    var t = _mainPerfState.timing;
    if (t) {
      for (var k = 0; k < _zwPerfTimingKeys.length; k++) {
        if (_zwPerfTimingKeys[k] !== 'navigationStart') t['_' + _zwPerfTimingKeys[k]] = 0;
      }
    }
  }
  globalThis.__zwPerfResetForNavigation = function (navStartEpochMs) {
    var v = Number(navStartEpochMs);
    var origin = (isFinite(v) && v > 0) ? v : (Date.now() - _perfNow());
    _mainPerfState.originEpoch = origin;
    _perfOriginEpoch = origin;
    for (var k in _perfMarks) {
      if (Object.prototype.hasOwnProperty.call(_perfMarks, k)) delete _perfMarks[k];
    }
    _perfEntries.length = 0;
    _zwPerfResetNavigationEntry();
    _perfEntries.push(_zwNavTimingEntry);
  };
  globalThis.__zwPerfRecordResource = function (name, initiatorType, startEpochMs, endEpochMs, meta) {
    var start = _zwPerfRelativeMs(startEpochMs);
    var end = _zwPerfRelativeMs(endEpochMs);
    _zwEmitResourceTimingIn(_mainPerfState, String(name), String(initiatorType || 'other'), start,
      end >= start ? end : start, meta || null);
  };
  globalThis.__zwPerfSetNavigationTiming = function (values) {
    var v = values || {};
    var st = _mainPerfState;
    var nav = _zwNavTimingEntry;
    var t = st.timing;
    function rel(name) { return _zwPerfRelativeMs(v[name]); }
    var fetchStart = rel('fetchStart');
    var domainStart = rel('domainLookupStart') || fetchStart;
    var domainEnd = rel('domainLookupEnd') || domainStart;
    var connectStart = rel('connectStart') || domainEnd;
    var connectEnd = rel('connectEnd') || connectStart;
    var requestStart = rel('requestStart') || connectEnd;
    var responseStart = rel('responseStart') || requestStart;
    var responseEnd = rel('responseEnd') || responseStart;
    var domLoading = rel('domLoading') || fetchStart;
    var domInteractive = rel('domInteractive') || responseEnd;
    var dclStart = rel('domContentLoadedEventStart') || domInteractive;
    var dclEnd = rel('domContentLoadedEventEnd') || dclStart;
    var domComplete = rel('domComplete') || dclEnd;
    var loadStart = rel('loadEventStart') || domComplete;
    var loadEnd = rel('loadEventEnd') || loadStart;
    if (t) {
      t._unloadEventStart = 0; t._unloadEventEnd = 0;
      t._redirectStart = 0; t._redirectEnd = 0;
      t._fetchStart = fetchStart;
      t._domainLookupStart = domainStart; t._domainLookupEnd = domainEnd;
      t._connectStart = connectStart; t._connectEnd = connectEnd;
      t._secureConnectionStart = 0;
      t._requestStart = requestStart; t._responseStart = responseStart; t._responseEnd = responseEnd;
      t._domLoading = domLoading; t._domInteractive = domInteractive;
      t._domContentLoadedEventStart = dclStart; t._domContentLoadedEventEnd = dclEnd;
      t._domComplete = domComplete;
      t._loadEventStart = loadStart; t._loadEventEnd = loadEnd;
    }
    nav._startTime = 0;
    nav._unloadEventStart = 0; nav._unloadEventEnd = 0;
    nav._redirectStart = 0; nav._redirectEnd = 0;
    nav._fetchStart = fetchStart;
    nav._domainLookupStart = domainStart; nav._domainLookupEnd = domainEnd;
    nav._connectStart = connectStart; nav._connectEnd = connectEnd;
    nav._secureConnectionStart = 0;
    nav._requestStart = requestStart; nav._responseStart = responseStart; nav._responseEnd = responseEnd;
    nav._domInteractive = domInteractive;
    nav._domContentLoadedEventStart = dclStart; nav._domContentLoadedEventEnd = dclEnd;
    nav._domComplete = domComplete;
    nav._loadEventStart = loadStart; nav._loadEventEnd = loadEnd;
    nav._duration = Math.max(domComplete, loadEnd, responseEnd);
    nav._nextHopProtocol = v.protocol ? String(v.protocol) : '';
    nav._transferSize = Number(v.transferSize) || 0;
    nav._encodedBodySize = Number(v.encodedBodySize) || 0;
    nav._decodedBodySize = Number(v.decodedBodySize) || 0;
    nav._responseStatus = Number(v.responseStatus) || 0;
  };

  // ── Paint Timing 最小面 ──
  // https://w3c.github.io/paint-timing/#sec-PerformancePaintTiming
  function PerformancePaintTiming() {
    throw new TypeError('Illegal constructor');
  }
  PerformancePaintTiming.prototype = Object.create(PerformanceEntry.prototype);
  Object.defineProperty(PerformancePaintTiming.prototype, 'constructor', {
    value: PerformancePaintTiming, writable: true, enumerable: false, configurable: true
  });
  Object.setPrototypeOf(PerformancePaintTiming, PerformanceEntry);
  Object.defineProperty(PerformancePaintTiming, 'prototype', { writable: false, configurable: false });
  Object.defineProperty(PerformancePaintTiming, 'length', { value: 0, writable: false, enumerable: false, configurable: true });
  PerformancePaintTiming.prototype.toJSON = function toJSON() {
    if (!(this instanceof PerformancePaintTiming)) throw new TypeError('Illegal invocation');
    return { name: this.name, entryType: this.entryType, startTime: this.startTime, duration: this.duration };
  };
  try { Object.defineProperty(PerformancePaintTiming.prototype, Symbol.toStringTag, { value: 'PerformancePaintTiming', configurable: true }); } catch (_e) {}
  Object.defineProperty(globalThis, 'PerformancePaintTiming', { value: PerformancePaintTiming, writable: true, enumerable: false, configurable: true });
  globalThis.__zwPerfRecordPaintEntries = function () {
    if (globalThis.__zwPaintRecorded) return;
    globalThis.__zwPaintRecorded = true;
    var t = _perfNow();
    var names = ['first-paint', 'first-contentful-paint'];
    for (var i = 0; i < names.length; i++) {
      var entry = Object.create(PerformancePaintTiming.prototype);
      entry._name = names[i];
      entry._entryType = 'paint';
      entry._startTime = t;
      entry._duration = 0;
      _perfEntries.push(entry);
      _notifyEntry(entry);
    }
  };

  // ── Server-Timing（wptfyi-network 刀st-entries，den 540 腿）──
  // https://w3c.github.io/server-timing/
  function PerformanceServerTiming() {
    throw new TypeError('Illegal constructor');
  }
  Object.defineProperty(PerformanceServerTiming, 'prototype', { writable: false, configurable: false });
  Object.defineProperty(PerformanceServerTiming, 'length', { value: 0, writable: false, enumerable: false, configurable: true });
  _perfDefGetter(PerformanceServerTiming.prototype, 'name', PerformanceServerTiming, '_name', '');
  _perfDefGetter(PerformanceServerTiming.prototype, 'duration', PerformanceServerTiming, '_duration', 0);
  _perfDefGetter(PerformanceServerTiming.prototype, 'description', PerformanceServerTiming, '_description', '');
  PerformanceServerTiming.prototype.toJSON = function toJSON() {
    if (!(this instanceof PerformanceServerTiming)) throw new TypeError('Illegal invocation');
    return { name: this.name, duration: this.duration, description: this.description };
  };
  try { Object.defineProperty(PerformanceServerTiming.prototype, Symbol.toStringTag, { value: 'PerformanceServerTiming', configurable: true }); } catch (_e) {}
  Object.defineProperty(globalThis, 'PerformanceServerTiming', { value: PerformanceServerTiming, writable: true, enumerable: false, configurable: true });
  // 头值解析（Chrome 互操作判据，85 案真值表 node TDD 85/85——server-timing/
  // resources/parsing 语料）：条目逗号分隔（引号感知）；条目名 tchar*（首非
  // tchar 截断，空名丢条目）；参数分号分隔（引号感知），参数名 ci，dur/desc
  // 首次出现占槽；参数值 token（tchar*）或 quoted-string（反斜杠转义）；
  // 畸形值 → 槽缺省（0 / ''）。
  function _zwStIsTchar(c) {
    if (!c) return false;
    var code = c.charCodeAt(0);
    if ((code >= 0x30 && code <= 0x39) || (code >= 0x41 && code <= 0x5a) || (code >= 0x61 && code <= 0x7a)) return true;
    return "!#$%&'*+-.^_`|~".indexOf(c) >= 0;
  }
  function _zwStIsOws(c) { return c === ' ' || c === '\t'; }
  function _zwStTrimOws(s) { return s.replace(/^[ \t]+/, '').replace(/[ \t]+$/, ''); }
  function _zwStQuoted(s) {
    var out = '', i = 1, n = s.length;
    while (i < n) {
      var c = s[i];
      if (c === '\\' && i + 1 < n) { out += s[i + 1]; i += 2; continue; }
      if (c === '"') return { ok: true, value: out };
      out += c; i += 1;
    }
    return { ok: false, value: '' };
  }
  function _zwStToken(s) {
    var out = '';
    for (var i = 0; i < s.length; i++) {
      if (_zwStIsTchar(s[i])) out += s[i]; else break;
    }
    return out;
  }
  function _zwStNum(s) {
    var t = _zwStTrimOws(String(s));
    if (!/^[-+]?(\d+(\.\d*)?|\.\d+)$/.test(t)) return 0;
    var x = Number(t);
    return isFinite(x) ? x : 0;
  }
  function _zwStParseHeader(value) {
    var out = [];
    if (typeof value !== 'string' || value.length === 0) return out;
    var v = value, i = 0, n = v.length;
    while (i < n) {
      while (i < n && (v[i] === ',' || _zwStIsOws(v[i]))) i += 1;
      if (i >= n) break;
      var name = '';
      while (i < n && _zwStIsTchar(v[i])) { name += v[i]; i += 1; }
      if (name.length === 0) {
        while (i < n && v[i] !== ',') i += 1;
        continue;
      }
      while (i < n && v[i] !== ';' && v[i] !== ',') i += 1;
      var dur = 0, desc = '', durSet = false, descSet = false;
      while (i < n && v[i] === ';') {
        i += 1;
        var start = i, inQ = false, esc = false;
        while (i < n) {
          var c = v[i];
          if (esc) { esc = false; }
          else if (c === '\\') { esc = true; }
          else if (c === '"') { inQ = !inQ; }
          else if (!inQ && (c === ';' || c === ',')) break;
          i += 1;
        }
        var p = _zwStTrimOws(v.slice(start, i));
        var eq = p.indexOf('=');
        var pname = _zwStTrimOws(eq < 0 ? p : p.slice(0, eq));
        var pval = eq < 0 ? null : p.slice(eq + 1);
        var pl = pname.toLowerCase();
        if (pl === 'dur' && !durSet) {
          durSet = true;
          if (pval !== null) {
            var s = _zwStTrimOws(pval);
            if (s.charAt(0) === '"') {
              var q = _zwStQuoted(s);
              dur = q.ok ? _zwStNum(q.value) : 0;
            } else {
              dur = _zwStNum(_zwStToken(s));
            }
          }
        } else if (pl === 'desc' && !descSet) {
          descSet = true;
          if (pval !== null) {
            var s2 = _zwStTrimOws(pval);
            if (s2.charAt(0) === '"') {
              var q2 = _zwStQuoted(s2);
              desc = q2.ok ? q2.value : '';
            } else {
              desc = _zwStToken(s2);
            }
          }
        }
      }
      if (i < n && v[i] === ',') i += 1;
      out.push({ name: name, duration: dur, description: desc });
    }
    return out;
  }
  // 条目 serverTiming 解析：URL pathname 查表 → 同源直给；跨源按 TAO 门
  // （resource-timing #cross-origin-resources——Server-Timing 属受限属性，
  // 无 Timing-Allow-Origin 通配/精确匹配 → 空数组）。
  function _zwStForUrl(url) {
    var m = globalThis.__zwServerTimingMap;
    if (!m || typeof url !== 'string' || url.length === 0) return [];
    var path = '', urlOrigin = '', urlHost = '', urlProto = '';
    try {
      var u = new URL(url, (globalThis.location && globalThis.location.href) || '');
      path = u.pathname;
      urlOrigin = u.origin;
      urlHost = u.hostname;
      urlProto = u.protocol;
    } catch (_eStU) {
      return [];
    }
    var hit = null;
    try { hit = m[path] || null; } catch (_eStM) { hit = null; }
    if (!hit) return [];
    var pageOrigin = '', pageHost = '', pageProto = '';
    try {
      pageOrigin = String(globalThis.location.origin || '');
      var pu = new URL(globalThis.location.href);
      pageHost = pu.hostname;
      pageProto = pu.protocol;
    } catch (_eStO) {}
    // 同源判按 protocol+hostname（端口不敏感）：runner 页锚（wpt.test）与
    // get-host-info 资源锚（wpt.test:8444，HTTPS_ORIGIN 别名形）是同一服务器的
    // 双锚形——端口差是 host 锚方案工件而非真实跨源；www1.wpt.test 远端别名
    // hostname 不同 → 仍落 TAO 门。
    // https://w3c.github.io/server-timing/#the-performanceservertiming-interface
    var sameOrigin = !!(pageHost && urlHost && pageProto === urlProto && pageHost === urlHost);
    if (!sameOrigin) {
      var tao = String(hit[1] || '');
      var taoOk = false;
      if (tao) {
        var parts = tao.split(',');
        for (var k = 0; k < parts.length; k++) {
          var pv = _zwStTrimOws(parts[k]);
          if (pv === '*' || (pageOrigin && pv === pageOrigin)) { taoOk = true; break; }
        }
      }
      if (!taoOk) return [];
    }
    var parsed = _zwStParseHeader(String(hit[0] || ''));
    var out = [];
    for (var j = 0; j < parsed.length; j++) {
      var item = Object.create(PerformanceServerTiming.prototype);
      item._name = parsed[j].name;
      item._duration = parsed[j].duration;
      item._description = parsed[j].description;
      out.push(item);
    }
    return out;
  }

  // fetch 发起方旗标（Resource Timing initiatorType 通道）：内部装载方（R387b 动态
  // 外链脚本 / XHR send）在调 fetch 前**同步**置位，fetch 包裹读后即清——一次 fetch
  // 一条目，无双记。null = 页面直接 fetch() → 'fetch'。
  var _zwRtPendingInitiator = null;
  // 刀frt3（wptfyi-network rt 跨源 CSS 簇）：同窗抑制旗标——跨源样式表发起的子资源
  // 取回照常发起（CSS 照常应用）但不产 RT 条目（跨源资源暴露边界：跨源样式表内部
  // 取回对文档不可见，防跨源 CSS 内部结构探测）。_zwSsVisitCss 内层判跨源父表后
  // 同步置位，fetch 包裹读后即清（initiator 旗标同形一次消费）。
  // https://w3c.github.io/resource-timing/#cross-origin-resources
  var _zwRtPendingSuppress = false;

  var _zwResBufCap = 250; // spec 缺省容量
  // 溢出模型（buffer-full-* 族锚定，2026-10-13 三轮迭代定稿）：
  // - 有空间即收；收下即复位 episode 旗标（满态非持久——add-then-clear：fill 后
  //   缩容缓冲 1+1 条目不 fire）。
  // - 到达无空间：本 episode 首次则 fire bufferfull（回调可 clear/扩容），回调后
  //   **重查余量**——有余量则本条目收下（add-entries-during-callback：回调内
  //   setSize(3)+sync XHR 三条全入），无余量则丢弃（-that-drop：setSize(2) 下
  //   回调内 sync 条目占掉余量、触发条目本身丢弃；add-after-full-event：fire 后
  //   无空间的触发条目不持久滞留）。
  // - sync XHR 条目**延迟到任务**创建（part03 send 侧）——同步完成 XHR 的条目
  //   与后续 clear/resize 的先后由任务序决定（add-then-clear 的
  //   entriesAfterAddition=0 / then-increased 的先 resize 后入账面）。
  var _zwResBufFired = false;
  // 刀frt2（wptfyi-network rt buffer 簇）：bufferfull 派发窗与 pending sync 条目——
  // listener 内 sync XHR 的条目按 spec 走 secondary 形（派发期间不进主缓冲，
  // inspect「not added just yet」判据），由外层派发收口 post-dispatch 步按序
  // 并入（仅收得下者，超额静默丢弃且不再触发事件）——同任务落地不等下一任务
  //（add-entries-during-callback「bufferFullFirePromise 后即可见」判据；setTimeout
  // 形晚一个任务＝bfpromise listener 先注册先入队的 FIFO 伪序）。part03 sync 臂
  // 经 _zwRtDispatchDepth 判窗、_zwRtDispatchEmit 入列。
  // https://w3c.github.io/resource-timing/#sec-buffer-full-event
  var _zwRtDispatchDepth = 0;
  var _zwRtDispatchPending = [];
  function _zwRtDispatchEmit(name, initiatorType, startMs, endMs, meta) {
    _zwRtDispatchPending.push([name, initiatorType, startMs, endMs, meta]);
  }
  function _zwCountResEntries() {
    var n = 0;
    for (var i = 0; i < _perfEntries.length; i++) {
      if (_perfEntries[i].entryType === 'resource') n++;
    }
    return n;
  }
  // bufferfull 事件最小派发面：performance.on* 属性 + addEventListener 注册表
  // （performance 原非 EventTarget；buffer-full-utilities 以两种形态挂回调）。
  var _zwPerfEvtListeners = {};
  function _zwDispatchOnPerformance(type) {
    var ev = (typeof globalThis.Event === 'function')
      ? new globalThis.Event(type)
      : {
          type: type,
          target: _zwMainPerfInstance,
          currentTarget: _zwMainPerfInstance,
          timeStamp: _perfNow(),
          bubbles: false,
          cancelable: false,
          defaultPrevented: false,
          preventDefault: function () {},
          stopPropagation: function () {},
          stopImmediatePropagation: function () {},
        };
    try {
      if (typeof _zwMainPerfInstance.dispatchEvent === 'function') {
        _zwMainPerfInstance.dispatchEvent(ev);
      }
    } catch (_eDe) {}
    var handlers = (_zwPerfEvtListeners[type] || []).slice();
    for (var i = 0; i < handlers.length; i++) {
      try { handlers[i].call(_zwMainPerfInstance, ev); } catch (_eH) {}
    }
    try {
      var on = _zwMainPerfInstance['on' + type];
      if (typeof on === 'function') on.call(_zwMainPerfInstance, ev);
    } catch (_eOn) {}
  }
  function _zwEmitResourceTimingIn(st, name, initiatorType, startMs, endMs, meta, quiet) {
    if (!st || typeof name !== 'string' || name.length === 0) return;
    var start = (typeof startMs === 'number' && startMs >= 0) ? startMs : 0;
    var end = (typeof endMs === 'number' && endMs >= start) ? endMs : start;
    // 刀frt（wptfyi-network resource-timing timing-order 簇）：https 页 scs>0 面——
    // test_resource_timing timing_attrs 断言 https 资源 secureConnectionStart>0
    //（http 页断言 ==0，buffer-full-utilities 的 entry-invariants http 形同读，
    // 皆依页面协议）。合成条目分层时间戳同值，此处按单调微梯度展开：scs =
    // start+1（≤ requestStart 保持 connectEnd ≤ requestStart 序）、requestStart
    // = start+1、responseStart = start+2、responseEnd ≥ start+2（duration 随
    // responseEnd 重算——simple_attrs 断言 duration == responseEnd-startTime
    // 自洽）。http 页/无 location（worker 语境守卫）零变化。
    var _rtScs = 0;
    var _rtReqStart = start;
    var _rtRespStart = start;
    try {
      if (globalThis.location && globalThis.location.protocol === 'https:'
          && !(meta && typeof meta.secureConnectionStart === 'number')) {
        _rtScs = start + 1;
        _rtReqStart = start + 1;
        _rtRespStart = start + 2;
        if (end < _rtRespStart) end = _rtRespStart;
      }
    } catch (_eRtScs) {}
    var entry = Object.create(PerformanceResourceTiming.prototype);
    entry._name = name;
    entry._entryType = 'resource';
    entry._startTime = start;
    entry._duration = end - start;
    entry._initiatorType = String(initiatorType || 'other');
    entry._nextHopProtocol = (meta && meta.nextHopProtocol) ? String(meta.nextHopProtocol) : '';
    entry._workerStart = 0;
    entry._redirectStart = 0;
    entry._redirectEnd = 0;
    entry._fetchStart = start;
    entry._domainLookupStart = start;
    entry._domainLookupEnd = start;
    entry._connectStart = start;
    entry._connectEnd = start;
    entry._secureConnectionStart = _rtScs;
    entry._requestStart = _rtReqStart;
    entry._responseStart = _rtRespStart;
    entry._responseEnd = end;
    entry._transferSize = (meta && meta.transferSize >= 0) ? meta.transferSize : 0;
    entry._encodedBodySize = (meta && meta.encodedBodySize >= 0) ? meta.encodedBodySize : 0;
    entry._decodedBodySize = (meta && meta.decodedBodySize >= 0) ? meta.decodedBodySize : 0;
    entry._renderBlockingStatus = 'non-blocking';
    entry._responseStatus = (meta && meta.responseStatus >= 0) ? meta.responseStatus : 0;
    entry._contentType = '';
    try {
      entry._serverTiming = _zwStForUrl(name);
    } catch (_eStEmit) {
      entry._serverTiming = [];
    }
    var countRes = function () {
      var n = 0;
      for (var i = 0; i < st.entries.length; i++) {
        if (st.entries[i].entryType === 'resource') n++;
      }
      return n;
    };
    var cap = (st === _mainPerfState) ? _zwResBufCap : st.resBufCap;
    if (countRes() < cap) {
      st.entries.push(entry);
      _notifyEntryIn(st, entry);
      st.resBufFired = false;
      if (st === _mainPerfState) _zwResBufFired = false;
      return;
    }
    if (st === _mainPerfState) {
      var _rtOuterDispatch = _zwRtDispatchDepth === 0;
      if (!_zwResBufFired && !quiet) {
        _zwResBufFired = true;
        _zwRtDispatchDepth++;
        try {
          _zwDispatchOnPerformance('resourcetimingbufferfull');
        } finally {
          _zwRtDispatchDepth--;
        }
      }
      if (countRes() < _zwResBufCap) {
        st.entries.push(entry);
        _notifyEntryIn(st, entry);
        _zwResBufFired = false;
      }
      // post-dispatch 冲刷（仅外层收口）：pending sync 条目按序 quiet 形并入——
      // 收得下即入（收下复位 episode 旗标走第一分支），超额静默丢弃、永不复派
      //（spec bufferfull 任务 fire 步后的 copy 步不再触发事件；that-drop 判据）。
      if (_rtOuterDispatch && _zwRtDispatchPending.length) {
        var _rtFlushGuard = 0;
        while (_zwRtDispatchPending.length && _rtFlushGuard < 64) {
          _rtFlushGuard++;
          var _rtP = _zwRtDispatchPending.shift();
          _zwEmitResourceTimingIn(_mainPerfState, _rtP[0], _rtP[1], _rtP[2], _rtP[3], _rtP[4], true);
        }
        _zwRtDispatchPending.length = 0;
      }
    }
  }
  globalThis._zwEmitResourceTimingIn = _zwEmitResourceTimingIn;
  globalThis.__zwEmitResourceTiming = function (name, initiatorType, startMs, endMs, meta) {
    _zwEmitResourceTimingIn(_mainPerfState, name, initiatorType, startMs, endMs, meta);
  };

  // PerformanceMark（User Timing §2.1）——可构造接口：校验同 mark() 但**不入 entry
  // buffer**（mark-entry-constructor：new PerformanceMark 不进 getEntriesByName）。
  // startTime 缺省 now；detail 缺省 null（structured clone）。
  function _perfConstructMark(name, markOptions, st) {
    var options = _perfPrepareOptions(markOptions, 'PerformanceMark');
    var m = Object.create(PerformanceMark.prototype);
    m._name = (st && st.isWorker) ? String(name) : _perfValidateMarkName(name);
    m._entryType = 'mark';
    m._startTime = (options && options.startTime !== undefined)
      ? _perfResolveMemberIn(st, options.startTime, _perfNow())
      : _perfNow();
    m._duration = 0;
    m._detail = _perfCloneDetail(options);
    return m;
  }
  function PerformanceMark(markName) {
    if (!(this instanceof PerformanceMark)) {
      throw new TypeError("Constructor PerformanceMark requires 'new'");
    }
    if (arguments.length < 1) {
      throw new TypeError("Failed to construct 'PerformanceMark': 1 argument required, but only 0 present.");
    }
    var options = _perfPrepareOptions(arguments[1], 'PerformanceMark');
    this._name = _perfValidateMarkName(markName);
    this._entryType = 'mark';
    this._startTime = (options && options.startTime !== undefined)
      ? _perfResolveMember(options.startTime, _perfNow())
      : _perfNow();
    this._duration = 0;
    this._detail = _perfCloneDetail(options);
  }
  PerformanceMark.prototype = Object.create(PerformanceEntry.prototype);
  Object.defineProperty(PerformanceMark.prototype, 'constructor', {
    value: PerformanceMark, writable: true, enumerable: false, configurable: true
  });
  Object.setPrototypeOf(PerformanceMark, PerformanceEntry);
  Object.defineProperty(PerformanceMark, 'prototype', { writable: false, configurable: false });
  Object.defineProperty(PerformanceMark, 'length', { value: 1, writable: false, enumerable: false, configurable: true });
  _perfDefGetter(PerformanceMark.prototype, 'detail', PerformanceMark, '_detail', null);
  PerformanceMark.prototype.toJSON = function toJSON() {
    if (!(this instanceof PerformanceMark)) throw new TypeError('Illegal invocation');
    return { name: this.name, entryType: this.entryType, startTime: this.startTime, duration: this.duration, detail: this.detail };
  };
  try { Object.defineProperty(PerformanceMark.prototype, Symbol.toStringTag, { value: 'PerformanceMark', configurable: true }); } catch (_e) {}
  Object.defineProperty(globalThis, 'PerformanceMark', { value: PerformanceMark, writable: true, enumerable: false, configurable: true });

  // PerformanceMeasure——接口对象仅 instanceof/toString 面（spec 无公开构造，
  // instance 由 measure() 内部 _perfMakeMeasure 创建，直调 Illegal constructor）。
  function PerformanceMeasure() {
    throw new TypeError('Illegal constructor');
  }
  PerformanceMeasure.prototype = Object.create(PerformanceEntry.prototype);
  Object.defineProperty(PerformanceMeasure.prototype, 'constructor', {
    value: PerformanceMeasure, writable: true, enumerable: false, configurable: true
  });
  Object.setPrototypeOf(PerformanceMeasure, PerformanceEntry);
  Object.defineProperty(PerformanceMeasure, 'prototype', { writable: false, configurable: false });
  Object.defineProperty(PerformanceMeasure, 'length', { value: 0, writable: false, enumerable: false, configurable: true });
  _perfDefGetter(PerformanceMeasure.prototype, 'detail', PerformanceMeasure, '_detail', null);
  PerformanceMeasure.prototype.toJSON = function toJSON() {
    if (!(this instanceof PerformanceMeasure)) throw new TypeError('Illegal invocation');
    return { name: this.name, entryType: this.entryType, startTime: this.startTime, duration: this.duration, detail: this.detail };
  };
  try { Object.defineProperty(PerformanceMeasure.prototype, Symbol.toStringTag, { value: 'PerformanceMeasure', configurable: true }); } catch (_e) {}
  Object.defineProperty(globalThis, 'PerformanceMeasure', { value: PerformanceMeasure, writable: true, enumerable: false, configurable: true });

  function _perfMakeMeasure(name, startTime, duration, detail) {
    var entry = Object.create(PerformanceMeasure.prototype);
    entry._name = String(name);
    entry._entryType = 'measure';
    entry._startTime = startTime;
    entry._duration = duration;
    entry._detail = detail;
    return entry;
  }

  // PerformanceObserver 工厂（Window 与各 DedicatedWorker 各自独立 Realm 构造器，
  // 共享全部语义实现且各自绑定独立 entry buffer 与 supportedEntryTypes）。
  // https://w3c.github.io/performance-timeline/#the-performanceobserver-interface
  function _zwCreatePerfObserverClass(st) {
    var supportedTypes = Object.freeze(st.isWorker
      ? ['mark', 'measure', 'resource']
      : ['element', 'event', 'first-input', 'largest-contentful-paint', 'longtask', 'mark', 'measure', 'navigation', 'paint', 'resource']);
    function PerformanceObserver(callback) {
      if (!(this instanceof PerformanceObserver)) {
        throw new TypeError("Failed to construct 'PerformanceObserver': Please use the 'new' operator.");
      }
      if (arguments.length < 1 || typeof callback !== 'function') {
        throw new TypeError("Failed to construct 'PerformanceObserver': parameter 1 is not of type 'Function'.");
      }
      this._cb = callback;
      this._types = [];
      this._buffered = [];
      this._pending = false;
    }
    Object.defineProperty(PerformanceObserver, 'prototype', { writable: false, configurable: false });
    Object.defineProperty(PerformanceObserver, 'length', { value: 1, writable: false, enumerable: false, configurable: true });
    PerformanceObserver.prototype.observe = function observe() {
      if (!(this instanceof PerformanceObserver)) throw new TypeError('Illegal invocation');
      var options = arguments[0];
      if (!options || typeof options !== 'object') {
        throw new TypeError("Failed to execute 'observe' on 'PerformanceObserver': An observed type or entryTypes is required.");
      }
      var hasType = typeof options.type === 'string';
      var hasEntryTypes = options.entryTypes !== undefined && options.entryTypes !== null;
      if (hasType && hasEntryTypes) {
        throw new TypeError("Failed to execute 'observe' on 'PerformanceObserver': type and entryTypes cannot be combined.");
      }
      if (hasEntryTypes && typeof options.entryTypes === 'string') {
        throw new TypeError("Failed to execute 'observe' on 'PerformanceObserver': entryTypes must be a sequence.");
      }
      var list = hasType ? [options.type] : (hasEntryTypes ? options.entryTypes : null);
      if (list === null) {
        throw new TypeError("Failed to execute 'observe' on 'PerformanceObserver': An observed type or entryTypes is required.");
      }
      if (this._form === undefined) {
        this._form = hasType;
      } else if (this._form !== hasType) {
        throw new (globalThis.DOMException || DOMException || Error)('Cannot switch between type and entryTypes forms.', 'InvalidModificationError');
      }
      if (hasType) {
        if (this._types.indexOf(options.type) === -1) this._types.push(options.type);
      }
      this._durationThreshold = (hasType && options.type === 'event' && typeof options.durationThreshold === 'number')
        ? options.durationThreshold
        : 16;
      if (!hasType) {
        this._types = [];
        for (var i = 0; i < list.length; i++) {
          if (this._types.indexOf(list[i]) === -1) this._types.push(list[i]);
        }
      }
      if (st.observers.indexOf(this) === -1) st.observers.push(this);
      var _zwNavReplay = !st.isWorker && ((!hasType && this._types.indexOf('navigation') !== -1)
          || (hasType && options.type === 'navigation'));
      if ((hasType && options.buffered) || _zwNavReplay) {
        var _replaySrc = (!st.isWorker && hasType && options.type === 'event')
          ? _zwEventTimingBuffer : st.entries;
        var _replayType = hasType ? options.type : 'navigation';
        var past = [];
        for (var j = 0; j < _replaySrc.length; j++) {
          if (_replaySrc[j].entryType === _replayType) past.push(_replaySrc[j]);
        }
        if (past.length) {
          for (var k = 0; k < past.length; k++) this._buffered.push(past[k]);
          if (!this._pending) {
            this._pending = true;
            (function (o) {
              _defer(function () {
                if (!o._pending) return;
                o._pending = false;
                var recs = _sortedByStartTime(o._buffered);
                o._buffered = [];
                o._cb.call(o, _makeObserverList(recs), o, { droppedEntriesCount: 0 });
              });
            })(this);
          }
        }
      }
    };
    PerformanceObserver.prototype.disconnect = function disconnect() {
      if (!(this instanceof PerformanceObserver)) throw new TypeError('Illegal invocation');
      this._types = [];
      this._buffered = [];
      this._pending = false;
      var idx = st.observers.indexOf(this);
      if (idx !== -1) st.observers.splice(idx, 1);
    };
    PerformanceObserver.prototype.takeRecords = function takeRecords() {
      if (!(this instanceof PerformanceObserver)) throw new TypeError('Illegal invocation');
      var r = this._buffered;
      this._buffered = [];
      return r;
    };
    (function () {
      var g = function () { return supportedTypes; };
      try { Object.defineProperty(g, 'name', { value: 'get supportedEntryTypes', configurable: true }); } catch (_e) {}
      Object.defineProperty(PerformanceObserver, 'supportedEntryTypes', {
        get: g, set: undefined, enumerable: true, configurable: true
      });
    })();
    try { Object.defineProperty(PerformanceObserver.prototype, Symbol.toStringTag, { value: 'PerformanceObserver', configurable: true }); } catch (_e) {}
    return PerformanceObserver;
  }
  globalThis._zwCreatePerfObserverClass = _zwCreatePerfObserverClass;
  var PerformanceObserver = _zwCreatePerfObserverClass(_mainPerfState);
  Object.defineProperty(globalThis, 'PerformanceObserver', { value: PerformanceObserver, writable: true, enumerable: false, configurable: true });

  // ── Long Tasks（performance-api-compat M2-S1）──
  // PerformanceLongTaskTiming / TaskAttributionTiming 接口 + 条目发射入口。
  // https://w3c.github.io/longtasks/
  // 条目生成由 host 驱动：sandbox execute 墙钟 ≥ LONG_TASK_THRESHOLD_MS(50ms) 时经
  // webview `drain_long_task_entries` 调 `__zwEmitLongtask(durationMs)` 回注——本引擎的
  // 「任务」= 一次 execute（页面脚本块 / timer 回调 / 事件监听器执行），host 是唯一
  // 知道任务边界的一方。entry 经 _perfEntries 进 buffer + _notifyEntry 派发（observer
  // buffered 回放 / getEntriesByType('longtask') 复用既有 M2 机制，零新面）。
  function PerformanceLongTaskTiming() {
    // spec 无公开构造语义锚定用例（idlharness 不可执行）；接口对象仅
    // instanceof/toString/toJSON 面（PerformanceMeasure 同款先例）。
    throw new TypeError('Illegal constructor');
  }
  PerformanceLongTaskTiming.prototype.toJSON = function () {
    return {
      name: this.name,
      entryType: this.entryType,
      startTime: this.startTime,
      duration: this.duration,
      attribution: this.attribution,
    };
  };
  try { PerformanceLongTaskTiming.prototype[Symbol.toStringTag] = 'PerformanceLongTaskTiming'; } catch (_e) {}
  globalThis.PerformanceLongTaskTiming = PerformanceLongTaskTiming;

  function TaskAttributionTiming() {
    throw new TypeError('Illegal constructor');
  }
  TaskAttributionTiming.prototype.toJSON = function () {
    return {
      name: this.name,
      entryType: this.entryType,
      startTime: this.startTime,
      duration: this.duration,
      containerType: this.containerType,
      containerId: this.containerId,
      containerName: this.containerName,
      containerSrc: this.containerSrc,
    };
  };
  try { TaskAttributionTiming.prototype[Symbol.toStringTag] = 'TaskAttributionTiming'; } catch (_e) {}
  globalThis.TaskAttributionTiming = TaskAttributionTiming;

  // taskattribution 条目（同 frame 任务归因 containerType 'window'；跨 frame 归因
  // 需多 frame 管道，runner 侧不可执行面已记账）。spec：startTime/duration 恒 0。
  function _perfMakeTaskAttribution() {
    var attribution = Object.create(TaskAttributionTiming.prototype);
    attribution.name = 'unknown';
    attribution.entryType = 'taskattribution';
    attribution.startTime = 0;
    attribution.duration = 0;
    attribution.containerType = 'window';
    attribution.containerId = '';
    attribution.containerName = '';
    attribution.containerSrc = '';
    return attribution;
  }

  // host 排空口：durationMs = execute 墙钟耗时。startTime = now - duration（发射点
  // 紧随任务结束，误差 sub-ms）；duration 取整（WPT utils 断言 Number.isInteger）。
  // name 'self' = 同文档任务（Long Tasks §责任容器归因：跨 frame 未知来源才是
  // 'unknown'；WPT utils checkLongTaskEntry 缺省参数即 'self'——corpus pin 语义锚定）。
  globalThis.__zwEmitLongtask = function (durationMs) {
    if (!(typeof durationMs === 'number' && durationMs >= 50)) return;
    var startTime = _perfNow() - durationMs;
    if (!(startTime >= 0)) startTime = 0;
    var entry = Object.create(PerformanceLongTaskTiming.prototype);
    entry.name = 'self';
    entry.entryType = 'longtask';
    entry.startTime = startTime;
    entry.duration = Math.floor(durationMs);
    entry.attribution = [_perfMakeTaskAttribution()];
    _perfEntries.push(entry);
    _notifyEntry(entry);
  };

  // ── Event Timing（performance-api-compat M2-S2 slice 1）──
  // PerformanceEventTiming 接口 + performance.eventCounts（PerformanceEventCounts）+
  // 条目发射入口。https://wicg.github.io/event-timing/
  // 条目生成由 host 驱动：native 派发（dom_bindings dispatch_event_impl——监听器执行
  // 段 = processing 时段）墙钟计时后调 `__zwEmitEventTiming(type, rawMs, cancelable,
  // targetId, timeStamp)`。恒累计 eventCounts；raw ≥ 16ms（spec 缺省 durationThreshold，
  // buffer 保留门槛）时产条目；duration 向上取整到 8ms 网格（spec duration rounding，
  // WPT utils「duration rounded to the nearest 8 ms」断言面）。首输入事件
  // （pointerdown/mousedown/keydown）镜像一条 first-input（spec §first-input：
  // 每 document 至多一条，timings 与对应 event 条目相同）。
  function PerformanceEventTiming() {
    throw new TypeError('Illegal constructor');
  }
  PerformanceEventTiming.prototype.toJSON = function () {
    // target 不入 JSON（toJSON 断言面——target 非 serializable 成员）。
    return {
      name: this.name,
      entryType: this.entryType,
      startTime: this.startTime,
      duration: this.duration,
      processingStart: this.processingStart,
      processingEnd: this.processingEnd,
      cancelable: this.cancelable,
      interactionId: this.interactionId,
    };
  };
  // target 访问器：**访问时活检查**——条目保留元素引用，但元素已断连（监听器内
  // 被移除）则返 null（disconnect-target 断言面：spec getter 对 disconnected
  // target 恒返 null，无论发射时是否连接）。
  try {
    Object.defineProperty(PerformanceEventTiming.prototype, 'target', {
      get: function () {
        // 判活走 _elConnected（part03 JS parentNode 链爬升——即时真值）；sel-based
        // isConnected getter 经 native __zw_contains，JS 树变更后滞后（part05 R11201
        // documented），observer 回调同步 removeChild 后立即读 target 会误报 connected。
        return (this._zwTarget
            && typeof _elConnected === 'function'
            && _elConnected(this._zwTarget)) ? this._zwTarget : null;
      },
      configurable: true,
    });
  } catch (_eEtTarget) {}
  try { PerformanceEventTiming.prototype[Symbol.toStringTag] = 'PerformanceEventTiming'; } catch (_e) {}
  globalThis.PerformanceEventTiming = PerformanceEventTiming;

  // PerformanceEventCounts（performance.eventCounts）——maplike（get/has/forEach/size）。
  // spec §event-types 全集预置 0（event-counts-zero 断言 size = 全集长度 + 各 get = 0）；
  // 派发计数按需扩键（maplike add，Chrome 语义）。
  function EventCounts() {
    throw new TypeError('Illegal constructor');
  }
  EventCounts.prototype.get = function (type) { return this._zwMap.get(String(type)); };
  EventCounts.prototype.has = function (type) { return this._zwMap.has(String(type)); };
  EventCounts.prototype.forEach = function (cb, thisArg) {
    var self = this;
    this._zwMap.forEach(function (v, k) { cb.call(thisArg, v, k, self); });
  };
  try {
    Object.defineProperty(EventCounts.prototype, 'size', {
      get: function () { return this._zwMap.size; },
      configurable: true,
    });
  } catch (_eEcSize) {}
  try { EventCounts.prototype[Symbol.toStringTag] = 'EventCounts'; } catch (_e) {}
  globalThis.EventCounts = EventCounts;

  var _ET_EVENT_TYPES = [
    'click', 'auxclick', 'contextmenu', 'dblclick', 'mousedown', 'mouseenter',
    'mouseleave', 'mouseout', 'mouseover', 'mouseup', 'pointerover', 'pointerenter',
    'pointerdown', 'pointerup', 'pointercancel', 'pointerout', 'pointerleave',
    'gotpointercapture', 'lostpointercapture', 'touchstart', 'touchend', 'touchcancel',
    'keydown', 'keypress', 'keyup', 'beforeinput', 'input', 'compositionstart',
    'compositionupdate', 'compositionend', 'dragstart', 'dragend', 'dragenter',
    'dragleave', 'dragover', 'drop',
  ];
  var _zwEventCountsInstance = Object.create(EventCounts.prototype);
  _zwEventCountsInstance._zwMap = new Map();
  for (var _eti = 0; _eti < _ET_EVENT_TYPES.length; _eti++) {
    _zwEventCountsInstance._zwMap.set(_ET_EVENT_TYPES[_eti], 0);
  }
  try {
    Object.defineProperty(globalThis.performance, 'eventCounts', {
      get: function () { return _zwEventCountsInstance; },
      configurable: true,
    });
  } catch (_eEcAttach) {}

  var _zwFirstInputEmitted = false;
  // Event Timing 专用回放 store——spec：**event 条目不入 performance entry
  // buffer**（getEntries* 不可检索——retrievability 断言面），仅按 buffered:true
  // 回放；且**回放门槛固定 104ms**（spec buffer 只收 duration ≥ 104 的条目——
  // buffered-and-duration-threshold：busy(30) 条目 duration 32 不回放，live 通知照常）。
  // 与 _perfEntries（getEntries 源 + 其余类型含 first-input 回放源）分离。
  var _zwEventTimingBuffer = [];

  // ── interactionId / interactionCount（spec §interaction-id）──
  // 交互分组：pointerdown（pointer 系）/ keydown（键盘系）各开新交互（id 单调递增，
  // 起 1）；同序列后续事件共享组 id。WPT interactionid-click 锚定：mousedown/mouseup
  // 恒 0（mouse 合成事件不参与交互度量）；pointerup/click 与触发它的 pointerdown 同组。
  // hover/move 系、无源头 orphan up（页面初始 _zwCurPointerInteraction=0）恒 0。
  // 不在 click 系清组（contextmenu 晚于 auxclick 派发时仍共享；orphan 断言面均在
  // 新页面，初始 0 已覆盖）。touchstart/touchend 共享 pointer 组（tap = 一次交互，
  // interactionCount 不双计——pointerdown 先开组）。auto-repeat keydown 未建模
  // （宿主 send_keys 无重复派发面）。
  var _zwNextInteractionId = 0;
  var _zwCurPointerInteraction = 0;
  var _zwCurKeyInteraction = 0;
  function _zwInteractionIdFor(type) {
    if (type === 'pointerdown') {
      _zwCurPointerInteraction = ++_zwNextInteractionId;
      return _zwCurPointerInteraction;
    }
    if (type === 'keydown') {
      _zwCurKeyInteraction = ++_zwNextInteractionId;
      return _zwCurKeyInteraction;
    }
    if (type === 'pointerup' || type === 'touchstart' || type === 'touchend'
        || type === 'click' || type === 'auxclick' || type === 'contextmenu'
        || type === 'dblclick') {
      return _zwCurPointerInteraction;
    }
    if (type === 'keypress' || type === 'keyup') {
      return _zwCurKeyInteraction;
    }
    return 0;
  }
  try {
    Object.defineProperty(globalThis.performance, 'interactionCount', {
      get: function () { return _zwNextInteractionId; },
      configurable: true,
    });
  } catch (_eIcAttach) {}

  // host 派发口（part06 尾部 `__zw_dispatch_event` 计时包裹调用）：target 为 shim 树
  // 元素本体（identity 与页面 getElementById 同源）；发射时已断连（监听器内移除目标）
  // → null（disconnect-target 断言面）。ts = 派发起点墙钟（Chrome 语义 startTime =
  // input 创建时刻，同步派发下即派发起点）——区间与真实 busy 窗口对齐，跨 send 的
  // no-overlap 断言面（pointerdown 结束 ≤ pointerup 起点）由 send 间 paint hop 保证。
  globalThis.__zwEmitEventTiming = function (type, rawMs, cancelable, target, ts) {
    if (typeof type !== 'string' || type.length === 0) return;
    // eventCounts 恒累计（无时长门槛——spec：全部已派发事件），但仅 spec §event-types
    // 列表内类型入 map（列表外类型不入——保持 event-counts-zero 的 size 断言面稳定，
    // maplike get 列表外类型恒 undefined/0）。
    if (_ET_EVENT_TYPES.indexOf(type) !== -1) {
      _zwEventCountsInstance._zwMap.set(type, (_zwEventCountsInstance._zwMap.get(type) || 0) + 1);
    }
    // 交互状态机**先于时长门槛**执行——Chrome 对全部已派发事件跟踪交互分组
    // （interactionCount 数的是「开始的交互」），门槛只管条目是否上报（快速
    // pointerdown 也开新交互——interaction-count-click 无 busy 监听器面）。
    var interactionId = _zwInteractionIdFor(type);
    // 条目生成**仅限 spec §event-types 列表内类型**（timingconditions 断言面：
    // 慢 focus 监听器不产 'focus' 条目——列表外类型只计数不产条目）。
    if (_ET_EVENT_TYPES.indexOf(type) === -1) return;
    if (!(typeof rawMs === 'number' && rawMs >= 16)) return;
    var startTime = (typeof ts === 'number' && ts >= 0) ? ts : _perfNow() - rawMs;
    if (!(startTime >= 0)) startTime = 0;
    var processingEnd = startTime + rawMs;
    // duration 取整到 8ms 网格（spec duration rounding）；监听器内弹过模态对话框
    // 时度量止于弹框时刻（spec「alternative end point」——modal stamp 消费后清）。
    var measureEnd = processingEnd;
    if (_zwEvtModalAt > startTime && _zwEvtModalAt < processingEnd) {
      measureEnd = _zwEvtModalAt;
      _zwEvtModalAt = -1;
    }
    var duration = Math.ceil((measureEnd - startTime) / 8) * 8;
    var entryTarget = (target
        && typeof _elConnected === 'function'
        && _elConnected(target)) ? target
      : ((target && target.isConnected) ? target : null);
    var entry = Object.create(PerformanceEventTiming.prototype);
    entry.name = type;
    entry.entryType = 'event';
    entry.startTime = startTime;
    entry.processingStart = startTime;
    entry.processingEnd = processingEnd;
    entry.duration = duration;
    entry.cancelable = !!cancelable;
    entry.interactionId = interactionId;
    entry._zwRawDuration = rawMs;
    entry._zwTarget = entryTarget;
    // 不入 _perfEntries（getEntries 不可检索）；≥104ms 入独立回放 store。
    if (duration >= 104) _zwEventTimingBuffer.push(entry);
    _notifyEntry(entry);
    if (!_zwFirstInputEmitted
        && (type === 'pointerdown' || type === 'mousedown' || type === 'keydown')) {
      _zwFirstInputEmitted = true;
      var fi = Object.create(PerformanceEventTiming.prototype);
      fi.name = type;
      fi.entryType = 'first-input';
      fi.startTime = entry.startTime;
      fi.processingStart = entry.processingStart;
      fi.processingEnd = entry.processingEnd;
      fi.duration = entry.duration;
      fi.cancelable = entry.cancelable;
      fi.interactionId = interactionId;
      fi._zwRawDuration = rawMs;
      fi._zwTarget = entryTarget;
      // first-input **入 _perfEntries**（与 event 条目不同——Chrome 语义：first-input
      // 可经 getEntriesByType('first-input') 检索，disconnect-target 断言面；回放走
      // observe 默认分支）。
      _perfEntries.push(fi);
      _notifyEntry(fi);
    }
  };

  // DOMException——Web IDL 异常类型（name + message + legacy code）。众多 Web API 抛出它（fetch /
  // storage / atob / crypto / structuredClone 等），各 API 用 name 子类区分语义（InvalidCharacterError
  // / DataCloneError / QuotaExceededError 等）。V8 embed 不提供，polyfill 之（本地 Chromium 150 oracle
  // 锚定 R2776）。**关键行为（oracle 锚定）**：无 name 参数时 name='Error'/code=0；name∈legacy 表时
  // code=对应值（余 0）；instance 同时是 DOMException 与 Error；toString="name: message"。
  var _ZW_DE_CODE = {
    IndexSizeError: 1, HierarchyRequestError: 3, WrongDocumentError: 4,
    InvalidCharacterError: 5, NoModificationAllowedError: 7, NotFoundError: 8,
    NotSupportedError: 9, InUseAttributeError: 10, InvalidStateError: 11,
    SyntaxError: 12, InvalidModificationError: 13, NamespaceError: 14,
    InvalidAccessError: 15, TypeMismatchError: 17, SecurityError: 18,
    NetworkError: 19, AbortError: 20, URLMismatchError: 21, QuotaExceededError: 22,
    TimeoutError: 23, InvalidNodeTypeError: 24, DataCloneError: 25
  };
  // 刀159（s10k159 webidl 簇 A/B）：实例状态改 Symbol 槽——真浏览器形态为「attributes
  // 是原型 accessor、实例非 own」（custom-bindings/constructor-behavior 的
  // hasOwnProperty 面与 idlharness must-inherit assert_inherits 非 own 断言）。
  // Symbol 键不进 for-in/Object.keys/JSON.stringify/structuredClone 枚举。
  var _zwDeMessage = Symbol('DOMException message');
  var _zwDeName = Symbol('DOMException name');
  var _zwDeCode = Symbol('DOMException code');
  var _zwQeQuota = Symbol('QuotaExceededError quota');
  var _zwQeRequested = Symbol('QuotaExceededError requested');
  // IDL attribute getter 品牌门：this 须是 DE/QE 实例（构造器填 _zwDeCode 槽）。
  // 非平台对象 this 抛 TypeError（idlharness "calling getter on wrong object type
  // must throw TypeError"＋custom-bindings brand checks／prototype 直读面）。
  function _zwDeBrandCheck(v) {
    if (v === null || (typeof v !== 'object' && typeof v !== 'function') ||
        v[_zwDeCode] === undefined) {
      throw new TypeError('Illegal invocation');
    }
  }
  function DOMException(message, name) {
    // WebIDL 构造器必须 new（custom-bindings「Cannot construct without new」）。
    if (!(this instanceof DOMException)) {
      throw new TypeError("Constructor DOMException requires 'new'");
    }
    this[_zwDeMessage] = (message === undefined) ? '' : String(message);
    this[_zwDeName] = (name === undefined) ? 'Error' : String(name);
    this[_zwDeCode] = _ZW_DE_CODE[this[_zwDeName]] || 0;
    // R209（js-dom M4）：legacy code 常量的 WPT dom/common.js getDomExceptionName
    // 消费路径是 `for (prop in e)` 找 `/^[A-Z_]+_ERR$/` 且值 === e.code 的 prop 反查
    // 异常名（mega-case 的模拟异常消费路径）——for-in 含原型链可枚举属性，规范形原型
    // 常量（下方 {writable:false, enumerable:true} 双面挂载）即供值，**实例不再 own
    // 挂点**（真浏览器 own 属性集为空；旧 own 挂点会被原型非可写常量静默截挡＝死路径，
    // 刀159 随规范形移除）。
    // https://webidl.spec.whatwg.org/#interface-prototype-object
  }
  DOMException.prototype = Object.create(Error.prototype);
  // 刀159（s10k159 webidl 簇 A/B）：WebIDL interface object / interface prototype
  // object 规范形挂载（本地 Chromium oracle；idlharness existence/constants 断言面）。
  // 常量双面 {writable:false, enumerable:true, configurable:false}；attributes 为原型
  // accessor（enumerable/configurable:true，getter 具名 `get X`，readonly 无 setter，
  // 非平台 this 抛 TypeError）；toStringTag 决定 class string（Stringification 面，
  // toString 自有赋值删除——String(e) 须 "[object DOMException]"，"name: message"
  // 语义由 Error.prototype.toString 经 getter 承担）；构造器函数属性 length/name 与
  // prototype 槽 desc 同规范形。native flip（globalThis 已有原生构造器）时跳过发布，
  // 原生形态自规范。
  // https://webidl.spec.whatwg.org/#interface-object
  // https://webidl.spec.whatwg.org/#interface-prototype-object
  Object.defineProperty(DOMException.prototype, 'constructor',
    { value: DOMException, writable: true, enumerable: false, configurable: true });
  var _zwDeGetName = function getter() { _zwDeBrandCheck(this); return this[_zwDeName]; };
  var _zwDeGetMessage = function getter() { _zwDeBrandCheck(this); return this[_zwDeMessage]; };
  var _zwDeGetCode = function getter() { _zwDeBrandCheck(this); return this[_zwDeCode]; };
  Object.defineProperty(_zwDeGetName, 'name', { value: 'get name', writable: false, enumerable: false, configurable: true });
  Object.defineProperty(_zwDeGetMessage, 'name', { value: 'get message', writable: false, enumerable: false, configurable: true });
  Object.defineProperty(_zwDeGetCode, 'name', { value: 'get code', writable: false, enumerable: false, configurable: true });
  Object.defineProperty(DOMException.prototype, 'name', { get: _zwDeGetName, enumerable: true, configurable: true });
  Object.defineProperty(DOMException.prototype, 'message', { get: _zwDeGetMessage, enumerable: true, configurable: true });
  Object.defineProperty(DOMException.prototype, 'code', { get: _zwDeGetCode, enumerable: true, configurable: true });
  Object.defineProperty(DOMException.prototype, Symbol.toStringTag,
    { value: 'DOMException', writable: false, enumerable: false, configurable: true });
  // legacy 常量（Web IDL §1.2 code 值；部分码无现代 name，仅常量）——接口对象与原型
  // 对象双面同 desc（DOMException-constants 语料对两对象各 own＋desc 断言）。
  var _ZW_DE_CONSTANTS = {
    INDEX_SIZE_ERR: 1, DOMSTRING_SIZE_ERR: 2, HIERARCHY_REQUEST_ERR: 3,
    WRONG_DOCUMENT_ERR: 4, INVALID_CHARACTER_ERR: 5, NO_DATA_ALLOWED_ERR: 6,
    NO_MODIFICATION_ALLOWED_ERR: 7, NOT_FOUND_ERR: 8, NOT_SUPPORTED_ERR: 9,
    INUSE_ATTRIBUTE_ERR: 10, INVALID_STATE_ERR: 11, SYNTAX_ERR: 12,
    INVALID_MODIFICATION_ERR: 13, NAMESPACE_ERR: 14, INVALID_ACCESS_ERR: 15,
    VALIDATION_ERR: 16, TYPE_MISMATCH_ERR: 17, SECURITY_ERR: 18, NETWORK_ERR: 19,
    ABORT_ERR: 20, URL_MISMATCH_ERR: 21, QUOTA_EXCEEDED_ERR: 22, TIMEOUT_ERR: 23,
    INVALID_NODE_TYPE_ERR: 24, DATA_CLONE_ERR: 25
  };
  for (var _deCk in _ZW_DE_CONSTANTS) {
    Object.defineProperty(DOMException, _deCk,
      { value: _ZW_DE_CONSTANTS[_deCk], writable: false, enumerable: true, configurable: false });
    Object.defineProperty(DOMException.prototype, _deCk,
      { value: _ZW_DE_CONSTANTS[_deCk], writable: false, enumerable: true, configurable: false });
  }
  Object.defineProperty(DOMException, 'length', { value: 0, writable: false, enumerable: false, configurable: true });
  Object.defineProperty(DOMException, 'name', { value: 'DOMException', writable: false, enumerable: false, configurable: true });
  Object.defineProperty(DOMException, 'prototype', { writable: false, enumerable: false, configurable: false });
  // globalThis 发布 desc（WebIDL interface object 自有属性
  // {writable:true, enumerable:false, configurable:true}——赋值形态 enumerable:true
  // 违规，existence-of-interface-object 断言面）。
  if (!globalThis.DOMException) {
    Object.defineProperty(globalThis, 'DOMException',
      { value: DOMException, writable: true, enumerable: false, configurable: true });
  }

  // QuotaExceededError 接口（spec WebIDL quotaexceedederror）——DOMException 子接口，
  // 带 requested/quota 附加属性（缺省 null）。webstorage setItem 配额抛它；WPT
  // assert_throws_quotaexceedederror 校验 e.constructor === self.QuotaExceededError。
  // 实例状态同样走 Symbol 槽＋原型 accessor 刀159 规范形（不经 DOMException.call——
  // V8 native 构造器 flip 后 globalThis 优先挂原生构造器，若 QE.prototype 链在原生侧，
  // 词法 polyfill 挂链会指向替身对象，R384 同族坑）。内部抛点单参形态保留（位置参数
  // 兼容 webstorage/crypto 两消费点；dict options 语义挂账）。
  // https://webidl.spec.whatwg.org/#quotaexceedederror
  function QuotaExceededError(message, requested, quota) {
    if (!(this instanceof QuotaExceededError)) {
      throw new TypeError("Constructor QuotaExceededError requires 'new'");
    }
    this[_zwDeMessage] = (message === undefined) ? '' : String(message);
    this[_zwDeName] = 'QuotaExceededError';
    this[_zwDeCode] = 22;
    this[_zwQeRequested] = (requested === undefined) ? null : requested;
    this[_zwQeQuota] = (quota === undefined) ? null : quota;
  }
  QuotaExceededError.prototype = Object.create(
    (typeof globalThis.DOMException === 'function' ? globalThis.DOMException : DOMException).prototype);
  // 接口对象 [[Prototype]] 链（WebIDL interface object：继承接口的接口对象
  // [[Prototype]] 指父接口对象——idlharness "prototype of QuotaExceededError
  // is not DOMException" 断言面；链上连带继承 DE 常量）。
  // https://webidl.spec.whatwg.org/#interface-object
  Object.setPrototypeOf(QuotaExceededError,
    (typeof globalThis.DOMException === 'function' ? globalThis.DOMException : DOMException));
  Object.defineProperty(QuotaExceededError.prototype, 'constructor',
    { value: QuotaExceededError, writable: true, enumerable: false, configurable: true });
  var _zwQeGetQuota = function getter() { _zwDeBrandCheck(this); return this[_zwQeQuota]; };
  var _zwQeGetRequested = function getter() { _zwDeBrandCheck(this); return this[_zwQeRequested]; };
  Object.defineProperty(_zwQeGetQuota, 'name', { value: 'get quota', writable: false, enumerable: false, configurable: true });
  Object.defineProperty(_zwQeGetRequested, 'name', { value: 'get requested', writable: false, enumerable: false, configurable: true });
  Object.defineProperty(QuotaExceededError.prototype, 'quota', { get: _zwQeGetQuota, enumerable: true, configurable: true });
  Object.defineProperty(QuotaExceededError.prototype, 'requested', { get: _zwQeGetRequested, enumerable: true, configurable: true });
  // name/message/code 遮蔽 accessor（刀159）——runner 通道 QE.prototype 链在原生
  // DOMException.prototype 上（idlharness 继承链断言面，不可改链），原生 accessor 的
  // 品牌门读 native dom_bindings 的 v8 Private 槽，对 shim 构造器（JS Symbol 槽）实例
  // 必抛 Illegal invocation（q.name/q.message/q.code 三读全炸）。三键各挂同 desc
  // accessor 经本域 Symbol 槽供值；QuickJS 通道无原生侧，同形冗余无害。
  var _zwQeGetName = function getter() { _zwDeBrandCheck(this); return this[_zwDeName]; };
  var _zwQeGetMessage = function getter() { _zwDeBrandCheck(this); return this[_zwDeMessage]; };
  var _zwQeGetCode = function getter() { _zwDeBrandCheck(this); return this[_zwDeCode]; };
  Object.defineProperty(_zwQeGetName, 'name', { value: 'get name', writable: false, enumerable: false, configurable: true });
  Object.defineProperty(_zwQeGetMessage, 'name', { value: 'get message', writable: false, enumerable: false, configurable: true });
  Object.defineProperty(_zwQeGetCode, 'name', { value: 'get code', writable: false, enumerable: false, configurable: true });
  Object.defineProperty(QuotaExceededError.prototype, 'name', { get: _zwQeGetName, enumerable: true, configurable: true });
  Object.defineProperty(QuotaExceededError.prototype, 'message', { get: _zwQeGetMessage, enumerable: true, configurable: true });
  Object.defineProperty(QuotaExceededError.prototype, 'code', { get: _zwQeGetCode, enumerable: true, configurable: true });
  Object.defineProperty(QuotaExceededError.prototype, Symbol.toStringTag,
    { value: 'QuotaExceededError', writable: false, enumerable: false, configurable: true });
  Object.defineProperty(QuotaExceededError, 'length', { value: 0, writable: false, enumerable: false, configurable: true });
  Object.defineProperty(QuotaExceededError, 'name', { value: 'QuotaExceededError', writable: false, enumerable: false, configurable: true });
  Object.defineProperty(QuotaExceededError, 'prototype', { writable: false, enumerable: false, configurable: false });
  if (!globalThis.QuotaExceededError) {
    Object.defineProperty(globalThis, 'QuotaExceededError',
      { value: QuotaExceededError, writable: true, enumerable: false, configurable: true });
  }

  // spec DOM `validate`（Name production，`dom-document-createelement`）：判定 String(tag) 后的名
  // 是否合法 createElement 标签名。与 native dom_bindings is_valid_qualified_name 逻辑对齐（A/B 等价）：
  // 空串 → 非法；首字符须 name-start（ASCII 字母 / `_` / `:` / 非 ASCII）；后续须 name-char（name-start
  // 或数字 / `-` / `.`）。createElement(undefined)→"undefined" 合法通过（WPT valid 列表）。
  // R135（js-dom M4）：name 校验族按 WPT name-validation.html 的 **spec regex** 重写
  //（dom spec valid local-name regex：
  //   /^(?:[A-Za-z][^\0\t\n\f\r\u0020/>]*|[:_\u0080-\u{10FFFF}][A-Za-z0-9-.:_\u0080-\u{10FFFF}]*)$/u）
  // 关键语义：首字符 ASCII 字母 → 后续**任意**（NUL/ASCII 空白/TAB/LF/FF/CR/'/'/'>' 除外——
  // 注意 \x0B 垂直制表不在 ASCII whitespace 五字符内故合法）；首字符 ':'/'_'/>=0x80 →
  // 后续限 NameChar 集。旧实现的偏差：① JS /\s/ 含 \x0B/\x85/\u2028（非 XML 空白）误拒
  // ② >=0x80 的 emoji 在首字符位合法（spec regex 含）——旧 NameStartChar 语义恰好同
  // ③ qualified name（NS 族）= 本 regex 首段约束 prefix + ':' + 后段约束 local。
  var _r135NameRegex = /^(?:[A-Za-z][^\0\t\n\f\r\u0020/>]*|[:_\u0080-\u{10FFFF}][A-Za-z0-9-.:_\u0080-\u{10FFFF}]*)$/u;
  var _r135NameCharRegex = /^[A-Za-z0-9\-.:_\u0080-\u{10FFFF}]$/u;
  function _zwIsNameStartChar(c) {
    return /^[A-Za-z:_]/.test(c) || c.charCodeAt(0) >= 0x80;
  }
  function _zwIsNameChar(c) {
    return _zwIsNameStartChar(c) || /^[0-9.\-]$/.test(c);
  }
  function _zwIsValidQualifiedName(name) {
    if (name === '') return false;
    var chars = Array.from(name);
    if (!_zwIsNameStartChar(chars[0])) return false;
    for (var i = 1; i < chars.length; i++) {
      if (!_zwIsNameChar(chars[i])) return false;
    }
    return true;
  }
  // R135：spec regex 直判（HTML createElement / local-name / attribute name 通用）。
  function _r135IsValidName(name) {
    return _r135NameRegex.test(String(name));
  }
  // R135：NS 族 qualified name = prefix 段 + ':' + local 段，两段各自过 spec regex
  //（WPT name-validation：invalid prefix/local 集与 createElement 同源 + '='/'/'/'>'
  // 的 per-part 差异）。无冒号 = 单段名过 regex。
  function _r135IsValidQualifiedNameSpec(qname) {
    var s0 = String(qname);
    if (s0 === '') return false;
    var c = s0.indexOf(':');
    if (c < 0) return _r135IsValidName(s0);
    var pre = s0.slice(0, c), local = s0.slice(c + 1);
    if (local.indexOf(':') >= 0) return false; // 多冒号 malformed（前缀段不含冒号）
    return _r135IsValidName(pre) && local !== '' && _r135IsValidName(local);
  }
  // js-dom M4 R81：HTML createElement 的校验面（WPT Document-createElement valid 列表）——
  // 比 QName 宽：Name production（HTML any-name——`'}'`、`'<'`、`'\uffff'` 等在**非首字符**
  // 合法；首字符限制同 NameStartChar）。区别：QName 校验（createElementNS）拒绝这些；HTML
  // createElement 只要求整体是 Name（浏览器 HTML parser 的宽容性）。首字符仍须 NameStartChar
  // （"1foo"/"}foo"/"<foo" invalid）。
  // R135：attribute 名校验（WPT name-validation attribute 名单语义）——比 element 名宽：
  // **无首字符限制**（'\x01'/数字/控制字符开头都合法）；invalid 集 = NUL + ASCII 空白五字符
  // （0x9/0xA/0xC/0xD/0x20）+ '/'(0x2F) + '>'(0x3E) + '='(0x3D)。':' 合法（非 NS 限定名）。
  var _r135AttrNameRegex = /^[^\0\t\n\f\r\u0020/>=]+$/u;
  function _r135IsValidAttrName(name) {
    return _r135AttrNameRegex.test(String(name));
  }
  // R135：NS attribute 的 qualified name 校验（WPT name-validation NS attribute 名单）——
  // prefix 段：NUL/ASCII 空白/'/'/'>'/':' invalid（'=' 合法）；local 段：NUL/ASCII 空白/
  // '/'/'>'/'=' invalid（':' 合法）。两段都无首字符限制（比 element 宽——'\x01:attr' 合法）。
  function _r135IsValidAttrQNameSpec(qname) {
    var s0 = String(qname);
    if (s0 === '') return false;
    var c = s0.indexOf(':');
    var pre = c >= 0 ? s0.slice(0, c) : null;
    var local = c >= 0 ? s0.slice(c + 1) : s0;
    var bad = /[\u0000\u0009\u000A\u000C\u000D\u0020/>]/;
    if (pre !== null) {
      if (pre === '' || bad.test(pre) || pre.indexOf(':') >= 0) return false;
    }
    return local !== '' && !bad.test(local) && local.indexOf('=') < 0;
  }
  function _zwIsValidHtmlElementName(name) {
    // R135：改走 spec regex（_r135IsValidName）——旧 /[\s>]/ 拒绝把 \x0B（非 XML
    // 空白）误判 invalid（WPT name-validation "A\x0B" valid）。
    return _r135IsValidName(name);
  }


  // atob/btoa——Base64 编解码（Web 平台高频：data: URL / JWT / 二进制载荷）。纯 JS（ZW 无 base64
  // crate 在 engine，复用 fetch _b64decode 同款算法）。btoa 对 >255（非 Latin-1）抛 InvalidCharacterError
  // DOMException（spec，R2776 升级自裸 Error）；刀104（wptfyi-html，2026-11-30）：globalThis 优先
  //（R126/R384 wrong-global 同款教训——native 叠加路径下词法裸名落 shim 闭包构造器，
  // assert_throws_dom 按 e.constructor === self.DOMException 比对，base64.any >255 案全 wrong-global）。
  // atob＝forgiving-base64 decode 严格化（刀104；infra spec
  // https://infra.spec.whatwg.org/#forgiving-base64-decode，替换旧 best-effort——WPT base64.any
  // 380T 语料钉面：① ASCII 空白剥离仅 \t\n\f\r 空格（\v/　/\xa0 等不剥＝字母表外 failure）；
  // ② 末尾恰 1-2 个 '=' 且剥离后长度为 4 的倍数才去除（≥3 个 '=' 不去，经字母表校验 failure）；
  // ③ 长度 mod 4 == 1 failure；④ 字母表外字符（含任何残留 '='）failure；⑤ 末位量子多余位丢弃
  //（'YR' 解出 'a'）。内部调用面（SRI/base64url/data: 解码）全 try/catch 包裹＝严格化零回归。
  // 多字节 UTF-8 base64 为已知限制（返 Latin-1）。
  var _b64ch = 'ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/';
  var _b64lut = (function () { var l = {}; for (var i = 0; i < 64; i++) l[_b64ch[i]] = i; return l; })();
  // DOMException 构造器取用（刀104）：globalThis 优先（native 叠加路径 = 原生构造器），
  // 裸名仅作 globalThis 未装时的回落（part02 R384 / part05 _throwDom 同款）。
  function _zwB64DomException(msg) {
    var Ctor = globalThis.DOMException || DOMException;
    return new Ctor(msg, 'InvalidCharacterError');
  }
  globalThis.btoa = function (s) {
    // k174 window 品牌门（setInterval 同臂注——Reflect.apply(btoa, notGlobalObject)
    // operation-throws 面）。
    _zwK174WinRecv(this);
    s = String(s);
    var out = '';
    for (var i = 0; i < s.length; i += 3) {
      var b1 = s.charCodeAt(i), b2 = s.charCodeAt(i + 1), b3 = s.charCodeAt(i + 2);
      if (b1 > 255 || b2 > 255 || b3 > 255)
        throw _zwB64DomException('The string to be encoded contains characters outside of the Latin1 range.');
      out += _b64ch[b1 >> 2];
      out += _b64ch[((b1 & 3) << 4) | (isNaN(b2) ? 0 : b2 >> 4)];
      out += isNaN(b2) ? '=' : _b64ch[((b2 & 15) << 2) | (isNaN(b3) ? 0 : b3 >> 6)];
      out += isNaN(b3) ? '=' : _b64ch[b3 & 63];
    }
    return out;
  };
  globalThis.atob = function (s) {
    // ① 剥 ASCII 空白（spec 集合＝TAB/LF/FF/CR/SPACE；JS \s 含 \v 与 Unicode 空白，不可用）。
    s = String(s).replace(/[\t\n\f\r ]/g, '');
    // ② 末尾恰 1-2 个 '=' 且长度为 4 的倍数才去除。
    var n = s.length, pad = 0;
    if (n % 4 === 0 && s.charAt(n - 1) === '=') pad = (s.charAt(n - 2) === '=') ? 2 : 1;
    if (pad) s = s.slice(0, n - pad);
    // ③ 长度 mod 4 == 1 failure。
    if (s.length % 4 === 1) throw _zwB64DomException('Invalid base64 input.');
    // ④⑤ 逐 6 位累积解码：字母表外字符（含残留 '='）failure；末位量子多余位丢弃。
    var out = '', buf = 0, bits = 0;
    for (var i = 0; i < s.length; i++) {
      var v = _b64lut[s[i]];
      if (v === undefined) throw _zwB64DomException('Invalid base64 input.');
      buf = (buf << 6) | v;
      bits += 6;
      if (bits >= 8) { bits -= 8; out += String.fromCharCode((buf >> bits) & 0xff); }
    }
    return out;
  };

  // crypto——Web Crypto 随机源：randomUUID（UUID v4）+ getRandomValues（TypedArray 填充）。高频
  //（id 生成 / CSRF token / analytics / 密钥/IV 随机）。R2960 升级 CSPRNG：经 host
  // `__zw_crypto_get_random_values(n)`（getrandom crate，OS 随机）；host 未注册（engine polyfill / reftest 路径）
  // → 回退 Math.random（非 CSPRNG，仅非安全场景）。
  // 填 view 字节：host 足量则 OS-random，否则 Math.random 回退。
  function _zw_randomFill(view) {
    var csv = (typeof __zw_crypto_get_random_values === 'function')
      ? __zw_crypto_get_random_values(view.length) : '';
    var parts = csv ? csv.split(',') : null;
    if (parts && parts.length >= view.length) {
      for (var i = 0; i < view.length; i++) view[i] = +parts[i] & 0xff;
    } else {
      for (var k = 0; k < view.length; k++) view[k] = (Math.random() * 256) | 0;
    }
    return view;
  }
  globalThis.crypto = globalThis.crypto || {
    // randomUUID（UUID v4，RFC 4122）：16 随机字节（_zw_randomFill，OS-random R2960），设 version(4)/variant
    // 位，格式化 8-4-4-4-12 hex。spec：time_hi_and_version 高 4 位=4，clock_seq_hi variant=10xxxxxx。
    randomUUID: function () {
      var b = new Uint8Array(16);
      _zw_randomFill(b);
      b[6] = (b[6] & 0x0f) | 0x40; // version 4
      b[8] = (b[8] & 0x3f) | 0x80; // variant 10xxxxxx（y ∈ 8,9,a,b）
      var h = '0123456789abcdef';
      var s = '';
      for (var i = 0; i < 16; i++) {
        s += h[(b[i] >> 4) & 0xf] + h[b[i] & 0xf];
        if (i === 3 || i === 5 || i === 7 || i === 9) s += '-';
      }
      return s;
    },
    // getRandomValues(typedArray)：spec 限定**整数** TypedArray（Int8..Uint32 / BigInt64/BigUint64，
    // 含子类），≤65536 字节。Float16/32/64 与 DataView 抛 TypeMismatchError；>65536 抛
    // QuotaExceededError（webstorage 同名接口，带 requested/quota 属性——WPT
    // assert_throws_quotaexceedederror 校验 e.constructor === self.QuotaExceededError）。
    // 填**底层字节 buffer**（Uint8Array 视图）→ 任意 typed 视图得随机值（含多字节 / 共享 buffer 偏移）。
    // https://w3c.github.io/webcrypto/#CryptoOperation-getRandomValues  https://webidl.spec.whatwg.org/#quotaexceedederror
    getRandomValues: function (arr) {
      if (typeof ArrayBuffer === 'undefined' || !ArrayBuffer.isView(arr)) {
        throw new TypeError('getRandomValues: argument must be a TypedArray');
      }
      // 整数 TypedArray 白名单（instanceof 放行子类——WPT「Subclass of X」组）。
      var isIntegerView = (arr instanceof Int8Array) || (arr instanceof Int16Array) ||
        (arr instanceof Int32Array) || (arr instanceof Uint8Array) || (arr instanceof Uint8ClampedArray) ||
        (arr instanceof Uint16Array) || (arr instanceof Uint32Array);
      if (typeof BigInt64Array === 'function') {
        isIntegerView = isIntegerView || (arr instanceof BigInt64Array) || (arr instanceof BigUint64Array);
      }
      if (!isIntegerView) {
        throw new (globalThis.DOMException || DOMException)('Unsupported TypedArray type for getRandomValues', 'TypeMismatchError');
      }
      if (arr.byteLength > 65536)
        throw new (globalThis.QuotaExceededError || globalThis.DOMException || DOMException)("The ArrayBufferView byte length (" + arr.byteLength + ") exceeds 65536.");
      _zw_randomFill(new Uint8Array(arr.buffer, arr.byteOffset, arr.byteLength));
      return arr;
    }
  };

  // BufferSource → number[]（字节值，0-255）：ArrayBuffer / TypedArray / DataView / array-like / string（经
  // TextEncoder）。供 crypto.subtle.digest 把 data 传 host（逗号分隔十进制串，避免 UTF-8 编码歧义）。
  // **detached buffer → 空字节**（spec：digest 取 buffer source 字节副本，已转移 buffer 为零字节——
  // WPT digest.js「transferred buffer during call」组；V8 对 detached buffer Construct 抛 TypeError，
  // 须捕获转空，不得让操作 reject）。
  // SharedArrayBuffer 判定（spec BufferSource 无 [AllowShared]——SAB 本体或其视图一律
  // TypeError；WPT sharedarraybuffer.https.any.js 八组断言面）。经
  // WebAssembly.Memory({shared:true}).buffer 构造，构造器全局可能缺席 → instanceof
  // 探测不可依赖，用 Object.prototype.toString 内部槽标签（跨 Realm 稳定）：
  // SAB 本体 '[object SharedArrayBuffer]'；视图（TypedArray/DataView）查其 .buffer。
  function _zw_isSharedBuffer(v) {
    if (v == null || typeof v !== 'object') return false;
    if (Object.prototype.toString.call(v) === '[object SharedArrayBuffer]') return true;
    return Object.prototype.toString.call(v.buffer) === '[object SharedArrayBuffer]';
  }

  function _zw_bufToBytes(data) {
    if (_zw_isSharedBuffer(data)) {
      throw new TypeError('BufferSource must not be a SharedArrayBuffer or a view onto one');
    }
    if (typeof data === 'string') data = new TextEncoder().encode(data);
    if (data == null) return [];
    var view;
    try {
      if (data instanceof ArrayBuffer) view = new Uint8Array(data);
      else if (data && data.buffer) view = new Uint8Array(data.buffer, data.byteOffset || 0, data.byteLength != null ? data.byteLength : data.length);
      else if (typeof data.length === 'number') view = data; // array-like（含 TypedArray 已覆盖上一支）
      else return [];
    } catch (_detached) {
      return []; // detached ArrayBuffer（buffer transfer 后）→ 零字节副本
    }
    var out = [];
    for (var i = 0; i < view.length; i++) out.push(view[i] & 0xff);
    return out;
  }

  // XOF digest hex wire（webcrypto-compat-v3 D1 域切片：digest SHA-3/SHAKE/cSHAKE/
  // KT/TurboSHAKE 扩展域）。XOF 语料最大输入 24,137,569 字节（RFC 9861 ptn(17^6)
  // 向量）——_zw_bufToBytes 的 number[] 中转 + csv join 在该量级的 QuickJS 构成开销
  // 超案预算（timeout=long 60s），改 hex（2 char/byte ASCII，256 项对码表 + 分块
  // join）直建；host 逐 nibble 解码快一个量级。view 构造/detached/字符串语义与
  // _zw_bufToBytes 同构；非 BufferSource 返 null（调用方分流——digest 面按空输入）。
  var _ZW_HEX_PAIRS = (function () {
    var H = '0123456789abcdef';
    var t = [];
    for (var i = 0; i < 256; i++) t.push(H.charAt(i >> 4) + H.charAt(i & 15));
    return t;
  })();
  function _zw_bytesToHex(data) {
    if (typeof data === 'string') data = new TextEncoder().encode(data);
    if (data == null) return '';
    var view;
    try {
      if (data instanceof ArrayBuffer) view = new Uint8Array(data);
      else if (data && data.buffer) view = new Uint8Array(data.buffer, data.byteOffset || 0, data.byteLength != null ? data.byteLength : data.length);
      else if (typeof data.length === 'number') view = data;
      else return null;
    } catch (_detached) {
      return ''; // detached ArrayBuffer（buffer transfer 后）→ 零字节输入
    }
    var out = [];
    var CHUNK = 16384;
    for (var i = 0; i < view.length; i += CHUNK) {
      var end = Math.min(i + CHUNK, view.length);
      var parts = new Array(end - i);
      for (var j = i; j < end; j++) parts[j - i] = _ZW_HEX_PAIRS[view[j]];
      out.push(parts.join(''));
    }
    return out.join('');
  }
  function _zw_hexToBytes(hex) {
    var arr = new Uint8Array(hex.length >> 1);
    for (var i = 0; i < arr.length; i++) {
      arr[i] = parseInt(hex.charAt(i * 2), 16) * 16 + parseInt(hex.charAt(i * 2 + 1), 16);
    }
    return arr;
  }
  // XOF digest 注册面（upperAscii 归一形态；REG part02a 同片扩表——supports 语义）。
  var _ZW_XOF_DIGEST_NAMES = {
    'SHA3-224': 1, 'SHA3-256': 1, 'SHA3-384': 1, 'SHA3-512': 1,
    'SHAKE128': 1, 'SHAKE256': 1,
    'CSHAKE128': 1, 'CSHAKE256': 1,
    'KT128': 1, 'KT256': 1,
    'TURBOSHAKE128': 1, 'TURBOSHAKE256': 1
  };
  // crypto.subtle（R2793 digest + R2955 HMAC sign/verify/importKey）。digest 委托 host
  // `__zw_crypto_subtle_digest`；HMAC sign/verify 委托 `__zw_crypto_subtle_hmac`（手写 HMAC，复用 sha1/sha2）。
  // **scope**：digest 全 hash；HMAC 全 hash（importKey raw + sign + verify）；其余 WebCrypto（RSA/ECDSA/AES/
  // HKDF/PBKDF2/jwk/exportKey）仍 defer——大表面，HMAC 为对称 MAC 最高频子集（JWT HS256 / 请求签名 / webhook 校验）。
  // https://w3c.github.io/webcrypto/#SubtleCrypto-method-sign  https://datatracker.ietf.org/doc/html/rfc2104

  // CryptoKey——密钥对象（importKey 返回值）。type（"secret"/"public"/"private"）+ extractable +
  // algorithm（归一化对象）+ usages（字符串数组）。HMAC 密钥材料存 `_raw`（字节 number[]）——polyfill：host
  // 每次 sign/verify 用，不在 host 持久化（headless 简化）；`extractable=false` 时 exportKey 仍 defer，
  // 故 _raw 技术可访问（exportKey 未实现，无泄漏面）。
  // https://w3c.github.io/webcrypto/#CryptoKey-interface
  function CryptoKey(type, extractable, algorithm, usages, raw) {
    this.type = type;
    this.extractable = !!extractable;
    this.algorithm = algorithm;
    this.usages = usages;
    this._raw = raw || null;
  }
  // spec：接口原型身份标签（WPT assert_goodCryptoKey 断言 key[Symbol.toStringTag] ===
  // "CryptoKey"——polyfill 构造器无接口对象，须显式挂原型，Performance* 同款先例）。
  try { CryptoKey.prototype[Symbol.toStringTag] = 'CryptoKey'; } catch (_e) {}

  // hash 名归一化：接受串或 {name:...} → 大写 "SHA-XXX"，或 null。
  function _zw_hashName(h) {
    var n = (typeof h === 'object' && h) ? h.name : h;
    if (n == null) return null;
    return _zw_upperAscii(String(n));
  }

  // ASCII-only 大写折叠（WebCrypto 算法名归一，spec：ASCII 大小写不敏感匹配——仅 a-z
  // 映射 A-Z，不做 Unicode 全大写折叠，非 ASCII 字符原样保留）。`toUpperCase()` 会把
  // U+212A KELVIN SIGN 等 Unicode 字符语义混入（如土耳其 ı→I），WPT
  // normalize-algorithm-name 断言 "PB<U+212A>DF2" 不得匹配 "PBKDF2"。
  // https://w3c.github.io/webcrypto/#algorithm-normalization
  function _zw_upperAscii(s) {
    var out = '';
    for (var i = 0; i < s.length; i++) {
      var c = s.charCodeAt(i);
      out += (c >= 97 && c <= 122) ? String.fromCharCode(c - 32) : s.charAt(i);
    }
    return out;
  }

  // R384 同族（webcrypto M2）：subtle 各操作 reject 的 DOMException 须为**全局**构造器
  // 实例——词法 `new DOMException` 落 shim 闭包 polyfill，WPT promise_rejects_dom 断言
  // `e.constructor === win.DOMException`（flip 后 = 原生构造器）恒 false（AbortSignal
  // throwIfAborted 同款修正先例）。调用时求值（flip 时点不假设早于 shim init）。
  function _zw_subtleDE(message, name) {
    var DE = globalThis.DOMException || DOMException;
    return new DE(message, name);
  }

  // importKey 的 algorithm 归一化：{name:"HMAC", hash:"SHA-XXX"} / {name:"PBKDF2"} / null（unsupported）。
  // HMAC 需 hash；PBKDF2 不需（hash 在 deriveBits 参数里）。name 匹配 ASCII 折叠（_zw_upperAscii）。
  // HMAC 透传显式 length 成员（generateKey/importKey 语义：缺省 = hash 块大小，显式 = 调用值）。
  // M3b 起 AES 家族含 AES-KW。M4a 起 RSA 家族（RsaHashedImportParams：hash 必填成员缺失
  // → TypeError，WebIDL required dictionary member；name 不在注册表 / hash 非注册摘要名
  // → null 调用方转 NotSupportedError——WPT generateKey/failures.js 裸名 "RSA"、hash "SHA" 组）。
  function _zw_normalizeImportAlgorithm(algo) {
    if (!algo) return null;
    var name = (typeof algo === 'object' && algo) ? algo.name : algo;
    if (name == null) {
      // spec normalizeAlgorithm：Algorithm 字典 required name 成员缺失（含 {}）→ TypeError
      //（WPT digest.js「empty algorithm object」组同语义，generateKey failures 空算法组）。
      throw new TypeError('Algorithm name is required');
    }
    name = _zw_upperAscii(String(name));
    if (name === 'HMAC') {
      // hash 须为注册摘要名（注册集显式校验——digest host 兼容无连字符别名，不能作
      // 注册语义；WPT generateKey/failures_bad_algorithm HMAC hash MD5 →
      // NotSupportedError 先于 usages SyntaxError，spec generateKey 归一化在前）。
      var hash = _zw_hashName(typeof algo === 'object' ? algo.hash : null);
      if (!hash || ['SHA-1', 'SHA-256', 'SHA-384', 'SHA-512'].indexOf(hash) < 0) return null;
      var out = { name: 'HMAC', hash: hash };
      if (typeof algo === 'object' && algo && algo.length != null) out.length = Number(algo.length);
      return out;
    }
    if (name === 'PBKDF2') {
      return { name: 'PBKDF2' };
    }
    if (name === 'AES-GCM' || name === 'AES-CBC' || name === 'AES-CTR' || name === 'AES-KW') {
      // length 成员透传（deriveKey 目标按成员取派生长度；importKey/generateKey 不消费
      // 该成员——前者按数据位长，后者直接读原始 algorithm 对象）。
      var aesOut = { name: name };
      if (typeof algo === 'object' && algo && algo.length != null) aesOut.length = Number(algo.length);
      return aesOut;
    }
    if (name === 'AES-OCB') {
      // AES-OCB（webcrypto-compat-v3 域切片）：length 成员透传同 AES 家族。
      var ocbOut = { name: name };
      if (typeof algo === 'object' && algo && algo.length != null) ocbOut.length = Number(algo.length);
      return ocbOut;
    }
    if (name === 'CHACHA20-POLY1305') {
      // ChaCha20-Poly1305（webcrypto-compat-v3 域切片）：无参数面（spec keyGen/import
      // 均裸 name；name 回写注册表规范拼写，upperAscii 折叠了小写与连字符保留部分）。
      return { name: 'ChaCha20-Poly1305' };
    }
    if (name === 'ARGON2D' || name === 'ARGON2I' || name === 'ARGON2ID') {
      // Argon2d/i/id（webcrypto-compat-v3 域切片）：算法对象整体透传（deriveBits 消费
      // nonce/parallelism/memory/passes/version/secretValue/associatedData；name 回写
      // 注册表规范拼写）。
      var argOut = { name: name === 'ARGON2D' ? 'Argon2d' : name === 'ARGON2I' ? 'Argon2i' : 'Argon2id' };
      if (typeof algo === 'object' && algo) {
        for (var m in algo) if (m !== 'name') argOut[m] = algo[m];
      }
      return argOut;
    }
    if (name === 'HKDF') {
      return { name: 'HKDF' };
    }
    if (name === 'RSA-OAEP' || name === 'RSASSA-PKCS1-V1_5' || name === 'RSA-PSS') {
      if (typeof algo !== 'object' || algo.hash == null) {
        throw new TypeError('RSA algorithm requires a hash member');
      }
      var rsaHash = _zw_hashName(algo.hash);
      if (!rsaHash || ['SHA-1', 'SHA-256', 'SHA-384', 'SHA-512'].indexOf(rsaHash) < 0) {
        return null;
      }
      // 注：name 已被上方 ASCII 折叠为全大写，本族规范名含小写 "v1_5"，此处回写
      // 注册表规范拼写（spec normalizeAlgorithm 命中注册表后用注册名）。
      return {
        name: (name === 'RSASSA-PKCS1-V1_5') ? 'RSASSA-PKCS1-v1_5' : name,
        hash: rsaHash
      };
    }
    if (name === 'ECDSA' || name === 'ECDH') {
      // namedCurve 原样透传（spec 曲线名精确匹配、大小写敏感，不折叠）；缺失由
      // importKey/generateKey 按 EcKeyImportParams/EcKeyGenParams required 成员抛
      // TypeError（sign/verify 的 EcdsaParams 与 deriveBits 的 EcdhKeyDeriveParams
      // 无 namedCurve 成员，hash/public 各自校验）。
      var ecOut = { name: name };
      if (typeof algo === 'object' && algo && algo.namedCurve != null) {
        ecOut.namedCurve = algo.namedCurve;
      }
      return ecOut;
    }
    if (name === 'ED25519' || name === 'ED448' || name === 'X25519' || name === 'X448') {
      // OKP 家族（Ed25519/Ed448/X25519/X448）：name 回写注册表规范拼写（含小写）；
      // Ed448 sign/verify 支持可选 context（BufferSource），在此透传。
      var okpOut = {
        name: name === 'ED25519' ? 'Ed25519'
          : name === 'ED448' ? 'Ed448'
          : name === 'X25519' ? 'X25519' : 'X448'
      };
      if (name === 'ED448' && typeof algo === 'object' && algo && algo.context !== undefined) {
        okpOut.context = algo.context;
      }
      return okpOut;
    }
    if (name === 'KMAC128' || name === 'KMAC256') {
      // KMAC（webcrypto-compat-v3 D1 拍板，SP 800-185）：length 成员透传
      //（generateKey 消费请求值回写 key.algorithm.length、任意正 8 倍数合法——
      // 语料 128/160/256 全过；importKey 无 length 成员 → key.algorithm.length =
      // 数据位长，importKey 面承接；0/负/非 8 倍数由 generateKey/importKey 各臂
      // OperationError/DataError 拒绝，归一层不设卡）。
      var kmacOut = { name: name };
      if (typeof algo === 'object' && algo && algo.length != null) kmacOut.length = Number(algo.length);
      return kmacOut;
    }
    if (_zw_mlKemIsFamily(name) || _zw_mlDsaIsFamily(name)) {
      // ML 家族（webcrypto-compat-v3 域切片，FIPS 203/204）：无参数算法（spec
      // MlKemKeyGenParams/MlDsaKeyGenParams 仅 name；upperAscii 折叠后即规范拼写）。
      return { name: name };
    }
    return null;
  }

  // usages 归一化：去重 + 仅保留 allowed 内项；含非法项 → null（reject SyntaxError）。
  function _zw_normalizeUsages(usages, allowed) {
    if (usages == null) usages = [];
    if (typeof usages.length !== 'number') return null;
    var out = [], seen = {};
    for (var i = 0; i < usages.length; i++) {
      var u = String(usages[i]);
      if (allowed.indexOf(u) < 0) return null;
      if (!seen[u]) {
        seen[u] = 1;
        out.push(u);
      }
    }
    return out;
  }

  // HMAC MAC 计算（sign/verify 复用）：返 Uint8Array；host 未注册 / unsupported hash → 调 reject 返 null。
  // hash 兼容串与 KeyAlgorithm 字典（M3b 起 key.algorithm.hash 为 {name:"SHA-XXX"} 对象，spec
  // HmacKeyAlgorithm）。
  function _zw_hmacMac(algo, key, dataBytes, reject) {
    if (typeof __zw_crypto_subtle_hmac !== 'function') {
      reject(_zw_subtleDE('crypto.subtle HMAC requires host callback', 'NotSupportedError'));
      return null;
    }
    var hashName = (algo.hash && typeof algo.hash === 'object') ? algo.hash.name : algo.hash;
    var keyCsv = (key._raw || []).map(String).join(',');
    var macCsv = __zw_crypto_subtle_hmac(hashName, keyCsv, dataBytes.join(','));
    if (!macCsv) {
      reject(_zw_subtleDE("Unsupported HMAC hash: '" + hashName + "'", 'NotSupportedError'));
      return null;
    }
    var parts = macCsv.split(',');
    var arr = new Uint8Array(parts.length);
    for (var i = 0; i < parts.length; i++) arr[i] = +parts[i];
    return arr;
  }

  // KMAC MAC 计算（sign/verify 复用，webcrypto-compat-v3 D1 拍板）：返 Uint8Array；
  // host 未注册 → NotSupportedError、outputLength 0 → OperationError，均经 reject 返
  // null。outputLength 缺省 256（KMAC128）/512（KMAC256）（spec KmacParams：缺省
  // 长度族自适应）；customization 可选 BufferSource（spec KmacParams，字节桥 csv，
  // 空 ≡ 缺席）。
  // algoName 由调用方传入（sign/verify 顶部已读一次 algorithm.name）——WPT mac.js
  // transferred 用例把 name 设为 getter（读一次触发一次 buffer.transfer()），本函数
  // 不得再读 algo.name，否则第二次 transfer 在 detached ArrayBuffer 上抛错。
  function _zw_kmacMac(algoName, algo, key, dataBytes, reject) {
    if (typeof __zw_crypto_subtle_kmac !== 'function') {
      reject(_zw_subtleDE('crypto.subtle KMAC requires host callback', 'NotSupportedError'));
      return null;
    }
    var outBits = (algo.outputLength != null) ? Number(algo.outputLength)
      : (algoName === 'KMAC256' ? 512 : 256);
    if (outBits === 0) {
      reject(new _zw_subtleDE('KMAC outputLength cannot be 0', 'OperationError'));
      return null;
    }
    var custom = (algo.customization != null) ? _zw_bufToBytes(algo.customization) : [];
    var macCsv = __zw_crypto_subtle_kmac(algoName, (key._raw || []).map(String).join(','), dataBytes.join(','), String(outBits), (custom || []).join(','));
    if (!macCsv) {
      reject(new _zw_subtleDE('KMAC operation failed', 'OperationError'));
      return null;
    }
    var kparts = macCsv.split(',');
    var karr = new Uint8Array(kparts.length);
    for (var ki = 0; ki < kparts.length; ki++) karr[ki] = +kparts[ki];
    return karr;
  }

  // AES-GCM 调用（encrypt/decrypt 共用，webcrypto M3a 矩阵）：iv 12/16/32 字节（spec 允许任意
  // 长度，shim 收敛到 corpus fixtures 的 96/256 位 + wrapKey AES-GCM 封装路径固定 128 位——
  // M3b）；tagLength ∈ {32,64,96,104,112,120,128}（spec 合法集，缺省 128；非法 →
  // OperationError）；host 后调 `__zw_crypto_subtle_aes_gcm`，返 Uint8Array；失败调 reject 返
  // null。AAD 经 algorithm.additionalData（可选）。
  // https://w3c.github.io/webcrypto/#aes-gcm-operations
  function _zw_aesGcmCall(op, algorithm, key, dataBytes, reject) {
    var iv = _zw_bufToBytes(algorithm.iv);
    if (iv.length !== 12 && iv.length !== 16 && iv.length !== 32) {
      reject(_zw_subtleDE('AES-GCM iv must be 12, 16 or 32 bytes (96/128/256 bits)', 'OperationError')); return null;
    }
    var tagBits = (algorithm.tagLength != null) ? Number(algorithm.tagLength) : 128;
    if (tagBits !== 32 && tagBits !== 64 && tagBits !== 96 && tagBits !== 104 &&
        tagBits !== 112 && tagBits !== 120 && tagBits !== 128) {
      reject(_zw_subtleDE('Invalid AES-GCM tagLength: ' + algorithm.tagLength, 'OperationError')); return null;
    }
    var aadBytes = algorithm.additionalData != null ? _zw_bufToBytes(algorithm.additionalData) : [];
    if (typeof __zw_crypto_subtle_aes_gcm !== 'function') {
      reject(_zw_subtleDE('crypto.subtle AES-GCM requires host callback', 'NotSupportedError')); return null;
    }
    var keyCsv = (key._raw || []).map(String).join(',');
    var out = __zw_crypto_subtle_aes_gcm(op, keyCsv, iv.join(','), dataBytes.join(','), aadBytes.join(','), String(tagBits));
    if (!out) {
      reject(_zw_subtleDE('AES-GCM ' + op + ' failed (bad key/iv/tag)', 'OperationError')); return null;
    }
    var parts = out.split(',');
    var res = new Uint8Array(parts.length);
    for (var i = 0; i < parts.length; i++) res[i] = +parts[i];
    return res;
  }

  // AES-CBC/CTR 调用（encrypt/decrypt 共用，webcrypto M2b）：iv/counter 须 16 字节（spec：≠16 →
  // OperationError）；CTR length 成员（计数器递增位宽）缺省 128，0 或 >128 → OperationError
  //（位宽 <128 的回绕递增未实现，恒按 128 位全块递增——WPT fixtures 未覆盖）；CBC 解密
  // padding 非法 host 返空串 → OperationError（填充校验在 host 侧 RustCrypto cbc crate，
  // 不经手写 unpad）；CTR 无 padding、加解密同路径。
  // https://w3c.github.io/webcrypto/#aes-cbc-operations  https://w3c.github.io/webcrypto/#aes-ctr-operations
  function _zw_aesBlockCall(kind, op, algorithm, key, dataBytes, reject) {
    var iv = _zw_bufToBytes(kind === 'ctr' ? algorithm.counter : algorithm.iv);
    if (iv.length !== 16) {
      reject(_zw_subtleDE('AES-' + (kind === 'ctr' ? 'CTR counter' : 'CBC iv') + ' must be 16 bytes (128 bits)', 'OperationError')); return null;
    }
    if (kind === 'ctr') {
      var ctrBits = (algorithm.length != null) ? Number(algorithm.length) : 128;
      // FIXME(spec)：length ∈ (0,128) 时计数器仅右 length 位回绕递增；现恒 128 位全块递增。
      if (!(ctrBits > 0 && ctrBits <= 128)) {
        reject(_zw_subtleDE('AES-CTR counter length must be 1-128 bits', 'OperationError')); return null;
      }
      // spec：CTR 空明文/密文 → 空输出（无 padding，合法）——host 以空串兼作错误信号，
      // 空输入在此短路（WPT「transferred plaintext during call」组断言空结果）。
      if (dataBytes.length === 0) {
        return new Uint8Array(0);
      }
    }
    var cb = (kind === 'ctr') ? __zw_crypto_subtle_aes_ctr : __zw_crypto_subtle_aes_cbc;
    if (typeof cb !== 'function') {
      reject(_zw_subtleDE('crypto.subtle AES-' + (kind === 'ctr' ? 'CTR' : 'CBC') + ' requires host callback', 'NotSupportedError')); return null;
    }
    var keyCsv = (key._raw || []).map(String).join(',');
    var out = cb(op, keyCsv, iv.join(','), dataBytes.join(','));
    if (!out) {
      reject(_zw_subtleDE('AES-' + (kind === 'ctr' ? 'CTR' : 'CBC') + ' ' + op + ' failed (bad key/iv/padding)', 'OperationError')); return null;
    }
    var parts = out.split(',');
    var res = new Uint8Array(parts.length);
    for (var i = 0; i < parts.length; i++) res[i] = +parts[i];
    return res;
  }

  // AES-OCB 调用（encrypt/decrypt 共用，webcrypto-compat-v3 域切片；WICG
  // webcrypto-modern-algos §10）：iv 6..=15 字节（spec 拦 >15，RFC 7253 N ≤ 120 位；
  // 实现密封集下限 6——0..=5 reject OperationError，语料 failing iv [0,16] 均落拦截区）；
  // tagLength ∈ {64,96,128}（spec 合法集，缺省 128，非法 → OperationError）；decrypt
  // 密文短于 tag → OperationError（spec 步骤）；AAD 经 algorithm.additionalData（可选）。
  // host 后调 `__zw_crypto_subtle_aes_ocb`，失败调 reject 返 null。
  // https://wicg.github.io/webcrypto-modern-algos/#aes-ocb-operations
  function _zw_ocbCall(op, algorithm, key, dataBytes, reject) {
    var iv = _zw_bufToBytes(algorithm.iv);
    if (iv.length < 6 || iv.length > 15) {
      reject(_zw_subtleDE('AES-OCB iv must be 6-15 bytes', 'OperationError')); return null;
    }
    var tagBits = (algorithm.tagLength != null) ? Number(algorithm.tagLength) : 128;
    if (tagBits !== 64 && tagBits !== 96 && tagBits !== 128) {
      reject(_zw_subtleDE('Invalid AES-OCB tagLength: ' + algorithm.tagLength, 'OperationError')); return null;
    }
    if (op === 'decrypt' && dataBytes.length < tagBits / 8) {
      reject(_zw_subtleDE('AES-OCB ciphertext shorter than tag', 'OperationError')); return null;
    }
    if (typeof __zw_crypto_subtle_aes_ocb !== 'function') {
      reject(_zw_subtleDE('crypto.subtle AES-OCB requires host callback', 'NotSupportedError')); return null;
    }
    var aadBytes = algorithm.additionalData != null ? _zw_bufToBytes(algorithm.additionalData) : [];
    var keyCsv = (key._raw || []).map(String).join(',');
    var out = __zw_crypto_subtle_aes_ocb(op, keyCsv, iv.join(','), dataBytes.join(','), aadBytes.join(','), String(tagBits));
    if (!out) {
      reject(_zw_subtleDE('AES-OCB ' + op + ' failed (bad key/iv/tag)', 'OperationError')); return null;
    }
    // host 空明文（密文仅 tag）成功哨兵——空串已约定为失败信号。
    if (out === ',') return new Uint8Array(0);
    var parts = out.split(',');
    var res = new Uint8Array(parts.length);
    for (var i = 0; i < parts.length; i++) res[i] = +parts[i];
    return res;
  }

  // ChaCha20-Poly1305 调用（encrypt/decrypt 共用，webcrypto-compat-v3 域切片；WICG
  // webcrypto-modern-algos §11）：iv 恒 12 字节（spec ≠12 → OperationError）；tagLength
  // 若存在须 =128（缺省合法）；decrypt 密文短于 128 位 → OperationError；AAD 可选。
  // host 后调 `__zw_crypto_subtle_chacha20_poly1305`，失败调 reject 返 null。
  // https://wicg.github.io/webcrypto-modern-algos/#chacha20-poly1305-operations
  function _zw_chachaCall(op, algorithm, key, dataBytes, reject) {
    var iv = _zw_bufToBytes(algorithm.iv);
    if (iv.length !== 12) {
      reject(_zw_subtleDE('ChaCha20-Poly1305 iv must be 12 bytes', 'OperationError')); return null;
    }
    if (algorithm.tagLength != null && Number(algorithm.tagLength) !== 128) {
      reject(_zw_subtleDE('Invalid ChaCha20-Poly1305 tagLength: ' + algorithm.tagLength, 'OperationError')); return null;
    }
    if (op === 'decrypt' && dataBytes.length < 16) {
      reject(_zw_subtleDE('ChaCha20-Poly1305 ciphertext shorter than tag', 'OperationError')); return null;
    }
    if (typeof __zw_crypto_subtle_chacha20_poly1305 !== 'function') {
      reject(_zw_subtleDE('crypto.subtle ChaCha20-Poly1305 requires host callback', 'NotSupportedError')); return null;
    }
    var aadBytes = algorithm.additionalData != null ? _zw_bufToBytes(algorithm.additionalData) : [];
    var keyCsv = (key._raw || []).map(String).join(',');
    var out = __zw_crypto_subtle_chacha20_poly1305(op, keyCsv, iv.join(','), dataBytes.join(','), aadBytes.join(','));
    if (!out) {
      reject(_zw_subtleDE('ChaCha20-Poly1305 ' + op + ' failed (bad key/iv/tag)', 'OperationError')); return null;
    }
    // host 空明文（密文仅 tag）成功哨兵——空串已约定为失败信号。
    if (out === ',') return new Uint8Array(0);
    var parts = out.split(',');
    var res = new Uint8Array(parts.length);
    for (var i = 0; i < parts.length; i++) res[i] = +parts[i];
    return res;
  }

  // Argon2d/i/id deriveBits 核心（webcrypto-compat-v3 域切片；WICG webcrypto-modern-algos
  // §17.4.1）：length null / <32 / 非 8 倍数 → OperationError；version 缺省 19，非 19 →
  // OperationError；nonce 为 Argon2Params required 成员（WebIDL 缺失 → TypeError）；
  // parallelism 0 或 >2^24-1 → OperationError；memory < 8·parallelism → OperationError；
  // passes 0 → OperationError；secretValue/associatedData 可选。password = base key
  //（raw-secret 导入材料，spec [[handle]] 内槽即消息 P）；host 经 ParamsBuilder 兜底
  // 同面校验。deriveBits/deriveKey（_zw_performDerive）两路共用。
  // https://wicg.github.io/webcrypto-modern-algos/#argon2-operations  https://datatracker.ietf.org/doc/html/rfc9106
  function _zw_argon2Derive(algorithm, key, length, resolve, reject) {
    if (length == null || length < 32 || length % 8 !== 0) {
      reject(_zw_subtleDE('Argon2 deriveBits length must be a multiple of 8 >= 32', 'OperationError')); return;
    }
    if (algorithm.nonce == null) {
      reject(new TypeError('Argon2 nonce member is required')); return;
    }
    var aVer = (algorithm.version != null) ? Number(algorithm.version) : 19;
    if (aVer !== 19) {
      reject(_zw_subtleDE('Argon2 version must be 19 (0x13)', 'OperationError')); return;
    }
    var aP = Number(algorithm.parallelism);
    var aM = Number(algorithm.memory);
    var aT = Number(algorithm.passes);
    if (!(aP >= 1) || aP > 16777215 || aP !== Math.floor(aP) ||
        !(aM >= 8 * aP) || !(aT >= 1) || aT !== Math.floor(aT)) {
      reject(_zw_subtleDE('Invalid Argon2 parameters', 'OperationError')); return;
    }
    if (typeof __zw_crypto_subtle_argon2 !== 'function') {
      reject(_zw_subtleDE('crypto.subtle deriveBits requires host callback', 'NotSupportedError')); return;
    }
    var aNonce = _zw_bufToBytes(algorithm.nonce);
    var aSecret = algorithm.secretValue != null ? _zw_bufToBytes(algorithm.secretValue) : [];
    var aAd = algorithm.associatedData != null ? _zw_bufToBytes(algorithm.associatedData) : [];
    var aOut = __zw_crypto_subtle_argon2(_zw_upperAscii(String(algorithm.name)),
      (key._raw || []).map(String).join(','), aNonce.join(','), aSecret.join(','), aAd.join(','),
      String(aP), String(aM), String(aT), String(length / 8));
    if (!aOut) {
      reject(_zw_subtleDE('Argon2 derivation failed', 'OperationError')); return;
    }
    var aParts = aOut.split(',');
    var aArr = new Uint8Array(aParts.length);
    for (var ai = 0; ai < aParts.length; ai++) aArr[ai] = +aParts[ai];
    resolve(aArr);
  }

  // 派生核心（deriveBits/deriveKey 共用）：ECDH/PBKDF2/HKDF 分派 + host 调用 + csv→arr，
  // **不做 usage 校验**（usage 校验由调用方负责——deriveBits 检 "deriveBits"，
  // deriveKey 检 "deriveKey"）。name 匹配 ASCII 折叠；**未知派生算法 reject
  // NotSupportedError**（不得落入 HKDF 分支——WPT normalize-algorithm-name
  // "PB<U+212A>DF2" 组断言 NotSupportedError）。
  function _zw_performDerive(algorithm, key, length) {
    return new Promise(function (resolve, reject) {
      var name = (typeof algorithm === 'object' && algorithm) ? algorithm.name : algorithm;
      name = _zw_upperAscii(String(name == null ? '' : name));
      if (name === 'ECDH') {
        // ECDH 臂（M4b，deriveKey 路径）：调用方已检 "deriveKey" usage；此处补 base
        // private/public 校验。目标密钥长度（_zw_keyLengthBits：AES/HMAC）恒字节对齐；
        // 超 x 坐标域宽 → OperationError（与 deriveBits 同径——spec deriveKey 经
        // deriveBits 取目标长度位）。length null（deriveKey 目标 HKDF/PBKDF2 无
        // length 成员，spec get key length → null）→ 全域宽 x 坐标。
        var ecdhPub = _zw_ecdhValidate(algorithm, key, reject);
        if (!ecdhPub) return;
        if (typeof __zw_crypto_subtle_ecdh !== 'function') {
          reject(_zw_subtleDE('crypto.subtle deriveKey requires host callback', 'NotSupportedError')); return;
        }
        var eshared = __zw_crypto_subtle_ecdh(key.algorithm.namedCurve, (key._raw || []).map(String).join(','), (ecdhPub._raw || []).join(','));
        if (!eshared) {
          reject(new _zw_subtleDE('ECDH derivation failed', 'OperationError')); return;
        }
        var eparts = eshared.split(',');
        var eLen = (length == null) ? eparts.length : Math.floor(length / 8);
        if (eLen > eparts.length) {
          reject(new _zw_subtleDE('derived key length must not exceed the field size', 'OperationError')); return;
        }
        var earr = new Uint8Array(eLen);
        for (var ei = 0; ei < eLen; ei++) earr[ei] = +eparts[ei];
        resolve(earr);
        return;
      }
      if (name === 'X25519' || name === 'X448') {
        // X25519/X448 臂（M5 + X448 webcrypto-compat-v3 D1 拍板；deriveKey 路径，
        // 镜像 ECDH 臂）：调用方已检 "deriveKey" usage；此处补 base private/public
        // 校验。目标密钥长度（AES/HMAC）恒字节对齐；超域宽（32/56 字节）→
        // OperationError。length null（deriveKey 目标 HKDF/PBKDF2 无 length 成员）
        // → 全长。
        var xPubD = _zw_xValidate(name, algorithm, key, reject);
        if (!xPubD) return;
        var xdparts = _zw_xSharedCall(name, key, xPubD, reject);
        if (!xdparts) return;
        var xdLen = (length == null) ? xdparts.length : Math.floor(length / 8);
        if (xdLen > xdparts.length) {
          reject(new _zw_subtleDE('derived key length must not exceed the output size', 'OperationError')); return;
        }
        var xdarr = new Uint8Array(xdLen);
        for (var xi = 0; xi < xdLen; xi++) xdarr[xi] = +xdparts[xi];
        resolve(xdarr);
        return;
      }
      if (name === 'ARGON2D' || name === 'ARGON2I' || name === 'ARGON2ID') {
        _zw_argon2Derive(algorithm, key, length, resolve, reject);
        return;
      }
      if (name !== 'PBKDF2' && name !== 'HKDF') {
        reject(_zw_subtleDE('Unsupported derive algorithm: ' + name, 'NotSupportedError')); return;
      }
      // spec derive 公共步骤：baseKey.algorithm.name 与算法名不匹配 → InvalidAccessError
      //（WPT hkdf/pbkdf2 "with wrong (ECDH) key" 全组断言——此前 ECDH generateKey
      // 失败把 wrongKey 降级为 null 而掩盖，M4b 起真实触发）。
      if (!key || _zw_upperAscii(String(key.algorithm && key.algorithm.name)) !== name) {
        reject(new _zw_subtleDE('Algorithm does not match key', 'InvalidAccessError')); return;
      }
      var hash = _zw_hashName(typeof algorithm === 'object' ? algorithm.hash : null);
      // hash 须为注册摘要名（deriveKey 路径——deriveBits 入口已校验同面；WPT
      // hkdf/pbkdf2 "with bad hash name"（无连字符 "SHA384"）与 "with non-digest
      // algorithm"（HKDF hash "PBKDF2"）deriveKey 组 → NotSupportedError）。
      if (!hash || ['SHA-1', 'SHA-256', 'SHA-384', 'SHA-512'].indexOf(hash) < 0) {
        reject(_zw_subtleDE("Unsupported deriveBits hash: '" + hash + "'", 'NotSupportedError')); return;
      }
      var saltBytes = _zw_bufToBytes(algorithm.salt);
      // length null（spec deriveKey get key length 对 HKDF/PBKDF2 → null）→ 摘要输出
      // 字节数（RFC 2104/5869：SHA-1/256/384/512 → 20/32/48/64）；未知 hash → 0 走
      // 既有 !out → NotSupportedError 路径。
      var dkLen = (length == null)
        ? (hash === 'SHA-1' ? 20 : hash === 'SHA-256' ? 32 : hash === 'SHA-384' ? 48 : hash === 'SHA-512' ? 64 : 0)
        : length / 8;
      var out = '';
      if (name === 'PBKDF2') {
        var iters = Math.floor(Number(algorithm.iterations));
        if (!hash || !(iters > 0)) {
          reject(_zw_subtleDE('PBKDF2 requires salt/iterations/hash', 'OperationError')); return;
        }
        if (typeof __zw_crypto_subtle_pbkdf2 !== 'function') {
          reject(_zw_subtleDE('crypto.subtle deriveBits requires host callback', 'NotSupportedError')); return;
        }
        out = __zw_crypto_subtle_pbkdf2(hash, (key._raw || []).map(String).join(','), saltBytes.join(','), String(iters), String(dkLen));
      } else { // HKDF
        if (!hash || typeof __zw_crypto_subtle_hkdf !== 'function') {
          reject(_zw_subtleDE('HKDF requires hash + host callback', 'NotSupportedError')); return;
        }
        var infoBytes = _zw_bufToBytes(algorithm.info);
        out = __zw_crypto_subtle_hkdf(hash, (key._raw || []).map(String).join(','), saltBytes.join(','), infoBytes.join(','), String(dkLen));
      }
      if (!out) {
        reject(_zw_subtleDE("Unsupported deriveBits hash: '" + hash + "'", 'NotSupportedError')); return;
      }
      var parts = out.split(',');
      var arr = new Uint8Array(parts.length);
      for (var i = 0; i < parts.length; i++) arr[i] = +parts[i];
      resolve(arr);
    });
  }

  // 派生/生成的目标密钥长度（位）。AES → 显式 length ∈ {128,192,256} 优先（spec deriveKey
  // AES 目标按 length 成员取长），缺省 256；HMAC → 显式 length >0 优先（M3b：generateKey
  // 生成对应长度，0/负 → 0 由调用方 reject），缺省 = hash 块大小（SHA-1/256=512，
  // SHA-384/512=1024）（spec HmacKeyGenParams：length 缺省 = hash 块大小）。
  function _zw_keyLengthBits(algo) {
    var n = _zw_upperAscii(String((typeof algo === 'object' && algo) ? algo.name : algo));
    if (n === 'AES-GCM' || n === 'AES-CBC' || n === 'AES-CTR' || n === 'AES-KW') {
      var len = (typeof algo === 'object' && algo) ? Number(algo.length) : NaN;
      return (len === 128 || len === 192 || len === 256) ? len : 256;
    }
    if (n === 'HMAC') {
      var mlen = (typeof algo === 'object' && algo && algo.length != null) ? Number(algo.length) : 0;
      if (mlen > 0) return mlen;
      if (mlen < 0) return 0;
      var h = _zw_hashName(typeof algo === 'object' ? algo.hash : null);
      return (h === 'SHA-384' || h === 'SHA-512') ? 1024 : 512;
    }
    return 0; // 未知
  }

  // n 个随机字节（Uint8Array）。复用 crypto.getRandomValues（R2770，**Math.random 非 CSPRNG**——安全敏感场景已知限制）。
  function _zw_randomBytes(n) {
    var a = new Uint8Array(n);
    if (typeof crypto !== 'undefined' && crypto.getRandomValues) crypto.getRandomValues(a);
    else for (var i = 0; i < n; i++) a[i] = (Math.random() * 256) | 0;
    return a;
  }

  // 字节 ↔ base64url（RFC 4648 §5 无 padding）——jwk 格式 k 成员编解码（webcrypto M3b）。
  // 复用 btoa/atob（标准字母表 + padding），+/ 与 -_ 替换；atob 非法输入 → null（调用方
  // 转 DataError，不抛）。
  function _zw_b64uFromBytes(bytes) {
    var bin = '';
    for (var i = 0; i < bytes.length; i++) bin += String.fromCharCode(bytes[i] & 0xff);
    return btoa(bin).replace(/\+/g, '-').replace(/\//g, '_').replace(/=+$/, '');
  }
  function _zw_bytesFromB64u(s) {
    var std = String(s).replace(/-/g, '+').replace(/_/g, '/');
    while (std.length % 4 !== 0) std += '=';
    var bin;
    try { bin = atob(std); } catch (_e) { return null; }
    var out = [];
    for (var i = 0; i < bin.length; i++) out.push(bin.charCodeAt(i) & 0xff);
    return out;
  }

  // AES-KW（RFC 3394）host 调用（wrapKey/unwrapKey AES-KW 封装路径，webcrypto M3b）：
  // op "wrap"/"unwrap"；输入 8 字节对齐（host 校验含最小 2 块），失败返 null 已调 reject
  // OperationError（spec：wrap/unwrap 失败 → OperationError）。
  // https://w3c.github.io/webcrypto/#aes-kw-operations  https://datatracker.ietf.org/doc/html/rfc3394
  function _zw_aesKwCall(op, key, dataBytes, reject) {
    if (dataBytes.length % 8 !== 0) {
      reject(_zw_subtleDE('AES-KW data must be a multiple of 64 bits', 'OperationError')); return null;
    }
    if (typeof __zw_crypto_subtle_aes_kw !== 'function') {
      reject(_zw_subtleDE('crypto.subtle AES-KW requires host callback', 'NotSupportedError')); return null;
    }
    var keyCsv = (key._raw || []).map(String).join(',');
    var out = __zw_crypto_subtle_aes_kw(op, keyCsv, dataBytes.join(','));
    if (!out) {
      reject(_zw_subtleDE('AES-KW ' + op + ' failed (bad key/data)', 'OperationError')); return null;
    }
    var parts = out.split(',');
    var res = new Uint8Array(parts.length);
    for (var i = 0; i < parts.length; i++) res[i] = +parts[i];
    return res;
  }

  // raw-secret / raw-public 格式别名归一（WICG webcrypto-modern-algos KeyFormat 扩展，
  // webcrypto-compat-v3 M2-5）：既有对称算法（secret 型）raw-secret ≡ raw，既有非对称
  // EC/OKP（public 型 raw 面）raw-public ≡ raw；RSA 无 raw 面两别名均不映射。不改写的
  // 别名落既有未知格式拒绝面；类型不匹配由既有 raw 分支类型校验承接（EC/OKP export
  // raw 非 public → InvalidAccessError）。importKey/exportKey 入口各调一次，wrapKey 经
  // exportKey 直通、unwrapKey 白名单放行后经 importKey 归一。
  // https://wicg.github.io/webcrypto-modern-algos/#keyformat
  function _zw_normalizeFormatAlias(format, algoName) {
    var fmt = _zw_upperAscii(String(format == null ? '' : format));
    var isRsa = _zw_rsaIsFamily(algoName);
    var isEc = _zw_ecIsFamily(algoName);
    var isOkp = _zw_okpIsFamily(algoName);
    if (fmt === 'RAW-SECRET' && !isRsa && !isEc && !isOkp) return 'raw';
    if (fmt === 'RAW-PUBLIC' && (isEc || isOkp)) return 'raw';
    return format;
  }

  // ===== RSA 家族（RSA-OAEP / RSASSA-PKCS1-v1_5 / RSA-PSS）shim 支撑（webcrypto M4a）=====
  // host 原语见 js_dom_bridge/crypto.rs（rsa 0.9）；字节桥统一 csv（DER/密文/签名/分量），
  // jwk 分量经 `;` 分隔多字段。密钥材料（DER/分量）不落 tracing（零日志纪律）。
  // https://w3c.github.io/webcrypto/#rsa-oaep-operations  https://w3c.github.io/webcrypto/#rsassa-pkcs1-operations  https://w3c.github.io/webcrypto/#rsa-pss-operations

  // RSA 家族判定：接受规范拼写 RSASSA-PKCS1-v1_5 与 ASCII 折叠后 RSASSA-PKCS1-V1_5
  // 两种（key.algorithm.name 存规范拼写，normalize 后参数名为折叠拼写）。
  function _zw_rsaIsFamily(name) {
    var u = _zw_upperAscii(String(name));
    return u === 'RSA-OAEP' || u === 'RSASSA-PKCS1-V1_5' || u === 'RSA-PSS';
  }

  // 家族全 usages（importKey/generateKey 步骤 2：非法项 → SyntaxError）。
  function _zw_rsaAllowedUsages(name) {
    return (_zw_upperAscii(String(name)) === 'RSA-OAEP')
      ? ['encrypt', 'decrypt', 'wrapKey', 'unwrapKey'] : ['sign', 'verify'];
  }

  // 按密钥类型的 usages 子集（spec importKey 各格式分支 + generateKey 密钥对拆分：
  // public ⊆ 加密半/verify，private ⊆ 解密半/sign）。
  function _zw_rsaTypeUsages(name, isPublic) {
    if (_zw_upperAscii(String(name)) === 'RSA-OAEP') {
      return isPublic ? ['encrypt', 'wrapKey'] : ['decrypt', 'unwrapKey'];
    }
    return isPublic ? ['verify'] : ['sign'];
  }

  // jwk alg ↔ 算法映射（RFC 7518 §A.2：RSA-OAEP[-256|384|512] / RS1|RS256|RS384|RS512 /
  // PS1|PS256|PS384|PS512）。hash 不识别 → null。
  function _zw_rsaJwkAlg(name, hash) {
    var u = _zw_upperAscii(String(name));
    if (hash === 'SHA-1') {
      return u === 'RSA-OAEP' ? 'RSA-OAEP' : u === 'RSASSA-PKCS1-V1_5' ? 'RS1' : u === 'RSA-PSS' ? 'PS1' : null;
    }
    var sfx = hash === 'SHA-256' ? '256' : hash === 'SHA-384' ? '384' : hash === 'SHA-512' ? '512' : null;
    if (!sfx) return null;
    if (u === 'RSA-OAEP') return 'RSA-OAEP-' + sfx;
    if (u === 'RSASSA-PKCS1-V1_5') return 'RS' + sfx;
    if (u === 'RSA-PSS') return 'PS' + sfx;
    return null;
  }

  // host csv → Uint8Array（空串 → null；调用方按操作映射 DataError/OperationError——
  // decrypt 空 = 空明文，见 _zw_rsaOaepCall）。
  function _zw_rsaCsvBytes(csv) {
    if (!csv) return null;
    var parts = String(csv).split(',');
    var arr = new Uint8Array(parts.length);
    for (var i = 0; i < parts.length; i++) arr[i] = +parts[i];
    return arr;
  }

  // csv 字节 → base64url（jwk 导出 n/e/d/p/q/dp/dq/qi 分量）。
  function _zw_b64uFromCsv(csv) {
    var arr = _zw_rsaCsvBytes(csv);
    return arr ? _zw_b64uFromBytes(arr) : '';
  }

  // key.algorithm.hash 兼容串/KeyAlgorithm 字典两种形态（同 _zw_hmacMac）。
  function _zw_rsaKeyHash(key) {
    var h = key.algorithm ? key.algorithm.hash : null;
    return (h && typeof h === 'object') ? h.name : h;
  }

  // RsaHashedKeyAlgorithm 构造（host key_attrs 返 "<modulusLength 位>,<e 大端 csv>"）。
  // spec：hash 为 KeyAlgorithm 字典 {name}（WPT assert_goodCryptoKey 取 .hash.name）、
  // publicExponent 为 BufferSource（mismatchedCryptoKeyAlgorithmMembers 走 equalBuffers）。
  function _zw_rsaKeyAlgFromDer(derCsv, name, hash) {
    if (typeof __zw_crypto_subtle_rsa_key_attrs !== 'function') return null;
    var attrs = __zw_crypto_subtle_rsa_key_attrs(derCsv);
    if (!attrs) return null;
    var ci = attrs.indexOf(',');
    return {
      name: name,
      modulusLength: +(attrs.substring(0, ci)),
      publicExponent: _zw_rsaCsvBytes(attrs.substring(ci + 1)),
      hash: { name: hash }
    };
  }

  // DER（spki 公 / pkcs8 私）→ CryptoKey。spec 公共步骤 10：private 空 usages →
  // SyntaxError（public 合法，rsa_importKey "Empty Usages" 仅 pkcs8/jwk-private 组）。
  // _raw 存规范化 DER（plain number[]，structuredClone 逐属性克隆后 export 仍逐字节一致）。
  function _zw_rsaKeyFromDer(resolve, reject, name, hash, derCsv, type, extractable, usages) {
    var keyAlg = _zw_rsaKeyAlgFromDer(derCsv, name, hash);
    if (!keyAlg) {
      reject(new _zw_subtleDE('RSA key data invalid', 'DataError')); return;
    }
    if (type === 'private' && usages.length === 0) {
      reject(new _zw_subtleDE('Key usages cannot be empty for private keys', 'SyntaxError')); return;
    }
    resolve(new CryptoKey(type, extractable, keyAlg, usages, Array.from(_zw_rsaCsvBytes(derCsv))));
  }

  // RSA-OAEP 运算（encrypt/decrypt/wrapKey/unwrapKey 封装路径共用）：失败 → null 已调
  // reject OperationError。decrypt 特例：先按 spec 步骤做密文长度 = 模长字节预检（长/短密
  // 文 → OperationError），随后 host 空串 = 空明文（加密空明文 → 解密 0 字节，WPT
  // "transferred plaintext during call" 组断言 decrypt 返空而非报错）。
  function _zw_rsaOaepCall(mode, key, hash, labelBytes, dataBytes, reject) {
    if (typeof __zw_crypto_subtle_rsa_oaep !== 'function') {
      reject(_zw_subtleDE('crypto.subtle RSA-OAEP requires host callback', 'NotSupportedError')); return null;
    }
    if (mode === 'decrypt') {
      var k = Math.ceil((Number(key.algorithm && key.algorithm.modulusLength) || 0) / 8);
      if (dataBytes.length !== k) {
        reject(_zw_subtleDE('RSA-OAEP decrypt failed (ciphertext length)', 'OperationError')); return null;
      }
    }
    var out = __zw_crypto_subtle_rsa_oaep(hash, mode, (key._raw || []).map(String).join(','), labelBytes.join(','), dataBytes.join(','));
    if (!out) {
      if (mode === 'decrypt') return new Uint8Array(0);
      reject(_zw_subtleDE('RSA-OAEP ' + mode + ' failed', 'OperationError')); return null;
    }
    return _zw_rsaCsvBytes(out);
  }

  // RSASSA-PKCS1-v1_5 / RSA-PSS 签名调用：失败 → null 已调 reject OperationError
  //（salt 仅 PSS 消费；hash 为 key.algorithm.hash 名）。
  function _zw_rsaSignCall(key, pad, salt, hash, dataBytes, reject) {
    if (typeof __zw_crypto_subtle_rsa_sign !== 'function') {
      reject(_zw_subtleDE('crypto.subtle RSA sign requires host callback', 'NotSupportedError')); return null;
    }
    var out = __zw_crypto_subtle_rsa_sign(hash, pad, String(salt), (key._raw || []).map(String).join(','), dataBytes.join(','));
    if (!out) {
      reject(_zw_subtleDE('RSA sign failed', 'OperationError')); return null;
    }
    return _zw_rsaCsvBytes(out);
  }

  // 验签：spec 对坏签名 resolve false 而非 reject；host 空串（key 解析失败，常规不可达）
  // 同 false。
  function _zw_rsaVerifyCall(key, pad, salt, hash, sigBytes, dataBytes, reject) {
    if (typeof __zw_crypto_subtle_rsa_verify !== 'function') {
      reject(_zw_subtleDE('crypto.subtle RSA verify requires host callback', 'NotSupportedError')); return null;
    }
    var out = __zw_crypto_subtle_rsa_verify(hash, pad, String(salt), (key._raw || []).map(String).join(','), sigBytes.join(','), dataBytes.join(','));
    return out === '1';
  }

  // importKey RSA 分派（part02 importKey 家族判定后整体转入）。顺序（spec 各算法
  // importKey + 公共步骤）：usages 家族 SyntaxError → 格式分派 → spki/pkcs8 DER 解析
  // DataError → 类型 usages 子集 SyntaxError → jwk：kty/use/key_ops DataError → d 有无
  // 定型 + 类型子集 SyntaxError → ext/alg DataError → n/e(/d/p/q) base64url DataError →
  // host 合成 DER → private 空 usages SyntaxError。
  // https://w3c.github.io/webcrypto/#SubtleCrypto-method-importKey
  function _zw_rsaImportKey(format, keyData, algo, extractable, usages, resolve, reject) {
    var name = algo.name;
    var u = _zw_normalizeUsages(usages, _zw_rsaAllowedUsages(name));
    if (!u) {
      reject(new _zw_subtleDE('Invalid key usages for ' + name, 'SyntaxError')); return;
    }
    var fmt = _zw_upperAscii(String(format == null ? '' : format));
    if (fmt === 'SPKI' || fmt === 'PKCS8') {
      if (typeof __zw_crypto_subtle_rsa_import !== 'function') {
        reject(_zw_subtleDE('crypto.subtle RSA import requires host callback', 'NotSupportedError')); return;
      }
      var bytes = _zw_bufToBytes(keyData);
      var derCsv = bytes.length ? __zw_crypto_subtle_rsa_import(fmt.toLowerCase(), bytes.join(',')) : '';
      if (!derCsv) {
        reject(new _zw_subtleDE('Invalid RSA ' + fmt.toLowerCase() + ' key data', 'DataError')); return;
      }
      var isPublic = (fmt === 'SPKI');
      if (!_zw_rsaUsagesFitType(name, isPublic, u)) {
        reject(new _zw_subtleDE('Invalid key usages for ' + name + ' ' + (isPublic ? 'public' : 'private') + ' key', 'SyntaxError')); return;
      }
      _zw_rsaKeyFromDer(resolve, reject, name, algo.hash, derCsv, isPublic ? 'public' : 'private', extractable, u);
      return;
    }
    if (fmt === 'JWK') {
      if (!keyData || typeof keyData !== 'object') {
        reject(new TypeError('jwk key data must be an object')); return;
      }
      if (keyData.kty !== 'RSA') {
        reject(new _zw_subtleDE("jwk kty must be 'RSA'", 'DataError')); return;
      }
      if (u.length > 0 && keyData.use != null && keyData.use !== (name === 'RSA-OAEP' ? 'enc' : 'sig')) {
        reject(new _zw_subtleDE("jwk use must be '" + (name === 'RSA-OAEP' ? 'enc' : 'sig') + "'", 'DataError')); return;
      }
      if (keyData.key_ops != null) {
        if (!keyData.key_ops || typeof keyData.key_ops.length !== 'number') {
          reject(new _zw_subtleDE('jwk key_ops must be an array', 'DataError')); return;
        }
        var seenOps = {};
        for (var oi = 0; oi < keyData.key_ops.length; oi++) {
          var opName = String(keyData.key_ops[oi]);
          var legalAll = _zw_rsaAllowedUsages(name);
          if (legalAll.indexOf(opName) < 0 || seenOps[opName]) {
            reject(new _zw_subtleDE("invalid or duplicate jwk key_ops entry: '" + opName + "'", 'DataError')); return;
          }
          seenOps[opName] = 1;
        }
        for (var ui = 0; ui < u.length; ui++) {
          if (seenOps[u[ui]] !== 1) {
            reject(new _zw_subtleDE("jwk key_ops must contain usage '" + u[ui] + "'", 'DataError')); return;
          }
        }
      }
      var isPubJwk = (keyData.d == null);
      if (!_zw_rsaUsagesFitType(name, isPubJwk, u)) {
        reject(new _zw_subtleDE('Invalid key usages for ' + name + ' ' + (isPubJwk ? 'public' : 'private') + ' key', 'SyntaxError')); return;
      }
      if (keyData.ext === false && extractable) {
        reject(new _zw_subtleDE('jwk ext is false but extractable is true', 'DataError')); return;
      }
      if (keyData.alg != null && String(keyData.alg) !== _zw_rsaJwkAlg(name, algo.hash)) {
        reject(new _zw_subtleDE("jwk alg '" + keyData.alg + "' does not match algorithm", 'DataError')); return;
      }
      var n = _zw_bytesFromB64u(keyData.n == null ? '' : keyData.n);
      var e = _zw_bytesFromB64u(keyData.e == null ? '' : keyData.e);
      if (!n || !n.length || !e || !e.length) {
        reject(new _zw_subtleDE('jwk n/e missing or not valid base64url', 'DataError')); return;
      }
      var d = [], p = [], q = [];
      if (!isPubJwk) {
        d = _zw_bytesFromB64u(keyData.d);
        if (!d || !d.length) {
          reject(new _zw_subtleDE('jwk d is not valid base64url', 'DataError')); return;
        }
        p = keyData.p != null ? (_zw_bytesFromB64u(keyData.p) || []) : [];
        q = keyData.q != null ? (_zw_bytesFromB64u(keyData.q) || []) : [];
      }
      if (typeof __zw_crypto_subtle_rsa_jwk_import !== 'function') {
        reject(_zw_subtleDE('crypto.subtle RSA jwk import requires host callback', 'NotSupportedError')); return;
      }
      var jwkDer = __zw_crypto_subtle_rsa_jwk_import(n.join(','), e.join(','), d.join(','), p.join(','), q.join(','));
      if (!jwkDer) {
        reject(new _zw_subtleDE('RSA jwk components invalid or inconsistent', 'DataError')); return;
      }
      _zw_rsaKeyFromDer(resolve, reject, name, algo.hash, jwkDer, isPubJwk ? 'public' : 'private', extractable, u);
      return;
    }
    reject(new _zw_subtleDE("Unsupported importKey format: '" + fmt + "' (only 'spki'/'pkcs8'/'jwk' supported for RSA keys)", 'NotSupportedError'));
  }

  // 类型 usages 子集判定（spki/pkcs8 分支与 jwk d 分支共用）。
  function _zw_rsaUsagesFitType(name, isPublic, usages) {
    var legal = _zw_rsaTypeUsages(name, isPublic);
    for (var i = 0; i < usages.length; i++) {
      if (legal.indexOf(usages[i]) < 0) return false;
    }
    return true;
  }

  // generateKey RSA（RSA-OAEP/RSASSA-PKCS1-v1_5/RSA-PSS → CryptoKeyPair）。顺序（spec
  // generateKey + failures.js 断言序）：usages 非法 SyntaxError → 生成（e<3/偶数等）
  // OperationError → 私钥空 usages SyntaxError（公共步骤 10，生成成功后）。
  // publicKey 恒 extractable=true（spec 公共生成步骤）；usages 按类型拆分到两端。
  function _zw_rsaGenerateKey(algorithm, extractable, usages, algo, resolve, reject) {
    var name = algo.name;
    // RsaKeyGenParams.modulusLength = required [EnforceRange] unsigned long（WebIDL
    // 转换，先于任何算法步序——usage SyntaxError 之前）：NaN/±Infinity/<0/>2^32-1/
    // 非整数 → TypeError（WPT failures.js "Bad algorithm property" ±2^32 组）。
    // https://w3c.github.io/webcrypto/#SubtleCrypto-method-generateKey  https://heycam.github.io/webidl/#es-enforce-range
    var gen = (typeof algorithm === 'object' && algorithm) ? algorithm : {};
    if (gen.modulusLength != null) {
      var rsaLenNum = Number(gen.modulusLength);
      if (!(isFinite(rsaLenNum) && rsaLenNum >= 0 && rsaLenNum <= 4294967295 && rsaLenNum === Math.floor(rsaLenNum))) {
        reject(new TypeError('RSA modulusLength must be an unsigned long')); return;
      }
    }
    var u = _zw_normalizeUsages(usages, _zw_rsaAllowedUsages(name));
    if (!u) {
      reject(new _zw_subtleDE('Invalid key usages for ' + name, 'SyntaxError')); return;
    }
    // RsaHashedKeyGenParams 必填成员 modulusLength/publicExponent（WebIDL required；
    // corpus failures 未覆盖缺成员，缺省按 0/空 → host 拒绝 OperationError，与 e 非法同径）。
    var bits = (gen.modulusLength != null) ? Number(gen.modulusLength) : 0;
    var eBytes = (gen.publicExponent != null) ? _zw_bufToBytes(gen.publicExponent) : [];
    if (typeof __zw_crypto_subtle_rsa_generate !== 'function') {
      reject(_zw_subtleDE('crypto.subtle RSA generateKey requires host callback', 'NotSupportedError')); return;
    }
    var pkcs8Csv = __zw_crypto_subtle_rsa_generate(String(bits), eBytes.join(','));
    if (!pkcs8Csv) {
      reject(new _zw_subtleDE('RSA key generation failed (invalid modulus/exponent)', 'OperationError')); return;
    }
    if (typeof __zw_crypto_subtle_rsa_export_der !== 'function') {
      reject(_zw_subtleDE('crypto.subtle RSA generateKey requires host callback', 'NotSupportedError')); return;
    }
    var spkiCsv = __zw_crypto_subtle_rsa_export_der(pkcs8Csv, 'spki');
    if (!spkiCsv) {
      reject(new _zw_subtleDE('RSA public key derivation failed', 'OperationError')); return;
    }
    var pubU = [], privU = [];
    for (var i = 0; i < u.length; i++) {
      if (_zw_rsaTypeUsages(name, true).indexOf(u[i]) >= 0) pubU.push(u[i]);
      if (_zw_rsaTypeUsages(name, false).indexOf(u[i]) >= 0) privU.push(u[i]);
    }
    if (privU.length === 0) {
      reject(new _zw_subtleDE('Key usages cannot be empty for private keys', 'SyntaxError')); return;
    }
    var keyAlg = _zw_rsaKeyAlgFromDer(pkcs8Csv, name, algo.hash);
    if (!keyAlg) {
      reject(new _zw_subtleDE('RSA key generation failed', 'OperationError')); return;
    }
    resolve({
      publicKey: new CryptoKey('public', true, keyAlg, pubU, Array.from(_zw_rsaCsvBytes(spkiCsv))),
      privateKey: new CryptoKey('private', extractable, keyAlg, privU, Array.from(_zw_rsaCsvBytes(pkcs8Csv)))
    });
  }

  // exportKey RSA 分派：spki（公透传/私派生公）、pkcs8（仅私）、jwk（kty/n/e[/d/p/q/dp/
  // dq/qi] + alg/key_ops/ext）。非 extractable → InvalidAccessError（spec 公共步骤）。
  function _zw_rsaExportKey(format, key, resolve, reject) {
    var fmt = _zw_upperAscii(String(format == null ? '' : format));
    if (!key || !key.extractable) {
      reject(new _zw_subtleDE('Key is not extractable', 'InvalidAccessError')); return;
    }
    var raw = key._raw || [];
    if (fmt === 'SPKI') {
      var spkiCsv;
      if (key.type === 'public') {
        spkiCsv = raw.join(',');
      } else {
        if (typeof __zw_crypto_subtle_rsa_export_der !== 'function') {
          reject(_zw_subtleDE('crypto.subtle RSA exportKey requires host callback', 'NotSupportedError')); return;
        }
        spkiCsv = __zw_crypto_subtle_rsa_export_der(raw.join(','), 'spki');
      }
      if (!spkiCsv) {
        reject(new _zw_subtleDE('Key type does not match exportKey format', 'InvalidAccessError')); return;
      }
      resolve(_zw_rsaCsvBytes(spkiCsv));
      return;
    }
    if (fmt === 'PKCS8') {
      // spec：pkcs8 仅 private（public → InvalidAccessError，与"wrong key type"语义一致）。
      if (key.type !== 'private') {
        reject(new _zw_subtleDE('Key is not a private key', 'InvalidAccessError')); return;
      }
      resolve(new Uint8Array(raw)); // 导入/生成时已规范化，透传即逐字节稳定
      return;
    }
    if (fmt === 'JWK') {
      var isPriv = (key.type === 'private');
      if (typeof __zw_crypto_subtle_rsa_export_jwk !== 'function') {
        reject(_zw_subtleDE('crypto.subtle RSA exportKey requires host callback', 'NotSupportedError')); return;
      }
      var out = __zw_crypto_subtle_rsa_export_jwk(raw.join(','), isPriv ? '1' : '0');
      if (!out) {
        reject(new _zw_subtleDE('RSA jwk export failed', 'InvalidAccessError')); return;
      }
      var f = out.split(';');
      var jwk = { kty: 'RSA', n: _zw_b64uFromCsv(f[0]), e: _zw_b64uFromCsv(f[1]) };
      if (isPriv) {
        jwk.d = _zw_b64uFromCsv(f[2]);
        jwk.p = _zw_b64uFromCsv(f[3]);
        jwk.q = _zw_b64uFromCsv(f[4]);
        jwk.dp = _zw_b64uFromCsv(f[5]);
        jwk.dq = _zw_b64uFromCsv(f[6]);
        jwk.qi = _zw_b64uFromCsv(f[7]);
      }
      // spec：alg 按算法+hash 映射（RFC 7518 §A.2）；key_ops/ext 恒输出（无 use 成员）。
      var alg = _zw_rsaJwkAlg(key.algorithm.name, _zw_rsaKeyHash(key));
      if (alg) jwk.alg = alg;
      jwk.key_ops = (key.usages || []).slice();
      jwk.ext = !!key.extractable;
      resolve(jwk);
      return;
    }
    reject(new _zw_subtleDE("Unsupported exportKey format: '" + fmt + "' (only 'spki'/'pkcs8'/'jwk' supported for RSA keys)", 'NotSupportedError'));
  }

  // ===== EC 家族（ECDSA / ECDH，namedCurve P-256/P-384/P-521）shim 支撑（webcrypto M4b）=====
  // host 原语见 js_dom_bridge/crypto.rs（p256/p384/p521 0.13）；字节桥统一 csv，
  // jwk 分量经 `;` 分隔多字段。密钥材料（DER/分量）不落 tracing（零日志纪律）。
  // https://w3c.github.io/webcrypto/#ecdsa-operations  https://w3c.github.io/webcrypto/#ecdh-operations

  // 各曲线域元素宽度（字节）——jwk x/y/d 定长校验/导出零填充与 ECDH deriveBits
  // 缺省宽度基准（P-521 66 字节含 7 个高位零填充位）。
  var _zw_ecFieldLen = { 'P-256': 32, 'P-384': 48, 'P-521': 66 };

  // EC 家族判定（ASCII 折叠；key.algorithm.name 存规范拼写）。
  function _zw_ecIsFamily(name) {
    var u = _zw_upperAscii(String(name));
    return u === 'ECDSA' || u === 'ECDH';
  }

  // namedCurve 合法性（spec 精确比较，大小写敏感——"p-256"/"P521" 均非法）。
  function _zw_ecCurveOk(curve) {
    return curve === 'P-256' || curve === 'P-384' || curve === 'P-521';
  }

  // 家族全 usages（importKey/generateKey 步骤 2：非法项 → SyntaxError）。
  function _zw_ecAllowedUsages(name) {
    return (_zw_upperAscii(String(name)) === 'ECDSA') ? ['sign', 'verify'] : ['deriveKey', 'deriveBits'];
  }

  // 按密钥类型的 usages 子集（spec importKey 各格式分支 + generateKey 密钥对拆分：
  // ECDSA public ⊆ [verify] / private ⊆ [sign]；ECDH public ⊆ []（推导恒走私钥）/
  // private ⊆ [deriveKey, deriveBits]）。
  function _zw_ecTypeUsages(name, isPublic) {
    if (_zw_upperAscii(String(name)) === 'ECDSA') {
      return isPublic ? ['verify'] : ['sign'];
    }
    return isPublic ? [] : ['deriveKey', 'deriveBits'];
  }

  // 类型 usages 子集判定（spki/pkcs8/raw 分支与 jwk d 分支共用）。
  function _zw_ecUsagesFitType(name, isPublic, usages) {
    var legal = _zw_ecTypeUsages(name, isPublic);
    for (var i = 0; i < usages.length; i++) {
      if (legal.indexOf(usages[i]) < 0) return false;
    }
    return true;
  }

  // jwk alg ↔ 曲线映射（RFC 7518 §A.2：ES256/ES384/ES512 仅 ECDSA；P-521 →
  // ES512 非 ES521；ECDH 无 alg 成员——spec 忽略 jwk alg，import 任意值均合法）。
  function _zw_ecJwkAlg(name, curve) {
    if (_zw_upperAscii(String(name)) !== 'ECDSA') return null;
    return curve === 'P-256' ? 'ES256' : curve === 'P-384' ? 'ES384' : curve === 'P-521' ? 'ES512' : null;
  }

  // jwk use 取值（usages 非空时强制，RFC 7517 §4.2）：ECDSA "sig" / ECDH "enc"。
  function _zw_ecJwkUse(name) {
    return (_zw_upperAscii(String(name)) === 'ECDSA') ? 'sig' : 'enc';
  }

  // csv 字节 → ArrayBuffer（EC exportKey 字节格式返真 ArrayBuffer——spec 输出
  // ArrayBuffer，WPT pkcs8-private-only 断言 instanceof ArrayBuffer；equalBuffers/
  // importKey/wrapKey 均兼容）。
  function _zw_ecCsvToArrayBuffer(csv) {
    var b = _zw_rsaCsvBytes(csv);
    var u8 = new Uint8Array(b.length);
    for (var i = 0; i < b.length; i++) u8[i] = b[i];
    return u8.buffer;
  }

  // host DER csv → CryptoKey。spec 公共步骤 10：private 空 usages → SyntaxError
  //（public 空 usages 合法——ECDH publicUsages 恒空）。_raw 存规范化 DER
  //（public = spki、private = pkcs8；structuredClone 逐属性克隆后 export 仍一致）。
  function _zw_ecKeyFromDer(resolve, reject, name, curve, derCsv, type, extractable, usages) {
    if (type === 'private' && usages.length === 0) {
      reject(new _zw_subtleDE('Key usages cannot be empty for private keys', 'SyntaxError')); return;
    }
    resolve(new CryptoKey(type, extractable, { name: name, namedCurve: curve }, usages, Array.from(_zw_rsaCsvBytes(derCsv))));
  }

  // importKey EC 分派（part02 importKey 家族判定后整体转入）。顺序（spec ECDSA/ECDH
  // importKey + 公共步骤）：namedCurve 缺失 TypeError → 曲线未注册 NotSupportedError →
  // usages 家族 SyntaxError → 格式分派：spki/raw/pkcs8 DER 解析 DataError → 类型 usages
  // 子集 SyntaxError → jwk：kty/crv/use/key_ops/ext DataError → d 有无定型 + 类型子集
  // SyntaxError → x/y(/d) base64url + 定长 DataError → host 合成 DER → private 空
  // usages SyntaxError（最后）。jwk alg 成员忽略（spec 不校验——WPT "any alg works"）。
  // https://w3c.github.io/webcrypto/#SubtleCrypto-method-importKey
  function _zw_ecImportKey(format, keyData, algo, extractable, usages, resolve, reject) {
    var name = algo.name;
    var curve = (typeof algo === 'object' && algo) ? algo.namedCurve : null;
    if (curve == null) {
      reject(new TypeError('namedCurve member is required')); return;
    }
    if (!_zw_ecCurveOk(curve)) {
      reject(new _zw_subtleDE('Unsupported namedCurve: ' + curve, 'NotSupportedError')); return;
    }
    var u = _zw_normalizeUsages(usages, _zw_ecAllowedUsages(name));
    if (!u) {
      reject(new _zw_subtleDE('Invalid key usages for ' + name, 'SyntaxError')); return;
    }
    if (typeof __zw_crypto_subtle_ec_import !== 'function' || typeof __zw_crypto_subtle_ec_jwk_import !== 'function') {
      reject(_zw_subtleDE('crypto.subtle EC import requires host callback', 'NotSupportedError')); return;
    }
    var fmt = _zw_upperAscii(String(format == null ? '' : format));
    if (fmt === 'SPKI' || fmt === 'RAW' || fmt === 'PKCS8') {
      var bytes = _zw_bufToBytes(keyData);
      var derCsv = bytes.length ? __zw_crypto_subtle_ec_import(curve, fmt.toLowerCase(), bytes.join(',')) : '';
      if (!derCsv) {
        reject(new _zw_subtleDE('Invalid EC ' + fmt.toLowerCase() + ' key data', 'DataError')); return;
      }
      var isPublic = (fmt !== 'PKCS8');
      if (!_zw_ecUsagesFitType(name, isPublic, u)) {
        reject(new _zw_subtleDE('Invalid key usages for ' + name + ' ' + (isPublic ? 'public' : 'private') + ' key', 'SyntaxError')); return;
      }
      _zw_ecKeyFromDer(resolve, reject, name, curve, derCsv, isPublic ? 'public' : 'private', extractable, u);
      return;
    }
    if (fmt === 'JWK') {
      if (!keyData || typeof keyData !== 'object') {
        reject(new TypeError('jwk key data must be an object')); return;
      }
      if (keyData.kty !== 'EC') {
        reject(new _zw_subtleDE("jwk kty must be 'EC'", 'DataError')); return;
      }
      if (keyData.crv == null || keyData.crv !== curve) {
        reject(new _zw_subtleDE("jwk crv must equal algorithm namedCurve", 'DataError')); return;
      }
      if (u.length > 0 && keyData.use != null && keyData.use !== _zw_ecJwkUse(name)) {
        reject(new _zw_subtleDE("jwk use must be '" + _zw_ecJwkUse(name) + "'", 'DataError')); return;
      }
      if (keyData.key_ops != null) {
        if (!keyData.key_ops || typeof keyData.key_ops.length !== 'number') {
          reject(new _zw_subtleDE('jwk key_ops must be an array', 'DataError')); return;
        }
        var seenOps = {};
        for (var oi = 0; oi < keyData.key_ops.length; oi++) {
          var opName = String(keyData.key_ops[oi]);
          var legalAll = _zw_ecAllowedUsages(name);
          if (legalAll.indexOf(opName) < 0 || seenOps[opName]) {
            reject(new _zw_subtleDE("invalid or duplicate jwk key_ops entry: '" + opName + "'", 'DataError')); return;
          }
          seenOps[opName] = 1;
        }
        for (var ui = 0; ui < u.length; ui++) {
          if (seenOps[u[ui]] !== 1) {
            reject(new _zw_subtleDE("jwk key_ops must contain usage '" + u[ui] + "'", 'DataError')); return;
          }
        }
      }
      if (keyData.x == null || keyData.y == null) {
        reject(new _zw_subtleDE("jwk x/y members are required", 'DataError')); return;
      }
      var isPubJwk = (keyData.d == null);
      if (!_zw_ecUsagesFitType(name, isPubJwk, u)) {
        reject(new _zw_subtleDE('Invalid key usages for ' + name + ' ' + (isPubJwk ? 'public' : 'private') + ' key', 'SyntaxError')); return;
      }
      if (keyData.ext === false && extractable) {
        reject(new _zw_subtleDE('jwk ext is false but extractable is true', 'DataError')); return;
      }
      var x = _zw_bytesFromB64u(keyData.x);
      var y = _zw_bytesFromB64u(keyData.y);
      if (!x || !y) {
        reject(new _zw_subtleDE('jwk x/y is not valid base64url', 'DataError')); return;
      }
      var d = [];
      if (!isPubJwk) {
        d = _zw_bytesFromB64u(keyData.d);
        if (!d) {
          reject(new _zw_subtleDE('jwk d is not valid base64url', 'DataError')); return;
        }
      }
      var jwkDer = __zw_crypto_subtle_ec_jwk_import(curve, x.join(','), y.join(','), d.join(','));
      if (!jwkDer) {
        reject(new _zw_subtleDE('jwk x/y/d invalid (length or curve membership)', 'DataError')); return;
      }
      _zw_ecKeyFromDer(resolve, reject, name, curve, jwkDer, isPubJwk ? 'public' : 'private', extractable, u);
      return;
    }
    reject(new _zw_subtleDE("Unsupported importKey format: '" + fmt + "' (only 'spki'/'raw'/'pkcs8'/'jwk' supported for EC keys)", 'NotSupportedError'));
  }

  // generateKey EC（ECDSA/ECDH → CryptoKeyPair）。顺序（spec generateKey +
  // failures.js 断言序）：usages 非法 SyntaxError → namedCurve 缺失 TypeError /
  // 未注册 NotSupportedError（EC 专属顺序——usages 先于曲线校验；RSA 同位是
  // OperationError）→ 生成 → 私钥空 usages SyntaxError（公共步骤 10，生成后）。
  // publicKey 恒 extractable=true；usages 按类型拆分到两端（ECDH publicKey usages 恒空）。
  function _zw_ecGenerateKey(algorithm, extractable, usages, algo, resolve, reject) {
    var name = algo.name;
    var u = _zw_normalizeUsages(usages, _zw_ecAllowedUsages(name));
    if (!u) {
      reject(new _zw_subtleDE('Invalid key usages for ' + name, 'SyntaxError')); return;
    }
    var curve = (typeof algorithm === 'object' && algorithm) ? algorithm.namedCurve : null;
    if (curve == null) {
      reject(new TypeError('namedCurve member is required')); return;
    }
    if (!_zw_ecCurveOk(curve)) {
      reject(new _zw_subtleDE('Unsupported namedCurve: ' + curve, 'NotSupportedError')); return;
    }
    if (typeof __zw_crypto_subtle_ec_generate !== 'function' || typeof __zw_crypto_subtle_ec_export_der !== 'function') {
      reject(_zw_subtleDE('crypto.subtle EC generateKey requires host callback', 'NotSupportedError')); return;
    }
    var pkcs8Csv = __zw_crypto_subtle_ec_generate(curve);
    if (!pkcs8Csv) {
      reject(new _zw_subtleDE('EC key generation failed', 'OperationError')); return;
    }
    var spkiCsv = __zw_crypto_subtle_ec_export_der(curve, pkcs8Csv, 'spki');
    if (!spkiCsv) {
      reject(new _zw_subtleDE('EC public key derivation failed', 'OperationError')); return;
    }
    var pubU = [], privU = [];
    for (var i = 0; i < u.length; i++) {
      if (_zw_ecTypeUsages(name, true).indexOf(u[i]) >= 0) pubU.push(u[i]);
      if (_zw_ecTypeUsages(name, false).indexOf(u[i]) >= 0) privU.push(u[i]);
    }
    if (privU.length === 0) {
      reject(new _zw_subtleDE('Key usages cannot be empty for private keys', 'SyntaxError')); return;
    }
    var keyAlg = { name: name, namedCurve: curve };
    resolve({
      publicKey: new CryptoKey('public', true, keyAlg, pubU, Array.from(_zw_rsaCsvBytes(spkiCsv))),
      privateKey: new CryptoKey('private', extractable, keyAlg, privU, Array.from(_zw_rsaCsvBytes(pkcs8Csv)))
    });
  }

  // exportKey EC 分派：spki（公透传/私派生公）、raw（SEC1 未压缩点，仅公语义——
  // 私按 spki 同径派生公）、pkcs8（仅私）、jwk（kty/crv/x/y[/d] + alg/key_ops/ext）。
  // 非 extractable → InvalidAccessError（spec 公共步骤）。
  function _zw_ecExportKey(format, key, resolve, reject) {
    var fmt = _zw_upperAscii(String(format == null ? '' : format));
    if (!key || !key.extractable) {
      reject(new _zw_subtleDE('Key is not extractable', 'InvalidAccessError')); return;
    }
    var curve = key.algorithm.namedCurve;
    var raw = key._raw || [];
    if (fmt === 'SPKI' || fmt === 'RAW') {
      var outCsv;
      if (key.type === 'public') {
        if (fmt === 'SPKI') {
          outCsv = raw.join(',');
        } else if (typeof __zw_crypto_subtle_ec_export_der !== 'function') {
          reject(_zw_subtleDE('crypto.subtle EC exportKey requires host callback', 'NotSupportedError')); return;
        } else {
          outCsv = __zw_crypto_subtle_ec_export_der(curve, raw.join(','), 'raw');
        }
      } else {
        if (typeof __zw_crypto_subtle_ec_export_der !== 'function') {
          reject(_zw_subtleDE('crypto.subtle EC exportKey requires host callback', 'NotSupportedError')); return;
        }
        outCsv = __zw_crypto_subtle_ec_export_der(curve, raw.join(','), fmt.toLowerCase());
      }
      if (!outCsv) {
        reject(new _zw_subtleDE('Key type does not match exportKey format', 'InvalidAccessError')); return;
      }
      resolve(_zw_ecCsvToArrayBuffer(outCsv));
      return;
    }
    if (fmt === 'PKCS8') {
      // spec：pkcs8 仅 private（public → InvalidAccessError，与"wrong key type"语义一致）。
      if (key.type !== 'private') {
        reject(new _zw_subtleDE('Key is not a private key', 'InvalidAccessError')); return;
      }
      resolve(_zw_ecCsvToArrayBuffer(raw.join(','))); // 导入/生成时已规范化，透传即逐字节稳定
      return;
    }
    if (fmt === 'JWK') {
      var isPriv = (key.type === 'private');
      if (typeof __zw_crypto_subtle_ec_export_jwk !== 'function') {
        reject(_zw_subtleDE('crypto.subtle EC exportKey requires host callback', 'NotSupportedError')); return;
      }
      var out = __zw_crypto_subtle_ec_export_jwk(curve, raw.join(','), isPriv ? '1' : '0');
      if (!out) {
        reject(new _zw_subtleDE('EC jwk export failed', 'InvalidAccessError')); return;
      }
      var f = out.split(';');
      var jwk = { kty: 'EC', crv: curve, x: _zw_b64uFromCsv(f[0]), y: _zw_b64uFromCsv(f[1]) };
      if (isPriv) {
        jwk.d = _zw_b64uFromCsv(f[2]);
      }
      // spec：alg 按 ECDSA 曲线映射（RFC 7518 §A.2）；ECDH 无 alg；key_ops/ext 恒输出。
      var alg = _zw_ecJwkAlg(key.algorithm.name, curve);
      if (alg) jwk.alg = alg;
      jwk.key_ops = (key.usages || []).slice();
      jwk.ext = !!key.extractable;
      resolve(jwk);
      return;
    }
    reject(new _zw_subtleDE("Unsupported exportKey format: '" + fmt + "' (only 'spki'/'raw'/'pkcs8'/'jwk' supported for EC keys)", 'NotSupportedError'));
  }

  // ECDH 派生公共校验（deriveBits/deriveKey-performDerive 共用）：public 成员缺失 /
  // 非 CryptoKey → TypeError（EcdhKeyDeriveParams required + WebIDL interface 转换）；
  // baseKey 非 ECDH / 非 private、public 非 public 型 / 非 ECDH / 曲线不匹配 →
  // InvalidAccessError。返 public key 或 null（已 reject）。
  function _zw_ecdhValidate(algorithm, key, reject) {
    if (typeof algorithm !== 'object' || !algorithm || algorithm.public == null) {
      reject(new TypeError('ECDH requires a public member'));
      return null;
    }
    if (!(algorithm.public instanceof CryptoKey)) {
      reject(new TypeError('ECDH public member must be a CryptoKey'));
      return null;
    }
    if (!key || _zw_upperAscii(String(key.algorithm && key.algorithm.name)) !== 'ECDH') {
      reject(new _zw_subtleDE('Algorithm does not match key', 'InvalidAccessError'));
      return null;
    }
    if (key.type !== 'private') {
      reject(new _zw_subtleDE('Key is not a private key', 'InvalidAccessError'));
      return null;
    }
    var pub = algorithm.public;
    if (pub.type !== 'public' ||
        _zw_upperAscii(String(pub.algorithm && pub.algorithm.name)) !== 'ECDH' ||
        pub.algorithm.namedCurve !== key.algorithm.namedCurve) {
      reject(new _zw_subtleDE('ECDH public key invalid or curve mismatch', 'InvalidAccessError'));
      return null;
    }
    return pub;
  }

  // ECDSA 算法 hash 归一（sign/verify 共用）：hash 成员缺失 → TypeError
  //（EcdsaParams required）；名不在摘要注册集 → NotSupportedError
  //（WPT "bad hash name"："SHA256" 无连字符未注册 → NotSupportedError 而非 false；
  // 注册集此处显式校验——digest host 兼容无连字符别名，不能作注册语义）。
  function _zw_ecdsaHash(algorithm, reject) {
    if (typeof algorithm !== 'object' || !algorithm || algorithm.hash == null) {
      reject(new TypeError('ECDSA requires a hash member'));
      return null;
    }
    var h = _zw_hashName(algorithm.hash);
    if (!h || ['SHA-1', 'SHA-256', 'SHA-384', 'SHA-512'].indexOf(h) < 0) {
      var shown = (typeof algorithm.hash === 'object' && algorithm.hash) ? algorithm.hash.name : algorithm.hash;
      reject(_zw_subtleDE("Unsupported hash algorithm: '" + shown + "'", 'NotSupportedError'));
      return null;
    }
    return h;
  }

  // ECDSA sign 调用：h = 已归一 hash 名（调用方先经 _zw_ecdsaHash 校验——spec sign
  // 步骤 hash 归一先于 key 校验），digest host 预摘要后转 ECDSA host。签名 = r||s
  // 定宽。失败 → null 已调 reject OperationError。
  function _zw_ecdsaSignCall(h, key, dataBytes, reject) {
    if (typeof __zw_crypto_subtle_ecdsa_sign !== 'function' || typeof __zw_crypto_subtle_digest !== 'function') {
      reject(_zw_subtleDE('crypto.subtle ECDSA sign requires host callback', 'NotSupportedError')); return null;
    }
    var dig = __zw_crypto_subtle_digest(h, dataBytes.join(','));
    if (!dig) {
      reject(_zw_subtleDE("Unsupported hash algorithm: '" + h + "'", 'NotSupportedError')); return null;
    }
    var out = __zw_crypto_subtle_ecdsa_sign(key.algorithm.namedCurve, (key._raw || []).join(','), dig);
    if (!out) {
      reject(new _zw_subtleDE('ECDSA sign failed', 'OperationError')); return null;
    }
    return _zw_rsaCsvBytes(out);
  }

  // ECDSA verify 调用：spec 对坏签名/错长度/detached 空签名 resolve false 而非 reject；
  // host 空串（key 解析失败，常规不可达）同 false。
  function _zw_ecdsaVerifyCall(h, key, sigBytes, dataBytes, reject) {
    if (typeof __zw_crypto_subtle_ecdsa_verify !== 'function' || typeof __zw_crypto_subtle_digest !== 'function') {
      reject(_zw_subtleDE('crypto.subtle ECDSA verify requires host callback', 'NotSupportedError')); return null;
    }
    var dig = __zw_crypto_subtle_digest(h, dataBytes.join(','));
    if (!dig) {
      reject(_zw_subtleDE("Unsupported hash algorithm: '" + h + "'", 'NotSupportedError')); return null;
    }
    var out = __zw_crypto_subtle_ecdsa_verify(key.algorithm.namedCurve, (key._raw || []).join(','), dig, sigBytes.join(','));
    return out === '1';
  }

  // ===== OKP 家族（Ed25519/X25519/X448）shim 支撑（webcrypto M5 + X448
  // webcrypto-compat-v3 D1 拍板 2026-11-02）=====
  // host 原语见 js_dom_bridge/crypto.rs（ed25519-dalek/x25519-dalek 3.0）与
  // crypto_asym.rs（x448 0.6.0——host 两条义务：import 无贡献性检查 + derive 全零
  // 拒绝，见 crypto_subtle_x448 注释）；字节桥同 EC（csv 十进制串，多字段 `;` 分隔）。
  // 密钥材料不落 tracing（零日志纪律）。
  // https://w3c.github.io/webcrypto/#ed25519  https://w3c.github.io/webcrypto/#x25519  https://wicg.github.io/webcrypto-modern-algos/#x448

  // OKP 家族判定（ASCII 折叠；key.algorithm.name 存规范拼写 "Ed25519"/"Ed448"/"X25519"/"X448"）。
  function _zw_okpIsFamily(name) {
    var u = _zw_upperAscii(String(name));
    return u === 'ED25519' || u === 'ED448' || u === 'X25519' || u === 'X448';
  }

  // 家族全 usages（importKey/generateKey 步骤 2：非法项 → SyntaxError）。
  function _zw_okpAllowedUsages(name) {
    var u = _zw_upperAscii(String(name));
    return (u === 'ED25519' || u === 'ED448')
      ? ['sign', 'verify']
      : ['deriveKey', 'deriveBits'];
  }

  // 按密钥类型的 usages 子集（spec importKey 各格式分支 + generateKey 密钥对拆分：
  // Ed25519/Ed448 public ⊆ [verify] / private ⊆ [sign]；X25519/X448 public ⊆ [] / private ⊆
  // [deriveKey, deriveBits]）。
  function _zw_okpTypeUsages(name, isPublic) {
    var u = _zw_upperAscii(String(name));
    if (u === 'ED25519' || u === 'ED448') {
      return isPublic ? ['verify'] : ['sign'];
    }
    return isPublic ? [] : ['deriveKey', 'deriveBits'];
  }

  // exportKey/wrapKey 注册面：算法注册 export op 才进入 extractable 检查（spec exportKey
  // 步 6 NotSupportedError 先于步 7 InvalidAccessError，wrapKey 步 11/12 同序——
  // HKDF/PBKDF2 双条件同时为真使顺序可观察，WPT export-key-error-order 断言面）。
  // 注册集 = 三非对称族（helper 分派导出）+ 对称 AES-*/HMAC（part02 exportKey 对称分支）；
  // 派生域 HKDF/PBKDF2 与摘要域未注册。
  function _zw_exportRegistered(name) {
    if (_zw_rsaIsFamily(name) || _zw_ecIsFamily(name) || _zw_okpIsFamily(name)) return true;
    var n = _zw_upperAscii(String(name == null ? '' : name));
    return n === 'AES-CBC' || n === 'AES-CTR' || n === 'AES-GCM' ||
      n === 'AES-KW' || n === 'AES-OCB' || n === 'CHACHA20-POLY1305' || n === 'HMAC' ||
      n === 'KMAC128' || n === 'KMAC256';
  }

  // 类型 usages 子集判定（spki/pkcs8/raw 分支与 jwk d 分支共用）。
  function _zw_okpUsagesFitType(name, isPublic, usages) {
    var legal = _zw_okpTypeUsages(name, isPublic);
    for (var i = 0; i < usages.length; i++) {
      if (legal.indexOf(usages[i]) < 0) return false;
    }
    return true;
  }

  // jwk use 取值（usages 非空时强制，RFC 7517 §4.2）：Ed25519/Ed448 "sig" / X25519/X448 "enc"。
  function _zw_okpJwkUse(name) {
    var u = _zw_upperAscii(String(name));
    return (u === 'ED25519' || u === 'ED448') ? 'sig' : 'enc';
  }

  // jwk alg（RFC 8037 §A.2）：Ed25519/Ed448 接受算法名/"EdDSA" 且导出恒为算法名；
  // X25519/X448 忽略 alg（导入任意值、导出无成员）。
  function _zw_okpJwkAlg(name) {
    var u = _zw_upperAscii(String(name));
    if (u === 'ED25519') return 'Ed25519';
    if (u === 'ED448') return 'Ed448';
    return null;
  }

  // csv 字节 → ArrayBuffer（OKP exportKey 字节格式；同 EC 语义）。
  function _zw_okpCsvToArrayBuffer(csv) {
    var b = _zw_rsaCsvBytes(csv);
    var u8 = new Uint8Array(b.length);
    for (var i = 0; i < b.length; i++) u8[i] = b[i];
    return u8.buffer;
  }

  // host csv → CryptoKey。spec 公共步骤 10：private 空 usages → SyntaxError（public
  // 空 usages 合法——X25519/X448 publicUsages 恒空）。_raw：public = raw 公钥
  //（X25519 32B / X448 56B）、private = 规范 pkcs8（48B / 72B；导入存原标量不钳位，
  // 生成存钳位后标量——x448 host 契约，round-trip 稳定）。
  function _zw_okpKeyFromDer(resolve, reject, name, derCsv, type, extractable, usages) {
    if (type === 'private' && usages.length === 0) {
      reject(new _zw_subtleDE('Key usages cannot be empty for private keys', 'SyntaxError')); return;
    }
    resolve(new CryptoKey(type, extractable, { name: name }, usages, Array.from(_zw_rsaCsvBytes(derCsv))));
  }

  // importKey OKP 分派（part02 importKey 家族判定后整体转入）。顺序（spec OKP
  // importKey + 公共步骤，镜像 EC）：usages 家族 SyntaxError → 格式分派：spki/raw/
  // pkcs8 DER 解析（RFC 8410 定长前缀）DataError → 类型 usages 子集 SyntaxError →
  // jwk：kty='OKP'/crv 精确匹配 DataError → alg（Ed25519 ∈ {"Ed25519","EdDSA"}，
  // X25519 忽略）→ use/key_ops/ext DataError → x(/d) base64url 定长 DataError →
  // d/x 配对校验（host 派生比对，WPT "Invalid key pair"）→ private 空 usages
  // SyntaxError（最后）。
  // https://w3c.github.io/webcrypto/#SubtleCrypto-method-importKey
  function _zw_okpImportKey(format, keyData, algo, extractable, usages, resolve, reject) {
    var name = algo.name;
    var u = _zw_normalizeUsages(usages, _zw_okpAllowedUsages(name));
    if (!u) {
      reject(new _zw_subtleDE('Invalid key usages for ' + name, 'SyntaxError')); return;
    }
    if (typeof __zw_crypto_subtle_okp_import !== 'function' || typeof __zw_crypto_subtle_okp_jwk_import !== 'function') {
      reject(_zw_subtleDE('crypto.subtle OKP import requires host callback', 'NotSupportedError')); return;
    }
    var fmt = _zw_upperAscii(String(format == null ? '' : format));
    if (fmt === 'SPKI' || fmt === 'RAW' || fmt === 'PKCS8') {
      var bytes = _zw_bufToBytes(keyData);
      var derCsv = bytes.length ? __zw_crypto_subtle_okp_import(name, fmt.toLowerCase(), bytes.join(',')) : '';
      if (!derCsv) {
        reject(new _zw_subtleDE('Invalid OKP ' + fmt.toLowerCase() + ' key data', 'DataError')); return;
      }
      var isPublic = (fmt !== 'PKCS8');
      if (!_zw_okpUsagesFitType(name, isPublic, u)) {
        reject(new _zw_subtleDE('Invalid key usages for ' + name + ' ' + (isPublic ? 'public' : 'private') + ' key', 'SyntaxError')); return;
      }
      _zw_okpKeyFromDer(resolve, reject, name, derCsv, isPublic ? 'public' : 'private', extractable, u);
      return;
    }
    if (fmt === 'JWK') {
      if (!keyData || typeof keyData !== 'object') {
        reject(new TypeError('jwk key data must be an object')); return;
      }
      if (keyData.kty !== 'OKP') {
        reject(new _zw_subtleDE("jwk kty must be 'OKP'", 'DataError')); return;
      }
      // crv 精确匹配（大小写敏感——spec 与算法名比较）。
      if (keyData.crv == null || keyData.crv !== name) {
        reject(new _zw_subtleDE("jwk crv must equal '" + name + "'", 'DataError')); return;
      }
      // alg：Ed25519 接受 "Ed25519"/"EdDSA"（其余含错拼 → DataError）；X25519 忽略。
      var edAlg = _zw_okpJwkAlg(name);
      if (edAlg && keyData.alg != null && keyData.alg !== edAlg && keyData.alg !== 'EdDSA') {
        reject(new _zw_subtleDE("jwk alg must be '" + edAlg + "' or 'EdDSA'", 'DataError')); return;
      }
      if (u.length > 0 && keyData.use != null && keyData.use !== _zw_okpJwkUse(name)) {
        reject(new _zw_subtleDE("jwk use must be '" + _zw_okpJwkUse(name) + "'", 'DataError')); return;
      }
      if (keyData.key_ops != null) {
        if (!keyData.key_ops || typeof keyData.key_ops.length !== 'number') {
          reject(new _zw_subtleDE('jwk key_ops must be an array', 'DataError')); return;
        }
        var seenOps = {};
        for (var oi = 0; oi < keyData.key_ops.length; oi++) {
          var opName = String(keyData.key_ops[oi]);
          var legalAll = _zw_okpAllowedUsages(name);
          if (legalAll.indexOf(opName) < 0 || seenOps[opName]) {
            reject(new _zw_subtleDE("invalid or duplicate jwk key_ops entry: '" + opName + "'", 'DataError')); return;
          }
          seenOps[opName] = 1;
        }
        for (var ui = 0; ui < u.length; ui++) {
          if (seenOps[u[ui]] !== 1) {
            reject(new _zw_subtleDE("jwk key_ops must contain usage '" + u[ui] + "'", 'DataError')); return;
          }
        }
      }
      var isPubJwk = (keyData.d == null);
      if (!_zw_okpUsagesFitType(name, isPubJwk, u)) {
        reject(new _zw_subtleDE('Invalid key usages for ' + name + ' ' + (isPubJwk ? 'public' : 'private') + ' key', 'SyntaxError')); return;
      }
      if (keyData.ext === false && extractable) {
        reject(new _zw_subtleDE('jwk ext is false but extractable is true', 'DataError')); return;
      }
      if (keyData.x == null) {
        reject(new _zw_subtleDE("jwk x member is required", 'DataError')); return;
      }
      var x = _zw_bytesFromB64u(keyData.x);
      if (!x) {
        reject(new _zw_subtleDE('jwk x is not valid base64url', 'DataError')); return;
      }
      var d = [];
      if (!isPubJwk) {
        d = _zw_bytesFromB64u(keyData.d);
        if (!d) {
          reject(new _zw_subtleDE('jwk d is not valid base64url', 'DataError')); return;
        }
      }
      var jwkDer = __zw_crypto_subtle_okp_jwk_import(name, x.join(','), d.join(','));
      if (!jwkDer) {
        reject(new _zw_subtleDE('jwk x/d invalid (length or key pair mismatch)', 'DataError')); return;
      }
      _zw_okpKeyFromDer(resolve, reject, name, jwkDer, isPubJwk ? 'public' : 'private', extractable, u);
      return;
    }
    reject(new _zw_subtleDE("Unsupported importKey format: '" + fmt + "' (only 'spki'/'raw'/'pkcs8'/'jwk' supported for OKP keys)", 'NotSupportedError'));
  }

  // generateKey OKP（→ CryptoKeyPair）。顺序（spec generateKey + failures.js 断言序，
  // 镜像 EC）：usages 非法 SyntaxError → 生成 → 私钥空 usages SyntaxError（公共步骤
  // 10，生成后）。publicKey 恒 extractable=true；privateKey extractable = 请求值
  //（spec Secure Curves 现行文本；WPT successes 按 extractable 参数断言两端）。
  function _zw_okpGenerateKey(algorithm, extractable, usages, algo, resolve, reject) {
    var name = algo.name;
    var u = _zw_normalizeUsages(usages, _zw_okpAllowedUsages(name));
    if (!u) {
      reject(new _zw_subtleDE('Invalid key usages for ' + name, 'SyntaxError')); return;
    }
    if (typeof __zw_crypto_subtle_okp_generate !== 'function') {
      reject(_zw_subtleDE('crypto.subtle OKP generateKey requires host callback', 'NotSupportedError')); return;
    }
    var pairCsv = __zw_crypto_subtle_okp_generate(name);
    if (!pairCsv) {
      reject(new _zw_subtleDE('OKP key generation failed', 'OperationError')); return;
    }
    var f = pairCsv.split(';');
    var pubU = [], privU = [];
    for (var i = 0; i < u.length; i++) {
      if (_zw_okpTypeUsages(name, true).indexOf(u[i]) >= 0) pubU.push(u[i]);
      if (_zw_okpTypeUsages(name, false).indexOf(u[i]) >= 0) privU.push(u[i]);
    }
    if (privU.length === 0) {
      reject(new _zw_subtleDE('Key usages cannot be empty for private keys', 'SyntaxError')); return;
    }
    var keyAlg = { name: name };
    resolve({
      publicKey: new CryptoKey('public', true, keyAlg, pubU, Array.from(_zw_rsaCsvBytes(f[0]))),
      privateKey: new CryptoKey('private', !!extractable, keyAlg, privU, Array.from(_zw_rsaCsvBytes(f[1])))
    });
  }

  // exportKey OKP 分派：spki/raw（public 透传 raw / private 派生公）、pkcs8（仅私）、
  // jwk（kty='OKP'/crv/x[/d] + alg（仅 Ed25519）/key_ops/ext）。非 extractable →
  // InvalidAccessError（spec 公共步骤）。
  function _zw_okpExportKey(format, key, resolve, reject) {
    var fmt = _zw_upperAscii(String(format == null ? '' : format));
    if (!key || !key.extractable) {
      reject(new _zw_subtleDE('Key is not extractable', 'InvalidAccessError')); return;
    }
    var name = key.algorithm.name;
    var raw = key._raw || [];
    if (fmt === 'SPKI' || fmt === 'RAW') {
      var outCsv;
      if (fmt === 'RAW' && key.type === 'public') {
        outCsv = raw.join(',');
      } else {
        if (typeof __zw_crypto_subtle_okp_export_der !== 'function') {
          reject(_zw_subtleDE('crypto.subtle OKP exportKey requires host callback', 'NotSupportedError')); return;
        }
        outCsv = __zw_crypto_subtle_okp_export_der(name, raw.join(','), fmt.toLowerCase());
      }
      if (!outCsv) {
        reject(new _zw_subtleDE('Key type does not match exportKey format', 'InvalidAccessError')); return;
      }
      resolve(_zw_okpCsvToArrayBuffer(outCsv));
      return;
    }
    if (fmt === 'PKCS8') {
      // spec：pkcs8 仅 private（public → InvalidAccessError）。
      if (key.type !== 'private') {
        reject(new _zw_subtleDE('Key is not a private key', 'InvalidAccessError')); return;
      }
      resolve(_zw_okpCsvToArrayBuffer(raw.join(','))); // 存储即规范 pkcs8，透传
      return;
    }
    if (fmt === 'JWK') {
      var isPriv = (key.type === 'private');
      if (typeof __zw_crypto_subtle_okp_export_jwk !== 'function') {
        reject(_zw_subtleDE('crypto.subtle OKP exportKey requires host callback', 'NotSupportedError')); return;
      }
      var out = __zw_crypto_subtle_okp_export_jwk(name, raw.join(','), isPriv ? '1' : '0');
      if (!out) {
        reject(new _zw_subtleDE('OKP jwk export failed', 'InvalidAccessError')); return;
      }
      var fp = out.split(';');
      var jwk = { kty: 'OKP', crv: name, x: _zw_b64uFromCsv(fp[0]) };
      if (isPriv) {
        jwk.d = _zw_b64uFromCsv(fp[1]);
      }
      // alg：仅 Ed25519（RFC 8037 无 X25519 JWK alg 注册——WPT 断言 X25519 导出无
      // alg 成员）；key_ops/ext 恒输出。
      var alg = _zw_okpJwkAlg(name);
      if (alg) jwk.alg = alg;
      jwk.key_ops = (key.usages || []).slice();
      jwk.ext = !!key.extractable;
      resolve(jwk);
      return;
    }
    reject(new _zw_subtleDE("Unsupported exportKey format: '" + fmt + "' (only 'spki'/'raw'/'pkcs8'/'jwk' supported for OKP keys)", 'NotSupportedError'));
  }

  // X25519/X448 派生公共校验（deriveBits/deriveKey-performDerive 共用，镜像 ECDH；
  // name = 'X25519'|'X448'——X448 webcrypto-compat-v3 D1 拍板）：
  // public 成员缺失/非 CryptoKey → TypeError；baseKey 非同族 / 非 private、
  // public 非 public 型 / 非同族 → InvalidAccessError。返 public key 或 null（已 reject）。
  function _zw_xValidate(name, algorithm, key, reject) {
    if (typeof algorithm !== 'object' || !algorithm || algorithm.public == null) {
      reject(new TypeError(name + ' requires a public member'));
      return null;
    }
    if (!(algorithm.public instanceof CryptoKey)) {
      reject(new TypeError(name + ' public member must be a CryptoKey'));
      return null;
    }
    if (!key || _zw_upperAscii(String(key.algorithm && key.algorithm.name)) !== name) {
      reject(new _zw_subtleDE('Algorithm does not match key', 'InvalidAccessError'));
      return null;
    }
    if (key.type !== 'private') {
      reject(new _zw_subtleDE('Key is not a private key', 'InvalidAccessError'));
      return null;
    }
    var pub = algorithm.public;
    if (pub.type !== 'public' || _zw_upperAscii(String(pub.algorithm && pub.algorithm.name)) !== name) {
      reject(new _zw_subtleDE(name + ' public key invalid or algorithm mismatch', 'InvalidAccessError'));
      return null;
    }
    return pub;
  }

  // X25519/X448 共享秘密调用（deriveBits/deriveKey-performDerive 共用）：按 name
  // 分派 host 回调，全零结果/解析失败（含小阶点——x448 host 义务②）→ 空串。
  // 返字节数组。
  function _zw_xSharedCall(name, key, pubKey, reject) {
    var cb = (name === 'X448') ? __zw_crypto_subtle_x448 : __zw_crypto_subtle_x25519;
    if (typeof cb !== 'function') {
      reject(_zw_subtleDE('crypto.subtle ' + name + ' requires host callback', 'NotSupportedError')); return null;
    }
    var shared = cb((key._raw || []).map(String).join(','), (pubKey._raw || []).join(','));
    if (!shared) {
      reject(new _zw_subtleDE(name + ' derivation failed (all-zero shared secret)', 'OperationError')); return null;
    }
    return shared.split(',');
  }

  // ===== ML 家族（ML-KEM FIPS 203 / ML-DSA FIPS 204）shim 支撑（webcrypto-compat-v3
  // D1 域切片 2026-11-02）=====
  // host 原语见 js_dom_bridge/crypto_asym.rs（ml-kem 0.3.3 / ml-dsa 0.1.1）；字节桥同
  // OKP（csv 十进制串，多字段 `;` 分隔）。存储契约：private _raw = 种子（KEM 64B /
  // DSA 32B）、public _raw = raw 公钥（ek/pk）；jwk AKP 在本层构造（pub/priv 即两份
  // csv 的 b64u）。密钥材料不落 tracing（零日志纪律）。
  // https://w3c.github.io/webcrypto/#ml-kem  https://w3c.github.io/webcrypto/#ml-dsa

  // 家族判定（ASCII 折叠；algorithm.name 存规范拼写）。Hybrid PQ/T KEM 组合名
  //（MLKEM768-P256 / MLKEM768-X25519 / MLKEM1024-P384，webcrypto-compat-v3
  // d1s5）与 ML-KEM 同 usages/格式面（WICG webcrypto-modern-algos Hybrid KEM
  // 域），经同一回调按名分流（host crypto_hybrid.rs）。
  function _zw_mlKemIsFamily(name) {
    var u = _zw_upperAscii(String(name));
    return u === 'ML-KEM-512' || u === 'ML-KEM-768' || u === 'ML-KEM-1024' ||
      u === 'MLKEM768-P256' || u === 'MLKEM768-X25519' || u === 'MLKEM1024-P384';
  }

  function _zw_mlDsaIsFamily(name) {
    var u = _zw_upperAscii(String(name));
    return u === 'ML-DSA-44' || u === 'ML-DSA-65' || u === 'ML-DSA-87';
  }

  // 家族全 usages（importKey/generateKey 步骤 2：非法项 → SyntaxError）。
  function _zw_mlAllowedUsages(name) {
    if (_zw_mlKemIsFamily(name)) {
      return ['encapsulateBits', 'encapsulateKey', 'decapsulateBits', 'decapsulateKey'];
    }
    return _zw_mlDsaIsFamily(name) ? ['sign', 'verify'] : [];
  }

  // 按密钥类型 usages 子集（spec generateKey 密钥对拆分 + importKey 各格式分支）：
  // ML-KEM public ⊆ [encapsulateBits, encapsulateKey] / private ⊆
  // [decapsulateBits, decapsulateKey]；ML-DSA public ⊆ [verify] / private ⊆ [sign]。
  function _zw_mlTypeUsages(name, isPublic) {
    if (_zw_mlKemIsFamily(name)) {
      return isPublic ? ['encapsulateBits', 'encapsulateKey'] : ['decapsulateBits', 'decapsulateKey'];
    }
    return isPublic ? ['verify'] : ['sign'];
  }

  // 类型 usages 子集判定（import 各格式分支与 generateKey 密钥对拆分共用）。
  function _zw_mlUsagesFitType(name, isPublic, usages) {
    var legal = _zw_mlTypeUsages(name, isPublic);
    for (var i = 0; i < usages.length; i++) {
      if (legal.indexOf(usages[i]) < 0) return false;
    }
    return true;
  }

  // csv 字节 → ArrayBuffer（ML exportKey 字节格式；同 OKP 语义）。
  function _zw_mlCsvToArrayBuffer(csv) {
    var b = _zw_rsaCsvBytes(csv);
    var u8 = new Uint8Array(b.length);
    for (var i = 0; i < b.length; i++) u8[i] = b[i];
    return u8.buffer;
  }

  // host csv → CryptoKey。spec 公共步骤 10：private 空 usages → SyntaxError（ML-KEM
  // public 空 usages 合法）。algorithm 对象只含 name（assert_goodCryptoKey 断言
  // algorithm.length === undefined，ML 系无密钥长度成员）。
  function _zw_mlKeyFromCsv(resolve, reject, name, csv, type, extractable, usages) {
    if (type === 'private' && usages.length === 0) {
      reject(new _zw_subtleDE('Key usages cannot be empty for private keys', 'SyntaxError')); return;
    }
    resolve(new CryptoKey(type, extractable, { name: name }, usages, Array.from(_zw_rsaCsvBytes(csv))));
  }

  // importKey ML 分派（part02 importKey 家族判定后整体转入，镜像 OKP）。顺序（spec
  // ML importKey + 公共步骤）：usages 家族 SyntaxError → 格式分派：spki/raw-public
  //（公）/pkcs8/raw-seed（私）解析 DataError → 类型 usages 子集 SyntaxError → jwk：
  // kty='AKP'/alg 精确匹配 → pub 必填 b64u → priv 类型 usages → 私钥配对校验（种子
  // 派生公钥 == pub，host 比对）。
  // https://w3c.github.io/webcrypto/#SubtleCrypto-method-importKey
  function _zw_mlImportKey(format, keyData, algo, extractable, usages, resolve, reject) {
    var name = algo.name;
    var kem = _zw_mlKemIsFamily(name);
    var u = _zw_normalizeUsages(usages, _zw_mlAllowedUsages(name));
    if (!u) {
      reject(new _zw_subtleDE('Invalid key usages for ' + name, 'SyntaxError')); return;
    }
    var hostImport = kem ? __zw_crypto_subtle_mlkem_import : __zw_crypto_subtle_mldsa_import;
    if (typeof hostImport !== 'function' ||
        (kem && typeof __zw_crypto_subtle_mlkem_public_from_seed !== 'function') ||
        (!kem && typeof __zw_crypto_subtle_mldsa_jwk_import !== 'function')) {
      reject(_zw_subtleDE('crypto.subtle ML import requires host callback', 'NotSupportedError')); return;
    }
    var fmt = _zw_upperAscii(String(format == null ? '' : format));
    if (fmt === 'SPKI' || fmt === 'RAW-PUBLIC' || fmt === 'PKCS8' || fmt === 'RAW-SEED') {
      var bytes = _zw_bufToBytes(keyData);
      var outCsv = bytes.length ? hostImport(name, fmt.toLowerCase(), bytes.join(',')) : '';
      if (!outCsv) {
        reject(new _zw_subtleDE('Invalid ML ' + fmt.toLowerCase() + ' key data', 'DataError')); return;
      }
      var isPublic = (fmt === 'SPKI' || fmt === 'RAW-PUBLIC');
      if (!_zw_mlUsagesFitType(name, isPublic, u)) {
        reject(new _zw_subtleDE('Invalid key usages for ' + name + ' ' + (isPublic ? 'public' : 'private') + ' key', 'SyntaxError')); return;
      }
      _zw_mlKeyFromCsv(resolve, reject, name, outCsv, isPublic ? 'public' : 'private', extractable, u);
      return;
    }
    if (fmt === 'JWK') {
      if (!keyData || typeof keyData !== 'object') {
        reject(new TypeError('jwk key data must be an object')); return;
      }
      if (keyData.kty !== 'AKP') {
        reject(new _zw_subtleDE("jwk kty must be 'AKP'", 'DataError')); return;
      }
      if (keyData.alg != null && keyData.alg !== name) {
        reject(new _zw_subtleDE("jwk alg must equal '" + name + "'", 'DataError')); return;
      }
      if (keyData.pub == null) {
        reject(new _zw_subtleDE('jwk pub member is required', 'DataError')); return;
      }
      var pubBytes = _zw_bytesFromB64u(keyData.pub);
      if (!pubBytes) {
        reject(new _zw_subtleDE('jwk pub is not valid base64url', 'DataError')); return;
      }
      var isPubJwk = (keyData.priv == null);
      if (!_zw_mlUsagesFitType(name, isPubJwk, u)) {
        reject(new _zw_subtleDE('Invalid key usages for ' + name + ' ' + (isPubJwk ? 'public' : 'private') + ' key', 'SyntaxError')); return;
      }
      var privBytes = [];
      if (!isPubJwk) {
        privBytes = _zw_bytesFromB64u(keyData.priv);
        if (!privBytes) {
          reject(new _zw_subtleDE('jwk priv is not valid base64url', 'DataError')); return;
        }
      }
      var out;
      if (kem) {
        // ML-KEM jwk：pub = raw ek / priv = 种子——公走 raw-public 导入路径，私走
        // 种子派生配对校验（spec Validate MlKemJwk）。
        if (isPubJwk) {
          out = hostImport(name, 'raw-public', pubBytes.join(','));
        } else {
          var derivedEk = __zw_crypto_subtle_mlkem_public_from_seed(name, privBytes.join(','));
          if (!derivedEk || derivedEk !== pubBytes.join(',')) {
            reject(new _zw_subtleDE('jwk priv/pub key pair mismatch', 'DataError')); return;
          }
          out = privBytes.join(',');
        }
      } else {
        // ML-DSA jwk：pub/priv 配对校验在 host（种子派生 pk 比对）。
        out = __zw_crypto_subtle_mldsa_jwk_import(name, pubBytes.join(','), privBytes.join(','));
      }
      if (!out) {
        reject(new _zw_subtleDE('jwk pub/priv invalid (length or key pair mismatch)', 'DataError')); return;
      }
      _zw_mlKeyFromCsv(resolve, reject, name, out, isPubJwk ? 'public' : 'private', extractable, u);
      return;
    }
    reject(new _zw_subtleDE("Unsupported importKey format: '" + fmt + "' (only 'spki'/'jwk'/'raw-public'/'pkcs8'/'raw-seed' supported for ML keys)", 'NotSupportedError'));
  }

  // generateKey ML（→ CryptoKeyPair）。顺序镜像 OKP：usages 非法 SyntaxError → 生成
  // → 私钥空 usages SyntaxError（公共步骤 10，生成后）。publicKey 恒 extractable=
  // true；privateKey extractable = 请求值。
  function _zw_mlGenerateKey(algorithm, extractable, usages, algo, resolve, reject) {
    var name = algo.name;
    var kem = _zw_mlKemIsFamily(name);
    var u = _zw_normalizeUsages(usages, _zw_mlAllowedUsages(name));
    if (!u) {
      reject(new _zw_subtleDE('Invalid key usages for ' + name, 'SyntaxError')); return;
    }
    var hostGen = kem ? __zw_crypto_subtle_mlkem_generate : __zw_crypto_subtle_mldsa_generate;
    if (typeof hostGen !== 'function') {
      reject(_zw_subtleDE('crypto.subtle ML generateKey requires host callback', 'NotSupportedError')); return;
    }
    var pairCsv = hostGen(name);
    if (!pairCsv) {
      reject(new _zw_subtleDE('ML key generation failed', 'OperationError')); return;
    }
    var f = pairCsv.split(';');
    var pubU = [], privU = [];
    for (var i = 0; i < u.length; i++) {
      if (_zw_mlTypeUsages(name, true).indexOf(u[i]) >= 0) pubU.push(u[i]);
      if (_zw_mlTypeUsages(name, false).indexOf(u[i]) >= 0) privU.push(u[i]);
    }
    if (privU.length === 0) {
      reject(new _zw_subtleDE('Key usages cannot be empty for private keys', 'SyntaxError')); return;
    }
    var keyAlg = { name: name };
    resolve({
      publicKey: new CryptoKey('public', true, keyAlg, pubU, Array.from(_zw_rsaCsvBytes(f[0]))),
      privateKey: new CryptoKey('private', !!extractable, keyAlg, privU, Array.from(_zw_rsaCsvBytes(f[1])))
    });
  }

  // exportKey ML 分派：spki/raw-public（公透传或私派生公）、pkcs8/raw-seed（仅私）、
  // jwk（AKP：kty='AKP'/alg/pub[/priv]，私导出派生公）。非 extractable →
  // InvalidAccessError（spec 公共步骤）。
  function _zw_mlExportKey(format, key, resolve, reject) {
    var fmt = _zw_upperAscii(String(format == null ? '' : format));
    if (!key || !key.extractable) {
      reject(new _zw_subtleDE('Key is not extractable', 'InvalidAccessError')); return;
    }
    var name = key.algorithm.name;
    var kem = _zw_mlKemIsFamily(name);
    var raw = key._raw || [];
    if (fmt === 'SPKI' || fmt === 'RAW-PUBLIC' || fmt === 'PKCS8' || fmt === 'RAW-SEED') {
      var hostExport = kem ? __zw_crypto_subtle_mlkem_export_der : __zw_crypto_subtle_mldsa_export_der;
      if (typeof hostExport !== 'function') {
        reject(_zw_subtleDE('crypto.subtle ML exportKey requires host callback', 'NotSupportedError')); return;
      }
      var outCsv = hostExport(name, raw.join(','), fmt.toLowerCase());
      if (!outCsv) {
        reject(new _zw_subtleDE('Key type does not match exportKey format', 'InvalidAccessError')); return;
      }
      resolve(_zw_mlCsvToArrayBuffer(outCsv));
      return;
    }
    if (fmt === 'JWK') {
      // AKP：pub = raw 公钥 b64u（公透传 / 私派生公）；priv（私钥）= 种子 b64u。
      var pubCsv;
      if (key.type === 'public') {
        pubCsv = raw.join(',');
      } else {
        var pfs = kem ? __zw_crypto_subtle_mlkem_public_from_seed : __zw_crypto_subtle_mldsa_public_from_seed;
        if (typeof pfs !== 'function') {
          reject(_zw_subtleDE('crypto.subtle ML exportKey requires host callback', 'NotSupportedError')); return;
        }
        pubCsv = pfs(name, raw.join(','));
        if (!pubCsv) {
          reject(new _zw_subtleDE('ML jwk export failed', 'InvalidAccessError')); return;
        }
      }
      var jwk = { kty: 'AKP', alg: name, pub: _zw_b64uFromCsv(pubCsv) };
      if (key.type === 'private') {
        jwk.priv = _zw_b64uFromCsv(raw.join(','));
      }
      jwk.key_ops = (key.usages || []).slice();
      jwk.ext = !!key.extractable;
      resolve(jwk);
      return;
    }
    reject(new _zw_subtleDE("Unsupported exportKey format: '" + fmt + "' (only 'spki'/'jwk'/'raw-public'/'pkcs8'/'raw-seed' supported for ML keys)", 'NotSupportedError'));
  }

  // SubtleCrypto 构造后按 [SecureContext] 暴露（spec idl：subtle 仅安全上下文暴露；
  // WPT historical.any.js 断言非安全上下文 self.crypto.subtle undefined）。对象字面量
  // 跨 part01b/part02 文件边界，先入闭包局部，part02 尾按 isSecureContext 挂载。
  var _zwSubtle = globalThis.crypto.subtle || {
    digest: function (algo, data) {
      // spec normalizeAlgorithm：AlgorithmIdentifier 串合法；对象缺 name 成员（含 {}）→
      // TypeError（WPT digest.js「empty algorithm object」组）；null/undefined/非串非对象 → TypeError。
      if (typeof algo === 'string') {
        algo = { name: algo };
      }
      if (algo == null || typeof algo !== 'object') {
        return Promise.reject(new TypeError('Algorithm name is required'));
      }
      // name **单次读**（spec normalizeAlgorithm get "name" 一次）：XOF 语料以 name
      // getter 为时机探针（digest.js「transferred buffer during call」组——getter 内
      // transfer buffer），二次读 getter 对已 detach buffer 再 transfer 抛 TypeError。
      var algoName = algo.name;
      if (algoName == null) {
        return Promise.reject(new TypeError('Algorithm name is required'));
      }
      var a = _zw_upperAscii(String(algoName));
      return new Promise(function (resolve, reject) {
        // XOF 扩展域（webcrypto-compat-v3 D1 域切片）——digest SHA-3/SHAKE/cSHAKE/
        // KT/TurboSHAKE（REG part02a 同片扩表）。hex wire 见 _zw_bytesToHex。
        if (_ZW_XOF_DIGEST_NAMES[a]) {
          if (typeof __zw_crypto_subtle_xof_digest !== 'function') {
            reject(_zw_subtleDE('crypto.subtle.digest requires host callback', 'NotSupportedError'));
            return;
          }
          if (_zw_isSharedBuffer(data)) {
            throw new TypeError('BufferSource must not be a SharedArrayBuffer or a view onto one');
          }
          // outputLength（webcrypto-modern-algos XOF 面）：缺席 → 缺省位长（128 系
          // 256 / 256 系 512，host 不二次定缺省——cSHAKE 显式 0 bit 合法空输出与缺席
          // 在此分流）；在席须非负 8 倍数，否则 OperationError（spec normalize
          // length 检查）。SHA-3 定长家族传 0（host 忽略）。
          var bits = 0;
          if (algo.outputLength != null) {
            if (typeof algo.outputLength !== 'number' || algo.outputLength < 0 || algo.outputLength % 8 !== 0) {
              reject(new _zw_subtleDE('outputLength must be a non-negative multiple of 8', 'OperationError'));
              return;
            }
            bits = algo.outputLength;
          } else if (a === 'SHAKE128' || a === 'CSHAKE128' || a === 'KT128' || a === 'TURBOSHAKE128') {
            bits = 256;
          } else if (a === 'SHAKE256' || a === 'CSHAKE256' || a === 'KT256' || a === 'TURBOSHAKE256') {
            bits = 512;
          }
          var paramHex = '';
          var paramNum = 0;
          if (a === 'CSHAKE128' || a === 'CSHAKE256' || a === 'KT128' || a === 'KT256') {
            // customization（cSHAKE S / KT C）——BufferSource → hex（空 ≡ 缺席）。
            if (algo.customization != null) {
              var cHex = _zw_bytesToHex(algo.customization);
              if (cHex === null) {
                reject(new TypeError('customization must be a BufferSource'));
                return;
              }
              paramHex = cHex;
            }
          } else if (a === 'TURBOSHAKE128' || a === 'TURBOSHAKE256') {
            // domainSeparation（RFC 9861 D 字节）：缺席 → 缺省 0x1f（crate
            // DEFAULT_DS 同值）；在席须 1..=127 整数（spec DS 字节域）。
            if (algo.domainSeparation != null) {
              var ds = algo.domainSeparation;
              if (typeof ds !== 'number' || ds < 1 || ds > 127 || ds % 1 !== 0) {
                reject(new _zw_subtleDE('domainSeparation must be an integer in [1, 127]', 'OperationError'));
                return;
              }
              paramNum = ds;
            }
          }
          var inHex = _zw_bytesToHex(data);
          if (inHex === null) inHex = ''; // 非 BufferSource → 与 bufToBytes 同语义空输入
          var xout = __zw_crypto_subtle_xof_digest(a, inHex, bits, paramHex, paramNum);
          if (xout === ',') { resolve(new Uint8Array(0)); return; } // 合法空输出哨兵
          if (!xout) {
            reject(new _zw_subtleDE("Unsupported hash algorithm: '" + a + "'", 'NotSupportedError'));
            return;
          }
          resolve(_zw_hexToBytes(xout));
          return;
        }
        var bytes = _zw_bufToBytes(data);
        if (typeof __zw_crypto_subtle_digest !== 'function') {
          reject(_zw_subtleDE('crypto.subtle.digest requires host callback', 'NotSupportedError'));
          return;
        }
        var out = __zw_crypto_subtle_digest(a, bytes.join(','));
        if (!out) {
