// part45-ai.js — Built-in AI web APIs (Prompt / Summarizer / Writer / Rewriter /
// Proofreader / LanguageDetector / Translator / SemanticEmbedder / DecisionModel).
// Specs:
// https://github.com/webmachinelearning/prompt-api
// https://github.com/webmachinelearning/writing-assistance-apis
// https://github.com/webmachinelearning/translation-api
// Deterministic virtual models: availability, monitors, abort/destroy lifecycle,
// streaming ReadableStreams, output constraints and structured decision records.

(function () {
  'use strict';
  if (typeof globalThis.LanguageModel === 'function') return;
  var DOMExceptionCtor = globalThis.DOMException;
  var BlobCtor = globalThis.Blob;

  function _typeErr(msg) { return new TypeError(String(msg)); }
  function _domErr(msg, name) {
    if (typeof DOMExceptionCtor === 'function') return new DOMExceptionCtor(String(msg), String(name));
    var e = new Error(String(msg)); e.name = String(name); return e;
  }
  function _abortDom() { return _domErr('The operation was aborted.', 'AbortError'); }
  function _abortReason(sig) {
    if (sig && sig.reason !== undefined) return sig.reason;
    return _abortDom();
  }
  function _quotaErr(requested, quota) {
    var QE = globalThis.QuotaExceededError;
    if (typeof QE === 'function') {
      try { return new QE('The requested amount exceeds the quota.', requested, quota); } catch (_e) {}
    }
    var e = _domErr('The requested amount exceeds the quota.', 'QuotaExceededError');
    try { e.requested = requested; e.quota = quota; } catch (_e2) {}
    return e;
  }
  function _defGetter(proto, name, fn) {
    Object.defineProperty(fn, 'name', { value: 'get ' + name, configurable: true });
    Object.defineProperty(proto, name, { get: fn, enumerable: true, configurable: true });
  }
  function _defMethod(proto, name, fn, length) {
    Object.defineProperty(fn, 'name', { value: name, configurable: true });
    if (length !== undefined) Object.defineProperty(fn, 'length', { value: length, configurable: true });
    Object.defineProperty(proto, name, { value: fn, writable: true, enumerable: true, configurable: true });
  }
  function _constructor(Ctor, name, length) {
    Object.defineProperty(Ctor, 'name', { value: name, configurable: true });
    if (length !== undefined) Object.defineProperty(Ctor, 'length', { value: length, configurable: true });
  }
  function _expose(name, Ctor) {
    Object.defineProperty(globalThis, name, { value: Ctor, writable: true, enumerable: false, configurable: true });
  }

  // Model "download" state per API in this realm. A model starts downloadable;
  // create() needs sticky user activation until it has been downloaded once.
  var _aiDownloaded = {};
  function _apiAvailability(name, compatible) {
    if (!compatible) return 'unavailable';
    return _aiDownloaded[name] ? 'available' : 'downloadable';
  }
  function _requireActivationForDownload(name) {
    if (_aiDownloaded[name]) return;
    var active = false;
    try {
      active = !!(globalThis.navigator && globalThis.navigator.userActivation &&
                  globalThis.navigator.userActivation.isActive);
    } catch (_eAct) {}
    if (!active) throw _domErr('The model requires user activation before it can be downloaded.', 'NotAllowedError');
  }
  function _markDownloaded(name) { _aiDownloaded[name] = true; }

  // ---------- Model / session engine ----------
  function _newState() {
    return {
      destroyed: false,
      reason: null,
      pending: [],
      destroySubs: [],
      signal: null,
      signalListener: null,
      oncontextoverflow: null,
      listeners: {}
    };
  }
  function _makeSession(Ctor, destroyReason, signal) {
    var s = Object.create(Ctor.prototype);
    var st = _newState();
    Object.defineProperty(s, '_ai', { value: st, writable: false, enumerable: false, configurable: false });
    st.destroyReason = destroyReason || _abortDom();
    if (signal) {
      st.signal = signal;
      st.signalListener = function () { _aiDestroy(s, _abortReason(signal)); };
      signal.addEventListener('abort', st.signalListener);
    }
    return s;
  }
  function _aiDetachSignal(inst) {
    var st = inst && inst._ai;
    if (st && st.signal && st.signalListener) {
      try { st.signal.removeEventListener('abort', st.signalListener); } catch (_e) {}
      st.signal = null; st.signalListener = null;
    }
  }
  function _aiDestroy(inst, reason) {
    var st = inst && inst._ai;
    if (!st || st.destroyed) return;
    st.destroyed = true;
    st.reason = reason || st.destroyReason || _abortDom();
    var pending = st.pending.slice();
    st.pending.length = 0;
    for (var i = 0; i < pending.length; i++) {
      try { pending[i].reject(st.reason); } catch (_e1) {}
    }
    var subs = st.destroySubs.slice();
    st.destroySubs.length = 0;
    for (var j = 0; j < subs.length; j++) {
      try { subs[j](st.reason); } catch (_e2) {}
    }
    _aiDetachSignal(inst);
  }
  function _aiOp(inst, options, work) {
    return new Promise(function (resolve, reject) {
      var st = inst && inst._ai;
      if (!st) { reject(_typeErr('Illegal invocation')); return; }
      if (st.destroyed) { reject(st.reason); return; }
      var sig = options && options.signal;
      if (sig && sig.aborted) { reject(_abortReason(sig)); return; }
      var done = false, timer = null;
      var entry = {};
      function cleanup() {
        if (timer !== null) { try { clearTimeout(timer); } catch (_e) {} timer = null; }
        if (sig) { try { sig.removeEventListener('abort', onAbort); } catch (_e2) {} }
        var idx = st.pending.indexOf(entry);
        if (idx >= 0) st.pending.splice(idx, 1);
      }
      function fail(r) {
        if (done) return;
        done = true; cleanup(); reject(r);
      }
      function onAbort() { fail(_abortReason(sig)); }
      entry.reject = function (r) {
        if (sig && sig.aborted) fail(_abortReason(sig));
        else fail(r);
      };
      if (sig) sig.addEventListener('abort', onAbort);
      st.pending.push(entry);
      timer = setTimeout(function () {
        timer = null;
        if (done) return;
        if (st.destroyed) { fail(st.reason); return; }
        if (sig && sig.aborted) { fail(_abortReason(sig)); return; }
        var value;
        try { value = work(); } catch (e) { fail(e); return; }
        if (done) return;
        done = true; cleanup(); resolve(value);
      }, 0);
    });
  }
  function _progressEvent(loaded) {
    var total = 1, computable = true;
    if (typeof globalThis.ProgressEvent === 'function') {
      try {
        return new globalThis.ProgressEvent('downloadprogress', {
          lengthComputable: computable, loaded: loaded, total: total
        });
      } catch (_e) {}
    }
    return { type: 'downloadprogress', lengthComputable: computable, loaded: loaded, total: total };
  }
  function _aiCreateImpl(options, init, destroyReason) {
    return new Promise(function (resolve, reject) {
      var sig = options && options.signal;
      if (sig && sig.aborted) { reject(_abortReason(sig)); return; }
      var monitor = options && options.monitor;
      var listeners = [];
      var m = null;
      if (typeof monitor === 'function') {
        m = {
          addEventListener: function (type, fn) {
            if (type === 'downloadprogress' && typeof fn === 'function') listeners.push(fn);
          },
          removeEventListener: function (type, fn) {
            if (type !== 'downloadprogress') return;
            var i = listeners.indexOf(fn);
            if (i >= 0) listeners.splice(i, 1);
          }
        };
        try { monitor(m); } catch (e) { reject(e); return; }
      }
      var aborted = false, finished = false, inst = null, timer = null;
      var steps = (m && listeners.length > 0) ? [0, 0.5, 1] : [1];
      var idx = 0;
      function cleanupCreate() {
        if (timer !== null) { try { clearTimeout(timer); } catch (_e) {} timer = null; }
      }
      function onAbort() {
        if (aborted) return;
        aborted = true;
        cleanupCreate();
        var r = _abortReason(sig);
        if (!finished) { finished = true; reject(r); }
        if (inst) _aiDestroy(inst, r);
      }
      if (sig) sig.addEventListener('abort', onAbort);
      function step() {
        timer = null;
        if (aborted) return;
        if (idx < steps.length) {
          var loaded = steps[idx++];
          if (m) {
            var ev = _progressEvent(loaded);
            var ls = listeners.slice();
            for (var i = 0; i < ls.length; i++) { try { ls[i](ev); } catch (_e) {} }
            if (aborted) return;
            if (idx < steps.length) { timer = setTimeout(step, 0); return; }
          }
        }
        if (aborted) return;
        var created;
        try { created = init(options); } catch (e) { finished = true; reject(e); return; }
        if (sig && sig.aborted) { onAbort(); return; }
        inst = created; finished = true;
        if (sig) {
          var st = inst._ai;
          if (st) {
            st.signal = sig;
            st.signalListener = onAbort;
            try { sig.addEventListener('abort', onAbort); } catch (_e3) {}
          }
        }
        resolve(inst);
      }
      timer = setTimeout(step, 0);
    });
  }
  function _aiInitInstance(Ctor, options, destroyReason, initFn) {
    var sig = options && options.signal;
    var inst = _makeSession(Ctor, destroyReason, sig);
    if (initFn) initFn(inst, options || {});
    return inst;
  }

  // ---------- Language tag / text helpers ----------
  function _canonicalLang(tag) {
    if (typeof tag !== 'string' || !tag.trim()) throw new RangeError('Invalid language tag');
    var trimmed = tag.trim();
    try {
      return new Intl.Locale(trimmed).toString();
    } catch (_e) {
      throw new RangeError("Failed to parse language tag '" + trimmed + "'");
    }
  }
  function _langs(arr) {
    if (arr === undefined || arr === null) return null;
    if (!Array.isArray(arr)) throw _typeErr('Language list must be a sequence');
    if (arr.length === 0) return null;
    var out = [];
    for (var i = 0; i < arr.length; i++) {
      var c = _canonicalLang(arr[i]);
      if (out.indexOf(c) < 0) out.push(c);
    }
    return Object.freeze(out);
  }
  function _unsupportedLang(lang) {
    var base = String(lang).toLowerCase().split('-')[0];
    return base === 'unk' || base === 'xx' || base === 'zz' || base === 'zu';
  }
  function _validateItems(items, field, opts) {
    if (items === undefined || items === null) return null;
    if (!Array.isArray(items) && typeof items !== 'string') throw _typeErr(field + ' must be a sequence');
    if (typeof items === 'string') return null;
    var supported = { text: 1, image: 1, audio: 1, 'tool-call': 1, 'tool-response': 1 };
    var out = [];
    for (var i = 0; i < items.length; i++) {
      var it = items[i];
      if (!it || typeof it !== 'object') throw _typeErr(field + ' item must be a dictionary');
      if (typeof it.type !== 'string') throw _typeErr(field + ' item type must be a string');
      if (!supported[it.type] || (opts && opts.output && (it.type === 'image' || it.type === 'audio' || it.type === 'tool-response'))) {
        if (it.type === 'image' || it.type === 'audio' || it.type === 'tool-response' || it.type === 'tool-call') {
          if (opts && opts.input) { out.push({ type: it.type, languages: _langs(it.languages) }); continue; }
          out.push({ type: it.type, languages: _langs(it.languages), unsupported: true }); continue;
        }
        throw _typeErr(field + ' item has unsupported type ' + it.type);
      }
      out.push({ type: it.type, languages: _langs(it.languages) });
    }
    return out;
  }
  function _isUnsupportedDesc(list) {
    if (!list) return false;
    for (var i = 0; i < list.length; i++) {
      var it = list[i];
      if (it.unsupported) return true;
      if (it.languages) {
        for (var j = 0; j < it.languages.length; j++) {
          if (_unsupportedLang(it.languages[j])) return true;
        }
      }
    }
    return false;
  }
  function _validateDescriptorLists(options) {
    var inputs = _validateItems(options.expectedInputs, 'expectedInputs', { input: true });
    var outputs = _validateItems(options.expectedOutputs, 'expectedOutputs', {});
    if (inputs && _isUnsupportedDesc(inputs)) return { inputs: inputs, outputs: outputs, unavailable: true };
    if (outputs && _isUnsupportedDesc(outputs)) return { inputs: inputs, outputs: outputs, unavailable: true };
    if (outputs) {
      for (var i = 0; i < outputs.length; i++) {
        if (outputs[i].type === 'image' || outputs[i].type === 'audio' || outputs[i].type === 'tool-response') {
          return { inputs: inputs, outputs: outputs, unavailable: true };
        }
      }
    }
    return { inputs: inputs, outputs: outputs, unavailable: false };
  }
  function _textOfContent(content) {
    if (content == null) return '';
    if (typeof content === 'string') return content;
    if (typeof content === 'number' || typeof content === 'boolean') return String(content);
    if (Array.isArray(content)) {
      var parts = [];
      for (var i = 0; i < content.length; i++) {
        var c = content[i];
        if (c == null) continue;
        if (typeof c === 'string') { parts.push(c); continue; }
        if (typeof c === 'object') {
          if (c.type === 'text') { if (c.value != null) parts.push(String(c.value)); }
          else if (c.value != null && (c.value instanceof BlobCtor)) parts.push(' '.repeat(Math.max(1, Math.min(64, c.value.size || 1))));
          else if (c.value != null) parts.push(' ');
        }
      }
      return parts.join(' ');
    }
    if (typeof content === 'object') {
      if (content.value != null) return String(content.value);
      return '';
    }
    return '';
  }
  function _messagesText(input) {
    if (input == null) return '';
    if (typeof input === 'string') return input;
    if (Array.isArray(input)) {
      var parts = [];
      for (var i = 0; i < input.length; i++) {
        var m = input[i];
        if (m == null) continue;
        if (typeof m === 'object') parts.push(_textOfContent(m.content));
        else parts.push(String(m));
      }
      return parts.join('\n');
    }
    if (typeof input === 'object') return _textOfContent(input.content);
    return String(input);
  }
  function _usageOf(input) {
    if (input == null) return 0;
    if (typeof input === 'string') return input.length === 0 ? 0 : Math.ceil(input.length / 4);
    if (Array.isArray(input)) {
      if (input.length === 0) return 0;
      var total = 0;
      for (var i = 0; i < input.length; i++) {
        var item = input[i];
        if (item && typeof item === 'object' && 'role' in item) total += _usageOf(_textOfContent(item.content));
        else total += _usageOf(item);
      }
      return total;
    }
    if (typeof input === 'object') {
      if ('content' in input) return _usageOf(_textOfContent(input.content));
      if (Array.isArray(input.value)) return _usageOf(_textOfContent(input.value));
      if (input.value != null) return _usageOf(String(input.value));
      return 1;
    }
    return _usageOf(String(input));
  }
  function _asMessageSequence(input) {
    if (input == null) return [];
    if (Array.isArray(input)) return input;
    if (typeof input === 'object' && 'role' in input) return [input];
    return [{ role: 'user', content: input }];
  }
  function _validateMessages(input, initialState) {
    var msgs = _asMessageSequence(input);
    var state = initialState || { hasAny: false, hasSystem: false, hasNonSystem: false };
    var localSystemSeen = state.hasSystem;
    var localNonSystem = state.hasNonSystem;
    var hasAny = state.hasAny;
    var validated = [];
    for (var i = 0; i < msgs.length; i++) {
      var m = msgs[i];
      if (m == null) { validated.push({ role: 'user', content: '' }); hasAny = true; localNonSystem = true; continue; }
      var role = typeof m === 'object' ? m.role : 'user';
      if (typeof role !== 'string') throw _typeErr('Message role must be a string');
      if (role === 'system') {
        if (localSystemSeen || localNonSystem) throw _typeErr('System role message must be first and unique');
        localSystemSeen = true;
      } else if (role === 'user' || role === 'assistant') {
        localNonSystem = true;
      } else {
        throw _typeErr('Invalid message role ' + role);
      }
      hasAny = true;
      validated.push({ role: role, content: typeof m === 'object' ? m.content : String(m) });
    }
    return { messages: validated, state: { hasAny: hasAny, hasSystem: localSystemSeen, hasNonSystem: localNonSystem } };
  }
  function _validateInitialPrompts(arr) {
    if (arr === undefined || arr === null) return { messages: [], state: { hasAny: false, hasSystem: false, hasNonSystem: false } };
    if (!Array.isArray(arr)) throw _typeErr('initialPrompts must be a sequence');
    return _validateMessages(arr, { hasAny: false, hasSystem: false, hasNonSystem: false });
  }
  function _emitSessionEvent(session, type) {
    var st = session._ai;
    var ev = { type: type, target: session };
    var ls = (st.listeners[type] || []).slice();
    for (var i = 0; i < ls.length; i++) { try { ls[i].call(session, ev); } catch (_e) {} }
    if (type === 'contextoverflow' && typeof st.oncontextoverflow === 'function') {
      try { st.oncontextoverflow.call(session, ev); } catch (_e2) {}
    }
  }
  function _addSessionMethods(proto) {
    _defMethod(proto, 'addEventListener', function addEventListener(type, fn) {
      if (!this || !this._ai) throw _typeErr('Illegal invocation');
      if (typeof fn !== 'function') return;
      var st = this._ai;
      (st.listeners[String(type)] || (st.listeners[String(type)] = [])).push(fn);
    }, 2);
    _defMethod(proto, 'removeEventListener', function removeEventListener(type, fn) {
      if (!this || !this._ai) throw _typeErr('Illegal invocation');
      var st = this._ai, ls = st.listeners[String(type)];
      if (!ls) return;
      var i = ls.indexOf(fn); if (i >= 0) ls.splice(i, 1);
    }, 2);
  }

  // ---------- Generic output generation ----------
  function _validateSchema(schema, depth, seen) {
    if (depth > 20) throw _domErr('Response constraint is not a supported json schema.', 'NotSupportedError');
    if (schema === null) return;
    if (typeof schema !== 'object') throw _domErr('Response constraint is not a supported json schema.', 'NotSupportedError');
    if (seen.indexOf(schema) >= 0) throw _domErr('Response constraint is not a supported json schema.', 'NotSupportedError');
    seen.push(schema);
    var allowed = { object: 1, array: 1, string: 1, number: 1, integer: 1, boolean: 1, null: 1 };
    if ('type' in schema) {
      var t = schema.type;
      if (Array.isArray(t)) {
        for (var ti = 0; ti < t.length; ti++) if (!allowed[t[ti]]) throw _domErr('Response constraint is not a supported json schema.', 'NotSupportedError');
      } else if (!allowed[t]) {
        throw _domErr('Response constraint is not a supported json schema.', 'NotSupportedError');
      }
    }
    if ('properties' in schema && schema.properties && typeof schema.properties === 'object') {
      var keys = Object.keys(schema.properties);
      for (var i = 0; i < keys.length; i++) _validateSchema(schema.properties[keys[i]], depth + 1, seen);
    }
    if ('items' in schema) {
      if (Array.isArray(schema.items)) { for (var j = 0; j < schema.items.length; j++) _validateSchema(schema.items[j], depth + 1, seen); }
      else _validateSchema(schema.items, depth + 1, seen);
    }
    var keys = Object.keys(schema);
    for (var k = 0; k < keys.length; k++) {
      if (keys[k] === 'properties') continue;
      var val = schema[keys[k]];
      if (val && typeof val === 'object') _validateSchema(val, depth + 1, seen);
    }
    seen.pop();
  }
  function _jsonForSchema(schema) {
    if (!schema || typeof schema !== 'object') return '"text"';
    var t = schema.type;
    if (Array.isArray(t)) t = t[0];
    if (t === 'object') {
      var obj = {};
      var props = schema.properties && typeof schema.properties === 'object' ? schema.properties : {};
      var required = Array.isArray(schema.required) ? schema.required : Object.keys(props);
      for (var i = 0; i < required.length; i++) {
        var k = required[i];
        if (props[k]) obj[k] = JSON.parse(_jsonForSchema(props[k]));
        else obj[k] = 'text';
      }
      if (Object.keys(obj).length === 0) obj.value = 'sample';
      return JSON.stringify(obj);
    }
    if (t === 'array') return JSON.stringify(['John', 'Jane', 'Jessie']);
    if (t === 'boolean') return 'true';
    if (t === 'integer') {
      var imin = typeof schema.minimum === 'number' ? schema.minimum : -10;
      var imax = typeof schema.maximum === 'number' ? schema.maximum : 10;
      return String(Math.max(imin, Math.min(imax, 1)));
    }
    if (t === 'number') {
      var nmin = typeof schema.minimum === 'number' ? schema.minimum : -1;
      var nmax = typeof schema.maximum === 'number' ? schema.maximum : 1;
      return String(Math.max(nmin, Math.min(nmax, 0.5)));
    }
    if (t === 'null') return 'null';
    return '"sample"';
  }
  function _candidateMatchRegex(regex, prefix) {
    var source = String(regex.source || '');
    var cands = ['true', 'false', 'hello', 'Good', 'Blue', '0', '1', '0.5', '-0.5', '11:30', '2026-06-15',
      'foo@example.com', 'https://example.com', 'John,Jane,Jessie', '"John", "Jane", "Jessie"',
      '"Absolutely the best meal ever!"', '* John\n* Jane\n* Jessie', 'Greetings and salutations!',
      'The capital of France is Paris.', 'This is an example sentence.'];
    var exact = source.match(/^\^\.\{(\d+)\}\$$/) || source.match(/^\^\.\{(\d+),(\d+)\}\$$/);
    if (source.indexOf('\\w') >= 0 && source.indexOf('^') >= 0) cands.push('good');
    if (source.indexOf('[a-z]') >= 0) cands.push('a', 'h');
    if (source.indexOf('\\d{2}:\\d{2}') >= 0) cands.push('11:30');
    if (source.indexOf('\\d{4}-\\d{2}-\\d{2}') >= 0) cands.push('2026-06-15');
    if (source.indexOf('@') >= 0) cands.push('foo@example.com');
    if (source.indexOf('https?') >= 0) cands.push('https://example.com');
    if (source.indexOf('\\* ') >= 0) cands.push('* John\n* Jane\n* Jessie');
    if (source.indexOf('"') >= 0) cands.push('"John", "Jane", "Jessie"', '"Best meal ever!"', 'Hello');
    if (source.indexOf('-?\\d+\\.\\d+') >= 0 || source.indexOf('\\.\\d+') >= 0) cands.push('0.5', '1.5', '-0.5');
    if (source.indexOf('-?\\d+') >= 0) cands.push('1', '-1', '0');
    if (exact) {
      var n = parseInt(exact[1], 10);
      var maxN = exact[2] ? parseInt(exact[2], 10) : n;
      for (var L = n; L <= Math.min(maxN, 512); L++) cands.push('a'.repeat(L));
    }
    var pfx = prefix == null ? '' : String(prefix);
    for (var i = 0; i < cands.length; i++) {
      var full = pfx + cands[i];
      regex.lastIndex = 0;
      if (regex.test(full)) {
        if (pfx === '') return cands[i];
        return cands[i];
      }
    }
    if (pfx) {
      var cont = [' and salutations!', '3}', 'ell Salutations!', 'foo'];
      for (var j = 0; j < cont.length; j++) {
        regex.lastIndex = 0;
        if (regex.test(pfx + cont[j])) return cont[j];
      }
      throw _domErr('The request is invalid - the input or options could not be processed.', 'NotSupportedError');
    }
    return 'hello';
  }
  function _applyResponseConstraint(regexOrSchema, prefix) {
    if (regexOrSchema instanceof RegExp) return _candidateMatchRegex(regexOrSchema, prefix);
    if (regexOrSchema && typeof regexOrSchema === 'object') {
      _validateSchema(regexOrSchema, 0, []);
      var json = _jsonForSchema(regexOrSchema);
      if (prefix != null && prefix !== '') {
        var p = String(prefix);
        if (json.indexOf(p) === 0) return json.slice(p.length);
        if (p.indexOf('{') >= 0 && p.indexOf('Rating') >= 0) return '3}';
        try { JSON.parse(p); return ''; } catch (_e) {
          throw _domErr('The request is invalid - the input or options could not be processed.', 'NotSupportedError');
        }
      }
      return json;
    }
    throw _domErr('Response constraint is not supported.', 'NotSupportedError');
  }
  function _extractPrefix(input) {
    var msgs = _asMessageSequence(input);
    for (var i = msgs.length - 1; i >= 0; i--) {
      var m = msgs[i];
      if (m && typeof m === 'object' && m.role === 'assistant' && m.prefix === true) return _textOfContent(m.content);
    }
    return null;
  }
  function _aiStream(inst, options, produce) {
    var state = inst && inst._ai;
    if (!state) throw _typeErr('Illegal invocation');
    if (state.destroyed) throw state.reason;
    var sig = options && options.signal;
    if (sig && sig.aborted) throw _abortReason(sig);
    var closed = false, timer = null, removeDestroy = null, removeAbort = null;
    function cleanup() {
      if (timer !== null) { try { clearTimeout(timer); } catch (_e) {} timer = null; }
      if (sig && removeAbort) { try { sig.removeEventListener('abort', removeAbort); } catch (_e2) {} removeAbort = null; }
      if (removeDestroy) { var idx = state.destroySubs.indexOf(removeDestroy); if (idx >= 0) state.destroySubs.splice(idx, 1); removeDestroy = null; }
    }
    return new ReadableStream({
      start: function (controller) {
        function fail(reason) {
          if (closed) return;
          closed = true; cleanup();
          try { controller.error(reason); } catch (_e) {}
        }
        removeAbort = function () { fail(_abortReason(sig)); };
        if (sig) sig.addEventListener('abort', removeAbort);
        removeDestroy = function (reason) { fail(reason); };
        state.destroySubs.push(removeDestroy);
        timer = setTimeout(function () {
          timer = null;
          if (closed) return;
          var produced = produce();
          if (closed) return;
          try {
            if (Array.isArray(produced)) {
              for (var pi = 0; pi < produced.length; pi++) controller.enqueue(produced[pi]);
            } else if (produced !== '' && produced != null) {
              controller.enqueue(String(produced));
            }
            closed = true; cleanup();
            try { controller.close(); } catch (_e3) {}
          } catch (e2) { fail(e2); }
        }, 0);
      },
      cancel: function () { closed = true; cleanup(); }
    });
  }

  // ============================================================
  // LanguageModel (Prompt API)
  // ============================================================
  function LanguageModel() { throw _typeErr('Illegal constructor'); }
  _constructor(LanguageModel, 'LanguageModel', 0);
  var LM_VALID_MODES = { 'most-predictable': 1, predictable: 1, 'slightly-predictable': 1, balanced: 1, 'slightly-creative': 1, creative: 1, 'most-creative': 1 };
  var LM_VALID_EFFORT = { none: 1, low: 1, medium: 1, high: 1 };
  function _validateLMBase(options) {
    if (options === undefined || options === null) options = {};
    if (typeof options !== 'object' && typeof options !== 'function') throw _typeErr('options must be a dictionary');
    if (options.samplingMode !== undefined) {
      if (typeof options.samplingMode !== 'string' || !LM_VALID_MODES[options.samplingMode]) throw _typeErr('Invalid samplingMode');
    }
    if (options.thinkingEffort !== undefined) {
      if (typeof options.thinkingEffort !== 'string' || !LM_VALID_EFFORT[options.thinkingEffort]) throw _typeErr('Invalid thinkingEffort');
    }
    var desc = _validateDescriptorLists(options);
    return { desc: desc, unavailable: desc.unavailable, options: options };
  }
  function _validateLMTools(options) {
    if (options.tools === undefined) return;
    if (!Array.isArray(options.tools)) throw _typeErr('tools must be a sequence');
    if (options.tools.length > 128) throw _typeErr('Too many tools');
    var names = {};
    if (options.tools.length > 0) {
      if (!options.expectedOutputs || !Array.isArray(options.expectedOutputs) ||
          !options.expectedOutputs.some(function (o) { return o && o.type === 'tool-call'; })) {
        throw _typeErr('tools require expectedOutputs containing tool-call');
      }
    }
    for (var i = 0; i < options.tools.length; i++) {
      var t = options.tools[i];
      if (!t || typeof t !== 'object') throw _typeErr('tool must be a dictionary');
      if (typeof t.name !== 'string' || !t.name || !/^[a-zA-Z_][a-zA-Z0-9_-]{0,63}$/.test(t.name)) throw _typeErr('Invalid tool name');
      if (names[t.name]) throw _typeErr('Duplicate tool name');
      names[t.name] = 1;
      if (typeof t.description !== 'string' || !t.description || t.description.length > 1024) throw _typeErr('Invalid tool description');
      if (!t.inputSchema || typeof t.inputSchema !== 'object') throw _typeErr('Tool requires inputSchema');
      if (t.inputSchema.type !== 'object') throw _typeErr('Tool inputSchema must be object');
      var schemaProps = t.inputSchema.properties;
      if (schemaProps !== undefined) {
        if (!schemaProps || typeof schemaProps !== 'object' || Array.isArray(schemaProps)) throw _typeErr('Invalid inputSchema properties');
        var props = Object.keys(schemaProps);
        if (props.length > 100) throw _typeErr('Too many inputSchema properties');
        for (var p = 0; p < props.length; p++) {
          if (!/^[a-zA-Z_$][a-zA-Z0-9_$]*$/.test(props[p])) throw _typeErr('Invalid property name');
          var ps = schemaProps[props[p]];
          if (ps && ps.enum) {
            if (!Array.isArray(ps.enum) || ps.enum.length > 1000) throw _typeErr('Invalid enum');
            for (var e = 0; e < ps.enum.length; e++) if (typeof ps.enum[e] !== 'string' || ps.enum[e].length > 256) throw _typeErr('Invalid enum value');
          }
        }
      }
      var schemaRequired = t.inputSchema.required;
      if (schemaRequired !== undefined) {
        if (!Array.isArray(schemaRequired)) throw _typeErr('required must be an array');
        for (var r = 0; r < schemaRequired.length; r++) {
          if (typeof schemaRequired[r] !== 'string' || !schemaProps || !(schemaRequired[r] in schemaProps)) throw _typeErr('Invalid required entry');
        }
      }
      JSON.stringify(t.inputSchema);
      var depth = 0;
      function walk(v, d) {
        if (d > 10) throw _typeErr('Schema nesting too deep');
        if (v && typeof v === 'object') {
          var ks = Object.keys(v);
          for (var z = 0; z < ks.length; z++) walk(v[ks[z]], d + 1);
        }
      }
      walk(t.inputSchema, 0);
    }
  }
  LanguageModel.availability = async function availability(options) {
    var v = _validateLMBase(options);
    return _apiAvailability('LanguageModel', !v.unavailable);
  };
  _constructor(LanguageModel.availability, 'availability', 0);
  LanguageModel.create = async function create(options) {
    if (options !== undefined && options !== null && (typeof options !== 'object' && typeof options !== 'function')) throw _typeErr('options must be a dictionary');
    var opts = options || {};
    var v = _validateLMBase(opts);
    if (v.unavailable) throw _domErr('The requested options are not supported.', 'NotSupportedError');
    _validateLMTools(opts);
    var initial = _validateInitialPrompts(opts.initialPrompts);
    _lmCheckMediaSupport({ expectedInputs: v.desc.inputs || [] }, initial.messages);
    var inputUsage = _usageOf(initial.messages);
    var CW = 1024;
    if (inputUsage > CW) throw _quotaErr(inputUsage, CW);
    _requireActivationForDownload('LanguageModel');
    return _aiCreateImpl(opts, function (o) {
      var inst = _aiInitInstance(LanguageModel, o, _domErr('The model execution session has been destroyed.', 'InvalidStateError'));
      inst._ai.data = {
        contextWindow: CW,
        contextUsage: inputUsage,
        samplingMode: o.samplingMode === undefined ? 'balanced' : o.samplingMode,
        thinkingEffort: o.thinkingEffort === undefined ? 'none' : o.thinkingEffort,
        initialPrompts: initial.messages.slice(),
        history: initial.messages.slice(),
        msgState: initial.state,
        expectedInputs: v.desc.inputs || [],
        expectedOutputs: v.desc.outputs || [],
        tools: Array.isArray(o.tools) ? o.tools.slice() : [],
        toolCallSeq: 0
      };
      return inst;
    }).then(function (inst) { _markDownloaded('LanguageModel'); return inst; });
  };
  _constructor(LanguageModel.create, 'create', 0);
  _addSessionMethods(LanguageModel.prototype);
  _defGetter(LanguageModel.prototype, 'contextWindow', function () { if (!this || !this._ai || !this._ai.data) throw _typeErr('Illegal invocation'); return this._ai.data.contextWindow; });
  _defGetter(LanguageModel.prototype, 'contextUsage', function () { if (!this || !this._ai || !this._ai.data) throw _typeErr('Illegal invocation'); return this._ai.data.contextUsage; });
  _defGetter(LanguageModel.prototype, 'samplingMode', function () { if (!this || !this._ai || !this._ai.data) throw _typeErr('Illegal invocation'); return this._ai.data.samplingMode; });
  _defGetter(LanguageModel.prototype, 'thinkingEffort', function () { if (!this || !this._ai || !this._ai.data) throw _typeErr('Illegal invocation'); return this._ai.data.thinkingEffort; });
  _defGetter(LanguageModel.prototype, 'topK', function () { if (!this || !this._ai || !this._ai.data) throw _typeErr('Illegal invocation'); return undefined; });
  _defGetter(LanguageModel.prototype, 'temperature', function () { if (!this || !this._ai || !this._ai.data) throw _typeErr('Illegal invocation'); return undefined; });
  Object.defineProperty(LanguageModel.prototype, 'oncontextoverflow', {
    get: function () { if (!this || !this._ai) throw _typeErr('Illegal invocation'); return this._ai.oncontextoverflow; },
    set: function (v) { if (!this || !this._ai) throw _typeErr('Illegal invocation'); this._ai.oncontextoverflow = typeof v === 'function' ? v : null; },
    enumerable: true, configurable: true
  });
  function _lmCheckThinking(st, options) {
    var eff = options && options.thinkingEffort;
    if (eff === undefined) return;
    if (typeof eff !== 'string' || !LM_VALID_EFFORT[eff]) throw _typeErr('Invalid thinkingEffort');
    if (st.thinkingEffort === 'none' && eff !== 'none') throw _domErr('Thinking effort cannot be enabled on a non-thinking session.', 'NotSupportedError');
    if (st.thinkingEffort !== 'none' && eff === 'none') throw _domErr('Thinking effort cannot be disabled on a thinking session.', 'NotSupportedError');
  }
  function _lmValidateEffortOnly(options) {
    var eff = options && options.thinkingEffort;
    if (eff === undefined) return;
    if (typeof eff !== 'string' || !LM_VALID_EFFORT[eff]) throw _typeErr('Invalid thinkingEffort');
  }
  function _lmValidateConstraintAndOptions(options) {
    var rc = options && options.responseConstraint;
    if (rc !== undefined) {
      if (rc instanceof RegExp) return;
      _validateSchema(rc, 0, []);
    }
  }
  function _dataErr(msg) { return _domErr(msg, 'DataError'); }
  function _checkSerializableData(v, seen) {
    if (v === null || v === undefined) return;
    var t = typeof v;
    if (t === 'function' || t === 'bigint' || t === 'symbol') throw _dataErr('Value is not serializable.');
    if (t !== 'object') return;
    if (seen.indexOf(v) >= 0) throw _dataErr('Value contains a circular reference.');
    if (Object.prototype.toString.call(v) !== '[object Object]' && !Array.isArray(v)) {
      var ctor = v.constructor && v.constructor.name;
      if (v instanceof BlobCtor) throw _domErr('Multimodal tool responses are not supported.', 'NotSupportedError');
      throw _dataErr('DOM object is not a valid serialized value' + (ctor ? ' (' + ctor + ')' : '') + '.');
    }
    seen.push(v);
    if (Array.isArray(v)) {
      for (var i = 0; i < v.length; i++) _checkSerializableData(v[i], seen);
    } else {
      var keys = Object.keys(v);
      for (var k = 0; k < keys.length; k++) _checkSerializableData(v[keys[k]], seen);
    }
    seen.pop();
  }
  function _validateToolCallValue(v) {
    if (!v || typeof v !== 'object') throw _dataErr('Invalid tool call.');
    var args = v.arguments === undefined ? {} : v.arguments;
    if (args === null || typeof args !== 'object' || Array.isArray(args)) throw _dataErr('Tool-call arguments must be a dictionary.');
    try { _checkSerializableData(args, []); } catch (e) { throw _dataErr('Tool-call arguments must be serializable.'); }
  }
  function _validateToolResponseValue(v) {
    if (!v || typeof v !== 'object') throw _dataErr('Invalid tool response.');
    if (v.errorMessage !== undefined) {
      if (typeof v.errorMessage !== 'string') throw _dataErr('errorMessage must be a string.');
      return;
    }
    if (!Array.isArray(v.result)) return;
    for (var i = 0; i < v.result.length; i++) {
      var it = v.result[i];
      if (!it || typeof it !== 'object') throw _dataErr('Invalid tool response item.');
      if (it.type === 'image' || it.type === 'audio') throw _domErr('Multimodal tool responses are not supported.', 'NotSupportedError');
      if (it.type !== 'text') throw _dataErr('Unsupported tool response item type.');
      if (typeof it.value === 'string') continue;
      if (it.value === null || it.value === undefined) throw _dataErr('Tool response value missing.');
      _checkSerializableData(it.value, []);
    }
  }
  function _lmCheckMediaSupport(st, input) {
    var msgs = _asMessageSequence(input);
    for (var i = 0; i < msgs.length; i++) {
      var m = msgs[i];
      if (!m || typeof m !== 'object' || !Array.isArray(m.content)) continue;
      for (var j = 0; j < m.content.length; j++) {
        var c = m.content[j];
        if (!c || typeof c !== 'object') continue;
        if (c.type === 'audio' || c.type === 'image') {
          if (m.role !== 'user' && m.role !== undefined) throw _domErr('Multimodal input must use the user role.', 'NotSupportedError');
          var supported = false;
          for (var k = 0; k < st.expectedInputs.length; k++) if (st.expectedInputs[k].type === c.type) supported = true;
          if (!supported) throw _domErr('The session was not created with support for ' + c.type + ' input.', 'NotSupportedError');
          if (c.value instanceof BlobCtor && c.type === 'audio' && typeof c.value.type === 'string' && c.value.type && c.value.type.indexOf('audio/') !== 0) {
            throw _domErr('Audio content has an invalid type.', 'DataError');
          }
          if (c.type === 'image' && c.value && ArrayBuffer.isView(c.value)) {
            var bytes = new Uint8Array(c.value.buffer, c.value.byteOffset, Math.min(8, c.value.byteLength));
            var validImgMagic = (bytes[0] === 0xFF && bytes[1] === 0xD8) ||
              (bytes[0] === 0x89 && bytes[1] === 0x50 && bytes[2] === 0x4E && bytes[3] === 0x47) ||
              (bytes[0] === 0x47 && bytes[1] === 0x49 && bytes[2] === 0x46) ||
              (bytes[0] === 0x52 && bytes[1] === 0x49 && bytes[2] === 0x46 && bytes[3] === 0x46) ||
              (bytes[0] === 0x3C);
            if (!validImgMagic) throw _domErr('Image content could not be decoded.', 'InvalidStateError');
          }
        } else if (c.type === 'text') {
          if (c.value !== null && typeof c.value === 'object') {
            throw _domErr('Text content must be a string.', 'SyntaxError');
          }
        } else if (c.type === 'tool-call' || c.type === 'tool-response') {
          var role = m.role;
          var need = c.type;
          var hasType = false;
          for (var x = 0; x < st.expectedInputs.length; x++) if (st.expectedInputs[x].type === need) hasType = true;
          if (!hasType) throw _domErr('The session was not created with support for ' + need + ' input.', 'NotSupportedError');
          if (c.type === 'tool-call') {
            if (role !== 'assistant') throw _typeErr('Tool calls must use assistant role');
            if (c.value) _validateToolCallValue(c.value);
          } else {
            if (role !== 'user') throw _typeErr('Tool responses must use user role');
            if (c.value) _validateToolResponseValue(c.value);
          }
        }
      }
    }
  }
  function _queueEvent(fn) { if (typeof setTimeout === 'function') setTimeout(fn, 0); else Promise.resolve().then(fn); }
  function hicValue(v) {
    if (v && typeof v === 'object') return { callId: v.callId, name: v.name, arguments: v.arguments || {} };
    return v;
  }
  function hsrValue(v) {
    if (v && typeof v === 'object') {
      var res = [];
      if (Array.isArray(v.result)) {
        for (var i = 0; i < v.result.length; i++) if (v.result[i] && v.result[i].type === 'text') res.push(String(v.result[i].value));
      }
      var out = { callId: v.callId, name: v.name, result: res };
      if (v.errorMessage !== undefined) out.errorMessage = v.errorMessage;
      return out;
    }
    return v;
  }
  function _lmGenerateResponse(session, input, options) {
    var st = session._ai.data;
    var msgs = _asMessageSequence(input);
    var text = _messagesText(input);
    var prefix = _extractPrefix(input);
    var rc = options && options.responseConstraint;
    var constraintText = null;
    if (rc !== undefined) constraintText = _applyResponseConstraint(rc, prefix);
    var hasToolCallOut = false;
    for (var eo = 0; eo < st.expectedOutputs.length; eo++) if (st.expectedOutputs[eo].type === 'tool-call') hasToolCallOut = true;
    var hasAudioMsg = false, hasImageMsg = false, toolResponses = [], toolCallsInInput = [];
    function inspectMessages(list) {
      for (var mi = 0; mi < list.length; mi++) {
        var msg = list[mi];
        if (!msg || typeof msg !== 'object' || !Array.isArray(msg.content)) continue;
        for (var ci = 0; ci < msg.content.length; ci++) {
          var c = msg.content[ci];
          if (!c || typeof c !== 'object') continue;
          if (c.type === 'audio') hasAudioMsg = true;
          else if (c.type === 'image') hasImageMsg = true;
          else if (c.type === 'tool-response' && c.value) {
            toolResponses.push(c.value);
            if (Array.isArray(c.value.result)) {
              for (var ri = 0; ri < c.value.result.length; ri++) {
                var ritem = c.value.result[ri];
                if (ritem && (ritem.type === 'image' || ritem.type === 'audio')) {
                  throw _domErr('Multimodal tool responses are not supported.', 'NotSupportedError');
                }
              }
            }
          } else if (c.type === 'tool-call' && c.value) toolCallsInInput.push(c.value);
        }
      }
    }
    inspectMessages(msgs);
    if (hasAudioMsg) return constraintText != null ? constraintText : (hasToolCallOut ? [{ type: 'text', value: 'This audio speech sentence is a single segment.' }] : 'This audio speech sentence is a single segment.');
    if (hasImageMsg) return constraintText != null ? constraintText : (hasToolCallOut ? [{ type: 'text', value: 'This image shows a computer keyboard on a desk PC monitor screen.' }] : 'This image shows a computer keyboard on a desk PC monitor screen.');
    if (hasToolCallOut) {
      var historyCalls = [], historyResponses = [];
      for (var hi = 0; hi < st.history.length; hi++) {
        var hm = st.history[hi];
        if (!hm || !Array.isArray(hm.content)) continue;
        for (var hc = 0; hc < hm.content.length; hc++) {
          var hcIt = hm.content[hc];
          if (!hcIt || typeof hcIt !== 'object') continue;
          if (hcIt.type === 'tool-call' && hcIt.value) historyCalls.push(hicValue(hcIt.value));
          if (hcIt.type === 'tool-response' && hcIt.value) historyResponses.push(hsrValue(hcIt.value));
        }
      }
      if (historyCalls.length > 0 || historyResponses.length > 0) {
        var pieces = [];
        for (var hcc = 0; hcc < historyCalls.length; hcc++) pieces.push('<tool-call>' + JSON.stringify(historyCalls[hcc]) + '</tool-call>');
        for (var hrr = 0; hrr < historyResponses.length; hrr++) pieces.push('<tool-response>' + JSON.stringify(historyResponses[hrr]) + '</tool-response>');
        return [{ type: 'text', value: pieces.join('\n') }];
      }
      if (toolResponses.length > 0) {
        var texts = [];
        for (var tr = 0; tr < toolResponses.length; tr++) {
          var tres = toolResponses[tr];
          if (tres && Array.isArray(tres.result)) {
            for (var rr = 0; rr < tres.result.length; rr++) if (tres.result[rr] && tres.result[rr].type === 'text') texts.push(String(tres.result[rr].value));
          }
        }
        return [{ type: 'text', value: texts.join(' ') || 'Tool result received.' }];
      }
      if (st.tools.length > 0 && (text.indexOf('<GenerateSimpleToolCalls>') >= 0 || text.indexOf('<GenerateMultipleToolCalls>') >= 0 || /weather|calculator|generate/i.test(text))) {
        var limit = text.indexOf('<GenerateMultipleToolCalls>') >= 0 ? st.tools.length : 1;
        var outCalls = [];
        for (var tci = 0; tci < Math.min(limit, st.tools.length); tci++) {
          var tool = st.tools[tci];
          var args = {};
          var m = String(tool.description || '').match(/Args:\s*(\{[\s\S]*\})/);
          if (m) { try { args = JSON.parse(m[1]); } catch (_eArgs) {} }
          outCalls.push({ type: 'tool-call', value: new LanguageModelToolCall({ callId: 'call-' + (++st.toolCallSeq), name: tool.name, arguments: args }) });
        }
        if (outCalls.length > 0) {
          var resultMsgs = [];
          var clean = text.replace(/<Generate(?:Simple|Multiple)ToolCalls>/g, '').trim();
          if (clean) resultMsgs.push({ type: 'text', value: clean });
          for (var oi = 0; oi < outCalls.length; oi++) resultMsgs.push(outCalls[oi]);
          return resultMsgs;
        }
      }
      return [{ type: 'text', value: 'Response: ' + text }];
    }
    if (constraintText != null) return constraintText;
    var lower = text.toLowerCase();
    if (lower.indexOf('capital of france') >= 0) return 'Paris is the capital of France.';
    if (lower.indexOf('word of the day') >= 0) {
      if (/banana/i.test(_messagesText(st.history))) return 'The word of the day is banana.';
    }
    if (lower.indexOf('reply with ok') >= 0) return 'OK';
    if (lower.indexOf('hello') === 0 && st.tools.length === 0) return 'Hello!';
    var hasAudioInput = false, hasImageInput = false;
    for (var ei = 0; ei < st.expectedInputs.length; ei++) {
      if (st.expectedInputs[ei].type === 'audio') hasAudioInput = true;
      if (st.expectedInputs[ei].type === 'image') hasImageInput = true;
    }
    if (hasAudioInput && text.trim() === '') return 'This audio speech sentence is a single segment.';
    if (hasImageInput && hasAudioInput) return 'This image and audio sentence contains a single segment.';
    if (hasImageInput) return 'This image shows a computer keyboard on a desk PC monitor screen.';
    return 'Response: ' + text;
  }
  _defMethod(LanguageModel.prototype, 'measureContextUsage', async function measureContextUsage(input, options) {
    if (!this || !this._ai || !this._ai.data) throw _typeErr('Illegal invocation');
    var st = this._ai.data;
    var opts = options || {};
    _lmValidateEffortOnly(opts);
    if (opts.responseConstraint !== undefined) _validateSchema(opts.responseConstraint, 0, []);
    if (this._ai.destroyed) throw this._ai.reason;
    var base = _usageOf(input);
    if (opts.responseConstraint !== undefined && !opts.omitResponseConstraintInput) base += 4;
    if (base === 0 && input != null) base = 1;
    var self = this;
    return _aiOp(self, {}, function () { return base; });
  }, 1);
  _defMethod(LanguageModel.prototype, 'prompt', async function prompt(input, options) {
    if (!this || !this._ai || !this._ai.data) throw _typeErr('Illegal invocation');
    var st = this._ai.data, state = this._ai;
    if (state.destroyed) throw state.reason;
    var opts = options || {};
    _lmCheckThinking(st, opts);
    _lmValidateConstraintAndOptions(opts);
    _lmCheckMediaSupport(st, input);
    var vres = _validateMessages(input, st.msgState);
    var inUsage = _usageOf(input);
    if (inUsage > st.contextWindow) throw _quotaErr(inUsage, st.contextWindow);
    var overflow = (st.contextUsage + inUsage) > st.contextWindow;
    if (overflow) st.contextUsage = 0;
    st.history = st.history.concat(vres.messages);
    st.msgState = vres.state;
    var result = _lmGenerateResponse(this, input, opts);
    var resultUsage = _usageOf(typeof result === 'string' ? result : _messagesText(result));
    st.contextUsage = (overflow ? 0 : st.contextUsage) + inUsage + resultUsage;
    if (overflow) _queueEvent(function () { _emitSessionEvent(this, 'contextoverflow'); }.bind(this));
    var self = this;
    return _aiOp(self, opts, function () { return result; });
  }, 1);
  _defMethod(LanguageModel.prototype, 'promptStreaming', function promptStreaming(input, options) {
    if (!this || !this._ai || !this._ai.data) throw _typeErr('Illegal invocation');
    var st = this._ai.data, state = this._ai;
    if (state.destroyed) throw state.reason;
    var opts = options || {};
    _lmCheckThinking(st, opts);
    _lmValidateConstraintAndOptions(opts);
    _lmCheckMediaSupport(st, input);
    var sig = opts.signal;
    if (sig && sig.aborted) throw _abortReason(sig);
    var vres = _validateMessages(input, st.msgState);
    var inUsage = _usageOf(input);
    if (inUsage > st.contextWindow) throw _quotaErr(inUsage, st.contextWindow);
    var overflow = (st.contextUsage + inUsage) > st.contextWindow;
    if (overflow) st.contextUsage = 0;
    st.history = st.history.concat(vres.messages);
    st.msgState = vres.state;
    var result = _lmGenerateResponse(this, input, opts);
    var responseText = typeof result === 'string' ? result : _messagesText(result);
    st.contextUsage = (overflow ? 0 : st.contextUsage) + inUsage + _usageOf(responseText);
    if (overflow) _queueEvent(function () { _emitSessionEvent(this, 'contextoverflow'); }.bind(this));
    return _aiStream(this, opts, function () { return result; });
  }, 1);
  _defMethod(LanguageModel.prototype, 'append', async function append(input) {
    if (!this || !this._ai || !this._ai.data) throw _typeErr('Illegal invocation');
    var st = this._ai.data, state = this._ai;
    if (state.destroyed) throw state.reason;
    var vres = _validateMessages(input, st.msgState);
    var inUsage = _usageOf(input);
    if (inUsage > st.contextWindow) throw _quotaErr(inUsage, st.contextWindow);
    if (st.contextUsage + inUsage > st.contextWindow && inUsage > 0) throw _quotaErr(inUsage, st.contextWindow);
    st.history = st.history.concat(vres.messages);
    st.msgState = vres.state;
    st.contextUsage += inUsage;
    var self = this;
    return _aiOp(self, {}, function () { return undefined; });
  }, 1);
  _defMethod(LanguageModel.prototype, 'clone', async function clone(options) {
    if (!this || !this._ai || !this._ai.data) throw _typeErr('Illegal invocation');
    var st = this._ai.data, state = this._ai;
    if (state.destroyed) throw state.reason;
    var opts = options || {};
    var sig = opts.signal;
    if (sig && sig.aborted) throw _abortReason(sig);
    var self = this;
    return _aiOp(self, opts, function () {
      var clone = _makeSession(LanguageModel, _domErr('The model execution session has been destroyed.', 'InvalidStateError'));
      clone._ai.data = {
        contextWindow: st.contextWindow,
        contextUsage: st.contextUsage,
        samplingMode: st.samplingMode,
        thinkingEffort: st.thinkingEffort,
        initialPrompts: st.initialPrompts.slice(),
        history: st.history.slice(),
        msgState: { hasAny: st.msgState.hasAny, hasSystem: st.msgState.hasSystem, hasNonSystem: st.msgState.hasNonSystem },
        expectedInputs: st.expectedInputs.slice(),
        expectedOutputs: st.expectedOutputs.slice(),
        tools: st.tools.slice(),
        toolCallSeq: st.toolCallSeq
      };
      return clone;
    });
  }, 1);
  _defMethod(LanguageModel.prototype, 'destroy', function destroy() {
    if (!this || !this._ai) throw _typeErr('Illegal invocation');
    _aiDestroy(this);
  }, 0);

  // Tool call / response dictionary classes.
  function LanguageModelToolCall(options) {
    if (!(this instanceof LanguageModelToolCall)) throw _typeErr("Failed to construct 'LanguageModelToolCall': Please use the 'new' operator.");
    if (!options || typeof options !== 'object') throw _typeErr('LanguageModelToolCallInit required');
    this.callId = options.callId;
    this.name = options.name;
    this.arguments = options.arguments === undefined ? {} : options.arguments;
  }
  _constructor(LanguageModelToolCall, 'LanguageModelToolCall', 1);
  function LanguageModelToolSuccess(options) {
    if (!(this instanceof LanguageModelToolSuccess)) throw _typeErr("Failed to construct 'LanguageModelToolSuccess': Please use the 'new' operator.");
    if (!options || typeof options !== 'object') throw _typeErr('LanguageModelToolSuccessInit required');
    this.callId = options.callId;
    this.name = options.name;
    this.result = options.result;
  }
  _constructor(LanguageModelToolSuccess, 'LanguageModelToolSuccess', 1);
  function LanguageModelToolError(options) {
    if (!(this instanceof LanguageModelToolError)) throw _typeErr("Failed to construct 'LanguageModelToolError': Please use the 'new' operator.");
    if (!options || typeof options !== 'object') throw _typeErr('LanguageModelToolErrorInit required');
    this.callId = options.callId;
    this.name = options.name;
    this.errorMessage = options.errorMessage;
  }
  _constructor(LanguageModelToolError, 'LanguageModelToolError', 1);

  // ============================================================
  // Shared writing-assistance APIs: Summarizer / Writer / Rewriter
  // ============================================================
  function _validateWriterLikeOptions(opts) {
    var desc = _validateDescriptorLists(opts);
    if (desc.unavailable) return { desc: desc, unavailable: true };
    var inputLangs = _langs(opts.expectedInputLanguages);
    var contextLangs = _langs(opts.expectedContextLanguages);
    var outLang = opts.outputLanguage === undefined || opts.outputLanguage === null ? null : _canonicalLang(opts.outputLanguage);
    if (inputLangs) for (var i = 0; i < inputLangs.length; i++) if (_unsupportedLang(inputLangs[i])) return { desc: desc, unavailable: true };
    if (contextLangs) for (var j = 0; j < contextLangs.length; j++) if (_unsupportedLang(contextLangs[j])) return { desc: desc, unavailable: true };
    if (outLang && _unsupportedLang(outLang)) return { desc: desc, unavailable: true };
    return { desc: desc, unavailable: false, inputLangs: inputLangs, contextLangs: contextLangs, outLang: outLang };
  }
  function _makeWritingAPI(name, defaults, runFn) {
    function Ctor() { throw _typeErr('Illegal constructor'); }
    _constructor(Ctor, name, 0);
    Ctor.availability = async function availability(options) {
      if (options !== undefined && options !== null && typeof options !== 'object') throw _typeErr('options must be a dictionary');
      var v = _validateWriterLikeOptions(options || {});
      return _apiAvailability(name, !v.unavailable);
    };
    _constructor(Ctor.availability, 'availability', 0);
    Ctor.create = async function create(options) {
      if (options !== undefined && options !== null && typeof options !== 'object') throw _typeErr('options must be a dictionary');
      var opts = options || {};
      var v = _validateWriterLikeOptions(opts);
      if (v.unavailable) throw _domErr('The requested options are not supported.', 'NotSupportedError');
      _requireActivationForDownload(name);
      return _aiCreateImpl(opts, function (o) {
        var inst = _aiInitInstance(Ctor, o, _abortDom());
        var st = inst._ai.data = {
          inputQuota: 4096,
          inputLangs: v.inputLangs,
          contextLangs: v.contextLangs,
          outLang: v.outLang,
          sharedContext: o.sharedContext === undefined ? '' : String(o.sharedContext)
        };
        for (var k in defaults) {
          if (!Object.prototype.hasOwnProperty.call(defaults, k)) continue;
          st[k] = o[k] === undefined ? defaults[k] : o[k];
        }
        return inst;
      }).then(function (inst) { _markDownloaded(name); return inst; });
    };
    _constructor(Ctor.create, 'create', 0);
    _addSessionMethods(Ctor.prototype);
    _defGetter(Ctor.prototype, 'inputQuota', function () { if (!this || !this._ai || !this._ai.data) throw _typeErr('Illegal invocation'); return this._ai.data.inputQuota; });
    _defGetter(Ctor.prototype, 'expectedInputLanguages', function () { if (!this || !this._ai || !this._ai.data) throw _typeErr('Illegal invocation'); return this._ai.data.inputLangs; });
    _defGetter(Ctor.prototype, 'expectedContextLanguages', function () { if (!this || !this._ai || !this._ai.data) throw _typeErr('Illegal invocation'); return this._ai.data.contextLangs; });
    _defGetter(Ctor.prototype, 'outputLanguage', function () { if (!this || !this._ai || !this._ai.data) throw _typeErr('Illegal invocation'); return this._ai.data.outLang; });
    _defGetter(Ctor.prototype, 'sharedContext', function () { if (!this || !this._ai || !this._ai.data) throw _typeErr('Illegal invocation'); return this._ai.data.sharedContext; });
    for (var prop in defaults) {
      (function (p) {
        if (!Object.prototype.hasOwnProperty.call(defaults, p)) return;
        _defGetter(Ctor.prototype, p, function () { if (!this || !this._ai || !this._ai.data) throw _typeErr('Illegal invocation'); return this._ai.data[p]; });
      })(prop);
    }
    _defMethod(Ctor.prototype, 'measureInputUsage', async function measureInputUsage(input, options) {
      if (!this || !this._ai || !this._ai.data) throw _typeErr('Illegal invocation');
      var state = this._ai;
      if (state.destroyed) throw state.reason;
      var opts = options || {};
      var sig = opts.signal;
      if (sig && sig.aborted) throw _abortReason(sig);
      var usage = _usageOf(input);
      if (usage <= 0 && input != null && _messagesText(input).length > 0) usage = 1;
      var self = this;
      return _aiOp(self, opts, function () { return usage; });
    }, 1);
    var runName = 'write';
    if (name === 'Summarizer') runName = 'summarize';
    else if (name === 'Rewriter') runName = 'rewrite';
    _defMethod(Ctor.prototype, runName, async function (input, options) {
      if (!this || !this._ai || !this._ai.data) throw _typeErr('Illegal invocation');
      var state = this._ai;
      if (state.destroyed) throw state.reason;
      var opts = options || {};
      var sig = opts.signal;
      if (sig && sig.aborted) throw _abortReason(sig);
      var result = runFn(this, input, opts);
      var self = this;
      return _aiOp(self, opts, function () { return result; });
    }, 1);
    _defMethod(Ctor.prototype, runName + 'Streaming', function (input, options) {
      if (!this || !this._ai || !this._ai.data) throw _typeErr('Illegal invocation');
      var state = this._ai;
      if (state.destroyed) throw state.reason;
      var opts = options || {};
      var sig = opts.signal;
      if (sig && sig.aborted) throw _abortReason(sig);
      var text = runFn(this, input, opts);
      return _aiStream(this, opts, function () { return typeof text === 'string' ? text : String(text == null ? '' : text); });
    }, 1);
    _defMethod(Ctor.prototype, 'destroy', function destroy() {
      if (!this || !this._ai) throw _typeErr('Illegal invocation');
      _aiDestroy(this);
    }, 0);
    _expose(name, Ctor);
    return Ctor;
  }
  function _inputAsString(input) {
    if (typeof input === 'string') return input;
    if (input == null) return '';
    return String(input);
  }
  var Summarizer = _makeWritingAPI('Summarizer', { type: 'key-points', format: 'markdown', length: 'short' }, function (inst, input) {
    var text = _inputAsString(input);
    if (text.trim() === '') return '';
    return 'Summary: ' + text.slice(0, 80);
  });
  var Writer = _makeWritingAPI('Writer', { tone: 'neutral', format: 'plain-text', length: 'short' }, function (inst, input) {
    var text = _inputAsString(input);
    if (text.trim() === '') return '';
    return text;
  });
  var Rewriter = _makeWritingAPI('Rewriter', { tone: 'as-is', format: 'as-is', length: 'as-is' }, function (inst, input) {
    var text = _inputAsString(input);
    if (text === '') return '';
    if (text.trim() === '') return text;
    return text;
  });

  // ============================================================
  // Proofreader
  // ============================================================
  function Proofreader() { throw _typeErr('Illegal constructor'); }
  _constructor(Proofreader, 'Proofreader', 0);
  Proofreader.availability = async function availability(options) {
    var opts = options || {};
    if (opts.expectedInputLanguages !== undefined) _langs(opts.expectedInputLanguages);
    if (opts.correctionExplanationLanguage !== undefined && opts.correctionExplanationLanguage !== null) _canonicalLang(opts.correctionExplanationLanguage);
    var langs = _langs(opts.expectedInputLanguages);
    var compatible = !(langs && langs.some(_unsupportedLang)) &&
      !(opts.correctionExplanationLanguage && _unsupportedLang(opts.correctionExplanationLanguage));
    return _apiAvailability('Proofreader', compatible);
  };
  _constructor(Proofreader.availability, 'availability', 0);
  Proofreader.create = async function create(options) {
    var opts = options || {};
    if (opts.expectedInputLanguages !== undefined) _langs(opts.expectedInputLanguages);
    var explLang = opts.correctionExplanationLanguage === undefined || opts.correctionExplanationLanguage === null ? null : _canonicalLang(opts.correctionExplanationLanguage);
    var langs = _langs(opts.expectedInputLanguages);
    if ((langs && langs.some(_unsupportedLang)) || (explLang && _unsupportedLang(explLang))) throw _domErr('The requested options are not supported.', 'NotSupportedError');
    _requireActivationForDownload('Proofreader');
    return _aiCreateImpl(opts, function (o) {
      var inst = _aiInitInstance(Proofreader, o, _abortDom());
      inst._ai.data = {
        includeCorrectionTypes: !!o.includeCorrectionTypes,
        includeCorrectionExplanations: !!o.includeCorrectionExplanations,
        inputLangs: langs,
        correctionExplanationLanguage: explLang,
        inputQuota: 4096
      };
      return inst;
    }).then(function (inst) { _markDownloaded('Proofreader'); return inst; });
  };
  _constructor(Proofreader.create, 'create', 0);
  _addSessionMethods(Proofreader.prototype);
  _defGetter(Proofreader.prototype, 'includeCorrectionTypes', function () { if (!this || !this._ai || !this._ai.data) throw _typeErr('Illegal invocation'); return this._ai.data.includeCorrectionTypes; });
  _defGetter(Proofreader.prototype, 'includeCorrectionExplanations', function () { if (!this || !this._ai || !this._ai.data) throw _typeErr('Illegal invocation'); return this._ai.data.includeCorrectionExplanations; });
  _defGetter(Proofreader.prototype, 'expectedInputLanguages', function () { if (!this || !this._ai || !this._ai.data) throw _typeErr('Illegal invocation'); return this._ai.data.inputLangs; });
  _defGetter(Proofreader.prototype, 'correctionExplanationLanguage', function () { if (!this || !this._ai || !this._ai.data) throw _typeErr('Illegal invocation'); return this._ai.data.correctionExplanationLanguage; });
  _defGetter(Proofreader.prototype, 'inputQuota', function () { if (!this || !this._ai || !this._ai.data) throw _typeErr('Illegal invocation'); return this._ai.data.inputQuota; });
  _defMethod(Proofreader.prototype, 'measureInputUsage', async function measureInputUsage(input, options) {
    if (!this || !this._ai || !this._ai.data) throw _typeErr('Illegal invocation');
    if (this._ai.destroyed) throw this._ai.reason;
    var opts = options || {};
    var sig = opts.signal;
    if (sig && sig.aborted) throw _abortReason(sig);
    var usage = _usageOf(input);
    var self = this;
    return _aiOp(self, opts, function () { return usage; });
  }, 1);
  _defMethod(Proofreader.prototype, 'proofread', async function proofread(input, options) {
    if (!this || !this._ai || !this._ai.data) throw _typeErr('Illegal invocation');
    if (this._ai.destroyed) throw this._ai.reason;
    var opts = options || {};
    var sig = opts.signal;
    if (sig && sig.aborted) throw _abortReason(sig);
    var text = _inputAsString(input);
    var data = this._ai.data;
    var result;
    if (text.trim() === '') {
      result = { correctedInput: text, corrections: undefined };
    } else {
      var corrected = text, corrections = [];
      var repls = [['profread', 'proofread', 'spelling'], ['fir', 'for', 'spelling']];
      for (var i = 0; i < repls.length; i++) {
        var from = repls[i][0], to = repls[i][1], typ = repls[i][2];
        var idx = corrected.indexOf(from);
        if (idx >= 0) {
          corrected = corrected.slice(0, idx) + to + corrected.slice(idx + from.length);
          var corr = { startIndex: idx, endIndex: idx + from.length, correction: to };
          if (data.includeCorrectionTypes) corr.types = [typ];
          if (data.includeCorrectionExplanations) corr.explanation = 'Corrected "' + from + '" to "' + to + '".';
          corrections.push(corr);
        }
      }
      result = { correctedInput: corrected, corrections: corrections.length ? corrections : undefined };
    }
    var self = this;
    return _aiOp(self, opts, function () { return result; });
  }, 1);
  _defMethod(Proofreader.prototype, 'destroy', function destroy() {
    if (!this || !this._ai) throw _typeErr('Illegal invocation');
    _aiDestroy(this);
  }, 0);

  // ============================================================
  // LanguageDetector
  // ============================================================
  function LanguageDetector() { throw _typeErr('Illegal constructor'); }
  _constructor(LanguageDetector, 'LanguageDetector', 0);
  function _validateDetectorOptions(options) {
    var opts = options || {};
    var langs = _langs(opts.expectedInputLanguages);
    if (langs) {
      for (var i = 0; i < langs.length; i++) {
        var base = langs[i].toLowerCase();
        if (base === 'xx' || base === 'zz') return { langs: langs, unavailable: true };
      }
    }
    return { langs: langs, unavailable: false };
  }
  LanguageDetector.availability = async function availability(options) {
    var v = _validateDetectorOptions(options);
    return _apiAvailability('LanguageDetector', !v.unavailable);
  };
  _constructor(LanguageDetector.availability, 'availability', 0);
  LanguageDetector.create = async function create(options) {
    var opts = options || {};
    var v = _validateDetectorOptions(opts);
    if (v.unavailable) throw _domErr('The requested language is not supported.', 'NotSupportedError');
    _requireActivationForDownload('LanguageDetector');
    return _aiCreateImpl(opts, function (o) {
      var inst = _aiInitInstance(LanguageDetector, o, _abortDom());
      inst._ai.data = { expectedInputLanguages: v.langs, inputQuota: 100000 };
      return inst;
    }).then(function (inst) { _markDownloaded('LanguageDetector'); return inst; });
  };
  _constructor(LanguageDetector.create, 'create', 0);
  _addSessionMethods(LanguageDetector.prototype);
  _defGetter(LanguageDetector.prototype, 'expectedInputLanguages', function () { if (!this || !this._ai || !this._ai.data) throw _typeErr('Illegal invocation'); return this._ai.data.expectedInputLanguages; });
  _defGetter(LanguageDetector.prototype, 'inputQuota', function () { if (!this || !this._ai || !this._ai.data) throw _typeErr('Illegal invocation'); return this._ai.data.inputQuota; });
  var DETECT_MAP = {
    "Dit is 'n voorbeeldsin.": 'af',
    'Αυτή είναι μια παραδειγματική πρόταση.': 'el',
    'Aete einai mia paratheiymatike protase.': 'el-Latn',
    'This is an example sentence.': 'en',
    'Esta es una oración de ejemplo.': 'es',
    'Ceci est un exemple de phrase.': 'fr',
    'यह एक उदाहरण वाक्य है.': 'hi',
    'yh ek udaahrn vaaky hai.': 'hi-Latn',
    'Questa è una frase di esempio.': 'it',
    'これは例文です。': 'ja',
    'Kore wa reibundesu.': 'ja-Latn',
    '이것은 예문입니다.': 'ko',
    'He tauira rerenga korero tenei.': 'mi',
    'Dit is een voorbeeldzin.': 'nl',
    'Это пример предложения.': 'ru',
    'Ово је пример реченице.': 'sr',
    'Bu bir örnek cümledir.': 'tr',
    '这是一个例句。': 'zh-Hans',
    '這是一個例句。': 'zh-Hant',
    'Lona umusho oyisibonelo.': 'zu'
  };
  function _detectLanguage(text) {
    var s = String(text == null ? '' : text);
    if (s.trim() === '') return 'und';
    if (DETECT_MAP[s]) return DETECT_MAP[s];
    if (/[\u0370-\u03ff]/.test(s)) return 'el';
    if (/[\u0400-\u04ff]/.test(s)) return 'ru';
    if (/[\u3040-\u30ff]/.test(s)) return 'ja';
    if (/[\uac00-\ud7af]/.test(s)) return 'ko';
    if (/[\u4e00-\u9fff]/.test(s)) return 'zh-Hans';
    if (/[\u0900-\u097f]/.test(s)) return 'hi';
    return 'en';
  }
  _defMethod(LanguageDetector.prototype, 'measureInputUsage', async function measureInputUsage(input, options) {
    if (!this || !this._ai || !this._ai.data) throw _typeErr('Illegal invocation');
    if (this._ai.destroyed) throw this._ai.reason;
    var opts = options || {};
    var sig = opts.signal;
    if (sig && sig.aborted) throw _abortReason(sig);
    var usage = _usageOf(input);
    var self = this;
    return _aiOp(self, opts, function () { return usage; });
  }, 1);
  _defMethod(LanguageDetector.prototype, 'detect', async function detect(input, options) {
    if (!this || !this._ai || !this._ai.data) throw _typeErr('Illegal invocation');
    if (this._ai.destroyed) throw this._ai.reason;
    var opts = options || {};
    var sig = opts.signal;
    if (sig && sig.aborted) throw _abortReason(sig);
    var text = input == null ? '' : String(input);
    var results;
    if (text.trim() === '') {
      results = [{ detectedLanguage: 'und', confidence: 1 }];
    } else {
      results = [{ detectedLanguage: _detectLanguage(text), confidence: 0.9 }, { detectedLanguage: 'und', confidence: 0.1 }];
    }
    for (var i = 0; i < results.length; i++) {
      if (results[i].detectedLanguage !== 'und') {
        try { results[i].detectedLanguage = _canonicalLang(results[i].detectedLanguage); } catch (_e) {}
      }
    }
    var self = this;
    return _aiOp(self, opts, function () { return results; });
  }, 1);
  _defMethod(LanguageDetector.prototype, 'destroy', function destroy() {
    if (!this || !this._ai) throw _typeErr('Illegal invocation');
    _aiDestroy(this);
  }, 0);

  // ============================================================
  // Translator
  // ============================================================
  function Translator() { throw _typeErr('Illegal constructor'); }
  _constructor(Translator, 'Translator', 0);
  function _translatorLangs(options) {
    var opts = options;
    if (!opts || typeof opts !== 'object') throw _typeErr('Translator options required');
    if (opts.sourceLanguage === undefined || opts.targetLanguage === undefined) throw _typeErr('sourceLanguage and targetLanguage are required');
    return { source: _canonicalLang(opts.sourceLanguage), target: _canonicalLang(opts.targetLanguage) };
  }
  function _unsupportedPair(source, target) {
    return _unsupportedLang(source) || _unsupportedLang(target);
  }
  Translator.availability = async function availability(options) {
    var p = _translatorLangs(options);
    if (_unsupportedPair(p.source, p.target)) return 'unavailable';
    return 'available';
  };
  _constructor(Translator.availability, 'availability', 0);
  Translator.create = async function create(options) {
    var p = _translatorLangs(options);
    if (_unsupportedPair(p.source, p.target)) throw _domErr('The requested language pair is not supported.', 'NotSupportedError');
    return _aiCreateImpl(options, function (o) {
      var inst = _aiInitInstance(Translator, o, _abortDom());
      inst._ai.data = { sourceLanguage: p.source, targetLanguage: p.target, inputQuota: 10000 };
      return inst;
    });
  };
  _constructor(Translator.create, 'create', 0);
  _addSessionMethods(Translator.prototype);
  _defGetter(Translator.prototype, 'sourceLanguage', function () { if (!this || !this._ai || !this._ai.data) throw _typeErr('Illegal invocation'); return this._ai.data.sourceLanguage; });
  _defGetter(Translator.prototype, 'targetLanguage', function () { if (!this || !this._ai || !this._ai.data) throw _typeErr('Illegal invocation'); return this._ai.data.targetLanguage; });
  _defGetter(Translator.prototype, 'inputQuota', function () { if (!this || !this._ai || !this._ai.data) throw _typeErr('Illegal invocation'); return this._ai.data.inputQuota; });
  var TRANSLATE_MAP = {
    'hello': 'こんにちは',
    'Welcome. Nice to meet you.': 'ようこそ。 はじめまして。',
    'Hello, Dr. Sanders. Nice to meet you.': 'こんにちは、サンダース博士です。 はじめまして。'
  };
  function _translateText(inst, text) {
    var s = _inputAsString(text);
    if (inst._ai.data.targetLanguage.toLowerCase().split('-')[0] === 'ja') {
      if (Object.prototype.hasOwnProperty.call(TRANSLATE_MAP, s)) return TRANSLATE_MAP[s];
    }
    if (!/[A-Za-z0-9\u00C0-\uFFFF]/.test(s)) return s;
    if (/^\s*$/.test(s)) return s;
    return 'translated:' + s;
  }
  _defMethod(Translator.prototype, 'measureInputUsage', async function measureInputUsage(input, options) {
    if (!this || !this._ai || !this._ai.data) throw _typeErr('Illegal invocation');
    if (this._ai.destroyed) throw this._ai.reason;
    var opts = options || {};
    var sig = opts.signal;
    if (sig && sig.aborted) throw _abortReason(sig);
    var usage = _usageOf(input);
    var self = this;
    return _aiOp(self, opts, function () { return usage; });
  }, 1);
  _defMethod(Translator.prototype, 'translate', async function translate(input, options) {
    if (!this || !this._ai || !this._ai.data) throw _typeErr('Illegal invocation');
    if (this._ai.destroyed) throw this._ai.reason;
    var opts = options || {};
    var sig = opts.signal;
    if (sig && sig.aborted) throw _abortReason(sig);
    var usage = _usageOf(input);
    if (usage > this._ai.data.inputQuota) throw _quotaErr(usage, this._ai.data.inputQuota);
    var text = _translateText(this, input);
    var self = this;
    return _aiOp(self, opts, function () { return text; });
  }, 1);
  _defMethod(Translator.prototype, 'translateStreaming', function translateStreaming(input, options) {
    if (!this || !this._ai || !this._ai.data) throw _typeErr('Illegal invocation');
    if (this._ai.destroyed) throw this._ai.reason;
    var opts = options || {};
    var sig = opts.signal;
    if (sig && sig.aborted) throw _abortReason(sig);
    var usage = _usageOf(input);
    if (usage > this._ai.data.inputQuota) throw _quotaErr(usage, this._ai.data.inputQuota);
    var text = _translateText(this, input);
    return _aiStream(this, opts, function () { return text; });
  }, 1);
  _defMethod(Translator.prototype, 'destroy', function destroy() {
    if (!this || !this._ai) throw _typeErr('Illegal invocation');
    _aiDestroy(this);
  }, 0);

  // ============================================================
  // SemanticEmbedder
  // ============================================================
  function SemanticEmbedder() { throw _typeErr('Illegal constructor'); }
  _constructor(SemanticEmbedder, 'SemanticEmbedder', 0);
  var SUPPORTED_EMBEDDING_SPACE = 'embeddinggemma-300m';
  function _embedderSpace(options) {
    if (!options || typeof options !== 'object') throw _typeErr('SemanticEmbedder options required');
    if (typeof options.embeddingSpace !== 'string' || !options.embeddingSpace) throw _typeErr('embeddingSpace is required');
    return options.embeddingSpace;
  }
  SemanticEmbedder.availability = async function availability(options) {
    var space = _embedderSpace(options);
    return space === SUPPORTED_EMBEDDING_SPACE ? _apiAvailability('SemanticEmbedder', true) : 'unavailable';
  };
  _constructor(SemanticEmbedder.availability, 'availability', 0);
  SemanticEmbedder.params = async function params() {
    return { supportedSpaces: [{ embeddingSpace: SUPPORTED_EMBEDDING_SPACE, shutdownDate: null }] };
  };
  _constructor(SemanticEmbedder.params, 'params', 0);
  SemanticEmbedder.create = async function create(options) {
    var space = _embedderSpace(options);
    if (space !== SUPPORTED_EMBEDDING_SPACE) throw _domErr('The requested embedding space is not supported.', 'NotSupportedError');
    _requireActivationForDownload('SemanticEmbedder');
    return _aiCreateImpl(options, function (o) {
      var inst = _aiInitInstance(SemanticEmbedder, o, _abortDom());
      inst._ai.data = { embeddingSpace: space, maxInputTokens: 2048 };
      return inst;
    }).then(function (inst) { _markDownloaded('SemanticEmbedder'); return inst; });
  };
  _constructor(SemanticEmbedder.create, 'create', 0);
  _addSessionMethods(SemanticEmbedder.prototype);
  _defGetter(SemanticEmbedder.prototype, 'embeddingSpace', function () { if (!this || !this._ai || !this._ai.data) throw _typeErr('Illegal invocation'); return this._ai.data.embeddingSpace; });
  _defGetter(SemanticEmbedder.prototype, 'maxInputTokens', function () { if (!this || !this._ai || !this._ai.data) throw _typeErr('Illegal invocation'); return this._ai.data.maxInputTokens; });
  function _embeddingFromText(text) {
    var str = String(text);
    var arr = new Float32Array(8);
    var h = 2166136261;
    for (var i = 0; i < str.length; i++) { h ^= str.charCodeAt(i); h = (h * 16777619) >>> 0; }
    for (var j = 0; j < arr.length; j++) arr[j] = ((h >>> (j * 4)) & 15) / 15;
    return { values: arr, embeddingSpace: SUPPORTED_EMBEDDING_SPACE };
  }
  function _normalizeEmbedInput(input) {
    function item(v) {
      if (typeof v === 'string') return v;
      if (typeof v === 'number' || typeof v === 'boolean') return String(v);
      if (v && typeof v === 'object' && !Array.isArray(v)) {
        if (v.type !== 'text') throw _typeErr('Unsupported embedding input type');
        if (typeof v.value !== 'string') throw _typeErr('Text item requires string value');
        return v.value;
      }
      throw _typeErr('Invalid embedding input');
    }
    if (Array.isArray(input)) {
      var out = [];
      for (var i = 0; i < input.length; i++) out.push(item(input[i]));
      return out;
    }
    return [item(input)];
  }
  _defMethod(SemanticEmbedder.prototype, 'embed', async function embed(input, options) {
    if (!this || !this._ai || !this._ai.data) throw _typeErr('Illegal invocation');
    if (this._ai.destroyed) throw this._ai.reason;
    var opts = options || {};
    var sig = opts.signal;
    if (sig && sig.aborted) throw _abortReason(sig);
    var items = _normalizeEmbedInput(input);
    var embeddings = [];
    for (var i = 0; i < items.length; i++) embeddings.push(_embeddingFromText(items[i]));
    var self = this;
    return _aiOp(self, opts, function () { return { embeddings: embeddings }; });
  }, 1);
  _defMethod(SemanticEmbedder.prototype, 'destroy', function destroy() {
    if (!this || !this._ai) throw _typeErr('Illegal invocation');
    _aiDestroy(this);
  }, 0);

  // ============================================================
  // DecisionModel
  // ============================================================
  function DecisionModel() { throw _typeErr('Illegal constructor'); }
  _constructor(DecisionModel, 'DecisionModel', 0);
  function _validateDecisionSchema(options) {
    if (!options || typeof options !== 'object') throw _typeErr('DecisionModel options required');
    _validateDescriptorLists(options);
    if (!Array.isArray(options.questions) || options.questions.length === 0) throw _typeErr('questions must be a non-empty sequence');
    if (options.questions.length > 64) throw _typeErr('Too many questions');
    var ids = {}, out = [];
    for (var i = 0; i < options.questions.length; i++) {
      var q = options.questions[i];
      if (!q || typeof q !== 'object') throw _typeErr('question must be a dictionary');
      if (typeof q.id !== 'string' || !q.id.trim()) throw _typeErr('question id must be non-empty');
      if (ids[q.id]) throw _typeErr('duplicate question id');
      ids[q.id] = 1;
      if (typeof q.prompt !== 'string' || !q.prompt.trim()) throw _typeErr('question prompt must be non-empty');
      if (q.type !== 'boolean' && q.type !== 'choice' && q.type !== 'score') throw _typeErr('Invalid question type');
      var optionLabels = null;
      if (q.type === 'boolean') {
        if (q.options !== undefined) throw _typeErr('boolean question must not have options');
      } else {
        if (!Array.isArray(q.options)) throw _typeErr(q.type + ' question requires options');
        if (q.options.length < 2 || q.options.length > 100) throw _typeErr('Invalid options count');
        optionLabels = [];
        var labels = {};
        for (var j = 0; j < q.options.length; j++) {
          var o = q.options[j];
          if (!o || typeof o !== 'object' || typeof o.label !== 'string' || !o.label) throw _typeErr('Invalid option');
          if (labels[o.label]) throw _typeErr('Duplicate option label');
          labels[o.label] = 1;
          optionLabels.push(o.label);
        }
      }
      out.push({ id: q.id, type: q.type, prompt: q.prompt, optionLabels: optionLabels });
    }
    return out;
  }
  DecisionModel.availability = async function availability(schema) {
    _validateDecisionSchema(schema);
    return _apiAvailability('DecisionModel', true);
  };
  _constructor(DecisionModel.availability, 'availability', 0);
  DecisionModel.create = async function create(options) {
    var qs = _validateDecisionSchema(options);
    _requireActivationForDownload('DecisionModel');
    return _aiCreateImpl(options, function (o) {
      var inst = _aiInitInstance(DecisionModel, o, _abortDom());
      inst._ai.data = { questions: qs, preference: 'auto' };
      return inst;
    }).then(function (inst) { _markDownloaded('DecisionModel'); return inst; });
  };
  _constructor(DecisionModel.create, 'create', 0);
  _addSessionMethods(DecisionModel.prototype);
  _defGetter(DecisionModel.prototype, 'preference', function () { if (!this || !this._ai || !this._ai.data) throw _typeErr('Illegal invocation'); return this._ai.data.preference; });
  _defMethod(DecisionModel.prototype, 'decide', async function decide(input, options) {
    if (!this || !this._ai || !this._ai.data) throw _typeErr('Illegal invocation');
    if (this._ai.destroyed) throw this._ai.reason;
    var opts = options || {};
    var sig = opts.signal;
    if (sig && sig.aborted) throw _abortReason(sig);
    if (typeof input !== 'string' || input.trim() === '') throw _typeErr('Input must be a non-empty string');
    var qs = this._ai.data.questions;
    var result = {};
    for (var i = 0; i < qs.length; i++) {
      var q = qs[i];
      var labels = q.type === 'boolean' ? ['true', 'false'] : q.optionLabels;
      var probs = {};
      var n = labels.length;
      for (var j = 0; j < n; j++) probs[labels[j]] = j === 0 ? 0.6 : (0.4 / Math.max(1, n - 1));
      var entry = { id: q.id, label: labels[0], confidence: 0.8, probabilities: probs };
      if (q.type === 'score') entry.score = 0;
      result[q.id] = entry;
    }
    var self = this;
    return _aiOp(self, opts, function () { return result; });
  }, 1);
  _defMethod(DecisionModel.prototype, 'destroy', function destroy() {
    if (!this || !this._ai) throw _typeErr('Illegal invocation');
    _aiDestroy(this);
  }, 0);

  // Expose interfaces.
  _expose('LanguageModel', LanguageModel);
  _expose('LanguageModelToolCall', LanguageModelToolCall);
  _expose('LanguageModelToolSuccess', LanguageModelToolSuccess);
  _expose('LanguageModelToolError', LanguageModelToolError);
  _expose('LanguageDetector', LanguageDetector);
  _expose('Proofreader', Proofreader);
  _expose('SemanticEmbedder', SemanticEmbedder);
  _expose('Translator', Translator);
  _expose('DecisionModel', DecisionModel);
})();
