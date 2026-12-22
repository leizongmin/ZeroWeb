// ============================================================================
// part23-scheduler.js — WICG Prioritized Task Scheduling API
// https://wicg.github.io/scheduling-apis/
// ============================================================================
// [Exposed=(Window,Worker)] Scheduler / TaskController / TaskSignal /
// TaskPriorityChangeEvent / self.scheduler（postTask + yield）。
// 自包含 IIFE（同 part20/part21 先例），挂在 js_dom_bridge 链尾，并在 part05.js
// 镜像到 DedicatedWorker。
(function () {
  if (typeof globalThis.Scheduler === 'function') return;

  var VALID_PRIORITIES = {
    'user-blocking': 0,
    'user-visible': 1,
    'background': 2
  };
  var PRIORITY_NAMES = ['user-blocking', 'user-visible', 'background'];
  var _tsBrand = {};
  var _schedBrand = {};

  function _validatePriority(val, label) {
    var s = String(val);
    if (!Object.prototype.hasOwnProperty.call(VALID_PRIORITIES, s)) {
      throw new TypeError("Invalid TaskPriority '" + s + "'" + (label ? ' for ' + label : ''));
    }
    return s;
  }

  function _makeDomError(message, name) {
    if (typeof globalThis.DOMException === 'function') {
      return new globalThis.DOMException(message, name);
    }
    var err = new Error(message);
    err.name = name;
    return err;
  }

  function _isAbortSignal(val) {
    if (!val || typeof val !== 'object') return false;
    if (typeof globalThis.AbortSignal === 'function' && val instanceof globalThis.AbortSignal) {
      return true;
    }
    try {
      if (Object.prototype.toString.call(val) === '[object AbortSignal]') return true;
      if (Object.prototype.toString.call(val) === '[object TaskSignal]') return true;
    } catch (_e) {}
    return false;
  }

  // §4 TaskPriorityChangeEvent (https://wicg.github.io/scheduling-apis/#sec-task-priority-change-event)
  function TaskPriorityChangeEvent(type, priorityChangeEventInitDict) {
    if (!(this instanceof TaskPriorityChangeEvent)) {
      throw new TypeError("Failed to construct 'TaskPriorityChangeEvent': Please use the 'new' operator.");
    }
    if (arguments.length < 2) {
      throw new TypeError("Failed to construct 'TaskPriorityChangeEvent': 2 arguments required.");
    }
    if (!priorityChangeEventInitDict || typeof priorityChangeEventInitDict !== 'object') {
      throw new TypeError("Failed to construct 'TaskPriorityChangeEvent': parameter 2 is not of type 'TaskPriorityChangeEventInit'.");
    }
    if (priorityChangeEventInitDict.previousPriority === undefined) {
      throw new TypeError("Failed to construct 'TaskPriorityChangeEvent': Failed to read the 'previousPriority' property: Required member is undefined.");
    }
    var prev = _validatePriority(priorityChangeEventInitDict.previousPriority, 'previousPriority');
    var ev;
    if (typeof globalThis.Event === 'function') {
      ev = new globalThis.Event(String(type), priorityChangeEventInitDict);
      Object.setPrototypeOf(ev, TaskPriorityChangeEvent.prototype);
    } else {
      ev = this;
      ev.type = String(type);
    }
    Object.defineProperty(ev, '_zwPreviousPriority', {
      value: prev, writable: false, enumerable: false, configurable: false
    });
    return ev;
  }
  if (typeof globalThis.Event === 'function') {
    Object.setPrototypeOf(TaskPriorityChangeEvent, globalThis.Event);
    TaskPriorityChangeEvent.prototype = Object.create(globalThis.Event.prototype);
  }
  Object.defineProperty(TaskPriorityChangeEvent.prototype, 'constructor', {
    value: TaskPriorityChangeEvent, writable: true, enumerable: false, configurable: true
  });
  var _tpcePrevGet = function () {
    if (!(this instanceof TaskPriorityChangeEvent)) throw new TypeError('Illegal invocation');
    return this._zwPreviousPriority;
  };
  Object.defineProperty(_tpcePrevGet, 'name', { value: 'get previousPriority', configurable: true });
  Object.defineProperty(TaskPriorityChangeEvent.prototype, 'previousPriority', {
    enumerable: true, configurable: true, get: _tpcePrevGet
  });
  if (typeof Symbol === 'function' && Symbol.toStringTag) {
    Object.defineProperty(TaskPriorityChangeEvent.prototype, Symbol.toStringTag, {
      value: 'TaskPriorityChangeEvent', writable: false, enumerable: false, configurable: true
    });
  }
  Object.defineProperty(TaskPriorityChangeEvent, 'prototype', {
    writable: false, enumerable: false, configurable: false
  });
  Object.defineProperty(globalThis, 'TaskPriorityChangeEvent', {
    value: TaskPriorityChangeEvent, writable: true, enumerable: false, configurable: true
  });

  // §5 TaskSignal (https://wicg.github.io/scheduling-apis/#sec-task-signal)
  function TaskSignal() {
    if (arguments[0] !== _tsBrand) {
      throw new TypeError('Illegal constructor');
    }
    var baseSignal = arguments[1];
    var priority = arguments[2] || 'user-visible';
    Object.setPrototypeOf(baseSignal, TaskSignal.prototype);
    Object.defineProperty(baseSignal, '_zwPriority', {
      value: priority, writable: true, enumerable: false, configurable: true
    });
    Object.defineProperty(baseSignal, '_zwPriorityChangeInProgress', {
      value: false, writable: true, enumerable: false, configurable: true
    });
    Object.defineProperty(baseSignal, '_zwPriorityFollowers', {
      value: [], writable: true, enumerable: false, configurable: true
    });
    Object.defineProperty(baseSignal, '_zwTaskQueueListeners', {
      value: [], writable: true, enumerable: false, configurable: true
    });
    Object.defineProperty(baseSignal, '_zwOnPriorityChange', {
      value: null, writable: true, enumerable: false, configurable: true
    });
    Object.defineProperty(baseSignal, '_zwPrioListeners', {
      value: [], writable: true, enumerable: false, configurable: true
    });
    return baseSignal;
  }
  if (typeof globalThis.AbortSignal === 'function') {
    Object.setPrototypeOf(TaskSignal, globalThis.AbortSignal);
    TaskSignal.prototype = Object.create(globalThis.AbortSignal.prototype);
  }
  Object.defineProperty(TaskSignal.prototype, 'constructor', {
    value: TaskSignal, writable: true, enumerable: false, configurable: true
  });
  var _abortAddEL = globalThis.AbortSignal && globalThis.AbortSignal.prototype && globalThis.AbortSignal.prototype.addEventListener;
  var _abortRemEL = globalThis.AbortSignal && globalThis.AbortSignal.prototype && globalThis.AbortSignal.prototype.removeEventListener;
  var _abortDispE = globalThis.AbortSignal && globalThis.AbortSignal.prototype && globalThis.AbortSignal.prototype.dispatchEvent;
  TaskSignal.prototype.addEventListener = function addEventListener(type, listener, options) {
    if (String(type) === 'prioritychange') {
      if (typeof listener !== 'function' && !(listener && typeof listener === 'object' && typeof listener.handleEvent === 'function')) return;
      var list = this._zwPrioListeners;
      if (!list) return;
      var once = Boolean(options && typeof options === 'object' && options.once);
      for (var i = 0; i < list.length; i++) {
        if (list[i].fn === listener) return;
      }
      list.push({ fn: listener, once: once });
      return;
    }
    if (typeof _abortAddEL === 'function') return _abortAddEL.apply(this, arguments);
  };
  TaskSignal.prototype.removeEventListener = function removeEventListener(type, listener) {
    if (String(type) === 'prioritychange') {
      var list = this._zwPrioListeners;
      if (!list) return;
      for (var i = list.length - 1; i >= 0; i--) {
        if (list[i].fn === listener) list.splice(i, 1);
      }
      return;
    }
    if (typeof _abortRemEL === 'function') return _abortRemEL.apply(this, arguments);
  };
  TaskSignal.prototype.dispatchEvent = function dispatchEvent(event) {
    if (event && String(event.type) === 'prioritychange') {
      try { Object.defineProperty(event, 'target', { value: this, configurable: true }); } catch (_e) {}
      try { Object.defineProperty(event, 'currentTarget', { value: this, configurable: true }); } catch (_e) {}
      var list = (this._zwPrioListeners || []).slice();
      for (var i = 0; i < list.length; i++) {
        var entry = list[i];
        if (entry.once) this.removeEventListener('prioritychange', entry.fn);
        if (typeof entry.fn === 'function') {
          entry.fn.call(this, event);
        } else if (entry.fn && typeof entry.fn.handleEvent === 'function') {
          entry.fn.handleEvent(event);
        }
      }
      return !event.defaultPrevented;
    }
    if (typeof _abortDispE === 'function') return _abortDispE.apply(this, arguments);
    return true;
  };
  var _tsPrioGet = function () {
    if (!(this instanceof TaskSignal)) throw new TypeError('Illegal invocation');
    return this._zwPriority;
  };
  Object.defineProperty(_tsPrioGet, 'name', { value: 'get priority', configurable: true });
  Object.defineProperty(TaskSignal.prototype, 'priority', {
    enumerable: true, configurable: true, get: _tsPrioGet
  });
  var _tsOnPcGet = function () {
    if (!(this instanceof TaskSignal)) throw new TypeError('Illegal invocation');
    return this._zwOnPriorityChange || null;
  };
  var _tsOnPcSet = function (fn) {
    if (!(this instanceof TaskSignal)) throw new TypeError('Illegal invocation');
    var prev = this._zwOnPriorityChange;
    if (typeof prev === 'function' && typeof this.removeEventListener === 'function') {
      this.removeEventListener('prioritychange', prev);
    }
    var next = typeof fn === 'function' ? fn : null;
    this._zwOnPriorityChange = next;
    if (next && typeof this.addEventListener === 'function') {
      this.addEventListener('prioritychange', next);
    }
  };
  Object.defineProperty(_tsOnPcGet, 'name', { value: 'get onprioritychange', configurable: true });
  Object.defineProperty(_tsOnPcSet, 'name', { value: 'set onprioritychange', configurable: true });
  Object.defineProperty(TaskSignal.prototype, 'onprioritychange', {
    enumerable: true, configurable: true, get: _tsOnPcGet, set: _tsOnPcSet
  });

  function _notifySignalPriorityChange(signal, newPriority) {
    var prev = signal._zwPriority;
    if (prev === newPriority) return;
    signal._zwPriority = newPriority;
    var ql = signal._zwTaskQueueListeners;
    for (var qi = 0; qi < ql.length; qi++) {
      try { ql[qi](newPriority); } catch (_e) {}
    }
    var ev = new TaskPriorityChangeEvent('prioritychange', { previousPriority: prev });
    try { signal.dispatchEvent(ev); } catch (_e2) {}
    var followers = signal._zwPriorityFollowers;
    for (var fi = 0; fi < followers.length; fi++) {
      _notifySignalPriorityChange(followers[fi], newPriority);
    }
  }

  // TaskSignal.any(signals, init = {})
  TaskSignal.any = function any(signals, init) {
    if (arguments.length < 1) {
      throw new TypeError("Failed to execute 'any' on 'TaskSignal': 1 argument required, but only 0 present.");
    }
    var sigList = Array.from(signals);
    for (var i = 0; i < sigList.length; i++) {
      if (!_isAbortSignal(sigList[i])) {
        throw new TypeError("Failed to execute 'any' on 'TaskSignal': element " + i + ' is not an AbortSignal.');
      }
    }
    var opt = init === undefined || init === null ? {} : init;
    if (typeof opt !== 'object') {
      throw new TypeError("Failed to execute 'any' on 'TaskSignal': parameter 2 is not of type 'TaskSignalAnyInit'.");
    }
    var prioOpt = opt.priority === undefined ? 'user-visible' : opt.priority;
    var initialPriority = 'user-visible';
    var prioritySource = null;
    if (prioOpt instanceof TaskSignal) {
      prioritySource = prioOpt;
      initialPriority = prioOpt.priority;
    } else if (typeof prioOpt === 'string') {
      initialPriority = _validatePriority(prioOpt, 'priority');
    } else {
      initialPriority = _validatePriority(prioOpt, 'priority');
    }

    var ctrl = new globalThis.AbortController();
    var ts = new TaskSignal(_tsBrand, ctrl.signal, initialPriority);

    // 组合中止传播（同步传播首个已中止信号）
    for (var j = 0; j < sigList.length; j++) {
      if (sigList[j].aborted) {
        ctrl.abort(sigList[j].reason);
        break;
      }
    }
    if (!ts.aborted) {
      for (var k = 0; k < sigList.length; k++) {
        (function (src) {
          src.addEventListener('abort', function () {
            if (!ts.aborted) ctrl.abort(src.reason);
          }, { once: true });
        })(sigList[k]);
      }
    }
    if (prioritySource && Array.isArray(prioritySource._zwPriorityFollowers)) {
      prioritySource._zwPriorityFollowers.push(ts);
    }
    return ts;
  };
  try { Object.defineProperty(TaskSignal.any, 'length', { value: 1, configurable: true }); } catch (_e) {}

  if (typeof Symbol === 'function' && Symbol.toStringTag) {
    Object.defineProperty(TaskSignal.prototype, Symbol.toStringTag, {
      value: 'TaskSignal', writable: false, enumerable: false, configurable: true
    });
  }
  Object.defineProperty(TaskSignal, 'prototype', {
    writable: false, enumerable: false, configurable: false
  });
  Object.defineProperty(globalThis, 'TaskSignal', {
    value: TaskSignal, writable: true, enumerable: false, configurable: true
  });

  // §6 TaskController (https://wicg.github.io/scheduling-apis/#sec-task-controller)
  function TaskController(init) {
    if (!(this instanceof TaskController)) {
      throw new TypeError("Failed to construct 'TaskController': Please use the 'new' operator.");
    }
    var opt = init === undefined || init === null ? {} : init;
    if (typeof opt !== 'object') {
      throw new TypeError("Failed to construct 'TaskController': parameter 1 is not of type 'TaskControllerInit'.");
    }
    var priority = opt.priority === undefined ? 'user-visible' : _validatePriority(opt.priority, 'priority');
    var baseCtrl = new globalThis.AbortController();
    var ts = new TaskSignal(_tsBrand, baseCtrl.signal, priority);
    Object.setPrototypeOf(baseCtrl, TaskController.prototype);
    // 确保 baseCtrl.signal 返回升级后的 TaskSignal
    try {
      Object.defineProperty(baseCtrl, '_zwTaskSignal', {
        value: ts, writable: false, enumerable: false, configurable: false
      });
    } catch (_e) {}
    return baseCtrl;
  }
  if (typeof globalThis.AbortController === 'function') {
    Object.setPrototypeOf(TaskController, globalThis.AbortController);
    TaskController.prototype = Object.create(globalThis.AbortController.prototype);
  }
  Object.defineProperty(TaskController.prototype, 'constructor', {
    value: TaskController, writable: true, enumerable: false, configurable: true
  });
  try { Object.defineProperty(TaskController, 'length', { value: 0, configurable: true }); } catch (_e) {}

  TaskController.prototype.setPriority = function setPriority(priority) {
    if (!(this instanceof TaskController)) {
      throw new TypeError('Illegal invocation');
    }
    if (arguments.length < 1) {
      throw new TypeError("Failed to execute 'setPriority' on 'TaskController': 1 argument required, but only 0 present.");
    }
    var next = _validatePriority(priority, 'priority');
    var sig = this.signal;
    if (!sig || !(sig instanceof TaskSignal)) {
      throw new TypeError('Illegal invocation');
    }
    if (sig._zwPriorityChangeInProgress) {
      throw _makeDomError('Cannot call setPriority() recursively while a prioritychange event is being dispatched.', 'NotAllowedError');
    }
    if (sig._zwPriority === next) return;
    sig._zwPriorityChangeInProgress = true;
    try {
      _notifySignalPriorityChange(sig, next);
    } finally {
      sig._zwPriorityChangeInProgress = false;
    }
  };
  if (typeof Symbol === 'function' && Symbol.toStringTag) {
    Object.defineProperty(TaskController.prototype, Symbol.toStringTag, {
      value: 'TaskController', writable: false, enumerable: false, configurable: true
    });
  }
  Object.defineProperty(TaskController, 'prototype', {
    writable: false, enumerable: false, configurable: false
  });
  Object.defineProperty(globalThis, 'TaskController', {
    value: TaskController, writable: true, enumerable: false, configurable: true
  });

  // §3 Scheduler (https://wicg.github.io/scheduling-apis/#sec-scheduler)
  function _createSchedulerInstance() {
    var sched = Object.create(Scheduler.prototype);
    // 每优先级分 continuation（yield 续体优先于同级 postTask）与 normal 双 FIFO 桶。
    var state = {
      contBuckets: { 'user-blocking': [], 'user-visible': [], 'background': [] },
      taskBuckets: { 'user-blocking': [], 'user-visible': [], 'background': [] },
      pumpScheduled: false,
      nextSeq: 1,
      currentState: null // { priority, signal }
    };

    function _insertBySeq(bucket, item) {
      var idx = bucket.length;
      while (idx > 0 && bucket[idx - 1].seq > item.seq) {
        idx--;
      }
      bucket.splice(idx, 0, item);
    }

    function _hasPending() {
      for (var i = 0; i < PRIORITY_NAMES.length; i++) {
        var p = PRIORITY_NAMES[i];
        if (state.contBuckets[p].length > 0 || state.taskBuckets[p].length > 0) return true;
      }
      return false;
    }

    function _popNext() {
      for (var i = 0; i < PRIORITY_NAMES.length; i++) {
        var p = PRIORITY_NAMES[i];
        if (state.contBuckets[p].length > 0) return state.contBuckets[p].shift();
        if (state.taskBuckets[p].length > 0) return state.taskBuckets[p].shift();
      }
      return null;
    }

    function _schedulePump() {
      if (state.pumpScheduled || !_hasPending()) return;
      state.pumpScheduled = true;
      globalThis.setTimeout(function () {
        state.pumpScheduled = false;
        var item = _popNext();
        if (!item) return;
        // 若仍有待执行任务，先挂下一轮宏任务，再执行当前任务（保证微任务在任务间排空）
        if (_hasPending()) _schedulePump();
        if (item.cancelled) return;
        item.cleanup();
        // 继承动态 TaskSignal 当前优先级（若信号仍在跟踪则取实时 priority）
        var runPrio = (item.dynamicSignal && item.dynamicSignal.priority) ? item.dynamicSignal.priority : item.priority;
        var myState = {
          priority: runPrio,
          signal: item.inheritSignal || null,
          dynamicSignal: item.dynamicSignal || null
        };
        state.currentState = myState;
        try {
          if (item.isYield) {
            item.resolve(undefined);
          } else {
            var res = item.callback.call(undefined);
            item.resolve(res);
          }
        } catch (err) {
          item.reject(err);
        } finally {
          // 保持 currentState 覆盖本任务触发的 Promise/await 微任务链（用于
          // async callback 内 await scheduler.yield() 与 settled promise 继承），
          // 微任务检查点结束后清零，不泄漏至后续 setTimeout 宏任务。
          Promise.resolve().then(function () {
            return Promise.resolve();
          }).then(function () {
            if (state.currentState === myState) state.currentState = null;
          });
          if (_hasPending()) _schedulePump();
        }
      }, 0);
    }

    Object.defineProperty(sched, '_zwSchedState', {
      value: state, writable: false, enumerable: false, configurable: false
    });
    Object.defineProperty(sched, '_zwInsertBySeq', {
      value: _insertBySeq, writable: false, enumerable: false, configurable: false
    });
    Object.defineProperty(sched, '_zwSchedulePump', {
      value: _schedulePump, writable: false, enumerable: false, configurable: false
    });
    return sched;
  }

  function Scheduler() {
    if (arguments[0] !== _schedBrand) {
      throw new TypeError('Illegal constructor');
    }
  }

  Scheduler.prototype.postTask = function postTask(callback, options) {
    var self = this;
    var argc = arguments.length;
    return new Promise(function (resolve, reject) {
      if (!(self instanceof Scheduler) || !self._zwSchedState) {
        reject(new TypeError('Illegal invocation'));
        return;
      }
      if (argc < 1) {
        reject(new TypeError("Failed to execute 'postTask' on 'Scheduler': 1 argument required, but only 0 present."));
        return;
      }
      if (typeof callback !== 'function') {
        reject(new TypeError("Failed to execute 'postTask' on 'Scheduler': callback is not a function."));
        return;
      }
      var opt = options === undefined || options === null ? {} : options;
      if (typeof opt !== 'object') {
        reject(new TypeError("Failed to execute 'postTask' on 'Scheduler': parameter 2 is not of type 'SchedulerPostTaskOptions'."));
        return;
      }
      var delay = 0;
      if (opt.delay !== undefined) {
        var dNum = Number(opt.delay);
        if (!isFinite(dNum) || dNum < 0 || dNum > 9007199254740991) {
          reject(new TypeError("Failed to execute 'postTask' on 'Scheduler': delay must be a non-negative integer."));
          return;
        }
        delay = Math.trunc(dNum);
      }
      var explicitPriority = null;
      if (opt.priority !== undefined) {
        try {
          explicitPriority = _validatePriority(opt.priority, 'priority');
        } catch (e) {
          reject(e);
          return;
        }
      }
      var signal = null;
      if (opt.signal !== undefined) {
        if (!_isAbortSignal(opt.signal)) {
          reject(new TypeError("Failed to execute 'postTask' on 'Scheduler': member signal is not of type AbortSignal."));
          return;
        }
        signal = opt.signal;
      }
      if (signal && signal.aborted) {
        var reason = signal.reason !== undefined
          ? signal.reason
          : _makeDomError('The task was aborted.', 'AbortError');
        reject(reason);
        return;
      }

      var state = self._zwSchedState;
      var effectivePriority = explicitPriority !== null
        ? explicitPriority
        : (signal instanceof TaskSignal ? signal.priority : 'user-visible');
      var dynamicSignal = (explicitPriority === null && signal instanceof TaskSignal) ? signal : null;
      var inheritSignal = signal || null;

      var item = {
        seq: state.nextSeq++,
        callback: callback,
        priority: effectivePriority,
        inheritSignal: inheritSignal,
        dynamicSignal: dynamicSignal,
        isYield: false,
        cancelled: false,
        enqueued: false,
        timerId: null,
        resolve: resolve,
        reject: reject,
        onAbort: null,
        onPrio: null,
        cleanup: function () {
          if (signal && item.onAbort) {
            try { signal.removeEventListener('abort', item.onAbort); } catch (_e) {}
            item.onAbort = null;
          }
          if (dynamicSignal && item.onPrio && Array.isArray(dynamicSignal._zwTaskQueueListeners)) {
            var idx = dynamicSignal._zwTaskQueueListeners.indexOf(item.onPrio);
            if (idx >= 0) dynamicSignal._zwTaskQueueListeners.splice(idx, 1);
            item.onPrio = null;
          }
        }
      };

      if (signal) {
        item.onAbort = function () {
          if (item.cancelled) return;
          item.cancelled = true;
          if (item.timerId !== null) {
            try { globalThis.clearTimeout(item.timerId); } catch (_e) {}
            item.timerId = null;
          }
          if (item.enqueued) {
            var bkt = state.taskBuckets[item.priority];
            var idx = bkt.indexOf(item);
            if (idx >= 0) bkt.splice(idx, 1);
          }
          item.cleanup();
          var r = signal.reason !== undefined
            ? signal.reason
            : _makeDomError('The task was aborted.', 'AbortError');
          reject(r);
        };
        signal.addEventListener('abort', item.onAbort, { once: true });
      }

      if (dynamicSignal && Array.isArray(dynamicSignal._zwTaskQueueListeners)) {
        item.onPrio = function (newPrio) {
          if (item.cancelled || item.priority === newPrio) return;
          if (item.enqueued) {
            var oldBkt = state.taskBuckets[item.priority];
            var idx = oldBkt.indexOf(item);
            if (idx >= 0) {
              oldBkt.splice(idx, 1);
              item.priority = newPrio;
              self._zwInsertBySeq(state.taskBuckets[newPrio], item);
            }
          } else {
            item.priority = newPrio;
          }
        };
        dynamicSignal._zwTaskQueueListeners.push(item.onPrio);
      }

      function enqueueNow() {
        if (item.cancelled) return;
        item.timerId = null;
        item.enqueued = true;
        self._zwInsertBySeq(state.taskBuckets[item.priority], item);
        self._zwSchedulePump();
      }

      if (delay > 0) {
        item.timerId = globalThis.setTimeout(enqueueNow, delay);
      } else {
        enqueueNow();
      }
    });
  };
  try { Object.defineProperty(Scheduler.prototype.postTask, 'length', { value: 1, configurable: true }); } catch (_e) {}

  Scheduler.prototype.yield = function _yield() {
    var self = this;
    return new Promise(function (resolve, reject) {
      if (!(self instanceof Scheduler) || !self._zwSchedState) {
        reject(new TypeError('Illegal invocation'));
        return;
      }
      var state = self._zwSchedState;
      var cur = state.currentState;
      var dynSig = cur ? cur.dynamicSignal : null;
      var priority = (dynSig && dynSig.priority) ? dynSig.priority : (cur ? cur.priority : 'user-visible');
      var signal = cur ? cur.signal : null;
      if (signal && signal.aborted) {
        var r = signal.reason !== undefined
          ? signal.reason
          : _makeDomError('The task was aborted.', 'AbortError');
        reject(r);
        return;
      }
      var item = {
        seq: state.nextSeq++,
        callback: null,
        priority: priority,
        inheritSignal: signal,
        dynamicSignal: dynSig,
        isYield: true,
        cancelled: false,
        enqueued: true,
        resolve: resolve,
        reject: reject,
        onAbort: null,
        cleanup: function () {
          if (signal && item.onAbort) {
            try { signal.removeEventListener('abort', item.onAbort); } catch (_e) {}
            item.onAbort = null;
          }
        }
      };
      if (signal) {
        item.onAbort = function () {
          if (item.cancelled) return;
          item.cancelled = true;
          var bkt = state.contBuckets[item.priority];
          var idx = bkt.indexOf(item);
          if (idx >= 0) bkt.splice(idx, 1);
          item.cleanup();
          var r2 = signal.reason !== undefined
            ? signal.reason
            : _makeDomError('The task was aborted.', 'AbortError');
          reject(r2);
        };
        signal.addEventListener('abort', item.onAbort, { once: true });
      }
      state.contBuckets[priority].push(item);
      self._zwSchedulePump();
    });
  };
  try { Object.defineProperty(Scheduler.prototype.yield, 'name', { value: 'yield', configurable: true }); } catch (_e) {}

  if (typeof Symbol === 'function' && Symbol.toStringTag) {
    Object.defineProperty(Scheduler.prototype, Symbol.toStringTag, {
      value: 'Scheduler', writable: false, enumerable: false, configurable: true
    });
  }
  Object.defineProperty(Scheduler, 'prototype', {
    writable: false, enumerable: false, configurable: false
  });
  Object.defineProperty(globalThis, 'Scheduler', {
    value: Scheduler, writable: true, enumerable: false, configurable: true
  });

  // 供 DedicatedWorker 创建独立 Scheduler 实例
  Object.defineProperty(globalThis, '__zwCreateScheduler', {
    value: _createSchedulerInstance, writable: true, enumerable: false, configurable: true
  });

  // [Replaceable] readonly attribute Scheduler scheduler (WindowOrWorkerGlobalScope)
  var _winScheduler = _createSchedulerInstance();
  var _schedGet = function () {
    return _winScheduler;
  };
  var _schedSet = function (v) {
    Object.defineProperty(this, 'scheduler', {
      value: v, writable: true, enumerable: true, configurable: true
    });
  };
  Object.defineProperty(_schedGet, 'name', { value: 'get scheduler', configurable: true });
  Object.defineProperty(_schedSet, 'name', { value: 'set scheduler', configurable: true });
  Object.defineProperty(globalThis, 'scheduler', {
    enumerable: true, configurable: true, get: _schedGet, set: _schedSet
  });
})();
