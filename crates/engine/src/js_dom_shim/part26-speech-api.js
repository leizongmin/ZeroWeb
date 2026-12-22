// ============================================================================
// part26-speech-api.js — W3C Web Speech API
// https://webaudio.github.io/web-speech-api/
// ============================================================================
// [Exposed=Window] SpeechSynthesis, SpeechSynthesisUtterance,
// SpeechSynthesisEvent, SpeechSynthesisErrorEvent, SpeechSynthesisVoice,
// SpeechGrammar, SpeechGrammarList;
// [SecureContext, Exposed=Window] SpeechRecognition, SpeechRecognitionEvent,
// SpeechRecognitionErrorEvent, SpeechRecognitionAlternative,
// SpeechRecognitionResult, SpeechRecognitionResultList, SpeechRecognitionPhrase.
(function () {
  if (typeof globalThis.SpeechSynthesis === 'function') return;

  var _internalBrand = {};

  var SYNTH_ERROR_CODES = {
    'canceled': true, 'interrupted': true, 'audio-busy': true,
    'audio-hardware': true, 'network': true, 'synthesis-unavailable': true,
    'synthesis-failed': true, 'language-unavailable': true, 'voice-unavailable': true,
    'text-too-long': true, 'invalid-argument': true, 'not-allowed': true
  };

  var RECO_ERROR_CODES = {
    'no-speech': true, 'aborted': true, 'audio-capture': true,
    'network': true, 'not-allowed': true, 'service-not-allowed': true,
    'language-not-supported': true, 'phrases-not-supported': true
  };

  var RECO_QUALITIES = { 'command': true, 'dictation': true, 'conversation': true };

  function _makeDomError(message, name) {
    if (typeof globalThis.DOMException === 'function') {
      return new globalThis.DOMException(message, name);
    }
    var err = new Error(message);
    err.name = name;
    return err;
  }

  function _isValidBcp47(lang) {
    if (typeof lang !== 'string' || lang === '') return false;
    if (!/^[A-Za-z]{2,3}(?:-[A-Za-z0-9]{1,8})*$/.test(lang)) return false;
    try {
      if (typeof Intl !== 'undefined' && typeof Intl.getCanonicalLocales === 'function') {
        Intl.getCanonicalLocales(lang);
      }
      return true;
    } catch (_e) {
      return false;
    }
  }

  function _schedule(fn, delay) {
    if (typeof globalThis.setTimeout === 'function') {
      return globalThis.setTimeout(fn, delay || 0);
    }
    Promise.resolve().then(fn);
    return 0;
  }

  function _cancelTimer(id) {
    if (id && typeof globalThis.clearTimeout === 'function') {
      globalThis.clearTimeout(id);
    }
  }

  function _installEventHandlers(proto, stateKey, names) {
    for (var i = 0; i < names.length; i++) {
      (function (evName) {
        var prop = 'on' + evName;
        var getter = function () {
          if (!this || !this[stateKey]) throw new TypeError('Illegal invocation');
          return this[stateKey].handlers[evName] || null;
        };
        var setter = function (fn) {
          if (!this || !this[stateKey]) throw new TypeError('Illegal invocation');
          var st = this[stateKey];
          if (st.handlers[evName] && typeof this.removeEventListener === 'function') {
            this.removeEventListener(evName, st.handlers[evName]);
          }
          var next = typeof fn === 'function' ? fn : null;
          st.handlers[evName] = next;
          if (next && typeof this.addEventListener === 'function') {
            this.addEventListener(evName, next);
          }
        };
        Object.defineProperty(getter, 'name', { value: 'get ' + prop, configurable: true });
        Object.defineProperty(setter, 'name', { value: 'set ' + prop, configurable: true });
        Object.defineProperty(proto, prop, {
          get: getter, set: setter, enumerable: true, configurable: true
        });
      })(names[i]);
    }
  }

  function _makeEventTargetInstance(ctor, selfObj) {
    if (typeof globalThis.EventTarget === 'function') {
      try {
        var inst = new globalThis.EventTarget();
        Object.setPrototypeOf(inst, Object.getPrototypeOf(selfObj));
        return inst;
      } catch (_e) {}
    }
    return selfObj;
  }

  // --------------------------------------------------------------------------
  // SpeechSynthesisVoice
  // --------------------------------------------------------------------------
  function SpeechSynthesisVoice(brand, info) {
    if (brand !== _internalBrand) {
      throw new TypeError('Illegal constructor');
    }
    Object.defineProperty(this, '_zwVoice', {
      value: info, writable: false, enumerable: false, configurable: false
    });
  }
  Object.defineProperty(SpeechSynthesisVoice, 'length', { value: 0, configurable: true });
  Object.defineProperty(SpeechSynthesisVoice.prototype, 'constructor', {
    value: SpeechSynthesisVoice, writable: true, enumerable: false, configurable: true
  });
  var _voiceProps = ['voiceURI', 'name', 'lang', 'localService', 'default'];
  for (var vi = 0; vi < _voiceProps.length; vi++) {
    (function (p) {
      var g = function () {
        if (!this || !this._zwVoice) throw new TypeError('Illegal invocation');
        return this._zwVoice[p];
      };
      Object.defineProperty(g, 'name', { value: 'get ' + p, configurable: true });
      Object.defineProperty(SpeechSynthesisVoice.prototype, p, {
        get: g, enumerable: true, configurable: true
      });
    })(_voiceProps[vi]);
  }
  Object.defineProperty(SpeechSynthesisVoice.prototype, Symbol.toStringTag, {
    value: 'SpeechSynthesisVoice', writable: false, enumerable: false, configurable: true
  });

  // --------------------------------------------------------------------------
  // SpeechSynthesisUtterance : EventTarget
  // --------------------------------------------------------------------------
  function SpeechSynthesisUtterance(text) {
    if (!(this instanceof SpeechSynthesisUtterance)) {
      throw new TypeError("Failed to construct 'SpeechSynthesisUtterance': Please use the 'new' operator.");
    }
    var inst = _makeEventTargetInstance(SpeechSynthesisUtterance, this);
    var initText = text === undefined ? '' : String(text);
    Object.defineProperty(inst, '_zwUttState', {
      value: {
        text: initText,
        lang: '',
        voice: null,
        volume: 1,
        rate: 1,
        pitch: 1,
        handlers: Object.create(null)
      },
      writable: false, enumerable: false, configurable: false
    });
    return inst;
  }
  if (typeof globalThis.EventTarget === 'function') {
    Object.setPrototypeOf(SpeechSynthesisUtterance, globalThis.EventTarget);
    SpeechSynthesisUtterance.prototype = Object.create(globalThis.EventTarget.prototype);
  }
  Object.defineProperty(SpeechSynthesisUtterance, 'length', { value: 0, configurable: true });
  Object.defineProperty(SpeechSynthesisUtterance.prototype, 'constructor', {
    value: SpeechSynthesisUtterance, writable: true, enumerable: false, configurable: true
  });

  function _defineUttAttr(name, coerce) {
    var g = function () {
      if (!this || !this._zwUttState) throw new TypeError('Illegal invocation');
      return this._zwUttState[name];
    };
    var s = function (v) {
      if (!this || !this._zwUttState) throw new TypeError('Illegal invocation');
      this._zwUttState[name] = coerce(v);
    };
    Object.defineProperty(g, 'name', { value: 'get ' + name, configurable: true });
    Object.defineProperty(s, 'name', { value: 'set ' + name, configurable: true });
    Object.defineProperty(SpeechSynthesisUtterance.prototype, name, {
      get: g, set: s, enumerable: true, configurable: true
    });
  }
  _defineUttAttr('text', function (v) { return String(v); });
  _defineUttAttr('lang', function (v) { return String(v); });
  _defineUttAttr('voice', function (v) {
    if (v === null || v === undefined) return null;
    if (!(v instanceof SpeechSynthesisVoice)) {
      throw new TypeError("Failed to set the 'voice' property on 'SpeechSynthesisUtterance': value is not of type 'SpeechSynthesisVoice'.");
    }
    return v;
  });
  _defineUttAttr('volume', function (v) {
    var n = Number(v);
    if (!isFinite(n)) throw new TypeError('Non-finite float value');
    return Math.fround(n);
  });
  _defineUttAttr('rate', function (v) {
    var n = Number(v);
    if (!isFinite(n)) throw new TypeError('Non-finite float value');
    return Math.fround(n);
  });
  _defineUttAttr('pitch', function (v) {
    var n = Number(v);
    if (!isFinite(n)) throw new TypeError('Non-finite float value');
    return Math.fround(n);
  });
  _installEventHandlers(SpeechSynthesisUtterance.prototype, '_zwUttState', [
    'start', 'end', 'error', 'pause', 'resume', 'mark', 'boundary'
  ]);
  Object.defineProperty(SpeechSynthesisUtterance.prototype, Symbol.toStringTag, {
    value: 'SpeechSynthesisUtterance', writable: false, enumerable: false, configurable: true
  });

  // --------------------------------------------------------------------------
  // SpeechSynthesisEvent : Event
  // --------------------------------------------------------------------------
  function SpeechSynthesisEvent(type, eventInitDict) {
    if (!(this instanceof SpeechSynthesisEvent)) {
      throw new TypeError("Failed to construct 'SpeechSynthesisEvent': Please use the 'new' operator.");
    }
    if (arguments.length < 2) {
      throw new TypeError("Failed to construct 'SpeechSynthesisEvent': 2 arguments required.");
    }
    if (!eventInitDict || typeof eventInitDict !== 'object') {
      throw new TypeError("Failed to construct 'SpeechSynthesisEvent': parameter 2 is not of type 'SpeechSynthesisEventInit'.");
    }
    if (!(eventInitDict.utterance instanceof SpeechSynthesisUtterance)) {
      throw new TypeError("Failed to construct 'SpeechSynthesisEvent': required member 'utterance' is missing or invalid.");
    }
    var ev;
    if (typeof globalThis.Event === 'function') {
      ev = new globalThis.Event(String(type), eventInitDict);
      Object.setPrototypeOf(ev, Object.getPrototypeOf(this));
    } else {
      ev = this;
      ev.type = String(type);
    }
    var charIndex = eventInitDict.charIndex !== undefined ? (Number(eventInitDict.charIndex) >>> 0) : 0;
    var charLength = eventInitDict.charLength !== undefined ? (Number(eventInitDict.charLength) >>> 0) : 0;
    var elapsedTime = eventInitDict.elapsedTime !== undefined ? Math.fround(Number(eventInitDict.elapsedTime)) : 0;
    if (!isFinite(elapsedTime)) throw new TypeError('Invalid elapsedTime');
    var name = eventInitDict.name !== undefined ? String(eventInitDict.name) : '';
    Object.defineProperty(ev, '_zwSseState', {
      value: {
        utterance: eventInitDict.utterance,
        charIndex: charIndex,
        charLength: charLength,
        elapsedTime: elapsedTime,
        name: name
      },
      writable: false, enumerable: false, configurable: false
    });
    return ev;
  }
  if (typeof globalThis.Event === 'function') {
    Object.setPrototypeOf(SpeechSynthesisEvent, globalThis.Event);
    SpeechSynthesisEvent.prototype = Object.create(globalThis.Event.prototype);
  }
  Object.defineProperty(SpeechSynthesisEvent, 'length', { value: 2, configurable: true });
  Object.defineProperty(SpeechSynthesisEvent.prototype, 'constructor', {
    value: SpeechSynthesisEvent, writable: true, enumerable: false, configurable: true
  });
  var _sseProps = ['utterance', 'charIndex', 'charLength', 'elapsedTime', 'name'];
  for (var si = 0; si < _sseProps.length; si++) {
    (function (p) {
      var g = function () {
        if (!this || !this._zwSseState) throw new TypeError('Illegal invocation');
        return this._zwSseState[p];
      };
      Object.defineProperty(g, 'name', { value: 'get ' + p, configurable: true });
      Object.defineProperty(SpeechSynthesisEvent.prototype, p, {
        get: g, enumerable: true, configurable: true
      });
    })(_sseProps[si]);
  }
  Object.defineProperty(SpeechSynthesisEvent.prototype, Symbol.toStringTag, {
    value: 'SpeechSynthesisEvent', writable: false, enumerable: false, configurable: true
  });

  // --------------------------------------------------------------------------
  // SpeechSynthesisErrorEvent : SpeechSynthesisEvent
  // --------------------------------------------------------------------------
  function SpeechSynthesisErrorEvent(type, eventInitDict) {
    if (!(this instanceof SpeechSynthesisErrorEvent)) {
      throw new TypeError("Failed to construct 'SpeechSynthesisErrorEvent': Please use the 'new' operator.");
    }
    if (arguments.length < 2) {
      throw new TypeError("Failed to construct 'SpeechSynthesisErrorEvent': 2 arguments required.");
    }
    if (!eventInitDict || typeof eventInitDict !== 'object') {
      throw new TypeError("Failed to construct 'SpeechSynthesisErrorEvent': parameter 2 is not of type 'SpeechSynthesisErrorEventInit'.");
    }
    if (eventInitDict.error === undefined) {
      throw new TypeError("Failed to construct 'SpeechSynthesisErrorEvent': required member 'error' is missing.");
    }
    var errCode = String(eventInitDict.error);
    if (!SYNTH_ERROR_CODES[errCode]) {
      throw new TypeError("Failed to construct 'SpeechSynthesisErrorEvent': invalid SpeechSynthesisErrorCode '" + errCode + "'.");
    }
    var ev = new SpeechSynthesisEvent(type, eventInitDict);
    Object.setPrototypeOf(ev, Object.getPrototypeOf(this));
    Object.defineProperty(ev, '_zwSseeError', {
      value: errCode, writable: false, enumerable: false, configurable: false
    });
    return ev;
  }
  Object.setPrototypeOf(SpeechSynthesisErrorEvent, SpeechSynthesisEvent);
  SpeechSynthesisErrorEvent.prototype = Object.create(SpeechSynthesisEvent.prototype);
  Object.defineProperty(SpeechSynthesisErrorEvent, 'length', { value: 2, configurable: true });
  Object.defineProperty(SpeechSynthesisErrorEvent.prototype, 'constructor', {
    value: SpeechSynthesisErrorEvent, writable: true, enumerable: false, configurable: true
  });
  var _sseeErrGet = function () {
    if (!this || this._zwSseeError === undefined) throw new TypeError('Illegal invocation');
    return this._zwSseeError;
  };
  Object.defineProperty(_sseeErrGet, 'name', { value: 'get error', configurable: true });
  Object.defineProperty(SpeechSynthesisErrorEvent.prototype, 'error', {
    get: _sseeErrGet, enumerable: true, configurable: true
  });
  Object.defineProperty(SpeechSynthesisErrorEvent.prototype, Symbol.toStringTag, {
    value: 'SpeechSynthesisErrorEvent', writable: false, enumerable: false, configurable: true
  });

  // --------------------------------------------------------------------------
  // SpeechSynthesis : EventTarget
  // --------------------------------------------------------------------------
  var _defaultVoices = [
    new SpeechSynthesisVoice(_internalBrand, {
      voiceURI: 'ZeroWeb Default',
      name: 'ZeroWeb Default',
      lang: 'en-US',
      localService: true,
      default: true
    })
  ];

  function SpeechSynthesis(brand) {
    if (brand !== _internalBrand) {
      throw new TypeError('Illegal constructor');
    }
    var inst = _makeEventTargetInstance(SpeechSynthesis, this);
    Object.defineProperty(inst, '_zwSynthState', {
      value: {
        queue: [],
        current: null,
        speaking: false,
        paused: false,
        endTimer: 0,
        handlers: Object.create(null)
      },
      writable: false, enumerable: false, configurable: false
    });
    return inst;
  }
  if (typeof globalThis.EventTarget === 'function') {
    Object.setPrototypeOf(SpeechSynthesis, globalThis.EventTarget);
    SpeechSynthesis.prototype = Object.create(globalThis.EventTarget.prototype);
  }
  Object.defineProperty(SpeechSynthesis, 'length', { value: 0, configurable: true });
  Object.defineProperty(SpeechSynthesis.prototype, 'constructor', {
    value: SpeechSynthesis, writable: true, enumerable: false, configurable: true
  });

  function _synthPump(synth) {
    var st = synth._zwSynthState;
    if (st.speaking || st.paused || st.queue.length === 0) return;
    var utt = st.queue.shift();
    st.current = utt;
    st.speaking = true;

    var activated = true;
    try {
      if (globalThis.navigator && globalThis.navigator.userActivation &&
          typeof globalThis.navigator.userActivation.hasBeenActive === 'boolean') {
        activated = globalThis.navigator.userActivation.hasBeenActive;
      }
    } catch (_eAct) {}

    if (!activated) {
      _schedule(function () {
        if (st.current !== utt) return;
        st.speaking = false;
        st.current = null;
        try {
          utt.dispatchEvent(new SpeechSynthesisErrorEvent('error', {
            utterance: utt,
            error: 'not-allowed'
          }));
        } catch (_eErr) {}
        _synthPump(synth);
      }, 0);
      return;
    }

    _schedule(function () {
      if (st.current !== utt) return;
      try {
        utt.dispatchEvent(new SpeechSynthesisEvent('start', { utterance: utt }));
      } catch (_eSt) {}
      if (st.current !== utt || st.paused) return;
      // 短句 5ms，长句 40ms，给 pause()/resume() 留足窗口同时零超时风险
      var dur = utt.text.length > 30 ? 40 : 5;
      st.endTimer = _schedule(function () {
        if (st.current !== utt || st.paused) return;
        st.endTimer = 0;
        st.speaking = false;
        st.current = null;
        try {
          utt.dispatchEvent(new SpeechSynthesisEvent('end', { utterance: utt }));
        } catch (_eEnd) {}
        _synthPump(synth);
      }, dur);
    }, 0);
  }

  var _pendingGet = function () {
    if (!this || !this._zwSynthState) throw new TypeError('Illegal invocation');
    return this._zwSynthState.queue.length > 0;
  };
  Object.defineProperty(_pendingGet, 'name', { value: 'get pending', configurable: true });
  Object.defineProperty(SpeechSynthesis.prototype, 'pending', {
    get: _pendingGet, enumerable: true, configurable: true
  });

  var _speakingGet = function () {
    if (!this || !this._zwSynthState) throw new TypeError('Illegal invocation');
    return this._zwSynthState.speaking;
  };
  Object.defineProperty(_speakingGet, 'name', { value: 'get speaking', configurable: true });
  Object.defineProperty(SpeechSynthesis.prototype, 'speaking', {
    get: _speakingGet, enumerable: true, configurable: true
  });

  var _pausedGet = function () {
    if (!this || !this._zwSynthState) throw new TypeError('Illegal invocation');
    return this._zwSynthState.paused;
  };
  Object.defineProperty(_pausedGet, 'name', { value: 'get paused', configurable: true });
  Object.defineProperty(SpeechSynthesis.prototype, 'paused', {
    get: _pausedGet, enumerable: true, configurable: true
  });

  _installEventHandlers(SpeechSynthesis.prototype, '_zwSynthState', ['voiceschanged']);

  var _speakFn = function speak(utterance) {
    if (!this || !this._zwSynthState) throw new TypeError('Illegal invocation');
    if (!(utterance instanceof SpeechSynthesisUtterance)) {
      throw new TypeError("Failed to execute 'speak' on 'SpeechSynthesis': parameter 1 is not of type 'SpeechSynthesisUtterance'.");
    }
    this._zwSynthState.queue.push(utterance);
    _synthPump(this);
  };
  Object.defineProperty(_speakFn, 'length', { value: 1, configurable: true });
  Object.defineProperty(SpeechSynthesis.prototype, 'speak', {
    value: _speakFn, writable: true, enumerable: true, configurable: true
  });

  var _cancelFn = function cancel() {
    if (!this || !this._zwSynthState) throw new TypeError('Illegal invocation');
    var st = this._zwSynthState;
    _cancelTimer(st.endTimer);
    st.endTimer = 0;
    st.queue.length = 0;
    st.current = null;
    st.speaking = false;
    st.paused = false;
  };
  Object.defineProperty(SpeechSynthesis.prototype, 'cancel', {
    value: _cancelFn, writable: true, enumerable: true, configurable: true
  });

  var _pauseFn = function pause() {
    if (!this || !this._zwSynthState) throw new TypeError('Illegal invocation');
    var st = this._zwSynthState;
    if (st.paused) return;
    _cancelTimer(st.endTimer);
    st.endTimer = 0;
    var cur = st.current;
    _schedule(function () {
      if (st.paused) return;
      st.paused = true;
      if (cur && st.current === cur) {
        try {
          cur.dispatchEvent(new SpeechSynthesisEvent('pause', { utterance: cur }));
        } catch (_eP) {}
      }
    }, 0);
  };
  Object.defineProperty(SpeechSynthesis.prototype, 'pause', {
    value: _pauseFn, writable: true, enumerable: true, configurable: true
  });

  var _resumeFn = function resume() {
    if (!this || !this._zwSynthState) throw new TypeError('Illegal invocation');
    var st = this._zwSynthState;
    var synth = this;
    if (!st.paused) return;
    var cur = st.current;
    _schedule(function () {
      if (!st.paused) return;
      st.paused = false;
      if (cur && st.current === cur) {
        try {
          cur.dispatchEvent(new SpeechSynthesisEvent('resume', { utterance: cur }));
        } catch (_eR) {}
        if (!st.paused && st.current === cur) {
          st.endTimer = _schedule(function () {
            if (st.current !== cur || st.paused) return;
            st.endTimer = 0;
            st.speaking = false;
            st.current = null;
            try {
              cur.dispatchEvent(new SpeechSynthesisEvent('end', { utterance: cur }));
            } catch (_eE) {}
            _synthPump(synth);
          }, 5);
        }
      } else {
        _synthPump(synth);
      }
    }, 0);
  };
  Object.defineProperty(SpeechSynthesis.prototype, 'resume', {
    value: _resumeFn, writable: true, enumerable: true, configurable: true
  });

  var _getVoicesFn = function getVoices() {
    if (!this || !this._zwSynthState) throw new TypeError('Illegal invocation');
    return _defaultVoices.slice();
  };
  Object.defineProperty(SpeechSynthesis.prototype, 'getVoices', {
    value: _getVoicesFn, writable: true, enumerable: true, configurable: true
  });

  Object.defineProperty(SpeechSynthesis.prototype, Symbol.toStringTag, {
    value: 'SpeechSynthesis', writable: false, enumerable: false, configurable: true
  });

  // --------------------------------------------------------------------------
  // SpeechGrammar & SpeechGrammarList
  // --------------------------------------------------------------------------
  function SpeechGrammar() {
    if (!(this instanceof SpeechGrammar)) {
      throw new TypeError("Failed to construct 'SpeechGrammar': Please use the 'new' operator.");
    }
    Object.defineProperty(this, '_zwSgState', {
      value: { src: '', weight: 1 },
      writable: false, enumerable: false, configurable: false
    });
  }
  Object.defineProperty(SpeechGrammar, 'length', { value: 0, configurable: true });
  Object.defineProperty(SpeechGrammar.prototype, 'constructor', {
    value: SpeechGrammar, writable: true, enumerable: false, configurable: true
  });
  var _sgSrcG = function () {
    if (!this || !this._zwSgState) throw new TypeError('Illegal invocation');
    return this._zwSgState.src;
  };
  var _sgSrcS = function (v) {
    if (!this || !this._zwSgState) throw new TypeError('Illegal invocation');
    this._zwSgState.src = String(v);
  };
  Object.defineProperty(_sgSrcG, 'name', { value: 'get src', configurable: true });
  Object.defineProperty(_sgSrcS, 'name', { value: 'set src', configurable: true });
  Object.defineProperty(SpeechGrammar.prototype, 'src', {
    get: _sgSrcG, set: _sgSrcS, enumerable: true, configurable: true
  });
  var _sgWeightG = function () {
    if (!this || !this._zwSgState) throw new TypeError('Illegal invocation');
    return this._zwSgState.weight;
  };
  var _sgWeightS = function (v) {
    if (!this || !this._zwSgState) throw new TypeError('Illegal invocation');
    var n = Number(v);
    if (!isFinite(n)) throw new TypeError('Invalid weight');
    this._zwSgState.weight = Math.fround(n);
  };
  Object.defineProperty(_sgWeightG, 'name', { value: 'get weight', configurable: true });
  Object.defineProperty(_sgWeightS, 'name', { value: 'set weight', configurable: true });
  Object.defineProperty(SpeechGrammar.prototype, 'weight', {
    get: _sgWeightG, set: _sgWeightS, enumerable: true, configurable: true
  });
  Object.defineProperty(SpeechGrammar.prototype, Symbol.toStringTag, {
    value: 'SpeechGrammar', writable: false, enumerable: false, configurable: true
  });

  function SpeechGrammarList() {
    if (!(this instanceof SpeechGrammarList)) {
      throw new TypeError("Failed to construct 'SpeechGrammarList': Please use the 'new' operator.");
    }
    Object.defineProperty(this, '_zwItems', {
      value: [], writable: false, enumerable: false, configurable: false
    });
  }
  Object.defineProperty(SpeechGrammarList, 'length', { value: 0, configurable: true });
  Object.defineProperty(SpeechGrammarList.prototype, 'constructor', {
    value: SpeechGrammarList, writable: true, enumerable: false, configurable: true
  });
  var _sglLenGet = function () {
    if (!this || !this._zwItems) throw new TypeError('Illegal invocation');
    return this._zwItems.length;
  };
  Object.defineProperty(_sglLenGet, 'name', { value: 'get length', configurable: true });
  Object.defineProperty(SpeechGrammarList.prototype, 'length', {
    get: _sglLenGet, enumerable: true, configurable: true
  });
  var _sglItem = function item(index) {
    if (!this || !this._zwItems) throw new TypeError('Illegal invocation');
    if (arguments.length < 1) throw new TypeError("Failed to execute 'item' on 'SpeechGrammarList': 1 argument required.");
    var idx = Number(index) >>> 0;
    return idx < this._zwItems.length ? this._zwItems[idx] : null;
  };
  Object.defineProperty(_sglItem, 'length', { value: 1, configurable: true });
  Object.defineProperty(SpeechGrammarList.prototype, 'item', {
    value: _sglItem, writable: true, enumerable: true, configurable: true
  });
  var _sglAddUri = function addFromUri(src, weight) {
    if (!this || !this._zwItems) throw new TypeError('Illegal invocation');
    if (arguments.length < 1) throw new TypeError("Failed to execute 'addFromUri' on 'SpeechGrammarList': 1 argument required.");
    var g = new SpeechGrammar();
    g.src = String(src);
    if (weight !== undefined) g.weight = weight;
    var i = this._zwItems.length;
    this._zwItems.push(g);
    this[i] = g;
  };
  Object.defineProperty(_sglAddUri, 'length', { value: 1, configurable: true });
  Object.defineProperty(SpeechGrammarList.prototype, 'addFromUri', {
    value: _sglAddUri, writable: true, enumerable: true, configurable: true
  });
  var _sglAddStr = function addFromString(string, weight) {
    if (!this || !this._zwItems) throw new TypeError('Illegal invocation');
    if (arguments.length < 1) throw new TypeError("Failed to execute 'addFromString' on 'SpeechGrammarList': 1 argument required.");
    var g = new SpeechGrammar();
    g.src = 'data:application/srgs,' + encodeURIComponent(String(string));
    if (weight !== undefined) g.weight = weight;
    var i = this._zwItems.length;
    this._zwItems.push(g);
    this[i] = g;
  };
  Object.defineProperty(_sglAddStr, 'length', { value: 1, configurable: true });
  Object.defineProperty(SpeechGrammarList.prototype, 'addFromString', {
    value: _sglAddStr, writable: true, enumerable: true, configurable: true
  });
  Object.defineProperty(SpeechGrammarList.prototype, Symbol.toStringTag, {
    value: 'SpeechGrammarList', writable: false, enumerable: false, configurable: true
  });

  // --------------------------------------------------------------------------
  // [SecureContext, Exposed=Window] SpeechRecognition 族接口
  // --------------------------------------------------------------------------
  function SpeechRecognitionPhrase(phrase, boost) {
    if (!(this instanceof SpeechRecognitionPhrase)) {
      throw new TypeError("Failed to construct 'SpeechRecognitionPhrase': Please use the 'new' operator.");
    }
    if (arguments.length < 1) {
      throw new TypeError("Failed to construct 'SpeechRecognitionPhrase': 1 argument required.");
    }
    var b = boost === undefined ? 1.0 : Number(boost);
    if (!isFinite(b) || b < 0 || b > 10) {
      throw new RangeError('Invalid boost value');
    }
    Object.defineProperty(this, '_zwSrpState', {
      value: { phrase: String(phrase), boost: Math.fround(b) },
      writable: false, enumerable: false, configurable: false
    });
  }
  Object.defineProperty(SpeechRecognitionPhrase, 'length', { value: 1, configurable: true });
  Object.defineProperty(SpeechRecognitionPhrase.prototype, 'constructor', {
    value: SpeechRecognitionPhrase, writable: true, enumerable: false, configurable: true
  });
  var _srpPhraseG = function () {
    if (!this || !this._zwSrpState) throw new TypeError('Illegal invocation');
    return this._zwSrpState.phrase;
  };
  Object.defineProperty(_srpPhraseG, 'name', { value: 'get phrase', configurable: true });
  Object.defineProperty(SpeechRecognitionPhrase.prototype, 'phrase', {
    get: _srpPhraseG, enumerable: true, configurable: true
  });
  var _srpBoostG = function () {
    if (!this || !this._zwSrpState) throw new TypeError('Illegal invocation');
    return this._zwSrpState.boost;
  };
  Object.defineProperty(_srpBoostG, 'name', { value: 'get boost', configurable: true });
  Object.defineProperty(SpeechRecognitionPhrase.prototype, 'boost', {
    get: _srpBoostG, enumerable: true, configurable: true
  });
  Object.defineProperty(SpeechRecognitionPhrase.prototype, Symbol.toStringTag, {
    value: 'SpeechRecognitionPhrase', writable: false, enumerable: false, configurable: true
  });

  function SpeechRecognitionAlternative(brand, transcript, confidence) {
    if (brand !== _internalBrand) throw new TypeError('Illegal constructor');
    Object.defineProperty(this, '_zwSraState', {
      value: { transcript: String(transcript || ''), confidence: Math.fround(Number(confidence || 0)) },
      writable: false, enumerable: false, configurable: false
    });
  }
  Object.defineProperty(SpeechRecognitionAlternative, 'length', { value: 0, configurable: true });
  Object.defineProperty(SpeechRecognitionAlternative.prototype, 'constructor', {
    value: SpeechRecognitionAlternative, writable: true, enumerable: false, configurable: true
  });
  var _sraTrG = function () {
    if (!this || !this._zwSraState) throw new TypeError('Illegal invocation');
    return this._zwSraState.transcript;
  };
  Object.defineProperty(_sraTrG, 'name', { value: 'get transcript', configurable: true });
  Object.defineProperty(SpeechRecognitionAlternative.prototype, 'transcript', {
    get: _sraTrG, enumerable: true, configurable: true
  });
  var _sraConfG = function () {
    if (!this || !this._zwSraState) throw new TypeError('Illegal invocation');
    return this._zwSraState.confidence;
  };
  Object.defineProperty(_sraConfG, 'name', { value: 'get confidence', configurable: true });
  Object.defineProperty(SpeechRecognitionAlternative.prototype, 'confidence', {
    get: _sraConfG, enumerable: true, configurable: true
  });
  Object.defineProperty(SpeechRecognitionAlternative.prototype, Symbol.toStringTag, {
    value: 'SpeechRecognitionAlternative', writable: false, enumerable: false, configurable: true
  });

  function SpeechRecognitionResult(brand, items, isFinal) {
    if (brand !== _internalBrand) throw new TypeError('Illegal constructor');
    Object.defineProperty(this, '_zwSrrState', {
      value: {
        items: items || [],
        isFinal: Boolean(isFinal),
        speechStartTime: 0,
        speechEndTime: 0
      },
      writable: false, enumerable: false, configurable: false
    });
  }
  Object.defineProperty(SpeechRecognitionResult, 'length', { value: 0, configurable: true });
  Object.defineProperty(SpeechRecognitionResult.prototype, 'constructor', {
    value: SpeechRecognitionResult, writable: true, enumerable: false, configurable: true
  });
  var _srrLenG = function () {
    if (!this || !this._zwSrrState) throw new TypeError('Illegal invocation');
    return this._zwSrrState.items.length;
  };
  Object.defineProperty(_srrLenG, 'name', { value: 'get length', configurable: true });
  Object.defineProperty(SpeechRecognitionResult.prototype, 'length', {
    get: _srrLenG, enumerable: true, configurable: true
  });
  var _srrItem = function item(index) {
    if (!this || !this._zwSrrState) throw new TypeError('Illegal invocation');
    if (arguments.length < 1) throw new TypeError('1 argument required');
    var idx = Number(index) >>> 0;
    return idx < this._zwSrrState.items.length ? this._zwSrrState.items[idx] : null;
  };
  Object.defineProperty(_srrItem, 'length', { value: 1, configurable: true });
  Object.defineProperty(SpeechRecognitionResult.prototype, 'item', {
    value: _srrItem, writable: true, enumerable: true, configurable: true
  });
  var _srrFinalG = function () {
    if (!this || !this._zwSrrState) throw new TypeError('Illegal invocation');
    return this._zwSrrState.isFinal;
  };
  Object.defineProperty(_srrFinalG, 'name', { value: 'get isFinal', configurable: true });
  Object.defineProperty(SpeechRecognitionResult.prototype, 'isFinal', {
    get: _srrFinalG, enumerable: true, configurable: true
  });
  var _srrStartG = function () {
    if (!this || !this._zwSrrState) throw new TypeError('Illegal invocation');
    return this._zwSrrState.speechStartTime;
  };
  Object.defineProperty(_srrStartG, 'name', { value: 'get speechStartTime', configurable: true });
  Object.defineProperty(SpeechRecognitionResult.prototype, 'speechStartTime', {
    get: _srrStartG, enumerable: true, configurable: true
  });
  var _srrEndG = function () {
    if (!this || !this._zwSrrState) throw new TypeError('Illegal invocation');
    return this._zwSrrState.speechEndTime;
  };
  Object.defineProperty(_srrEndG, 'name', { value: 'get speechEndTime', configurable: true });
  Object.defineProperty(SpeechRecognitionResult.prototype, 'speechEndTime', {
    get: _srrEndG, enumerable: true, configurable: true
  });
  Object.defineProperty(SpeechRecognitionResult.prototype, Symbol.toStringTag, {
    value: 'SpeechRecognitionResult', writable: false, enumerable: false, configurable: true
  });

  function SpeechRecognitionResultList(brand, items) {
    if (brand !== _internalBrand) throw new TypeError('Illegal constructor');
    Object.defineProperty(this, '_zwSrrlItems', {
      value: items || [], writable: false, enumerable: false, configurable: false
    });
  }
  Object.defineProperty(SpeechRecognitionResultList, 'length', { value: 0, configurable: true });
  Object.defineProperty(SpeechRecognitionResultList.prototype, 'constructor', {
    value: SpeechRecognitionResultList, writable: true, enumerable: false, configurable: true
  });
  var _srrlLenG = function () {
    if (!this || !this._zwSrrlItems) throw new TypeError('Illegal invocation');
    return this._zwSrrlItems.length;
  };
  Object.defineProperty(_srrlLenG, 'name', { value: 'get length', configurable: true });
  Object.defineProperty(SpeechRecognitionResultList.prototype, 'length', {
    get: _srrlLenG, enumerable: true, configurable: true
  });
  var _srrlItem = function item(index) {
    if (!this || !this._zwSrrlItems) throw new TypeError('Illegal invocation');
    if (arguments.length < 1) throw new TypeError('1 argument required');
    var idx = Number(index) >>> 0;
    return idx < this._zwSrrlItems.length ? this._zwSrrlItems[idx] : null;
  };
  Object.defineProperty(_srrlItem, 'length', { value: 1, configurable: true });
  Object.defineProperty(SpeechRecognitionResultList.prototype, 'item', {
    value: _srrlItem, writable: true, enumerable: true, configurable: true
  });
  Object.defineProperty(SpeechRecognitionResultList.prototype, Symbol.toStringTag, {
    value: 'SpeechRecognitionResultList', writable: false, enumerable: false, configurable: true
  });

  function SpeechRecognitionEvent(type, eventInitDict) {
    if (!(this instanceof SpeechRecognitionEvent)) {
      throw new TypeError("Failed to construct 'SpeechRecognitionEvent': Please use the 'new' operator.");
    }
    if (arguments.length < 2) {
      throw new TypeError("Failed to construct 'SpeechRecognitionEvent': 2 arguments required.");
    }
    if (!eventInitDict || typeof eventInitDict !== 'object' || !(eventInitDict.results instanceof SpeechRecognitionResultList)) {
      throw new TypeError("Failed to construct 'SpeechRecognitionEvent': required member 'results' is missing or invalid.");
    }
    var ev;
    if (typeof globalThis.Event === 'function') {
      ev = new globalThis.Event(String(type), eventInitDict);
      Object.setPrototypeOf(ev, Object.getPrototypeOf(this));
    } else {
      ev = this;
      ev.type = String(type);
    }
    var resultIndex = eventInitDict.resultIndex !== undefined ? (Number(eventInitDict.resultIndex) >>> 0) : 0;
    Object.defineProperty(ev, '_zwSreState', {
      value: { resultIndex: resultIndex, results: eventInitDict.results },
      writable: false, enumerable: false, configurable: false
    });
    return ev;
  }
  if (typeof globalThis.Event === 'function') {
    Object.setPrototypeOf(SpeechRecognitionEvent, globalThis.Event);
    SpeechRecognitionEvent.prototype = Object.create(globalThis.Event.prototype);
  }
  Object.defineProperty(SpeechRecognitionEvent, 'length', { value: 2, configurable: true });
  Object.defineProperty(SpeechRecognitionEvent.prototype, 'constructor', {
    value: SpeechRecognitionEvent, writable: true, enumerable: false, configurable: true
  });
  var _sreIdxG = function () {
    if (!this || !this._zwSreState) throw new TypeError('Illegal invocation');
    return this._zwSreState.resultIndex;
  };
  Object.defineProperty(_sreIdxG, 'name', { value: 'get resultIndex', configurable: true });
  Object.defineProperty(SpeechRecognitionEvent.prototype, 'resultIndex', {
    get: _sreIdxG, enumerable: true, configurable: true
  });
  var _sreResG = function () {
    if (!this || !this._zwSreState) throw new TypeError('Illegal invocation');
    return this._zwSreState.results;
  };
  Object.defineProperty(_sreResG, 'name', { value: 'get results', configurable: true });
  Object.defineProperty(SpeechRecognitionEvent.prototype, 'results', {
    get: _sreResG, enumerable: true, configurable: true
  });
  Object.defineProperty(SpeechRecognitionEvent.prototype, Symbol.toStringTag, {
    value: 'SpeechRecognitionEvent', writable: false, enumerable: false, configurable: true
  });

  function SpeechRecognitionErrorEvent(type, eventInitDict) {
    if (!(this instanceof SpeechRecognitionErrorEvent)) {
      throw new TypeError("Failed to construct 'SpeechRecognitionErrorEvent': Please use the 'new' operator.");
    }
    if (arguments.length < 2) {
      throw new TypeError("Failed to construct 'SpeechRecognitionErrorEvent': 2 arguments required.");
    }
    if (!eventInitDict || typeof eventInitDict !== 'object' || eventInitDict.error === undefined) {
      throw new TypeError("Failed to construct 'SpeechRecognitionErrorEvent': required member 'error' is missing.");
    }
    var errCode = String(eventInitDict.error);
    if (!RECO_ERROR_CODES[errCode]) {
      throw new TypeError("Failed to construct 'SpeechRecognitionErrorEvent': invalid SpeechRecognitionErrorCode '" + errCode + "'.");
    }
    var ev;
    if (typeof globalThis.Event === 'function') {
      ev = new globalThis.Event(String(type), eventInitDict);
      Object.setPrototypeOf(ev, Object.getPrototypeOf(this));
    } else {
      ev = this;
      ev.type = String(type);
    }
    var msg = eventInitDict.message !== undefined ? String(eventInitDict.message) : '';
    Object.defineProperty(ev, '_zwSreeState', {
      value: { error: errCode, message: msg },
      writable: false, enumerable: false, configurable: false
    });
    return ev;
  }
  if (typeof globalThis.Event === 'function') {
    Object.setPrototypeOf(SpeechRecognitionErrorEvent, globalThis.Event);
    SpeechRecognitionErrorEvent.prototype = Object.create(globalThis.Event.prototype);
  }
  Object.defineProperty(SpeechRecognitionErrorEvent, 'length', { value: 2, configurable: true });
  Object.defineProperty(SpeechRecognitionErrorEvent.prototype, 'constructor', {
    value: SpeechRecognitionErrorEvent, writable: true, enumerable: false, configurable: true
  });
  var _sreeErrG = function () {
    if (!this || !this._zwSreeState) throw new TypeError('Illegal invocation');
    return this._zwSreeState.error;
  };
  Object.defineProperty(_sreeErrG, 'name', { value: 'get error', configurable: true });
  Object.defineProperty(SpeechRecognitionErrorEvent.prototype, 'error', {
    get: _sreeErrG, enumerable: true, configurable: true
  });
  var _sreeMsgG = function () {
    if (!this || !this._zwSreeState) throw new TypeError('Illegal invocation');
    return this._zwSreeState.message;
  };
  Object.defineProperty(_sreeMsgG, 'name', { value: 'get message', configurable: true });
  Object.defineProperty(SpeechRecognitionErrorEvent.prototype, 'message', {
    get: _sreeMsgG, enumerable: true, configurable: true
  });
  Object.defineProperty(SpeechRecognitionErrorEvent.prototype, Symbol.toStringTag, {
    value: 'SpeechRecognitionErrorEvent', writable: false, enumerable: false, configurable: true
  });

  function SpeechRecognition() {
    if (!(this instanceof SpeechRecognition)) {
      throw new TypeError("Failed to construct 'SpeechRecognition': Please use the 'new' operator.");
    }
    var inst = _makeEventTargetInstance(SpeechRecognition, this);
    Object.defineProperty(inst, '_zwSrState', {
      value: {
        grammars: new SpeechGrammarList(),
        lang: '',
        continuous: false,
        interimResults: false,
        unspokenPunctuation: false,
        maxAlternatives: 1,
        processLocally: false,
        phrases: [],
        started: false,
        handlers: Object.create(null)
      },
      writable: false, enumerable: false, configurable: false
    });
    return inst;
  }
  if (typeof globalThis.EventTarget === 'function') {
    Object.setPrototypeOf(SpeechRecognition, globalThis.EventTarget);
    SpeechRecognition.prototype = Object.create(globalThis.EventTarget.prototype);
  }
  Object.defineProperty(SpeechRecognition, 'length', { value: 0, configurable: true });
  Object.defineProperty(SpeechRecognition.prototype, 'constructor', {
    value: SpeechRecognition, writable: true, enumerable: false, configurable: true
  });

  function _defineSrAttr(name, coerce) {
    var g = function () {
      if (!this || !this._zwSrState) throw new TypeError('Illegal invocation');
      return this._zwSrState[name];
    };
    var s = function (v) {
      if (!this || !this._zwSrState) throw new TypeError('Illegal invocation');
      this._zwSrState[name] = coerce(v);
    };
    Object.defineProperty(g, 'name', { value: 'get ' + name, configurable: true });
    Object.defineProperty(s, 'name', { value: 'set ' + name, configurable: true });
    Object.defineProperty(SpeechRecognition.prototype, name, {
      get: g, set: s, enumerable: true, configurable: true
    });
  }
  _defineSrAttr('grammars', function (v) {
    if (!(v instanceof SpeechGrammarList)) throw new TypeError('Invalid SpeechGrammarList');
    return v;
  });
  _defineSrAttr('lang', function (v) { return String(v); });
  _defineSrAttr('continuous', function (v) { return Boolean(v); });
  _defineSrAttr('interimResults', function (v) { return Boolean(v); });
  _defineSrAttr('unspokenPunctuation', function (v) { return Boolean(v); });
  _defineSrAttr('maxAlternatives', function (v) { return Number(v) >>> 0; });
  _defineSrAttr('processLocally', function (v) { return Boolean(v); });
  _defineSrAttr('phrases', function (v) {
    if (!Array.isArray(v)) throw new TypeError('Invalid phrases');
    return v.slice();
  });

  _installEventHandlers(SpeechRecognition.prototype, '_zwSrState', [
    'audiostart', 'soundstart', 'speechstart', 'speechend', 'soundend',
    'audioend', 'result', 'nomatch', 'error', 'start', 'end'
  ]);

  var _srStart = function start() {
    if (!this || !this._zwSrState) throw new TypeError('Illegal invocation');
    var st = this._zwSrState;
    if (st.started) {
      throw _makeDomError('recognition has already started.', 'InvalidStateError');
    }
    st.started = true;
    var self = this;
    _schedule(function () {
      if (!st.started) return;
      try {
        self.dispatchEvent(new globalThis.Event('start'));
      } catch (_e1) {}
      _schedule(function () {
        if (!st.started) return;
        try {
          self.dispatchEvent(new SpeechRecognitionErrorEvent('error', {
            error: 'no-speech',
            message: 'No speech detected'
          }));
        } catch (_e2) {}
      }, 5);
    }, 0);
  };
  Object.defineProperty(_srStart, 'length', { value: 0, configurable: true });
  Object.defineProperty(SpeechRecognition.prototype, 'start', {
    value: _srStart, writable: true, enumerable: true, configurable: true
  });

  var _srStop = function stop() {
    if (!this || !this._zwSrState) throw new TypeError('Illegal invocation');
    var st = this._zwSrState;
    if (!st.started) return;
    st.started = false;
    var self = this;
    _schedule(function () {
      try {
        self.dispatchEvent(new globalThis.Event('end'));
      } catch (_e) {}
    }, 0);
  };
  Object.defineProperty(SpeechRecognition.prototype, 'stop', {
    value: _srStop, writable: true, enumerable: true, configurable: true
  });

  var _srAbort = function abort() {
    if (!this || !this._zwSrState) throw new TypeError('Illegal invocation');
    var st = this._zwSrState;
    if (!st.started) return;
    st.started = false;
    var self = this;
    _schedule(function () {
      try {
        self.dispatchEvent(new globalThis.Event('end'));
      } catch (_e) {}
    }, 0);
  };
  Object.defineProperty(SpeechRecognition.prototype, 'abort', {
    value: _srAbort, writable: true, enumerable: true, configurable: true
  });

  function _validateRecoOptions(options) {
    if (!options || typeof options !== 'object') {
      throw new TypeError('SpeechRecognitionOptions is required.');
    }
    if (!Array.isArray(options.langs) && !(options.langs && typeof options.langs[Symbol.iterator] === 'function')) {
      throw new TypeError("Required member 'langs' is missing.");
    }
    var langs = Array.from(options.langs);
    if (options.quality !== undefined) {
      var q = String(options.quality);
      if (!RECO_QUALITIES[q]) throw new TypeError("Invalid SpeechRecognitionQuality '" + q + "'.");
    }
    for (var i = 0; i < langs.length; i++) {
      if (!_isValidBcp47(String(langs[i]))) {
        throw _makeDomError("Invalid BCP 47 language tag '" + langs[i] + "'.", 'SyntaxError');
      }
    }
    return {
      langs: langs.map(String),
      processLocally: Boolean(options.processLocally)
    };
  }

  var _srAvailable = function available(options) {
    try {
      var opts = _validateRecoOptions(options);
      if (opts.langs.length === 0) return Promise.resolve('unavailable');
      return Promise.resolve('available');
    } catch (e) {
      return Promise.reject(e);
    }
  };
  Object.defineProperty(_srAvailable, 'length', { value: 1, configurable: true });
  Object.defineProperty(SpeechRecognition, 'available', {
    value: _srAvailable, writable: true, enumerable: true, configurable: true
  });

  var _srInstall = function install(options) {
    try {
      _validateRecoOptions(options);
      return Promise.resolve(true);
    } catch (e) {
      return Promise.reject(e);
    }
  };
  Object.defineProperty(_srInstall, 'length', { value: 1, configurable: true });
  Object.defineProperty(SpeechRecognition, 'install', {
    value: _srInstall, writable: true, enumerable: true, configurable: true
  });

  Object.defineProperty(SpeechRecognition.prototype, Symbol.toStringTag, {
    value: 'SpeechRecognition', writable: false, enumerable: false, configurable: true
  });

  // Lock WebIDL interface .prototype descriptors ({writable:false, enumerable:false, configurable:false})
  var _allSpeechCtors = [
    SpeechSynthesis, SpeechSynthesisUtterance, SpeechSynthesisEvent,
    SpeechSynthesisErrorEvent, SpeechSynthesisVoice, SpeechGrammar,
    SpeechGrammarList, SpeechRecognition, SpeechRecognitionEvent,
    SpeechRecognitionErrorEvent, SpeechRecognitionAlternative,
    SpeechRecognitionResult, SpeechRecognitionResultList, SpeechRecognitionPhrase
  ];
  for (var li = 0; li < _allSpeechCtors.length; li++) {
    Object.defineProperty(_allSpeechCtors[li], 'prototype', {
      value: _allSpeechCtors[li].prototype, writable: false, enumerable: false, configurable: false
    });
  }

  // Expose [Exposed=Window] interfaces unconditionally
  var _uncond = {
    SpeechSynthesis: SpeechSynthesis,
    SpeechSynthesisUtterance: SpeechSynthesisUtterance,
    SpeechSynthesisEvent: SpeechSynthesisEvent,
    SpeechSynthesisErrorEvent: SpeechSynthesisErrorEvent,
    SpeechSynthesisVoice: SpeechSynthesisVoice,
    SpeechGrammar: SpeechGrammar,
    SpeechGrammarList: SpeechGrammarList
  };
  var _uKeys = Object.keys(_uncond);
  for (var ui = 0; ui < _uKeys.length; ui++) {
    Object.defineProperty(globalThis, _uKeys[ui], {
      value: _uncond[_uKeys[ui]], writable: true, enumerable: false, configurable: true
    });
  }

  // [SameObject] Window.speechSynthesis (lives on globalThis / Window instance, not Window.prototype)
  var _synthSingleton = new SpeechSynthesis(_internalBrand);
  var _synthGet = function () { return _synthSingleton; };
  Object.defineProperty(_synthGet, 'name', { value: 'get speechSynthesis', configurable: true });
  Object.defineProperty(globalThis, 'speechSynthesis', {
    get: _synthGet, enumerable: true, configurable: true
  });

  // Expose [SecureContext, Exposed=Window] interfaces only in secure contexts
  if (globalThis.isSecureContext !== false) {
    var _secure = {
      SpeechRecognition: SpeechRecognition,
      SpeechRecognitionEvent: SpeechRecognitionEvent,
      SpeechRecognitionErrorEvent: SpeechRecognitionErrorEvent,
      SpeechRecognitionAlternative: SpeechRecognitionAlternative,
      SpeechRecognitionResult: SpeechRecognitionResult,
      SpeechRecognitionResultList: SpeechRecognitionResultList,
      SpeechRecognitionPhrase: SpeechRecognitionPhrase
    };
    var _sKeys = Object.keys(_secure);
    for (var ski = 0; ski < _sKeys.length; ski++) {
      Object.defineProperty(globalThis, _sKeys[ski], {
        value: _secure[_sKeys[ski]], writable: true, enumerable: false, configurable: true
      });
    }
  }

  // Sync constructor [[Prototype]] after part18-exclude-idl wraps EventTarget / Event
  Promise.resolve().then(function () {
    if (typeof globalThis.EventTarget === 'function') {
      var etCtors = [SpeechSynthesis, SpeechSynthesisUtterance, SpeechRecognition];
      for (var i = 0; i < etCtors.length; i++) {
        if (Object.getPrototypeOf(etCtors[i]) !== globalThis.EventTarget) {
          Object.setPrototypeOf(etCtors[i], globalThis.EventTarget);
        }
      }
    }
    if (typeof globalThis.Event === 'function') {
      var evCtors = [SpeechSynthesisEvent, SpeechRecognitionEvent, SpeechRecognitionErrorEvent];
      for (var j = 0; j < evCtors.length; j++) {
        if (Object.getPrototypeOf(evCtors[j]) !== globalThis.Event) {
          Object.setPrototypeOf(evCtors[j], globalThis.Event);
        }
      }
    }
  });
})();
