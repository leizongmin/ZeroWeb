// ============================================================================
// part27-storage-buckets.js — W3C Storage Buckets API
// https://wicg.github.io/storage-buckets/
// ============================================================================
// [SecureContext, Exposed=(Window,Worker)] StorageBucketManager / StorageBucket
// + NavigatorStorageBuckets (navigator.storageBuckets).
// 自包含 IIFE（同 part24/part25 先例），挂在 js_dom_bridge 链尾，并在 part05.js
// 镜像到 DedicatedWorker。
(function () {
  if (globalThis.isSecureContext === false) return;
  if (globalThis.StorageBucketManager && globalThis.StorageBucketManager._zwPart27) return;

  var _sbBrand = {};
  var VALID_BUCKET_NAME_RE = /^[a-z0-9][a-z0-9_-]{0,63}$/;
  var VALID_DURABILITIES = { 'strict': true, 'relaxed': true };
  // 默认单桶配额，与 navigator.storage.estimate() 同量级且 > 0
  var DEFAULT_BUCKET_QUOTA = 1073741824; // 1 GiB

  function _makeDomError(message, name) {
    if (typeof globalThis.DOMException === 'function') {
      return new globalThis.DOMException(message, name);
    }
    var err = new Error(message);
    err.name = name;
    return err;
  }

  function _validateBucketName(name) {
    var s = String(name);
    if (!VALID_BUCKET_NAME_RE.test(s)) {
      throw new TypeError("Invalid storage bucket name '" + s + "'.");
    }
    return s;
  }

  // 每桶独立轻量 CacheStorage（按 Cache API 最小语义实现并精确计入 record.usage，
  // 满足 storage_bucket_object.tentative.https.any.js estimate() 用量增长断言）。
  function _createBucketCacheStorage(record) {
    var cachesMap = Object.create(null);

    function _reqKey(req) {
      if (typeof req === 'string') return req;
      if (req && typeof req === 'object' && typeof req.url === 'string') return req.url;
      return String(req);
    }

    function _estimateResponseBytes(resp) {
      if (!resp) return 64;
      try {
        if (typeof resp._zwBodyText === 'string') return Math.max(1, resp._zwBodyText.length);
        if (resp._zwBodyBytes && typeof resp._zwBodyBytes.byteLength === 'number') {
          return Math.max(1, resp._zwBodyBytes.byteLength);
        }
      } catch (_e) {}
      return 64;
    }

    function _makeCache(cacheName) {
      var entries = Object.create(null);
      var cacheObj = {
        match: function match(request) {
          if (record.deleted) return Promise.reject(_makeDomError('Bucket deleted', 'UnknownError'));
          var k = _reqKey(request);
          var hit = entries[k];
          return Promise.resolve(hit ? (typeof hit.resp.clone === 'function' ? hit.resp.clone() : hit.resp) : undefined);
        },
        put: function put(request, response) {
          if (record.deleted) return Promise.reject(_makeDomError('Bucket deleted', 'UnknownError'));
          var k = _reqKey(request);
          var bytes = _estimateResponseBytes(response);
          var prev = entries[k];
          var delta = bytes - (prev ? prev.bytes : 0);
          if (record.usage + delta > record.quota) {
            return Promise.reject(_makeDomError('Storage bucket quota exceeded', 'QuotaExceededError'));
          }
          entries[k] = { resp: response, bytes: bytes };
          record.usage += delta;
          return Promise.resolve(undefined);
        },
        delete: function del(request) {
          if (record.deleted) return Promise.reject(_makeDomError('Bucket deleted', 'UnknownError'));
          var k = _reqKey(request);
          var prev = entries[k];
          if (!prev) return Promise.resolve(false);
          record.usage = Math.max(0, record.usage - prev.bytes);
          delete entries[k];
          return Promise.resolve(true);
        },
        keys: function keys() {
          if (record.deleted) return Promise.reject(_makeDomError('Bucket deleted', 'UnknownError'));
          return Promise.resolve(Object.keys(entries).map(function (u) {
            return typeof globalThis.Request === 'function' ? new globalThis.Request(u) : { url: u };
          }));
        },
        add: function add(request) {
          return cacheObj.put(request, typeof globalThis.Response === 'function' ? new globalThis.Response('') : {});
        },
        addAll: function addAll(requests) {
          var list = Array.from(requests || []);
          return Promise.all(list.map(function (r) { return cacheObj.add(r); })).then(function () { return undefined; });
        }
      };
      if (typeof globalThis.Cache === 'function' && globalThis.Cache.prototype) {
        try { Object.setPrototypeOf(cacheObj, globalThis.Cache.prototype); } catch (_eC) {}
      }
      return cacheObj;
    }

    var cs = {
      open: function open(cacheName) {
        if (record.deleted) return Promise.reject(_makeDomError('Bucket deleted', 'UnknownError'));
        var k = String(cacheName);
        if (!cachesMap[k]) cachesMap[k] = _makeCache(k);
        return Promise.resolve(cachesMap[k]);
      },
      has: function has(cacheName) {
        if (record.deleted) return Promise.reject(_makeDomError('Bucket deleted', 'UnknownError'));
        return Promise.resolve(Object.prototype.hasOwnProperty.call(cachesMap, String(cacheName)));
      },
      delete: function del(cacheName) {
        if (record.deleted) return Promise.reject(_makeDomError('Bucket deleted', 'UnknownError'));
        var k = String(cacheName);
        if (!Object.prototype.hasOwnProperty.call(cachesMap, k)) return Promise.resolve(false);
        delete cachesMap[k];
        return Promise.resolve(true);
      },
      keys: function keys() {
        if (record.deleted) return Promise.reject(_makeDomError('Bucket deleted', 'UnknownError'));
        return Promise.resolve(Object.keys(cachesMap));
      },
      match: function match(request) {
        if (record.deleted) return Promise.reject(_makeDomError('Bucket deleted', 'UnknownError'));
        var names = Object.keys(cachesMap);
        for (var i = 0; i < names.length; i++) {
          var c = cachesMap[names[i]];
          return c.match(request);
        }
        return Promise.resolve(undefined);
      }
    };
    if (typeof globalThis.CacheStorage === 'function' && globalThis.CacheStorage.prototype) {
      try { Object.setPrototypeOf(cs, globalThis.CacheStorage.prototype); } catch (_eCs) {}
    }
    return cs;
  }

  // 共享同源桶表（同一 realm 内多句柄与 worker 共享）
  var _bucketStore = Object.create(null);

  function _isExpired(rec) {
    return rec.expires !== null && Date.now() >= rec.expires;
  }

  function _pruneExpired() {
    var names = Object.keys(_bucketStore);
    for (var i = 0; i < names.length; i++) {
      var rec = _bucketStore[names[i]];
      if (rec && _isExpired(rec)) {
        rec.deleted = true;
        delete _bucketStore[names[i]];
      }
    }
  }

  // --------------------------------------------------------------------------
  // StorageBucket
  // --------------------------------------------------------------------------
  function StorageBucket(brand, record) {
    if (brand !== _sbBrand) {
      throw new TypeError('Illegal constructor');
    }
    Object.defineProperty(this, '_zwBucketRec', {
      value: record, writable: false, enumerable: false, configurable: false
    });
  }
  Object.defineProperty(StorageBucket, 'length', { value: 0, configurable: true });
  Object.defineProperty(StorageBucket, 'prototype', {
    value: StorageBucket.prototype, writable: false, enumerable: false, configurable: false
  });
  Object.defineProperty(StorageBucket.prototype, 'constructor', {
    value: StorageBucket, writable: true, enumerable: false, configurable: true
  });

  function _checkLiveBucket(inst) {
    if (!inst || !inst._zwBucketRec) throw new TypeError('Illegal invocation');
    var rec = inst._zwBucketRec;
    if (rec.deleted || _isExpired(rec)) {
      rec.deleted = true;
      throw _makeDomError('Storage bucket has been deleted or expired.', 'UnknownError');
    }
    return rec;
  }

  var _sbNameGet = function () {
    if (!this || !this._zwBucketRec) throw new TypeError('Illegal invocation');
    return this._zwBucketRec.name;
  };
  Object.defineProperty(_sbNameGet, 'name', { value: 'get name', configurable: true });
  Object.defineProperty(StorageBucket.prototype, 'name', {
    get: _sbNameGet, enumerable: true, configurable: true
  });

  var _sbPersist = function persist() {
    try {
      var rec = _checkLiveBucket(this);
      rec.persisted = true;
      return Promise.resolve(true);
    } catch (e) {
      return Promise.reject(e);
    }
  };
  Object.defineProperty(_sbPersist, 'length', { value: 0, configurable: true });
  Object.defineProperty(StorageBucket.prototype, 'persist', {
    value: _sbPersist, writable: true, enumerable: true, configurable: true
  });

  var _sbPersisted = function persisted() {
    try {
      var rec = _checkLiveBucket(this);
      return Promise.resolve(rec.persisted);
    } catch (e) {
      return Promise.reject(e);
    }
  };
  Object.defineProperty(_sbPersisted, 'length', { value: 0, configurable: true });
  Object.defineProperty(StorageBucket.prototype, 'persisted', {
    value: _sbPersisted, writable: true, enumerable: true, configurable: true
  });

  var _sbEstimate = function estimate() {
    try {
      var rec = _checkLiveBucket(this);
      return Promise.resolve({ quota: rec.quota, usage: rec.usage });
    } catch (e) {
      return Promise.reject(e);
    }
  };
  Object.defineProperty(_sbEstimate, 'length', { value: 0, configurable: true });
  Object.defineProperty(StorageBucket.prototype, 'estimate', {
    value: _sbEstimate, writable: true, enumerable: true, configurable: true
  });

  var _sbDurability = function durability() {
    try {
      var rec = _checkLiveBucket(this);
      return Promise.resolve(rec.durability);
    } catch (e) {
      return Promise.reject(e);
    }
  };
  Object.defineProperty(_sbDurability, 'length', { value: 0, configurable: true });
  Object.defineProperty(StorageBucket.prototype, 'durability', {
    value: _sbDurability, writable: true, enumerable: true, configurable: true
  });

  var _sbSetExpires = function setExpires(expires) {
    try {
      var rec = _checkLiveBucket(this);
      if (arguments.length < 1) {
        return Promise.reject(new TypeError("Failed to execute 'setExpires' on 'StorageBucket': 1 argument required."));
      }
      var ts = Number(expires);
      if (!isFinite(ts)) {
        return Promise.reject(new TypeError('Invalid expires timestamp.'));
      }
      rec.expires = Math.trunc(ts);
      return Promise.resolve(undefined);
    } catch (e) {
      return Promise.reject(e);
    }
  };
  Object.defineProperty(_sbSetExpires, 'length', { value: 1, configurable: true });
  Object.defineProperty(StorageBucket.prototype, 'setExpires', {
    value: _sbSetExpires, writable: true, enumerable: true, configurable: true
  });

  var _sbExpires = function expires() {
    try {
      var rec = _checkLiveBucket(this);
      return Promise.resolve(rec.expires);
    } catch (e) {
      return Promise.reject(e);
    }
  };
  Object.defineProperty(_sbExpires, 'length', { value: 0, configurable: true });
  Object.defineProperty(StorageBucket.prototype, 'expires', {
    value: _sbExpires, writable: true, enumerable: true, configurable: true
  });

  var _sbIdbGet = function () {
    if (!this || !this._zwBucketRec) throw new TypeError('Illegal invocation');
    return this._zwBucketRec.indexedDB;
  };
  Object.defineProperty(_sbIdbGet, 'name', { value: 'get indexedDB', configurable: true });
  Object.defineProperty(StorageBucket.prototype, 'indexedDB', {
    get: _sbIdbGet, enumerable: true, configurable: true
  });

  var _sbCachesGet = function () {
    if (!this || !this._zwBucketRec) throw new TypeError('Illegal invocation');
    return this._zwBucketRec.caches;
  };
  Object.defineProperty(_sbCachesGet, 'name', { value: 'get caches', configurable: true });
  Object.defineProperty(StorageBucket.prototype, 'caches', {
    get: _sbCachesGet, enumerable: true, configurable: true
  });

  var _sbGetDir = function getDirectory() {
    try {
      var rec = _checkLiveBucket(this);
      if (rec.dirPromise) return rec.dirPromise;
      if (globalThis.navigator && globalThis.navigator.storage &&
          typeof globalThis.navigator.storage.getDirectory === 'function') {
        rec.dirPromise = globalThis.navigator.storage.getDirectory().then(function (root) {
          if (root && typeof root.getDirectoryHandle === 'function') {
            return root.getDirectoryHandle('__zw_bucket_' + rec.name, { create: true });
          }
          return root;
        });
        return rec.dirPromise;
      }
      return Promise.reject(_makeDomError('OPFS unavailable', 'NotSupportedError'));
    } catch (e) {
      return Promise.reject(e);
    }
  };
  Object.defineProperty(_sbGetDir, 'length', { value: 0, configurable: true });
  Object.defineProperty(StorageBucket.prototype, 'getDirectory', {
    value: _sbGetDir, writable: true, enumerable: true, configurable: true
  });

  Object.defineProperty(StorageBucket.prototype, Symbol.toStringTag, {
    value: 'StorageBucket', writable: false, enumerable: false, configurable: true
  });

  // --------------------------------------------------------------------------
  // StorageBucketManager
  // --------------------------------------------------------------------------
  function StorageBucketManager(brand) {
    if (brand !== _sbBrand) {
      throw new TypeError('Illegal constructor');
    }
  }
  Object.defineProperty(StorageBucketManager, 'length', { value: 0, configurable: true });
  Object.defineProperty(StorageBucketManager, 'prototype', {
    value: StorageBucketManager.prototype, writable: false, enumerable: false, configurable: false
  });
  Object.defineProperty(StorageBucketManager.prototype, 'constructor', {
    value: StorageBucketManager, writable: true, enumerable: false, configurable: true
  });

  var _sbmOpen = function open(name, options) {
    try {
      if (!(this instanceof StorageBucketManager)) {
        return Promise.reject(new TypeError('Illegal invocation'));
      }
      if (arguments.length < 1) {
        return Promise.reject(new TypeError("Failed to execute 'open' on 'StorageBucketManager': 1 argument required."));
      }
      var validName = _validateBucketName(name);
      var opts = options === undefined || options === null ? {} : options;
      if (typeof opts !== 'object') {
        return Promise.reject(new TypeError("Invalid StorageBucketOptions."));
      }
      var durability = opts.durability === undefined ? 'relaxed' : String(opts.durability);
      if (!VALID_DURABILITIES[durability]) {
        return Promise.reject(new TypeError("Invalid durability '" + durability + "'."));
      }
      var quota = DEFAULT_BUCKET_QUOTA;
      if (opts.quota !== undefined && opts.quota !== null) {
        var q = Number(opts.quota);
        if (!isFinite(q) || q < 1 || q > Number.MAX_SAFE_INTEGER) {
          return Promise.reject(new TypeError("Invalid bucket quota: must be between 1 and Number.MAX_SAFE_INTEGER."));
        }
        quota = Math.floor(q);
      }
      var expires = null;
      if (opts.expires !== undefined && opts.expires !== null) {
        var ex = Number(opts.expires);
        if (!isFinite(ex)) {
          return Promise.reject(new TypeError('Invalid expires timestamp.'));
        }
        expires = Math.trunc(ex);
      }
      var persisted = Boolean(opts.persisted);

      _pruneExpired();
      var existing = _bucketStore[validName];
      if (existing && !existing.deleted) {
        return Promise.resolve(new StorageBucket(_sbBrand, existing));
      }

      var rec = {
        name: validName,
        durability: durability,
        quota: quota,
        usage: 0,
        expires: expires,
        persisted: persisted,
        deleted: false,
        indexedDB: globalThis.indexedDB || null,
        caches: null,
        dirPromise: null
      };
      rec.caches = _createBucketCacheStorage(rec);
      _bucketStore[validName] = rec;
      return Promise.resolve(new StorageBucket(_sbBrand, rec));
    } catch (e) {
      return Promise.reject(e);
    }
  };
  Object.defineProperty(_sbmOpen, 'length', { value: 1, configurable: true });
  Object.defineProperty(StorageBucketManager.prototype, 'open', {
    value: _sbmOpen, writable: true, enumerable: true, configurable: true
  });

  var _sbmKeys = function keys() {
    try {
      if (!(this instanceof StorageBucketManager)) {
        return Promise.reject(new TypeError('Illegal invocation'));
      }
      _pruneExpired();
      return Promise.resolve(Object.keys(_bucketStore).sort());
    } catch (e) {
      return Promise.reject(e);
    }
  };
  Object.defineProperty(_sbmKeys, 'length', { value: 0, configurable: true });
  Object.defineProperty(StorageBucketManager.prototype, 'keys', {
    value: _sbmKeys, writable: true, enumerable: true, configurable: true
  });

  var _sbmDelete = function del(name) {
    try {
      if (!(this instanceof StorageBucketManager)) {
        return Promise.reject(new TypeError('Illegal invocation'));
      }
      if (arguments.length < 1) {
        return Promise.reject(new TypeError("Failed to execute 'delete' on 'StorageBucketManager': 1 argument required."));
      }
      var validName = _validateBucketName(name);
      var existing = _bucketStore[validName];
      if (existing) {
        existing.deleted = true;
        delete _bucketStore[validName];
      }
      return Promise.resolve(undefined);
    } catch (e) {
      return Promise.reject(e);
    }
  };
  Object.defineProperty(_sbmDelete, 'name', { value: 'delete', configurable: true });
  Object.defineProperty(_sbmDelete, 'length', { value: 1, configurable: true });
  Object.defineProperty(StorageBucketManager.prototype, 'delete', {
    value: _sbmDelete, writable: true, enumerable: true, configurable: true
  });

  Object.defineProperty(StorageBucketManager.prototype, Symbol.toStringTag, {
    value: 'StorageBucketManager', writable: false, enumerable: false, configurable: true
  });

  Object.defineProperty(StorageBucketManager, '_zwPart27', {
    value: true, writable: false, enumerable: false, configurable: false
  });
  Object.defineProperty(globalThis, 'StorageBucketManager', {
    value: StorageBucketManager, writable: true, enumerable: false, configurable: true
  });
  Object.defineProperty(globalThis, 'StorageBucket', {
    value: StorageBucket, writable: true, enumerable: false, configurable: true
  });

  Object.defineProperty(globalThis, '__zwCreateStorageBucketManager', {
    value: function () { return new StorageBucketManager(_sbBrand); },
    writable: false, enumerable: false, configurable: false
  });

  var _windowSbm = new StorageBucketManager(_sbBrand);
  if (globalThis.navigator && Object.prototype.hasOwnProperty.call(globalThis.navigator, 'storageBuckets')) {
    try { delete globalThis.navigator.storageBuckets; } catch (_eDelSb) {}
  }
  if (typeof globalThis.Navigator === 'function' && globalThis.Navigator.prototype) {
    var _sbmGet = function () {
      if (!(this instanceof globalThis.Navigator)) throw new TypeError('Illegal invocation');
      return _windowSbm;
    };
    Object.defineProperty(_sbmGet, 'name', { value: 'get storageBuckets', configurable: true });
    Object.defineProperty(globalThis.Navigator.prototype, 'storageBuckets', {
      get: _sbmGet, enumerable: true, configurable: true
    });
  } else if (globalThis.navigator && typeof globalThis.navigator === 'object') {
    Object.defineProperty(globalThis.navigator, 'storageBuckets', {
      get: function () { return _windowSbm; }, enumerable: true, configurable: true
    });
  }
})();
