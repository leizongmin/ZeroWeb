// part75-worklets.js — W3C Worklets API（CSS Animation/Layout/Paint + AudioWorklet）
// Exposes Worklet.prototype.addModule module loading/validation, CSS.
// {animationWorklet,layoutWorklet,paintWorklet} and
// OfflineAudioContext.prototype.audioWorklet.
// https://drafts.css-houdini.org/worklets/
// https://drafts.css-houdini.org/css-animationworklet-1/
// https://drafts.css-houdini.org/css-paint-api-1/
// https://drafts.css-houdini.org/css-layout-api-1/
// https://webaudio.github.io/web-audio-api/

(function () {
  'use strict';
  if (globalThis.__zwWorkletsInternal) return;

  var _VALID_CREDENTIALS = { 'omit': 1, 'same-origin': 1, 'include': 1 };
  var _VALID_REFERRER_POLICIES = {
    'no-referrer': 1, 'no-referrer-when-downgrade': 1, 'same-origin': 1, 'origin': 1,
    'strict-origin': 1, 'origin-when-cross-origin': 1, 'strict-origin-when-cross-origin': 1,
    'unsafe-url': 1
  };

  function _typeErr(msg) { return new (globalThis.TypeError || TypeError)(String(msg)); }
  function _domErr(msg, name) {
    var DE = globalThis.DOMException || DOMException;
    if (typeof DE === 'function') return new DE(String(msg), String(name));
    var e = new Error(String(msg));
    e.name = String(name);
    return e;
  }
  function _abortErr(msg) { return _domErr(msg || 'The worklet script fetch failed.', 'AbortError'); }
  function _syntaxDomErr(msg) { return _domErr(msg || 'Invalid worklet module URL.', 'SyntaxError'); }
  function _urlOrigin(href) {
    try { return new URL(String(href)).origin; } catch (_e) { return ''; }
  }
  function _activeContext() {
    var win = null;
    var doc = null;
    try { if (globalThis.__zwActiveIframeWin) win = globalThis.__zwActiveIframeWin; } catch (_eW) {}
    try { if (globalThis.__zwActiveIframeDoc) doc = globalThis.__zwActiveIframeDoc; } catch (_eD) {}
    var frame = !!win;
    if (!doc) {
      try { doc = globalThis.document || null; } catch (_eDoc) {}
    }
    if (!win) win = globalThis;
    var docHref = '';
    try { docHref = doc && doc._zwURL ? String(doc._zwURL) : ''; } catch (_eU) {}
    if (!docHref) {
      try { docHref = win && win.location && win.location.href ? String(win.location.href) : ''; } catch (_eL) {}
    }
    if (!docHref) {
      try { docHref = globalThis.location && globalThis.location.href ? String(globalThis.location.href) : ''; } catch (_eL2) {}
    }
    if (!docHref) docHref = 'https://wpt.test/';
    try {
      docHref = new URL(docHref, (globalThis.location && globalThis.location.href) || 'https://wpt.test/').href;
    } catch (_eResolve) {}
    return {
      win: win, doc: doc, frame: frame, docHref: docHref,
      docOrigin: _urlOrigin(docHref),
      referrerPolicy: _referrerPolicyOf(doc),
      csp: _cspPoliciesOf(doc)
    };
  }
  function _referrerPolicyOf(doc) {
    var raw = '';
    try { raw = doc && doc._zwRPHttpRaw ? String(doc._zwRPHttpRaw) : ''; } catch (_eRaw) {}
    if (!raw) {
      try {
        var metas = doc && doc.getElementsByTagName ? doc.getElementsByTagName('meta') : [];
        for (var i = 0; i < metas.length; i++) {
          var name = '';
          try { name = String(metas[i].getAttribute('name') || '').trim().toLowerCase(); } catch (_eMn) {}
          if (name !== 'referrer') continue;
          var content = '';
          try { content = String(metas[i].getAttribute('content') || ''); } catch (_eMc) {}
          var parsed = _parseReferrerPolicyList(content);
          if (parsed) raw = parsed;
        }
      } catch (_eMeta) {}
    }
    return _parseReferrerPolicyList(raw) || 'strict-origin-when-cross-origin';
  }
  function _parseReferrerPolicyList(value) {
    var parts = String(value || '').split(',');
    for (var i = 0; i < parts.length; i++) {
      var token = parts[i].trim().toLowerCase();
      if (Object.prototype.hasOwnProperty.call(_VALID_REFERRER_POLICIES, token)) return token;
    }
    return null;
  }
  function _cspPoliciesOf(doc) {
    var raw = '';
    try { raw = doc && (doc._zwCSPHttpRaw || doc._zwCSPMetaRaw) ? String(doc._zwCSPHttpRaw || doc._zwCSPMetaRaw) : ''; } catch (_eRaw) {}
    if (!raw) {
      try {
        var metas = doc && doc.getElementsByTagName ? doc.getElementsByTagName('meta') : [];
        for (var i = 0; i < metas.length; i++) {
          var equiv = '';
          try { equiv = String(metas[i].getAttribute('http-equiv') || '').trim().toLowerCase(); } catch (_eMe) {}
          if (equiv !== 'content-security-policy') continue;
          try { raw = String(metas[i].getAttribute('content') || ''); } catch (_eMc) {}
          if (raw) break;
        }
      } catch (_eMeta) {}
    }
    if (!raw) return [];
    var policies = [];
    var chunks = raw.split(',');
    for (var c = 0; c < chunks.length; c++) {
      var chunk = chunks[c];
      if (!chunk.trim()) continue;
      var directives = chunk.split(';');
      var scriptSrc = null;
      var defaultSrc = null;
      for (var d = 0; d < directives.length; d++) {
        var directive = directives[d].trim();
        if (!directive) continue;
        var sp = directive.search(/\s/);
        var name = (sp < 0 ? directive : directive.slice(0, sp)).toLowerCase();
        var list = sp < 0 ? '' : directive.slice(sp + 1).trim();
        if (name === 'script-src' && scriptSrc == null) scriptSrc = list;
        else if (name === 'default-src' && defaultSrc == null) defaultSrc = list;
      }
      var effective = scriptSrc != null ? scriptSrc : defaultSrc;
      if (effective != null) policies.push(effective);
    }
    return policies;
  }
  function _cspAllowsSource(policyList, targetHref, ctx) {
    if (!policyList || !policyList.trim()) return true;
    var tokens = policyList.trim().split(/\s+/);
    var target;
    try { target = new URL(String(targetHref)); } catch (_eT) { return true; }
    var docScheme = '';
    try { docScheme = new URL(ctx.docHref).protocol; } catch (_eS) {}
    for (var i = 0; i < tokens.length; i++) {
      var token = tokens[i];
      if (!token) continue;
      if (token === "'none'") continue;
      if (token === "'self'") {
        if (target.origin === ctx.docOrigin) return true;
        continue;
      }
      if (token === '*') {
        if (target.protocol === 'http:' || target.protocol === 'https:' ||
            target.protocol === 'blob:' || target.protocol === 'data:') return true;
        continue;
      }
      if (/^'/.test(token)) {
        // Nonce/hash/unsafe-* keywords do not match URL sources.
        continue;
      }
      if (/^[A-Za-z][A-Za-z0-9+.-]*:$/.test(token)) {
        if (target.protocol.toLowerCase() === token.toLowerCase()) return true;
        continue;
      }
      var candidate = /^[A-Za-z][A-Za-z0-9+.-]*:\/\//.test(token)
        ? token
        : (docScheme ? docScheme + '//' + token : 'https://' + token);
      try {
        var src = new URL(candidate);
        if (src.protocol !== target.protocol || src.host !== target.host) continue;
        var path = src.pathname || '/';
        if (path === '/' || target.pathname.indexOf(path.replace(/\/?$/, '/')) === 0 ||
            target.pathname === path || target.pathname.indexOf(path) === 0) return true;
      } catch (_eSrc) {}
    }
    return false;
  }
  function _cspAllowsTarget(ctx, targetHref) {
    for (var i = 0; i < ctx.csp.length; i++) {
      if (!_cspAllowsSource(ctx.csp[i], targetHref, ctx)) return false;
    }
    return true;
  }
  function _isMixedContent(ctx, targetHref) {
    try {
      var docScheme = new URL(ctx.docHref).protocol;
      var target = new URL(String(targetHref));
      if (docScheme === 'https:' && target.protocol === 'http:') {
        var host = target.hostname;
        if (host !== 'localhost' && host !== '127.0.0.1' && host !== '[::1]') return true;
      }
    } catch (_eMc) {}
    return false;
  }
  function _resolveTopUrl(raw, ctx) {
    try {
      return new URL(String(raw), ctx.docHref).href;
    } catch (_eUrl) {
      throw _syntaxDomErr('Failed to parse worklet module URL: ' + String(raw));
    }
  }
  function _resolveImportUrl(specifier, baseUrl) {
    // Invalid relative resolution against a blob:/data: URL throws TypeError.
    return new URL(String(specifier), baseUrl).href;
  }
  function _validateScheme(url) {
    var scheme = '';
    try { scheme = new URL(url).protocol.toLowerCase(); } catch (_e) { throw _abortErr(); }
    if (scheme === 'file:' || scheme === 'about:') throw _abortErr();
    if (scheme !== 'http:' && scheme !== 'https:' && scheme !== 'data:' && scheme !== 'blob:') {
      throw _abortErr();
    }
  }
  function _parseModuleSource(source) {
    var code = String(source);
    var imports = [];
    // Skip comments while extracting static imports via conservative patterns.
    var withoutImports = code.replace(/\bimport\s+(?:[A-Za-z0-9_$*{},\s]+\s+from\s+)?(['"])([^'"]*)\1\s*;?/g, function (m, q, spec) {
      imports.push(String(spec));
      return '';
    });
    // Validate JS syntax as a classic function body after stripping import/export
    // syntax. This catches invalid worklet scripts and imported modules.
    var check = withoutImports
      .replace(/^\s*export\s+(default\s+)?/gm, '')
      .replace(/\bimport\.meta\b/g, '({url:""})');
    try {
      new Function('"use strict";\n' + check);
    } catch (e) {
      throw e;
    }
    return imports;
  }
  function _contextFetch(ctx, url, credentials, referrerUrl) {
    var prevW = null, prevD = null, prevCid = null;
    var hasPrevCid = false;
    try {
      if (ctx.frame) {
        prevW = globalThis.__zwActiveIframeWin;
        prevD = globalThis.__zwActiveIframeDoc;
        globalThis.__zwActiveIframeWin = ctx.win;
        globalThis.__zwActiveIframeDoc = ctx.doc;
        hasPrevCid = ('__zwFetchClientId' in globalThis);
        prevCid = globalThis.__zwFetchClientId;
        globalThis.__zwFetchClientId = (ctx.doc && ctx.doc._zwSwClientId) ? ctx.doc._zwSwClientId : '';
      }
      var init = {
        mode: 'cors',
        credentials: credentials,
        redirect: 'follow',
        referrerPolicy: ctx.referrerPolicy,
        referrer: referrerUrl || ctx.docHref,
        __zwWorkletFetch: true
      };
      return Promise.resolve(globalThis.fetch(url, init));
    } catch (_e) {
      return Promise.reject(_e);
    } finally {
      if (ctx.frame) {
        if (prevW === undefined) { try { delete globalThis.__zwActiveIframeWin; } catch (_eW) {} }
        else globalThis.__zwActiveIframeWin = prevW;
        if (prevD === undefined) { try { delete globalThis.__zwActiveIframeDoc; } catch (_eD) {} }
        else globalThis.__zwActiveIframeDoc = prevD;
        if (hasPrevCid) globalThis.__zwFetchClientId = prevCid;
        else { try { delete globalThis.__zwFetchClientId; } catch (_eC) {} }
      }
    }
  }
  function _loadWorkletModule(url, ctx, credentials, referrerUrl, state) {
    if (state.visited[url]) return Promise.resolve();
    state.visited[url] = true;
    _validateScheme(url);
    if (!_cspAllowsTarget(ctx, url)) return Promise.reject(_abortErr());
    if (_isMixedContent(ctx, url)) return Promise.reject(_abortErr());
    return _contextFetch(ctx, url, credentials, referrerUrl).then(function (response) {
      if (!response || !response.ok) throw _abortErr();
      var finalUrl = '';
      try { finalUrl = response.url ? String(response.url) : url; } catch (_eU) {}
      if (finalUrl && finalUrl !== url) {
        _validateScheme(finalUrl);
        if (!_cspAllowsTarget(ctx, finalUrl)) throw _abortErr();
        if (_isMixedContent(ctx, finalUrl)) throw _abortErr();
      }
      return Promise.resolve(response.text()).then(function (text) {
        var imports;
        try {
          imports = _parseModuleSource(text);
        } catch (e) {
          throw e;
        }
        var chain = Promise.resolve();
        var moduleBase = finalUrl || url;
        for (var i = 0; i < imports.length; i++) {
          (function (spec) {
            chain = chain.then(function () {
              var childUrl = _resolveImportUrl(spec, moduleBase);
              return _loadWorkletModule(childUrl, ctx, credentials, moduleBase, state);
            });
          })(imports[i]);
        }
        return chain;
      });
    }, function () {
      throw _abortErr();
    });
  }
  var _windowState = {};
  var _audioState = {};
  function _workletAddModule(moduleURL, options) {
    if (!this || typeof this !== 'object' ||
        !Object.prototype.hasOwnProperty.call(this, '__zwWorkletState')) {
      return Promise.reject(_typeErr('Illegal invocation'));
    }
    if (arguments.length < 1) {
      return Promise.reject(new _typeErr("Failed to execute 'addModule' on 'Worklet': 1 argument required, but only 0 present."));
    }
    var raw = String(moduleURL);
    var credentials = 'same-origin';
    if (options !== undefined && options !== null) {
      if (typeof options !== 'object' && typeof options !== 'function') {
        return Promise.reject(_typeErr("Failed to execute 'addModule' on 'Worklet': The provided value is not of type 'WorkletOptions'."));
      }
      var cred = options.credentials;
      if (cred !== undefined) {
        cred = String(cred);
        if (!Object.prototype.hasOwnProperty.call(_VALID_CREDENTIALS, cred)) {
          return Promise.reject(_typeErr("Failed to execute 'addModule' on 'Worklet': The provided value '" + cred + "' is not a valid enum value of type RequestCredentials."));
        }
        credentials = cred;
      }
    }
    var ctx = _activeContext();
    var url;
    try {
      url = _resolveTopUrl(raw, ctx);
    } catch (e) {
      return Promise.reject(e);
    }
    var state = { visited: Object.create(null) };
    return Promise.resolve().then(function () {
      return _loadWorkletModule(url, ctx, credentials, ctx.docHref, state);
    }).then(function () {
      return undefined;
    });
  }
  function _setFnMeta(fn, name, length) {
    try { Object.defineProperty(fn, 'name', { value: name, configurable: true }); } catch (_e1) {}
    try { Object.defineProperty(fn, 'length', { value: length, configurable: true }); } catch (_e2) {}
    return fn;
  }
  function _installWorkletApi() {
    var W = globalThis.Worklet;
    if (typeof W !== 'function' || !W.prototype) {
      W = function Worklet() {
        throw _typeErr("Failed to construct 'Worklet': Illegal constructor.");
      };
      W.prototype = {};
      _setFnMeta(W, 'Worklet', 0);
      try {
        Object.defineProperty(W.prototype, 'constructor', {
          value: W, writable: true, enumerable: false, configurable: true
        });
      } catch (_eWc) {}
      globalThis.Worklet = W;
    }
    try {
      _setFnMeta(_workletAddModule, 'addModule', 1);
      Object.defineProperty(W.prototype, 'addModule', {
        value: _workletAddModule, writable: true, enumerable: true, configurable: true
      });
    } catch (_eDefineAdd) {}
  }
  if (typeof queueMicrotask === 'function') queueMicrotask(_installWorkletApi);
  else _installWorkletApi();
  function _newWorklet(kind) {
    var proto = (globalThis.Worklet && globalThis.Worklet.prototype) || Object.prototype;
    var worklet = Object.create(proto);
    Object.defineProperty(worklet, '__zwWorkletState', {
      value: { kind: kind }, writable: false, enumerable: false, configurable: false
    });
    return worklet;
  }
  function _defNamespaceGetter(obj, name, getter) {
    _setFnMeta(getter, 'get ' + name, 0);
    try {
      Object.defineProperty(obj, name, {
        get: getter, enumerable: true, configurable: true
      });
    } catch (_eNs) {}
  }
  try {
    if (!globalThis.CSS) {
      try { globalThis.CSS = {}; } catch (_eCssSet) {}
    }
    var css = globalThis.CSS;
    if (css) {
      _defNamespaceGetter(css, 'animationWorklet', function () {
        return _windowState.animation || (_windowState.animation = _newWorklet('animation'));
      });
      _defNamespaceGetter(css, 'layoutWorklet', function () {
        return _windowState.layout || (_windowState.layout = _newWorklet('layout'));
      });
      _defNamespaceGetter(css, 'paintWorklet', function () {
        return _windowState.paint || (_windowState.paint = _newWorklet('paint'));
      });
    }
  } catch (_eCss) {}
  function _installAudioWorklet(proto, key) {
    if (!proto) return;
    _defNamespaceGetter(proto, 'audioWorklet', function () {
      if (!this || (typeof this !== 'object' && typeof this !== 'function')) {
        throw _typeErr('Illegal invocation');
      }
      if (!this.__zwAudioWorkletState) {
        try {
          Object.defineProperty(this, '__zwAudioWorkletState', {
            value: _newWorklet(key || 'audio'), writable: false, enumerable: false, configurable: false
          });
        } catch (_eSt) {}
      }
      return this.__zwAudioWorkletState || (_audioState[key || 'audio'] ||
        (_audioState[key || 'audio'] = _newWorklet(key || 'audio')));
    });
  }
  try {
    if (globalThis.OfflineAudioContext && globalThis.OfflineAudioContext.prototype) {
      _installAudioWorklet(globalThis.OfflineAudioContext.prototype, 'audio');
    }
    if (globalThis.AudioContext && globalThis.AudioContext.prototype) {
      _installAudioWorklet(globalThis.AudioContext.prototype, 'audio');
    }
  } catch (_eAudio) {}

  globalThis.__zwWorkletsInternal = {
    _activeContext: _activeContext,
    _loadWorkletModule: _loadWorkletModule
  };
})();
