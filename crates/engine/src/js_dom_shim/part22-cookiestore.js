// ============================================================================
// part22-cookiestore.js — W3C Cookie Store API
// https://cookiestore.spec.whatwg.org/
// ============================================================================
// [SecureContext] CookieStore / CookieChangeEvent / CookieStoreManager /
// window.cookieStore / ServiceWorkerRegistration.prototype.cookies.
// 共享 part06.js 的 RFC 6265bis in-JS cookie jar（__zwCookieJarBridge），
// 支持 cookieStore.get/getAll/set/delete 与 onchange 事件同步。
(function () {
  if (globalThis.isSecureContext !== true) return;
  if (typeof globalThis.CookieStore === 'function') return;

  var _csBrand = {};
  var _csmBrand = {};
  var MAX_COOKIE_BYTES = 4096;
  var MAX_EXPIRY_MS = 400 * 24 * 60 * 60 * 1000;

  function _utf8ByteLength(str) {
    var len = 0;
    for (var i = 0; i < str.length; i++) {
      var c = str.charCodeAt(i);
      if (c < 0x80) {
        len += 1;
      } else if (c < 0x800) {
        len += 2;
      } else if (c >= 0xD800 && c <= 0xDBFF && i + 1 < str.length) {
        var c2 = str.charCodeAt(i + 1);
        if (c2 >= 0xDC00 && c2 <= 0xDFFF) {
          len += 4;
          i++;
        } else {
          len += 3;
        }
      } else {
        len += 3;
      }
    }
    return len;
  }

  function _hasInvalidCookieChars(str) {
    for (var i = 0; i < str.length; i++) {
      var c = str.charCodeAt(i);
      // RFC 6265bis / Cookie Store API: reject CTLs (\x00-\x08, \x0A-\x1F, \x7F) and ';' (\x3B)
      if (c <= 0x08 || (c >= 0x0A && c <= 0x1F) || c === 0x3B || c === 0x7F) {
        return true;
      }
    }
    return false;
  }

  function _hasLeadingOrTrailingAsciiWsp(str) {
    if (!str.length) return false;
    var first = str.charCodeAt(0);
    var last = str.charCodeAt(str.length - 1);
    return first === 0x20 || first === 0x09 || last === 0x20 || last === 0x09;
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

  // 捕获文档创建 URL（history.pushState 后仍以 creation URL 作为 cookieStore 基准，
  // 见 https://cookiestore.spec.whatwg.org/#CookieStore 与 cookieStore_get_set_creation_url）。
  var _creationHref = (globalThis.location && globalThis.location.href)
    ? String(globalThis.location.href)
    : 'https://localhost/';

  function _currentUrl() {
    try {
      return new URL(_creationHref);
    } catch (_e) {
      return new URL('https://localhost/');
    }
  }

  function _stripHash(u) {
    return u.origin + u.pathname + u.search;
  }

  function _trimCookieWsp(str) {
    return str.replace(/^[ \t]+|[ \t]+$/g, '');
  }

  function _bridge() {
    return globalThis.__zwCookieJarBridge || null;
  }

  function _cloneCookieItem(item, isDeleted) {
    if (isDeleted && item.value === undefined) {
      return { name: String(item.name == null ? '' : item.name) };
    }
    return {
      name: String(item.name == null ? '' : item.name),
      value: String(item.value == null ? '' : item.value)
    };
  }

  function _normalizeItemList(raw, isDeleted) {
    var out = [];
    if (raw != null) {
      var arr = Array.from(raw);
      for (var i = 0; i < arr.length; i++) {
        var entry = arr[i];
        if (!entry || typeof entry !== 'object') {
          throw new TypeError('CookieListItem must be an object');
        }
        out.push(_cloneCookieItem(entry, isDeleted));
      }
    }
    return Object.freeze(out);
  }

  // §4.1 CookieChangeEvent (https://cookiestore.spec.whatwg.org/#CookieChangeEvent)
  // WebIDL constructor length = 1（第二参 optional）。
  function CookieChangeEvent(type) {
    var eventInitDict = arguments[1];
    if (!(this instanceof CookieChangeEvent)) {
      throw new TypeError("Failed to construct 'CookieChangeEvent': Please use the 'new' operator.");
    }
    if (arguments.length < 1) {
      throw new TypeError("Failed to construct 'CookieChangeEvent': 1 argument required, but only 0 present.");
    }
    var init = eventInitDict === undefined || eventInitDict === null ? {} : eventInitDict;
    if (typeof init !== 'object') {
      throw new TypeError("Failed to construct 'CookieChangeEvent': parameter 2 is not of type 'CookieChangeEventInit'.");
    }
    var ev;
    if (typeof globalThis.Event === 'function') {
      ev = new globalThis.Event(String(type), init);
      Object.setPrototypeOf(ev, CookieChangeEvent.prototype);
    } else {
      ev = this;
      ev.type = String(type);
    }
    var changed = _normalizeItemList(init.changed, false);
    var deleted = _normalizeItemList(init.deleted, true);
    Object.defineProperty(ev, '_zwChanged', { value: changed, writable: false, enumerable: false, configurable: false });
    Object.defineProperty(ev, '_zwDeleted', { value: deleted, writable: false, enumerable: false, configurable: false });
    return ev;
  }
  if (typeof globalThis.Event === 'function') {
    Object.setPrototypeOf(CookieChangeEvent, globalThis.Event);
    CookieChangeEvent.prototype = Object.create(globalThis.Event.prototype);
  }
  Object.defineProperty(CookieChangeEvent.prototype, 'constructor', {
    value: CookieChangeEvent, writable: true, enumerable: false, configurable: true
  });
  var _cceChangedGet = function () {
    if (!(this instanceof CookieChangeEvent)) throw new TypeError('Illegal invocation');
    return this._zwChanged;
  };
  var _cceDeletedGet = function () {
    if (!(this instanceof CookieChangeEvent)) throw new TypeError('Illegal invocation');
    return this._zwDeleted;
  };
  Object.defineProperty(_cceChangedGet, 'name', { value: 'get changed', configurable: true });
  Object.defineProperty(_cceDeletedGet, 'name', { value: 'get deleted', configurable: true });
  Object.defineProperty(CookieChangeEvent.prototype, 'changed', {
    enumerable: true, configurable: true, get: _cceChangedGet
  });
  Object.defineProperty(CookieChangeEvent.prototype, 'deleted', {
    enumerable: true, configurable: true, get: _cceDeletedGet
  });
  if (typeof Symbol === 'function' && Symbol.toStringTag) {
    Object.defineProperty(CookieChangeEvent.prototype, Symbol.toStringTag, {
      value: 'CookieChangeEvent', writable: false, enumerable: false, configurable: true
    });
  }
  Object.defineProperty(CookieChangeEvent, 'prototype', {
    writable: false, enumerable: false, configurable: false
  });
  Object.defineProperty(globalThis, 'CookieChangeEvent', {
    value: CookieChangeEvent, writable: true, enumerable: false, configurable: true
  });

  // §3 CookieStore (https://cookiestore.spec.whatwg.org/#CookieStore)
  function CookieStore() {
    if (arguments[0] !== _csBrand) {
      throw new TypeError('Illegal constructor');
    }
    var target;
    if (typeof globalThis.EventTarget === 'function') {
      target = new globalThis.EventTarget();
      Object.setPrototypeOf(target, CookieStore.prototype);
    } else {
      target = this;
    }
    Object.defineProperty(target, '_zwOnChange', {
      value: null, writable: true, enumerable: false, configurable: true
    });
    return target;
  }
  if (typeof globalThis.EventTarget === 'function') {
    Object.setPrototypeOf(CookieStore, globalThis.EventTarget);
    CookieStore.prototype = Object.create(globalThis.EventTarget.prototype);
  }
  Object.defineProperty(CookieStore.prototype, 'constructor', {
    value: CookieStore, writable: true, enumerable: false, configurable: true
  });

  var _csOnChangeGet = function () {
    if (!(this instanceof CookieStore)) throw new TypeError('Illegal invocation');
    return this._zwOnChange || null;
  };
  var _csOnChangeSet = function (fn) {
    if (!(this instanceof CookieStore)) throw new TypeError('Illegal invocation');
    var prev = this._zwOnChange;
    if (typeof prev === 'function' && typeof this.removeEventListener === 'function') {
      this.removeEventListener('change', prev);
    }
    var next = typeof fn === 'function' ? fn : null;
    this._zwOnChange = next;
    if (next && typeof this.addEventListener === 'function') {
      this.addEventListener('change', next);
    }
  };
  Object.defineProperty(_csOnChangeGet, 'name', { value: 'get onchange', configurable: true });
  Object.defineProperty(_csOnChangeSet, 'name', { value: 'set onchange', configurable: true });
  Object.defineProperty(CookieStore.prototype, 'onchange', {
    enumerable: true, configurable: true, get: _csOnChangeGet, set: _csOnChangeSet
  });

  function _pruneExpired(jar, now) {
    for (var i = jar.length - 1; i >= 0; i--) {
      if (jar[i].expiry !== null && jar[i].expiry <= now) {
        jar.splice(i, 1);
      }
    }
  }

  function _queryCookies(nameOrOptions, argc, requireFilter) {
    return new Promise(function (resolve, reject) {
      if (_isOpaqueOrigin()) {
        reject(_makeDomError('CookieStore is not allowed in an opaque origin.', 'SecurityError'));
        return;
      }
      var filterName;
      var filterUrlStr;
      var hasName = false;
      var hasUrl = false;
      if (argc >= 1 && nameOrOptions !== undefined && nameOrOptions !== null) {
        if (typeof nameOrOptions === 'string') {
          filterName = _trimCookieWsp(nameOrOptions);
          hasName = true;
        } else if (typeof nameOrOptions === 'object') {
          if (nameOrOptions.name !== undefined) {
            filterName = _trimCookieWsp(String(nameOrOptions.name));
            hasName = true;
          }
          if (nameOrOptions.url !== undefined) {
            filterUrlStr = String(nameOrOptions.url);
            hasUrl = true;
          }
        } else {
          filterName = _trimCookieWsp(String(nameOrOptions));
          hasName = true;
        }
      }
      if (requireFilter && !hasName && !hasUrl) {
        reject(new TypeError("Failed to execute 'get' on 'CookieStore': CookieStoreGetOptions must not be empty."));
        return;
      }
      var curUrl = _currentUrl();
      var targetUrl = curUrl;
      if (filterUrlStr !== undefined) {
        try {
          targetUrl = new URL(filterUrlStr, curUrl.href);
        } catch (_eUrl) {
          reject(new TypeError("Invalid URL '" + filterUrlStr + "'"));
          return;
        }
        // Window 语境下 options.url（去 fragment）必须等于文档 creation URL（或当前同源 URL）
        if (targetUrl.origin !== curUrl.origin || _stripHash(targetUrl) !== _stripHash(curUrl)) {
          reject(new TypeError('URL must match the document URL'));
          return;
        }
      }
      var b = _bridge();
      if (!b) {
        resolve([]);
        return;
      }
      var jar = b.getJar();
      var now = Date.now();
      _pruneExpired(jar, now);
      var host = String(targetUrl.hostname || '').toLowerCase();
      var reqPath = String(targetUrl.pathname || '/');
      var hits = [];
      for (var i = 0; i < jar.length; i++) {
        var c = jar[i];
        if (c.httpOnly) continue;
        if (!b.domainMatch(host, c.domain, c.hostOnly)) continue;
        if (!b.pathMatch(reqPath, c.path)) continue;
        if (filterName !== undefined && c.name !== filterName) continue;
        hits.push(c);
      }
      // RFC 6265bis §5.4: longest path first, then creation order
      hits.sort(function (a, bItem) { return bItem.path.length - a.path.length; });
      var out = [];
      for (var k = 0; k < hits.length; k++) {
        out.push({ name: hits[k].name, value: hits[k].value });
      }
      resolve(out);
    });
  }

  CookieStore.prototype.getAll = function getAll() {
    if (!(this instanceof CookieStore)) {
      return Promise.reject(new TypeError('Illegal invocation'));
    }
    return _queryCookies(arguments[0], arguments.length, false);
  };

  CookieStore.prototype.get = function get() {
    if (!(this instanceof CookieStore)) {
      return Promise.reject(new TypeError('Illegal invocation'));
    }
    return _queryCookies(arguments[0], arguments.length, true).then(function (list) {
      return list.length > 0 ? list[0] : null;
    });
  };

  function _dispatchCookieChange(changed, deleted) {
    if ((!changed || !changed.length) && (!deleted || !deleted.length)) return;
    Promise.resolve().then(function () {
      if (!_windowCookieStore) return;
      try {
        var ev = new CookieChangeEvent('change', {
          changed: changed || [],
          deleted: deleted || []
        });
        _windowCookieStore.dispatchEvent(ev);
      } catch (_eEv) {}
    });
  }

  function _validateDomain(rawDomain, host) {
    var d = String(rawDomain);
    if (!d) throw new TypeError('Cookie domain cannot be empty');
    if (d.charAt(0) === '.') throw new TypeError("Cookie domain cannot start with '.'");
    if (_hasInvalidCookieChars(d) || /\s/.test(d)) {
      throw new TypeError('Cookie domain contains invalid characters');
    }
    var lower = d.toLowerCase();
    // IP 地址不能带 Domain 属性（只能 host-only）
    if (/^[\d.]+$/.test(host) || host.indexOf(':') >= 0) {
      if (lower !== host) throw new TypeError('Cookie domain must match host');
    }
    var b = _bridge();
    if (!b || !b.domainMatch(host, lower, false)) {
      throw new TypeError('Cookie domain must domain-match current host');
    }
    return lower;
  }

  function _validatePath(rawPath, curPath) {
    if (rawPath === undefined || rawPath === null) return '/';
    var p = String(rawPath);
    if (p === '') {
      var b = _bridge();
      return b ? b.defaultPath(curPath) : '/';
    }
    if (p.charAt(0) !== '/') {
      throw new TypeError("Cookie path must start with '/'");
    }
    if (_hasInvalidCookieChars(p)) {
      throw new TypeError('Cookie path contains invalid characters');
    }
    if (p.length > 1 && p.charAt(p.length - 1) !== '/') {
      // Cookie Store spec §3.3 step 14: append '/' if path does not end with '/'?
      // Wait: spec keeps path as given unless ending check applies; keep exact path.
    }
    return p;
  }

  CookieStore.prototype.set = function set(optionsOrName) {
    var self = this;
    var argc = arguments.length;
    var arg0 = optionsOrName;
    var arg1 = arguments[1];
    return new Promise(function (resolve, reject) {
      if (!(self instanceof CookieStore)) {
        reject(new TypeError('Illegal invocation'));
        return;
      }
      if (_isOpaqueOrigin()) {
        reject(_makeDomError('CookieStore.set() is not allowed in an opaque origin.', 'SecurityError'));
        return;
      }
      if (argc < 1) {
        reject(new TypeError("Failed to execute 'set' on 'CookieStore': 1 argument required, but only 0 present."));
        return;
      }
      var opts;
      if (argc >= 2 || typeof arg0 !== 'object' || arg0 === null) {
        if (argc < 2) {
          reject(new TypeError("Failed to execute 'set' on 'CookieStore': 2 arguments required when name is a string."));
          return;
        }
        opts = { name: arg0, value: arg1 };
      } else {
        opts = arg0;
      }
      if (opts.name === undefined || opts.value === undefined) {
        reject(new TypeError("Failed to execute 'set' on 'CookieStore': name and value are required."));
        return;
      }
      var name, value;
      try {
        name = String(opts.name);
        value = String(opts.value);
      } catch (e) {
        reject(e);
        return;
      }
      // Cookie Store spec §3.3 validation
      if (_hasInvalidCookieChars(name) || _hasInvalidCookieChars(value)) {
        reject(new TypeError('Cookie name or value contains invalid characters'));
        return;
      }
      if (_hasLeadingOrTrailingAsciiWsp(name) || _hasLeadingOrTrailingAsciiWsp(value)) {
        reject(new TypeError('Cookie name or value cannot have leading or trailing whitespace'));
        return;
      }
      if (name.indexOf('=') >= 0) {
        reject(new TypeError("Cookie name cannot contain '='"));
        return;
      }
      if (name === '' && value === '') {
        reject(new TypeError('Cookie name and value cannot both be empty'));
        return;
      }
      if (name === '' && value.indexOf('=') >= 0) {
        reject(new TypeError("Cookie value cannot contain '=' when name is empty"));
        return;
      }
      if (_utf8ByteLength(name) + _utf8ByteLength(value) > MAX_COOKIE_BYTES) {
        reject(new TypeError('Cookie name and value exceed 4096 bytes'));
        return;
      }
      var lowerName = name.toLowerCase();
      if (lowerName.indexOf('__http-') === 0 || lowerName.indexOf('__host-http-') === 0) {
        reject(new TypeError('HttpOnly cookie prefixes cannot be set via CookieStore'));
        return;
      }
      var sameSite = opts.sameSite === undefined ? 'strict' : String(opts.sameSite);
      if (sameSite !== 'strict' && sameSite !== 'lax' && sameSite !== 'none') {
        reject(new TypeError("Invalid sameSite value '" + sameSite + "'"));
        return;
      }

      var curUrl = _currentUrl();
      var host = String(curUrl.hostname || '').toLowerCase();
      var curPath = String(curUrl.pathname || '/');
      var domain = host;
      var hostOnly = true;
      var path = '/';
      try {
        if (opts.domain !== undefined && opts.domain !== null) {
          domain = _validateDomain(opts.domain, host);
          hostOnly = false;
        }
        path = _validatePath(opts.path, curPath);
      } catch (e) {
        reject(e);
        return;
      }
      if (lowerName.indexOf('__host-') === 0) {
        if (!hostOnly) {
          reject(new TypeError('__Host- cookies must not specify a domain'));
          return;
        }
        if (path !== '/') {
          reject(new TypeError("__Host- cookies must have path '/'"));
          return;
        }
      }

      var now = Date.now();
      var expiry = null;
      var hasExpires = opts.expires !== undefined && opts.expires !== null;
      var hasMaxAge = opts.maxAge !== undefined && opts.maxAge !== null;
      if (hasExpires && hasMaxAge) {
        reject(new TypeError('Cannot specify both expires and maxAge'));
        return;
      }
      if (hasMaxAge) {
        var ma = Number(opts.maxAge);
        if (!isFinite(ma)) {
          reject(new TypeError('Invalid maxAge'));
          return;
        }
        expiry = ma <= 0 ? (now - 1) : Math.min(now + ma * 1000, now + MAX_EXPIRY_MS);
      } else if (hasExpires) {
        var expNum = (opts.expires instanceof Date) ? opts.expires.getTime() : Number(opts.expires);
        if (!isFinite(expNum)) {
          reject(new TypeError('Invalid expires'));
          return;
        }
        expiry = Math.min(expNum, now + MAX_EXPIRY_MS);
      }

      var b = _bridge();
      if (!b) {
        resolve(undefined);
        return;
      }
      var jar = b.getJar();
      _pruneExpired(jar, now);
      var key = name + '\n' + domain + '\n' + path;
      var existingIdx = -1;
      for (var i = 0; i < jar.length; i++) {
        if (jar[i].key === key) {
          existingIdx = i;
          break;
        }
      }
      if (expiry !== null && expiry <= now) {
        if (existingIdx >= 0) {
          var removed = jar.splice(existingIdx, 1)[0];
          if (!removed.httpOnly && b.pathMatch(curPath, removed.path)) {
            _dispatchCookieChange([], [{ name: removed.name }]);
          }
        }
        resolve(undefined);
        return;
      }
      var newCookie = {
        key: key,
        name: name,
        value: value,
        domain: domain,
        hostOnly: hostOnly,
        path: path,
        secure: true,
        httpOnly: false,
        sameSite: sameSite,
        partitioned: Boolean(opts.partitioned),
        expiry: expiry
      };
      var changed = true;
      if (existingIdx >= 0) {
        var prev = jar[existingIdx];
        if (prev.httpOnly) {
          // Cannot overwrite HttpOnly cookie from JS
          resolve(undefined);
          return;
        }
        if (prev.value === value && prev.expiry === expiry && prev.sameSite === sameSite && prev.partitioned === newCookie.partitioned) {
          changed = false;
        }
        jar[existingIdx] = newCookie;
      } else {
        jar.push(newCookie);
      }
      if (changed && b.pathMatch(curPath, path)) {
        _dispatchCookieChange([{ name: name, value: value }], []);
      }
      resolve(undefined);
    });
  };

  CookieStore.prototype.delete = function _delete(optionsOrName) {
    var self = this;
    var argc = arguments.length;
    var arg0 = optionsOrName;
    return new Promise(function (resolve, reject) {
      if (!(self instanceof CookieStore)) {
        reject(new TypeError('Illegal invocation'));
        return;
      }
      if (_isOpaqueOrigin()) {
        reject(_makeDomError('CookieStore.delete() is not allowed in an opaque origin.', 'SecurityError'));
        return;
      }
      if (argc < 1) {
        reject(new TypeError("Failed to execute 'delete' on 'CookieStore': 1 argument required, but only 0 present."));
        return;
      }
      var opts;
      if (typeof arg0 === 'object' && arg0 !== null) {
        opts = arg0;
      } else {
        opts = { name: arg0 };
      }
      if (opts.name === undefined) {
        reject(new TypeError("Failed to execute 'delete' on 'CookieStore': name is required."));
        return;
      }
      var name;
      try { name = String(opts.name); } catch (e) { reject(e); return; }
      if (_hasInvalidCookieChars(name) || _hasLeadingOrTrailingAsciiWsp(name) || name.indexOf('=') >= 0) {
        reject(new TypeError('Invalid cookie name'));
        return;
      }
      var curUrl = _currentUrl();
      var host = String(curUrl.hostname || '').toLowerCase();
      var curPath = String(curUrl.pathname || '/');
      var domain = host;
      var hostOnly = true;
      var path = '/';
      try {
        if (opts.domain !== undefined && opts.domain !== null) {
          domain = _validateDomain(opts.domain, host);
          hostOnly = false;
        }
        path = _validatePath(opts.path, curPath);
      } catch (e) {
        reject(e);
        return;
      }
      var lowerName = name.toLowerCase();
      if (lowerName.indexOf('__host-') === 0 && (!hostOnly || path !== '/')) {
        reject(new TypeError('Invalid __Host- delete options'));
        return;
      }

      var b = _bridge();
      if (!b) {
        resolve(undefined);
        return;
      }
      var jar = b.getJar();
      var now = Date.now();
      _pruneExpired(jar, now);
      var key = name + '\n' + domain + '\n' + path;
      for (var i = 0; i < jar.length; i++) {
        if (jar[i].key === key) {
          if (jar[i].httpOnly) break;
          var removed = jar.splice(i, 1)[0];
          if (b.pathMatch(curPath, removed.path)) {
            _dispatchCookieChange([], [{ name: removed.name }]);
          }
          break;
        }
      }
      resolve(undefined);
    });
  };
  try { Object.defineProperty(CookieStore.prototype.delete, 'name', { value: 'delete', configurable: true }); } catch (_e) {}

  if (typeof Symbol === 'function' && Symbol.toStringTag) {
    Object.defineProperty(CookieStore.prototype, Symbol.toStringTag, {
      value: 'CookieStore', writable: false, enumerable: false, configurable: true
    });
  }
  Object.defineProperty(CookieStore, 'prototype', {
    writable: false, enumerable: false, configurable: false
  });
  Object.defineProperty(globalThis, 'CookieStore', {
    value: CookieStore, writable: true, enumerable: false, configurable: true
  });

  // §4.2 CookieStoreManager (https://cookiestore.spec.whatwg.org/#CookieStoreManager)
  function CookieStoreManager() {
    if (arguments[0] !== _csmBrand) {
      throw new TypeError('Illegal constructor');
    }
    Object.defineProperty(this, '_zwSubs', {
      value: [], writable: true, enumerable: false, configurable: true
    });
  }
  CookieStoreManager.prototype.subscribe = function subscribe(subscriptions) {
    var self = this;
    return new Promise(function (resolve, reject) {
      if (!(self instanceof CookieStoreManager)) {
        reject(new TypeError('Illegal invocation'));
        return;
      }
      if (arguments.length < 0 || subscriptions == null) {
        reject(new TypeError('subscriptions is required'));
        return;
      }
      var list;
      try { list = Array.from(subscriptions); } catch (e) { reject(e); return; }
      var curUrl = _currentUrl();
      for (var i = 0; i < list.length; i++) {
        var sub = list[i];
        if (!sub || typeof sub !== 'object') {
          reject(new TypeError('Subscription must be an object'));
          return;
        }
        var urlStr = sub.url !== undefined ? String(sub.url) : curUrl.href;
        var resolved;
        try { resolved = new URL(urlStr, curUrl.href); } catch (e) { reject(new TypeError('Invalid subscription URL')); return; }
        var item = { url: resolved.href };
        if (sub.name !== undefined) item.name = String(sub.name);
        var dup = false;
        for (var j = 0; j < self._zwSubs.length; j++) {
          if (self._zwSubs[j].url === item.url && self._zwSubs[j].name === item.name) { dup = true; break; }
        }
        if (!dup) self._zwSubs.push(item);
      }
      resolve(undefined);
    });
  };
  CookieStoreManager.prototype.getSubscriptions = function getSubscriptions() {
    var self = this;
    return new Promise(function (resolve, reject) {
      if (!(self instanceof CookieStoreManager)) {
        reject(new TypeError('Illegal invocation'));
        return;
      }
      resolve(self._zwSubs.map(function (s) {
        var copy = { url: s.url };
        if (s.name !== undefined) copy.name = s.name;
        return copy;
      }));
    });
  };
  CookieStoreManager.prototype.unsubscribe = function unsubscribe(subscriptions) {
    var self = this;
    return new Promise(function (resolve, reject) {
      if (!(self instanceof CookieStoreManager)) {
        reject(new TypeError('Illegal invocation'));
        return;
      }
      var list;
      try { list = Array.from(subscriptions); } catch (e) { reject(e); return; }
      var curUrl = _currentUrl();
      for (var i = 0; i < list.length; i++) {
        var sub = list[i];
        if (!sub || typeof sub !== 'object') continue;
        var urlStr = sub.url !== undefined ? String(sub.url) : curUrl.href;
        var resolvedHref = urlStr;
        try { resolvedHref = new URL(urlStr, curUrl.href).href; } catch (_e) {}
        var name = sub.name !== undefined ? String(sub.name) : undefined;
        for (var j = self._zwSubs.length - 1; j >= 0; j--) {
          if (self._zwSubs[j].url === resolvedHref && self._zwSubs[j].name === name) {
            self._zwSubs.splice(j, 1);
          }
        }
      }
      resolve(undefined);
    });
  };
  if (typeof Symbol === 'function' && Symbol.toStringTag) {
    Object.defineProperty(CookieStoreManager.prototype, Symbol.toStringTag, {
      value: 'CookieStoreManager', writable: false, enumerable: false, configurable: true
    });
  }
  Object.defineProperty(CookieStoreManager, 'prototype', {
    writable: false, enumerable: false, configurable: false
  });
  Object.defineProperty(globalThis, 'CookieStoreManager', {
    value: CookieStoreManager, writable: true, enumerable: false, configurable: true
  });

  // ServiceWorkerRegistration.prototype.cookies ([SameObject])
  if (typeof globalThis.ServiceWorkerRegistration === 'function'
      && globalThis.ServiceWorkerRegistration.prototype
      && !Object.prototype.hasOwnProperty.call(globalThis.ServiceWorkerRegistration.prototype, 'cookies')) {
    var _swrCookiesGet = function () {
      if (!(this instanceof globalThis.ServiceWorkerRegistration)) {
        throw new TypeError('Illegal invocation');
      }
      if (!this._zwCookiesManager) {
        Object.defineProperty(this, '_zwCookiesManager', {
          value: new CookieStoreManager(_csmBrand),
          writable: false, enumerable: false, configurable: false
        });
      }
      return this._zwCookiesManager;
    };
    Object.defineProperty(_swrCookiesGet, 'name', { value: 'get cookies', configurable: true });
    Object.defineProperty(globalThis.ServiceWorkerRegistration.prototype, 'cookies', {
      enumerable: true, configurable: true, get: _swrCookiesGet
    });
  }

  // 挂载 [SameObject] window.cookieStore
  var _windowCookieStore = new CookieStore(_csBrand);
  var _winCsGet = function () {
    if (this !== globalThis && this !== globalThis.window) {
      throw new TypeError('Illegal invocation');
    }
    return _windowCookieStore;
  };
  Object.defineProperty(_winCsGet, 'name', { value: 'get cookieStore', configurable: true });
  Object.defineProperty(globalThis, 'cookieStore', {
    enumerable: true, configurable: true, get: _winCsGet
  });

  // part18-exclude-idl.js 在装载后微任务中可能包装 EventTarget/Event 构造器，
  // 紧随其后同步 CookieStore / CookieChangeEvent 的 [[Prototype]] 以对齐 idlharness。
  Promise.resolve().then(function () {
    try {
      if (typeof globalThis.EventTarget === 'function' && Object.getPrototypeOf(CookieStore) !== globalThis.EventTarget) {
        Object.setPrototypeOf(CookieStore, globalThis.EventTarget);
      }
      if (typeof globalThis.Event === 'function' && Object.getPrototypeOf(CookieChangeEvent) !== globalThis.Event) {
        Object.setPrototypeOf(CookieChangeEvent, globalThis.Event);
      }
    } catch (_eCsSync) {}
  });

  // 订阅来自 document.cookie / HTTP Set-Cookie 的 jar 变更以派发 CookieChangeEvent
  var b = _bridge();
  if (b && Array.isArray(b.onChange)) {
    b.onChange.push(function (changed, deleted) {
      _dispatchCookieChange(changed, deleted);
    });
  }
})();
