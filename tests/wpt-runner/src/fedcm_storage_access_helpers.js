// Minimal storage-access-api helpers shim for FedCM WPT storage access tests.
(function () {
  'use strict';
  globalThis.__zwSaGranted = false;
  globalThis.__zwSaPolicy = '';
  globalThis.MaybeSetStorageAccess = function () {
    globalThis.__zwSaGranted = false;
    return Promise.resolve();
  };
  globalThis.CreateFrame = function (url, _flag, _unused, policy) {
    globalThis.__zwSaPolicy = String(policy || '');
    globalThis.__zwSaGranted = false;
    setTimeout(function () {
      try {
        var ev = new MessageEvent('message', { data: 'loaded' });
        globalThis.dispatchEvent(ev);
      } catch (_eMsg) {
        try { if (typeof globalThis.onmessage === 'function') globalThis.onmessage({ data: 'loaded' }); } catch (_eMsg2) {}
      }
    }, 0);
    return Promise.resolve({});
  };
  globalThis.FrameHasStorageAccess = function () {
    return Promise.resolve(globalThis.__zwSaGranted === true);
  };
  globalThis.RequestStorageAccessInFrame = function () {
    if (globalThis.__zwSaPrevented === true) return Promise.resolve(false);
    if (String(globalThis.__zwSaPolicy || '').indexOf('identity-credentials-get') < 0) {
      return Promise.resolve(false);
    }
    globalThis.__zwSaGranted = true;
    return Promise.resolve(true);
  };
  globalThis.GetPermissionInFrame = function () {
    return Promise.resolve('prompt');
  };
})();
