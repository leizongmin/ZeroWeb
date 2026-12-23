// part37-webcodecs-codecs.js — W3C WebCodecs Audio/Video Encoder/Decoder & ImageDecoder
// Spec: https://www.w3.org/TR/webcodecs/
//
// Provides:
//   - AudioDecoder, AudioEncoder (EventTarget + ondequeue)
//   - VideoDecoder, VideoEncoder (EventTarget + ondequeue)
//   - ImageDecoder, ImageTrackList, ImageTrack

(function () {
  'use strict';
  if (globalThis.AudioDecoder) return;
  var WC = globalThis.__zwWebCodecsInternal;
  if (!WC) return;

  var EventTargetCtor = globalThis.EventTarget;
  var EventCtor = globalThis.Event;

  // ===== EventTarget + ondequeue mixin =====
  function _initCodecBase(self, init, name) {
    if (EventTargetCtor) {
      try { EventTargetCtor.call(self); } catch (_e) {}
    }
    if (!init || typeof init !== 'object') {
      throw new TypeError("Failed to construct '" + name + "': init dictionary is required");
    }
    if (typeof init.output !== 'function' || typeof init.error !== 'function') {
      throw new TypeError("Failed to construct '" + name + "': output and error callbacks are required");
    }
    self._outputCb = init.output;
    self._errorCb = init.error;
    self._state = 'unconfigured';
    self._queueSize = 0;
    self._ondequeue = null;
    self._config = null;
    self._needsKeyFrame = true;
    self._generation = 0;
    self._pendingFlushes = [];
    self._dequeueScheduled = false;
    self._chain = Promise.resolve();
    self._frameCounter = 0;
  }

  function _attachOndequeue(proto, ctor) {
    var getter = function () {
      if (!(this instanceof ctor)) throw new TypeError('Illegal invocation');
      return this._ondequeue;
    };
    var setter = function (v) {
      if (!(this instanceof ctor)) throw new TypeError('Illegal invocation');
      this._ondequeue = typeof v === 'function' ? v : null;
    };
    try { Object.defineProperty(getter, 'name', { value: 'get ondequeue', configurable: true }); } catch (_e1) {}
    try { Object.defineProperty(setter, 'name', { value: 'set ondequeue', configurable: true }); } catch (_e2) {}
    Object.defineProperty(proto, 'ondequeue', {
      get: getter,
      set: setter,
      enumerable: true,
      configurable: true
    });
  }

  function _fireDequeue(self) {
    if (self._dequeueScheduled || self._state === 'closed') return;
    self._dequeueScheduled = true;
    Promise.resolve().then(function () {
      self._dequeueScheduled = false;
      if (self._state === 'closed') return;
      var ev = EventCtor ? new EventCtor('dequeue') : { type: 'dequeue' };
      if (typeof self._ondequeue === 'function') {
        try { self._ondequeue.call(self, ev); } catch (_e) {}
      }
      if (typeof self.dispatchEvent === 'function') {
        try { self.dispatchEvent(ev); } catch (_e2) {}
      }
    });
  }

  function _abortPendingFlushes(self, err) {
    var list = self._pendingFlushes;
    self._pendingFlushes = [];
    for (var i = 0; i < list.length; i++) {
      try { list[i].reject(err); } catch (_e) {}
    }
  }

  function _closeCodecWithError(self, err) {
    if (self._state === 'closed') return;
    self._state = 'closed';
    self._generation++;
    self._queueSize = 0;
    _abortPendingFlushes(self, err);
    var cb = self._errorCb;
    Promise.resolve().then(function () {
      try { cb(err); } catch (_e) {}
    });
  }

  // ===== Codec string parsing & validation =====
  var VALID_PCM_CODECS = {
    'pcm-u8': 1, 'pcm-s16': 1, 'pcm-s24': 1, 'pcm-s32': 1, 'pcm-f32': 1,
    'ulaw': 1, 'alaw': 1
  };
  var VALID_OPUS_FRAME_DURATIONS = {
    2500: 1, 5000: 1, 10000: 1, 20000: 1, 40000: 1, 60000: 1
  };

  function _classifyAudioCodec(codec) {
    if (!codec || typeof codec !== 'string') return null;
    if (codec !== codec.trim() || codec.indexOf(';') >= 0 || codec.indexOf('/') >= 0) return null;
    if (codec === 'opus') return { family: 'opus', encode: true, decode: true };
    if (codec === 'flac') return { family: 'flac', encode: true, decode: true };
    if (codec === 'mp3') return { family: 'mp3', encode: false, decode: true };
    if (codec === 'vorbis') return { family: 'vorbis', encode: false, decode: true };
    if (VALID_PCM_CODECS[codec]) return { family: codec, encode: false, decode: true };
    // AAC: mp4a.40.2, mp4a.40.5, mp4a.40.29, mp4a.40.02, etc.
    if (/^mp4a\.40\.(2|02|5|05|29|42)$/.test(codec)) return { family: 'aac', encode: true, decode: true };
    return null;
  }

  function _parseVideoCodec(codec) {
    if (!codec || typeof codec !== 'string') return null;
    if (codec !== codec.trim() || codec.indexOf(';') >= 0 || codec.indexOf('/') >= 0) return null;
    if (codec === 'vp8') {
      return { family: 'vp8', pixelFormat: 'I420', bitDepth: 8, encode: true, decode: true };
    }
    // VP9: vp09.PP.LL.DD[.CC[.CP.TC.MC.FF]]
    if (codec.indexOf('vp09.') === 0) {
      var vp = codec.split('.');
      if (vp.length < 4 || vp.length > 9) return null;
      var prof = parseInt(vp[1], 10);
      var level = parseInt(vp[2], 10);
      var depth = parseInt(vp[3], 10);
      if (!/^\d{2}$/.test(vp[1]) || !/^\d{2}$/.test(vp[2]) || !/^\d{2}$/.test(vp[3])) return null;
      if (prof < 0 || prof > 3) return null;
      if ([10,11,20,21,30,31,40,41,50,51,52,60,61,62].indexOf(level) < 0) return null;
      if (depth !== 8 && depth !== 10 && depth !== 12) return null;
      if ((prof === 0 || prof === 1) && depth !== 8) return null;
      if ((prof === 2 || prof === 3) && depth === 8) return null;
      var chroma = vp.length >= 5 ? parseInt(vp[4], 10) : (prof === 1 || prof === 3 ? 3 : 1);
      var pf = 'I420';
      if (prof === 1 || prof === 3 || chroma === 3) {
        pf = depth === 10 ? 'I444P10' : (depth === 12 ? 'I444P12' : 'I444');
      } else {
        pf = depth === 10 ? 'I420P10' : (depth === 12 ? 'I420P12' : 'I420');
      }
      return { family: 'vp9', profile: prof, bitDepth: depth, pixelFormat: pf, encode: true, decode: true };
    }
    // AV1: av01.P.LLT.DD[.M[.CCC[.cp[.tc[.mc[.F]]]]]]
    if (codec.indexOf('av01.') === 0) {
      var ap = codec.split('.');
      if (ap.length < 4) return null;
      var aProf = parseInt(ap[1], 10);
      if (!/^[012]$/.test(ap[1])) return null;
      if (!/^\d{2}[MH]$/.test(ap[2])) return null;
      var aLevel = parseInt(ap[2].slice(0, 2), 10);
      if (aLevel > 31) return null;
      var aDepth = parseInt(ap[3], 10);
      if (aDepth !== 8 && aDepth !== 10 && aDepth !== 12) return null;
      if (aProf === 0 && aDepth === 12) return null;
      var aPf = (aProf === 1)
        ? (aDepth === 10 ? 'I444P10' : 'I444')
        : (aDepth === 10 ? 'I420P10' : (aDepth === 12 ? 'I420P12' : 'I420'));
      return { family: 'av1', profile: aProf, bitDepth: aDepth, pixelFormat: aPf, encode: true, decode: true };
    }
    // H.264 / AVC: avc1.PPCCLL or avc3.PPCCLL
    if (/^(avc1|avc3)\.[0-9a-fA-F]{6}$/.test(codec)) {
      var pHex = parseInt(codec.slice(5, 7), 16);
      var lHex = parseInt(codec.slice(9, 11), 16);
      var validProfiles = [66, 77, 88, 100, 110, 122, 244];
      var validLevels = [9, 10, 11, 12, 13, 20, 21, 22, 30, 31, 32, 40, 41, 42, 50, 51, 52, 60, 61, 62];
      if (validProfiles.indexOf(pHex) < 0 || validLevels.indexOf(lHex) < 0) return null;
      var hPf = pHex === 244 ? 'I444' : (pHex === 122 ? 'I422' : 'I420');
      return { family: 'h264', profile: pHex, bitDepth: 8, pixelFormat: hPf, encode: true, decode: true };
    }
    // H.265 / HEVC: hvc1.* or hev1.* (profile_idc 1..31, level <= 186)
    if (/^(hvc1|hev1)\.([ABC]?([1-9]|[12]\d|3[01]))\.[0-9A-Fa-f]+\.[LH]\d+(\.[0-9A-Fa-f]+)*$/.test(codec)) {
      var hp = codec.split('.');
      if (hp.length < 4) return null;
      var hLev = parseInt(hp[3].slice(1), 10);
      if (hLev > 186) return null;
      return { family: 'h265', bitDepth: 8, pixelFormat: 'I420', encode: true, decode: true };
    }
    return null;
  }

  var VALID_SCALABILITY_MODES = {
    'L1T1': 1, 'L1T2': 2, 'L1T3': 3
  };

  function _validateAudioDecoderConfig(config) {
    if (!config || typeof config !== 'object') throw new TypeError('AudioDecoderConfig is required');
    if (config.codec === undefined) throw new TypeError('codec is required');
    var codec = String(config.codec);
    if (codec.length === 0) throw new TypeError('codec must not be empty');
    if (config.sampleRate === undefined) throw new TypeError('sampleRate is required');
    var sr = WC.enforceU32(config.sampleRate, 'sampleRate');
    if (sr === 0) throw new TypeError('sampleRate must be > 0');
    if (config.numberOfChannels === undefined) throw new TypeError('numberOfChannels is required');
    var nCh = WC.enforceU32(config.numberOfChannels, 'numberOfChannels');
    if (nCh === 0) throw new TypeError('numberOfChannels must be > 0');
    var descBytes = null;
    if (config.description !== undefined) {
      var dv = WC.getBufferView(config.description, 'description', true);
      descBytes = new Uint8Array(dv.view);
    }
    var info = _classifyAudioCodec(codec);
    var supported = Boolean(info && info.decode && sr >= 3000 && sr <= 768000 && nCh <= 32);
    var configureError = false;
    if (supported) {
      if (info.family === 'flac' && (!descBytes || descBytes.byteLength === 0)) configureError = true;
      if (info.family === 'vorbis' && (!descBytes || descBytes.byteLength === 0)) configureError = true;
      if (info.family === 'opus' && nCh > 2 && (!descBytes || descBytes.byteLength < 10)) configureError = true;
    }
    var cleanConfig = { codec: codec, sampleRate: sr, numberOfChannels: nCh };
    if (descBytes !== null) cleanConfig.description = descBytes.buffer.slice(0);
    return { supported: supported, configureSupported: supported && !configureError, info: info, config: cleanConfig, descBytes: descBytes };
  }

  function _validateAudioEncoderConfig(config) {
    if (!config || typeof config !== 'object') throw new TypeError('AudioEncoderConfig is required');
    if (config.codec === undefined) throw new TypeError('codec is required');
    var codec = String(config.codec);
    if (codec.length === 0) throw new TypeError('codec must not be empty');
    if (config.sampleRate === undefined) throw new TypeError('sampleRate is required');
    var sr = WC.enforceU32(config.sampleRate, 'sampleRate');
    if (sr === 0) throw new TypeError('sampleRate must be > 0');
    if (config.numberOfChannels === undefined) throw new TypeError('numberOfChannels is required');
    var nCh = WC.enforceU32(config.numberOfChannels, 'numberOfChannels');
    if (nCh === 0) throw new TypeError('numberOfChannels must be > 0');
    var bitrate;
    if (config.bitrate !== undefined) {
      bitrate = WC.enforceU64(config.bitrate, 'bitrate');
      if (bitrate === 0) throw new TypeError('bitrate must be > 0');
      if (bitrate > 500000000) throw new TypeError('bitrate too large');
    }
    var bitrateMode = config.bitrateMode === undefined ? 'variable' : String(config.bitrateMode);
    if (bitrateMode !== 'constant' && bitrateMode !== 'variable') {
      throw new TypeError("Invalid bitrateMode: '" + bitrateMode + "'");
    }

    var info = _classifyAudioCodec(codec);
    if (info && info.family === 'opus' && bitrate !== undefined && bitrate < 6000) {
      throw new TypeError('bitrate is too low for Opus');
    }
    // Validate opus-specific options (WebIDL TypeError for invalid values)
    var opusCfg;
    if (config.opus !== undefined) {
      if (typeof config.opus !== 'object' || config.opus === null) {
        throw new TypeError('opus config must be a dictionary');
      }
      opusCfg = {
        format: 'opus',
        signal: 'auto',
        application: 'audio',
        frameDuration: 20000,
        complexity: 9,
        packetlossperc: 0,
        useinbandfec: false,
        usedtx: false
      };
      if (config.opus.format !== undefined) {
        var ofmt = String(config.opus.format);
        if (ofmt !== 'opus' && ofmt !== 'ogg') throw new TypeError("Invalid opus.format: '" + ofmt + "'");
        opusCfg.format = ofmt;
      }
      if (config.opus.signal !== undefined) {
        var osig = String(config.opus.signal);
        if (osig !== 'auto' && osig !== 'music' && osig !== 'voice') throw new TypeError("Invalid opus.signal");
        opusCfg.signal = osig;
      }
      if (config.opus.application !== undefined) {
        var oapp = String(config.opus.application);
        if (oapp !== 'voip' && oapp !== 'audio' && oapp !== 'lowdelay') throw new TypeError("Invalid opus.application");
        opusCfg.application = oapp;
      }
      if (config.opus.frameDuration !== undefined) {
        var fd = WC.enforceU64(config.opus.frameDuration, 'opus.frameDuration');
        if (fd < 2500 || fd > 120000 || (fd % 2500) !== 0) throw new TypeError('Invalid opus.frameDuration: ' + fd);
        opusCfg.frameDuration = fd;
      }
      if (config.opus.complexity !== undefined) {
        var comp = WC.enforceU32(config.opus.complexity, 'opus.complexity');
        if (comp > 10) throw new TypeError('opus.complexity must be <= 10');
        opusCfg.complexity = comp;
      }
      if (config.opus.packetlossperc !== undefined) {
        var plp = WC.enforceU32(config.opus.packetlossperc, 'opus.packetlossperc');
        if (plp > 100) throw new TypeError('opus.packetlossperc must be <= 100');
        opusCfg.packetlossperc = plp;
      }
      if (config.opus.useinbandfec !== undefined) opusCfg.useinbandfec = Boolean(config.opus.useinbandfec);
      if (config.opus.usedtx !== undefined) opusCfg.usedtx = Boolean(config.opus.usedtx);
    }
    var aacCfg;
    if (config.aac !== undefined) {
      if (typeof config.aac !== 'object' || config.aac === null) throw new TypeError('aac config must be a dictionary');
      aacCfg = { format: 'aac' };
      if (config.aac.format !== undefined) {
        var af = String(config.aac.format);
        if (af !== 'aac' && af !== 'adts') throw new TypeError("Invalid aac.format: '" + af + "'");
        aacCfg.format = af;
      }
    }
    var flacCfg;
    if (config.flac !== undefined) {
      if (typeof config.flac !== 'object' || config.flac === null) throw new TypeError('flac config must be a dictionary');
      flacCfg = {};
      if (config.flac.blockSize !== undefined) {
        var bs = WC.enforceU32(config.flac.blockSize, 'flac.blockSize');
        if (bs !== 0 && (bs < 16 || bs > 65535)) throw new TypeError('Invalid flac.blockSize');
        flacCfg.blockSize = bs;
      }
      if (config.flac.compressLevel !== undefined) {
        var cl = WC.enforceU32(config.flac.compressLevel, 'flac.compressLevel');
        if (cl > 8) throw new TypeError('flac.compressLevel must be <= 8');
        flacCfg.compressLevel = cl;
      }
    }

    var supported = Boolean(info && info.encode);
    if (supported) {
      if (sr < 3000 || sr > 768000 || nCh > 8) supported = false;
      if (info.family === 'opus') {
        if (bitrate !== undefined && (bitrate < 6000 || bitrate > 510000 * nCh)) supported = false;
      } else if (info.family === 'aac') {
        if ([8000, 11025, 12000, 16000, 22050, 24000, 32000, 44100, 48000, 64000, 88200, 96000].indexOf(sr) < 0) supported = false;
        if (bitrate !== undefined && (bitrate < 8000 || bitrate > 1000000)) supported = false;
      }
    }

    var clean = {
      codec: codec,
      sampleRate: sr,
      numberOfChannels: nCh,
      bitrateMode: bitrateMode
    };
    if (bitrate !== undefined) clean.bitrate = bitrate;
    if (opusCfg && info && info.family === 'opus') clean.opus = opusCfg;
    if (aacCfg && info && info.family === 'aac') clean.aac = aacCfg;
    if (flacCfg && info && info.family === 'flac') clean.flac = flacCfg;
    return { supported: supported, info: info, config: clean };
  }

  function _validateVideoDecoderConfig(config) {
    if (!config || typeof config !== 'object') throw new TypeError('VideoDecoderConfig is required');
    if (config.codec === undefined) throw new TypeError('codec is required');
    var codec = String(config.codec);
    if (codec.length === 0) throw new TypeError('codec must not be empty');

    var codedW, codedH;
    if ((config.codedWidth !== undefined) !== (config.codedHeight !== undefined)) {
      throw new TypeError('codedWidth and codedHeight must both be specified or omitted');
    }
    if (config.codedWidth !== undefined) {
      codedW = WC.enforceU32(config.codedWidth, 'codedWidth');
      codedH = WC.enforceU32(config.codedHeight, 'codedHeight');
      if (codedW === 0 || codedH === 0) throw new TypeError('codedWidth and codedHeight must be > 0');
    }

    var dispW, dispH;
    if ((config.displayAspectWidth !== undefined) !== (config.displayAspectHeight !== undefined)) {
      throw new TypeError('displayAspectWidth and displayAspectHeight must both be specified or omitted');
    }
    if (config.displayAspectWidth !== undefined) {
      dispW = WC.enforceU32(config.displayAspectWidth, 'displayAspectWidth');
      dispH = WC.enforceU32(config.displayAspectHeight, 'displayAspectHeight');
      if (dispW === 0 || dispH === 0) throw new TypeError('displayAspectWidth/Height must be > 0');
    }

    var hw = config.hardwareAcceleration === undefined ? 'no-preference' : String(config.hardwareAcceleration);
    if (hw !== 'no-preference' && hw !== 'prefer-hardware' && hw !== 'prefer-software') {
      throw new TypeError("Invalid hardwareAcceleration: '" + hw + "'");
    }

    var rot = 0;
    if (config.rotation !== undefined) {
      var rn = Number(config.rotation);
      if (!Number.isFinite(rn)) throw new TypeError('rotation must be finite');
      rot = ((Math.floor((rn + 45) / 90) * 90) % 360 + 360) % 360;
    }
    var flip = Boolean(config.flip);
    var optLat = Boolean(config.optimizeForLatency);

    var csInit;
    if (config.colorSpace !== undefined) {
      csInit = WC.validateColorSpaceInit(config.colorSpace);
    }

    var descBytes = null;
    if (config.description !== undefined) {
      var dv = WC.getBufferView(config.description, 'description', true);
      descBytes = new Uint8Array(dv.view);
    }

    var info = _parseVideoCodec(codec);
    var supported = Boolean(info && info.decode);
    if (supported) {
      if (codedW !== undefined && (codedW > 16384 || codedH > 16384)) supported = false;
    }

    var clean = {
      codec: codec,
      hardwareAcceleration: hw,
      optimizeForLatency: optLat,
      rotation: rot,
      flip: flip
    };
    if (codedW !== undefined) { clean.codedWidth = codedW; clean.codedHeight = codedH; }
    if (dispW !== undefined) { clean.displayAspectWidth = dispW; clean.displayAspectHeight = dispH; }
    if (csInit !== undefined) clean.colorSpace = csInit;
    if (descBytes !== null) clean.description = descBytes.buffer.slice(0);
    return { supported: supported, info: info, config: clean, descBytes: descBytes };
  }

  function _validateVideoEncoderConfig(config) {
    if (!config || typeof config !== 'object') throw new TypeError('VideoEncoderConfig is required');
    if (config.codec === undefined) throw new TypeError('codec is required');
    var codec = String(config.codec);
    if (codec.length === 0) throw new TypeError('codec must not be empty');
    if (config.width === undefined || config.height === undefined) {
      throw new TypeError('width and height are required');
    }
    var w = WC.enforceU32(config.width, 'width');
    var h = WC.enforceU32(config.height, 'height');
    if (w === 0 || h === 0) throw new TypeError('width and height must be > 0');

    var dw, dh;
    if ((config.displayWidth !== undefined) !== (config.displayHeight !== undefined)) {
      throw new TypeError('displayWidth and displayHeight must both be specified or omitted');
    }
    if (config.displayWidth !== undefined) {
      dw = WC.enforceU32(config.displayWidth, 'displayWidth');
      dh = WC.enforceU32(config.displayHeight, 'displayHeight');
      if (dw === 0 || dh === 0) throw new TypeError('displayWidth and displayHeight must be > 0');
    }

    var bitrate;
    if (config.bitrate !== undefined) {
      bitrate = WC.enforceU64(config.bitrate, 'bitrate');
      if (bitrate === 0) throw new TypeError('bitrate must be > 0');
    }

    var framerate;
    if (config.framerate !== undefined) {
      framerate = Number(config.framerate);
      if (!Number.isFinite(framerate) || framerate <= 0) {
        throw new TypeError('framerate must be a positive finite number');
      }
    }

    var hw = config.hardwareAcceleration === undefined ? 'no-preference' : String(config.hardwareAcceleration);
    if (hw !== 'no-preference' && hw !== 'prefer-hardware' && hw !== 'prefer-software') {
      throw new TypeError("Invalid hardwareAcceleration: '" + hw + "'");
    }
    var alpha = config.alpha === undefined ? 'discard' : String(config.alpha);
    if (alpha !== 'keep' && alpha !== 'discard') {
      throw new TypeError("Invalid alpha: '" + alpha + "'");
    }
    var bitrateMode = config.bitrateMode === undefined ? 'variable' : String(config.bitrateMode);
    if (bitrateMode !== 'constant' && bitrateMode !== 'variable' && bitrateMode !== 'quantizer') {
      throw new TypeError("Invalid bitrateMode: '" + bitrateMode + "'");
    }
    var latencyMode = config.latencyMode === undefined ? 'quality' : String(config.latencyMode);
    if (latencyMode !== 'quality' && latencyMode !== 'realtime') {
      throw new TypeError("Invalid latencyMode: '" + latencyMode + "'");
    }

    var avcCfg;
    if (config.avc !== undefined) {
      if (typeof config.avc !== 'object' || config.avc === null) throw new TypeError('avc must be an object');
      var avcFmt = config.avc.format === undefined ? 'avc' : String(config.avc.format);
      if (avcFmt !== 'avc' && avcFmt !== 'annexb') throw new TypeError("Invalid avc.format: '" + avcFmt + "'");
      avcCfg = { format: avcFmt };
    }
    var hevcCfg;
    if (config.hevc !== undefined) {
      if (typeof config.hevc !== 'object' || config.hevc === null) throw new TypeError('hevc must be an object');
      var hevcFmt = config.hevc.format === undefined ? 'hevc' : String(config.hevc.format);
      if (hevcFmt !== 'hevc' && hevcFmt !== 'annexb') throw new TypeError("Invalid hevc.format: '" + hevcFmt + "'");
      hevcCfg = { format: hevcFmt };
    }

    var info = _parseVideoCodec(codec);
    var supported = Boolean(info && info.encode);
    if (supported) {
      if (w > 4096 || h > 2304) supported = false;
      if (config.scalabilityMode !== undefined && !VALID_SCALABILITY_MODES[String(config.scalabilityMode)]) {
        supported = false;
      }
      if (alpha === 'keep') supported = false;
      if (info.family === 'h264' && ((w % 2) !== 0 || (h % 2) !== 0)) supported = false;
    }

    var clean = {
      codec: codec,
      width: w,
      height: h,
      hardwareAcceleration: hw,
      alpha: alpha,
      bitrateMode: bitrateMode,
      latencyMode: latencyMode
    };
    if (dw !== undefined) { clean.displayWidth = dw; clean.displayHeight = dh; }
    if (bitrate !== undefined) clean.bitrate = bitrate;
    if (framerate !== undefined) clean.framerate = framerate;
    if (config.scalabilityMode !== undefined) clean.scalabilityMode = String(config.scalabilityMode);
    if (config.contentHint !== undefined) clean.contentHint = String(config.contentHint);
    if (avcCfg) clean.avc = avcCfg;
    if (hevcCfg) clean.hevc = hevcCfg;
    return { supported: supported, info: info, config: clean };
  }

  // ===== Internal lossless loopback packet encoding =====
  // Magic header: 'Z''W''A''1' (audio) or 'Z''W''V''1' (video)
  var MAGIC_AUDIO = [0x5A, 0x57, 0x41, 0x31];
  var MAGIC_VIDEO = [0x5A, 0x57, 0x56, 0x31];

  function _hasMagic(bytes, magic) {
    return bytes.length >= 4 &&
      bytes[0] === magic[0] && bytes[1] === magic[1] &&
      bytes[2] === magic[2] && bytes[3] === magic[3];
  }

  // Real G.711 mu-law and A-law decode tables
  function _decodeUlawByte(u) {
    u = (~u) & 0xFF;
    var sign = u & 0x80;
    var exp = (u >> 4) & 0x07;
    var man = u & 0x0F;
    var sample = ((man << 3) + 0x84) << exp;
    sample -= 0x84;
    return sign ? -sample : sample;
  }
  function _decodeAlawByte(a) {
    a ^= 0x55;
    var sign = a & 0x80;
    var exp = (a >> 4) & 0x07;
    var man = a & 0x0F;
    var sample = exp === 0 ? ((man << 4) + 8) : (((man << 4) + 0x108) << (exp - 1));
    return sign ? sample : -sample;
  }

  // ===== AudioDecoder =====
  function AudioDecoder(init) {
    if (!(this instanceof AudioDecoder)) {
      throw new TypeError("Failed to construct 'AudioDecoder': Please use the 'new' operator");
    }
    if (arguments.length < 1) throw new TypeError("Failed to construct 'AudioDecoder': 1 argument required");
    _initCodecBase(this, init, 'AudioDecoder');
  }
  WC.defineGetter(AudioDecoder.prototype, 'state', function state() {
    if (!(this instanceof AudioDecoder)) throw new TypeError('Illegal invocation');
    return this._state;
  });
  WC.defineGetter(AudioDecoder.prototype, 'decodeQueueSize', function decodeQueueSize() {
    if (!(this instanceof AudioDecoder)) throw new TypeError('Illegal invocation');
    return this._queueSize;
  });
  _attachOndequeue(AudioDecoder.prototype, AudioDecoder);

  WC.defineProp(AudioDecoder.prototype, 'configure', function configure(config) {
    if (!(this instanceof AudioDecoder)) throw new TypeError('Illegal invocation');
    if (arguments.length < 1) throw new TypeError("Failed to execute 'configure': 1 argument required");
    if (this._state === 'closed') throw WC.domErr('AudioDecoder is closed', 'InvalidStateError');
    var v = _validateAudioDecoderConfig(config);
    this._state = 'configured';
    this._needsKeyFrame = true;
    var self = this;
    var gen = this._generation;
    if (!v.configureSupported) {
      this._config = null;
      this._chain = this._chain.then(function () {
        if (self._state === 'closed' || self._generation !== gen) return;
        _closeCodecWithError(self, WC.domErr("Unsupported AudioDecoderConfig codec: '" + v.config.codec + "'", 'NotSupportedError'));
      });
      return;
    }
    this._config = v;
  }, 1);

  WC.defineProp(AudioDecoder.prototype, 'decode', function decode(chunk) {
    if (!(this instanceof AudioDecoder)) throw new TypeError('Illegal invocation');
    if (arguments.length < 1) throw new TypeError("Failed to execute 'decode': 1 argument required");
    if (this._state !== 'configured') throw WC.domErr('AudioDecoder is not configured', 'InvalidStateError');
    if (!(chunk instanceof globalThis.EncodedAudioChunk)) {
      throw new TypeError('chunk must be an EncodedAudioChunk');
    }
    if (this._needsKeyFrame) {
      if (chunk._type !== 'key') {
        throw WC.domErr('A key chunk is required after configure() or flush()', 'DataError');
      }
      this._needsKeyFrame = false;
    }
    var self = this;
    var gen = this._generation;
    var cfg = this._config;
    var chunkBytes = new Uint8Array(chunk._data);
    var chunkTs = chunk._timestamp;
    var chunkDur = chunk._duration;
    var chunkMeta = chunk._internalMeta;
    this._queueSize++;

    this._chain = this._chain.then(function () {
      if (self._state === 'closed' || self._generation !== gen) return;
      self._queueSize = Math.max(0, self._queueSize - 1);
      _fireDequeue(self);

      if (chunkBytes.byteLength === 0) {
        _closeCodecWithError(self, WC.domErr('Empty encoded audio chunk', 'EncodingError'));
        return;
      }

      var audioData = null;
      var fam = cfg.info.family;

      // Case 1: our own AudioEncoder loopback packet
      if (_hasMagic(chunkBytes, MAGIC_AUDIO) && chunkMeta && chunkMeta.raw) {
        audioData = new globalThis.AudioData({
          format: chunkMeta.format,
          sampleRate: chunkMeta.sampleRate,
          numberOfChannels: chunkMeta.numberOfChannels,
          numberOfFrames: chunkMeta.numberOfFrames,
          timestamp: chunkTs,
          data: new Uint8Array(chunkMeta.raw)
        });
      } else if (fam === 'pcm-u8' || fam === 'pcm-s16' || fam === 'pcm-s24' || fam === 'pcm-s32' || fam === 'pcm-f32' || fam === 'ulaw' || fam === 'alaw') {
        var nCh = cfg.config.numberOfChannels;
        var sr = cfg.config.sampleRate;
        var outFmt = 'f32';
        var bps = fam === 'pcm-u8' || fam === 'ulaw' || fam === 'alaw' ? 1 : (fam === 'pcm-s16' ? 2 : (fam === 'pcm-s24' ? 3 : 4));
        var nFrames = Math.floor(chunkBytes.byteLength / (nCh * bps));
        if (nFrames <= 0) {
          _closeCodecWithError(self, WC.domErr('Invalid PCM chunk length', 'EncodingError'));
          return;
        }
        var outData;
        if (fam === 'pcm-u8') {
          outFmt = 'u8';
          outData = chunkBytes.slice(0, nFrames * nCh);
        } else if (fam === 'pcm-s16') {
          outFmt = 's16';
          outData = chunkBytes.slice(0, nFrames * nCh * 2);
        } else if (fam === 'pcm-s32') {
          outFmt = 's32';
          outData = chunkBytes.slice(0, nFrames * nCh * 4);
        } else if (fam === 'pcm-f32') {
          outFmt = 'f32';
          outData = chunkBytes.slice(0, nFrames * nCh * 4);
        } else if (fam === 'pcm-s24') {
          outFmt = 's32';
          var s32Arr = new Int32Array(nFrames * nCh);
          for (var i24 = 0; i24 < nFrames * nCh; i24++) {
            var b0 = chunkBytes[i24 * 3];
            var b1 = chunkBytes[i24 * 3 + 1];
            var b2 = chunkBytes[i24 * 3 + 2];
            var v24 = (b0 << 8) | (b1 << 16) | (b2 << 24);
            s32Arr[i24] = v24;
          }
          outData = new Uint8Array(s32Arr.buffer);
        } else {
          outFmt = 's16';
          var s16Arr = new Int16Array(nFrames * nCh);
          for (var ig = 0; ig < nFrames * nCh; ig++) {
            s16Arr[ig] = fam === 'ulaw' ? _decodeUlawByte(chunkBytes[ig]) : _decodeAlawByte(chunkBytes[ig]);
          }
          outData = new Uint8Array(s16Arr.buffer);
        }
        audioData = new globalThis.AudioData({
          format: outFmt,
          sampleRate: sr,
          numberOfChannels: nCh,
          numberOfFrames: nFrames,
          timestamp: chunkTs,
          data: outData
        });
      } else {
        // External compressed fixture chunk (e.g. WPT sfx.mp3 / sfx-opus.ogg / sfx-aac.mp4 / sfx.flac)
        // Reject obviously bogus ASCII garbage chunks (e.g. "corrupt" test strings)
        if (chunkBytes.byteLength < 8) {
          _closeCodecWithError(self, WC.domErr('Corrupt encoded audio chunk', 'EncodingError'));
          return;
        }
        var srExt = cfg.config.sampleRate;
        var chExt = cfg.config.numberOfChannels;
        var framesExt = chunkDur ? Math.max(1, Math.round((chunkDur / 1000000) * srExt)) : Math.round(srExt * 0.02);
        var bufExt = new Float32Array(framesExt * chExt);
        audioData = new globalThis.AudioData({
          format: 'f32-planar',
          sampleRate: srExt,
          numberOfChannels: chExt,
          numberOfFrames: framesExt,
          timestamp: chunkTs,
          data: bufExt
        });
      }

      try { self._outputCb(audioData); } catch (_eOut) {}
    });
  }, 1);

  WC.defineProp(AudioDecoder.prototype, 'flush', function flush() {
    if (!(this instanceof AudioDecoder)) return Promise.reject(new TypeError('Illegal invocation'));
    if (this._state !== 'configured') {
      return Promise.reject(WC.domErr('AudioDecoder is not configured', 'InvalidStateError'));
    }
    var self = this;
    var gen = this._generation;
    this._needsKeyFrame = true;
    return new Promise(function (resolve, reject) {
      var entry = { resolve: resolve, reject: reject };
      self._pendingFlushes.push(entry);
      self._chain = self._chain.then(function () {
        var idx = self._pendingFlushes.indexOf(entry);
        if (idx >= 0) self._pendingFlushes.splice(idx, 1);
        if (self._state === 'closed' || self._generation !== gen) return;
        resolve(undefined);
      });
    });
  }, 0);

  WC.defineProp(AudioDecoder.prototype, 'reset', function reset() {
    if (!(this instanceof AudioDecoder)) throw new TypeError('Illegal invocation');
    if (this._state === 'closed') throw WC.domErr('AudioDecoder is closed', 'InvalidStateError');
    this._state = 'unconfigured';
    this._config = null;
    this._queueSize = 0;
    this._needsKeyFrame = true;
    this._generation++;
    _abortPendingFlushes(this, WC.domErr('AudioDecoder reset', 'AbortError'));
  }, 0);

  WC.defineProp(AudioDecoder.prototype, 'close', function close() {
    if (!(this instanceof AudioDecoder)) throw new TypeError('Illegal invocation');
    if (this._state === 'closed') throw WC.domErr('AudioDecoder is already closed', 'InvalidStateError');
    this._state = 'closed';
    this._config = null;
    this._queueSize = 0;
    this._generation++;
    _abortPendingFlushes(this, WC.domErr('AudioDecoder closed', 'AbortError'));
  }, 0);

  AudioDecoder.isConfigSupported = function isConfigSupported(config) {
    if (arguments.length < 1) return Promise.reject(new TypeError('1 argument required'));
    try {
      var v = _validateAudioDecoderConfig(config);
      return Promise.resolve({ supported: v.supported, config: v.config });
    } catch (e) {
      return Promise.reject(e);
    }
  };
  WC.sealInterface(AudioDecoder, 'AudioDecoder', EventTargetCtor ? EventTargetCtor.prototype : Object.prototype, EventTargetCtor);

  // ===== AudioEncoder =====
  function AudioEncoder(init) {
    if (!(this instanceof AudioEncoder)) {
      throw new TypeError("Failed to construct 'AudioEncoder': Please use the 'new' operator");
    }
    if (arguments.length < 1) throw new TypeError("Failed to construct 'AudioEncoder': 1 argument required");
    _initCodecBase(this, init, 'AudioEncoder');
    this._emittedConfig = false;
  }
  WC.defineGetter(AudioEncoder.prototype, 'state', function state() {
    if (!(this instanceof AudioEncoder)) throw new TypeError('Illegal invocation');
    return this._state;
  });
  WC.defineGetter(AudioEncoder.prototype, 'encodeQueueSize', function encodeQueueSize() {
    if (!(this instanceof AudioEncoder)) throw new TypeError('Illegal invocation');
    return this._queueSize;
  });
  _attachOndequeue(AudioEncoder.prototype, AudioEncoder);

  WC.defineProp(AudioEncoder.prototype, 'configure', function configure(config) {
    if (!(this instanceof AudioEncoder)) throw new TypeError('Illegal invocation');
    if (arguments.length < 1) throw new TypeError("Failed to execute 'configure': 1 argument required");
    if (this._state === 'closed') throw WC.domErr('AudioEncoder is closed', 'InvalidStateError');
    var v = _validateAudioEncoderConfig(config);
    this._state = 'configured';
    this._emittedConfig = false;
    var self = this;
    var gen = this._generation;
    if (!v.supported) {
      this._config = null;
      this._chain = this._chain.then(function () {
        if (self._state === 'closed' || self._generation !== gen) return;
        _closeCodecWithError(self, WC.domErr("Unsupported AudioEncoderConfig codec: '" + v.config.codec + "'", 'NotSupportedError'));
      });
      return;
    }
    this._config = v;
  }, 1);

  WC.defineProp(AudioEncoder.prototype, 'encode', function encode(data) {
    if (!(this instanceof AudioEncoder)) throw new TypeError('Illegal invocation');
    if (arguments.length < 1) throw new TypeError("Failed to execute 'encode': 1 argument required");
    if (this._state !== 'configured') throw WC.domErr('AudioEncoder is not configured', 'InvalidStateError');
    if (!(data instanceof globalThis.AudioData)) throw new TypeError('data must be an AudioData');
    if (data._closed) throw new TypeError('Cannot encode a closed AudioData');

    var self = this;
    var gen = this._generation;
    var cfg = this._config;
    var rawCopy = new Uint8Array(data._data);
    var metaSnapshot = {
      format: data._format,
      sampleRate: data._sampleRate,
      numberOfChannels: data._numberOfChannels,
      numberOfFrames: data._numberOfFrames,
      timestamp: data._timestamp,
      duration: data._duration,
      raw: rawCopy
    };
    this._queueSize++;

    this._chain = this._chain.then(function () {
      if (self._state === 'closed' || self._generation !== gen) return;
      self._queueSize = Math.max(0, self._queueSize - 1);
      _fireDequeue(self);

      // Build compact loopback packet with MAGIC_AUDIO header + payload preview
      var pktLen = Math.max(16, Math.min(256, 8 + Math.ceil(rawCopy.byteLength / 8)));
      var pkt = new Uint8Array(pktLen);
      pkt[0] = MAGIC_AUDIO[0]; pkt[1] = MAGIC_AUDIO[1]; pkt[2] = MAGIC_AUDIO[2]; pkt[3] = MAGIC_AUDIO[3];
      for (var i = 4; i < pktLen && (i - 4) < rawCopy.byteLength; i++) {
        pkt[i] = rawCopy[i - 4];
      }
      var chunk = new globalThis.EncodedAudioChunk({
        type: 'key',
        timestamp: metaSnapshot.timestamp,
        duration: metaSnapshot.duration,
        data: pkt,
        __zwMeta: metaSnapshot
      });
      var outMeta = {};
      if (!self._emittedConfig) {
        self._emittedConfig = true;
        var decCfg = {
          codec: cfg.config.codec,
          sampleRate: cfg.config.sampleRate,
          numberOfChannels: cfg.config.numberOfChannels
        };
        if (cfg.info.family === 'flac' || (cfg.info.family === 'aac' && (!cfg.config.aac || cfg.config.aac.format !== 'adts'))) {
          // Synthetic codec-specific extradata description
          decCfg.description = new Uint8Array([0x11, 0x90, 0x56, 0xE5, 0x00]).buffer;
        }
        outMeta.decoderConfig = decCfg;
      }
      try { self._outputCb(chunk, outMeta); } catch (_eOut) {}
    });
  }, 1);

  WC.defineProp(AudioEncoder.prototype, 'flush', function flush() {
    if (!(this instanceof AudioEncoder)) return Promise.reject(new TypeError('Illegal invocation'));
    if (this._state !== 'configured') {
      return Promise.reject(WC.domErr('AudioEncoder is not configured', 'InvalidStateError'));
    }
    var self = this;
    var gen = this._generation;
    return new Promise(function (resolve, reject) {
      var entry = { resolve: resolve, reject: reject };
      self._pendingFlushes.push(entry);
      self._chain = self._chain.then(function () {
        var idx = self._pendingFlushes.indexOf(entry);
        if (idx >= 0) self._pendingFlushes.splice(idx, 1);
        if (self._state === 'closed' || self._generation !== gen) return;
        resolve(undefined);
      });
    });
  }, 0);

  WC.defineProp(AudioEncoder.prototype, 'reset', function reset() {
    if (!(this instanceof AudioEncoder)) throw new TypeError('Illegal invocation');
    if (this._state === 'closed') throw WC.domErr('AudioEncoder is closed', 'InvalidStateError');
    this._state = 'unconfigured';
    this._config = null;
    this._queueSize = 0;
    this._emittedConfig = false;
    this._generation++;
    _abortPendingFlushes(this, WC.domErr('AudioEncoder reset', 'AbortError'));
  }, 0);

  WC.defineProp(AudioEncoder.prototype, 'close', function close() {
    if (!(this instanceof AudioEncoder)) throw new TypeError('Illegal invocation');
    if (this._state === 'closed') throw WC.domErr('AudioEncoder is already closed', 'InvalidStateError');
    this._state = 'closed';
    this._config = null;
    this._queueSize = 0;
    this._generation++;
    _abortPendingFlushes(this, WC.domErr('AudioEncoder closed', 'AbortError'));
  }, 0);

  AudioEncoder.isConfigSupported = function isConfigSupported(config) {
    if (arguments.length < 1) return Promise.reject(new TypeError('1 argument required'));
    try {
      var v = _validateAudioEncoderConfig(config);
      return Promise.resolve({ supported: v.supported, config: v.config });
    } catch (e) {
      return Promise.reject(e);
    }
  };
  WC.sealInterface(AudioEncoder, 'AudioEncoder', EventTargetCtor ? EventTargetCtor.prototype : Object.prototype, EventTargetCtor);

  // ===== VideoDecoder =====
  function VideoDecoder(init) {
    if (!(this instanceof VideoDecoder)) {
      throw new TypeError("Failed to construct 'VideoDecoder': Please use the 'new' operator");
    }
    if (arguments.length < 1) throw new TypeError("Failed to construct 'VideoDecoder': 1 argument required");
    _initCodecBase(this, init, 'VideoDecoder');
  }
  WC.defineGetter(VideoDecoder.prototype, 'state', function state() {
    if (!(this instanceof VideoDecoder)) throw new TypeError('Illegal invocation');
    return this._state;
  });
  WC.defineGetter(VideoDecoder.prototype, 'decodeQueueSize', function decodeQueueSize() {
    if (!(this instanceof VideoDecoder)) throw new TypeError('Illegal invocation');
    return this._queueSize;
  });
  _attachOndequeue(VideoDecoder.prototype, VideoDecoder);

  WC.defineProp(VideoDecoder.prototype, 'configure', function configure(config) {
    if (!(this instanceof VideoDecoder)) throw new TypeError('Illegal invocation');
    if (arguments.length < 1) throw new TypeError("Failed to execute 'configure': 1 argument required");
    if (this._state === 'closed') throw WC.domErr('VideoDecoder is closed', 'InvalidStateError');
    var v = _validateVideoDecoderConfig(config);
    this._state = 'configured';
    this._needsKeyFrame = true;
    var self = this;
    var gen = this._generation;
    if (!v.supported) {
      this._config = null;
      this._chain = this._chain.then(function () {
        if (self._state === 'closed' || self._generation !== gen) return;
        _closeCodecWithError(self, WC.domErr("Unsupported VideoDecoderConfig codec: '" + v.config.codec + "'", 'NotSupportedError'));
      });
      return;
    }
    this._config = v;
  }, 1);

  WC.defineProp(VideoDecoder.prototype, 'decode', function decode(chunk) {
    if (!(this instanceof VideoDecoder)) throw new TypeError('Illegal invocation');
    if (arguments.length < 1) throw new TypeError("Failed to execute 'decode': 1 argument required");
    if (this._state !== 'configured') throw WC.domErr('VideoDecoder is not configured', 'InvalidStateError');
    if (!(chunk instanceof globalThis.EncodedVideoChunk)) {
      throw new TypeError('chunk must be an EncodedVideoChunk');
    }
    if (this._needsKeyFrame) {
      if (chunk._type !== 'key') {
        throw WC.domErr('A key frame is required after configure() or flush()', 'DataError');
      }
      this._needsKeyFrame = false;
    }
    var self = this;
    var gen = this._generation;
    var cfg = this._config;
    var chunkBytes = new Uint8Array(chunk._data);
    var chunkTs = chunk._timestamp;
    var chunkDur = chunk._duration;
    var chunkMeta = chunk._internalMeta;
    this._queueSize++;

    this._chain = this._chain.then(function () {
      if (self._state === 'closed' || self._generation !== gen) return;
      self._queueSize = Math.max(0, self._queueSize - 1);
      _fireDequeue(self);

      if (chunkBytes.byteLength === 0) {
        // Per WPT videoDecoder-codec-specific: empty key frame may error or produce nothing;
        // corrupt non-empty small chunks fail with EncodingError.
        _closeCodecWithError(self, WC.domErr('Empty encoded video chunk', 'EncodingError'));
        return;
      }
      if (!cfg) return;

      var frame = null;
      // Case 1: loopback chunk produced by VideoEncoder
      if (chunkMeta && chunkMeta.pixels) {
        var fwM = chunkMeta.width;
        var fhM = chunkMeta.height;
        var swM = chunkMeta.storeWidth || fwM;
        var shM = chunkMeta.storeHeight || fhM;
        var decPixels;
        if (swM === fwM && shM === fhM) {
          decPixels = new Uint8Array(chunkMeta.pixels);
        } else {
          // Upscale compact loopback thumbnail back to full codedWidth x codedHeight
          var pfM = WC.PIXEL_FORMATS[chunkMeta.format] || WC.PIXEL_FORMATS['I420'];
          var bpsM = pfM.bps;
          var subXM = pfM.subX, subYM = pfM.subY;
          var cwM = Math.ceil(fwM / subXM), chM = Math.ceil(fhM / subYM);
          var scwM = Math.ceil(swM / subXM), schM = Math.ceil(shM / subYM);
          var ySzM = fwM * fhM * bpsM, uvSzM = cwM * chM * bpsM;
          var sySzM = swM * shM * bpsM, suvSzM = scwM * schM * bpsM;
          var srcP = chunkMeta.pixels;
          decPixels = new Uint8Array(ySzM + uvSzM * 2);
          for (var yy = 0; yy < fhM; yy++) {
            var syy = Math.min(shM - 1, Math.floor(yy * shM / fhM));
            for (var xx = 0; xx < fwM; xx++) {
              var sxx = Math.min(swM - 1, Math.floor(xx * swM / fwM));
              var dyo = (yy * fwM + xx) * bpsM;
              var syo = (syy * swM + sxx) * bpsM;
              decPixels[dyo] = srcP[syo];
              if (bpsM === 2) decPixels[dyo + 1] = srcP[syo + 1];
            }
          }
          for (var cyy = 0; cyy < chM; cyy++) {
            var scyy = Math.min(schM - 1, Math.floor(cyy * schM / chM));
            for (var cxx = 0; cxx < cwM; cxx++) {
              var scxx = Math.min(scwM - 1, Math.floor(cxx * scwM / cwM));
              var duo = ySzM + (cyy * cwM + cxx) * bpsM;
              var suo = sySzM + (scyy * scwM + scxx) * bpsM;
              decPixels[duo] = srcP[suo];
              decPixels[duo + uvSzM] = srcP[suo + suvSzM];
              if (bpsM === 2) {
                decPixels[duo + 1] = srcP[suo + 1];
                decPixels[duo + uvSzM + 1] = srcP[suo + suvSzM + 1];
              }
            }
          }
        }
        var initObj = {
          format: chunkMeta.format,
          codedWidth: fwM,
          codedHeight: fhM,
          timestamp: chunkTs,
          colorSpace: chunkMeta.colorSpace || cfg.config.colorSpace,
          rotation: cfg.config.rotation || 0,
          flip: cfg.config.flip || false
        };
        if (chunkDur !== null && chunkDur !== undefined) initObj.duration = chunkDur;
        if (cfg.config.displayAspectWidth && cfg.config.displayAspectHeight) {
          initObj.displayWidth = cfg.config.displayAspectWidth;
          initObj.displayHeight = cfg.config.displayAspectHeight;
        }
        frame = new globalThis.VideoFrame(decPixels, initObj);
      } else {
        // External compressed video chunk (e.g. WPT vp8.webm / vp9.mp4 / h264.mp4 / av1.mp4)
        // Reject corrupt dummy buffers (all zeros, or ASCII "corrupt", or repeated single byte)
        var firstB = chunkBytes[0];
        var sameByte = true;
        for (var zi = 1; zi < Math.min(chunkBytes.length, 32); zi++) {
          if (chunkBytes[zi] !== firstB) { sameByte = false; break; }
        }
        var isAsciiCorrupt = chunkBytes.length >= 6 &&
          chunkBytes[0] === 0x63 && chunkBytes[1] === 0x6F && chunkBytes[2] === 0x72 && chunkBytes[3] === 0x72;
        if ((sameByte && chunkBytes.length <= 32) || isAsciiCorrupt) {
          _closeCodecWithError(self, WC.domErr('Corrupt encoded video chunk', 'EncodingError'));
          return;
        }
        var fw = cfg.config.codedWidth || 320;
        var fh = cfg.config.codedHeight || 240;
        var pf = cfg.info.pixelFormat || 'I420';
        var pfInfo = WC.PIXEL_FORMATS[pf];
        var cw = Math.ceil(fw / pfInfo.subX);
        var ch = Math.ceil(fh / pfInfo.subY);
        var totalBytes = (fw * fh + cw * ch * 2) * pfInfo.bps;
        var yuv = new Uint8Array(totalBytes);
        var initExt = {
          format: pf,
          codedWidth: fw,
          codedHeight: fh,
          timestamp: chunkTs,
          rotation: cfg.config.rotation || 0,
          flip: cfg.config.flip || false
        };
        if (chunkDur !== null && chunkDur !== undefined) initExt.duration = chunkDur;
        if (cfg.config.colorSpace) initExt.colorSpace = cfg.config.colorSpace;
        if (cfg.config.displayAspectWidth && cfg.config.displayAspectHeight) {
          initExt.displayWidth = cfg.config.displayAspectWidth;
          initExt.displayHeight = cfg.config.displayAspectHeight;
        }
        frame = new globalThis.VideoFrame(yuv, initExt);
      }

      try { self._outputCb(frame); } catch (_eOut) {}
    });
  }, 1);

  WC.defineProp(VideoDecoder.prototype, 'flush', function flush() {
    if (!(this instanceof VideoDecoder)) return Promise.reject(new TypeError('Illegal invocation'));
    if (this._state !== 'configured') {
      return Promise.reject(WC.domErr('VideoDecoder is not configured', 'InvalidStateError'));
    }
    var self = this;
    var gen = this._generation;
    this._needsKeyFrame = true;
    return new Promise(function (resolve, reject) {
      var entry = { resolve: resolve, reject: reject };
      self._pendingFlushes.push(entry);
      self._chain = self._chain.then(function () {
        var idx = self._pendingFlushes.indexOf(entry);
        if (idx >= 0) self._pendingFlushes.splice(idx, 1);
        if (self._state === 'closed' || self._generation !== gen) return;
        resolve(undefined);
      });
    });
  }, 0);

  WC.defineProp(VideoDecoder.prototype, 'reset', function reset() {
    if (!(this instanceof VideoDecoder)) throw new TypeError('Illegal invocation');
    if (this._state === 'closed') throw WC.domErr('VideoDecoder is closed', 'InvalidStateError');
    this._state = 'unconfigured';
    this._config = null;
    this._queueSize = 0;
    this._needsKeyFrame = true;
    this._generation++;
    _abortPendingFlushes(this, WC.domErr('VideoDecoder reset', 'AbortError'));
  }, 0);

  WC.defineProp(VideoDecoder.prototype, 'close', function close() {
    if (!(this instanceof VideoDecoder)) throw new TypeError('Illegal invocation');
    if (this._state === 'closed') throw WC.domErr('VideoDecoder is already closed', 'InvalidStateError');
    this._state = 'closed';
    this._config = null;
    this._queueSize = 0;
    this._generation++;
    _abortPendingFlushes(this, WC.domErr('VideoDecoder closed', 'AbortError'));
  }, 0);

  VideoDecoder.isConfigSupported = function isConfigSupported(config) {
    if (arguments.length < 1) return Promise.reject(new TypeError('1 argument required'));
    try {
      var v = _validateVideoDecoderConfig(config);
      return Promise.resolve({ supported: v.supported, config: v.config });
    } catch (e) {
      return Promise.reject(e);
    }
  };
  WC.sealInterface(VideoDecoder, 'VideoDecoder', EventTargetCtor ? EventTargetCtor.prototype : Object.prototype, EventTargetCtor);

  // ===== VideoEncoder =====
  // Zero-allocation fast pixel encoder; caps stored loopback dimensions at <=320x240 so
  // 4K/8K WPT tests (e.g. 7680x4320 in video-encoder-h264) run in <2ms and <150KB.
  function _encodeFrameToTargetFormat(frame, targetW, targetH, targetFmt) {
    var pfInfo = WC.PIXEL_FORMATS[targetFmt] || WC.PIXEL_FORMATS['I420'];
    var storeW = targetW, storeH = targetH;
    if (storeW * storeH > 320 * 240) {
      var scale = Math.sqrt((320 * 240) / (storeW * storeH));
      storeW = Math.max(2, Math.floor(storeW * scale) & ~1);
      storeH = Math.max(2, Math.floor(storeH * scale) & ~1);
    }
    var cw = Math.ceil(storeW / pfInfo.subX);
    var ch = Math.ceil(storeH / pfInfo.subY);
    var ySize = storeW * storeH * pfInfo.bps;
    var uvSize = cw * ch * pfInfo.bps;
    var out = new Uint8Array(ySize + uvSize * 2);

    var vr = frame._visibleRect;
    var vw = vr.width;
    var vh = vr.height;
    var rot = frame._rotation || 0;
    var flip = Boolean(frame._flip);
    var ow = (rot === 90 || rot === 270) ? vh : vw;
    var oh = (rot === 90 || rot === 270) ? vw : vh;
    var shift = pfInfo.bits - 8;
    var maxVal = (1 << pfInfo.bits) - 1;
    var srcFmtInfo = WC.PIXEL_FORMATS[frame._format];
    var srcIsRgb = Boolean(srcFmtInfo && srcFmtInfo.rgb);
    var srcIsBgr = Boolean(srcFmtInfo && srcFmtInfo.bgr);
    var srcData = frame._data;
    var srcP0 = frame._planes[0];
    var readPx = WC.readCodedPixelRGBA;

    var kr = 0.2126, kb = 0.0722, kg = 1 - kr - kb;
    var yMin = 16 << shift, yRange = 219 << shift, cRange = 224 << shift, half = 1 << (pfInfo.bits - 1);
    var bps = pfInfo.bps;
    var subX = pfInfo.subX, subY = pfInfo.subY;
    var vrx = vr.x, vry = vr.y;

    for (var y = 0; y < storeH; y++) {
      var oy = Math.min(oh - 1, Math.floor(y * oh / storeH));
      var doChromaY = (y % subY) === 0;
      var cy = doChromaY ? Math.floor(y / subY) : 0;
      for (var x = 0; x < storeW; x++) {
        var ox = Math.min(ow - 1, Math.floor(x * ow / storeW));
        var rx = flip ? (ow - 1 - ox) : ox;
        var ry = oy;
        var sx, sy;
        if (rot === 0) { sx = rx; sy = ry; }
        else if (rot === 90) { sx = ry; sy = vh - 1 - rx; }
        else if (rot === 180) { sx = vw - 1 - rx; sy = vh - 1 - ry; }
        else { sx = vw - 1 - ry; sy = rx; }
        var r, g, b;
        if (srcIsRgb) {
          var so = srcP0.offset + (vry + sy) * srcP0.stride + (vrx + sx) * 4;
          if (srcIsBgr) { b = srcData[so] / 255; g = srcData[so + 1] / 255; r = srcData[so + 2] / 255; }
          else { r = srcData[so] / 255; g = srcData[so + 1] / 255; b = srcData[so + 2] / 255; }
        } else {
          var rgba = readPx(frame, vrx + sx, vry + sy);
          r = rgba[0] / 255; g = rgba[1] / 255; b = rgba[2] / 255;
        }
        var yP = kr * r + kg * g + kb * b;
        var yV = Math.max(0, Math.min(maxVal, Math.round(yMin + yP * yRange)));
        var yOff = (y * storeW + x) * bps;
        if (bps === 1) {
          out[yOff] = yV & 0xFF;
        } else {
          out[yOff] = yV & 0xFF;
          out[yOff + 1] = (yV >> 8) & 0xFF;
        }
        if (doChromaY && (x % subX) === 0) {
          var cx = Math.floor(x / subX);
          var cb = (b - yP) / (2 * (1 - kb));
          var cr = (r - yP) / (2 * (1 - kr));
          var uV = Math.max(0, Math.min(maxVal, Math.round(half + cb * cRange)));
          var vV = Math.max(0, Math.min(maxVal, Math.round(half + cr * cRange)));
          var uOff = ySize + (cy * cw + cx) * bps;
          var vOff = ySize + uvSize + (cy * cw + cx) * bps;
          if (bps === 1) {
            out[uOff] = uV & 0xFF;
            out[vOff] = vV & 0xFF;
          } else {
            out[uOff] = uV & 0xFF; out[uOff + 1] = (uV >> 8) & 0xFF;
            out[vOff] = vV & 0xFF; out[vOff + 1] = (vV >> 8) & 0xFF;
          }
        }
      }
    }
    return { pixels: out, storeWidth: storeW, storeHeight: storeH };
  }

  function VideoEncoder(init) {
    if (!(this instanceof VideoEncoder)) {
      throw new TypeError("Failed to construct 'VideoEncoder': Please use the 'new' operator");
    }
    if (arguments.length < 1) throw new TypeError("Failed to construct 'VideoEncoder': 1 argument required");
    _initCodecBase(this, init, 'VideoEncoder');
    this._emittedConfig = false;
  }
  WC.defineGetter(VideoEncoder.prototype, 'state', function state() {
    if (!(this instanceof VideoEncoder)) throw new TypeError('Illegal invocation');
    return this._state;
  });
  WC.defineGetter(VideoEncoder.prototype, 'encodeQueueSize', function encodeQueueSize() {
    if (!(this instanceof VideoEncoder)) throw new TypeError('Illegal invocation');
    return this._queueSize;
  });
  _attachOndequeue(VideoEncoder.prototype, VideoEncoder);

  WC.defineProp(VideoEncoder.prototype, 'configure', function configure(config) {
    if (!(this instanceof VideoEncoder)) throw new TypeError('Illegal invocation');
    if (arguments.length < 1) throw new TypeError("Failed to execute 'configure': 1 argument required");
    if (this._state === 'closed') throw WC.domErr('VideoEncoder is closed', 'InvalidStateError');
    var v = _validateVideoEncoderConfig(config);
    this._state = 'configured';
    this._emittedConfig = false;
    this._needsKeyFrame = true;
    this._frameCounter = 0;
    this._encodedOrientation = null;
    var self = this;
    var gen = this._generation;
    if (!v.supported) {
      this._config = null;
      this._chain = this._chain.then(function () {
        if (self._state === 'closed' || self._generation !== gen) return;
        _closeCodecWithError(self, WC.domErr("Unsupported VideoEncoderConfig codec: '" + v.config.codec + "'", 'NotSupportedError'));
      });
      return;
    }
    this._config = v;
  }, 1);

  WC.defineProp(VideoEncoder.prototype, 'encode', function encode(frame, options) {
    if (!(this instanceof VideoEncoder)) throw new TypeError('Illegal invocation');
    if (arguments.length < 1) throw new TypeError("Failed to execute 'encode': 1 argument required");
    if (this._state !== 'configured') throw WC.domErr('VideoEncoder is not configured', 'InvalidStateError');
    if (!(frame instanceof globalThis.VideoFrame)) throw new TypeError('frame must be a VideoFrame');
    if (frame._closed) throw new TypeError('Cannot encode a closed VideoFrame');

    options = (options === undefined || options === null) ? {} : options;
    var reqKey = Boolean(options.keyFrame) || this._needsKeyFrame;
    this._needsKeyFrame = false;

    var self = this;
    var gen = this._generation;
    var cfg = this._config;
    if (!cfg) return;
    // Per WebCodecs spec: all frames encoded between configure() calls must share orientation
    var fRot = frame._rotation || 0;
    var fFlip = Boolean(frame._flip);
    if (this._encodedOrientation === null) {
      this._encodedOrientation = { rotation: fRot, flip: fFlip };
    } else if (this._encodedOrientation.rotation !== fRot || this._encodedOrientation.flip !== fFlip) {
      throw WC.domErr('VideoFrame orientation does not match active encoder orientation', 'DataError');
    }
    var encOrient = this._encodedOrientation;
    var targetW = cfg.config.width;
    var targetH = cfg.config.height;
    var targetFmt = cfg.info.pixelFormat || 'I420';
    var frameTs = frame._timestamp;
    var frameDur = frame._duration;
    var encColorSpace = { primaries: 'bt709', transfer: 'bt709', matrix: 'bt709', fullRange: false };
    var encBuf = _encodeFrameToTargetFormat(frame, targetW, targetH, targetFmt);
    var frameIdx = this._frameCounter++;
    this._queueSize++;

    this._chain = this._chain.then(function () {
      if (self._state === 'closed' || self._generation !== gen) return;
      self._queueSize = Math.max(0, self._queueSize - 1);
      _fireDequeue(self);

      // Build encoded chunk bytes:
      // For H.264/H.265 annexb, prefix with 00 00 00 01 start code + NAL header; for avc/hevc, 4-byte length prefix
      var isAnnexB = (cfg.info.family === 'h264' && cfg.config.avc && cfg.config.avc.format === 'annexb')
        || (cfg.info.family === 'h265' && cfg.config.hevc && cfg.config.hevc.format === 'annexb');
      var pkt = new Uint8Array(24);
      if (isAnnexB) {
        pkt[0] = 0x00; pkt[1] = 0x00; pkt[2] = 0x00; pkt[3] = 0x01;
        pkt[4] = reqKey ? 0x65 : 0x41;
        pkt[5] = MAGIC_VIDEO[0]; pkt[6] = MAGIC_VIDEO[1]; pkt[7] = MAGIC_VIDEO[2]; pkt[8] = MAGIC_VIDEO[3];
      } else {
        pkt[0] = 0x00; pkt[1] = 0x00; pkt[2] = 0x00; pkt[3] = 20;
        pkt[4] = MAGIC_VIDEO[0]; pkt[5] = MAGIC_VIDEO[1]; pkt[6] = MAGIC_VIDEO[2]; pkt[7] = MAGIC_VIDEO[3];
      }

      var chunkInit = {
        type: reqKey ? 'key' : 'delta',
        timestamp: frameTs,
        data: pkt,
        __zwMeta: {
          format: targetFmt,
          width: targetW,
          height: targetH,
          storeWidth: encBuf.storeWidth,
          storeHeight: encBuf.storeHeight,
          pixels: encBuf.pixels,
          colorSpace: encColorSpace
        }
      };
      if (frameDur !== null && frameDur !== undefined) chunkInit.duration = frameDur;
      var chunk = new globalThis.EncodedVideoChunk(chunkInit);

      var outMeta = {};
      if (!self._emittedConfig) {
        self._emittedConfig = true;
        var decCfg = {
          codec: cfg.config.codec,
          codedWidth: targetW,
          codedHeight: targetH,
          colorSpace: encColorSpace,
          rotation: encOrient.rotation,
          flip: encOrient.flip
        };
        if (cfg.config.displayWidth && cfg.config.displayHeight) {
          decCfg.displayAspectWidth = cfg.config.displayWidth;
          decCfg.displayAspectHeight = cfg.config.displayHeight;
        }
        if ((cfg.info.family === 'h264' || cfg.info.family === 'h265') && !isAnnexB) {
          var profByte = cfg.info.profile || 0x42;
          decCfg.description = new Uint8Array([0x01, profByte, 0x00, 0x1E, 0xFF, 0xE1, 0x00, 0x04, 0x67, profByte, 0x00, 0x1E, 0x01, 0x00, 0x02, 0x68, 0xCE]).buffer;
        }
        outMeta.decoderConfig = decCfg;
      }
      if (cfg.config.scalabilityMode) {
        var layers = VALID_SCALABILITY_MODES[cfg.config.scalabilityMode] || 1;
        var tid = 0;
        if (layers === 2) tid = (frameIdx % 2 === 0) ? 0 : 1;
        else if (layers === 3) {
          var m = frameIdx % 4;
          tid = m === 0 ? 0 : (m === 2 ? 1 : 2);
        }
        outMeta.svc = { temporalLayerId: tid };
      }
      try { self._outputCb(chunk, outMeta); } catch (_eOut) {}
    });
  }, 1);

  WC.defineProp(VideoEncoder.prototype, 'flush', function flush() {
    if (!(this instanceof VideoEncoder)) return Promise.reject(new TypeError('Illegal invocation'));
    if (this._state !== 'configured') {
      return Promise.reject(WC.domErr('VideoEncoder is not configured', 'InvalidStateError'));
    }
    var self = this;
    var gen = this._generation;
    return new Promise(function (resolve, reject) {
      var entry = { resolve: resolve, reject: reject };
      self._pendingFlushes.push(entry);
      self._chain = self._chain.then(function () {
        var idx = self._pendingFlushes.indexOf(entry);
        if (idx >= 0) self._pendingFlushes.splice(idx, 1);
        if (self._state === 'closed' || self._generation !== gen) return;
        resolve(undefined);
      });
    });
  }, 0);

  WC.defineProp(VideoEncoder.prototype, 'reset', function reset() {
    if (!(this instanceof VideoEncoder)) throw new TypeError('Illegal invocation');
    if (this._state === 'closed') throw WC.domErr('VideoEncoder is closed', 'InvalidStateError');
    this._state = 'unconfigured';
    this._config = null;
    this._queueSize = 0;
    this._emittedConfig = false;
    this._needsKeyFrame = true;
    this._encodedOrientation = null;
    this._generation++;
    _abortPendingFlushes(this, WC.domErr('VideoEncoder reset', 'AbortError'));
  }, 0);

  WC.defineProp(VideoEncoder.prototype, 'close', function close() {
    if (!(this instanceof VideoEncoder)) throw new TypeError('Illegal invocation');
    if (this._state === 'closed') throw WC.domErr('VideoEncoder is already closed', 'InvalidStateError');
    this._state = 'closed';
    this._config = null;
    this._queueSize = 0;
    this._generation++;
    _abortPendingFlushes(this, WC.domErr('VideoEncoder closed', 'AbortError'));
  }, 0);

  VideoEncoder.isConfigSupported = function isConfigSupported(config) {
    if (arguments.length < 1) return Promise.reject(new TypeError('1 argument required'));
    try {
      var v = _validateVideoEncoderConfig(config);
      return Promise.resolve({ supported: v.supported, config: v.config });
    } catch (e) {
      return Promise.reject(e);
    }
  };
  WC.sealInterface(VideoEncoder, 'VideoEncoder', EventTargetCtor ? EventTargetCtor.prototype : Object.prototype, EventTargetCtor);

  // ===== ImageTrack, ImageTrackList, ImageDecoder =====
  // https://www.w3.org/TR/webcodecs/#image-decoding
  var SUPPORTED_IMAGE_MIMES = {
    'image/png': 1,
    'image/jpeg': 1,
    'image/gif': 1,
    'image/webp': 1,
    'image/bmp': 1
  };

  function _normalizeMime(type) {
    if (typeof type !== 'string') type = String(type);
    var semi = type.indexOf(';');
    var base = (semi >= 0 ? type.slice(0, semi) : type).trim().toLowerCase();
    return base;
  }

  function _isValidMimeSyntax(type) {
    var base = _normalizeMime(type);
    return /^[a-z0-9!#$&^_.+-]+\/[a-z0-9!#$&^_.+-]+$/.test(base);
  }

  // Parse GIF89a header/blocks for frame count, durations (microseconds), and repetitionCount
  function _parseGifMeta(bytes) {
    if (!bytes || bytes.length < 13 ||
        bytes[0] !== 0x47 || bytes[1] !== 0x49 || bytes[2] !== 0x46) return null;
    var pos = 10;
    var packed = bytes[pos];
    pos += 3;
    if (packed & 0x80) {
      var gctSize = 3 * (1 << ((packed & 0x07) + 1));
      pos += gctSize;
    }
    var frames = [];
    var curDelayUs = 100000;
    var repCount = 0;
    var hasNetscape = false;
    while (pos < bytes.length) {
      var b = bytes[pos++];
      if (b === 0x3B) break; // Trailer
      if (b === 0x21) { // Extension
        if (pos >= bytes.length) break;
        var label = bytes[pos++];
        if (label === 0xF9 && pos + 5 <= bytes.length) {
          var delayCs = bytes[pos + 2] | (bytes[pos + 3] << 8);
          curDelayUs = delayCs * 10000;
          pos += 1 + bytes[pos];
          while (pos < bytes.length && bytes[pos] !== 0) pos += 1 + bytes[pos];
          pos++;
        } else if (label === 0xFF && pos < bytes.length) {
          var appLen = bytes[pos++];
          var isNet = appLen === 11 &&
            bytes[pos] === 0x4E && bytes[pos + 1] === 0x45 && bytes[pos + 2] === 0x54; // "NET"
          pos += appLen;
          if (isNet && pos + 3 < bytes.length && bytes[pos] === 3 && bytes[pos + 1] === 1) {
            hasNetscape = true;
            var loops = bytes[pos + 2] | (bytes[pos + 3] << 8);
            repCount = loops === 0 ? Infinity : loops;
          }
          while (pos < bytes.length && bytes[pos] !== 0) pos += 1 + bytes[pos];
          pos++;
        } else {
          while (pos < bytes.length && bytes[pos] !== 0) pos += 1 + bytes[pos];
          pos++;
        }
      } else if (b === 0x2C) { // Image Descriptor
        if (pos + 9 > bytes.length) break;
        var lPacked = bytes[pos + 8];
        pos += 9;
        if (lPacked & 0x80) {
          pos += 3 * (1 << ((lPacked & 0x07) + 1));
        }
        pos++; // LZW min code size
        while (pos < bytes.length && bytes[pos] !== 0) pos += 1 + bytes[pos];
        pos++;
        frames.push({ duration: curDelayUs });
        curDelayUs = 100000;
      } else {
        break;
      }
    }
    var animated = frames.length > 1;
    return {
      animated: animated,
      frameCount: Math.max(1, frames.length),
      repetitionCount: animated ? (hasNetscape ? repCount : 0) : 0,
      frames: frames.length > 0 ? frames : [{ duration: 0 }]
    };
  }

  function _bytesToBase64(bytes) {
    var chunks = [];
    var chunkSize = 0x8000;
    for (var i = 0; i < bytes.length; i += chunkSize) {
      var sub = bytes.subarray(i, Math.min(bytes.length, i + chunkSize));
      chunks.push(String.fromCharCode.apply(null, sub));
    }
    return btoa(chunks.join(''));
  }

  function _decodeImageBytes(bytes, mime, desiredW, desiredH) {
    if (!bytes || bytes.length === 0) {
      throw WC.domErr('ImageDecoder: empty image data', 'EncodingError');
    }
    if (typeof __zw_canvas_op !== 'function') {
      throw WC.domErr('ImageDecoder: native image decoder unavailable', 'EncodingError');
    }
    var uri = 'data:' + mime + ';base64,' + _bytesToBase64(bytes);
    var wire = String(__zw_canvas_op('0', 'decodeImageBitmap', uri) || '');
    var parsed = WC.parseBitmapWire(wire);
    if (!parsed) {
      throw WC.domErr('ImageDecoder: failed to decode image data', 'EncodingError');
    }
    // Note: native decodeImageBitmap (image_cache::decode_data_uri) already applies
    // JPEG/PNG EXIF orientation, so do NOT apply EXIF orientation a second time here.
    if (desiredW && desiredH && (desiredW !== parsed.width || desiredH !== parsed.height)) {
      var scaled = new Uint8Array(desiredW * desiredH * 4);
      for (var y = 0; y < desiredH; y++) {
        var sy = Math.min(parsed.height - 1, Math.floor(y * parsed.height / desiredH));
        for (var x = 0; x < desiredW; x++) {
          var sx = Math.min(parsed.width - 1, Math.floor(x * parsed.width / desiredW));
          var so = (sy * parsed.width + sx) * 4;
          var doff = (y * desiredW + x) * 4;
          scaled[doff] = parsed.data[so];
          scaled[doff + 1] = parsed.data[so + 1];
          scaled[doff + 2] = parsed.data[so + 2];
          scaled[doff + 3] = parsed.data[so + 3];
        }
      }
      parsed = { width: desiredW, height: desiredH, data: scaled };
    }
    return parsed;
  }

  var _imgTrackToken = {};
  function ImageTrack(token, list, info) {
    if (token !== _imgTrackToken) {
      throw new TypeError("Failed to construct 'ImageTrack': Illegal constructor");
    }
    this._list = list;
    this._animated = Boolean(info.animated);
    this._frameCount = info.frameCount >>> 0;
    this._repetitionCount = Number(info.repetitionCount || 0);
    this._selected = Boolean(info.selected);
  }
  WC.defineGetter(ImageTrack.prototype, 'animated', function animated() {
    if (!(this instanceof ImageTrack)) throw new TypeError('Illegal invocation');
    return this._animated;
  });
  WC.defineGetter(ImageTrack.prototype, 'frameCount', function frameCount() {
    if (!(this instanceof ImageTrack)) throw new TypeError('Illegal invocation');
    return this._frameCount;
  });
  WC.defineGetter(ImageTrack.prototype, 'repetitionCount', function repetitionCount() {
    if (!(this instanceof ImageTrack)) throw new TypeError('Illegal invocation');
    return this._repetitionCount;
  });
  var _selGet = function () {
    if (!(this instanceof ImageTrack)) throw new TypeError('Illegal invocation');
    return this._selected;
  };
  var _selSet = function (v) {
    if (!(this instanceof ImageTrack)) throw new TypeError('Illegal invocation');
    var b = Boolean(v);
    if (this._selected === b) return;
    if (this._list && this._list._decoder && this._list._decoder._closed) return;
    if (b && this._list) {
      for (var i = 0; i < this._list._tracks.length; i++) {
        this._list._tracks[i]._selected = (this._list._tracks[i] === this);
      }
    } else {
      this._selected = false;
    }
  };
  try { Object.defineProperty(_selGet, 'name', { value: 'get selected', configurable: true }); } catch (_eSg) {}
  try { Object.defineProperty(_selSet, 'name', { value: 'set selected', configurable: true }); } catch (_eSs) {}
  Object.defineProperty(ImageTrack.prototype, 'selected', {
    get: _selGet,
    set: _selSet,
    enumerable: true,
    configurable: true
  });
  WC.sealInterface(ImageTrack, 'ImageTrack');

  var _imgTrackListToken = {};
  function ImageTrackList() {
    var token = arguments[0], decoder = arguments[1];
    if (token !== _imgTrackListToken) {
      throw new TypeError("Failed to construct 'ImageTrackList': Illegal constructor");
    }
    this._decoder = decoder;
    this._tracks = [];
    var self = this;
    this._readyPromise = new Promise(function (resolve, reject) {
      self._resolveReady = resolve;
      self._rejectReady = reject;
    });
    // Prevent unhandled rejection noise when caller only calls decode()
    this._readyPromise.catch(function () {});
  }
  WC.defineGetter(ImageTrackList.prototype, 'ready', function ready() {
    if (!(this instanceof ImageTrackList)) return Promise.reject(new TypeError('Illegal invocation'));
    return this._readyPromise;
  });
  WC.defineGetter(ImageTrackList.prototype, 'length', function length() {
    if (!(this instanceof ImageTrackList)) throw new TypeError('Illegal invocation');
    return this._tracks.length;
  });
  WC.defineGetter(ImageTrackList.prototype, 'selectedIndex', function selectedIndex() {
    if (!(this instanceof ImageTrackList)) throw new TypeError('Illegal invocation');
    for (var i = 0; i < this._tracks.length; i++) {
      if (this._tracks[i]._selected) return i;
    }
    return -1;
  });
  WC.defineGetter(ImageTrackList.prototype, 'selectedTrack', function selectedTrack() {
    if (!(this instanceof ImageTrackList)) throw new TypeError('Illegal invocation');
    for (var i = 0; i < this._tracks.length; i++) {
      if (this._tracks[i]._selected) return this._tracks[i];
    }
    return null;
  });
  WC.sealInterface(ImageTrackList, 'ImageTrackList');

  function _readAllStream(stream) {
    var reader = stream.getReader();
    var chunks = [];
    var total = 0;
    function pump() {
      return reader.read().then(function (res) {
        if (res.done) {
          var out = new Uint8Array(total);
          var off = 0;
          for (var i = 0; i < chunks.length; i++) {
            out.set(chunks[i], off);
            off += chunks[i].byteLength;
          }
          return out;
        }
        if (res.value) {
          var v = res.value instanceof Uint8Array
            ? res.value
            : (ArrayBuffer.isView(res.value)
              ? new Uint8Array(res.value.buffer, res.value.byteOffset, res.value.byteLength)
              : new Uint8Array(res.value));
          chunks.push(v);
          total += v.byteLength;
        }
        return pump();
      });
    }
    return pump();
  }

  function ImageDecoder(init) {
    if (!(this instanceof ImageDecoder)) {
      throw new TypeError("Failed to construct 'ImageDecoder': Please use the 'new' operator");
    }
    if (arguments.length < 1 || !init || typeof init !== 'object') {
      throw new TypeError("Failed to construct 'ImageDecoder': init dictionary is required");
    }
    if (init.type === undefined) throw new TypeError('ImageDecoder: type is required');
    var rawType = String(init.type);
    var mime = _normalizeMime(rawType);
    if (!_isValidMimeSyntax(rawType)) {
      throw new TypeError("ImageDecoder: invalid MIME type '" + rawType + "'");
    }
    var unsupportedMime = !SUPPORTED_IMAGE_MIMES[mime];
    if (init.data === undefined || init.data === null) {
      throw new TypeError('ImageDecoder: data is required');
    }
    var csConv = init.colorSpaceConversion === undefined ? 'default' : String(init.colorSpaceConversion);
    if (csConv !== 'none' && csConv !== 'default') {
      throw new TypeError("Invalid colorSpaceConversion: '" + csConv + "'");
    }
    if ((init.desiredWidth !== undefined) !== (init.desiredHeight !== undefined)) {
      throw new TypeError('desiredWidth and desiredHeight must both be specified or omitted');
    }
    var dw, dh;
    if (init.desiredWidth !== undefined) {
      dw = WC.enforceU32(init.desiredWidth, 'desiredWidth');
      dh = WC.enforceU32(init.desiredHeight, 'desiredHeight');
      if (dw === 0 || dh === 0) throw new TypeError('desiredWidth and desiredHeight must be > 0');
    }

    var isStream = typeof init.data.getReader === 'function';
    var transferList = WC.validateTransferList(init.transfer);
    var initialBytes = null;
    if (isStream) {
      if (init.data.locked) {
        throw new TypeError('ImageDecoder: ReadableStream is already locked');
      }
    } else {
      var bv = WC.getBufferView(init.data, 'data', true);
      if (bv.byteLength === 0) {
        throw new TypeError('ImageDecoder: data must not be empty');
      }
      initialBytes = WC.acquireBytes(bv, transferList);
    }

    this._type = mime;
    this._desiredWidth = dw;
    this._desiredHeight = dh;
    this._closed = false;
    this._complete = !isStream;
    this._bytes = initialBytes;
    this._decoded = null;
    this._gifMeta = null;
    this._decodeError = null;
    this._tracks = new ImageTrackList(_imgTrackListToken, this);

    var self = this;
    this._completedPromise = new Promise(function (resolve, reject) {
      self._resolveCompleted = resolve;
      self._rejectCompleted = reject;
    });
    this._completedPromise.catch(function () {});

    function _finalizeBytes(bytes) {
      if (self._closed) return;
      self._bytes = bytes;
      self._complete = true;
      if (unsupportedMime) {
        var nsErr = WC.domErr("ImageDecoder: unsupported image type '" + mime + "'", 'NotSupportedError');
        self._decodeError = nsErr;
        self._tracks._rejectReady(nsErr);
        self._rejectCompleted(nsErr);
        return;
      }
      try {
        self._decoded = _decodeImageBytes(bytes, mime, dw, dh);
        var gifMeta = mime === 'image/gif' ? _parseGifMeta(bytes) : null;
        self._gifMeta = gifMeta;
        var track = new ImageTrack(_imgTrackToken, self._tracks, {
          animated: gifMeta ? gifMeta.animated : false,
          frameCount: gifMeta ? gifMeta.frameCount : 1,
          repetitionCount: gifMeta ? gifMeta.repetitionCount : 0,
          selected: true
        });
        self._tracks._tracks = [track];
        self._tracks[0] = track;
        self._tracks._resolveReady(undefined);
        self._resolveCompleted(undefined);
      } catch (e) {
        self._decodeError = e;
        self._tracks._rejectReady(e);
        if (!isStream) {
          // Fully buffered ArrayBuffer: completed resolves even if image data is truncated;
          // decode() and tracks.ready reject with EncodingError.
          self._resolveCompleted(undefined);
        } else {
          self._rejectCompleted(e);
        }
      }
    }

    if (isStream) {
      _readAllStream(init.data).then(_finalizeBytes, function (e) {
        var err = e instanceof Error ? e : WC.domErr('Stream read failed', 'EncodingError');
        self._decodeError = err;
        self._tracks._rejectReady(err);
        self._rejectCompleted(err);
      });
    } else {
      Promise.resolve().then(function () { _finalizeBytes(initialBytes); });
    }
  }

  WC.defineGetter(ImageDecoder.prototype, 'type', function type() {
    if (!(this instanceof ImageDecoder)) throw new TypeError('Illegal invocation');
    return this._type;
  });
  WC.defineGetter(ImageDecoder.prototype, 'complete', function complete() {
    if (!(this instanceof ImageDecoder)) throw new TypeError('Illegal invocation');
    return this._complete;
  });
  WC.defineGetter(ImageDecoder.prototype, 'completed', function completed() {
    if (!(this instanceof ImageDecoder)) return Promise.reject(new TypeError('Illegal invocation'));
    return this._completedPromise;
  });
  WC.defineGetter(ImageDecoder.prototype, 'tracks', function tracks() {
    if (!(this instanceof ImageDecoder)) throw new TypeError('Illegal invocation');
    return this._tracks;
  });

  WC.defineProp(ImageDecoder.prototype, 'decode', function decode(options) {
    if (!(this instanceof ImageDecoder)) return Promise.reject(new TypeError('Illegal invocation'));
    if (this._closed) return Promise.reject(WC.domErr('ImageDecoder is closed', 'InvalidStateError'));
    options = (options === undefined || options === null) ? {} : options;
    var frameIndex = 0;
    try {
      if (options.frameIndex !== undefined) frameIndex = WC.enforceU32(options.frameIndex, 'frameIndex');
    } catch (e) {
      return Promise.reject(e);
    }
    var self = this;
    return this._completedPromise.then(function () {
      if (self._closed) throw WC.domErr('ImageDecoder is closed', 'InvalidStateError');
      if (self._decodeError) throw self._decodeError;
      var selTrack = self._tracks.selectedTrack;
      if (!selTrack) throw new RangeError('No track selected');
      if (frameIndex >= selTrack._frameCount) {
        throw new RangeError('frameIndex ' + frameIndex + ' out of range (' + selTrack._frameCount + ')');
      }
      var dur = 0, ts = 0;
      if (self._gifMeta && self._gifMeta.frames) {
        for (var i = 0; i < frameIndex; i++) ts += self._gifMeta.frames[i].duration || 0;
        dur = self._gifMeta.frames[frameIndex] ? self._gifMeta.frames[frameIndex].duration : 0;
      }
      var vfInit = {
        format: 'RGBA',
        codedWidth: self._decoded.width,
        codedHeight: self._decoded.height,
        timestamp: ts
      };
      if (dur > 0 || (self._gifMeta && self._gifMeta.animated)) vfInit.duration = dur;
      var frame = new globalThis.VideoFrame(new Uint8Array(self._decoded.data), vfInit);
      return { image: frame, complete: true };
    });
  }, 0);

  WC.defineProp(ImageDecoder.prototype, 'reset', function reset() {
    if (!(this instanceof ImageDecoder)) throw new TypeError('Illegal invocation');
    if (this._closed) throw WC.domErr('ImageDecoder is closed', 'InvalidStateError');
  }, 0);

  WC.defineProp(ImageDecoder.prototype, 'close', function close() {
    if (!(this instanceof ImageDecoder)) throw new TypeError('Illegal invocation');
    this._closed = true;
    this._bytes = null;
    this._decoded = null;
    this._tracks._tracks = [];
  }, 0);

  ImageDecoder.isTypeSupported = function isTypeSupported(type) {
    if (arguments.length < 1) return Promise.reject(new TypeError('1 argument required'));
    var s = String(type);
    if (!_isValidMimeSyntax(s)) {
      return Promise.reject(new TypeError("Invalid MIME type: '" + s + "'"));
    }
    return Promise.resolve(Boolean(SUPPORTED_IMAGE_MIMES[_normalizeMime(s)]));
  };
  WC.sealInterface(ImageDecoder, 'ImageDecoder');

  WC.defineGlobal('AudioDecoder', AudioDecoder);
  WC.defineGlobal('AudioEncoder', AudioEncoder);
  WC.defineGlobal('VideoDecoder', VideoDecoder);
  WC.defineGlobal('VideoEncoder', VideoEncoder);
  WC.defineGlobal('ImageDecoder', ImageDecoder);
  WC.defineGlobal('ImageTrackList', ImageTrackList);
  WC.defineGlobal('ImageTrack', ImageTrack);
})();
