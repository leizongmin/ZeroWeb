// ============================================================================
// part25-media-capabilities.js — W3C Media Capabilities API
// https://w3c.github.io/media-capabilities/
// ============================================================================
// [Exposed=(Window,Worker)] MediaCapabilities + Navigator/WorkerNavigator.mediaCapabilities.
// 自包含 IIFE（同 part23/part24 先例），挂在 js_dom_bridge 链尾，并在 part05.js
// 镜像到 DedicatedWorker。
(function () {
  if (typeof globalThis.MediaCapabilities === 'function') return;

  var _mcBrand = {};

  var VALID_DECODING_TYPES = { 'file': true, 'media-source': true, 'webrtc': true };
  var VALID_ENCODING_TYPES = { 'record': true, 'webrtc': true };
  var VALID_HDR_METADATA = { 'smpteSt2086': true, 'smpteSt2094-10': true, 'smpteSt2094-40': true };
  var VALID_COLOR_GAMUT = { 'srgb': true, 'p3': true, 'rec2020': true };
  var VALID_TRANSFER_FN = { 'srgb': true, 'pq': true, 'hlg': true };

  // 容器本身隐含单一 codec、无需 codecs 参数的 MIME 类型
  var SINGLE_CODEC_AUDIO = {
    'audio/mp3': true, 'audio/mpeg': true, 'audio/flac': true,
    'audio/aac': true, 'audio/wav': true, 'audio/x-wav': true,
    'audio/wave': true, 'audio/opus': true, 'audio/pcmu': true,
    'audio/pcma': true, 'audio/g722': true
  };
  var SINGLE_CODEC_VIDEO = {
    'video/vp8': true, 'video/vp9': true, 'video/h264': true,
    'video/h265': true, 'video/av1': true
  };

  // WebRTC RTP codec MIME 类型
  var WEBRTC_VIDEO_SUBTYPES = { 'vp8': true, 'vp9': true, 'h264': true, 'h265': true, 'av1': true };
  var WEBRTC_AUDIO_SUBTYPES = { 'opus': true, 'pcmu': true, 'pcma': true, 'g722': true, 'isac': true, 'ilbc': true, 'l16': true };
  // 非 WebRTC 容器 subtype（传给 webrtc 时语法合法但 supported=false）
  var CONTAINER_SUBTYPES = { 'webm': true, 'mp4': true, 'ogg': true, 'mpeg': true, 'mp3': true, 'matroska': true, '3gpp': true, 'x-matroska': true };

  // 已知视频 / 音频 codec 前缀判定（用于 application/ogg 方向校验与支持度判断）
  function _classifyCodec(codec) {
    var c = codec.trim().toLowerCase();
    if (!c) return 'unknown';
    if (c === 'vp8' || c === 'vp9' || c.indexOf('vp08') === 0 || c.indexOf('vp09') === 0 ||
        c.indexOf('avc1') === 0 || c.indexOf('avc3') === 0 ||
        c.indexOf('hev1') === 0 || c.indexOf('hvc1') === 0 ||
        c.indexOf('av01') === 0 || c === 'theora' || c === 'h264' || c === 'h265') {
      return 'video';
    }
    if (c === 'opus' || c === 'vorbis' || c === 'flac' || c === 'mp3' ||
        c.indexOf('mp4a') === 0 || c === 'ac-3' || c === 'ec-3' || c === 'alac' ||
        c === 'pcm' || c === 'pcmu' || c === 'pcma' || c === 'g722') {
      return 'audio';
    }
    return 'unknown';
  }

  // RFC 7230 HTTP token 字符集
  var HTTP_TOKEN_RE = /^[!#$%&'*+\-.^_`|~0-9A-Za-z]+$/;

  // 严格 MIME 解析（https://mimesniff.spec.whatwg.org/#valid-mime-type）
  // 拒绝尾随分号（如 'video/webm;'）、非法引号、空参数名等。
  function _parseStrictMimeType(input) {
    if (typeof input !== 'string') return null;
    var s = input.trim();
    if (!s) return null;
    var slash = s.indexOf('/');
    if (slash <= 0) return null;
    var semi = s.indexOf(';');
    var type = s.slice(0, slash).toLowerCase();
    var subtype = (semi === -1 ? s.slice(slash + 1) : s.slice(slash + 1, semi)).trim().toLowerCase();
    if (!HTTP_TOKEN_RE.test(type) || !HTTP_TOKEN_RE.test(subtype)) return null;

    var params = Object.create(null);
    var paramNames = [];
    if (semi !== -1) {
      var rest = s.slice(semi + 1);
      if (rest.trim() === '') return null; // 拒绝 'video/webm;' 或 'audio/mpeg;'
      var idx = 0;
      var len = rest.length;
      while (idx < len) {
        while (idx < len && (rest[idx] === ' ' || rest[idx] === '\t')) idx++;
        if (idx >= len) return null; // 尾随空参数
        var eq = rest.indexOf('=', idx);
        if (eq === -1) return null;
        var name = rest.slice(idx, eq).trim().toLowerCase();
        if (!HTTP_TOKEN_RE.test(name)) return null;
        idx = eq + 1;
        if (idx >= len) return null;
        var val = '';
        if (rest[idx] === '"') {
          idx++;
          var closed = false;
          while (idx < len) {
            var ch = rest[idx++];
            if (ch === '\\') {
              if (idx >= len) return null;
              val += rest[idx++];
            } else if (ch === '"') {
              closed = true;
              break;
            } else {
              val += ch;
            }
          }
          if (!closed) return null;
          while (idx < len && (rest[idx] === ' ' || rest[idx] === '\t')) idx++;
          if (idx < len) {
            if (rest[idx] !== ';') return null;
            idx++;
            if (idx >= len || rest.slice(idx).trim() === '') return null;
          }
        } else {
          var nextSemi = rest.indexOf(';', idx);
          var rawVal = nextSemi === -1 ? rest.slice(idx) : rest.slice(idx, nextSemi);
          val = rawVal.trim();
          if (!val || /[\s"\\]/.test(val)) return null;
          if (nextSemi !== -1) {
            idx = nextSemi + 1;
            if (idx >= len || rest.slice(idx).trim() === '') return null;
          } else {
            idx = len;
          }
        }
        if (Object.prototype.hasOwnProperty.call(params, name)) return null;
        params[name] = val;
        paramNames.push(name);
      }
    }

    return {
      type: type,
      subtype: subtype,
      essence: type + '/' + subtype,
      params: params,
      paramNames: paramNames
    };
  }

  function _validateWebrtcMime(parsed, kind) {
    // WebRTC：允许 audio/* 或 video/*（也拒绝 application/ogg 方向错配）
    if (parsed.essence === 'application/ogg') {
      // application/ogg 不用于 webrtc 音频/视频反向类型
      var c = parsed.params.codecs;
      if (!c) return false;
      var cls = _classifyCodec(c);
      if (cls !== kind) return false;
    } else if (parsed.type !== kind) {
      return false;
    }
    // 对非 WebRTC 容器（如 video/webm; codecs="..."; foo="bar" 或 video/webm; foo="bar"）
    // 仍须按严格容器参数规则校验，避免 WPT 负例漏拒
    if (CONTAINER_SUBTYPES[parsed.subtype]) {
      if (parsed.paramNames.length > 1) return false;
      if (parsed.paramNames.length === 1 && parsed.paramNames[0] !== 'codecs') return false;
      if (parsed.paramNames.length === 1) {
        var codecs = parsed.params.codecs.split(',').map(function (x) { return x.trim(); }).filter(Boolean);
        if (codecs.length !== 1) return false;
      }
    }
    return true;
  }

  function _validateStandardMime(parsed, kind) {
    if (parsed.essence === 'application/ogg') {
      if (parsed.paramNames.length !== 1 || parsed.paramNames[0] !== 'codecs') return false;
      var oggCodecs = parsed.params.codecs.split(',').map(function (x) { return x.trim(); }).filter(Boolean);
      if (oggCodecs.length !== 1) return false;
      return _classifyCodec(oggCodecs[0]) === kind;
    }
    if (parsed.type !== kind) return false;
    if (parsed.paramNames.length > 1) return false;
    if (parsed.paramNames.length === 1) {
      if (parsed.paramNames[0] !== 'codecs') return false;
      var list = parsed.params.codecs.split(',').map(function (x) { return x.trim(); }).filter(Boolean);
      if (list.length !== 1) return false;
      var cls = _classifyCodec(list[0]);
      if (cls !== 'unknown' && cls !== kind) return false;
      return true;
    }
    // 无参数时，仅接受隐含单一 codec 的容器
    return kind === 'audio' ? Boolean(SINGLE_CODEC_AUDIO[parsed.essence]) : Boolean(SINGLE_CODEC_VIDEO[parsed.essence]);
  }

  function _toUnsignedLong(val, label) {
    if (val === undefined) throw new TypeError('Missing required ' + label);
    var n = Number(val);
    if (!isFinite(n) || n < 0 || n > 0xFFFFFFFF) {
      throw new TypeError('Invalid ' + label);
    }
    return n >>> 0;
  }

  function _toUnsignedLongLong(val, label) {
    if (val === undefined) throw new TypeError('Missing required ' + label);
    var n = Number(val);
    if (!isFinite(n) || n < 0) {
      throw new TypeError('Invalid ' + label);
    }
    return Math.trunc(n);
  }

  function _validateVideo(video, modeType, isEncoding) {
    if (!video || typeof video !== 'object') {
      throw new TypeError("Invalid VideoConfiguration.");
    }
    if (video.contentType === undefined) {
      throw new TypeError("VideoConfiguration.contentType is required.");
    }
    var contentType = String(video.contentType);
    var width = _toUnsignedLong(video.width, 'width');
    var height = _toUnsignedLong(video.height, 'height');
    var bitrate = _toUnsignedLongLong(video.bitrate, 'bitrate');
    if (video.framerate === undefined) {
      throw new TypeError("VideoConfiguration.framerate is required.");
    }
    var framerate = Number(video.framerate);
    if (!isFinite(framerate) || framerate <= 0) {
      throw new TypeError("VideoConfiguration.framerate must be a positive finite number.");
    }
    if (width === 0 || height === 0) {
      throw new TypeError("VideoConfiguration width and height must be > 0.");
    }

    var hdrMetadataType;
    if (video.hdrMetadataType !== undefined) {
      hdrMetadataType = String(video.hdrMetadataType);
      if (!VALID_HDR_METADATA[hdrMetadataType]) {
        throw new TypeError("Invalid hdrMetadataType '" + hdrMetadataType + "'.");
      }
    }
    var colorGamut;
    if (video.colorGamut !== undefined) {
      colorGamut = String(video.colorGamut);
      if (!VALID_COLOR_GAMUT[colorGamut]) {
        throw new TypeError("Invalid colorGamut '" + colorGamut + "'.");
      }
    }
    var transferFunction;
    if (video.transferFunction !== undefined) {
      transferFunction = String(video.transferFunction);
      if (!VALID_TRANSFER_FN[transferFunction]) {
        throw new TypeError("Invalid transferFunction '" + transferFunction + "'.");
      }
    }
    var scalabilityMode = video.scalabilityMode !== undefined ? String(video.scalabilityMode) : undefined;

    // https://w3c.github.io/media-capabilities/#valid-video-configuration
    // record 与 webrtc 均禁止 HDR 成员；record 禁止 scalabilityMode
    if (modeType === 'webrtc' || modeType === 'record') {
      if (hdrMetadataType !== undefined || colorGamut !== undefined || transferFunction !== undefined) {
        throw new TypeError("HDR fields are not allowed for type '" + modeType + "'.");
      }
    }
    if (isEncoding && modeType === 'record' && scalabilityMode !== undefined) {
      throw new TypeError("scalabilityMode is not allowed for type 'record'.");
    }

    var parsed = _parseStrictMimeType(contentType);
    if (!parsed) {
      throw new TypeError("Invalid video contentType '" + contentType + "'.");
    }
    var mimeOk = modeType === 'webrtc'
      ? _validateWebrtcMime(parsed, 'video')
      : _validateStandardMime(parsed, 'video');
    if (!mimeOk) {
      throw new TypeError("Unsupported video MIME structure '" + contentType + "'.");
    }

    // 计算支持度
    var supported = false;
    if (modeType === 'webrtc') {
      supported = Boolean(WEBRTC_VIDEO_SUBTYPES[parsed.subtype]);
    } else {
      var codecStr = parsed.params.codecs ? parsed.params.codecs.trim().toLowerCase() : parsed.subtype;
      supported = _classifyCodec(codecStr) === 'video' || Boolean(SINGLE_CODEC_VIDEO[parsed.essence]);
      // VP9 默认 8-bit 4-segment codec string (如 vp09.00.10.08) 隐含 BT.709，与 rec2020/pq 冲突
      if (supported && (colorGamut === 'rec2020' || transferFunction === 'pq' || transferFunction === 'hlg')) {
        if (codecStr.indexOf('vp09.') === 0) {
          var segs = codecStr.split('.');
          if (segs.length < 7) {
            supported = false;
          }
        }
      }
    }

    var normalized = {
      contentType: contentType,
      width: width,
      height: height,
      bitrate: bitrate,
      framerate: framerate
    };
    if (video.hasAlphaChannel !== undefined) normalized.hasAlphaChannel = Boolean(video.hasAlphaChannel);
    if (hdrMetadataType !== undefined) normalized.hdrMetadataType = hdrMetadataType;
    if (colorGamut !== undefined) normalized.colorGamut = colorGamut;
    if (transferFunction !== undefined) normalized.transferFunction = transferFunction;
    if (scalabilityMode !== undefined) normalized.scalabilityMode = scalabilityMode;
    if (video.spatialScalability !== undefined) normalized.spatialScalability = Boolean(video.spatialScalability);

    return { supported: supported, config: normalized };
  }

  function _validateAudio(audio, modeType) {
    if (!audio || typeof audio !== 'object') {
      throw new TypeError("Invalid AudioConfiguration.");
    }
    if (audio.contentType === undefined) {
      throw new TypeError("AudioConfiguration.contentType is required.");
    }
    var contentType = String(audio.contentType);
    var parsed = _parseStrictMimeType(contentType);
    if (!parsed) {
      throw new TypeError("Invalid audio contentType '" + contentType + "'.");
    }
    var mimeOk = modeType === 'webrtc'
      ? _validateWebrtcMime(parsed, 'audio')
      : _validateStandardMime(parsed, 'audio');
    if (!mimeOk) {
      throw new TypeError("Unsupported audio MIME structure '" + contentType + "'.");
    }

    var supported = false;
    if (modeType === 'webrtc') {
      supported = Boolean(WEBRTC_AUDIO_SUBTYPES[parsed.subtype]);
    } else {
      var codecStr = parsed.params.codecs ? parsed.params.codecs.trim().toLowerCase() : parsed.subtype;
      supported = _classifyCodec(codecStr) === 'audio' || Boolean(SINGLE_CODEC_AUDIO[parsed.essence]);
    }

    var normalized = { contentType: contentType };
    if (audio.channels !== undefined) normalized.channels = String(audio.channels);
    if (audio.bitrate !== undefined) normalized.bitrate = _toUnsignedLongLong(audio.bitrate, 'bitrate');
    if (audio.samplerate !== undefined) normalized.samplerate = _toUnsignedLong(audio.samplerate, 'samplerate');
    if (audio.spatialRendering !== undefined) normalized.spatialRendering = Boolean(audio.spatialRendering);

    return { supported: supported, config: normalized };
  }

  function MediaCapabilities(brand) {
    if (brand !== _mcBrand) {
      throw new TypeError('Illegal constructor');
    }
  }
  Object.defineProperty(MediaCapabilities, 'length', {
    value: 0, writable: false, enumerable: false, configurable: true
  });
  Object.defineProperty(MediaCapabilities, 'prototype', {
    value: MediaCapabilities.prototype, writable: false, enumerable: false, configurable: false
  });
  Object.defineProperty(MediaCapabilities.prototype, 'constructor', {
    value: MediaCapabilities, writable: true, enumerable: false, configurable: true
  });

  var _decodingInfo = function decodingInfo(configuration) {
    try {
      if (!(this instanceof MediaCapabilities)) {
        return Promise.reject(new TypeError('Illegal invocation'));
      }
      if (arguments.length < 1 || !configuration || typeof configuration !== 'object') {
        return Promise.reject(new TypeError("Failed to execute 'decodingInfo' on 'MediaCapabilities': 1 argument required."));
      }
      var type = configuration.type === undefined ? '' : String(configuration.type);
      if (!VALID_DECODING_TYPES[type]) {
        return Promise.reject(new TypeError("Invalid MediaDecodingType '" + type + "'."));
      }
      var hasVideo = configuration.video !== undefined;
      var hasAudio = configuration.audio !== undefined;
      if (!hasVideo && !hasAudio) {
        return Promise.reject(new TypeError("MediaConfiguration must include at least 'audio' or 'video'."));
      }

      var supported = true;
      var outConfig = { type: type };
      if (hasVideo) {
        var vRes = _validateVideo(configuration.video, type, false);
        supported = supported && vRes.supported;
        outConfig.video = vRes.config;
      }
      if (hasAudio) {
        var aRes = _validateAudio(configuration.audio, type);
        supported = supported && aRes.supported;
        outConfig.audio = aRes.config;
      }

      return Promise.resolve({
        supported: supported,
        smooth: supported,
        powerEfficient: supported,
        keySystemAccess: null,
        configuration: outConfig
      });
    } catch (err) {
      return Promise.reject(err);
    }
  };
  Object.defineProperty(_decodingInfo, 'length', { value: 1, configurable: true });
  Object.defineProperty(MediaCapabilities.prototype, 'decodingInfo', {
    value: _decodingInfo, writable: true, enumerable: true, configurable: true
  });

  var _encodingInfo = function encodingInfo(configuration) {
    try {
      if (!(this instanceof MediaCapabilities)) {
        return Promise.reject(new TypeError('Illegal invocation'));
      }
      if (arguments.length < 1 || !configuration || typeof configuration !== 'object') {
        return Promise.reject(new TypeError("Failed to execute 'encodingInfo' on 'MediaCapabilities': 1 argument required."));
      }
      var type = configuration.type === undefined ? '' : String(configuration.type);
      if (!VALID_ENCODING_TYPES[type]) {
        return Promise.reject(new TypeError("Invalid MediaEncodingType '" + type + "'."));
      }
      var hasVideo = configuration.video !== undefined;
      var hasAudio = configuration.audio !== undefined;
      if (!hasVideo && !hasAudio) {
        return Promise.reject(new TypeError("MediaConfiguration must include at least 'audio' or 'video'."));
      }

      var supported = true;
      var outConfig = { type: type };
      if (hasVideo) {
        var vRes = _validateVideo(configuration.video, type, true);
        supported = supported && vRes.supported;
        outConfig.video = vRes.config;
      }
      if (hasAudio) {
        var aRes = _validateAudio(configuration.audio, type);
        supported = supported && aRes.supported;
        outConfig.audio = aRes.config;
      }

      return Promise.resolve({
        supported: supported,
        smooth: supported,
        powerEfficient: supported,
        configuration: outConfig
      });
    } catch (err) {
      return Promise.reject(err);
    }
  };
  Object.defineProperty(_encodingInfo, 'length', { value: 1, configurable: true });
  Object.defineProperty(MediaCapabilities.prototype, 'encodingInfo', {
    value: _encodingInfo, writable: true, enumerable: true, configurable: true
  });

  Object.defineProperty(MediaCapabilities.prototype, Symbol.toStringTag, {
    value: 'MediaCapabilities', writable: false, enumerable: false, configurable: true
  });

  Object.defineProperty(globalThis, 'MediaCapabilities', {
    value: MediaCapabilities, writable: true, enumerable: false, configurable: true
  });

  // 内部工厂供 Navigator 与 WorkerNavigator 挂载 [SameObject] mediaCapabilities
  Object.defineProperty(globalThis, '__zwCreateMediaCapabilities', {
    value: function () { return new MediaCapabilities(_mcBrand); },
    writable: false, enumerable: false, configurable: false
  });

  var _windowMc = new MediaCapabilities(_mcBrand);
  if (typeof globalThis.Navigator === 'function' && globalThis.Navigator.prototype) {
    var _mcGet = function () {
      if (!(this instanceof globalThis.Navigator)) throw new TypeError('Illegal invocation');
      return _windowMc;
    };
    Object.defineProperty(_mcGet, 'name', { value: 'get mediaCapabilities', configurable: true });
    Object.defineProperty(globalThis.Navigator.prototype, 'mediaCapabilities', {
      get: _mcGet, enumerable: true, configurable: true
    });
  } else if (globalThis.navigator && typeof globalThis.navigator === 'object') {
    Object.defineProperty(globalThis.navigator, 'mediaCapabilities', {
      get: function () { return _windowMc; }, enumerable: true, configurable: true
    });
  }
})();
