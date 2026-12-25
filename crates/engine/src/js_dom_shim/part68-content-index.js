// part68-content-index.js — W3C/WICG Content Index API
// Exposes ContentIndex and ServiceWorkerRegistration.index.
// https://wicg.github.io/content-index/spec/

(function () {
  'use strict';
  if (globalThis.__zwContentIndexInternal) return;
  if (typeof globalThis.ContentIndex === 'function' &&
      globalThis.ContentIndex.prototype &&
      typeof globalThis.ContentIndex.prototype.add === 'function') {
    return;
  }

  var _brand = {};
  var _CATEGORIES = { '': true, homepage: true, article: true, video: true, audio: true };
  var _base = '';

  function _setFnMeta(fn, name, length) {
    if (name !== undefined) {
      try { Object.defineProperty(fn, 'name', { value: name, configurable: true }); } catch (_e1) {}
    }
    if (length !== undefined) {
      try { Object.defineProperty(fn, 'length', { value: length, configurable: true }); } catch (_e2) {}
    }
    return fn;
  }
  function _defMethod(proto, name, fn, length) {
    _setFnMeta(fn, name, length);
    Object.defineProperty(proto, name, {
      value: fn, writable: true, enumerable: true, configurable: true
    });
  }
  function _defGetter(proto, name, fn) {
    _setFnMeta(fn, 'get ' + name, 0);
    Object.defineProperty(proto, name, { get: fn, enumerable: true, configurable: true });
  }
  function _sealInterface(ctor, name) {
    Object.defineProperty(ctor, 'prototype', {
      value: ctor.prototype, writable: false, enumerable: false, configurable: false
    });
    try { Object.defineProperty(ctor, 'name', { value: name, configurable: true }); } catch (_e3) {}
    if (typeof Symbol === 'function' && Symbol.toStringTag) {
      Object.defineProperty(ctor.prototype, Symbol.toStringTag, {
        value: name, writable: false, enumerable: false, configurable: true
      });
    }
  }
  function _expose(name, value) {
    try {
      Object.defineProperty(globalThis, name, {
        value: value, writable: true, enumerable: false, configurable: true
      });
    } catch (_e) { globalThis[name] = value; }
  }
  function _typeErr(msg) { return new (globalThis.TypeError || TypeError)(String(msg)); }
  function _docBase() {
    try {
      if (globalThis.location && globalThis.location.href) return String(globalThis.location.href);
    } catch (_e) {}
    return _base || 'https://localhost/';
  }
  function _isObject(v) { return v !== null && (typeof v === 'object' || typeof v === 'function'); }
  function _resolveUrl(raw, base) {
    if (typeof globalThis.URL !== 'function') return null;
    try { return new globalThis.URL(String(raw), base); } catch (_e) { return null; }
  }
  function _cloneIcons(icons) {
    var out = [];
    for (var i = 0; i < icons.length; i++) {
      var icon = { src: String(icons[i].src) };
      if (icons[i].sizes !== undefined) icon.sizes = String(icons[i].sizes);
      if (icons[i].type !== undefined) icon.type = String(icons[i].type);
      out.push(icon);
    }
    return out;
  }
  function _cloneDescription(d) {
    return {
      id: d.id,
      title: d.title,
      description: d.description,
      category: d.category,
      icons: _cloneIcons(d.icons),
      url: d.url
    };
  }
  function _convertDescription(desc, scopeUrl) {
    if (!_isObject(desc)) throw _typeErr("Failed to execute 'add' on 'ContentIndex': description is not a dictionary.");
    var id = desc.id;
    if (id === undefined) throw _typeErr("Failed to execute 'add' on 'ContentIndex': required member id is undefined.");
    var title = desc.title;
    if (title === undefined) throw _typeErr("Failed to execute 'add' on 'ContentIndex': required member title is undefined.");
    var description = desc.description;
    if (description === undefined) throw _typeErr("Failed to execute 'add' on 'ContentIndex': required member description is undefined.");
    var url = desc.url;
    if (url === undefined) throw _typeErr("Failed to execute 'add' on 'ContentIndex': required member url is undefined.");
    id = String(id);
    title = String(title);
    description = String(description);
    url = String(url);
    var category = desc.category === undefined ? '' : String(desc.category);
    if (!Object.prototype.hasOwnProperty.call(_CATEGORIES, category)) {
      throw _typeErr("Failed to execute 'add' on 'ContentIndex': invalid ContentCategory '" + category + "'.");
    }
    var base = _docBase();
    var resolved = _resolveUrl(url, base);
    if (!resolved) throw _typeErr("Failed to execute 'add' on 'ContentIndex': invalid url.");
    var pageOrigin = '';
    try { pageOrigin = new globalThis.URL(base).origin; } catch (_eBase) {}
    var scopeResolved = _resolveUrl(scopeUrl || './', base);
    if (pageOrigin && resolved.origin !== pageOrigin) {
      throw _typeErr("Failed to execute 'add' on 'ContentIndex': url is not same origin.");
    }
    if (scopeResolved &&
        (resolved.origin !== scopeResolved.origin ||
         resolved.pathname.indexOf(scopeResolved.pathname) !== 0)) {
      throw _typeErr("Failed to execute 'add' on 'ContentIndex': url is outside registration scope.");
    }
    var rawIcons = desc.icons;
    var icons = [];
    if (rawIcons !== undefined && rawIcons !== null) {
      if (!_isObject(rawIcons) || typeof rawIcons.length !== 'number') {
        throw _typeErr("Failed to execute 'add' on 'ContentIndex': icons is not a sequence.");
      }
      for (var i = 0; i < rawIcons.length; i++) {
        var item = rawIcons[i];
        if (!_isObject(item)) throw _typeErr("Failed to execute 'add' on 'ContentIndex': invalid ImageResource.");
        if (item.src === undefined) throw _typeErr("Failed to execute 'add' on 'ContentIndex': ImageResource.src is required.");
        var iconSrc = String(item.src);
        var resolvedIcon = _resolveUrl(iconSrc, base);
        if (!resolvedIcon) throw _typeErr("Failed to execute 'add' on 'ContentIndex': invalid icon url.");
        if (pageOrigin && resolvedIcon.origin !== pageOrigin) {
          throw _typeErr("Failed to execute 'add' on 'ContentIndex': icon url is not same origin.");
        }
        var icon = { src: iconSrc };
        if (item.sizes !== undefined) icon.sizes = String(item.sizes);
        if (item.type !== undefined) icon.type = String(item.type);
        icons.push(icon);
      }
    }
    return {
      id: id, title: title, description: description, category: category,
      icons: icons, url: url
    };
  }

  function ContentIndex(token) {
    if (token !== _brand || !(this instanceof ContentIndex)) {
      throw _typeErr("Failed to construct 'ContentIndex': Illegal constructor.");
    }
    Object.defineProperty(this, '_zwContentIndexState', {
      value: { items: [], scopeUrl: arguments.length > 1 ? String(arguments[1]) : '' },
      writable: false, enumerable: false, configurable: false
    });
  }
  _setFnMeta(ContentIndex, 'ContentIndex', 0);
  _sealInterface(ContentIndex, 'ContentIndex');

  function _contentIndexCheck(value) {
    if (!value || !value._zwContentIndexState) throw _typeErr('Illegal invocation');
    return value._zwContentIndexState;
  }

  _defMethod(ContentIndex.prototype, 'add', function add(description) {
    var state;
    try {
      state = _contentIndexCheck(this);
      if (arguments.length < 1) throw _typeErr("Failed to execute 'add' on 'ContentIndex': 1 argument required, but only 0 present.");
    } catch (e) { return Promise.reject(e); }
    var converted;
    try {
      converted = _convertDescription(description, state.scopeUrl);
    } catch (e2) { return Promise.reject(e2); }
    for (var i = 0; i < state.items.length; i++) {
      if (state.items[i].id === converted.id) {
        state.items[i] = converted;
        return Promise.resolve(undefined);
      }
    }
    state.items.push(converted);
    return Promise.resolve(undefined);
  }, 1);

  _defMethod(ContentIndex.prototype, 'delete', function deleteItem(id) {
    var state;
    try {
      state = _contentIndexCheck(this);
      if (arguments.length < 1) throw _typeErr("Failed to execute 'delete' on 'ContentIndex': 1 argument required, but only 0 present.");
    } catch (e) { return Promise.reject(e); }
    var key = String(id);
    for (var i = state.items.length - 1; i >= 0; i--) {
      if (state.items[i].id === key) state.items.splice(i, 1);
    }
    return Promise.resolve(undefined);
  }, 1);

  _defMethod(ContentIndex.prototype, 'getAll', function getAll() {
    var state;
    try { state = _contentIndexCheck(this); } catch (e) { return Promise.reject(e); }
    var out = [];
    for (var i = 0; i < state.items.length; i++) out.push(_cloneDescription(state.items[i]));
    return Promise.resolve(out);
  }, 0);

  function _makeContentIndex(scopeUrl) {
    return new ContentIndex(_brand, scopeUrl || '');
  }

  _expose('ContentIndex', ContentIndex);

  // ServiceWorkerRegistration.index [SameObject] readonly ContentIndex
  (function () {
    var regProto = globalThis.ServiceWorkerRegistration && globalThis.ServiceWorkerRegistration.prototype;
    if (!regProto) return;
    _defGetter(regProto, 'index', function () {
      if (!this || !(this instanceof globalThis.ServiceWorkerRegistration)) {
        throw _typeErr('Illegal invocation');
      }
      if (!this._zwContentIndex) {
        var scope = '';
        try { scope = String(this.scope || this._scope || ''); } catch (_eScope) {}
        Object.defineProperty(this, '_zwContentIndex', {
          value: _makeContentIndex(scope), writable: false, enumerable: false, configurable: false
        });
      }
      return this._zwContentIndex;
    });
  })();

  function _attachWorkerContext(wctx) {
    if (!wctx) return;
    var names = ['ContentIndex'];
    for (var i = 0; i < names.length; i++) {
      var nm = names[i];
      if (wctx[nm] === undefined && globalThis[nm] !== undefined) {
        Object.defineProperty(wctx, nm, {
          value: globalThis[nm], writable: true, enumerable: false, configurable: true
        });
      }
    }
  }

  globalThis.__zwContentIndexInternal = {
    attachWorkerContext: _attachWorkerContext
  };
  try {
    if (globalThis.location && globalThis.location.href) _base = String(globalThis.location.href);
  } catch (_eBase) {}
})();
