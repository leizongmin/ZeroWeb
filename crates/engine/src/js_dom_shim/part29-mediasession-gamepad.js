// ============================================================================
// part29-mediasession-gamepad.js — W3C Media Session API + W3C Gamepad API
// https://w3c.github.io/mediasession/
// https://w3c.github.io/gamepad/
// ============================================================================
// [Exposed=Window] MediaSession, MediaMetadata, ChapterInformation,
// navigator.mediaSession, Gamepad, GamepadButton, GamepadHapticActuator,
// GamepadEvent, navigator.getGamepads(), ongamepadconnected/ongamepaddisconnected.
// 同时补齐 Permissions 接口对象以通过 permissions/idlharness.any.js。
(function () {
  var _brand = {};

  function _lockProto(ctor) {
    Object.defineProperty(ctor, 'prototype', {
      value: ctor.prototype, writable: false, enumerable: false, configurable: false
    });
  }

  // ==========================================================================
  // 1. W3C Media Session API (https://w3c.github.io/mediasession/)
  // ==========================================================================
  if (typeof globalThis.MediaSession !== 'function') {
    var VALID_PLAYBACK_STATES = { 'none': true, 'paused': true, 'playing': true };
    var VALID_ACTIONS = {
      'play': true, 'pause': true, 'seekbackward': true, 'seekforward': true,
      'previoustrack': true, 'nexttrack': true, 'skipad': true, 'stop': true,
      'seekto': true, 'togglemicrophone': true, 'togglecamera': true,
      'togglescreenshare': true, 'hangup': true, 'previousslide': true,
      'nextslide': true, 'enterpictureinpicture': true, 'voiceactivity': true
    };

    function _parseArtworkList(list) {
      if (list === undefined || list === null) return Object.freeze([]);
      var arr = Array.from(list);
      var out = [];
      var baseUrl = (globalThis.document && globalThis.document.URL && globalThis.document.URL !== 'about:blank')
        ? String(globalThis.document.URL)
        : ((globalThis.location && globalThis.location.href) ? String(globalThis.location.href) : undefined);
      for (var i = 0; i < arr.length; i++) {
        var item = arr[i];
        if (!item || typeof item !== 'object' || item.src === undefined) {
          throw new TypeError("Failed to read 'src' property from 'MediaImage': Required member is undefined.");
        }
        var rawSrc = String(item.src);
        var resolvedSrc = rawSrc;
        if (typeof globalThis.URL === 'function') {
          try {
            resolvedSrc = baseUrl ? new globalThis.URL(rawSrc, baseUrl).href : new globalThis.URL(rawSrc).href;
          } catch (_eUrl) {
            throw new TypeError("Invalid MediaImage src URL '" + rawSrc + "'.");
          }
        }
        out.push(Object.freeze({
          src: resolvedSrc,
          sizes: item.sizes === undefined ? '' : String(item.sizes),
          type: item.type === undefined ? '' : String(item.type)
        }));
      }
      return Object.freeze(out);
    }

    function ChapterInformation(brand, init) {
      if (brand !== _brand) throw new TypeError('Illegal constructor');
      var opts = init || {};
      var startTime = opts.startTime === undefined ? 0 : Number(opts.startTime);
      if (!isFinite(startTime)) throw new TypeError('ChapterInformation.startTime must be finite.');
      var artwork = _parseArtworkList(opts.artwork);
      Object.defineProperty(this, '_zwCiState', {
        value: {
          title: opts.title === undefined ? '' : String(opts.title),
          startTime: startTime,
          artwork: artwork
        },
        writable: false, enumerable: false, configurable: false
      });
      Object.freeze(this);
    }
    Object.defineProperty(ChapterInformation, 'length', { value: 0, configurable: true });
    _lockProto(ChapterInformation);
    Object.defineProperty(ChapterInformation.prototype, 'constructor', {
      value: ChapterInformation, writable: true, enumerable: false, configurable: true
    });
    var _ciProps = ['title', 'startTime', 'artwork'];
    for (var ci = 0; ci < _ciProps.length; ci++) {
      (function (p) {
        var g = function () {
          if (!this || !this._zwCiState) throw new TypeError('Illegal invocation');
          return this._zwCiState[p];
        };
        Object.defineProperty(g, 'name', { value: 'get ' + p, configurable: true });
        Object.defineProperty(ChapterInformation.prototype, p, {
          get: g, enumerable: true, configurable: true
        });
      })(_ciProps[ci]);
    }
    Object.defineProperty(ChapterInformation.prototype, Symbol.toStringTag, {
      value: 'ChapterInformation', writable: false, enumerable: false, configurable: true
    });

    function MediaMetadata(init) {
      if (!(this instanceof MediaMetadata)) {
        throw new TypeError("Failed to construct 'MediaMetadata': Please use the 'new' operator.");
      }
      if (init !== undefined && init !== null && typeof init !== 'object') {
        throw new TypeError("Failed to construct 'MediaMetadata': parameter 1 is not of type 'MediaMetadataInit'.");
      }
      var opts = init || {};
      var artwork = _parseArtworkList(opts.artwork);
      var chapters = [];
      if (opts.chapterInfo !== undefined && opts.chapterInfo !== null) {
        var chArr = Array.from(opts.chapterInfo);
        for (var j = 0; j < chArr.length; j++) {
          var c = chArr[j];
          if (!c || typeof c !== 'object') throw new TypeError('Invalid ChapterInformationInit.');
          chapters.push(new ChapterInformation(_brand, c));
        }
      }
      Object.freeze(chapters);
      Object.defineProperty(this, '_zwMmState', {
        value: {
          title: opts.title === undefined ? '' : String(opts.title),
          artist: opts.artist === undefined ? '' : String(opts.artist),
          album: opts.album === undefined ? '' : String(opts.album),
          artwork: artwork,
          chapterInfo: chapters
        },
        writable: false, enumerable: false, configurable: false
      });
    }
    Object.defineProperty(MediaMetadata, 'length', { value: 0, configurable: true });
    _lockProto(MediaMetadata);
    Object.defineProperty(MediaMetadata.prototype, 'constructor', {
      value: MediaMetadata, writable: true, enumerable: false, configurable: true
    });
    ['title', 'artist', 'album'].forEach(function (prop) {
      var g = function () {
        if (!this || !this._zwMmState) throw new TypeError('Illegal invocation');
        return this._zwMmState[prop];
      };
      var s = function (v) {
        if (!this || !this._zwMmState) throw new TypeError('Illegal invocation');
        this._zwMmState[prop] = String(v);
      };
      Object.defineProperty(g, 'name', { value: 'get ' + prop, configurable: true });
      Object.defineProperty(s, 'name', { value: 'set ' + prop, configurable: true });
      Object.defineProperty(MediaMetadata.prototype, prop, {
        get: g, set: s, enumerable: true, configurable: true
      });
    });
    var _mmArtG = function () {
      if (!this || !this._zwMmState) throw new TypeError('Illegal invocation');
      return this._zwMmState.artwork;
    };
    var _mmArtS = function (v) {
      if (!this || !this._zwMmState) throw new TypeError('Illegal invocation');
      this._zwMmState.artwork = _parseArtworkList(v);
    };
    Object.defineProperty(_mmArtG, 'name', { value: 'get artwork', configurable: true });
    Object.defineProperty(_mmArtS, 'name', { value: 'set artwork', configurable: true });
    Object.defineProperty(MediaMetadata.prototype, 'artwork', {
      get: _mmArtG, set: _mmArtS, enumerable: true, configurable: true
    });
    var _mmChapG = function () {
      if (!this || !this._zwMmState) throw new TypeError('Illegal invocation');
      return this._zwMmState.chapterInfo;
    };
    Object.defineProperty(_mmChapG, 'name', { value: 'get chapterInfo', configurable: true });
    Object.defineProperty(MediaMetadata.prototype, 'chapterInfo', {
      get: _mmChapG, enumerable: true, configurable: true
    });
    Object.defineProperty(MediaMetadata.prototype, Symbol.toStringTag, {
      value: 'MediaMetadata', writable: false, enumerable: false, configurable: true
    });

    function MediaSession(brand) {
      if (brand !== _brand) throw new TypeError('Illegal constructor');
      Object.defineProperty(this, '_zwMsState', {
        value: {
          metadata: null,
          playbackState: 'none',
          handlers: Object.create(null),
          positionState: null
        },
        writable: false, enumerable: false, configurable: false
      });
    }
    Object.defineProperty(MediaSession, 'length', { value: 0, configurable: true });
    _lockProto(MediaSession);
    Object.defineProperty(MediaSession.prototype, 'constructor', {
      value: MediaSession, writable: true, enumerable: false, configurable: true
    });

    var _msMetaG = function () {
      if (!this || !this._zwMsState) throw new TypeError('Illegal invocation');
      return this._zwMsState.metadata;
    };
    var _msMetaS = function (v) {
      if (!this || !this._zwMsState) throw new TypeError('Illegal invocation');
      if (v === null || v === undefined) {
        this._zwMsState.metadata = null;
        return;
      }
      if (!(v instanceof MediaMetadata)) {
        throw new TypeError("Failed to set the 'metadata' property on 'MediaSession': value is not of type 'MediaMetadata'.");
      }
      this._zwMsState.metadata = v;
    };
    Object.defineProperty(_msMetaG, 'name', { value: 'get metadata', configurable: true });
    Object.defineProperty(_msMetaS, 'name', { value: 'set metadata', configurable: true });
    Object.defineProperty(MediaSession.prototype, 'metadata', {
      get: _msMetaG, set: _msMetaS, enumerable: true, configurable: true
    });

    var _msPbG = function () {
      if (!this || !this._zwMsState) throw new TypeError('Illegal invocation');
      return this._zwMsState.playbackState;
    };
    var _msPbS = function (v) {
      if (!this || !this._zwMsState) throw new TypeError('Illegal invocation');
      var s = String(v);
      if (VALID_PLAYBACK_STATES[s]) {
        this._zwMsState.playbackState = s;
      }
    };
    Object.defineProperty(_msPbG, 'name', { value: 'get playbackState', configurable: true });
    Object.defineProperty(_msPbS, 'name', { value: 'set playbackState', configurable: true });
    Object.defineProperty(MediaSession.prototype, 'playbackState', {
      get: _msPbG, set: _msPbS, enumerable: true, configurable: true
    });

    var _msSetAction = function setActionHandler(action, handler) {
      if (!this || !this._zwMsState) throw new TypeError('Illegal invocation');
      if (arguments.length < 2) {
        throw new TypeError("Failed to execute 'setActionHandler' on 'MediaSession': 2 arguments required.");
      }
      var act = String(action);
      if (!VALID_ACTIONS[act]) {
        throw new TypeError("Invalid MediaSessionAction '" + act + "'.");
      }
      if (handler !== null && typeof handler !== 'function') {
        throw new TypeError("Handler must be a function or null.");
      }
      this._zwMsState.handlers[act] = handler;
    };
    Object.defineProperty(_msSetAction, 'length', { value: 2, configurable: true });
    Object.defineProperty(MediaSession.prototype, 'setActionHandler', {
      value: _msSetAction, writable: true, enumerable: true, configurable: true
    });

    var _msSetPos = function setPositionState(state) {
      if (!this || !this._zwMsState) throw new TypeError('Illegal invocation');
      if (state === undefined || state === null) {
        this._zwMsState.positionState = null;
        return;
      }
      if (typeof state !== 'object') {
        throw new TypeError('Invalid MediaPositionState.');
      }
      var keys = Object.keys(state);
      if (keys.length === 0) {
        this._zwMsState.positionState = null;
        return;
      }
      if (state.duration === undefined) {
        throw new TypeError("MediaPositionState.duration must be specified.");
      }
      var duration = Number(state.duration);
      if (isNaN(duration) || duration < 0) {
        throw new TypeError("MediaPositionState.duration must be non-negative.");
      }
      var playbackRate = state.playbackRate === undefined ? 1.0 : Number(state.playbackRate);
      if (!isFinite(playbackRate) || playbackRate === 0) {
        throw new TypeError("MediaPositionState.playbackRate must be non-zero finite.");
      }
      var position = state.position === undefined ? 0.0 : Number(state.position);
      if (!isFinite(position) || position < 0 || position > duration) {
        throw new TypeError("MediaPositionState.position must be in [0, duration].");
      }
      this._zwMsState.positionState = {
        duration: duration, playbackRate: playbackRate, position: position
      };
    };
    Object.defineProperty(_msSetPos, 'length', { value: 0, configurable: true });
    Object.defineProperty(MediaSession.prototype, 'setPositionState', {
      value: _msSetPos, writable: true, enumerable: true, configurable: true
    });

    ['setMicrophoneActive', 'setCameraActive', 'setScreenshareActive'].forEach(function (m) {
      var fn = function (active) {
        if (!this || !this._zwMsState) return Promise.reject(new TypeError('Illegal invocation'));
        if (arguments.length < 1) return Promise.reject(new TypeError('1 argument required.'));
        return Promise.resolve(undefined);
      };
      Object.defineProperty(fn, 'name', { value: m, configurable: true });
      Object.defineProperty(fn, 'length', { value: 1, configurable: true });
      Object.defineProperty(MediaSession.prototype, m, {
        value: fn, writable: true, enumerable: true, configurable: true
      });
    });

    Object.defineProperty(MediaSession.prototype, Symbol.toStringTag, {
      value: 'MediaSession', writable: false, enumerable: false, configurable: true
    });

    Object.defineProperty(globalThis, 'MediaSession', {
      value: MediaSession, writable: true, enumerable: false, configurable: true
    });
    Object.defineProperty(globalThis, 'MediaMetadata', {
      value: MediaMetadata, writable: true, enumerable: false, configurable: true
    });
    Object.defineProperty(globalThis, 'ChapterInformation', {
      value: ChapterInformation, writable: true, enumerable: false, configurable: true
    });

    var _windowMs = new MediaSession(_brand);
    if (typeof globalThis.Navigator === 'function' && globalThis.Navigator.prototype) {
      var _msGet = function () {
        if (!(this instanceof globalThis.Navigator)) throw new TypeError('Illegal invocation');
        return _windowMs;
      };
      Object.defineProperty(_msGet, 'name', { value: 'get mediaSession', configurable: true });
      Object.defineProperty(globalThis.Navigator.prototype, 'mediaSession', {
        get: _msGet, enumerable: true, configurable: true
      });
    } else if (globalThis.navigator) {
      Object.defineProperty(globalThis.navigator, 'mediaSession', {
        get: function () { return _windowMs; }, enumerable: true, configurable: true
      });
    }
  }

  // ==========================================================================
  // 2. W3C Gamepad API (https://w3c.github.io/gamepad/)
  // ==========================================================================
  if (typeof globalThis.Gamepad !== 'function') {
    function GamepadButton(brand) {
      if (brand !== _brand) throw new TypeError('Illegal constructor');
    }
    Object.defineProperty(GamepadButton, 'length', { value: 0, configurable: true });
    _lockProto(GamepadButton);
    Object.defineProperty(GamepadButton.prototype, 'constructor', {
      value: GamepadButton, writable: true, enumerable: false, configurable: true
    });
    ['pressed', 'touched', 'value'].forEach(function (p) {
      var g = function () {
        if (!(this instanceof GamepadButton)) throw new TypeError('Illegal invocation');
        return p === 'value' ? 0 : false;
      };
      Object.defineProperty(g, 'name', { value: 'get ' + p, configurable: true });
      Object.defineProperty(GamepadButton.prototype, p, {
        get: g, enumerable: true, configurable: true
      });
    });
    Object.defineProperty(GamepadButton.prototype, Symbol.toStringTag, {
      value: 'GamepadButton', writable: false, enumerable: false, configurable: true
    });

    function GamepadHapticActuator(brand) {
      if (brand !== _brand) throw new TypeError('Illegal constructor');
    }
    Object.defineProperty(GamepadHapticActuator, 'length', { value: 0, configurable: true });
    _lockProto(GamepadHapticActuator);
    Object.defineProperty(GamepadHapticActuator.prototype, 'constructor', {
      value: GamepadHapticActuator, writable: true, enumerable: false, configurable: true
    });
    var _ghaEff = Object.freeze([]);
    var _ghaEffG = function () {
      if (!(this instanceof GamepadHapticActuator)) throw new TypeError('Illegal invocation');
      return _ghaEff;
    };
    Object.defineProperty(_ghaEffG, 'name', { value: 'get effects', configurable: true });
    Object.defineProperty(GamepadHapticActuator.prototype, 'effects', {
      get: _ghaEffG, enumerable: true, configurable: true
    });
    var _ghaPlay = function playEffect(type, params) {
      if (!(this instanceof GamepadHapticActuator)) return Promise.reject(new TypeError('Illegal invocation'));
      if (arguments.length < 1) return Promise.reject(new TypeError('1 argument required.'));
      return Promise.resolve('complete');
    };
    Object.defineProperty(_ghaPlay, 'length', { value: 1, configurable: true });
    Object.defineProperty(GamepadHapticActuator.prototype, 'playEffect', {
      value: _ghaPlay, writable: true, enumerable: true, configurable: true
    });
    var _ghaReset = function reset() {
      if (!(this instanceof GamepadHapticActuator)) return Promise.reject(new TypeError('Illegal invocation'));
      return Promise.resolve('complete');
    };
    Object.defineProperty(_ghaReset, 'length', { value: 0, configurable: true });
    Object.defineProperty(GamepadHapticActuator.prototype, 'reset', {
      value: _ghaReset, writable: true, enumerable: true, configurable: true
    });
    Object.defineProperty(GamepadHapticActuator.prototype, Symbol.toStringTag, {
      value: 'GamepadHapticActuator', writable: false, enumerable: false, configurable: true
    });

    function Gamepad(brand) {
      if (brand !== _brand) throw new TypeError('Illegal constructor');
    }
    Object.defineProperty(Gamepad, 'length', { value: 0, configurable: true });
    _lockProto(Gamepad);
    Object.defineProperty(Gamepad.prototype, 'constructor', {
      value: Gamepad, writable: true, enumerable: false, configurable: true
    });
    ['id', 'index', 'connected', 'timestamp', 'mapping', 'axes', 'buttons', 'touches', 'vibrationActuator'].forEach(function (p) {
      var g = function () {
        if (!(this instanceof Gamepad)) throw new TypeError('Illegal invocation');
        return null;
      };
      Object.defineProperty(g, 'name', { value: 'get ' + p, configurable: true });
      Object.defineProperty(Gamepad.prototype, p, {
        get: g, enumerable: true, configurable: true
      });
    });
    Object.defineProperty(Gamepad.prototype, Symbol.toStringTag, {
      value: 'Gamepad', writable: false, enumerable: false, configurable: true
    });

    function GamepadEvent(type, eventInitDict) {
      if (!(this instanceof GamepadEvent)) {
        throw new TypeError("Failed to construct 'GamepadEvent': Please use the 'new' operator.");
      }
      if (arguments.length < 1) {
        throw new TypeError("Failed to construct 'GamepadEvent': 1 argument required.");
      }
      var opts = eventInitDict === undefined || eventInitDict === null ? {} : eventInitDict;
      if (typeof opts !== 'object') {
        throw new TypeError("Invalid GamepadEventInit.");
      }
      var gp = opts.gamepad === undefined ? null : opts.gamepad;
      if (gp !== null && !(gp instanceof Gamepad)) {
        throw new TypeError("GamepadEventInit.gamepad must be a Gamepad or null.");
      }
      var ev;
      if (typeof globalThis.Event === 'function') {
        ev = new globalThis.Event(String(type), opts);
        Object.setPrototypeOf(ev, Object.getPrototypeOf(this));
      } else {
        ev = this;
        ev.type = String(type);
      }
      Object.defineProperty(ev, '_zwGamepad', {
        value: gp, writable: false, enumerable: false, configurable: false
      });
      return ev;
    }
    if (typeof globalThis.Event === 'function') {
      Object.setPrototypeOf(GamepadEvent, globalThis.Event);
      GamepadEvent.prototype = Object.create(globalThis.Event.prototype);
    }
    Object.defineProperty(GamepadEvent, 'length', { value: 1, configurable: true });
    _lockProto(GamepadEvent);
    Object.defineProperty(GamepadEvent.prototype, 'constructor', {
      value: GamepadEvent, writable: true, enumerable: false, configurable: true
    });
    var _geGpG = function () {
      if (!this || !Object.prototype.hasOwnProperty.call(this, '_zwGamepad')) throw new TypeError('Illegal invocation');
      return this._zwGamepad;
    };
    Object.defineProperty(_geGpG, 'name', { value: 'get gamepad', configurable: true });
    Object.defineProperty(GamepadEvent.prototype, 'gamepad', {
      get: _geGpG, enumerable: true, configurable: true
    });
    Object.defineProperty(GamepadEvent.prototype, Symbol.toStringTag, {
      value: 'GamepadEvent', writable: false, enumerable: false, configurable: true
    });

    Object.defineProperty(globalThis, 'Gamepad', {
      value: Gamepad, writable: true, enumerable: false, configurable: true
    });
    Object.defineProperty(globalThis, 'GamepadButton', {
      value: GamepadButton, writable: true, enumerable: false, configurable: true
    });
    Object.defineProperty(globalThis, 'GamepadHapticActuator', {
      value: GamepadHapticActuator, writable: true, enumerable: false, configurable: true
    });
    Object.defineProperty(globalThis, 'GamepadEvent', {
      value: GamepadEvent, writable: true, enumerable: false, configurable: true
    });

    var _getGamepads = function getGamepads() {
      if (typeof globalThis.Navigator === 'function' && !(this instanceof globalThis.Navigator)) {
        throw new TypeError('Illegal invocation');
      }
      return [null, null, null, null];
    };
    Object.defineProperty(_getGamepads, 'length', { value: 0, configurable: true });
    if (typeof globalThis.Navigator === 'function' && globalThis.Navigator.prototype) {
      Object.defineProperty(globalThis.Navigator.prototype, 'getGamepads', {
        value: _getGamepads, writable: true, enumerable: true, configurable: true
      });
    } else if (globalThis.navigator) {
      globalThis.navigator.getGamepads = _getGamepads;
    }

    // WindowEventHandlers: ongamepadconnected, ongamepaddisconnected
    // 挂在 globalThis (Window)、HTMLBodyElement.prototype 与 HTMLFrameSetElement.prototype
    ['ongamepadconnected', 'ongamepaddisconnected'].forEach(function (prop) {
      var _h = null;
      var _winG = function () {
        if (this !== globalThis && this !== undefined && this !== null) {
          throw new TypeError('Illegal invocation');
        }
        return _h;
      };
      var _winS = function (v) {
        if (this !== globalThis && this !== undefined && this !== null) {
          throw new TypeError('Illegal invocation');
        }
        _h = typeof v === 'function' ? v : null;
      };
      Object.defineProperty(_winG, 'name', { value: 'get ' + prop, configurable: true });
      Object.defineProperty(_winS, 'name', { value: 'set ' + prop, configurable: true });
      if (!(prop in globalThis)) {
        Object.defineProperty(globalThis, prop, {
          get: _winG, set: _winS, enumerable: true, configurable: true
        });
      }
      var _elTargets = [globalThis.HTMLBodyElement, globalThis.HTMLFrameSetElement];
      for (var ti = 0; ti < _elTargets.length; ti++) {
        var ctor = _elTargets[ti];
        if (typeof ctor === 'function' && ctor.prototype && !Object.prototype.hasOwnProperty.call(ctor.prototype, prop)) {
          (function (C) {
            var _eg = function () {
              if (!(this instanceof C)) throw new TypeError('Illegal invocation');
              return _h;
            };
            var _es = function (v) {
              if (!(this instanceof C)) throw new TypeError('Illegal invocation');
              _h = typeof v === 'function' ? v : null;
            };
            Object.defineProperty(_eg, 'name', { value: 'get ' + prop, configurable: true });
            Object.defineProperty(_es, 'name', { value: 'set ' + prop, configurable: true });
            Object.defineProperty(C.prototype, prop, {
              get: _eg, set: _es, enumerable: true, configurable: true
            });
          })(ctor);
        }
      }
    });

    Promise.resolve().then(function () {
      if (typeof globalThis.Event === 'function' && Object.getPrototypeOf(GamepadEvent) !== globalThis.Event) {
        Object.setPrototypeOf(GamepadEvent, globalThis.Event);
      }
    });
  }

  // ==========================================================================
  // 3. W3C Permissions API WebIDL 接口规整（挂接既有 navigator.permissions）
  // https://w3c.github.io/permissions/
  // ==========================================================================
  if (typeof globalThis.Permissions !== 'function') {
    var _origPerms = globalThis.navigator && globalThis.navigator.permissions;
    // 在删除 _origPerms 自有属性前先保存原始闭包引用，防止原原型委托形成无限递归！
    var _origQueryFn = (_origPerms && typeof _origPerms.query === 'function') ? _origPerms.query : null;
    var _origRequestFn = (_origPerms && typeof _origPerms.request === 'function') ? _origPerms.request : null;
    function Permissions(brand) {
      if (brand !== _brand) throw new TypeError('Illegal constructor');
    }
    Object.defineProperty(Permissions, 'length', { value: 0, configurable: true });
    _lockProto(Permissions);
    Object.defineProperty(Permissions.prototype, 'constructor', {
      value: Permissions, writable: true, enumerable: false, configurable: true
    });
    var _permQuery = function query(permissionDesc) {
      if (!(this instanceof Permissions)) return Promise.reject(new TypeError('Illegal invocation'));
      if (arguments.length < 1) return Promise.reject(new TypeError("Failed to execute 'query' on 'Permissions': 1 argument required."));
      if (_origQueryFn) {
        return _origQueryFn.call(_origPerms, permissionDesc);
      }
      return Promise.reject(new TypeError('Permissions unavailable'));
    };
    Object.defineProperty(_permQuery, 'length', { value: 1, configurable: true });
    Object.defineProperty(Permissions.prototype, 'query', {
      value: _permQuery, writable: true, enumerable: true, configurable: true
    });
    if (_origRequestFn) {
      Object.defineProperty(Permissions.prototype, 'request', {
        value: function request(desc) {
          if (!(this instanceof Permissions)) return Promise.reject(new TypeError('Illegal invocation'));
          return _origRequestFn.call(_origPerms, desc);
        },
        writable: true, enumerable: true, configurable: true
      });
    }
    Object.defineProperty(Permissions.prototype, Symbol.toStringTag, {
      value: 'Permissions', writable: false, enumerable: false, configurable: true
    });
    Object.defineProperty(globalThis, 'Permissions', {
      value: Permissions, writable: true, enumerable: false, configurable: true
    });
    if (_origPerms && typeof _origPerms === 'object') {
      try {
        delete _origPerms.query;
        delete _origPerms.request;
        Object.setPrototypeOf(_origPerms, Permissions.prototype);
      } catch (_eOp) {}
    }
    var _winPerms = (_origPerms && (_origPerms instanceof Permissions)) ? _origPerms : new Permissions(_brand);
    Object.defineProperty(globalThis, '__zwCreatePermissions', {
      value: function () { return new Permissions(_brand); },
      writable: false, enumerable: false, configurable: false
    });
    if (globalThis.navigator && Object.prototype.hasOwnProperty.call(globalThis.navigator, 'permissions')) {
      try { delete globalThis.navigator.permissions; } catch (_eDelP) {}
    }
    if (typeof globalThis.Navigator === 'function' && globalThis.Navigator.prototype) {
      var _pGet = function () {
        if (!(this instanceof globalThis.Navigator)) throw new TypeError('Illegal invocation');
        return _winPerms;
      };
      Object.defineProperty(_pGet, 'name', { value: 'get permissions', configurable: true });
      Object.defineProperty(globalThis.Navigator.prototype, 'permissions', {
        get: _pGet, enumerable: true, configurable: true
      });
    }
  }

  // 规整既有 PermissionStatus 原型以符合 W3C Permissions WebIDL（EventTarget 继承、
  // 不可写 prototype、enumerable 属性描述符、addEventListener once 选项支持）。
  if (typeof globalThis.PermissionStatus === 'function') {
    var _psCtor = globalThis.PermissionStatus;
    var _psProto = _psCtor.prototype;
    if (typeof globalThis.EventTarget === 'function') {
      try { Object.setPrototypeOf(_psCtor, globalThis.EventTarget); } catch (_ePs1) {}
      try { Object.setPrototypeOf(_psProto, globalThis.EventTarget.prototype); } catch (_ePs2) {}
    }
    try {
      Object.defineProperty(globalThis, 'PermissionStatus', {
        value: _psCtor, writable: true, enumerable: false, configurable: true
      });
      Object.defineProperty(_psCtor, 'length', { value: 0, writable: false, enumerable: false, configurable: true });
      Object.defineProperty(_psCtor, 'prototype', { value: _psProto, writable: false, enumerable: false, configurable: false });
      Object.defineProperty(_psProto, 'constructor', { value: _psCtor, writable: true, enumerable: false, configurable: true });
      Object.defineProperty(_psProto, Symbol.toStringTag, { value: 'PermissionStatus', writable: false, enumerable: false, configurable: true });
    } catch (_ePs3) {}
    var _psNameG = function () {
      if (!this || this._zwPermName === undefined) throw new TypeError('Illegal invocation');
      return this._zwPermName;
    };
    Object.defineProperty(_psNameG, 'name', { value: 'get name', configurable: true });
    Object.defineProperty(_psProto, 'name', { get: _psNameG, enumerable: true, configurable: true });
    var _psStateG = function () {
      if (!this || this._zwPermName === undefined) throw new TypeError('Illegal invocation');
      if (typeof globalThis.__zwPermissionState === 'function') {
        return globalThis.__zwPermissionState(this._zwPermName);
      }
      return this._zwPermState || 'prompt';
    };
    Object.defineProperty(_psStateG, 'name', { value: 'get state', configurable: true });
    Object.defineProperty(_psProto, 'state', { get: _psStateG, enumerable: true, configurable: true });
    var _psOnChG = function () {
      if (!this || this._zwPermName === undefined) throw new TypeError('Illegal invocation');
      return this._zwPermOnChange || null;
    };
    var _psOnChS = function (v) {
      if (!this || this._zwPermName === undefined) throw new TypeError('Illegal invocation');
      this._zwPermOnChange = typeof v === 'function' ? v : null;
    };
    Object.defineProperty(_psOnChG, 'name', { value: 'get onchange', configurable: true });
    Object.defineProperty(_psOnChS, 'name', { value: 'set onchange', configurable: true });
    Object.defineProperty(_psProto, 'onchange', { get: _psOnChG, set: _psOnChS, enumerable: true, configurable: true });
    // 支持 { once: true } 选项（permissions/event-model.https.html）
    var _origPsAdd = _psProto.addEventListener;
    if (typeof _origPsAdd === 'function') {
      _psProto.addEventListener = function addEventListener(type, fn, opts) {
        if (typeof fn !== 'function') return;
        var once = Boolean(opts && typeof opts === 'object' && opts.once);
        if (!once) return _origPsAdd.call(this, type, fn);
        var self = this;
        var wrapper = function (ev) {
          self.removeEventListener(type, wrapper);
          fn.call(self, ev);
        };
        return _origPsAdd.call(this, type, wrapper);
      };
    }
    Promise.resolve().then(function () {
      if (typeof globalThis.EventTarget === 'function' && Object.getPrototypeOf(_psCtor) !== globalThis.EventTarget) {
        try { Object.setPrototypeOf(_psCtor, globalThis.EventTarget); } catch (_ePs4) {}
      }
    });
  }
})();
