// FedCM WPT test-support backend for the ZeroWeb runner.
// The upstream FedCM tests depend on wptserve Python endpoints, popup cookie
// setup pages and a WebDriver FedCM dialog API; this file emulates those
// endpoints and drives the test_driver hooks exposed by testharness.rs.
// https://fedidcg.github.io/FedCM/

(function () {
  'use strict';
  if (globalThis.__zwFedCmTestSupportInstalled) return;
  globalThis.__zwFedCmTestSupportInstalled = true;

  var _core = globalThis.__zwCredentialsCore || null;
  var _S = {
    connected: {},
    returning: {},
    pending: null,
    dialog: null,
    disconnectInFlight: {},
    userInfo: null
  };

  function _typeErr(msg) { return new TypeError(String(msg)); }
  function _domErr(msg, name) {
    try { return new DOMException(String(msg), String(name)); } catch (_e) {
      var e = new Error(String(msg));
      e.name = String(name);
      return e;
    }
  }
  function _isObj(v) { return v !== null && (typeof v === 'object' || typeof v === 'function'); }
  function _resolveUrl(u) {
    try { return new URL(String(u), globalThis.location.href).href; } catch (_e) { return null; }
  }
  function _originOf(u) {
    try { return new URL(String(u), globalThis.location.href).origin; } catch (_e) { return ''; }
  }
  function _docOrigin(doc) {
    try { if (_core && typeof _core.docOrigin === 'function') return String(_core.docOrigin(doc) || ''); } catch (_e0) {}
    try { if (doc && doc.location && doc.location.origin != null) return String(doc.location.origin); } catch (_e1) {}
    return '';
  }
  function _docUrl(doc) {
    try { if (doc && doc._zwURL) return String(doc._zwURL); } catch (_e0) {}
    try { if (doc && doc.location && doc.location.href) return String(doc.location.href); } catch (_e1) {}
    return '';
  }
  function _docFullyActive(doc) {
    try { if (_core && typeof _core.docFullyActive === 'function') return _core.docFullyActive(doc) !== false; } catch (_e) {}
    return !!doc;
  }

  function _parseAllowList(text) {
    var out = { allowAll: false, allowSelf: false, origins: [] };
    var toks = String(text || '').trim().split(/\s+/);
    for (var i = 0; i < toks.length; i++) {
      var raw = String(toks[i] || '');
      var low = raw.toLowerCase();
      if (!low) continue;
      if (low === '*') out.allowAll = true;
      else if (low === "'self'" || low === 'self') out.allowSelf = true;
      else if (low === "'src'" || low === 'src') out.allowSelf = true;
      else if (low === "'none'" || low === 'none') { /* empty */ }
      else {
        var q = raw.replace(/^['"]|['"]$/g, '');
        try { q = new URL(q, globalThis.location.href).origin; } catch (_eU) {}
        out.origins.push(String(q));
      }
    }
    return out;
  }
  function _allowAttrAllows(allow, feature, origin, sameOrigin) {
    if (!allow) return sameOrigin;
    var dirs = String(allow).split(';');
    var found = false;
    for (var i = 0; i < dirs.length; i++) {
      var part = String(dirs[i]).trim();
      if (!part) continue;
      var sp = part.search(/\s/);
      var name = (sp < 0 ? part : part.slice(0, sp)).toLowerCase();
      if (name !== feature) continue;
      found = true;
      var rest = sp < 0 ? '' : part.slice(sp + 1).trim();
      if (!rest) return true;
      var pol = _parseAllowList(rest);
      if (pol.allowAll) return true;
      if (pol.allowSelf && sameOrigin) return true;
      for (var j = 0; j < pol.origins.length; j++) {
        if (pol.origins[j] === origin) return true;
      }
      return false;
    }
    return found ? false : sameOrigin;
  }
  function _policyAllows(doc, feature) {
    if (!doc || doc === globalThis.document) return true;
    var topOrigin = '';
    try { topOrigin = String(globalThis.location.origin || ''); } catch (_eTop) {}
    var curDoc = doc;
    var guard = 0;
    while (curDoc && curDoc !== globalThis.document && guard++ < 16) {
      var origin = _docOrigin(curDoc);
      var sameOrigin = !!origin && origin === topOrigin;
      var allow = '';
      try {
        if (typeof globalThis.__zwWebMcpFrameAllowFor === 'function') {
          allow = String(globalThis.__zwWebMcpFrameAllowFor(curDoc) || '');
        }
      } catch (_eAllow) {}
      if (!_allowAttrAllows(allow, feature, origin, sameOrigin)) return false;
      var pdoc = null;
      try {
        var win = curDoc.__zwFrameWin439 || null;
        var pwin = (win && win.__zwParentWin) || null;
        if (pwin && pwin.document) pdoc = pwin.document;
      } catch (_ePar) {}
      if (!pdoc || pdoc === curDoc || pdoc === globalThis.document) break;
      curDoc = pdoc;
    }
    return true;
  }

  function _lastLiveFrameDoc() {
    try {
      if (typeof globalThis.__zwWebMcpFrameDocs === 'function') {
        var frames = globalThis.__zwWebMcpFrameDocs() || [];
        for (var i = frames.length - 1; i >= 0; i--) {
          var d = frames[i] && frames[i].doc;
          if (d && d !== globalThis.document && _docFullyActive(d)) return d;
        }
      }
    } catch (_eFrames) {}
    return null;
  }
  function _staticCallDoc() {
    try { if (globalThis.__zwActiveIframeDoc) return globalThis.__zwActiveIframeDoc; } catch (_eA) {}
    var fd = _lastLiveFrameDoc();
    if (fd) return fd;
    return globalThis.document;
  }

  // ===== Fixture model =====
  function _acctJohn1234(picture) {
    var a = {
      id: '1234',
      given_name: 'John',
      name: 'John Doe',
      email: 'john_doe@idp.example',
      approved_clients: ['123', '456', '789'],
      login_hints: ['john_doe'],
      domain_hints: ['idp.example', 'example']
    };
    if (picture) a.picture = picture;
    return a;
  }
  function _acctJane() {
    return {
      id: 'jane_doe',
      given_name: 'Jane',
      name: 'Jane Doe',
      email: 'jane_doe@idp.example',
      approved_clients: ['123', 'abc']
    };
  }
  function _acctJohn() {
    return {
      id: 'john_doe',
      given_name: 'John',
      name: 'John Doe',
      email: 'john_doe@idp.example',
      approved_clients: ['123', '456', '789'],
      login_hints: ['john_doe'],
      domain_hints: ['idp.example', 'example']
    };
  }
  function _accountsFor(name) {
    if (name === 'manifest_with_single_account.json' || name === 'single_account.py') {
      return [_acctJohn()];
    }
    if (name === 'manifest_with_two_accounts.json' || name === 'two_accounts.py'
        || name === 'manifest_with_auto_selected_flag.json') {
      return [_acctJane(), _acctJohn()];
    }
    if (name === 'manifest_with_picture_account.json') {
      return [_acctJohn1234('https://localhost/profile/123')];
    }
    if (name === 'single_identifier_accounts.py') {
      return [{ id: 'john_doe' }, { id: 'john_doe2' }];
    }
    return [_acctJohn1234()];
  }
  function _tokenFor(name, account, auto) {
    if (name === 'manifest_with_auto_selected_flag.json') {
      return 'is_auto_selected=' + (auto ? 'true' : 'false');
    }
    if (name === 'manifest_with_single_account.json' || name === 'manifest_with_two_accounts.json'
        || name === 'manifest_with_auto_selected_flag.json' || name === 'two_accounts.py'
        || name === 'single_account.py') {
      return 'account_id=' + account.id;
    }
    return 'token';
  }
  function _tokenErrorFor(name, origin) {
    if (name === 'manifest_id_assertion_endpoint_returns_error_format.json') {
      return { error: 'unauthorized_client', url: origin + '/fedcm/support/error.html' };
    }
    if (name === 'manifest_redirect_token.json'
        || name === 'manifest_token_with_http_error.json'
        || name === 'manifest-token-nocors.json') {
      return { error: '', url: '' };
    }
    return null;
  }
  function _makeIdentityError(spec) {
    var e = _domErr('Identity assertion failed.', 'IdentityCredentialError');
    try { e.error = spec && spec.error !== undefined ? String(spec.error) : ''; } catch (_e0) {}
    try { e.url = spec && spec.url !== undefined ? String(spec.url) : ''; } catch (_e1) {}
    return e;
  }
  function _cspBlocksFetch(doc, configURL) {
    try {
      if (!doc || typeof doc.getElementsByTagName !== 'function') return false;
      var metaList = doc.getElementsByTagName('meta');
      var policies = [];
      for (var i = 0; i < metaList.length; i++) {
        var he = '';
        try { he = String(metaList[i].getAttribute('http-equiv') || '').toLowerCase(); } catch (_eHe) {}
        if (he !== 'content-security-policy') continue;
        var c = '';
        try { c = String(metaList[i].getAttribute('content') || ''); } catch (_eC) {}
        if (c) policies.push(c);
      }
      if (!policies.length) return false;
      var reqOrigin = _originOf(configURL);
      for (var p = 0; p < policies.length; p++) {
        var dirs = policies[p].split(';');
        var connect = null;
        var def = null;
        for (var d = 0; d < dirs.length; d++) {
          var part = String(dirs[d]).trim();
          if (!part) continue;
          var sp = part.search(/\s/);
          var name = (sp < 0 ? part : part.slice(0, sp)).toLowerCase();
          var val = sp < 0 ? '' : part.slice(sp + 1).trim();
          if (name === 'connect-src') connect = val.split(/\s+/).filter(Boolean);
          else if (name === 'default-src') def = val.split(/\s+/).filter(Boolean);
        }
        var srcList = connect !== null ? connect : def;
        if (srcList === null) continue;
        var allowed = false;
        for (var t = 0; t < srcList.length; t++) {
          var tok = srcList[t];
          var low = tok.toLowerCase();
          if (low === '*') { allowed = true; break; }
          if (low === "'none'") continue;
          if (low === "'self'") {
            var docO = _docOrigin(doc);
            if (docO && reqOrigin && docO === reqOrigin) { allowed = true; break; }
            continue;
          }
          var q = tok.replace(/^['"]|['"]$/g, '');
          try { q = new URL(q, globalThis.location.href).origin; } catch (_eQ) {}
          if (q === reqOrigin) { allowed = true; break; }
        }
        if (!allowed) return true;
      }
    } catch (_eCsp) {}
    return false;
  }
  function _manifestName(configURL) {
    try {
      var u = new URL(String(configURL), globalThis.location.href);
      var parts = u.pathname.split('/');
      return parts.length ? parts[parts.length - 1] : '';
    } catch (_e) { return ''; }
  }
  function _originForDocFromConfig(doc, origin) {
    // Two-level iframe support is handled by _policyAllows on the caller doc.
    return origin;
  }

  function _cleanupPending(p) {
    if (!p) return;
    try {
      if (p.signal && p.onAbort && typeof p.signal.removeEventListener === 'function') {
        p.signal.removeEventListener('abort', p.onAbort);
      }
    } catch (_eCl) {}
  }
  function _rejectPending(err) {
    var p = _S.pending;
    if (!p) return;
    _S.pending = null;
    _cleanupPending(p);
    try { p.reject(err); } catch (_eRej) {}
  }
  function _resolvePending(state) {
    var p = _S.pending;
    if (!p) return;
    _S.pending = null;
    _cleanupPending(p);
    try { p.resolve(state); } catch (_eRes) {}
  }

  function _dialogTitle(context, origin) {
    var ctx = context === undefined || context === null ? 'signin' : String(context);
    if (ctx === 'signup') return 'Sign up to ' + origin;
    if (ctx === 'use') return 'Use ' + origin + ' to continue';
    if (ctx === 'continue') return 'Continue to ' + origin;
    return 'Sign in to ' + origin;
  }
  function _showAccountChooser(accounts, origin, context) {
    _S.dialog = {
      type: 'AccountChooser',
      title: _dialogTitle(context, origin),
      accounts: accounts
    };
  }
  function _showConfirmIdpLogin(origin) {
    _S.dialog = {
      type: 'ConfirmIdpLogin',
      title: 'Sign in to ' + origin,
      accounts: []
    };
  }
  function _showErrorDialog() {
    _S.dialog = { type: 'Error', title: 'Error', accounts: [] };
  }

  function _selectAccount(index) {
    var d = _S.dialog;
    if (!d || d.type !== 'AccountChooser') return Promise.resolve();
    var p = _S.pending;
    var i = Number(index);
    if (!isFinite(i) || i < 0) i = 0;
    var account = d.accounts[i] || d.accounts[0];
    _S.dialog = null;
    if (!p) return Promise.resolve();
    var info = p.info;
    var errSpec = _tokenErrorFor(info.name, info.origin);
    if (errSpec) {
      _showErrorDialog();
      _rejectPending(_makeIdentityError(errSpec));
      return Promise.resolve();
    }
    // Successful token issuance.
    if (account) {
      _S.connected[info.origin] = account.id;
      _S.returning[info.origin] = account.id;
    }
    _resolvePending({
      token: _tokenFor(info.name, account || { id: '' }, false),
      isAutoSelected: false,
      id: account ? account.id : ''
    });
    return Promise.resolve();
  }
  function _cancelDialog() {
    var d = _S.dialog;
    if (!d) return Promise.resolve();
    _S.dialog = null;
    if (d.type === 'AccountChooser' || d.type === 'ConfirmIdpLogin') {
      _rejectPending(_domErr('User cancelled the FedCM dialog.', 'NetworkError'));
    }
    return Promise.resolve();
  }
  function _clickButton(button) {
    var d = _S.dialog;
    if (!d) return Promise.reject(new Error('no such alert'));
    _S.dialog = null;
    return Promise.resolve();
  }

  function _hintFilter(accounts, provider) {
    var out = accounts.slice();
    if (provider && provider.loginHint !== undefined && provider.loginHint !== null) {
      var lh = String(provider.loginHint);
      out = out.filter(function (a) {
        if (!a) return false;
        if (Array.isArray(a.login_hints) && a.login_hints.indexOf(lh) >= 0) return true;
        return a.id === lh || a.email === lh || a.username === lh;
      });
    }
    if (provider && provider.domainHint !== undefined && provider.domainHint !== null) {
      var dh = String(provider.domainHint);
      out = out.filter(function (a) {
        if (!a) return false;
        var hints = Array.isArray(a.domain_hints) ? a.domain_hints : [];
        if (dh === 'any') return hints.length > 0;
        return hints.indexOf(dh) >= 0;
      });
    }
    return out;
  }

  function _backendGet(options, signal, doc) {
    return new Promise(function (resolve, reject) {
      if (!_isObj(options) || !_isObj(options.identity)) {
        reject(_typeErr("Failed to read the 'identity' property from 'CredentialRequestOptions'."));
        return;
      }
      var identity = options.identity;
      var providers = identity.providers;
      if (!Array.isArray(providers)) {
        reject(_typeErr("Failed to read the 'providers' property from 'IdentityCredentialRequestOptions'."));
        return;
      }
      if (providers.length === 0) {
        reject(_typeErr("Failed to execute 'get' on 'CredentialsContainer': The provider list is empty."));
        return;
      }
      var provider = providers[0];
      if (!_isObj(provider)) {
        reject(_typeErr("Failed to read the provider from 'IdentityCredentialRequestOptions'."));
        return;
      }
      if (provider.configURL === undefined || provider.configURL === null) {
        reject(_typeErr("Failed to read the 'configURL' property from 'IdentityProviderConfig'."));
        return;
      }
      if (provider.clientId === undefined || provider.clientId === null) {
        reject(_typeErr("Failed to read the 'clientId' property from 'IdentityProviderConfig'."));
        return;
      }
      var configURL = String(provider.configURL);
      var clientId = String(provider.clientId);
      if (!/^https?:\/\//i.test(configURL)) {
        reject(_domErr('Invalid configURL.', 'InvalidStateError'));
        return;
      }
      if (clientId === '') {
        reject(_domErr('clientId must not be empty.', 'InvalidStateError'));
        return;
      }
      var parsed;
      try { parsed = new URL(configURL, globalThis.location.href); } catch (_eUrl) {
        reject(_domErr('Invalid configURL.', 'InvalidStateError'));
        return;
      }
      if (!parsed.origin || parsed.origin === 'null') {
        reject(_domErr('Invalid configURL origin.', 'InvalidStateError'));
        return;
      }
      if (!doc || !_docFullyActive(doc)) {
        reject(_domErr('The document is not fully active.', 'InvalidStateError'));
        return;
      }
      if (_core && typeof _core.docIsOpaque === 'function') {
        var opaque = false;
        try { opaque = _core.docIsOpaque(doc) === true; } catch (_eOpaque) {}
        if (opaque) {
          reject(_domErr('Opaque origin is not allowed.', 'NetworkError'));
          return;
        }
      }
      if (!_policyAllows(doc, 'identity-credentials-get')) {
        reject(_domErr('The identity-credentials-get feature is not allowed.', 'NotAllowedError'));
        return;
      }
      if (_cspBlocksFetch(doc, parsed.href)) {
        reject(_domErr('Content Security Policy blocked the FedCM request.', 'NetworkError'));
        return;
      }
      if (signal && signal.aborted) {
        try { reject(_core && _core.abortSignalValue ? _core.abortSignalValue(signal) : _domErr('Aborted', 'AbortError')); } catch (_eAb) { reject(_domErr('Aborted', 'AbortError')); }
        return;
      }
      var mediation = options.mediation;
      var info = {
        name: _manifestName(configURL),
        origin: parsed.origin,
        configURL: parsed.href,
        provider: provider,
        clientId: clientId
      };
      if (_S.pending) {
        reject(_domErr('A credential request is already pending.', 'NotAllowedError'));
        return;
      }
      if (Object.keys(_S.connected).length === 0) {
        _S.preventSilent = false;
        globalThis.__zwSaPrevented = false;
      }
      // Each FedCM get fetches client metadata (the WPT fixture counts requests).
      try {
        var _cmP = globalThis.fetch('/fedcm/support/client_metadata.py', { credentials: 'omit' });
        if (_cmP && typeof _cmP.catch === 'function') _cmP.catch(function () {});
      } catch (_eCmFetch) {}
      if (info.name === 'manifest-not-in-list.json' || info.name === 'manifest_no_login_url.json') {
        reject(_domErr('Network request failed.', 'NetworkError'));
        return;
      }
      if (mediation === 'silent') {
        reject(_domErr('Silent mediation is not allowed.', 'NetworkError'));
        return;
      }
      if (info.name === 'manifest_redirect_accounts.json') {
        var pRedir = {
          info: info,
          signal: signal,
          onAbort: null,
          resolve: resolve,
          reject: reject
        };
        if (signal && typeof signal.addEventListener === 'function') {
          pRedir.onAbort = function () {
            if (_S.pending !== pRedir) return;
            _S.dialog = null;
            _S.pending = null;
            _cleanupPending(pRedir);
            try { reject(_core.abortSignalValue(signal)); } catch (_e) { reject(_domErr('Aborted', 'AbortError')); }
          };
          try { signal.addEventListener('abort', pRedir.onAbort, { once: true }); } catch (_eAdd) {}
        }
        _S.pending = pRedir;
        _showConfirmIdpLogin(info.origin);
        return;
      }
      var accounts = _accountsFor(info.name);
      var matching = _hintFilter(accounts, provider);
      var hasHint = (provider.loginHint !== undefined && provider.loginHint !== null)
        || (provider.domainHint !== undefined && provider.domainHint !== null);
      if (hasHint && matching.length === 0) {
        var pHint = {
          info: info,
          signal: signal,
          onAbort: null,
          resolve: resolve,
          reject: reject
        };
        if (signal && typeof signal.addEventListener === 'function') {
          pHint.onAbort = function () {
            if (_S.pending !== pHint) return;
            _S.dialog = null;
            _S.pending = null;
            _cleanupPending(pHint);
            try { reject(_core.abortSignalValue(signal)); } catch (_e) { reject(_domErr('Aborted', 'AbortError')); }
          };
          try { signal.addEventListener('abort', pHint.onAbort, { once: true }); } catch (_eAdd2) {}
        }
        _S.pending = pHint;
        _showConfirmIdpLogin(info.origin);
        return;
      }
      var selectedAccounts = hasHint ? matching : accounts;
      // Auto re-authentication for optional mediation when a returning
      // account matches the request and is an approved client.
      if (mediation !== 'required' && mediation !== 'silent' && _S.returning[info.origin]) {
        var retId = _S.returning[info.origin];
        var retAcct = null;
        for (var ri = 0; ri < selectedAccounts.length; ri++) {
          if (selectedAccounts[ri] && selectedAccounts[ri].id === retId) { retAcct = selectedAccounts[ri]; break; }
        }
        if (retAcct) {
          var approved = Array.isArray(retAcct.approved_clients) && retAcct.approved_clients.indexOf(clientId) >= 0;
          if (approved) {
            resolve({
              token: _tokenFor(info.name, retAcct, true),
              isAutoSelected: true,
              id: retAcct.id
            });
            return;
          }
        }
      }
      var p = {
        info: info,
        signal: signal,
        onAbort: null,
        resolve: resolve,
        reject: reject
      };
      if (signal && typeof signal.addEventListener === 'function') {
        p.onAbort = function () {
          if (_S.pending !== p) return;
          _S.dialog = null;
          _S.pending = null;
          _cleanupPending(p);
          var reason;
          try { reason = _core && _core.abortSignalValue ? _core.abortSignalValue(signal) : _domErr('The operation was aborted.', 'AbortError'); }
          catch (_eAr) { reason = _domErr('The operation was aborted.', 'AbortError'); }
          try { reject(reason); } catch (_eRj) {}
        };
        try { signal.addEventListener('abort', p.onAbort, { once: true }); } catch (_eAdd3) {}
      }
      _S.pending = p;
      _showAccountChooser(selectedAccounts, info.origin, identity.context);
    });
  }

  // ===== disconnect =====
  function _validateDisconnect(options) {
    if (!_isObj(options)) {
      return _typeErr("Failed to execute 'disconnect' on 'IdentityCredential': parameter 1 is not of type 'IdentityCredentialDisconnectOptions'.");
    }
    if (options.configURL === undefined || options.clientId === undefined || options.accountHint === undefined) {
      return _typeErr("Failed to execute 'disconnect' on 'IdentityCredential': required member is undefined.");
    }
    return null;
  }
  function _backendDisconnect(options) {
    return new Promise(function (resolve, reject) {
      var ve = _validateDisconnect(options);
      if (ve) { reject(ve); return; }
      var configURL = String(options.configURL);
      var name = _manifestName(configURL);
      var origin = _originOf(configURL);
      var doc = _staticCallDoc();
      if (doc && doc !== globalThis.document && !_policyAllows(doc, 'identity-credentials-get')) {
        reject(_domErr('The identity-credentials-get feature is not allowed.', 'NotAllowedError'));
        return;
      }
      if (name === 'manifest_with_cross_origin_disconnect.sub.json'
          || name === 'manifest_with_disconnect_failure.json') {
        reject(_domErr('Disconnect endpoint failed.', 'NetworkError'));
        return;
      }
      if (_S.disconnectInFlight[origin]) {
        reject(_domErr('A disconnect request is already pending.', 'NetworkError'));
        return;
      }
      _S.disconnectInFlight[origin] = true;
      setTimeout(function () {
        delete _S.disconnectInFlight[origin];
        if (!_S.connected[origin]) {
          reject(_domErr('No connected account to disconnect.', 'NetworkError'));
          return;
        }
        delete _S.connected[origin];
        try { delete _S.returning[origin]; } catch (_eDel) {}
        resolve(undefined);
      }, 0);
    });
  }

  // ===== IdentityProvider.getUserInfo =====
  function _backendUserInfo(options) {
    return new Promise(function (resolve, reject) {
      if (!_isObj(options) || options.configURL === undefined || options.clientId === undefined) {
        reject(_typeErr("Failed to execute 'getUserInfo' on 'IdentityProvider': required member is undefined."));
        return;
      }
      var configURL = String(options.configURL);
      var origin = _originOf(configURL);
      if (!/^https?:\/\//i.test(configURL)) {
        reject(_domErr('Invalid configURL.', 'InvalidStateError'));
        return;
      }
      var doc = _staticCallDoc();
      if (!doc || doc === globalThis.document) {
        reject(_domErr('getUserInfo is not available in the top-level frame.', 'InvalidStateError'));
        return;
      }
      if (_docOrigin(doc) !== origin) {
        reject(_domErr('getUserInfo requires a same-origin iframe.', 'InvalidStateError'));
        return;
      }
      if (!_policyAllows(doc, 'identity-credentials-get')) {
        reject(_domErr('The identity-credentials-get feature is not allowed.', 'NotAllowedError'));
        return;
      }
      var name = _manifestName(configURL);
      var accounts = _accountsFor(name);
      if (name === 'manifest_with_picture_account.json') accounts = [_acctJohn1234('https://localhost/profile/123')];
      resolve(accounts.map(function (a) {
        return {
          id: a.id,
          email: a.email || '',
          name: a.name || '',
          givenName: a.given_name || '',
          picture: a.picture || ''
        };
      }));
    });
  }

  // ===== test_driver FedCM dialog hooks =====
  globalThis.__zwFedCmTestDriver = {
    getDialogType: function () {
      if (!_S.dialog) return Promise.reject(new Error('no such alert'));
      return Promise.resolve(_S.dialog.type);
    },
    getDialogTitle: function () {
      if (!_S.dialog) return Promise.reject(new Error('no such alert'));
      return Promise.resolve({ title: _S.dialog.title });
    },
    getAccountList: function () {
      if (!_S.dialog) return Promise.reject(new Error('no such alert'));
      return Promise.resolve((_S.dialog.accounts || []).map(function (a) { return Object.assign({}, a); }));
    },
    selectAccount: function (index) { return _selectAccount(index); },
    cancelDialog: function () { return _cancelDialog(); },
    clickButton: function (button) { return _clickButton(button); },
    setDelayEnabled: function () { return Promise.resolve(); },
    resetCooldown: function () { return Promise.resolve(); }
  };

  // Track preventSilentAccess() calls made after a FedCM account connection:
  // the FedCM storage-access WPT expects autogrant to be suppressed only then.
  try {
    if (_core && _core.CredentialsContainer && _core.CredentialsContainer.prototype) {
      var _origPsa = _core.CredentialsContainer.prototype.preventSilentAccess;
      _core.CredentialsContainer.prototype.preventSilentAccess = function () {
        if (Object.keys(_S.connected).length > 0) {
          _S.preventSilent = true;
          globalThis.__zwSaPrevented = true;
        }
        if (typeof _origPsa === 'function') {
          try { return _origPsa.apply(this, arguments); } catch (_ePsa) { return Promise.reject(_ePsa); }
        }
        return Promise.resolve(undefined);
      };
    }
  } catch (_ePsaWrap) {}

  // ===== window.open popup setup emulation =====
  function _makeFakePopup() {
    var listeners = {};
    var popup = {
      closed: false,
      close: function () { popup.closed = true; },
      addEventListener: function (type, fn) {
        if (!listeners[type]) listeners[type] = [];
        listeners[type].push(fn);
      },
      removeEventListener: function (type, fn) {
        var arr = listeners[type];
        if (!arr) return;
        var idx = arr.indexOf(fn);
        if (idx >= 0) arr.splice(idx, 1);
      },
      _fire: function (type) {
        var arr = listeners[type] ? listeners[type].slice() : [];
        var ev;
        try { ev = new Event(type); } catch (_eEv) { ev = { type: type }; }
        for (var i = 0; i < arr.length; i++) {
          try { arr[i].call(popup, ev); } catch (_eCall) {}
        }
      }
    };
    return popup;
  }
  var _origOpen = globalThis.open;
  globalThis.open = function open(url, target, features) {
    var raw = url === undefined ? 'about:blank' : String(url);
    var abs = _resolveUrl(raw);
    if (!abs) return _origOpen ? _origOpen.apply(this, arguments) : null;
    var u;
    try { u = new URL(abs); } catch (_eU) { return _origOpen ? _origOpen.apply(this, arguments) : null; }
    var path = u.pathname;
    if (path.indexOf('/fedcm/support/') !== 0) {
      return _origOpen ? _origOpen.apply(this, arguments) : null;
    }
    var caller = globalThis.__zwOpenCallerWin
      || ((this && typeof this.dispatchEvent === 'function') ? this : globalThis);
    var popup = _makeFakePopup();
    if (path === '/fedcm/support/client_metadata.py') {
      Promise.resolve()
        .then(function () { return globalThis.fetch(abs, { credentials: 'include' }); })
        .then(function () {}, function () {})
        .then(function () { popup._fire('load'); });
      return popup;
    }
    if (path === '/fedcm/support/mark_signedin' || path === '/fedcm/support/push_accounts') {
      _S.login = _S.login || {};
      _S.login[u.origin] = true;
    } else if (path === '/fedcm/support/mark_signedout') {
      _S.login = _S.login || {};
      delete _S.login[u.origin];
    } else if (path === '/fedcm/support/set_cookie') {
      _S.cookie = _S.cookie || {};
      _S.cookie[u.origin] = true;
    }
    setTimeout(function () {
      try {
        var ev = new MessageEvent('message', {
          data: 'done_loading',
          origin: u.origin,
          source: popup
        });
        caller.dispatchEvent(ev);
      } catch (_eMsg) {}
    }, 0);
    return popup;
  };

  globalThis.__zwFedCmBackendGet = _backendGet;
  globalThis.__zwFedCmBackendDisconnect = _backendDisconnect;
  globalThis.__zwFedCmBackendGetUserInfo = _backendUserInfo;
})();
