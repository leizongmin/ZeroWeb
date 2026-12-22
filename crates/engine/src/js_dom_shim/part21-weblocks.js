// ============================================================================
// part21-weblocks.js — W3C Web Locks API
// https://w3c.github.io/web-locks/
// ============================================================================
// [SecureContext, Exposed=(Window,Worker)] Lock / LockManager / navigator.locks
// 自包含 IIFE（同 part20-urlpattern.js 先例），挂在 js_dom_bridge 链尾。
// 同源 window 与 dedicated worker 共享 globalThis.__zwWebLocksManagerState，
// 但各持有独立 clientId（满足 clientids.https.html 与 workers.https.html）。
(function () {
  if (globalThis.isSecureContext !== true) return;
  if (typeof globalThis.LockManager === 'function') return;

  var _lockBrand = {};
  var _mgrBrand = {};
  var _clientSeq = 0;

  function _nextClientId() {
    _clientSeq++;
    if (globalThis.crypto && typeof globalThis.crypto.randomUUID === 'function') {
      try { return globalThis.crypto.randomUUID(); } catch (_e) {}
    }
    return 'zw-lock-client-' + _clientSeq + '-' + Math.random().toString(16).slice(2);
  }

  function _makeDomError(message, name) {
    if (typeof globalThis.DOMException === 'function') {
      return new globalThis.DOMException(message, name);
    }
    var err = new Error(message);
    err.name = name;
    return err;
  }

  function _isOpaqueOrigin() {
    try {
      if (globalThis.location && globalThis.location.origin === 'null') return true;
      var href = globalThis.location && String(globalThis.location.href || '');
      if (href.indexOf('data:') === 0 || href.indexOf('about:') === 0) return true;
    } catch (_e) {}
    return false;
  }

  function _isAbortSignal(val) {
    if (!val || typeof val !== 'object') return false;
    if (typeof globalThis.AbortSignal === 'function' && val instanceof globalThis.AbortSignal) {
      return true;
    }
    try {
      if (Object.prototype.toString.call(val) === '[object AbortSignal]') return true;
    } catch (_e) {}
    return false;
  }

  // 共享锁管理器状态（per-origin / per-page，window 与同页 worker 共用）。
  var _sharedState = globalThis.__zwWebLocksManagerState;
  if (!_sharedState) {
    _sharedState = { held: [], queue: [] };
    Object.defineProperty(globalThis, '__zwWebLocksManagerState', {
      value: _sharedState, writable: true, enumerable: false, configurable: true
    });
  }

  // §4 The Lock interface (https://w3c.github.io/web-locks/#api-lock)
  // WebIDL interface object length = 0（无构造器形参）。
  function Lock() {
    var brand = arguments[0];
    var name = arguments[1];
    var mode = arguments[2];
    if (brand !== _lockBrand) {
      throw new TypeError('Illegal constructor');
    }
    Object.defineProperty(this, '_zwLockName', {
      value: name, writable: false, enumerable: false, configurable: false
    });
    Object.defineProperty(this, '_zwLockMode', {
      value: mode, writable: false, enumerable: false, configurable: false
    });
  }

  var _lockNameGet = function () {
    if (!(this instanceof Lock)) throw new TypeError('Illegal invocation');
    return this._zwLockName;
  };
  var _lockModeGet = function () {
    if (!(this instanceof Lock)) throw new TypeError('Illegal invocation');
    return this._zwLockMode;
  };
  Object.defineProperty(_lockNameGet, 'name', { value: 'get name', configurable: true });
  Object.defineProperty(_lockModeGet, 'name', { value: 'get mode', configurable: true });
  Object.defineProperty(Lock.prototype, 'name', {
    enumerable: true, configurable: true, get: _lockNameGet
  });
  Object.defineProperty(Lock.prototype, 'mode', {
    enumerable: true, configurable: true, get: _lockModeGet
  });
  if (typeof Symbol === 'function' && Symbol.toStringTag) {
    Object.defineProperty(Lock.prototype, Symbol.toStringTag, {
      value: 'Lock', writable: false, enumerable: false, configurable: true
    });
  }
  Object.defineProperty(Lock, 'prototype', {
    writable: false, enumerable: false, configurable: false
  });
  Object.defineProperty(globalThis, 'Lock', {
    value: Lock, writable: true, enumerable: false, configurable: true
  });

  function _isGrantableByHeld(state, name, mode) {
    var held = state.held;
    for (var i = 0; i < held.length; i++) {
      var h = held[i];
      if (h.name !== name) continue;
      if (mode === 'exclusive' || h.mode === 'exclusive') return false;
    }
    return true;
  }

  function _hasQueuedForName(state, name) {
    var queue = state.queue;
    for (var i = 0; i < queue.length; i++) {
      if (queue[i].name === name) return true;
    }
    return false;
  }

  function _removeHeldEntry(state, entry) {
    var idx = state.held.indexOf(entry);
    if (idx >= 0) state.held.splice(idx, 1);
  }

  function _grantRequest(state, req) {
    req.granted = true;
    if (req.signal && req.onAbort) {
      try { req.signal.removeEventListener('abort', req.onAbort); } catch (_e) {}
      req.onAbort = null;
    }
    var lockObj = new Lock(_lockBrand, req.name, req.mode);
    var entry = {
      name: req.name,
      mode: req.mode,
      clientId: req.clientId,
      broken: false,
      rejectWait: req.reject
    };
    state.held.push(entry);

    // 按规范 §5.3 在新微任务/队列步中触发 callback，保证 query() 立即看到 held 且
    // waiting promise 释放顺序在 caller 同步附加的 then 之后。
    Promise.resolve().then(function () {
      if (entry.broken) return;
      var cbResult;
      try {
        cbResult = req.callback.call(undefined, lockObj);
      } catch (err) {
        if (!entry.broken) {
          _removeHeldEntry(state, entry);
          _processQueue(state);
          req.reject(err);
        }
        return;
      }
      Promise.resolve(cbResult).then(
        function (val) {
          if (!entry.broken) {
            _removeHeldEntry(state, entry);
            _processQueue(state);
            req.resolve(val);
          }
        },
        function (err) {
          if (!entry.broken) {
            _removeHeldEntry(state, entry);
            _processQueue(state);
            req.reject(err);
          }
        }
      );
    });
  }

  function _processQueue(state) {
    var queue = state.queue;
    var blockedNames = Object.create(null);
    var i = 0;
    while (i < queue.length) {
      var req = queue[i];
      if (!blockedNames[req.name] && _isGrantableByHeld(state, req.name, req.mode)) {
        queue.splice(i, 1);
        _grantRequest(state, req);
        // 授予后继续扫描后续队列（多个相邻 shared 锁可并发授予）。
        continue;
      }
      // FIFO 严格保序：同一资源名有未授予请求阻塞时，其后同名请求不得越队。
      blockedNames[req.name] = true;
      i++;
    }
  }

  // §5 The LockManager interface (https://w3c.github.io/web-locks/#api-lock-manager)
  // WebIDL interface object length = 0（无构造器形参）。
  function LockManager() {
    var brand = arguments[0];
    var clientId = arguments[1];
    if (brand !== _mgrBrand) {
      throw new TypeError('Illegal constructor');
    }
    Object.defineProperty(this, '_zwClientId', {
      value: clientId || _nextClientId(),
      writable: false,
      enumerable: false,
      configurable: false
    });
  }

  // WebIDL overload shortest length = 2: request(name, callback)
  LockManager.prototype.request = function request(name, optionsOrCallback) {
    var self = this;
    var argc = arguments.length;
    var arg0 = name;
    var arg1 = optionsOrCallback;
    var arg2 = arguments[2];
    return new Promise(function (resolve, reject) {
      if (!(self instanceof LockManager)) {
        reject(new TypeError('Illegal invocation'));
        return;
      }
      if (argc < 2) {
        reject(new TypeError("Failed to execute 'request' on 'LockManager': 2 arguments required, but only " + argc + ' present.'));
        return;
      }
      var options;
      var callback;
      if (argc === 2) {
        options = {};
        callback = arg1;
      } else {
        options = arg1;
        callback = arg2;
      }
      if (options === undefined || options === null) {
        options = {};
      } else if (typeof options !== 'object') {
        reject(new TypeError("Failed to execute 'request' on 'LockManager': parameter 2 is not of type 'LockOptions'."));
        return;
      }
      if (typeof callback !== 'function') {
        reject(new TypeError("Failed to execute 'request' on 'LockManager': callback is not a function."));
        return;
      }
      var lockName;
      try {
        lockName = String(arg0);
      } catch (e) {
        reject(e);
        return;
      }
      var mode = 'exclusive';
      var ifAvailable = false;
      var steal = false;
      var signal;
      try {
        if (options.mode !== undefined) {
          mode = String(options.mode);
          if (mode !== 'exclusive' && mode !== 'shared') {
            reject(new TypeError("Failed to execute 'request' on 'LockManager': The provided value '" + mode + "' is not a valid enum value of type LockMode."));
            return;
          }
        }
        ifAvailable = Boolean(options.ifAvailable);
        steal = Boolean(options.steal);
        if (options.signal !== undefined) {
          if (!_isAbortSignal(options.signal)) {
            reject(new TypeError("Failed to execute 'request' on 'LockManager': member signal is not of type AbortSignal."));
            return;
          }
          signal = options.signal;
        }
      } catch (e) {
        reject(e);
        return;
      }

      if (_isOpaqueOrigin()) {
        reject(_makeDomError('LockManager.request() is not allowed in an opaque origin.', 'SecurityError'));
        return;
      }
      // §5.2 step 6-11 validation
      if (lockName.length > 0 && lockName.charCodeAt(0) === 45 /* '-' */) {
        reject(_makeDomError("Names cannot start with '-'.", 'NotSupportedError'));
        return;
      }
      if (steal && ifAvailable) {
        reject(_makeDomError("The 'steal' and 'ifAvailable' options cannot be used together.", 'NotSupportedError'));
        return;
      }
      if (steal && mode !== 'exclusive') {
        reject(_makeDomError("The 'steal' option may only be used with 'exclusive' locks.", 'NotSupportedError'));
        return;
      }
      if (signal && steal) {
        reject(_makeDomError("The 'signal' and 'steal' options cannot be used together.", 'NotSupportedError'));
        return;
      }
      if (signal && ifAvailable) {
        reject(_makeDomError("The 'signal' and 'ifAvailable' options cannot be used together.", 'NotSupportedError'));
        return;
      }
      if (signal && signal.aborted) {
        var reason = signal.reason !== undefined
          ? signal.reason
          : _makeDomError('The lock request is aborted.', 'AbortError');
        reject(reason);
        return;
      }

      var state = _sharedState;
      var clientId = self._zwClientId;

      if (ifAvailable) {
        if (_hasQueuedForName(state, lockName) || !_isGrantableByHeld(state, lockName, mode)) {
          Promise.resolve().then(function () {
            try {
              return callback.call(undefined, null);
            } catch (err) {
              return Promise.reject(err);
            }
          }).then(resolve, reject);
          return;
        }
      }

      var req = {
        name: lockName,
        mode: mode,
        clientId: clientId,
        signal: signal || null,
        onAbort: null,
        resolve: resolve,
        reject: reject,
        callback: callback,
        granted: false
      };

      if (steal) {
        // 按规范 §5.2 在队列任务中执行抢占，保证先于本调用入队的 request() 已落入
        // held/pending 队列后再打断同名已持有锁并插队至队首（WPT steal.https.any.js）。
        Promise.resolve().then(function () {
          for (var i = state.held.length - 1; i >= 0; i--) {
            var h = state.held[i];
            if (h.name === lockName) {
              state.held.splice(i, 1);
              h.broken = true;
              h.rejectWait(_makeDomError("Lock broken by another request with the 'steal' option.", 'AbortError'));
            }
          }
          state.queue.unshift(req);
          _processQueue(state);
        });
        return;
      }

      if (signal) {
        req.onAbort = function () {
          if (req.granted) return;
          var qIdx = state.queue.indexOf(req);
          if (qIdx >= 0) {
            state.queue.splice(qIdx, 1);
            var abortReason = signal.reason !== undefined
              ? signal.reason
              : _makeDomError('The lock request is aborted.', 'AbortError');
            req.reject(abortReason);
            Promise.resolve().then(function () { _processQueue(state); });
          }
        };
        signal.addEventListener('abort', req.onAbort, { once: true });
      }

      // 按规范 §5.2 异步推进队列，确保紧随 request() 的同步 controller.abort()
      // 能在授予前命中队列中的待处理请求（WPT signal.https.any.js）。
      state.queue.push(req);
      Promise.resolve().then(function () { _processQueue(state); });
    });
  };

  LockManager.prototype.query = function query() {
    var self = this;
    return new Promise(function (resolve, reject) {
      if (!(self instanceof LockManager)) {
        reject(new TypeError('Illegal invocation'));
        return;
      }
      if (_isOpaqueOrigin()) {
        reject(_makeDomError('LockManager.query() is not allowed in an opaque origin.', 'SecurityError'));
        return;
      }
      // 排在先前 request() 的微任务队列推进之后，保证 query() 看到最新授予状态。
      Promise.resolve().then(function () {
        var state = _sharedState;
        var heldSnap = [];
        for (var i = 0; i < state.held.length; i++) {
          var h = state.held[i];
          heldSnap.push({ name: h.name, mode: h.mode, clientId: h.clientId });
        }
        var pendingSnap = [];
        for (var j = 0; j < state.queue.length; j++) {
          var q = state.queue[j];
          pendingSnap.push({ name: q.name, mode: q.mode, clientId: q.clientId });
        }
        resolve({ held: heldSnap, pending: pendingSnap });
      });
    });
  };

  if (typeof Symbol === 'function' && Symbol.toStringTag) {
    Object.defineProperty(LockManager.prototype, Symbol.toStringTag, {
      value: 'LockManager', writable: false, enumerable: false, configurable: true
    });
  }
  Object.defineProperty(LockManager, 'prototype', {
    writable: false, enumerable: false, configurable: false
  });
  Object.defineProperty(globalThis, 'LockManager', {
    value: LockManager, writable: true, enumerable: false, configurable: true
  });

  // 供 DedicatedWorker 创建独立 clientId 的 LockManager 实例（共享同源锁状态）。
  Object.defineProperty(globalThis, '__zwCreateLockManager', {
    value: function () { return new LockManager(_mgrBrand, _nextClientId()); },
    writable: true, enumerable: false, configurable: true
  });

  // 挂载 [SameObject] navigator.locks 到 Navigator.prototype。
  var _windowLockManager = new LockManager(_mgrBrand, _nextClientId());
  if (globalThis.Navigator && globalThis.Navigator.prototype
      && !Object.prototype.hasOwnProperty.call(globalThis.Navigator.prototype, 'locks')) {
    var _navLocksGet = function () {
      if (!(this instanceof globalThis.Navigator)) throw new TypeError('Illegal invocation');
      return _windowLockManager;
    };
    Object.defineProperty(_navLocksGet, 'name', { value: 'get locks', configurable: true });
    Object.defineProperty(globalThis.Navigator.prototype, 'locks', {
      enumerable: true, configurable: true, get: _navLocksGet
    });
  }
})();
