// part69-file-system-access.js — WICG File System Access API
// Extends FileSystemHandle with permission queries and exposes the three
// window-level file/directory picker entry points + DataTransferItem.
// https://wicg.github.io/file-system-access/

(function () {
  'use strict';
  if (globalThis.__zwFileSystemAccessInternal) return;

  var DOMExceptionCtor = globalThis.DOMException;

  function _setFnMeta(fn, name, length) {
    if (name !== undefined) {
      try { Object.defineProperty(fn, 'name', { value: name, configurable: true }); } catch (_e1) {}
    }
    if (length !== undefined) {
      try { Object.defineProperty(fn, 'length', { value: length, configurable: true }); } catch (_e2) {}
    }
    return fn;
  }
  function _defMethod(obj, name, fn, length) {
    _setFnMeta(fn, name, length);
    Object.defineProperty(obj, name, {
      value: fn, writable: true, enumerable: true, configurable: true
    });
  }
  function _typeErr(msg) { return new (globalThis.TypeError || TypeError)(String(msg)); }
  function _domErr(msg, name) {
    if (typeof DOMExceptionCtor === 'function') return new DOMExceptionCtor(String(msg), String(name));
    var e = new Error(String(msg)); e.name = String(name); return e;
  }
  function _isObject(v) { return v !== null && (typeof v === 'object' || typeof v === 'function'); }

  var _WELL_KNOWN = {
    desktop: true, documents: true, downloads: true, music: true, pictures: true, videos: true
  };
  var _ID_RE = /^[A-Za-z0-9_-]*$/;
  var _TOKEN_RE = /^[!#$%&'*+\-.^_`|~0-9A-Za-z]+$/;
  var _EXT_RE = /^\.[A-Za-z0-9+_.-]+$/;
  function _isFileSystemHandle(value) {
    return typeof globalThis.FileSystemHandle === 'function' && value instanceof globalThis.FileSystemHandle;
  }
  function _validateStartIn(value) {
    if (value === undefined) return;
    if (_isFileSystemHandle(value)) return;
    if (value === null) throw _typeErr("Failed to read the 'startIn' property: invalid StartInDirectory.");
    if (typeof value !== 'string' || !Object.prototype.hasOwnProperty.call(_WELL_KNOWN, value)) {
      throw _typeErr("Failed to read the 'startIn' property: invalid StartInDirectory.");
    }
  }
  function _validateId(value) {
    if (value === undefined) return;
    var id = String(value);
    if (id.length > 32 || !_ID_RE.test(id)) {
      throw _typeErr("Failed to read the 'id' property: invalid picker id.");
    }
  }
  function _validateMimeType(mime) {
    if (typeof mime !== 'string') throw _typeErr('MIME type must be a string.');
    var parts = mime.split('/');
    if (parts.length !== 2 || !parts[0] || !parts[1] ||
        !_TOKEN_RE.test(parts[0]) || !_TOKEN_RE.test(parts[1])) {
      throw _typeErr("Invalid MIME type '" + mime + "'.");
    }
  }
  function _validateExtension(ext) {
    if (typeof ext !== 'string') throw _typeErr('File extension must be a string.');
    if (ext.length < 2 || ext.length > 16 || !_EXT_RE.test(ext) || ext.charAt(ext.length - 1) === '.') {
      throw _typeErr("Invalid file extension '" + ext + "'.");
    }
  }
  function _validateAccept(accept) {
    if (!_isObject(accept)) throw _typeErr("Failed to read the 'accept' property: not a record.");
    var keys = Object.keys(accept);
    for (var i = 0; i < keys.length; i++) {
      var mime = keys[i];
      _validateMimeType(mime);
      var exts = accept[mime];
      if (typeof exts === 'string') {
        _validateExtension(exts);
      } else if (_isObject(exts) && typeof exts.length === 'number') {
        for (var j = 0; j < exts.length; j++) _validateExtension(exts[j]);
      } else {
        throw _typeErr("Failed to read the accept value: invalid extension list.");
      }
    }
  }
  function _validateFilePickerOptions(options, isOpen) {
    var o = options === undefined || options === null ? {} : options;
    if (!_isObject(o)) throw _typeErr('Picker options must be a dictionary.');
    _validateId(o.id);
    _validateStartIn(o.startIn);
    if (o.types !== undefined && o.types !== null) {
      var types = o.types;
      if (!_isObject(types) || typeof types.length !== 'number') {
        throw _typeErr("Failed to read the 'types' property: not a sequence.");
      }
      for (var i = 0; i < types.length; i++) {
        var t = types[i];
        if (!_isObject(t)) throw _typeErr('FilePickerAcceptType must be a dictionary.');
        if (t.accept === undefined) {
          throw _typeErr("Failed to read the 'accept' property: required member is undefined.");
        }
        _validateAccept(t.accept);
      }
    }
    if (isOpen && o.multiple !== undefined) Boolean(o.multiple);
    var excludeAll = o.excludeAcceptAllOption === undefined ? false : Boolean(o.excludeAcceptAllOption);
    if (excludeAll) {
      var count = o.types === undefined || o.types === null ? 0 : o.types.length;
      if (count === 0) {
        throw _typeErr('excludeAcceptAllOption requires at least one accepted type.');
      }
    }
  }
  function _validateDirectoryPickerOptions(options) {
    var o = options === undefined || options === null ? {} : options;
    if (!_isObject(o)) throw _typeErr('Picker options must be a dictionary.');
    _validateId(o.id);
    _validateStartIn(o.startIn);
    if (o.mode !== undefined) {
      var mode = String(o.mode);
      if (mode !== 'read' && mode !== 'readwrite') {
        throw _typeErr("Invalid FileSystemPermissionMode '" + mode + "'.");
      }
    }
  }

  function _rejectWith(fn) {
    try {
      fn();
    } catch (e) {
      return Promise.reject(e);
    }
    return Promise.reject(_domErr('The request requires a user gesture or permission.', 'SecurityError'));
  }

  function showOpenFilePicker(options) {
    return _rejectWith(function () { _validateFilePickerOptions(options, true); });
  }
  function showSaveFilePicker(options) {
    return _rejectWith(function () { _validateFilePickerOptions(options, false); });
  }
  function showDirectoryPicker(options) {
    return _rejectWith(function () { _validateDirectoryPickerOptions(options); });
  }
  _setFnMeta(showOpenFilePicker, 'showOpenFilePicker', 0);
  _setFnMeta(showSaveFilePicker, 'showSaveFilePicker', 0);
  _setFnMeta(showDirectoryPicker, 'showDirectoryPicker', 0);

  if (globalThis.isSecureContext === true) {
    _defMethod(globalThis, 'showOpenFilePicker', showOpenFilePicker, 0);
    _defMethod(globalThis, 'showSaveFilePicker', showSaveFilePicker, 0);
    _defMethod(globalThis, 'showDirectoryPicker', showDirectoryPicker, 0);
  }

  // ===== FileSystemHandle permission extensions =====
  var fshProto = typeof globalThis.FileSystemHandle === 'function'
    ? globalThis.FileSystemHandle.prototype : null;
  function _parsePermissionDescriptor(value) {
    if (value === undefined || value === null) return 'read';
    if (!_isObject(value)) throw _typeErr('FileSystemHandlePermissionDescriptor must be a dictionary.');
    if (value.mode === undefined) return 'read';
    var mode = String(value.mode);
    if (mode !== 'read' && mode !== 'readwrite') throw _typeErr("Invalid FileSystemPermissionMode '" + mode + "'.");
    return mode;
  }
  if (fshProto && globalThis.isSecureContext === true) {
    if (!Object.prototype.hasOwnProperty.call(fshProto, 'queryPermission')) {
      _defMethod(fshProto, 'queryPermission', function queryPermission(descriptor) {
        if (!(this instanceof globalThis.FileSystemHandle)) return Promise.reject(_typeErr('Illegal invocation'));
        try {
          _parsePermissionDescriptor(descriptor);
        } catch (e) {
          return Promise.reject(e);
        }
        return Promise.resolve('granted');
      }, 0);
    }
    if (!Object.prototype.hasOwnProperty.call(fshProto, 'requestPermission')) {
      _defMethod(fshProto, 'requestPermission', function requestPermission(descriptor) {
        if (!(this instanceof globalThis.FileSystemHandle)) return Promise.reject(_typeErr('Illegal invocation'));
        try {
          _parsePermissionDescriptor(descriptor);
        } catch (e) {
          return Promise.reject(e);
        }
        return Promise.resolve('granted');
      }, 0);
    }
  }

  // ===== DataTransferItem.getAsFileSystemHandle =====
  var dtiProto = typeof globalThis.DataTransferItem === 'function'
    ? globalThis.DataTransferItem.prototype : null;
  if (dtiProto && !Object.prototype.hasOwnProperty.call(dtiProto, 'getAsFileSystemHandle')) {
    _defMethod(dtiProto, 'getAsFileSystemHandle', function getAsFileSystemHandle() {
      if (!(this instanceof globalThis.DataTransferItem)) return Promise.reject(_typeErr('Illegal invocation'));
      return Promise.resolve(null);
    }, 0);
  }

  function _attachWorkerContext(wctx) {
    if (!wctx) return;
    if (wctx.FileSystemHandle === undefined && globalThis.FileSystemHandle !== undefined) {
      Object.defineProperty(wctx, 'FileSystemHandle', {
        value: globalThis.FileSystemHandle, writable: true, enumerable: false, configurable: true
      });
    }
  }

  globalThis.__zwFileSystemAccessInternal = {
    attachWorkerContext: _attachWorkerContext,
    showOpenFilePicker: showOpenFilePicker,
    showSaveFilePicker: showSaveFilePicker,
    showDirectoryPicker: showDirectoryPicker
  };
})();
