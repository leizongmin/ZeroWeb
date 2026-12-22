// ============================================================================
// part20-urlpattern.js — WHATWG URLPattern API
// https://urlpattern.spec.whatwg.org/
// ============================================================================
(function _zwInstallURLPattern() {
  if (typeof globalThis.URLPattern === 'function') return;

  var SPECIAL_SCHEMES = {
    ftp: '21',
    file: '',
    http: '80',
    https: '443',
    ws: '80',
    wss: '443'
  };

  var DEFAULT_OPTIONS = { delimiterCodePoint: '', prefixCodePoint: '', ignoreCase: false };
  var HOSTNAME_OPTIONS = { delimiterCodePoint: '.', prefixCodePoint: '', ignoreCase: false };
  var PATHNAME_OPTIONS = { delimiterCodePoint: '/', prefixCodePoint: '/', ignoreCase: false };

  var ID_START_RE = /^[\p{ID_Start}$_]/u;
  var ID_CONTINUE_RE = /^[\p{ID_Continue}$\u200C\u200D]/u;

  function isASCII(cp) {
    return cp >= 0 && cp <= 0x7f;
  }

  function isASCIIAlpha(cp) {
    return (cp >= 0x41 && cp <= 0x5a) || (cp >= 0x61 && cp <= 0x7a);
  }

  function isASCIIAlnum(cp) {
    return isASCIIAlpha(cp) || (cp >= 0x30 && cp <= 0x39);
  }

  function isASCIIDigit(cp) {
    return cp >= 0x30 && cp <= 0x39;
  }

  function escapeRegexpString(str) {
    var out = '';
    for (var i = 0; i < str.length; i++) {
      var ch = str[i];
      if ('.+*?^${}()[]|/\\'.indexOf(ch) !== -1) out += '\\';
      out += ch;
    }
    return out;
  }

  function escapePatternString(str) {
    var out = '';
    for (var i = 0; i < str.length; i++) {
      var ch = str[i];
      if ('+*?:{}()\\'.indexOf(ch) !== -1) out += '\\';
      out += ch;
    }
    return out;
  }

  function generateSegmentWildcardRegexp(options) {
    return '[^' + escapeRegexpString(options.delimiterCodePoint) + ']+?';
  }

  // --------------------------------------------------------------------------
  // §3.2 Tokenizing (https://urlpattern.spec.whatwg.org/#tokenizing)
  // --------------------------------------------------------------------------
  function tokenize(input, policy) {
    var tokens = [];
    var index = 0;
    var len = input.length;

    function addToken(type, nextIndex, value) {
      tokens.push({ type: type, index: index, value: value });
      index = nextIndex;
    }

    function processError(nextIndex) {
      if (policy === 'strict') {
        throw new TypeError("Invalid URLPattern token at index " + index + " in '" + input + "'.");
      }
      addToken('invalid-char', nextIndex, input.slice(index, nextIndex));
    }

    while (index < len) {
      var ch = input[index];
      if (ch === '*') {
        addToken('asterisk', index + 1, '*');
        continue;
      }
      if (ch === '+' || ch === '?') {
        addToken('other-modifier', index + 1, ch);
        continue;
      }
      if (ch === '\\') {
        if (index + 1 >= len) {
          processError(index + 1);
          continue;
        }
        var escCp = input.codePointAt(index + 1);
        var escLen = escCp > 0xffff ? 2 : 1;
        addToken('escaped-char', index + 1 + escLen, input.slice(index + 1, index + 1 + escLen));
        continue;
      }
      if (ch === '{') {
        addToken('open', index + 1, '{');
        continue;
      }
      if (ch === '}') {
        addToken('close', index + 1, '}');
        continue;
      }
      if (ch === ':') {
        var namePos = index + 1;
        var first = true;
        while (namePos < len) {
          var cp = input.codePointAt(namePos);
          var chStr = String.fromCodePoint(cp);
          var ok = first ? ID_START_RE.test(chStr) : ID_CONTINUE_RE.test(chStr);
          if (!ok) break;
          first = false;
          namePos += chStr.length;
        }
        if (namePos <= index + 1) {
          processError(index + 1);
          continue;
        }
        addToken('name', namePos, input.slice(index + 1, namePos));
        continue;
      }
      if (ch === '(') {
        var depth = 1;
        var regexpPos = index + 1;
        var error = false;
        while (regexpPos < len) {
          var rcp = input.codePointAt(regexpPos);
          if (!isASCII(rcp)) {
            error = true;
            break;
          }
          var rch = input[regexpPos];
          if (regexpPos === index + 1 && rch === '?') {
            error = true;
            break;
          }
          if (rch === '\\') {
            if (regexpPos + 1 >= len) {
              error = true;
              break;
            }
            if (!isASCII(input.codePointAt(regexpPos + 1))) {
              error = true;
              break;
            }
            regexpPos += 2;
            continue;
          }
          if (rch === ')') {
            depth--;
            if (depth === 0) {
              regexpPos++;
              break;
            }
          } else if (rch === '(') {
            depth++;
            if (regexpPos + 1 >= len) {
              error = true;
              break;
            }
            if (input[regexpPos + 1] !== '?') {
              error = true;
              break;
            }
          }
          regexpPos++;
        }
        if (error || depth !== 0) {
          processError(index + 1);
          continue;
        }
        var regexpValue = input.slice(index + 1, regexpPos - 1);
        if (regexpValue.length === 0) {
          processError(index + 1);
          continue;
        }
        addToken('regexp', regexpPos, regexpValue);
        continue;
      }
      var cp2 = input.codePointAt(index);
      var step = cp2 > 0xffff ? 2 : 1;
      addToken('char', index + step, input.slice(index, index + step));
    }

    tokens.push({ type: 'end', index: index, value: '' });
    return tokens;
  }

  // --------------------------------------------------------------------------
  // §3.3 Parsing (https://urlpattern.spec.whatwg.org/#parsing)
  // --------------------------------------------------------------------------
  function parsePatternString(input, encodingCallback, options) {
    var tokens = tokenize(input, 'strict');
    var partList = [];
    var pendingFixedValue = '';
    var index = 0;
    var nextNumericName = 0;
    var seenNames = Object.create(null);

    function tryConsumeToken(type) {
      if (index < tokens.length && tokens[index].type === type) {
        return tokens[index++];
      }
      return null;
    }

    function tryConsumeModifierToken() {
      var t = tryConsumeToken('other-modifier');
      if (t) return t;
      return tryConsumeToken('asterisk');
    }

    function tryConsumeRegexpOrWildcardToken(nameToken) {
      var t = tryConsumeToken('regexp');
      if (!nameToken && !t) {
        t = tryConsumeToken('asterisk');
      }
      return t;
    }

    function consumeText() {
      var result = '';
      while (true) {
        var t = tryConsumeToken('char') || tryConsumeToken('escaped-char');
        if (!t) break;
        result += t.value;
      }
      return result;
    }

    function consumeRequiredToken(type) {
      var t = tryConsumeToken(type);
      if (!t) {
        throw new TypeError("Expected token '" + type + "' in URLPattern '" + input + "'.");
      }
      return t;
    }

    function maybeAddPartFromPendingFixedValue() {
      if (pendingFixedValue === '') return;
      var encoded = encodingCallback(pendingFixedValue);
      pendingFixedValue = '';
      partList.push({
        type: 'fixed-text',
        value: encoded,
        modifier: 'none',
        name: '',
        prefix: '',
        suffix: ''
      });
    }

    function convertModifier(modToken) {
      if (!modToken) return 'none';
      if (modToken.value === '?') return 'optional';
      if (modToken.value === '*') return 'zero-or-more';
      if (modToken.value === '+') return 'one-or-more';
      return 'none';
    }

    function addPart(prefix, nameToken, regexpOrWildcardToken, suffix, modifierToken) {
      var modifier = convertModifier(modifierToken);
      if (!nameToken && !regexpOrWildcardToken && modifier === 'none') {
        pendingFixedValue += prefix;
        return;
      }
      maybeAddPartFromPendingFixedValue();
      if (!nameToken && !regexpOrWildcardToken) {
        if (prefix === '') return;
        partList.push({
          type: 'fixed-text',
          value: encodingCallback(prefix),
          modifier: modifier,
          name: '',
          prefix: '',
          suffix: ''
        });
        return;
      }
      var regexpValue = '';
      if (!regexpOrWildcardToken) {
        regexpValue = generateSegmentWildcardRegexp(options);
      } else if (regexpOrWildcardToken.type === 'asterisk') {
        regexpValue = '.*';
      } else {
        regexpValue = regexpOrWildcardToken.value;
      }
      var type = 'regexp';
      var value = regexpValue;
      if (regexpValue === generateSegmentWildcardRegexp(options)) {
        type = 'segment-wildcard';
        value = '';
      } else if (regexpValue === '.*') {
        type = 'full-wildcard';
        value = '';
      }
      var name = '';
      if (nameToken) {
        name = nameToken.value;
      } else if (regexpOrWildcardToken) {
        name = String(nextNumericName++);
      }
      if (name !== '') {
        if (seenNames[name]) {
          throw new TypeError("Duplicate group name '" + name + "' in URLPattern.");
        }
        seenNames[name] = true;
      }
      partList.push({
        type: type,
        value: value,
        modifier: modifier,
        name: name,
        prefix: encodingCallback(prefix),
        suffix: encodingCallback(suffix)
      });
    }

    while (index < tokens.length) {
      var charToken = tryConsumeToken('char');
      var nameToken = tryConsumeToken('name');
      var regexpOrWildcardToken = tryConsumeRegexpOrWildcardToken(nameToken);
      if (nameToken || regexpOrWildcardToken) {
        var prefix = '';
        if (charToken) prefix = charToken.value;
        if (prefix !== '' && prefix !== options.prefixCodePoint) {
          pendingFixedValue += prefix;
          prefix = '';
        }
        maybeAddPartFromPendingFixedValue();
        var modifierToken = tryConsumeModifierToken();
        addPart(prefix, nameToken, regexpOrWildcardToken, '', modifierToken);
        continue;
      }
      var fixedToken = charToken || tryConsumeToken('escaped-char');
      if (fixedToken) {
        pendingFixedValue += fixedToken.value;
        continue;
      }
      var openToken = tryConsumeToken('open');
      if (openToken) {
        var gPrefix = consumeText();
        var gName = tryConsumeToken('name');
        var gRegexpOrWildcard = tryConsumeRegexpOrWildcardToken(gName);
        var gSuffix = consumeText();
        consumeRequiredToken('close');
        var gMod = tryConsumeModifierToken();
        addPart(gPrefix, gName, gRegexpOrWildcard, gSuffix, gMod);
        continue;
      }
      maybeAddPartFromPendingFixedValue();
      consumeRequiredToken('end');
    }

    return partList;
  }

  // --------------------------------------------------------------------------
  // §3.4 RegExp generation & §3.5 Pattern string generation
  // --------------------------------------------------------------------------
  function modifierToString(mod) {
    if (mod === 'optional') return '?';
    if (mod === 'zero-or-more') return '*';
    if (mod === 'one-or-more') return '+';
    return '';
  }

  function countInnerNamedCaptures(regexpStr) {
    var count = 0;
    var inClass = false;
    for (var i = 0; i < regexpStr.length; i++) {
      var ch = regexpStr[i];
      if (ch === '\\') { i++; continue; }
      if (ch === '[') { inClass = true; continue; }
      if (ch === ']') { inClass = false; continue; }
      if (!inClass && ch === '(' && regexpStr[i + 1] === '?' && regexpStr[i + 2] === '<') {
        var after = regexpStr[i + 3];
        if (after !== '=' && after !== '!') count++;
      }
    }
    return count;
  }

  function generateRegExpAndNameList(partList, options) {
    var result = '^';
    var nameList = [];
    var groupIndexList = [];
    var nextCaptureIndex = 1;
    var hasRegExpGroups = false;
    var segWildcard = generateSegmentWildcardRegexp(options);

    for (var i = 0; i < partList.length; i++) {
      var part = partList[i];
      if (part.type === 'fixed-text') {
        if (part.modifier === 'none') {
          result += escapeRegexpString(part.value);
        } else {
          result += '(?:' + escapeRegexpString(part.value) + ')' + modifierToString(part.modifier);
        }
        continue;
      }
      nameList.push(part.name);
      groupIndexList.push(nextCaptureIndex);
      var regexpValue = part.value;
      var innerCaptures = 0;
      if (part.type === 'segment-wildcard') {
        regexpValue = segWildcard;
      } else if (part.type === 'full-wildcard') {
        regexpValue = '.*';
      } else if (part.type === 'regexp') {
        hasRegExpGroups = true;
        innerCaptures = countInnerNamedCaptures(regexpValue);
      }
      // When modifier is zero-or-more/one-or-more with prefix/suffix, regexpValue appears twice!
      var hasPreSuf = part.prefix !== '' || part.suffix !== '';
      var isRepeat = part.modifier === 'zero-or-more' || part.modifier === 'one-or-more';
      nextCaptureIndex += 1 + (hasPreSuf && isRepeat ? innerCaptures * 2 : innerCaptures);

      if (!hasPreSuf) {
        if (part.modifier === 'none' || part.modifier === 'optional') {
          result += '(' + regexpValue + ')' + modifierToString(part.modifier);
        } else {
          result += '((?:' + regexpValue + ')' + modifierToString(part.modifier) + ')';
        }
        continue;
      }
      if (part.modifier === 'none' || part.modifier === 'optional') {
        result += '(?:' + escapeRegexpString(part.prefix) + '(' + regexpValue + ')' +
          escapeRegexpString(part.suffix) + ')' + modifierToString(part.modifier);
        continue;
      }
      result += '(?:' + escapeRegexpString(part.prefix) + '((?:' + regexpValue + ')(?:' +
        escapeRegexpString(part.suffix) + escapeRegexpString(part.prefix) + '(?:' +
        regexpValue + '))*)';
      result += escapeRegexpString(part.suffix) + ')';
      if (part.modifier === 'zero-or-more') {
        result += '?';
      }
    }
    result += '$';

    var flags = options.ignoreCase ? 'vi' : 'v';
    var regexp;
    try {
      regexp = new RegExp(result, flags);
    } catch (_eV) {
      throw new TypeError("Invalid regular expression in URLPattern: " + result);
    }
    return {
      regexp: regexp,
      nameList: nameList,
      groupIndexList: groupIndexList,
      hasRegExpGroups: hasRegExpGroups
    };
  }

  function isValidNameCodePoint(ch, first) {
    if (!ch) return false;
    return first ? ID_START_RE.test(ch) : ID_CONTINUE_RE.test(ch);
  }

  function generatePatternString(partList, options) {
    var result = '';
    for (var i = 0; i < partList.length; i++) {
      var part = partList[i];
      var prevPart = i > 0 ? partList[i - 1] : null;
      var nextPart = i + 1 < partList.length ? partList[i + 1] : null;

      if (part.type === 'fixed-text') {
        if (part.modifier === 'none') {
          result += escapePatternString(part.value);
        } else {
          result += '{' + escapePatternString(part.value) + '}' + modifierToString(part.modifier);
        }
        continue;
      }

      var customName = part.name.length > 0 && !isASCIIDigit(part.name.charCodeAt(0));
      var needsGrouping = part.suffix !== '' || (part.prefix !== '' && part.prefix !== options.prefixCodePoint);

      if (!needsGrouping && customName && part.type === 'segment-wildcard' &&
          part.modifier === 'none' && nextPart) {
        if (nextPart.type === 'fixed-text' && nextPart.value.length > 0) {
          var nextCp = String.fromCodePoint(nextPart.value.codePointAt(0));
          if (isValidNameCodePoint(nextCp, false)) {
            needsGrouping = true;
          }
        } else if (nextPart.type !== 'fixed-text' && nextPart.prefix === '' && nextPart.suffix === '') {
          // If the next part would emit `(...)` immediately after `:name`, wrap `{:name}`
          // so `:name` does not absorb the following regexp group.
          var nextCustomName = nextPart.name.length > 0 && !isASCIIDigit(nextPart.name.charCodeAt(0));
          if (!nextCustomName && (nextPart.type === 'regexp' || nextPart.type === 'segment-wildcard' ||
              nextPart.type === 'full-wildcard')) {
            needsGrouping = true;
          }
        }
      }
      if (!needsGrouping && part.prefix === '' && prevPart && prevPart.type === 'fixed-text' &&
          prevPart.value.length > 0 && prevPart.value[prevPart.value.length - 1] === options.prefixCodePoint) {
        needsGrouping = true;
      }

      if (needsGrouping) result += '{';
      result += escapePatternString(part.prefix);
      if (customName) result += ':' + part.name;
      if (part.type === 'regexp') {
        result += '(' + part.value + ')';
      } else if (part.type === 'segment-wildcard') {
        if (!customName) {
          result += '(' + generateSegmentWildcardRegexp(options) + ')';
        }
      } else if (part.type === 'full-wildcard') {
        if (!customName && (!prevPart || prevPart.type === 'fixed-text' ||
            prevPart.modifier !== 'none' || needsGrouping || part.prefix !== '')) {
          result += '*';
        } else {
          result += '(.*)';
        }
      }
      if (part.type === 'segment-wildcard' && customName && part.suffix !== '') {
        var sufCp = String.fromCodePoint(part.suffix.codePointAt(0));
        if (isValidNameCodePoint(sufCp, false)) {
          result += '\\';
        }
      }
      result += escapePatternString(part.suffix);
      if (needsGrouping) result += '}';
      if (part.modifier !== 'none') result += modifierToString(part.modifier);
    }
    return result;
  }

  function compileComponent(input, encodingCallback, options) {
    if (input === undefined || input === null) input = '*';
    var partList = parsePatternString(input, encodingCallback, options);
    var compiled = generateRegExpAndNameList(partList, options);
    var patternString = generatePatternString(partList, options);
    return {
      patternString: patternString,
      regexp: compiled.regexp,
      groupNameList: compiled.nameList,
      groupIndexList: compiled.groupIndexList,
      hasRegExpGroups: compiled.hasRegExpGroups,
      partList: partList,
      encode: encodingCallback,
      options: options
    };
  }

  // --------------------------------------------------------------------------
  // §4 Canonicalization callbacks (https://urlpattern.spec.whatwg.org/#canonicalization)
  // --------------------------------------------------------------------------
  function canonicalizeProtocol(value) {
    if (value === '') return '';
    // Strip trailing ':' if present? No, spec says feed value + '://dummy.test' to URL parser
    var stripped = value.replace(/\t|\n|\r/g, '');
    if (stripped === '') return '';
    try {
      var u = new globalThis.URL(stripped + '://dummy.test');
      var proto = u.protocol;
      if (proto.endsWith(':')) proto = proto.slice(0, -1);
      // Verify no extra characters leaked
      if (!/^[a-zA-Z][a-zA-Z0-9+\-.]*$/.test(stripped)) {
        throw new TypeError("Invalid protocol '" + value + "'.");
      }
      return proto;
    } catch (_e) {
      throw new TypeError("Invalid protocol '" + value + "'.");
    }
  }

  function canonicalizeUsername(value) {
    if (value === '') return '';
    var u = new globalThis.URL('http://dummy.test');
    u.username = value;
    return u.username;
  }

  function canonicalizePassword(value) {
    if (value === '') return '';
    var u = new globalThis.URL('http://dummy.test');
    u.password = value;
    return u.password;
  }

  function canonicalizeHostname(value) {
    if (value === '') return '';
    var cleaned = value.replace(/\t|\n|\r/g, '');
    if (cleaned === '') return '';
    // Per WHATWG URLPattern §4: feed into URL host parser via dummy URL setter
    // (stops at '/', '?', '#', '\\' for special URLs, returning the parsed host).
    var u = new globalThis.URL('http://dummy.test');
    u.hostname = cleaned;
    if (u.hostname === 'dummy.test' && cleaned.toLowerCase().indexOf('dummy.test') !== 0) {
      throw new TypeError("Invalid hostname '" + value + "'.");
    }
    return u.hostname;
  }

  function canonicalizeIPv6Hostname(value) {
    var out = '';
    for (var i = 0; i < value.length; i++) {
      var ch = value[i];
      if (!/^[0-9a-fA-F:\[\]]$/.test(ch)) {
        throw new TypeError("Invalid IPv6 hostname character '" + ch + "'.");
      }
      out += ch.toLowerCase();
    }
    return out;
  }

  function canonicalizePort(value, protocolValue) {
    if (value === '') return '';
    var cleaned = value.replace(/\t|\n|\r/g, '');
    if (cleaned === '') return '';
    // Per WHATWG URLPattern §4: delegate to URL port parser (parses leading ASCII digits
    // before terminator/non-digit, validates 0..65535, strips default port when protocolValue set).
    var scheme = (protocolValue && Object.prototype.hasOwnProperty.call(SPECIAL_SCHEMES, protocolValue))
      ? protocolValue : 'http';
    // Use sentinel non-default port 1 so we can detect silent setter rejection
    var u = new globalThis.URL(scheme + '://dummy.test:1');
    // For strict validation: URL port state accepts digits up to '/', '?', '#', '\\' or space/control
    // and rejects other trailing non-digits in URLPattern? Wait: WPT tests `{"port":"80x"}` -> passes as "80"!
    var m = /^([0-9]+)/.exec(cleaned);
    if (!m) {
      throw new TypeError("Invalid port '" + value + "'.");
    }
    var num = Number(m[1]);
    if (!isFinite(num) || num < 0 || num > 65535) {
      throw new TypeError("Port out of range '" + value + "'.");
    }
    var normalized = String(num);
    if (protocolValue && Object.prototype.hasOwnProperty.call(SPECIAL_SCHEMES, protocolValue) &&
        SPECIAL_SCHEMES[protocolValue] === normalized) {
      return '';
    }
    return normalized;
  }

  function canonicalizePathname(value) {
    if (value === '') return '';
    var leadingSlash = value[0] === '/';
    var modified = leadingSlash ? value : '/-' + value;
    var u = new globalThis.URL('http://dummy.test');
    u.pathname = modified;
    var result = u.pathname;
    if (!leadingSlash) {
      if (result.startsWith('/-')) result = result.slice(2);
    }
    return result;
  }

  function canonicalizeOpaquePathname(value) {
    if (value === '') return '';
    var u = new globalThis.URL('data:dummy,test');
    u.pathname = value;
    // Some URL shims treat data: pathname differently; fallback to simple percent-encode of C0/control/space
    if (u.pathname === 'dummy,test' && value !== 'dummy,test') {
      var out = '';
      for (var i = 0; i < value.length; i++) {
        var cp = value.codePointAt(i);
        if (cp > 0xffff) {
          out += encodeURIComponent(value.slice(i, i + 2));
          i++;
          continue;
        }
        if (cp <= 0x1f || cp > 0x7e) {
          out += encodeURIComponent(value[i]);
        } else {
          out += value[i];
        }
      }
      return out;
    }
    return u.pathname;
  }

  function canonicalizeSearch(value) {
    if (value === '') return '';
    var u = new globalThis.URL('http://dummy.test');
    u.search = value;
    var s = u.search;
    if (s.startsWith('?')) s = s.slice(1);
    return s;
  }

  function canonicalizeHash(value) {
    if (value === '') return '';
    var u = new globalThis.URL('http://dummy.test');
    u.hash = value;
    var h = u.hash;
    if (h.startsWith('#')) h = h.slice(1);
    return h;
  }

  function hostnamePatternIsIPv6(input) {
    if (input.length < 2) return false;
    if (input[0] === '[') return true;
    if (input[0] === '{' && input[1] === '[') return true;
    if (input[0] === '\\' && input[1] === '[') return true;
    return false;
  }

  function protocolComponentMatchesSpecialScheme(protocolComponent) {
    var schemes = Object.keys(SPECIAL_SCHEMES);
    for (var i = 0; i < schemes.length; i++) {
      if (protocolComponent.regexp.test(schemes[i])) return true;
    }
    return false;
  }

  // --------------------------------------------------------------------------
  // §5 Constructor string parser (https://urlpattern.spec.whatwg.org/#constructor-string-parsing)
  // --------------------------------------------------------------------------
  function parseConstructorString(input) {
    var tokenList = tokenize(input, 'lenient');
    var result = {};
    var state = 'init';
    var tokenIndex = 0;
    var tokenIncrement = 1;
    var groupDepth = 0;
    var hostnameIPv6Depth = 0;
    var protocolMatchesSpecial = false;
    var componentStart = 0;

    function getSafeToken(idx) {
      if (idx < tokenList.length) return tokenList[idx];
      return tokenList[tokenList.length - 1];
    }

    function isNonSpecialPatternChar(idx, value) {
      var t = getSafeToken(idx);
      if (t.value !== value) return false;
      return t.type === 'char' || t.type === 'escaped-char' || t.type === 'invalid-char';
    }

    function isProtocolSuffix() {
      return isNonSpecialPatternChar(tokenIndex, ':');
    }

    function nextIsAuthoritySlashes() {
      return isNonSpecialPatternChar(tokenIndex + 1, '/') &&
        isNonSpecialPatternChar(tokenIndex + 2, '/');
    }

    function isIdentityTerminator() {
      return isNonSpecialPatternChar(tokenIndex, '@');
    }

    function isPathnameStart() {
      return isNonSpecialPatternChar(tokenIndex, '/');
    }

    function isSearchPrefix() {
      if (isNonSpecialPatternChar(tokenIndex, '?')) return true;
      var t = getSafeToken(tokenIndex);
      if (t.value !== '?') return false;
      var prevIdx = tokenIndex - 1;
      if (prevIdx < 0) return true;
      var prev = getSafeToken(prevIdx);
      if (prev.type === 'name' || prev.type === 'regexp' || prev.type === 'close' || prev.type === 'asterisk') {
        return false;
      }
      return true;
    }

    function isHashPrefix() {
      return isNonSpecialPatternChar(tokenIndex, '#');
    }

    function isGroupOpen() {
      return getSafeToken(tokenIndex).type === 'open';
    }

    function isGroupClose() {
      return getSafeToken(tokenIndex).type === 'close';
    }

    function isIPv6Open() {
      return isNonSpecialPatternChar(tokenIndex, '[');
    }

    function isIPv6Close() {
      return isNonSpecialPatternChar(tokenIndex, ']');
    }

    function isPasswordPrefix() {
      return isNonSpecialPatternChar(tokenIndex, ':');
    }

    function isPortPrefix() {
      return isNonSpecialPatternChar(tokenIndex, ':');
    }

    function makeComponentString() {
      var endToken = getSafeToken(tokenIndex);
      var startToken = getSafeToken(componentStart);
      return input.slice(startToken.index, endToken.index);
    }

    function rewind() {
      tokenIndex = componentStart;
      tokenIncrement = 0;
    }

    function rewindAndSetState(newState) {
      rewind();
      state = newState;
    }

    function computeProtocolMatchesSpecialSchemeFlag() {
      var protoStr = makeComponentString();
      var comp = compileComponent(protoStr, canonicalizeProtocol, DEFAULT_OPTIONS);
      protocolMatchesSpecial = protocolComponentMatchesSpecialScheme(comp);
    }

    function changeState(newState, skip) {
      if (state !== 'init' && state !== 'authority' && state !== 'done') {
        result[state] = makeComponentString();
      }
      if (state !== 'init') {
        if ((state === 'protocol' || state === 'authority' || state === 'username' || state === 'password') &&
            (newState === 'port' || newState === 'pathname' || newState === 'search' || newState === 'hash' || newState === 'done')) {
          if (result.hostname === undefined) result.hostname = '';
        }
        if ((state === 'protocol' || state === 'authority' || state === 'username' || state === 'password' ||
             state === 'hostname') &&
            (newState === 'pathname' || newState === 'search' || newState === 'hash' || newState === 'done')) {
          if (result.port === undefined) result.port = '';
        }
        if (newState !== 'done') {
          if ((state === 'protocol' || state === 'authority' || state === 'username' || state === 'password' ||
               state === 'hostname' || state === 'port') &&
              (newState === 'search' || newState === 'hash')) {
            if (result.pathname === undefined) {
              result.pathname = protocolMatchesSpecial ? '/' : '';
            }
          }
          if ((state === 'protocol' || state === 'authority' || state === 'username' || state === 'password' ||
               state === 'hostname' || state === 'port' || state === 'pathname') &&
              newState === 'hash') {
            if (result.search === undefined) result.search = '';
          }
        }
      }
      state = newState;
      tokenIndex += skip;
      componentStart = tokenIndex;
      tokenIncrement = 0;
    }

    while (tokenIndex < tokenList.length) {
      tokenIncrement = 1;
      if (getSafeToken(tokenIndex).type === 'end') {
        if (state === 'init') {
          rewind();
          if (isHashPrefix()) {
            changeState('hash', 1);
          } else if (isSearchPrefix()) {
            changeState('search', 1);
          } else {
            changeState('pathname', 0);
          }
          continue;
        }
        if (state === 'authority') {
          rewindAndSetState('hostname');
          continue;
        }
        changeState('done', 0);
        break;
      }

      if (isGroupOpen()) {
        groupDepth++;
        tokenIndex += tokenIncrement;
        continue;
      }
      if (groupDepth > 0) {
        if (isGroupClose()) {
          groupDepth--;
        }
        tokenIndex += tokenIncrement;
        continue;
      }

      switch (state) {
        case 'init':
          if (isProtocolSuffix()) {
            rewindAndSetState('protocol');
          }
          break;
        case 'protocol':
          if (isProtocolSuffix()) {
            computeProtocolMatchesSpecialSchemeFlag();
            var nextState = 'pathname';
            var skip = 1;
            if (nextIsAuthoritySlashes()) {
              nextState = 'authority';
              skip = 3;
            } else if (protocolMatchesSpecial) {
              nextState = 'authority';
            }
            changeState(nextState, skip);
          }
          break;
        case 'authority':
          if (isIdentityTerminator()) {
            rewindAndSetState('username');
          } else if (isPathnameStart() || isSearchPrefix() || isHashPrefix()) {
            rewindAndSetState('hostname');
          }
          break;
        case 'username':
          if (isPasswordPrefix()) {
            changeState('password', 1);
          } else if (isIdentityTerminator()) {
            changeState('hostname', 1);
          }
          break;
        case 'password':
          if (isIdentityTerminator()) {
            changeState('hostname', 1);
          }
          break;
        case 'hostname':
          if (isIPv6Open()) {
            hostnameIPv6Depth++;
          } else if (isIPv6Close()) {
            hostnameIPv6Depth--;
          } else if (isPortPrefix() && hostnameIPv6Depth === 0) {
            changeState('port', 1);
          } else if (isPathnameStart()) {
            changeState('pathname', 0);
          } else if (isSearchPrefix()) {
            changeState('search', 1);
          } else if (isHashPrefix()) {
            changeState('hash', 1);
          }
          break;
        case 'port':
          if (isPathnameStart()) {
            changeState('pathname', 0);
          } else if (isSearchPrefix()) {
            changeState('search', 1);
          } else if (isHashPrefix()) {
            changeState('hash', 1);
          }
          break;
        case 'pathname':
          if (isSearchPrefix()) {
            changeState('search', 1);
          } else if (isHashPrefix()) {
            changeState('hash', 1);
          }
          break;
        case 'search':
          if (isHashPrefix()) {
            changeState('hash', 1);
          }
          break;
        case 'hash':
          break;
        case 'done':
          break;
      }

      tokenIndex += tokenIncrement;
    }

    return result;
  }

  // --------------------------------------------------------------------------
  // §2.1 Processing URLPatternInit (https://urlpattern.spec.whatwg.org/#process-a-urlpatterninit)
  // --------------------------------------------------------------------------
  function processBaseURLString(input, type) {
    if (type !== 'pattern') return input;
    return escapePatternString(input);
  }

  function isAbsolutePathname(input, type) {
    if (input.length === 0) return false;
    if (input[0] === '/') return true;
    if (type === 'url') return false;
    if (input.length < 2) return false;
    if (input[0] === '\\' && input[1] === '/') return true;
    if (input[0] === '{' && input[1] === '/') return true;
    return false;
  }

  function processProtocolForInit(value, type) {
    var stripped = value.endsWith(':') ? value.slice(0, -1) : value;
    if (type === 'pattern') return stripped;
    return canonicalizeProtocol(stripped);
  }

  function processUsernameForInit(value, type) {
    if (type === 'pattern') return value;
    return canonicalizeUsername(value);
  }

  function processPasswordForInit(value, type) {
    if (type === 'pattern') return value;
    return canonicalizePassword(value);
  }

  function processHostnameForInit(value, type) {
    if (type === 'pattern') return value;
    return canonicalizeHostname(value);
  }

  function processPortForInit(value, protocolValue, type) {
    if (type === 'pattern') return value;
    return canonicalizePort(value, protocolValue);
  }

  function processPathnameForInit(value, protocolValue, type) {
    if (type === 'pattern') return value;
    if (!protocolValue || Object.prototype.hasOwnProperty.call(SPECIAL_SCHEMES, protocolValue)) {
      return canonicalizePathname(value);
    }
    return canonicalizeOpaquePathname(value);
  }

  function processSearchForInit(value, type) {
    var stripped = value.startsWith('?') ? value.slice(1) : value;
    if (type === 'pattern') return stripped;
    return canonicalizeSearch(stripped);
  }

  function processHashForInit(value, type) {
    var stripped = value.startsWith('#') ? value.slice(1) : value;
    if (type === 'pattern') return stripped;
    return canonicalizeHash(stripped);
  }

  function processURLPatternInit(init, type, protocol, username, password, hostname, port, pathname, search, hash) {
    var result = {
      protocol: protocol,
      username: username,
      password: password,
      hostname: hostname,
      port: port,
      pathname: pathname,
      search: search,
      hash: hash
    };

    var baseURL = null;
    if (init.baseURL !== undefined) {
      try {
        baseURL = new globalThis.URL(String(init.baseURL));
      } catch (_e) {
        throw new TypeError("Invalid baseURL '" + init.baseURL + "'.");
      }
      if (init.protocol === undefined) {
        var bp = baseURL.protocol;
        if (bp.endsWith(':')) bp = bp.slice(0, -1);
        result.protocol = processBaseURLString(bp, type);
      }
      if (type !== 'pattern' && init.protocol === undefined && init.hostname === undefined &&
          init.port === undefined && init.username === undefined) {
        result.username = processBaseURLString(baseURL.username, type);
      }
      if (type !== 'pattern' && init.protocol === undefined && init.hostname === undefined &&
          init.port === undefined && init.username === undefined && init.password === undefined) {
        result.password = processBaseURLString(baseURL.password, type);
      }
      if (init.protocol === undefined && init.hostname === undefined) {
        result.hostname = processBaseURLString(baseURL.hostname, type);
      }
      if (init.protocol === undefined && init.hostname === undefined && init.port === undefined) {
        result.port = baseURL.port;
      }
      if (init.protocol === undefined && init.hostname === undefined && init.port === undefined &&
          init.pathname === undefined) {
        result.pathname = processBaseURLString(baseURL.pathname, type);
      }
      if (init.protocol === undefined && init.hostname === undefined && init.port === undefined &&
          init.pathname === undefined && init.search === undefined) {
        var bs = baseURL.search;
        if (bs.startsWith('?')) bs = bs.slice(1);
        result.search = processBaseURLString(bs, type);
      }
      if (init.protocol === undefined && init.hostname === undefined && init.port === undefined &&
          init.pathname === undefined && init.search === undefined && init.hash === undefined) {
        var bh = baseURL.hash;
        if (bh.startsWith('#')) bh = bh.slice(1);
        result.hash = processBaseURLString(bh, type);
      }
    }

    if (init.protocol !== undefined) {
      result.protocol = processProtocolForInit(String(init.protocol), type);
    }
    if (type !== 'pattern' && init.protocol === undefined && init.hostname === undefined &&
        init.port === undefined && init.username === undefined && init.password === undefined &&
        !baseURL) {
      // keep defaults
    }
    if (init.username !== undefined) {
      result.username = processUsernameForInit(String(init.username), type);
    }
    if (init.password !== undefined) {
      result.password = processPasswordForInit(String(init.password), type);
    }
    if (init.hostname !== undefined) {
      result.hostname = processHostnameForInit(String(init.hostname), type);
    }
    var resultPort = init.port !== undefined ? String(init.port) : undefined;
    if (resultPort !== undefined) {
      result.port = processPortForInit(resultPort, result.protocol, type);
    }
    if (init.pathname !== undefined) {
      var pn = String(init.pathname);
      result.pathname = pn;
      if (baseURL && init.protocol === undefined && init.hostname === undefined && init.port === undefined) {
        var baseProto = baseURL.protocol.endsWith(':') ? baseURL.protocol.slice(0, -1) : baseURL.protocol;
        var baseIsSpecial = Object.prototype.hasOwnProperty.call(SPECIAL_SCHEMES, baseProto);
        if (baseIsSpecial && !isAbsolutePathname(pn, type)) {
          var basePath = processBaseURLString(baseURL.pathname, type);
          var slashIdx = basePath.lastIndexOf('/');
          if (slashIdx !== -1) {
            result.pathname = basePath.slice(0, slashIdx + 1) + pn;
          }
        }
      }
      result.pathname = processPathnameForInit(result.pathname, result.protocol, type);
    }
    if (init.search !== undefined) {
      result.search = processSearchForInit(String(init.search), type);
    }
    if (init.hash !== undefined) {
      result.hash = processHashForInit(String(init.hash), type);
    }
    return result;
  }

  function isPlainURLPatternInit(v) {
    return v !== null && typeof v === 'object';
  }

  // --------------------------------------------------------------------------
  // §2 URLPattern Class (https://urlpattern.spec.whatwg.org/#urlpattern-class)
  // --------------------------------------------------------------------------
  function URLPattern(input, baseURL, options) {
    if (!(this instanceof URLPattern)) {
      throw new TypeError("Failed to construct 'URLPattern': Please use the 'new' operator.");
    }
    var init;
    var resolvedOptions = {};

    // WebIDL overloads:
    // 1. constructor(URLPatternInput input, USVString baseURL, optional URLPatternOptions options = {})
    // 2. constructor(optional URLPatternInput input = {}, optional URLPatternOptions options = {})
    if (arguments.length === 0 || input === undefined) {
      init = {};
      if (baseURL !== undefined) {
        if (typeof baseURL === 'object' && baseURL !== null) {
          resolvedOptions = baseURL;
        } else {
          // constructor(undefined, baseURLString, options) -> init is {} with baseURL?
          // Per WebIDL overload resolution, undefined for arg0 matches optional input = {}
          // unless 2nd arg is string (overload 1 only if arg0 is not undefined? Wait: in WPT
          // `new URLPattern(undefined, undefined)` is valid; if 2nd arg is object it's options.)
          if (options && typeof options === 'object') resolvedOptions = options;
        }
      }
    } else if (typeof input === 'string' || (typeof globalThis.URL === 'function' && input instanceof globalThis.URL)) {
      var inputStr = String(input);
      var baseStr = undefined;
      if (arguments.length >= 2 && baseURL !== undefined) {
        if (typeof baseURL === 'object' && baseURL !== null && arguments.length === 2) {
          // 2nd arg is URLPatternOptions dictionary
          resolvedOptions = baseURL;
        } else {
          baseStr = String(baseURL);
          if (options !== undefined && options !== null) {
            if (typeof options !== 'object') {
              throw new TypeError("Failed to construct 'URLPattern': options must be an object.");
            }
            resolvedOptions = options;
          }
        }
      }
      init = parseConstructorString(inputStr);
      if (baseStr === undefined && init.protocol === undefined) {
        throw new TypeError("Relative URLPattern string requires a baseURL.");
      }
      if (baseStr !== undefined) {
        init.baseURL = baseStr;
      }
    } else if (isPlainURLPatternInit(input)) {
      if (arguments.length >= 2 && baseURL !== undefined) {
        if (typeof baseURL === 'object' && baseURL !== null) {
          resolvedOptions = baseURL;
        } else {
          throw new TypeError("Failed to construct 'URLPattern': baseURL cannot be passed with a URLPatternInit dictionary.");
        }
      }
      if (arguments.length >= 3 && options !== undefined) {
        throw new TypeError("Failed to construct 'URLPattern': baseURL cannot be passed with a URLPatternInit dictionary.");
      }
      init = input;
    } else {
      // Primitive non-string converted to USVString
      var primStr = String(input);
      init = parseConstructorString(primStr);
      if (baseURL !== undefined && typeof baseURL !== 'object') {
        init.baseURL = String(baseURL);
      } else if (init.protocol === undefined) {
        throw new TypeError("Relative URLPattern string requires a baseURL.");
      }
    }

    var ignoreCase = !!(resolvedOptions && resolvedOptions.ignoreCase);
    var processed = processURLPatternInit(init, 'pattern', undefined, undefined, undefined, undefined, undefined, undefined, undefined, undefined);

    // Strip default port if protocol & port are both concrete special values
    if (processed.protocol !== undefined && processed.port !== undefined) {
      var protoKey = processed.protocol.toLowerCase();
      if (Object.prototype.hasOwnProperty.call(SPECIAL_SCHEMES, protoKey) &&
          SPECIAL_SCHEMES[protoKey] !== '' &&
          SPECIAL_SCHEMES[protoKey] === processed.port) {
        processed.port = '';
      }
    }

    var protocolComp = compileComponent(processed.protocol, canonicalizeProtocol, DEFAULT_OPTIONS);
    var usernameComp = compileComponent(processed.username, canonicalizeUsername, DEFAULT_OPTIONS);
    var passwordComp = compileComponent(processed.password, canonicalizePassword, DEFAULT_OPTIONS);

    var hostnameEnc = (processed.hostname !== undefined && hostnamePatternIsIPv6(processed.hostname))
      ? canonicalizeIPv6Hostname
      : canonicalizeHostname;
    var hostnameComp = compileComponent(processed.hostname, hostnameEnc, HOSTNAME_OPTIONS);

    // Strip default port only when the entire port pattern is a concrete default port
    // (digits only; not pattern syntax like "80{20}?" or trailing-space "80 ").
    var portComp = compileComponent(processed.port, function (v) {
      return canonicalizePort(v, '');
    }, DEFAULT_OPTIONS);
    if (processed.protocol !== undefined && processed.port !== undefined &&
        /^[0-9]+$/.test(processed.port.replace(/\t|\n|\r/g, '')) &&
        portComp.partList.length === 1 &&
        portComp.partList[0].type === 'fixed-text' && portComp.partList[0].modifier === 'none') {
      var protoKey = protocolComp.partList.length === 1 &&
        protocolComp.partList[0].type === 'fixed-text' && protocolComp.partList[0].modifier === 'none'
        ? protocolComp.partList[0].value.toLowerCase() : '';
      if (protoKey && Object.prototype.hasOwnProperty.call(SPECIAL_SCHEMES, protoKey) &&
          SPECIAL_SCHEMES[protoKey] !== '' && SPECIAL_SCHEMES[protoKey] === portComp.partList[0].value) {
        portComp = compileComponent('', function (v) { return canonicalizePort(v, ''); }, DEFAULT_OPTIONS);
      }
    }

    var isSpecial = protocolComponentMatchesSpecialScheme(protocolComp);
    var pathnameOpts = isSpecial
      ? { delimiterCodePoint: '/', prefixCodePoint: '/', ignoreCase: ignoreCase }
      : { delimiterCodePoint: '', prefixCodePoint: '', ignoreCase: ignoreCase };
    var pathnameEnc = isSpecial ? canonicalizePathname : canonicalizeOpaquePathname;
    var pathnameComp = compileComponent(processed.pathname, pathnameEnc, pathnameOpts);

    var searchOpts = { delimiterCodePoint: '', prefixCodePoint: '', ignoreCase: ignoreCase };
    var hashOpts = { delimiterCodePoint: '', prefixCodePoint: '', ignoreCase: ignoreCase };
    var searchComp = compileComponent(processed.search, canonicalizeSearch, searchOpts);
    var hashComp = compileComponent(processed.hash, canonicalizeHash, hashOpts);

    this._zwUP = {
      protocol: protocolComp,
      username: usernameComp,
      password: passwordComp,
      hostname: hostnameComp,
      port: portComp,
      pathname: pathnameComp,
      search: searchComp,
      hash: hashComp,
      hasRegExpGroups: !!(
        protocolComp.hasRegExpGroups ||
        usernameComp.hasRegExpGroups ||
        passwordComp.hasRegExpGroups ||
        hostnameComp.hasRegExpGroups ||
        portComp.hasRegExpGroups ||
        pathnameComp.hasRegExpGroups ||
        searchComp.hasRegExpGroups ||
        hashComp.hasRegExpGroups
      )
    };
  }

  function matchURLPattern(pattern, input, baseURL) {
    var up = pattern._zwUP;
    var inputs = [];
    var protocol = '', username = '', password = '', hostname = '', port = '', pathname = '', search = '', hash = '';

    if (input === undefined) input = {};

    if (typeof input === 'string' || (typeof globalThis.URL === 'function' && input instanceof globalThis.URL)) {
      var inputStr = String(input);
      inputs.push(inputStr);
      var parsedURL;
      if (baseURL !== undefined) {
        var baseStr = String(baseURL);
        inputs.push(baseStr);
        try {
          parsedURL = new globalThis.URL(inputStr, baseStr);
        } catch (_e1) {
          return null;
        }
      } else {
        try {
          parsedURL = new globalThis.URL(inputStr);
        } catch (_e2) {
          return null;
        }
      }
      protocol = parsedURL.protocol.endsWith(':') ? parsedURL.protocol.slice(0, -1) : parsedURL.protocol;
      username = parsedURL.username;
      password = parsedURL.password;
      hostname = parsedURL.hostname;
      port = parsedURL.port;
      pathname = parsedURL.pathname;
      search = parsedURL.search.startsWith('?') ? parsedURL.search.slice(1) : parsedURL.search;
      hash = parsedURL.hash.startsWith('#') ? parsedURL.hash.slice(1) : parsedURL.hash;
    } else if (isPlainURLPatternInit(input)) {
      if (baseURL !== undefined) {
        throw new TypeError("Failed to execute on 'URLPattern': baseURL cannot be passed with a URLPatternInit dictionary.");
      }
      inputs.push(input);
      var processed;
      try {
        processed = processURLPatternInit(input, 'url', '', '', '', '', '', '', '', '');
      } catch (_e3) {
        return null;
      }
      protocol = processed.protocol;
      username = processed.username;
      password = processed.password;
      hostname = processed.hostname;
      port = processed.port;
      pathname = processed.pathname;
      search = processed.search;
      hash = processed.hash;
    } else {
      var s = String(input);
      inputs.push(s);
      try {
        var u2 = baseURL !== undefined ? new globalThis.URL(s, String(baseURL)) : new globalThis.URL(s);
        if (baseURL !== undefined) inputs.push(String(baseURL));
        protocol = u2.protocol.endsWith(':') ? u2.protocol.slice(0, -1) : u2.protocol;
        username = u2.username;
        password = u2.password;
        hostname = u2.hostname;
        port = u2.port;
        pathname = u2.pathname;
        search = u2.search.startsWith('?') ? u2.search.slice(1) : u2.search;
        hash = u2.hash.startsWith('#') ? u2.hash.slice(1) : u2.hash;
      } catch (_e4) {
        return null;
      }
    }

    var comps = [
      ['protocol', up.protocol, protocol],
      ['username', up.username, username],
      ['password', up.password, password],
      ['hostname', up.hostname, hostname],
      ['port', up.port, port],
      ['pathname', up.pathname, pathname],
      ['search', up.search, search],
      ['hash', up.hash, hash]
    ];

    var execResult = { inputs: inputs };
    for (var i = 0; i < comps.length; i++) {
      var key = comps[i][0];
      var comp = comps[i][1];
      var val = comps[i][2];
      var m = comp.regexp.exec(val);
      if (!m) return null;
      var groups = {};
      for (var g = 0; g < comp.groupNameList.length; g++) {
        groups[comp.groupNameList[g]] = m[comp.groupIndexList[g]];
      }
      execResult[key] = { input: val, groups: groups };
    }
    return execResult;
  }

  function brandCheck(self) {
    if (!self || !self._zwUP) throw new TypeError('Illegal invocation');
    return self._zwUP;
  }

  URLPattern.prototype.test = function test(input, baseURL) {
    brandCheck(this);
    return matchURLPattern(this, input, baseURL) !== null;
  };
  URLPattern.prototype.exec = function exec(input, baseURL) {
    brandCheck(this);
    return matchURLPattern(this, input, baseURL);
  };

  var VALID_COMPONENTS = {
    protocol: 1, username: 1, password: 1, hostname: 1,
    port: 1, pathname: 1, search: 1, hash: 1
  };
  var PART_TYPE_RANK = {
    'fixed-text': 3,
    'regexp': 2,
    'segment-wildcard': 1,
    'full-wildcard': 0
  };
  var PART_MOD_RANK = {
    'none': 3,
    'one-or-more': 2,
    'optional': 1,
    'zero-or-more': 0
  };

  function normalizePartsForCompare(parts) {
    var out = [];
    for (var i = 0; i < parts.length; i++) {
      var p = parts[i];
      if (p.type === 'fixed-text' && p.modifier === 'none' && !p.prefix && !p.suffix
          && out.length > 0) {
        var prev = out[out.length - 1];
        if (prev.type === 'fixed-text' && prev.modifier === 'none' && !prev.prefix && !prev.suffix) {
          out[out.length - 1] = {
            type: 'fixed-text',
            modifier: 'none',
            prefix: '',
            value: prev.value + p.value,
            suffix: ''
          };
          continue;
        }
      }
      out.push(p);
    }
    return out;
  }

  function cmpStr(a, b) {
    if (a === b) return 0;
    return a < b ? -1 : 1;
  }

  // https://urlpattern.spec.whatwg.org/#compare-a-component
  URLPattern.compareComponent = function compareComponent(component, left, right) {
    var compName = String(component);
    if (!Object.prototype.hasOwnProperty.call(VALID_COMPONENTS, compName)) {
      throw new TypeError("Invalid URLPattern component '" + compName + "'");
    }
    var leftUp = brandCheck(left);
    var rightUp = brandCheck(right);
    var lp = normalizePartsForCompare(leftUp[compName].partList);
    var rp = normalizePartsForCompare(rightUp[compName].partList);
    var n = Math.min(lp.length, rp.length);
    for (var i = 0; i < n; i++) {
      var a = lp[i];
      var b = rp[i];
      var trA = PART_TYPE_RANK[a.type] != null ? PART_TYPE_RANK[a.type] : 0;
      var trB = PART_TYPE_RANK[b.type] != null ? PART_TYPE_RANK[b.type] : 0;
      if (trA !== trB) return trA < trB ? -1 : 1;
      var mrA = PART_MOD_RANK[a.modifier] != null ? PART_MOD_RANK[a.modifier] : 0;
      var mrB = PART_MOD_RANK[b.modifier] != null ? PART_MOD_RANK[b.modifier] : 0;
      if (mrA !== mrB) return mrA < mrB ? -1 : 1;
      var c = cmpStr(a.prefix || '', b.prefix || '');
      if (c !== 0) return c;
      c = cmpStr(a.value || '', b.value || '');
      if (c !== 0) return c;
      c = cmpStr(a.suffix || '', b.suffix || '');
      if (c !== 0) return c;
    }
    if (lp.length !== rp.length) return lp.length < rp.length ? -1 : 1;
    return 0;
  };

  // URLPattern.prototype.generate(component, groups) — tentative proposal
  URLPattern.prototype.generate = function generate(component, groups) {
    var up = brandCheck(this);
    var compName = String(component);
    if (!Object.prototype.hasOwnProperty.call(VALID_COMPONENTS, compName)) {
      throw new TypeError("Invalid URLPattern component '" + compName + "'");
    }
    var grp = groups === undefined || groups === null ? {} : groups;
    if (typeof grp !== 'object') {
      throw new TypeError('groups must be an object');
    }
    var comp = up[compName];
    var parts = comp.partList;
    var result = '';
    var delim = (comp.options && comp.options.delimiterCodePoint) || '';
    var flags = (comp.options && comp.options.ignoreCase) ? 'iu' : 'u';
    for (var i = 0; i < parts.length; i++) {
      var p = parts[i];
      if (p.modifier !== 'none') {
        throw new TypeError('Cannot generate URLPattern component with non-fixed modifier');
      }
      if (p.type === 'fixed-text') {
        result += (p.prefix || '') + (p.value || '') + (p.suffix || '');
      } else {
        if (!p.name || !Object.prototype.hasOwnProperty.call(grp, p.name)) {
          throw new TypeError("Missing group '" + (p.name || '') + "'");
        }
        var rawVal = String(grp[p.name]);
        var encoded = typeof comp.encode === 'function' ? comp.encode(rawVal) : rawVal;
        if (p.type === 'segment-wildcard') {
          if (delim && encoded.indexOf(delim) >= 0) {
            throw new TypeError('Group value contains delimiter');
          }
          if (encoded.length === 0) {
            throw new TypeError('Segment wildcard group value cannot be empty');
          }
        } else if (p.type === 'regexp') {
          var partRe = new RegExp('^(?:' + p.value + ')$', flags);
          if (!partRe.test(encoded)) {
            throw new TypeError('Group value does not match regexp');
          }
        }
        result += (p.prefix || '') + encoded + (p.suffix || '');
      }
    }
    if (!comp.regexp.test(result)) {
      throw new TypeError('Generated component does not match pattern');
    }
    return result;
  };
  try {
    Object.defineProperty(URLPattern.prototype.test, 'length', { value: 0, configurable: true });
    Object.defineProperty(URLPattern.prototype.exec, 'length', { value: 0, configurable: true });
  } catch (_eLen) {}

  ['protocol', 'username', 'password', 'hostname', 'port', 'pathname', 'search', 'hash'].forEach(function (compName) {
    var getter = function () {
      return brandCheck(this)[compName].patternString;
    };
    try { Object.defineProperty(getter, 'name', { value: 'get ' + compName, configurable: true }); } catch (_e) {}
    Object.defineProperty(URLPattern.prototype, compName, {
      enumerable: true,
      configurable: true,
      get: getter
    });
  });

  var hasRegExpGroupsGetter = function () {
    return brandCheck(this).hasRegExpGroups;
  };
  try { Object.defineProperty(hasRegExpGroupsGetter, 'name', { value: 'get hasRegExpGroups', configurable: true }); } catch (_e) {}
  Object.defineProperty(URLPattern.prototype, 'hasRegExpGroups', {
    enumerable: true,
    configurable: true,
    get: hasRegExpGroupsGetter
  });

  try {
    Object.defineProperty(URLPattern, 'length', { value: 0, configurable: true });
    Object.defineProperty(URLPattern, 'prototype', { writable: false, enumerable: false, configurable: false });
    Object.defineProperty(URLPattern.prototype, 'constructor', {
      value: URLPattern,
      writable: true,
      enumerable: false,
      configurable: true
    });
    if (typeof Symbol !== 'undefined' && Symbol.toStringTag) {
      Object.defineProperty(URLPattern.prototype, Symbol.toStringTag, { configurable: true, value: 'URLPattern' });
    }
  } catch (_eMeta) {}

  Object.defineProperty(globalThis, 'URLPattern', {
    value: URLPattern,
    writable: true,
    enumerable: false,
    configurable: true
  });
})();
