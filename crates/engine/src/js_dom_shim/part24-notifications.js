// ============================================================================
// part24-notifications.js — WHATWG Notifications API Standard
// https://notifications.spec.whatwg.org/
// ============================================================================
// [Exposed=(Window,Worker)] Notification : EventTarget
// 自包含 IIFE（同 part23-scheduler 先例），挂在 js_dom_bridge 链尾，并在 part05.js
// 镜像到 DedicatedWorker（Worker 侧移除 [Exposed=Window] 的 requestPermission）。
(function () {
  if (typeof globalThis.Notification === 'function') return;

  var VALID_DIRS = { 'auto': true, 'ltr': true, 'rtl': true };
  var MAX_ACTIONS = 2;
  var _openByTag = Object.create(null);

  // BCP 47 校验（https://notifications.spec.whatwg.org/#dom-notification-lang）：
  // 空串合法；否则要求主语言子标签为 2-3 位 ASCII 字母（排除 Latn-de/cocoa-1-bar 等
  // 4-8 字母无效主标签）、不含非法扩展单字符、且经 Intl.getCanonicalLocales 校验。
  function _isValidBcp47(lang) {
    if (lang === '') return true;
    if (typeof lang !== 'string') return false;
    if (!/^[A-Za-z]{2,3}(?:-[A-Za-z0-9]{1,8})*$/.test(lang)) return false;
    var parts = lang.split('-');
    // 禁止重复子标签在 privateuse 前或孤立单字符（除 x 私有前缀后至少跟 1 段）
    for (var i = 1; i < parts.length; i++) {
      var p = parts[i].toLowerCase();
      if (p.length === 1) {
        if (p !== 'x' && p !== 'u' && p !== 't') return false;
        if (i + 1 >= parts.length) return false;
        if (p === 'x') break; // privateuse 其余段任意 1-8 字母数字
      }
    }
    try {
      if (typeof Intl !== 'undefined' && typeof Intl.getCanonicalLocales === 'function') {
        Intl.getCanonicalLocales(lang);
      }
      // 检测相邻重复 variant（如 tic-tac-tac-toe）
      var seenVariants = Object.create(null);
      for (var j = 1; j < parts.length; j++) {
        var seg = parts[j].toLowerCase();
        if (seg === 'x') break;
        if (seg.length >= 5 || (seg.length === 4 && /^[0-9]/.test(seg))) {
          if (seenVariants[seg]) return false;
          seenVariants[seg] = true;
        }
      }
      return true;
    } catch (_e) {
      return false;
    }
  }

  function _resolveUrl(val) {
    if (val === undefined) return '';
    var s = String(val);
    if (s === '') return '';
    try {
      var base = (globalThis.location && globalThis.location.href) ? String(globalThis.location.href) : undefined;
      if (typeof globalThis.URL === 'function' && base && base !== 'about:blank') {
        return new globalThis.URL(s, base).href;
      }
    } catch (_e) {}
    return s;
  }

  function _getPermission() {
    // https://notifications.spec.whatwg.org/#permission
    if (globalThis.isSecureContext === false) return 'denied';
    if (typeof globalThis.__zwPermissionState === 'function') {
      var st = globalThis.__zwPermissionState('notifications');
      if (st === 'granted' || st === 'denied') return st;
      return 'default';
    }
    return 'default';
  }

  function _dispatchSimpleEvent(target, type) {
    var ev;
    if (typeof globalThis.Event === 'function') {
      ev = new globalThis.Event(type);
    } else {
      ev = { type: type, target: target, currentTarget: target };
    }
    try {
      if (typeof target.dispatchEvent === 'function') {
        target.dispatchEvent(ev);
      }
    } catch (_e) {}
  }

  function _cloneData(val) {
    if (val === undefined || val === null) return null;
    if (typeof globalThis.structuredClone === 'function') {
      return globalThis.structuredClone(val);
    }
    return val;
  }

  function _scheduleTask(fn) {
    if (typeof globalThis.setTimeout === 'function') {
      globalThis.setTimeout(fn, 0);
    } else {
      Promise.resolve().then(fn);
    }
  }

  function Notification(title, options) {
    if (!new.target) {
      throw new TypeError("Failed to construct 'Notification': Please use the 'new' operator.");
    }
    if (arguments.length < 1) {
      throw new TypeError("Failed to construct 'Notification': 1 argument required, but only 0 present.");
    }
    var opts = options === undefined || options === null ? {} : options;
    if (typeof opts !== 'object') {
      throw new TypeError("Failed to construct 'Notification': parameter 2 is not of type 'NotificationOptions'.");
    }

    var dir = opts.dir === undefined ? 'auto' : String(opts.dir);
    if (!VALID_DIRS[dir]) {
      throw new TypeError("Failed to construct 'Notification': The provided value '" + dir + "' is not a valid enum value of type NotificationDirection.");
    }

    var rawLang = opts.lang === undefined ? '' : String(opts.lang);
    var lang = _isValidBcp47(rawLang) ? rawLang : '';
    var body = opts.body === undefined ? '' : String(opts.body);
    var navigate = opts.navigate === undefined ? '' : _resolveUrl(opts.navigate);
    var tag = opts.tag === undefined ? '' : String(opts.tag);
    var image = opts.image === undefined ? '' : _resolveUrl(opts.image);
    var icon = opts.icon === undefined ? '' : _resolveUrl(opts.icon);
    var badge = opts.badge === undefined ? '' : _resolveUrl(opts.badge);
    var timestamp = opts.timestamp !== undefined ? Number(opts.timestamp) : Date.now();
    if (!isFinite(timestamp) || timestamp < 0) timestamp = Date.now();
    var renotify = Boolean(opts.renotify);
    var silent = (opts.silent === undefined || opts.silent === null) ? null : Boolean(opts.silent);
    var requireInteraction = Boolean(opts.requireInteraction);
    var data = _cloneData(opts.data);

    // https://notifications.spec.whatwg.org/#create-a-notification
    if (renotify && tag === '') {
      throw new TypeError("Failed to construct 'Notification': Notifications which set the renotify flag must specify a non-empty tag.");
    }
    var actionsList = [];
    if (opts.actions !== undefined && opts.actions !== null) {
      var arr = Array.from(opts.actions);
      for (var i = 0; i < arr.length && i < MAX_ACTIONS; i++) {
        var act = arr[i];
        if (!act || typeof act !== 'object') {
          throw new TypeError("Failed to construct 'Notification': Invalid NotificationAction.");
        }
        if (act.action === undefined || act.title === undefined) {
          throw new TypeError("Failed to construct 'Notification': NotificationAction requires 'action' and 'title'.");
        }
        var entry = {
          action: String(act.action),
          title: String(act.title)
        };
        if (act.navigate !== undefined) entry.navigate = _resolveUrl(act.navigate);
        if (act.icon !== undefined) entry.icon = _resolveUrl(act.icon);
        actionsList.push(Object.freeze(entry));
      }
    }
    Object.freeze(actionsList);

    var inst;
    if (typeof globalThis.EventTarget === 'function') {
      try {
        inst = new globalThis.EventTarget();
        Object.setPrototypeOf(inst, Object.getPrototypeOf(this));
      } catch (_eEt) {
        inst = this;
      }
    } else {
      inst = this;
    }

    var state = {
      title: String(title),
      dir: dir,
      lang: lang,
      body: body,
      navigate: navigate,
      tag: tag,
      image: image,
      icon: icon,
      badge: badge,
      timestamp: Math.trunc(timestamp),
      renotify: renotify,
      silent: silent,
      requireInteraction: requireInteraction,
      data: data,
      actions: actionsList,
      closed: false,
      shown: false,
      handlers: Object.create(null)
    };
    Object.defineProperty(inst, '_zwNotifState', {
      value: state, writable: false, enumerable: false, configurable: false
    });

    // https://notifications.spec.whatwg.org/#showing-a-notification
    _scheduleTask(function () {
      if (state.closed) return;
      if (_getPermission() !== 'granted') {
        _dispatchSimpleEvent(inst, 'error');
        return;
      }
      if (state.tag !== '') {
        var existing = _openByTag[state.tag];
        if (existing && existing !== inst && existing._zwNotifState && !existing._zwNotifState.closed) {
          existing._zwNotifState.closed = true;
          delete _openByTag[state.tag];
          _dispatchSimpleEvent(existing, 'close');
        }
        _openByTag[state.tag] = inst;
      }
      if (!state.closed) {
        state.shown = true;
        _dispatchSimpleEvent(inst, 'show');
      }
    });

    return inst;
  }

  if (typeof globalThis.EventTarget === 'function') {
    Object.setPrototypeOf(Notification, globalThis.EventTarget);
    var _notifProto = Object.create(globalThis.EventTarget.prototype);
    Object.defineProperty(Notification, 'prototype', {
      value: _notifProto, writable: false, enumerable: false, configurable: false
    });
  } else {
    Object.defineProperty(Notification, 'prototype', {
      value: Notification.prototype, writable: false, enumerable: false, configurable: false
    });
  }
  Object.defineProperty(Notification.prototype, 'constructor', {
    value: Notification, writable: true, enumerable: false, configurable: true
  });
  Object.defineProperty(Notification, 'length', {
    value: 1, writable: false, enumerable: false, configurable: true
  });

  // Static attributes & methods
  var _permGet = function () { return _getPermission(); };
  Object.defineProperty(_permGet, 'name', { value: 'get permission', configurable: true });
  Object.defineProperty(Notification, 'permission', {
    get: _permGet, enumerable: true, configurable: true
  });

  var _maxActGet = function () { return MAX_ACTIONS; };
  Object.defineProperty(_maxActGet, 'name', { value: 'get maxActions', configurable: true });
  Object.defineProperty(Notification, 'maxActions', {
    get: _maxActGet, enumerable: true, configurable: true
  });

  var _reqPerm = function requestPermission(deprecatedCallback) {
    var perm = _getPermission();
    var p = Promise.resolve(perm);
    if (typeof deprecatedCallback === 'function') {
      p.then(function (res) { deprecatedCallback(res); });
    }
    return p;
  };
  Object.defineProperty(_reqPerm, 'length', { value: 0, configurable: true });
  Object.defineProperty(Notification, 'requestPermission', {
    value: _reqPerm, writable: true, enumerable: true, configurable: true
  });

  // Readonly getters on Notification.prototype
  var _roProps = [
    'title', 'dir', 'lang', 'body', 'navigate', 'tag',
    'image', 'icon', 'badge', 'timestamp', 'renotify',
    'silent', 'requireInteraction', 'data', 'actions'
  ];
  for (var pi = 0; pi < _roProps.length; pi++) {
    (function (prop) {
      var getter = function () {
        if (!this || !this._zwNotifState) throw new TypeError('Illegal invocation');
        return this._zwNotifState[prop];
      };
      Object.defineProperty(getter, 'name', { value: 'get ' + prop, configurable: true });
      Object.defineProperty(Notification.prototype, prop, {
        get: getter, enumerable: true, configurable: true
      });
    })(_roProps[pi]);
  }

  // EventHandler attributes: onclick, onshow, onerror, onclose
  var _evHandlers = ['click', 'show', 'error', 'close'];
  for (var ei = 0; ei < _evHandlers.length; ei++) {
    (function (evName) {
      var prop = 'on' + evName;
      var getter = function () {
        if (!this || !this._zwNotifState) throw new TypeError('Illegal invocation');
        return this._zwNotifState.handlers[evName] || null;
      };
      var setter = function (fn) {
        if (!this || !this._zwNotifState) throw new TypeError('Illegal invocation');
        var st = this._zwNotifState;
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
      Object.defineProperty(Notification.prototype, prop, {
        get: getter, set: setter, enumerable: true, configurable: true
      });
    })(_evHandlers[ei]);
  }

  // close()
  var _closeFn = function close() {
    if (!this || !this._zwNotifState) throw new TypeError('Illegal invocation');
    var st = this._zwNotifState;
    if (st.closed) return;
    st.closed = true;
    if (st.tag !== '' && _openByTag[st.tag] === this) {
      delete _openByTag[st.tag];
    }
    var self = this;
    _scheduleTask(function () {
      _dispatchSimpleEvent(self, 'close');
    });
  };
  Object.defineProperty(Notification.prototype, 'close', {
    value: _closeFn, writable: true, enumerable: true, configurable: true
  });

  Object.defineProperty(Notification.prototype, Symbol.toStringTag, {
    value: 'Notification', writable: false, enumerable: false, configurable: true
  });

  Object.defineProperty(globalThis, 'Notification', {
    value: Notification, writable: true, enumerable: false, configurable: true
  });

  // partial interface ServiceWorkerRegistration (https://notifications.spec.whatwg.org/#serviceworkerregistration-extensions)
  if (typeof globalThis.ServiceWorkerRegistration === 'function' && globalThis.ServiceWorkerRegistration.prototype) {
    var _swrProto = globalThis.ServiceWorkerRegistration.prototype;
    if (!Object.prototype.hasOwnProperty.call(_swrProto, 'showNotification')) {
      var _showNotif = function showNotification(title, options) {
        if (!(this instanceof globalThis.ServiceWorkerRegistration)) {
          return Promise.reject(new TypeError('Illegal invocation'));
        }
        if (arguments.length < 1) {
          return Promise.reject(new TypeError("Failed to execute 'showNotification': 1 argument required."));
        }
        return Promise.resolve(undefined);
      };
      Object.defineProperty(_showNotif, 'length', { value: 1, configurable: true });
      Object.defineProperty(_swrProto, 'showNotification', {
        value: _showNotif, writable: true, enumerable: true, configurable: true
      });
    }
    if (!Object.prototype.hasOwnProperty.call(_swrProto, 'getNotifications')) {
      var _getNotifs = function getNotifications(filter) {
        if (!(this instanceof globalThis.ServiceWorkerRegistration)) {
          return Promise.reject(new TypeError('Illegal invocation'));
        }
        return Promise.resolve([]);
      };
      Object.defineProperty(_getNotifs, 'length', { value: 0, configurable: true });
      Object.defineProperty(_swrProto, 'getNotifications', {
        value: _getNotifs, writable: true, enumerable: true, configurable: true
      });
    }
  }

  // Sync constructor [[Prototype]] after part18-exclude-idl wraps EventTarget
  Promise.resolve().then(function () {
    if (typeof globalThis.EventTarget === 'function' && Object.getPrototypeOf(Notification) !== globalThis.EventTarget) {
      Object.setPrototypeOf(Notification, globalThis.EventTarget);
    }
  });
})();
