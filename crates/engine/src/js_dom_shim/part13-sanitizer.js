// part13（2026-11-22 wptfyi-dom DC-2 切片 5 刀②）：Sanitizer API 构造面 +
// Element/ShadowRoot.setHTML/setHTMLUnsafe options 挂接 + Document.parseHTML(Unsafe)。
//
// 目标面：sanitizer-api 语料 wholesale "Sanitizer is not defined"（切片 4 census
// 104 处）；F 大头 sanitizer-config 71F（canonicalization + TypeError 矩阵）、
// sanitizer-javascript-url 42F、sanitizer-parseHTML 25F、sanitizer-names 20F、
// sanitizer-modifiers 19F、sethtml-tree-construction/safety/context（setHTML
// 恒消毒面）、sanitizer-default-config 1F（121 元素/58 属性全表）等。
//
// 规范：https://wicg.github.io/sanitizer-api/
//   - 构造 canonicalization：#parse-sanitizer-config（string 简写元素→
//     {name, namespace: XHTML, removeAttributes: []}、属性→{name, namespace:
//     null}；namespace ""→null；空字典补 removeAttributes/
//     removeProcessingInstructions 空表 marker + comments 缺省 true）
//   - TypeError 矩阵：#validate-config（elements XOR removeElements 等三互斥对、
//     逐列表去重、rWC∩(elements|removeElements)=∅、rWC 限可替换元素
//     {html,svg,math}、per-element attributes/removeAttributes 方向规则、
//     dataAttributes 与 removeAttributes 方向互斥）
//   - get()：#dom-sanitizer-get（ns null 先→ns 升序→name 升序；PI 按 target）
//   - modifiers：#dom-sanitizer-allowelement 等十方法（方向内移动 + 冗余剥除
//     ——语料 sanitizer-modifiers.html 合并案实证；返回值 true=有变化）
//   - 默认配置：#built-in-safe-default-configuration（121 元素/58 属性全表，
//     sanitizer-default-config.html verbatim；comments:false、
//     dataAttributes:false、processingInstructions:[]）
//   - 安全基线：#built-in-safe-baseline-configuration（removeElements 8 项
//     XHTML base/embed/frame/iframe/object/script + SVG script/use；
//     removeAttributes = 事件处理器内容属性表）——仅 safe 方法（setHTML/
//     parseHTML）强制附加；unsafe 方法有 options 时仅按用户配置（语料
//     sethtml-safety vs unsafety {} 配置 use 行为分叉实证）
//   - 内建 javascript: 值剥离：#sanitizer-api（navigating：href/action/
//     formaction 任意元素；animating：SVG animate 删元素、animateMotion/
//     animateTransform 删 attributeName）
//   - setHTML 语义：#dom-element-sethtml（恒消毒；script 类容器产出空；
//     DOMString 强转 undefined→"undefined"）
//
// 形制：自包含 IIFE（part12 同款——外层 shim IIFE 在 part06 尾闭合，链尾 part
// 只走 globalThis 契约：消费 part05 `__zwSanBridge` 物化/序列化底座导出 +
// 注册 `__zwSanSetHtml` 供 part04 trap / part03 ShadowRoot 原型 late-bound
// 调用；顶层 function 声明不进 global，直调跨 part 不可达——刀②首轮探针
// "_zwSetHtmlUnsafeImpl is not defined" 实证）。
//
// 管线：materialize-then-filter——`fragmentAddedUnsafe` 物化视图（mock 代理
// 树，完整 attributes/removeAttribute API）就地过滤后经 `serialize`（part03
// `_zwMSerialize` 既有序列化器）重组净串，走 `setHtmlUnsafeImpl` 既有写链
//（引擎写/种子注册/handle 重建零改动，双端同态纪律保持）。零新 Rust 桥。
//
// FIXME（刀③后置域）：Document.parseHTML 全文档保真（DOCTYPE/head 属性归置）；
// Sanitizer.sanitize()/sanitizeToFragment()（语料本集无钉面）；处理指令树域
// 往返序列化（`<?…?>` 经 HTML 解析器成 bogus comment，processing-instructions
// 页 2F/2P 维持）；removeUnsafe 对 allow 方向含基线条目时的剥除形（语料仅钉
// 干净面两案）。
(function () {
  'use strict';
  if (globalThis.Sanitizer && globalThis.__zwSanSetHtml) return; // 幂等（shim 重装配边界）

  // 物化/序列化底座（part05 导出桥；IIFE 执行时 part05 已装配 ✓）。
  var _zwSanBridge = globalThis.__zwSanBridge || null;

  var _zwSanNsXhtml = 'http://www.w3.org/1999/xhtml';
  var _zwSanNsMathml = 'http://www.w3.org/1998/Math/MathML';
  var _zwSanNsSvg = 'http://www.w3.org/2000/svg';

  // ASCII 大小写折叠（'ſ' 非 ASCII 不折叠——part12 同款语义）。
  function _zwSanAsciiLower(s) {
    return String(s).replace(/[A-Z]/g, function (c) { return c.toLowerCase(); });
  }

  // 事件处理器内容属性清单（HTML spec #event-handlers-on-elements——与 part12
  // 同表副本；on* 非前缀匹配，removeUnsafe 基线与 safe 属性强制删面共用）。
  var _zwSanEventHandlers = {};
  ('onabort onauxclick onbeforeinput onbeforematch onbeforetoggle onbeforecopy ' +
   'onbeforecut onbeforepaste onblur oncancel oncanplay oncanplaythrough onchange ' +
   'onclick onclose oncontextlost oncontextmenu oncontextrestored oncopy oncuechange ' +
   'oncut ondblclick ondrag ondragend ondragenter ondragleave ondragover ondragstart ' +
   'ondrop ondurationchange onemptied onended onerror onfocus onformdata ' +
   'onfullscreenchange onfullscreenerror oninput ' +
   'oninvalid onkeydown onkeypress onkeyup onload onloadeddata onloadedmetadata ' +
   'onloadstart onmousedown onmouseenter onmouseleave onmousemove onmouseout ' +
   'onmouseover onmouseup onmousewheel onpaste onpause onplay onplaying onprogress ' +
   'onratechange onreset onresize onscroll onscrollend onsecuritypolicyviolation ' +
   // Fullscreen API #api：Document/Element 事件处理器内容属性（onfullscreen*）——
   // s10k101：TT 页 for-in 枚举 div 原型链后升级面暴露 sink 缺口，setAttribute
   // 强制域（part14 __zwTtAttrSinkData 消费本表）与 sanitizer 删面须同拦。
   // 刀158（s10k157 语料 pin html.idl 四接口全集对齐，19 名）：WindowEventHandlers
   // mixin（body/frameset 反射面）＋ GlobalEventHandlers oncommand（invoker
   // commands）——与 part12 同表副本，TT 属性 sink 判定与 sanitizer 删面同拦。
   'oncommand onafterprint onbeforeprint onbeforeunload onhashchange ' +
   'onlanguagechange onmessage onmessageerror onoffline ononline onpagehide ' +
   'onpagereveal onpageshow onpageswap onpopstate onrejectionhandled onstorage ' +
   'onunhandledrejection onunload ' +
   // onwaitingforkey/onbegin——语料 helper match[0] 未入主循环名集，特例组字面
   // 钉面（与 part12 同表副本纪律）。
   'onbegin onwaitingforkey ' +
   'onseeked onseeking onselect onslotchange onstalled onsuspend onsubmit ' +
   'ontimeupdate ontoggle onvolumechange onwaiting onwebkitanimationend ' +
   'onwebkitanimationiteration onwebkitanimationstart onwebkittransitionend onwheel')
    .split(' ').forEach(function (h) { _zwSanEventHandlers[h] = true; });

  // 安全基线 removeElements（#built-in-safe-baseline-configuration——语料
  // sanitizer-removeUnsafe.html SAFE_BASELINE verbatim）。刀㊼（s10k60）：条目
  // 键名 ns→namespace 归一——SameEl 比较器读 namespace，旧键名使三条消费臂
  //（verdict safe 强制基线＋removeUnsafe 剔除/并入）恒失配从未生效（默认实例
  // removeElements 路径兜住无 config 面，显式 config 面暴露＝sethtml-safety
  // #3/#9-15 九 F 根因）。
  var _zwSanBaselineRemoveEls = [
    { name: 'base', namespace: _zwSanNsXhtml },
    { name: 'embed', namespace: _zwSanNsXhtml },
    { name: 'frame', namespace: _zwSanNsXhtml },
    { name: 'iframe', namespace: _zwSanNsXhtml },
    { name: 'object', namespace: _zwSanNsXhtml },
    { name: 'script', namespace: _zwSanNsXhtml },
    { name: 'script', namespace: _zwSanNsSvg },
    { name: 'use', namespace: _zwSanNsSvg }
  ];

  // 可整体替换元素（#non-replaceable-elements 之外全集——非替换三件 html/svg/math）。
  function _zwSanIsNonReplaceable(name, ns) {
    return (name === 'html' && ns === _zwSanNsXhtml) ||
      (name === 'svg' && ns === _zwSanNsSvg) ||
      (name === 'math' && ns === _zwSanNsMathml);
  }

  // ===== 默认配置全表（#built-in-safe-default-configuration；语料
  // sanitizer-default-config.html verbatim 提取。元素条目 [name, nsIdx, attrs?]：
  // nsIdx 0=XHTML 1=MathML 2=SVG；attrs 内 string=null ns、[name, nsIdx] 限定）=====
  var _zwSanDefaultElementsRaw = [
    ["math",1],["merror",1],["mfrac",1],["mi",1],["mmultiscripts",1],["mn",1],
    ["mo",1,["fence","form","largeop","lspace","maxsize","minsize","movablelimits","rspace","separator","stretchy","symmetric"]],
    ["mover",1,["accent"]],
    ["mpadded",1,["depth","height","lspace","voffset","width"]],
    ["mphantom",1],["mprescripts",1],["mroot",1],["mrow",1],["ms",1],
    ["mspace",1,["depth","height","width"]],
    ["msqrt",1],["mstyle",1],["msub",1],["msubsup",1],["msup",1],["mtable",1],
    ["mtd",1,["columnspan","rowspan"]],
    ["mtext",1],["mtr",1],
    ["munder",1,["accentunder"]],
    ["munderover",1,["accent","accentunder"]],
    ["semantics",1],
    // 刀k391（wptfyi-dom）：MathML 域 a 条目——默认配置 a 三域齐备（XHTML/
    // MathML/SVG 各 [href,hreflang,type]；语料 sanitizer-default-config 期望
    // config 与 sanitizer-mathml-elements [all]/[safe] 案：math a 保留、
    // xlink:href/download/ping/target 剥除）。缺条目时 math a 整元素被删
    // （probe1 实证 `<math></math>`）。
    // https://wicg.github.io/sanitizer-api/#get-default-configuration
    ["a",1,["href","hreflang","type"]],
    ["a",0,["href","hreflang","type"]],
    ["abbr",0],["address",0],["article",0],["aside",0],["b",0],["bdi",0],["bdo",0],
    ["blockquote",0,["cite"]],
    ["body",0],["br",0],["caption",0],["cite",0],["code",0],
    ["col",0,["span"]],
    ["colgroup",0,["span"]],
    ["data",0,["value"]],
    ["dd",0],
    ["del",0,["cite","datetime"]],
    ["dfn",0],["div",0],["dl",0],["dt",0],["em",0],["figcaption",0],["figure",0],
    ["footer",0],["h1",0],["h2",0],["h3",0],["h4",0],["h5",0],["h6",0],["head",0],
    ["header",0],["hgroup",0],["hr",0],["html",0],["i",0],
    ["ins",0,["cite","datetime"]],
    ["kbd",0],
    ["li",0,["value"]],
    ["main",0],["mark",0],["menu",0],["nav",0],
    ["ol",0,["reversed","start","type"]],
    ["p",0],["pre",0],["q",0],["rp",0],["rt",0],["ruby",0],["s",0],["samp",0],
    ["search",0],["section",0],["small",0],["span",0],["strong",0],["sub",0],
    ["sup",0],["table",0],["tbody",0],
    ["td",0,["colspan","headers","rowspan"]],
    ["tfoot",0],
    ["th",0,["abbr","colspan","headers","rowspan","scope"]],
    ["thead",0],
    ["time",0,["datetime"]],
    ["title",0],["tr",0],["u",0],["ul",0],["var",0],["wbr",0],
    ["a",2,["href","hreflang","type"]],
    ["circle",2,["cx","cy","pathLength","r"]],
    ["defs",2],["desc",2],
    ["ellipse",2,["cx","cy","pathLength","rx","ry"]],
    ["foreignObject",2,["height","width","x","y"]],
    ["g",2],
    ["line",2,["pathLength","x1","x2","y1","y2"]],
    ["marker",2,["markerHeight","markerUnits","markerWidth","orient","preserveAspectRatio","refX","refY","viewBox"]],
    ["metadata",2],
    ["path",2,["d","pathLength"]],
    ["polygon",2,["pathLength","points"]],
    ["polyline",2,["pathLength","points"]],
    ["rect",2,["height","pathLength","rx","ry","width","x","y"]],
    ["svg",2,["height","preserveAspectRatio","viewBox","width","x","y"]],
    ["text",2,["dx","dy","lengthAdjust","rotate","textLength","x","y"]],
    ["textPath",2,["lengthAdjust","method","path","side","spacing","startOffset","textLength"]],
    ["title",2],
    ["tspan",2,["dx","dy","lengthAdjust","rotate","textLength","x","y"]]
  ];
  var _zwSanDefaultAttributesRaw = ["alignment-baseline","baseline-shift","clip-path","clip-rule","color","color-interpolation","cursor","dir","direction","display","displaystyle","dominant-baseline","fill","fill-opacity","fill-rule","font-family","font-size","font-size-adjust","font-stretch","font-style","font-variant","font-weight","lang","letter-spacing","marker-end","marker-mid","marker-start","mathbackground","mathcolor","mathsize","opacity","paint-order","pointer-events","scriptlevel","shape-rendering","stop-color","stop-opacity","stroke","stroke-dasharray","stroke-dashoffset","stroke-linecap","stroke-linejoin","stroke-miterlimit","stroke-opacity","stroke-width","text-anchor","text-decoration","text-overflow","text-rendering","title","transform","transform-origin","unicode-bidi","vector-effect","visibility","white-space","word-spacing","writing-mode"];

  var _zwSanNsByIdx = [_zwSanNsXhtml, _zwSanNsMathml, _zwSanNsSvg];

  // ===== canonicalization helpers =====
  // 属性条目：string → {name, namespace:null}（attributes 方向默认 ns null——
  // spec #canonicalize-a-sanitizer-attribute）；object → name 强转 + namespace
  // 缺省/null 保留、""→null。键序 name→namespace。
  function _zwSanCanonAttrEntry(v) {
    if (v !== null && typeof v === 'object') {
      var n = String(v.name);
      var ns = v.namespace;
      if (ns === '' || ns === undefined) ns = null;
      else if (ns !== null) ns = String(ns);
      return { name: n, namespace: ns };
    }
    return { name: String(v), namespace: null };
  }
  function _zwSanCanonAttrList(arr) {
    var out = [];
    for (var i = 0; i < arr.length; i++) out.push(_zwSanCanonAttrEntry(arr[i]));
    return out;
  }
  // 允许方向元素条目：string → {name, namespace:XHTML, removeAttributes:[]}；
  // object → name 强转 + namespace 缺省（member 缺席→XHTML、显式 ""→null 化、
  // null 保留——config 页 normalization 脸 [{"name":"b","namespace":""}] 期望
  // null；字符串形 XHTML 缺省由 assert_elems 字符串分支 XHTML_NS 佐证）；带
  // attributes member → {name, namespace, attributes}，否则 removeAttributes:[]。
  // 用户提供 removeAttributes member 时保留（modifiers 双键形态输入面）。
  function _zwSanCanonElAllow(v) {
    var name, ns, attrs = null, rmAttrs = null;
    if (v !== null && typeof v === 'object') {
      name = String(v.name);
      ns = v.namespace;
      if (ns === undefined) ns = _zwSanNsXhtml;
      else if (ns === '') ns = null;
      else if (ns !== null) ns = String(ns);
      if (v.attributes !== undefined) attrs = _zwSanCanonAttrList(v.attributes);
      if (v.removeAttributes !== undefined) rmAttrs = _zwSanCanonAttrList(v.removeAttributes);
    } else {
      name = String(v);
      ns = _zwSanNsXhtml;
    }
    var e = { name: name, namespace: ns };
    if (attrs !== null) e.attributes = attrs;
    if (rmAttrs !== null) e.removeAttributes = rmAttrs;
    else if (attrs === null) e.removeAttributes = [];
    return e;
  }
  // 移除方向/rWC 元素条目：{name, namespace}（namespace member 缺席→XHTML、
  // 显式 ""→null、null 保留）。
  function _zwSanCanonElPlain(v) {
    if (v !== null && typeof v === 'object') {
      var ns = v.namespace;
      if (ns === undefined) ns = _zwSanNsXhtml;
      else if (ns === '') ns = null;
      else if (ns !== null) ns = String(ns);
      return { name: String(v.name), namespace: ns };
    }
    return { name: String(v), namespace: _zwSanNsXhtml };
  }
  // 处理指令条目：string → {target}；object → {target: String(target)}。
  function _zwSanCanonPi(v) {
    if (v !== null && typeof v === 'object') return { target: String(v.target) };
    return { target: String(v) };
  }

  // 排序：namespace null 先、ns 升序、name 升序（#dom-sanitizer-get）。
  function _zwSanNsNameCmp(a, b) {
    var an = a.namespace, bn = b.namespace;
    if (an === null && bn !== null) return -1;
    if (an !== null && bn === null) return 1;
    if (an !== null && bn !== null && an !== bn) return an < bn ? -1 : 1;
    if (a.name === b.name) return 0;
    return a.name < b.name ? -1 : 1;
  }
  function _zwSanTargetCmp(a, b) {
    if (a.target === b.target) return 0;
    return a.target < b.target ? -1 : 1;
  }
  function _zwSanSortList(list, cmp) {
    return list.slice().sort(cmp);
  }

  function _zwSanSameEl(a, b) { return a.name === b.name && a.namespace === b.namespace; }
  function _zwSanSameAttr(a, b) { return a.name === b.name && a.namespace === b.namespace; }
  // 刀㊻b（s10k59）：allow 方向条目名 case 不敏感比较——config 条目按作者书写
  // case（SVG 保留形态 "attributeName"），解析产物传参是 lower 化 local，exact
  // 恒失配致 attributeName 被 over-strip（语料 sanitizer-svg-animate 15F）。
  function _zwSanSameAttrCi(a, b) {
    return _zwSanAsciiLower(String(a.name)) === _zwSanAsciiLower(String(b.name)) &&
      a.namespace === b.namespace;
  }
  function _zwSanSamePi(a, b) { return a.target === b.target; }
  // 属性允许名单命中（允许方向 arm 共用）：解析产物属性 ns 恒 null（mock 桥
  // 无属性 namespaceURI），canon 字符串形/缺省 ns 条目归一 XHTML——XHTML 条目
  // 对 null-ns 实际属性放行（显式 null 命中走第一查；其余 ns 精确匹配）。
  // 条目名比对走 Ci 刀㊻b（case 不敏感兜底——负钉面普查 sanitizer-api 语料无
  // case 敏感反例；remove 方向仍 exact）。
  function _zwSanAttrAllowHit(list, local, ans) {
    if (!list || !list.length) return false;
    if (_zwSanListHas(list, { name: local, namespace: ans }, _zwSanSameAttrCi)) return true;
    if (ans !== _zwSanNsXhtml &&
        _zwSanListHas(list, { name: local, namespace: _zwSanNsXhtml }, _zwSanSameAttrCi)) return true;
    return false;
  }

  function _zwSanIsJsUrl(v) {
    var s = String(v == null ? '' : v);
    // URL 解析：全串剥 tab/LF/CR；scheme 段剥前导 C0 控制与空格（#sanitizer-api
    // javascript: 判定——语料 sanitizer-javascript-url.html 实证）。
    var rest = s.replace(/[\t\n\r]/g, '');
    var i = 0;
    while (i < rest.length && rest.charCodeAt(i) <= 0x20) i++;
    rest = rest.slice(i).toLowerCase();
    return rest.lastIndexOf('javascript:', 0) === 0;
  }

  // ===== 构造 canonicalization + 校验（#parse-sanitizer-config /
  // #validate-config——TypeError 矩阵）=====
  function _zwSanCanonConfig(raw) {
    var cfg = {};
    var hasEls = raw.elements !== undefined;
    var hasRemoveEls = raw.removeElements !== undefined;
    if (hasEls && hasRemoveEls) {
      throw new TypeError('Sanitizer: elements and removeElements are mutually exclusive.');
    }
    if (hasEls) {
      if (!Array.isArray(raw.elements)) {
        throw new TypeError('Sanitizer: elements must be an array.');
      }
      cfg.elements = [];
      for (var ie = 0; ie < raw.elements.length; ie++) {
        cfg.elements.push(_zwSanCanonElAllow(raw.elements[ie]));
      }
    } else {
      cfg.removeElements = [];
      if (hasRemoveEls) {
        if (!Array.isArray(raw.removeElements)) {
          throw new TypeError('Sanitizer: removeElements must be an array.');
        }
        for (var ire = 0; ire < raw.removeElements.length; ire++) {
          cfg.removeElements.push(_zwSanCanonElPlain(raw.removeElements[ire]));
        }
      }
    }
    var hasAttrs = raw.attributes !== undefined;
    var hasRemoveAttrs = raw.removeAttributes !== undefined;
    if (hasAttrs && hasRemoveAttrs) {
      throw new TypeError('Sanitizer: attributes and removeAttributes are mutually exclusive.');
    }
    if (hasAttrs) {
      if (!Array.isArray(raw.attributes)) {
        throw new TypeError('Sanitizer: attributes must be an array.');
      }
      cfg.attributes = _zwSanCanonAttrList(raw.attributes);
    } else {
      cfg.removeAttributes = [];
      if (hasRemoveAttrs) {
        if (!Array.isArray(raw.removeAttributes)) {
          throw new TypeError('Sanitizer: removeAttributes must be an array.');
        }
        cfg.removeAttributes = _zwSanCanonAttrList(raw.removeAttributes);
      }
    }
    // s10k64（刀52）：raw 无属性方向印记——runtime safe 漏斗 data-* 缺省放行
    //（语料 boolean-defaults `{}`：canon 缺省补写的 removeAttributes=[] 是
    // get() 方向面钉，不构成 runtime 收紧方向，data-foo 期望保留；显式
    // attributes/removeAttributes 方向在席则走命中判定）。get() 输出面零扰
    //（下划线键不进 out）。
    cfg.__zwNoAttrDirection = !hasAttrs && !hasRemoveAttrs;
    var hasPi = raw.processingInstructions !== undefined;
    var hasRemovePi = raw.removeProcessingInstructions !== undefined;
    if (hasPi && hasRemovePi) {
      throw new TypeError('Sanitizer: processingInstructions and removeProcessingInstructions are mutually exclusive.');
    }
    if (hasPi) {
      if (!Array.isArray(raw.processingInstructions)) {
        throw new TypeError('Sanitizer: processingInstructions must be an array.');
      }
      cfg.processingInstructions = [];
      for (var ip = 0; ip < raw.processingInstructions.length; ip++) {
        cfg.processingInstructions.push(_zwSanCanonPi(raw.processingInstructions[ip]));
      }
    } else {
      cfg.removeProcessingInstructions = [];
      if (hasRemovePi) {
        if (!Array.isArray(raw.removeProcessingInstructions)) {
          throw new TypeError('Sanitizer: removeProcessingInstructions must be an array.');
        }
        for (var irp = 0; irp < raw.removeProcessingInstructions.length; irp++) {
          cfg.removeProcessingInstructions.push(_zwSanCanonPi(raw.removeProcessingInstructions[irp]));
        }
      }
    }
    // comments：提供 dict 缺省 true（#parse-sanitizer-config——语料
    // boolean-defaults `new Sanitizer({}).get().comments===true` 实证）。
    cfg.comments = raw.comments !== undefined ? !!raw.comments : true;
    // 刀⑭（s10k14）：comments 显式真值印记——parseHTML 文档路径注释剥离取
    // raw dict 显式真值（实例缺省 true 是 get() 钉面；剥离面见
    // _zwSanParseHtmlImpl 漏斗），显式 comments:true 才豁免。
    cfg.__zwCommentsExplicitTrue = raw.comments === true;
    // 刀⑭（s10k14）：dataAttributes 显式真值印记——parseHTML safe 漏斗 data-*
    // 缺省剥取 raw 显式真值豁免（缺省 true 是 get()/直通面钉不可动；覆写面见
    // _zwSanParseHtmlImpl）。
    cfg.__zwDataAttrExplicitTrue = raw.dataAttributes === true;
    // 刀k392（wptfyi-dom）：javascriptURLs canon——dict 提供时缺省 true（WebIDL
    // dictionary 缺省；语料 boolean-defaults/config.html `new Sanitizer({}).
    // get().javascriptURLs===true` 实证），显式值 ToBoolean（null→false、
    // undefined 视缺席）。default（safe）配置在 _zwSanBuildDefaultCfg 置 false。
    // https://wicg.github.io/sanitizer-api/#sanitizerconfig-dictionary
    cfg.javascriptURLs = raw.javascriptURLs !== undefined ? !!raw.javascriptURLs : true;
    // 切片 8（wptfyi-dom，2026-11-24）：replaceWithChildrenElements 规范化入
    // canon（条目同 removeElements 形——string/{name,namespace}）。旧版 canon
    // 全缺该键 → verdict rWC 匹配恒落空（stream-html-sanitizer 模板解包族
    // 探针 p14 实证：`<div id=outer>` 原样落位零解包）；validate 的 dup/
    // non-replaceable 检查随在席生效。
    if (raw.replaceWithChildrenElements !== undefined) {
      if (!Array.isArray(raw.replaceWithChildrenElements)) {
        throw new TypeError('Sanitizer: replaceWithChildrenElements must be an array.');
      }
      cfg.replaceWithChildrenElements = [];
      for (var irw = 0; irw < raw.replaceWithChildrenElements.length; irw++) {
        cfg.replaceWithChildrenElements.push(_zwSanCanonElPlain(raw.replaceWithChildrenElements[irw]));
      }
    }
    // dataAttributes：attributes 方向可显式（缺省 true）；removeAttributes 方向
    // 存在即 TypeError（语料 removeAttributes+dataAttributes 互斥案）。
    // 校验在缺省前执行——validate 的 data-* 检查只认 raw 显式 true（语料
    // sethtml-with-custom-elements 三脸 attributes:["is","data-attr"] 无
    // dataAttributes 构造零异常 ground truth；先缺省 true 再校验会让
    // data-* 检查误炸——刀⑪ 电池 P2F 实证）；缺省 true 只服务过滤面
    // （#data-attributes data-* 直通）与 get() 输出（assert_config
    // PROPERTIES 含 dataAttributes，allow 方向 canon 恒在席）。
    if (hasAttrs) {
      cfg.dataAttributes = raw.dataAttributes !== undefined ? !!raw.dataAttributes : undefined;
    } else if (raw.dataAttributes !== undefined) {
      throw new TypeError('Sanitizer: dataAttributes is not allowed with removeAttributes.');
    }
    _zwSanValidateConfig(cfg);
    if (hasAttrs && cfg.dataAttributes === undefined) cfg.dataAttributes = true;
    return cfg;
  }

  function _zwSanDupCheck(list, same, msg) {
    for (var i = 0; i < list.length; i++) {
      for (var j = i + 1; j < list.length; j++) {
        if (same(list[i], list[j])) {
          throw new TypeError('Sanitizer: ' + msg);
        }
      }
    }
  }
  function _zwSanListHas(list, item, same) {
    for (var i = 0; i < list.length; i++) if (same(list[i], item)) return true;
    return false;
  }

  function _zwSanValidateConfig(cfg) {
    var elsAllow = cfg.elements;
    var elsRemove = cfg.removeElements;
    if (elsAllow) {
      _zwSanDupCheck(elsAllow, _zwSanSameEl, 'duplicate element in elements.');
    } else if (elsRemove) {
      _zwSanDupCheck(elsRemove, _zwSanSameEl, 'duplicate element in removeElements.');
    }
    var rwc = cfg.replaceWithChildrenElements;
    if (rwc) {
      _zwSanDupCheck(rwc, _zwSanSameEl, 'duplicate element in replaceWithChildrenElements.');
      for (var ir = 0; ir < rwc.length; ir++) {
        if (_zwSanIsNonReplaceable(rwc[ir].name, rwc[ir].namespace)) {
          throw new TypeError('Sanitizer: replaceWithChildrenElements contains a non-replaceable element.');
        }
        if (elsAllow && _zwSanListHas(elsAllow, rwc[ir], _zwSanSameEl)) {
          throw new TypeError('Sanitizer: replaceWithChildrenElements overlaps elements.');
        }
        if (elsRemove && _zwSanListHas(elsRemove, rwc[ir], _zwSanSameEl)) {
          throw new TypeError('Sanitizer: replaceWithChildrenElements overlaps removeElements.');
        }
      }
    }
    if (cfg.attributes) {
      _zwSanDupCheck(cfg.attributes, _zwSanSameAttr, 'duplicate attribute in attributes.');
    } else if (cfg.removeAttributes) {
      _zwSanDupCheck(cfg.removeAttributes, _zwSanSameAttr, 'duplicate attribute in removeAttributes.');
    }
    if (cfg.processingInstructions) {
      _zwSanDupCheck(cfg.processingInstructions, _zwSanSamePi, 'duplicate target in processingInstructions.');
    } else if (cfg.removeProcessingInstructions) {
      _zwSanDupCheck(cfg.removeProcessingInstructions, _zwSanSamePi, 'duplicate target in removeProcessingInstructions.');
    }
    // per-element 属性规则（#validate-config——attributes 允许方向）：
    // 条目内去重、与全局 attributes 无交集、dataAttributes 真时不允许 data-*。
    if (elsAllow && cfg.attributes) {
      for (var iea = 0; iea < elsAllow.length; iea++) {
        var ent = elsAllow[iea];
        if (ent.attributes) {
          _zwSanDupCheck(ent.attributes, _zwSanSameAttr, 'duplicate attribute in element entry.');
          for (var iea2 = 0; iea2 < ent.attributes.length; iea2++) {
            if (_zwSanListHas(cfg.attributes, ent.attributes[iea2], _zwSanSameAttr)) {
              throw new TypeError('Sanitizer: element entry attribute overlaps global attributes.');
            }
            if (cfg.dataAttributes && _zwSanAsciiLower(ent.attributes[iea2].name).lastIndexOf('data-', 0) === 0) {
              throw new TypeError('Sanitizer: data attribute with dataAttributes enabled.');
            }
          }
        }
        if (ent.removeAttributes) {
          _zwSanDupCheck(ent.removeAttributes, _zwSanSameAttr, 'duplicate attribute in element entry removeAttributes.');
          // 16.2.1.4（util.js assert_config_is_valid 步骤号）：条目
          // removeAttributes（缺省 « »）⊆ config[attributes]——违反 TypeError
          // （config 页「element[removeAttributes] should be a subset of
          // config[attributes]」ground truth；空数组循环零次恒真）。
          for (var irm4 = 0; irm4 < ent.removeAttributes.length; irm4++) {
            if (!_zwSanListHas(cfg.attributes, ent.removeAttributes[irm4], _zwSanSameAttr)) {
              throw new TypeError('Sanitizer: element entry removeAttributes must be a subset of attributes.');
            }
          }
        }
      }
    }
    // 16.3（util.js 步骤号，独立于 elements 在席——config 页
    // 「config[attributes] with a data attribute must not co-exist with
    // config[dataAttributes] set to true」无 elements 构造 ground truth）：
    if (cfg.attributes && cfg.dataAttributes) {
      for (var ig = 0; ig < cfg.attributes.length; ig++) {
        if (_zwSanAsciiLower(cfg.attributes[ig].name).lastIndexOf('data-', 0) === 0) {
          throw new TypeError('Sanitizer: data attribute with dataAttributes enabled.');
        }
      }
    }
    // removeAttributes 方向 per-element 规则：条目双带 attributes+removeAttributes
    // TypeError；条目 attributes 与全局 removeAttributes 交集 TypeError；
    // 条目 removeAttributes ⊆ 全局 removeAttributes 违反 TypeError；条目内部去重。
    if (elsAllow && cfg.removeAttributes) {
      for (var irm = 0; irm < elsAllow.length; irm++) {
        var entR = elsAllow[irm];
        if (entR.attributes && entR.removeAttributes) {
          throw new TypeError('Sanitizer: element entry cannot have both attributes and removeAttributes.');
        }
        if (entR.attributes) {
          _zwSanDupCheck(entR.attributes, _zwSanSameAttr, 'duplicate attribute in element entry.');
          for (var irm2 = 0; irm2 < entR.attributes.length; irm2++) {
            if (_zwSanListHas(cfg.removeAttributes, entR.attributes[irm2], _zwSanSameAttr)) {
              throw new TypeError('Sanitizer: element entry attribute overlaps removeAttributes.');
            }
          }
        }
        if (entR.removeAttributes) {
          _zwSanDupCheck(entR.removeAttributes, _zwSanSameAttr, 'duplicate attribute in element entry removeAttributes.');
          // 17.1.1.5（util.js 步骤号）：config[removeAttributes] ∩
          // element[removeAttributes] = ∅——相交 TypeError（config 页
          // 「config[removeAttributes] and element[removeAttributes] should
          // not intersect」ground truth）。旧版误为 ⊆ 检查（ modifiers 脸
          // 「allowAttribute with global rm + element's rm」构造炸根因——
          // standalone per-element removeAttributes 与全局名单独立合法）。
          for (var irm3 = 0; irm3 < entR.removeAttributes.length; irm3++) {
            if (_zwSanListHas(cfg.removeAttributes, entR.removeAttributes[irm3], _zwSanSameAttr)) {
              throw new TypeError('Sanitizer: element entry removeAttributes overlaps removeAttributes.');
            }
          }
        }
      }
    }
  }

  // ===== 默认配置实例（#built-in-safe-default-configuration）=====
  var _zwSanDefaultInstance = null;
  function _zwSanBuildDefaultCfg() {
    var cfg = { comments: false, dataAttributes: false };
    // 刀k392（wptfyi-dom）：默认（safe）配置 javascriptURLs=false——标量键
    // 齐备（语料 sanitizer-default-config 标量臂 + removeUnsafe with default
    // config `assert_false(before.javascriptURLs)` 实证）。
    // https://wicg.github.io/sanitizer-api/#get-default-configuration
    cfg.javascriptURLs = false;
    cfg.processingInstructions = [];
    cfg.elements = [];
    for (var i = 0; i < _zwSanDefaultElementsRaw.length; i++) {
      var raw = _zwSanDefaultElementsRaw[i];
      var e = { name: raw[0], namespace: _zwSanNsByIdx[raw[1]], attributes: [] };
      if (raw[2]) {
        for (var j = 0; j < raw[2].length; j++) {
          var a = raw[2][j];
          e.attributes.push(typeof a === 'string'
            ? { name: a, namespace: null }
            : { name: a[0], namespace: _zwSanNsByIdx[a[1]] });
        }
      }
      cfg.elements.push(e);
    }
    cfg.attributes = [];
    for (var k = 0; k < _zwSanDefaultAttributesRaw.length; k++) {
      cfg.attributes.push({ name: _zwSanDefaultAttributesRaw[k], namespace: null });
    }
    return cfg;
  }
  function _zwSanGetDefaultInstance() {
    if (_zwSanDefaultInstance === null) {
      _zwSanDefaultInstance = new Sanitizer('default');
    }
    return _zwSanDefaultInstance;
  }

  // ===== Sanitizer 接口（#sanitizer-interface；WebIDL interface object 形态）=====
  function _zwSanCloneAttr(a) { return { name: a.name, namespace: a.namespace }; }
  function _zwSanCloneEl(e) {
    var out = { name: e.name, namespace: e.namespace };
    if (e.attributes !== undefined) {
      out.attributes = _zwSanSortList(e.attributes, _zwSanNsNameCmp).map(_zwSanCloneAttr);
    }
    if (e.removeAttributes !== undefined) {
      out.removeAttributes = _zwSanSortList(e.removeAttributes, _zwSanNsNameCmp).map(_zwSanCloneAttr);
    }
    return out;
  }

  function Sanitizer(config) {
    var cfg;
    if (config === 'default' || config === undefined || config === null) {
      cfg = _zwSanBuildDefaultCfg();
    } else if (config !== null && typeof config === 'object') {
      cfg = _zwSanCanonConfig(config);
    } else {
      // 非 'default' 字符串/其他标量：WebIDL dict 语义宽松面——按空 dict。
      cfg = _zwSanCanonConfig({});
    }
    Object.defineProperty(this, '__zwSanCfg', { value: cfg });
  }

  Sanitizer.prototype.get = function () {
    var cfg = this.__zwSanCfg;
    var out = {};
    if (cfg.elements !== undefined) {
      out.elements = _zwSanSortList(cfg.elements, _zwSanNsNameCmp).map(_zwSanCloneEl);
    } else if (cfg.removeElements !== undefined) {
      out.removeElements = _zwSanSortList(cfg.removeElements, _zwSanNsNameCmp)
        .map(function (e) { return { name: e.name, namespace: e.namespace }; });
    }
    if (cfg.replaceWithChildrenElements !== undefined) {
      out.replaceWithChildrenElements = _zwSanSortList(cfg.replaceWithChildrenElements, _zwSanNsNameCmp)
        .map(function (e) { return { name: e.name, namespace: e.namespace }; });
    }
    if (cfg.attributes !== undefined) {
      out.attributes = _zwSanSortList(cfg.attributes, _zwSanNsNameCmp).map(_zwSanCloneAttr);
    } else if (cfg.removeAttributes !== undefined) {
      out.removeAttributes = _zwSanSortList(cfg.removeAttributes, _zwSanNsNameCmp).map(_zwSanCloneAttr);
    }
    if (cfg.processingInstructions !== undefined) {
      out.processingInstructions = _zwSanSortList(cfg.processingInstructions, _zwSanTargetCmp)
        .map(function (p) { return { target: p.target }; });
    } else if (cfg.removeProcessingInstructions !== undefined) {
      out.removeProcessingInstructions = _zwSanSortList(cfg.removeProcessingInstructions, _zwSanTargetCmp)
        .map(function (p) { return { target: p.target }; });
    }
    out.comments = cfg.comments;
    if (cfg.dataAttributes !== undefined) out.dataAttributes = cfg.dataAttributes;
    // 刀k392（wptfyi-dom）：javascriptURLs 恒在席（default false／dict 缺省
    // true——语料 boolean-defaults dataAttributes 注释明示两标量键 get() 形
    // 不对称：dataAttributes 缺席省键、javascriptURLs 键恒真值发射）。
    out.javascriptURLs = cfg.javascriptURLs;
    return out;
  };

  // ===== modifiers（#dom-sanitizer-allowelement 等十方法；方向内移动 + 冗余
  // 剥除——sanitizer-modifiers.html 合并案语义；返回值 true=有变化）=====
  function _zwSanStripMatches(list, pool, same) {
    var out = [];
    for (var i = 0; i < list.length; i++) {
      if (!_zwSanListHas(pool, list[i], same)) out.push(list[i]);
    }
    return out;
  }
  function _zwSanGetMatchingElEntry(cfg, name, ns) {
    if (!cfg.elements) return null;
    for (var i = 0; i < cfg.elements.length; i++) {
      if (cfg.elements[i].name === name && cfg.elements[i].namespace === ns) return cfg.elements[i];
    }
    return null;
  }
  Sanitizer.prototype.allowElement = function (element) {
    if (arguments.length < 1) {
      throw new TypeError("Failed to execute 'allowElement' on 'Sanitizer': 1 argument required, but only 0 present.");
    }
    var cfg = this.__zwSanCfg;
    var entry = _zwSanCanonElAllow(element);
    var hadAttrs = element !== null && typeof element === 'object' && element.attributes !== undefined;
    var hadRm = element !== null && typeof element === 'object' && element.removeAttributes !== undefined;
    // 原始输入 member（canon 形、未剥）——attrs/rm 交叉剥除的基准（modifiers
    // 语料三臂腿 {p, attributes:[含 lang], removeAttributes:[含 lang]} 双向
    // 佐证：条目双带时 attrs 侧让位，rm 侧成员仅在全局名单方向有效时保留）。
    var rawAttrs = hadAttrs ? entry.attributes : null;
    var rawRm = hadRm ? entry.removeAttributes : null;
    if (cfg.elements) {
      // elements 方向：rWC 命中先剔除（config 页「Test elements
      // replacewithchildren」allowElement({div}) rWC 移动臂）。
      var changed = false;
      if (cfg.replaceWithChildrenElements) {
        for (var irw = 0; irw < cfg.replaceWithChildrenElements.length; irw++) {
          if (_zwSanSameEl(cfg.replaceWithChildrenElements[irw], entry)) {
            cfg.replaceWithChildrenElements.splice(irw, 1); changed = true; break;
          }
        }
      }
      var existing = _zwSanGetMatchingElEntry(cfg, entry.name, entry.namespace);
      // 条目 member 归一（新条目与替换共用）：
      // rm −= 全局 removeAttributes；cfg.attributes 在席（allow 方向，rm 为
      //   合法覆盖机制）→ rm ∩ 全局 attributes；缺席（remove 方向，条目 rm
      //   仅在不在全局任何名单时才具元素级禁用语义）→ rm −= 原始 attrs。
      // attrs −= 全局 attributes −= 全局 removeAttributes −= 原始 rm。
      if (hadRm) {
        var rmN = _zwSanStripMatches(rawRm, cfg.removeAttributes || [], _zwSanSameAttr);
        if (cfg.attributes) {
          var kept = [];
          for (var ikr = 0; ikr < rmN.length; ikr++) {
            if (_zwSanListHas(cfg.attributes, rmN[ikr], _zwSanSameAttr)) kept.push(rmN[ikr]);
          }
          rmN = kept;
        } else if (hadAttrs) {
          rmN = _zwSanStripMatches(rmN, rawAttrs, _zwSanSameAttr);
        }
        entry.removeAttributes = _zwSanAttrListDedup(rmN);
      }
      if (hadAttrs) {
        var atN = _zwSanStripMatches(rawAttrs, cfg.attributes || [], _zwSanSameAttr);
        atN = _zwSanStripMatches(atN, cfg.removeAttributes || [], _zwSanSameAttr);
        if (hadRm) atN = _zwSanStripMatches(atN, rawRm, _zwSanSameAttr);
        entry.attributes = _zwSanAttrListDedup(atN);
      }
      if (existing) {
        // 已存在：member 替换语义（config 页「attribute-per-element sets
        // (i.e. overwrites)」+ modifiers 全序列 ground truth）——输入提供
        // 的 member 归一替换（含去重；输入 member 本身含重复即计变化——
        // ["dir","dir"]→["dir"] 值同仍返 true）；未提供的 member 删键
        // （attributes 与 removeAttributes 对称——三臂腿期望 rm:undefined
        // 与 rm-only 腿期望 attrs:undefined 双向佐证）；纯条目（双无）=
        // 重置缺省形：attrs 删键、rm 置 []（{name:"p"}→{attrs:undefined,
        // removeAttributes:[]} 脸；再调用纯条目零变化→false）。
        var c2 = false;
        if (hadAttrs) {
          if (_zwSanAttrListHasDup(rawAttrs)) c2 = true;
          // 宽松等价（键缺席 ≡ 空数组）——同输入重复应用时归一剥空与既有
          // 缺席状态逐值相同（modifiers 三臂腿重复调用期望 false；严格比较
          // 在此误计 changed）。
          if (!_zwSanAttrListEqLoose(existing.attributes, entry.attributes)) {
            if (!entry.attributes.length) delete existing.attributes;
            else existing.attributes = entry.attributes;
            c2 = true;
          }
        } else if (existing.attributes !== undefined) {
          delete existing.attributes; c2 = true;
        }
        if (hadRm) {
          if (_zwSanAttrListHasDup(rawRm)) c2 = true;
          if (!_zwSanAttrListEqLoose(existing.removeAttributes, entry.removeAttributes)) {
            if (!entry.removeAttributes.length) delete existing.removeAttributes;
            else existing.removeAttributes = entry.removeAttributes;
            c2 = true;
          }
        } else if (!hadAttrs) {
          // 纯条目重置缺省形（rm 置 []——canon 缺省形）。
          if (!_zwSanAttrListEq(existing.removeAttributes, [])) {
            existing.removeAttributes = []; c2 = true;
          }
        } else if (existing.removeAttributes !== undefined) {
          delete existing.removeAttributes; c2 = true;
        }
        return changed || c2;
      }
      // 新条目：attrs 剥空删键；rm 剥空——用户 member→删键（显式空意图），
      // canon 缺省形→保留 []（config 页「Test elements addition」
      // {name:"bla",…,removeAttributes:[]} + modifiers 脸 {name:"p"}→[]）。
      if (hadAttrs && !entry.attributes.length) delete entry.attributes;
      if (hadRm && !entry.removeAttributes.length) delete entry.removeAttributes;
      cfg.elements.push(entry);
      return true;
    }
    // removeElements 方向（统一允许语义——config 页「Test elements
    // removal」{p,XHTML} present 剔除 + modifiers 脸 rm:[] 剔除；带
    // attributes member 或非空 removeAttributes member 拒绝）。
    if (hadAttrs) return false;
    if (hadRm && rawRm.length) return false;
    if (_zwSanListHas(cfg.removeElements, entry, _zwSanSameEl)) {
      for (var ire2 = 0; ire2 < cfg.removeElements.length; ire2++) {
        if (_zwSanSameEl(cfg.removeElements[ire2], entry)) { cfg.removeElements.splice(ire2, 1); break; }
      }
      return true;
    }
    if (cfg.replaceWithChildrenElements && _zwSanListHas(cfg.replaceWithChildrenElements, entry, _zwSanSameEl)) {
      for (irw = 0; irw < cfg.replaceWithChildrenElements.length; irw++) {
        if (_zwSanSameEl(cfg.replaceWithChildrenElements[irw], entry)) {
          cfg.replaceWithChildrenElements.splice(irw, 1); break;
        }
      }
      return true;
    }
    return false;
  };
  function _zwSanAttrListHasDup(list) {
    if (!list) return false;
    for (var i = 0; i < list.length; i++) {
      for (var j = i + 1; j < list.length; j++) {
        if (_zwSanSameAttr(list[i], list[j])) return true;
      }
    }
    return false;
  }
  function _zwSanAttrListDedup(list) {
    var out = [];
    for (var i = 0; i < list.length; i++) {
      if (!_zwSanListHas(out, list[i], _zwSanSameAttr)) out.push(list[i]);
    }
    return out;
  }
  function _zwSanAttrListEq(a, b) {
    var la = a === undefined ? -1 : a.length;
    var lb = b === undefined ? -1 : b.length;
    if (la !== lb) return false;
    if (la < 0) return true;
    for (var i = 0; i < la; i++) {
      if (!_zwSanSameAttr(a[i], b[i])) return false;
    }
    return true;
  }
  // 宽松版：键缺席与空数组等价（归一剥空后的比较基准）——纯条目重置分支
  // 需要区分缺席与 []（rm 置 [] 即变化），不用此版。
  function _zwSanAttrListEqLoose(a, b) {
    var la = a === undefined ? 0 : a.length;
    var lb = b === undefined ? 0 : b.length;
    if (la !== lb) return false;
    for (var i = 0; i < la; i++) {
      if (!_zwSanSameAttr(a[i], b[i])) return false;
    }
    return true;
  }
  // removeElement：elements 方向 → 从 elements/rWC 剔；removeElements 方向 →
  // 从 rWC 剔并落 removeElements（已在则 false）；缺席则入 removeElements。
  Sanitizer.prototype.removeElement = function (element) {
    if (arguments.length < 1) {
      throw new TypeError("Failed to execute 'removeElement' on 'Sanitizer': 1 argument required, but only 0 present.");
    }
    var cfg = this.__zwSanCfg;
    var entry = _zwSanCanonElPlain(element);
    if (cfg.elements) {
      var changed = false;
      for (var i = 0; i < cfg.elements.length; i++) {
        if (_zwSanSameEl(cfg.elements[i], entry)) { cfg.elements.splice(i, 1); changed = true; break; }
      }
      if (cfg.replaceWithChildrenElements) {
        for (var j = 0; j < cfg.replaceWithChildrenElements.length; j++) {
          if (_zwSanSameEl(cfg.replaceWithChildrenElements[j], entry)) {
            cfg.replaceWithChildrenElements.splice(j, 1); changed = true; break;
          }
        }
      }
      return changed;
    }
    for (var k = 0; k < cfg.removeElements.length; k++) {
      if (_zwSanSameEl(cfg.removeElements[k], entry)) return false;
    }
    if (cfg.replaceWithChildrenElements) {
      for (var m = 0; m < cfg.replaceWithChildrenElements.length; m++) {
        if (_zwSanSameEl(cfg.replaceWithChildrenElements[m], entry)) {
          cfg.replaceWithChildrenElements.splice(m, 1);
          cfg.removeElements.push({ name: entry.name, namespace: entry.namespace });
          return true;
        }
      }
    }
    cfg.removeElements.push({ name: entry.name, namespace: entry.namespace });
    return true;
  };
  // replaceElementWithChildren：缺席 rWC 且非替换件 → 从 elements/removeElements
  // 剔（若有）并入 rWC；已在 rWC 或非替换件 → false（无变化）。
  Sanitizer.prototype.replaceElementWithChildren = function (element) {
    if (arguments.length < 1) {
      throw new TypeError("Failed to execute 'replaceElementWithChildren' on 'Sanitizer': 1 argument required, but only 0 present.");
    }
    var cfg = this.__zwSanCfg;
    var entry = _zwSanCanonElPlain(element);
    if (_zwSanIsNonReplaceable(entry.name, entry.namespace)) return false;
    if (cfg.replaceWithChildrenElements &&
        _zwSanListHas(cfg.replaceWithChildrenElements, entry, _zwSanSameEl)) return false;
    if (cfg.elements) {
      for (var i = 0; i < cfg.elements.length; i++) {
        if (_zwSanSameEl(cfg.elements[i], entry)) { cfg.elements.splice(i, 1); break; }
      }
    } else if (cfg.removeElements) {
      for (var j = 0; j < cfg.removeElements.length; j++) {
        if (_zwSanSameEl(cfg.removeElements[j], entry)) { cfg.removeElements.splice(j, 1); break; }
      }
    }
    if (!cfg.replaceWithChildrenElements) cfg.replaceWithChildrenElements = [];
    cfg.replaceWithChildrenElements.push({ name: entry.name, namespace: entry.namespace });
    return true;
  };
  // allowAttribute：attributes 方向 → 全局允许 + 各元素条目 attributes 剥冗余；
  // removeAttributes 方向 → 全局禁用追加 + 各元素条目 attributes 剥命中项。
  Sanitizer.prototype.allowAttribute = function (attribute) {
    if (arguments.length < 1) {
      throw new TypeError("Failed to execute 'allowAttribute' on 'Sanitizer': 1 argument required, but only 0 present.");
    }
    var cfg = this.__zwSanCfg;
    var attr = _zwSanCanonAttrEntry(attribute);
    if (cfg.attributes) {
      if (_zwSanListHas(cfg.attributes, attr, _zwSanSameAttr)) return false;
      cfg.attributes.push({ name: attr.name, namespace: attr.namespace });
      _zwSanStripAttrFromElements(cfg, attr);
      return true;
    }
    // removeAttributes 方向（corpus sanitizer-modifiers「allowAttribute() with
    // global removeAttributes」ground truth）：在名单＝被禁——剥除恢复允许→
    // true（空名单不删键——assert_config 断言 removeAttributes: [] 在席）；
    // 缺席＝默认已允许——零变化→false。旧版双向反置（在名单返 false、缺席
    // 无条件推入名单把默认允许属性反禁）——immutable 语料 allowAttribute("id")
    // 脸（div#allowed 丢 id → null）＋modifiers 族红脸同根因。刀⑩ 修。
    var _aaIdx = -1;
    if (cfg.removeAttributes) {
      for (var _aai = 0; _aai < cfg.removeAttributes.length; _aai++) {
        if (_zwSanSameAttr(cfg.removeAttributes[_aai], attr)) { _aaIdx = _aai; break; }
      }
    }
    if (_aaIdx < 0) return false;
    cfg.removeAttributes.splice(_aaIdx, 1);
    return true;
  };
  // removeAttribute：attributes 方向 → 全局允许剔除（缺席不 false——元素条目面
  // 仍可能变化）；removeAttributes 方向 → 全局禁用追加；两向均剥元素条目
  // attributes 与 removeAttributes 命中项（modifiers 语料 removeAttribute
  // 双列表剥除案）。
  Sanitizer.prototype.removeAttribute = function (attribute) {
    if (arguments.length < 1) {
      throw new TypeError("Failed to execute 'removeAttribute' on 'Sanitizer': 1 argument required, but only 0 present.");
    }
    var cfg = this.__zwSanCfg;
    var attr = _zwSanCanonAttrEntry(attribute);
    var changed = false;
    if (cfg.attributes) {
      for (var i = 0; i < cfg.attributes.length; i++) {
        if (_zwSanSameAttr(cfg.attributes[i], attr)) { cfg.attributes.splice(i, 1); changed = true; break; }
      }
    } else {
      if (_zwSanListHas(cfg.removeAttributes, attr, _zwSanSameAttr)) return false;
      cfg.removeAttributes.push({ name: attr.name, namespace: attr.namespace });
      changed = true;
    }
    if (_zwSanStripAttrFromElements(cfg, attr, true)) changed = true;
    if (cfg.elements) {
      for (var k = 0; k < cfg.elements.length; k++) {
        var ent = cfg.elements[k];
        if (ent.removeAttributes) {
          var after = _zwSanStripMatches(ent.removeAttributes, [attr], _zwSanSameAttr);
          if (after.length !== ent.removeAttributes.length) changed = true;
          // 剥空保留 []（modifiers「removeAttribute with global attributes and
          // elements」期望 {attributes:[], removeAttributes:[]} 双键在席）。
          ent.removeAttributes = after;
        }
      }
    }
    return changed;
  };
  function _zwSanStripAttrFromElements(cfg, attr, keepEmpty) {
    if (!cfg.elements) return false;
    var changed = false;
    for (var i = 0; i < cfg.elements.length; i++) {
      var ent = cfg.elements[i];
      if (ent.attributes) {
        var after = _zwSanStripMatches(ent.attributes, [attr], _zwSanSameAttr);
        if (after.length !== ent.attributes.length) changed = true;
        ent.attributes = after;
        if (!after.length && !keepEmpty) delete ent.attributes;
      }
    }
    return changed;
  }
  // PI modifiers：allow 方向追加/剔除；remove 方向对称。allow 的 remove 方向
  // 修正：在名单＝被禁——剥除恢复处理→true（config 页「Test
  // processingInstructions removal」{t1} 剥除→2 脸）；缺席＝默认处理→false。
  Sanitizer.prototype.allowProcessingInstruction = function (pi) {
    if (arguments.length < 1) {
      throw new TypeError("Failed to execute 'allowProcessingInstruction' on 'Sanitizer': 1 argument required, but only 0 present.");
    }
    var cfg = this.__zwSanCfg;
    var item = _zwSanCanonPi(pi);
    if (cfg.processingInstructions) {
      if (_zwSanListHas(cfg.processingInstructions, item, _zwSanSamePi)) return false;
      cfg.processingInstructions.push({ target: item.target });
      return true;
    }
    for (var i = 0; i < cfg.removeProcessingInstructions.length; i++) {
      if (_zwSanSamePi(cfg.removeProcessingInstructions[i], item)) {
        cfg.removeProcessingInstructions.splice(i, 1);
        return true;
      }
    }
    return false;
  };
  Sanitizer.prototype.removeProcessingInstruction = function (pi) {
    if (arguments.length < 1) {
      throw new TypeError("Failed to execute 'removeProcessingInstruction' on 'Sanitizer': 1 argument required, but only 0 present.");
    }
    var cfg = this.__zwSanCfg;
    var item = _zwSanCanonPi(pi);
    if (cfg.processingInstructions) {
      for (var i = 0; i < cfg.processingInstructions.length; i++) {
        if (_zwSanSamePi(cfg.processingInstructions[i], item)) {
          cfg.processingInstructions.splice(i, 1);
          return true;
        }
      }
      return false;
    }
    if (_zwSanListHas(cfg.removeProcessingInstructions, item, _zwSanSamePi)) return false;
    cfg.removeProcessingInstructions.push({ target: item.target });
    return true;
  };
  Sanitizer.prototype.setComments = function (v) {
    if (arguments.length < 1) {
      throw new TypeError("Failed to execute 'setComments' on 'Sanitizer': 1 argument required, but only 0 present.");
    }
    // 刀k392（wptfyi-dom）：返回值＝有变化（modifiers 语义；语料 modifiers
    // setComments 矩阵 assert_false/true 返回值断言实证）。
    var nv = v ? true : false;
    var changed = this.__zwSanCfg.comments !== nv;
    this.__zwSanCfg.comments = nv;
    return changed;
  };
  Sanitizer.prototype.setDataAttributes = function (v) {
    if (arguments.length < 1) {
      throw new TypeError("Failed to execute 'setDataAttributes' on 'Sanitizer': 1 argument required, but only 0 present.");
    }
    // 刀k392：canon 缺席（{} 形移除方向）时有效 prev 取 dictionary 缺省
    // true（语料 modifiers setDataAttributes 矩阵首步 {attributes:[]} 补写
    // true 形 assert_false 实证）。
    var nv = v ? true : false;
    var prev = this.__zwSanCfg.dataAttributes === undefined ? true : this.__zwSanCfg.dataAttributes;
    var changed = prev !== nv;
    this.__zwSanCfg.dataAttributes = nv;
    return changed;
  };
  Sanitizer.prototype.setJavascriptURLs = function (v) {
    if (arguments.length < 1) {
      throw new TypeError("Failed to execute 'setJavascriptURLs' on 'Sanitizer': 1 argument required, but only 0 present.");
    }
    // 刀k392：同 setComments 形——返回值＝有变化（语料 modifiers/
    // config.html javascriptURLs 矩阵返回值断言实证）。
    var nv = v ? true : false;
    var changed = this.__zwSanCfg.javascriptURLs !== nv;
    this.__zwSanCfg.javascriptURLs = nv;
    return changed;
  };
  // removeUnsafe（#dom-sanitizer-removeunsafe）：allow 方向干净面零变化（默认
  // 配置两案实证——elements/attributes 存在时仅剥基线命中条目，键保持）；
  // 无 allow 方向时补基线 removeElements/removeAttributes。刀k392：javascriptURLs
  // 强制 false（语料 removeUnsafe「sets javascriptURLs to false」+ javascript-url
  // 段 2 `{}` after removeUnsafe() unsafe 剥除实证）；返回值＝有变化
  // （modifiers 同族语义——语料 subtest `let changed = s.removeUnsafe();
  // assert_true(changed)` 实证）。
  // https://wicg.github.io/sanitizer-api/#dom-sanitizer-removeunsafe
  Sanitizer.prototype.removeUnsafe = function () {
    var cfg = this.__zwSanCfg;
    var changed = false;
    if (cfg.elements !== undefined) {
      var filtered = [];
      for (var i = 0; i < cfg.elements.length; i++) {
        var e = cfg.elements[i];
        var unsafe = false;
        for (var j = 0; j < _zwSanBaselineRemoveEls.length; j++) {
          if (_zwSanSameEl(e, _zwSanBaselineRemoveEls[j])) { unsafe = true; break; }
        }
        if (!unsafe) filtered.push(e);
      }
      if (filtered.length !== cfg.elements.length) changed = true;
      cfg.elements = filtered;
    } else {
      if (cfg.removeElements === undefined) cfg.removeElements = [];
      for (var k = 0; k < _zwSanBaselineRemoveEls.length; k++) {
        var b = _zwSanBaselineRemoveEls[k];
        if (!_zwSanListHas(cfg.removeElements, b, _zwSanSameEl)) {
          cfg.removeElements.push({ name: b.name, namespace: b.namespace });
          changed = true;
        }
      }
    }
    if (cfg.attributes !== undefined) {
      var fAttrs = [];
      for (var m = 0; m < cfg.attributes.length; m++) {
        if (!_zwSanEventHandlers[_zwSanAsciiLower(cfg.attributes[m].name)]) fAttrs.push(cfg.attributes[m]);
      }
      if (fAttrs.length !== cfg.attributes.length) changed = true;
      cfg.attributes = fAttrs;
    } else {
      if (cfg.removeAttributes === undefined) cfg.removeAttributes = [];
      for (var hn in _zwSanEventHandlers) {
        var ha = { name: hn, namespace: null };
        if (!_zwSanListHas(cfg.removeAttributes, ha, _zwSanSameAttr)) {
          cfg.removeAttributes.push(ha);
          changed = true;
        }
      }
    }
    if (cfg.replaceWithChildrenElements) {
      var fRwc = [];
      for (var r = 0; r < cfg.replaceWithChildrenElements.length; r++) {
        if (!_zwSanIsNonReplaceable(cfg.replaceWithChildrenElements[r].name,
            cfg.replaceWithChildrenElements[r].namespace)) fRwc.push(cfg.replaceWithChildrenElements[r]);
      }
      if (fRwc.length !== cfg.replaceWithChildrenElements.length) changed = true;
      cfg.replaceWithChildrenElements = fRwc;
    }
    if (cfg.javascriptURLs !== false) {
      cfg.javascriptURLs = false;
      changed = true;
    }
    return changed;
  };

  // ===== 过滤引擎（materialize-then-filter 的 filter 臂）=====
  // 节点数组就地过滤（mock 域）：元素（remove/unwrap/keep + 属性面）、注释
  //（comments）、PI（processingInstructions 面）；文本恒保留。
  // s10k66（刀54）：deferRwc——string-face（sel/handle 写链）的 unwrap 延迟展开
  //（标记 data-zw-rwc-unwrap 后元素保形序列化，写后由 `_zwSanRwcPostPass`（part05
  // 桥导出）在真树以子节点原位替换）：table-family 元素经 serialize→reparse 回环
  // 必丢其松散 family 子（tbody/tr/td 等 body-context 解析忽略标签＝
  // sethtml-tree-construction #71），元素保形则回环无损。target 域（就地 splice
  // 无回环）、sanitizeString 串消费面、parseHTML 漏斗（doc 写后 pass 缺钉面）不传
  // ＝既有 splice 行为零变化。子树递归同传（嵌套 rWC 元素保形序列化，标记随
  // 回环保存）；template content 递归不传（content 不进序列化面，标记会失联）。
  // 链上 battery 回潮订正：延迟展开只对 table-family 目标生效——其余目标（div/
  // b/i/custom-element）回环本无损，且元素必须从**未物化面**消失（custom-elements
  // 「element is replaced」钉面：`<div is=x-div>` rWC 后 constructed/connected
  // 恒 0——保形写入会经 is= 升级 machinery 物化，constructed=1 回潮）。
  var _ZW_SAN_RWC_DEFER_TAGS = {
    table: 1, thead: 1, tbody: 1, tfoot: 1, tr: 1,
    td: 1, th: 1, caption: 1, colgroup: 1, col: 1
  };
  // k389：过滤移除后相邻 text 节点合并。旧管线（buildBodyTree→filter→
  // serialize→legacy re-parse）经序列化回环免费获得合并（tc14「ab」/tc18
  // rWC template「ab」期望单 text）；嫁接臂跳过序列化，需显式补齐。递归下钻
  // 元素子树；template content（_zwTplContentKids 域）不在 childNodes，无移
  // 除即无邻接，不进入。
  function _zwSanCoalesceTexts(kids) {
    for (var i = 0; i < kids.length; i++) {
      var n = kids[i];
      if (!n) continue;
      if (n.nodeType === 3 && i > 0 && kids[i - 1] && kids[i - 1].nodeType === 3) {
        var prev = kids[i - 1];
        try {
          prev.data = String(prev.data == null ? '' : prev.data)
            + String(n.data == null ? '' : n.data);
        } catch (_eK389cd) {}
        kids.splice(i, 1);
        i--;
        continue;
      }
      if (n.nodeType === 1 && n.childNodes && n.childNodes.length) {
        _zwSanCoalesceTexts(n.childNodes);
      }
    }
  }
  // owner=k398：kids 数组的属主节点（递归臂＝当前元素；顶层臂由调用方传
  // builder 容器/body mock）——unwrap 提升子 reparent 到它，防序列化文本臂
  // 按已移除 rawtext 元素的陈旧 parentNode 直出字面（重解析重 tokenize 成真
  // 元素——script-tokenizer 语料 got B/IMG expected Text 实证形）。
  function _zwSanFilterList(kids, san, safe, deferRwc, owner) {
    var cfg = san.__zwSanCfg;
    for (var i = kids.length - 1; i >= 0; i--) {
      var n = kids[i];
      if (!n || typeof n.nodeType !== 'number') continue;
      if (n.nodeType === 1) {
        var g = n.childNodes;
        if (g && g.length) _zwSanFilterList(g, san, safe, deferRwc, n);
        // template contents 子树同域消毒（spec contents 属节点树；mock 面
        // template 子在 content fragment 不在 childNodes——旧版整跳 content，
        // per-element 属性方向在模板内不生效 12 案）。
        // https://html.spec.whatwg.org/multipage/scripting.html#the-template-element
        try {
          var gT = n.content && n.content.childNodes;
          if (gT && gT.length) _zwSanFilterList(gT, san, safe, undefined, n.content || n);
        } catch (_eTplF) {}
        var vd = _zwSanElementVerdict(n, cfg, safe);
        if (vd.v === 'remove') {
          kids.splice(i, 1);
        } else if (vd.v === 'unwrap') {
          if (deferRwc && _ZW_SAN_RWC_DEFER_TAGS[_zwSanElName(n)]) {
            // s10k66（刀54）：延迟展开（仅 table-family 目标）——标记属性随元素
            // 完整序列化（attrs 未过滤面无碍：元素在写后 pass 随移位移除，不进
            // 终树；子树已在上递归过滤）。非 family 目标走下方就地 splice
            //（CE 未物化钉面，见上注）。
            try { n.setAttribute('data-zw-rwc-unwrap', ''); } catch (_eRwcMk) {}
          } else {
            var inner = n.childNodes || [];
            var args = [i, 1];
            // k356（wptfyi-dom）：foster 元数据随解包下放——被解包元素自身带
            // foster 落位元数据（__zwF，流式记账底座 deep_entry_json_unsafe_m
            // 发射）而子无时，子继承该目标。spec 形：rwce 元素在表族 foster 域
            // 被 span token foster 到 table 前，其子 token 的落位＝同一 foster
            // 位；解包剥掉元素皮后若不下放，子按普通 token append（shape1
            // text/bold 滞留实证）。非流条目（innerHTML 面）无 __zwF 零赋值。
            var _k356uwF = null;
            try { _k356uwF = (n.__zwF != null) ? n.__zwF : null; } catch (_eK356uw) { _k356uwF = null; }
            for (var j = 0; j < inner.length; j++) {
              var _k356uwC = inner[j];
              if (_k356uwF != null && _k356uwC) {
                try { if (_k356uwC.__zwF == null) _k356uwC.__zwF = _k356uwF; } catch (_eK356uwF) {}
              }
              // k398：提升子 reparent 新属主——旧父（被解包元素）已出树，
              // 陈旧 parentNode 使 `_zwMSerialize` 文本臂按 rawtext 族直出
              // 字面（script/style/xmp…），重解析回环重 tokenize 成真元素
              //（`got B expected Text` 实证形）。owner 缺席（调用方未传）
              // 保持旧行为零扰。globalThis 跨单元供给（part03 _zwK91Set）。
              if (owner != null && _k356uwC) {
                try {
                  if (typeof globalThis._zwK91Set === 'function') {
                    globalThis._zwK91Set(_k356uwC, 'parentNode', owner);
                  }
                } catch (_eK398rp) {}
              }
              args.push(_k356uwC);
            }
            Array.prototype.splice.apply(kids, args);
          }
        } else {
          _zwSanFilterElementAttrs(n, cfg, safe, vd.entry);
        }
      } else if (n.nodeType === 8) {
        // s10k64（刀52）：safe 漏斗按 raw 显式真值判（{} 形 canon comments=true
        // 是 get() 钉面——语料 boolean-defaults safe `{}` 期望注释剥除；
        // {comments:true} 显式真才保留）；unsafe 漏斗保留 canon 布尔（unsafe
        // `{}` 期望保留、显式 false 剥除）。k⑭ parseHTML 预剥离同语义零扰。
        if (safe ? !cfg.__zwCommentsExplicitTrue : !cfg.comments) kids.splice(i, 1);
      } else if (n.nodeType === 7) {
        if (!_zwSanPiAllowed(n, cfg, safe)) kids.splice(i, 1);
      }
    }
  }
  function _zwSanElName(n) {
    // SVG/MathML 名大小写敏感（语料 names.html feBlend/textPath）；XHTML ASCII-ci。
    var ln = null;
    try { ln = n.localName != null ? String(n.localName) : null; } catch (e) { ln = null; }
    if (ln === null) {
      try { ln = String(n.tagName || ''); } catch (e2) { ln = ''; }
    }
    return ln;
  }
  function _zwSanElNs(n) {
    try { return n.namespaceURI == null ? null : String(n.namespaceURI); } catch (e) { return null; }
  }
  // 元素 verdict：返回 {v: 'remove'|'unwrap'|'keep', entry}——entry=elements
  // 允许方向的命中条目（per-element attributes 过滤面；返回值传递而非节点写面
  // ——handle 域 proxy 的 set trap 会把未知属性误写引擎）。
  function _zwSanElementVerdict(n, cfg, safe) {
    var ln = _zwSanElName(n);
    var ns = _zwSanElNs(n);
    var isXhtml = ns === _zwSanNsXhtml || ns === null;
    var name = isXhtml ? _zwSanAsciiLower(ln) : ln;
    var probe = { name: name, namespace: ns };
    // 1. safe 强制基线（setHTML/parseHTML——unsafe 方法仅用户配置）。
    if (safe) {
      for (var b = 0; b < _zwSanBaselineRemoveEls.length; b++) {
        if (_zwSanSameEl(probe, _zwSanBaselineRemoveEls[b])) return { v: 'remove', entry: null };
      }
    }
    // 2. rWC（modifiers 动态面 + validate 允许的显式输入）。
    if (cfg.replaceWithChildrenElements &&
        _zwSanListHas(cfg.replaceWithChildrenElements, probe, _zwSanSameEl)) return { v: 'unwrap', entry: null };
    // 3. removeElements 命中。
    if (cfg.removeElements !== undefined && cfg.removeElements.length &&
        _zwSanListHas(cfg.removeElements, probe, _zwSanSameEl)) return { v: 'remove', entry: null };
    // 4. elements 允许方向：缺席即删；removeElements 方向：默认 keep。
    var entry = null;
    if (cfg.elements !== undefined) {
      for (var e = 0; e < cfg.elements.length; e++) {
        if (_zwSanSameEl(cfg.elements[e], probe)) { entry = cfg.elements[e]; break; }
      }
      if (entry === null) return { v: 'remove', entry: null };
    }
    // 5. 内建 animating URL 属性面：SVG animate/animateTransform/set +
    // attributeName 指向 href 系（href 或 *:href 后缀）→ **元素保留**，仅属性
    // 过滤层剥 attributeName（下方第 4 臂 safe 面）；animateMotion 不在清单＝
    // 元素与属性全保留（语料 built-in-animating-url-attributes-list 期望树：
    // animate/animateTransform/set 保元素剥属性、animateMotion 全保留——旧版
    // animate 在此整删方向订正刀㊻b）。
    // https://html.spec.whatwg.org/multipage/dynamic-markup-insertion.html#built-in-animating-url-attributes-list
    return { v: 'keep', entry: entry };
  }
  // PI 允许判定（#processing-instructions 面）。k398：safe 面默认丢弃——内置
  // safe 默认配置 processingInstructions=[] 空允许清单语义，未列名 PI 不保留；
  // unsafe 面「无删除指令＝保留」既有语义不动（corpus unsafe-only/3 `{}` 期望
  // 保留）。注意 canon `{}` 形把 runtime cfg 物化 removeProcessingInstructions=[]
  // 空表 marker（sethtml `{sanitizer:{}}` san-key 面实证）——空表臂须 safe 感知，
  // 非空表命中照删。zz-k398-pi-probe 双形（bare/san-key）dump 定谳。
  // https://wicg.github.io/sanitizer-api/#get-default-configuration
  function _zwSanPiAllowed(n, cfg, safe) {
    var target = null;
    try { target = String(n.target != null ? n.target : n.nodeName); } catch (e) { target = ''; }
    if (cfg.processingInstructions !== undefined) {
      return _zwSanListHas(cfg.processingInstructions, { target: target }, _zwSanSamePi);
    }
    if (cfg.removeProcessingInstructions !== undefined) {
      if (_zwSanListHas(cfg.removeProcessingInstructions, { target: target }, _zwSanSamePi)) return false;
      return !(safe && !(cfg.removeProcessingInstructions && cfg.removeProcessingInstructions.length));
    }
    return !safe;
  }
  // 元素属性面过滤：快照 NamedNodeMap 后逐 attr 判定（判定序：data-* → safe
  // 基线 on* → javascript: 值面 → animating attributeName → 用户配置方向）。
  // elEntry=verdict 传递的允许条目（双域共用——mock 数组臂与 handle 真实树臂）。
  function _zwSanFilterElementAttrs(n, cfg, safe, elEntry) {
    var list = [];
    try {
      var am = n.attributes;
      if (am) for (var i = 0; i < am.length; i++) { if (am[i]) list.push(am[i]); }
    } catch (e) { return; }
    elEntry = elEntry || null;
    for (var k = 0; k < list.length; k++) {
      var attr = list[k];
      var qname = String(attr.name);
      var lower = _zwSanAsciiLower(qname);
      var local = lower;
      var ci = lower.indexOf(':');
      if (ci >= 0) local = lower.slice(ci + 1);
      var ans = null;
      try { ans = attr.namespaceURI == null ? null : String(attr.namespaceURI); } catch (e2) { ans = null; }
      // 1. data-*（#data-attributes 面）。s10k64（刀52）双漏斗分流（语料
      // boolean-defaults 矩阵）：
      // - safe：raw 显式 dataAttributes:true／raw 无属性方向（{} 形）／显式
      //   允许名单命中（全局或 per-element）三者之一放行。canon 对
      //   {attributes:[]} 补写的 dataAttributes=true 只服务 get() 方向面，
      //   runtime 不消费（语料期望剥除）；dataAttributes:false 不否定显式
      //   allowlist（basic-filtering dataAttributes/2：{attributes:['data-x'],
      //   dataAttributes:false} 期望仅 data-x 保留）。
      // - unsafe：canon 布尔放行（{} undefined、{attributes:[]} 补写 true——
      //   语料期望保留）；仅 raw 显式 false 且无名单命中才剥（basic-filtering
      //   unsafe 脸同期望树）。
      //   刀k396（wptfyi-dom）：显式属性方向在席时 data-* 不再缺省放行——
      //   removeAttributes（全局或 per-element 条目，canon 缺省 [] 与显式空
      //   数组同形故按 length>0 判显式）在席＝remove 方向（命中剥、不命中
      //   keep）；raw 显式 attributes（canon 仅显式时设 attributes 键——
      //   `_zwSanCanonElAllow` 缺省条目不带该键）在席＝allow 方向（命中
      //   keep、不命中剥）。duplicate-html-body 4 脸实证：{removeAttributes:
      //   ["data-bad"]} 期望 data-bad 剥 data-good 保留；per-element
      //   {attributes:["class"]} 期望 data-foo 剥 class 保留。缺省布尔放行
      //   仅在无任何显式属性方向时维持（boolean-defaults {} 形零扰；语料
      //   审计零冲突脸——base-immutable data-drop 仅 get() 断言不入运行时）。
      // https://wicg.github.io/sanitizer-api/#data-attributes
      if (local.lastIndexOf('data-', 0) === 0 && (!ans || ans === _zwSanNsXhtml)) {
        var _daHit = _zwSanAttrAllowHit(cfg.attributes, local, ans) ||
          (elEntry != null && _zwSanAttrAllowHit(elEntry.attributes, local, ans));
        var _rmG = cfg.removeAttributes !== undefined && cfg.removeAttributes.length > 0;
        var _rmE = elEntry != null && elEntry.removeAttributes !== undefined &&
          elEntry.removeAttributes.length > 0;
        var _rmHit = (_rmG && _zwSanListHas(cfg.removeAttributes, { name: local, namespace: ans }, _zwSanSameAttr)) ||
          (_rmE && _zwSanListHas(elEntry.removeAttributes, { name: local, namespace: ans }, _zwSanSameAttr));
        var _rmDir = _rmG || _rmE;
        // OPTIMIZATION: canon 不变量让显式性判定零成本——cfg.attributes 仅
        // raw 显式时存在、elEntry.attributes 仅 raw 显式时设置，省去 raw 探测。
        var _alDir = cfg.attributes !== undefined ||
          (elEntry != null && elEntry.attributes !== undefined);
        // 方向矩阵（语料实证）：removeAttributes 命中＝剥（safe/unsafe 同，
        // 叠加剥除方向压过缺省布尔）；不命中回落原放行判定。allow 方向仅
        // safe 收紧到 _daHit（tc5 期望 data-foo 剥）——unsafe 维持缺省布尔
        // 放行（parseHTML unsafe 段 {attributes:["id"]} 期望 data-xyz 保留）。
        var _daKeep;
        if (_rmDir) {
          _daKeep = !_rmHit && (safe
            ? (cfg.__zwDataAttrExplicitTrue === true || cfg.__zwNoAttrDirection === true)
            : (cfg.dataAttributes !== false));
        } else if (_alDir) {
          _daKeep = safe
            ? (cfg.__zwDataAttrExplicitTrue === true || _daHit)
            : (cfg.dataAttributes !== false || _daHit);
        } else {
          _daKeep = safe ? (cfg.__zwDataAttrExplicitTrue === true || cfg.__zwNoAttrDirection === true)
                         : (cfg.dataAttributes !== false);
        }
        if (!_daKeep) _zwSanDropAttr(n, qname);
        continue;
      }
      // 2. safe 基线：事件处理器（ns null、真实清单——on* 非前缀匹配）。
      if (safe && ans === null && _zwSanEventHandlers[local]) { _zwSanDropAttr(n, qname); continue; }
      // 3. 内建 javascript: 值剥离（navigating 面：href/action/formaction 任意元素）。
      //    刀k392（wptfyi-dom）：safe 方法恒剥（语料 javascript-url 段 1 注释
      //    「Safe methods: javascript URLs must always be removed regardless of
      //    config」）；unsafe 方法按 canon javascriptURLs 旗——false 才剥
      //    （dict 缺省 true、default 配置 false；boolean-defaults/javascript-url
      //    段 2-4 矩阵实证）。
      //    https://wicg.github.io/sanitizer-api/#sanitizer-api
      if ((safe || cfg.javascriptURLs === false) &&
          (local === 'href' || local === 'action' || local === 'formaction') &&
          _zwSanIsJsUrl(attr.value)) { _zwSanDropAttr(n, qname); continue; }
      // 4. animating URL 属性面（safe 方法）：SVG animate/animateTransform/set
      // 的 attributeName 指向 URL 属性（href 或 *:href 后缀——xlink:href 及
      // 声明/未声明的同形伪前缀 ylink:href/zlink:href）→ 剥 attributeName、
      // 元素保留；animateMotion 不在清单；unsafe 方法全保留（语料
      // sanitizer-svg-animate unsafe 档 retention 断言全保留）。hreflang/
      // xref/双冒号（xlink:href:x）非 URL 目标不剥（inert 档）。刀㊻b（s10k59）：
      // 名单 animateMotion→animate/set 换员 + safe 门 + *:href 后缀泛化。
      // https://html.spec.whatwg.org/multipage/dynamic-markup-insertion.html#built-in-animating-url-attributes-list
      //    刀k392：animating 臂同旗门——unsafe + javascriptURLs:false 与 safe
      //    结果同形（语料 javascript-url 段 2 animating 组 36 脸「same as safe
      //    result」实证；svg-animate unsafe 档 {attributes:[…]} 缺省旗 true
      //    恒保留零漂移）。animateMotion 不入名单（k392 probe 定谳——语料
      //    javascript-url built-in-animating 组 animateMotion 两案期望树
      //    **恒带** attributeName 行、全 config/方法档保留；k390 换员形维持）。
      if ((safe || cfg.javascriptURLs === false) && local === 'attributename' && _zwSanElNs(n) === _zwSanNsSvg) {
        var tg = _zwSanAsciiLower(_zwSanElName(n));
        // 值比对 exact（ASCII case 不敏感）**不 trim**——语料 javascript-url
        // allowed/2 " href "（带空格）期望保留＝非 URL 目标对照面。
        var v = _zwSanAsciiLower(String(attr.value == null ? '' : attr.value));
        if ((tg === 'animate' || tg === 'animatetransform' || tg === 'set') &&
            (v === 'href' || (v.length > 5 && v.slice(-5) === ':href'))) { _zwSanDropAttr(n, qname); continue; }
      }
      // 5. 用户配置方向（全局与 per-element 条目同向并集——spec SanitizerConfig
      // element entry 的 attributes/removeAttributes 与全局列表并合生效；任一
      // allow 列表在席即 allow 向，remove 命中或全不命中才剥除。旧版仅在全局
      // attributes 在席时查 elEntry——纯 element 条目方向整面落空）。
      // https://wicg.github.io/sanitizer-api/#sanitizerconfig-element
      // 5. 用户配置方向（全局与 per-element 条目同向并集——spec SanitizerConfig
      // element entry 的 attributes/removeAttributes 与全局列表并合生效；任一
      // allow 列表在席即 allow 向，remove 命中或全不命中才剥除。旧版仅在全局
      // attributes 在席时查 elEntry——纯 element 条目方向整面落空）。
      // https://wicg.github.io/sanitizer-api/#sanitizerconfig-element
      // 名字/ns 解析（刀51，s10k63）：HTML 内容（ans null 且宿主非 SVG/MathML）
      // 解析器无 adjust——带冒号 qname 即字面量 null-ns 局部名，**整名**参与
      // 配置匹配（{href} 对 xlink:href 不命中、{xlink:href} 对字面量
      // xlink:href 命中——语料 sanitizer-names #2/#5；旧版无条件剥前缀＝#5 误
      // keep＋#2 误 strip）。外来内容/真实 ns 沿前缀剥离＋派生（adjust 形近似
      // ——mock 属性面 namespaceURI 缺失桥：qname 前缀形命中需 ns 补全）。
      // 安全基线 on*/data-*/javascript: 门（上方臂 1-4）仍用剥离形 local 判定
      // 不过桥。
      // https://html.spec.whatwg.org/multipage/parsing.html#adjust-foreign-attributes
      var ansDir = ans;
      var elNsDir = _zwSanElNs(n);
      // 刀k390：外来域（SVG/MathML）名字侧保留真实大小写（解析产物带 adjust
      // 形——probe2 实证；exact 比对需原形）；HTML 域维持 lower 形（ci 兜底）。
      var _k390Foreign = (elNsDir === _zwSanNsSvg || elNsDir === _zwSanNsMathml);
      var localDir = _k390Foreign ? qname : lower;
      if (ans != null || _k390Foreign) {
        if (localDir.indexOf(':') >= 0) localDir = localDir.slice(localDir.indexOf(':') + 1);
        if (ans == null && qname.indexOf(':') >= 0) {
          var pfxDir = (_k390Foreign ? qname : lower).slice(0, qname.indexOf(':'));
          if (pfxDir === 'xlink') ansDir = 'http://www.w3.org/1999/xlink';
          else if (pfxDir === 'xml') ansDir = 'http://www.w3.org/XML/1998/namespace';
          else if (pfxDir === 'xmlns') ansDir = 'http://www.w3.org/2000/xmlns/';
        }
      }
      var hitGRem = cfg.removeAttributes !== undefined && cfg.removeAttributes.length &&
        _zwSanListHas(cfg.removeAttributes, { name: localDir, namespace: ansDir }, _zwSanSameAttr);
      var hitERem = elEntry != null && elEntry.removeAttributes !== undefined &&
        elEntry.removeAttributes.length &&
        _zwSanListHas(elEntry.removeAttributes, { name: localDir, namespace: ansDir }, _zwSanSameAttr);
      var hasAllow = cfg.attributes !== undefined ||
        (elEntry != null && elEntry.attributes !== undefined);
      // 刀k390（wptfyi-dom）：allow 方向名字比对按元素 namespace 分流——SVG/
      // MathML exact（spec canonicalize 不改大小写、匹配恒精确；解析产物已带
      // adjust 形真实大小写——probe2 实证 marker{viewBox,refX,markerWidth}／
      // animate{attributeName}，语料 adjusted-svg-attribute-names /1 config
      // "viewbox"、/2 "VIEWBOX" 期望剥除＝ci 兜底误 keep）；HTML 域保留 ci 兜底
      // （刀㊻b 面：HTML 产物小写、svg-animate 等既有钉面零扰）。
      var attrAllowCmp = (elNsDir === _zwSanNsSvg || elNsDir === _zwSanNsMathml)
        ? _zwSanSameAttr : _zwSanSameAttrCi;
      var hitAllow = false;
      if (hasAllow) {
        hitAllow = (cfg.attributes !== undefined &&
            _zwSanListHas(cfg.attributes, { name: localDir, namespace: ansDir }, attrAllowCmp)) ||
          (elEntry != null && elEntry.attributes !== undefined &&
            _zwSanListHas(elEntry.attributes, { name: localDir, namespace: ansDir }, attrAllowCmp));
      }
      if (hitGRem || hitERem || (hasAllow && !hitAllow)) { _zwSanDropAttr(n, qname); }
    }
  }
  function _zwSanDropAttr(n, qname) {
    try { n.removeAttribute(qname); } catch (e) {}
  }

  // ===== options 解析（#dom-element-sethtml options 字典）=====
  // safe 方法：sanitizer 缺席 → 默认配置实例；unsafe 方法：缺席 → null（不消毒）。
  // sanitizer 为实例直用；其余按 dict 构造（TypeError 透传）。
  function _zwSanResolveOptions(options, safe) {
    var s = (options !== null && typeof options === 'object') ? options.sanitizer : undefined;
    // 刀⑩：TrustedParserOptions.sanitizer() 方法形归一（spec branded 产物
    // sanitizer 是方法——每调返回 Sanitizer clone；part12 包装升级后 branded
    // 上为函数值属性。函数形调用取实例再走既有管道；part15 stream 面经
    // 导出同函数消费自动覆盖）。
    if (typeof s === 'function') {
      try { s = s(); } catch (_eK10fn) { s = undefined; }
    }
    if (s === undefined || s === null) {
      return safe ? _zwSanGetDefaultInstance() : null;
    }
    if (s instanceof Sanitizer) return s;
    return new Sanitizer(s);
  }

  // ===== 刀⑩（dc2-s10k10，2026-11-24）：default policy createParserOptions 链 =====
  // spec：TT enforced 时每个 HTML 解析 sink（setHTMLUnsafe/innerHTML/outerHTML/
  // insertAdjacentHTML/createContextualFragment/parseHTMLUnsafe）解析前经 default
  // policy 的 createParserOptions 回调取得 ParserOptions（caller 无 options 传
  // `{}`）；返回值须 object（null/undefined/number/string → TypeError 且零落盘）；
  // 回调异常原样传播；回调收到的 caller options 是副本（immutable 语料两案：
  // 回调变异 options/sanitizer 不回写 caller——dict 形 JSON 深拷贝、Sanitizer
  // 实例 clone）。TrustedParserOptions 品牌对象（part12 `__zwTtParserOptions`
  // 印）直通不二次回调。无 default policy 或缺 createParserOptions 回调 →
  // caller options 原样返回（零变化——TT 主语料 createHTML-only 页安全）。
  // 与 part15 stream 面 `_processOptions` 同源语义（彼处含能力缺失 TypeError
  // 门——stream 语料专有；本面无该语料脸，缺回调不抛）。消费面：
  // 1) `processed.sanitizer` 经 `_zwSanResolveOptions` 走既有消毒管道；
  // 2) `processed.runScripts === false` → 产物 script 盖 already-started 章
  //   （ccf 臂——setHTMLUnsafe 写链恒不执行 script，无需盖章）。
  // https://wicg.github.io/sanitizer-api/#integrate-with-trusted-types
  // https://w3c.github.io/webappsec-trusted-types/dist/spec/#create-parser-options-callback
  function _zwSanProcessParserOptions(options) {
    // 刀k342 r6（pos4 判读定谳）：管线内部写旁路——part15 物化重建臂的 innerHTML
    // 重灌是非观察面 sink，刀⑩ 链的单参 createParserOptions 回调不得因内部写
    // 触发（parser-options 页 recorded_type === undefined / default 回调误计
    // 109F 案）。旗由 part15 重灌 bracket 置位恢复（同步窗，无并发重入）。
    try { if (globalThis.__zwSanPoChainBypass === true) return options; } catch (_ePoB) {}
    var enforced = typeof globalThis.__zwTtEnforced === 'function' && globalThis.__zwTtEnforced();
    if (!enforced) return options;
    var tt = globalThis.trustedTypes;
    var def = (tt && tt.defaultPolicy) || null;
    if (!def || typeof def.createParserOptions !== 'function') return options;
    if (options && options.__zwTtParserOptions === true) return options;
    var _copy = (options && typeof options === 'object') ? {} : {};
    if (options && typeof options === 'object') {
      for (var _pk in options) {
        if (Object.prototype.hasOwnProperty.call(options, _pk)) _copy[_pk] = options[_pk];
      }
      if (_copy.sanitizer && typeof _copy.sanitizer === 'object'
          && typeof globalThis.Sanitizer === 'function') {
        if (_copy.sanitizer instanceof globalThis.Sanitizer) {
          try { _copy.sanitizer = new globalThis.Sanitizer(_copy.sanitizer.get()); } catch (_ePcInst) {}
        } else {
          try { _copy.sanitizer = JSON.parse(JSON.stringify(_copy.sanitizer)); } catch (_ePcCfg) {}
        }
      }
    }
    var out = def.createParserOptions(_copy);
    if (out === null || typeof out !== 'object') {
      throw new globalThis.TypeError(
        "The default policy's createParserOptions must return an object.");
    }
    return out;
  }
  // s10k65（刀53）：漏斗串尾 plaintext 端标签抑制——spec 序列化必发 `</plaintext>`
  // 端标签，但 PLAINTEXT tokenizer 态吞到 EOF、不识别任何端标签，serialize→
  // reparse 回环会把端标签吃进文本数据（sethtml-tree-construction #9）。仅末位
  // 抑制：中位 plaintext 其后内容本就被 PLAINTEXT 态吞并，结构性有损是回环固有
  // 面（table-family 同类，另刀）。只改漏斗内部净串，不触 spec 向 innerHTML/
  // outerHTML 序列化。
  function _zwSanPlaintextTailStrip(clean, added) {
    var last = null;
    for (var k = added.length - 1; k >= 0; k--) { if (added[k]) { last = added[k]; break; } }
    try {
      if (last && last.nodeType === 1
          && String(last.localName || (last.tagName || '')).toLowerCase() === 'plaintext'
          && /<\/plaintext>$/i.test(clean)) {
        return clean.replace(/<\/plaintext>$/i, '');
      }
    } catch (_ePt) {}
    return clean;
  }
  // 串级净化（刀⑩ sink 面消费形——materialize → filter → serialize 净串，与
  // `_zwSanSetHtmlImpl` sel/handle 域同一管道）：po 为 processed ParserOptions
  //（`sanitizer` 字段缺席/null → 原串返回零变化；enforced 页 processed 恒 object
  // 由 _zwSanProcessParserOptions 校验保证）。净化只改串——调用方常规解析链照走
  //（章/MO/引擎写零动）。handle=null detached 物化（fragmentAddedUnsafe 既有形态）。
  function _zwSanSanitizeString(str, po, safe) {
    var san = _zwSanResolveOptions(po, safe);
    if (!san) return str;
    var added = (_zwSanBridge && _zwSanBridge.fragmentAddedUnsafe)
      ? _zwSanBridge.fragmentAddedUnsafe(String(str), null) : [];
    // k398：顶层 owner＝builder 容器 mock（过滤前读首子既有 parentNode）——
    // unwrap 提升子 reparent 见 _zwSanFilterList 注。
    var _k398ow = (added.length && added[0]) ? added[0].parentNode : null;
    if (san && added.length) _zwSanFilterList(added, san, safe, undefined, _k398ow);
    var clean = '';
    for (var _sk = 0; _sk < added.length; _sk++) {
      if (added[_sk]) clean += _zwSanBridge.serialize(added[_sk]);
    }
    return _zwSanPlaintextTailStrip(clean, added);
  }
  // script 类容器判定（#dom-element-sethtml context check——script 任意 ns +
  // 前缀限定 x:script 形；语料 sethtml-context 实证产出空）。
  function _zwSanIsScriptLike(sel, handle) {
    var tn = '';
    if (_zwSanBridge && typeof _zwSanBridge.realTag === 'function') {
      try {
        // realTag 双域互斥消费（part05 同款——handle 域传 null 防 sel 支路误走）。
        tn = _zwSanAsciiLower((handle != null)
          ? (_zwSanBridge.realTag(null, handle) || '')
          : (_zwSanBridge.realTag(sel, null) || ''));
      } catch (e) { tn = ''; }
    }
    return tn === 'script' || tn.lastIndexOf(':script') === tn.length - 7;
  }
  // 刀k342：script 类命中后的 ns 划界——script-safe 语义只认解析域
  //（null/''（HTML 归一）/xhtml/svg，与 part15 `_k342ScriptFace`、part04 setHTML
  // 门同集合）；custom ns 的 script 命名元素非解析域，localName 命中不清空
  //（positional-methods custom-ns 案：目标须正常接收消毒后内容）。nsOf 由
  // part05 `__zwSanBridge` 导出。
  function _zwSanScriptLikeNs(sel, handle) {
    var ns = '';
    try {
      if (_zwSanBridge && typeof _zwSanBridge.nsOf === 'function') {
        ns = String(_zwSanBridge.nsOf(sel, handle) || '');
      }
    } catch (e) { ns = ''; }
    return ns === '' || ns === 'http://www.w3.org/1999/xhtml' || ns === 'http://www.w3.org/2000/svg';
  }
  // setHTML/setHTMLUnsafe 共实现（part04 trap 双域 + part03 ShadowRoot mock 域
  // 调人，经 `globalThis.__zwSanSetHtml` late-bound）。target 非 null = ShadowRoot
  // 域（childNodes 数组就地过滤替换，无引擎写）；否则 sel/handle 域：物化视图
  // 过滤 → `serialize` 净串 → 既有写链（双端同态保持——引擎侧收到的已是净化后
  // 字符串）。
  // ===== 刀k401：parse-time rwc 幻影/重定向表面（sethtml-tree-construction 全域
  // ——k400 表族路由面扩宽至 AAA 形）===== sanitizer 规范树构建期语义：unwrap
  // 目标正常打开但**不插入树**（phantom），插入位置重定向表把目标域插入改道到
  // 目标本应插入的位置整点（html5ever-local adjusted insertion location＋AA
  // sanitizer 钩子；k400 表族路由/pop splice 面已被该模型整体取代）——post-parse
  // splice＋serialize→reparse 回环无法表达重定向形（tc88 期望
  // `[tbody[tr[td]], "x"]` 源序；sanitizer-in-adoption-agency 块 30/48/55 期望
  // b2/y 落 table 前 foster 位）。上游 chrome/firefox/safari 语料全绿
  //（wptfyi-cache）＝规范行为。
  //
  // 资格门（保守——任一不确定即回落既有 mock 管线，字节安全）：
  //   1. config 仅 replaceWithChildrenElements(+comments) 有操作面（elements/
  //      removeElements/attributes/removeAttributes 任一在场即回落——引擎路径
  //      不做清单/属性剥除）；
  //   2. 目标全为 HTML ns bare 名（骨架/宿主元素 template/html/body/head/
  //      frameset 排除——不可幻影化）或 svg/mathml ns 限定条目；
  //   3. 输入无 safe 基线危险面：基线剥除元素（_zwSanBaselineRemoveEls——script/
  //      iframe/object 等）、事件处理器属性、注释/PI/CDATA（comments!==true 时）、
  //      字符引用/javascript: URL（正则保守近似——误命中只回落 mock 不放大资格；
  //      实体引用回落封「解码后出现基线面」的旁路面）。刀k401 改判据：rwc-only
  //      配置无 allow 方向（canon 缺省形——elements/attributes 缺席＝不设
  //      allowlist），上游对基线外 tag/attr 恒保留（语料 48 案 `<input
  //      type="hidden">` 期望树保留实证）——「默认 allowlist 白名单」判据把此类
  //      输入误杀回 mock 串回环管线（回环无法表达表族重定向形＝AAA 语料 2F 根
  //      因面），故改按「sanitizer 会剥什么」负判据：引擎路径保留面＝上游保留面。
  // https://html.spec.whatwg.org/multipage/dynamic-markup-insertion.html#sanitize-the-filtered-string
  // 刀k404 面分域：影子面（ShadowRoot handle 域）parse-time rwc 管线缺失（k400
  // 只铺 Element 写臂 rwc_targets 第 5 参），影子面 XHTML 目标回退 k400 表族窄域
  // （＝A 臂既有字节行为；影子语料零表族命中＝全回落 mock，k401 电池 8 脸
  // NEW-F 根因面）；Element 面保持 k401 blocklist 宽门（AAA 非表族 rWC 案靠它翻转）。
  var _zwSanTableFamilyK400 = {
    table: 1, tbody: 1, thead: 1, tfoot: 1, tr: 1, td: 1, th: 1,
    caption: 1, colgroup: 1, col: 1,
  };
  var _zwSanRwcXhtmlBlocklistK401 = {
    template: 1, html: 1, body: 1, head: 1, frameset: 1,
  };
  // 基线剥除元素名（_zwSanBaselineRemoveEls 的串近似——html ns 七名＋svg use/script；
  // `<use`/`<script` 串级不辨 ns 一并回落，误命中只回落不放大）。
  var _zwSanRwcHazardTagReK401 = /<(script|base|embed|frame|iframe|object|use)\b/i;
  var _zwSanRwcHazardAttrReK401 = /\son[a-zA-Z]+\s*=/i;

  function _zwSanRwcEligible(san, str, isShadow) {
    var cfg = san && san.__zwSanCfg;
    var rwc = cfg && cfg.replaceWithChildrenElements;
    if (!rwc || !rwc.length) return false;
    // 操作面判据按方向分型（canon 缺省形实测）：allow 方向（elements/
    // attributes/processingInstructions）canon 只在 raw 显式提供时落字段——
    // presence 即操作面（elements:[]＝全剥语义）；remove 方向 canon 对缺席 raw
    // 恒写空数组缺省（removeElements=[] 等）——空数组＝no-op 缺省，非空才操作面。
    // （rwc-only 配置 canon 实测 = removeElements/removeAttributes/
    // removeProcessingInstructions 三空缺省 + comments/javascriptURLs 缺省 true
    // + __zwNoAttrDirection 印记——undefined 判据会把全部 rwc-only 配置误杀回
    // mock，首版 gate 零生效根因。）
    if (cfg.elements !== undefined || cfg.attributes !== undefined ||
        cfg.processingInstructions !== undefined ||
        (Array.isArray(cfg.removeElements) && cfg.removeElements.length > 0) ||
        (Array.isArray(cfg.removeAttributes) && cfg.removeAttributes.length > 0) ||
        (Array.isArray(cfg.removeProcessingInstructions) && cfg.removeProcessingInstructions.length > 0)) return false;
    for (var i = 0; i < rwc.length; i++) {
      var t = rwc[i];
      if (t.namespace === _zwSanNsXhtml) {
        // 刀k404：影子面 parse-time rwc 管线缺失＝表族窄域（k400 既有门）；
        // Element 面走 k401 blocklist 宽门。
        if (isShadow) {
          if (!_zwSanTableFamilyK400[String(t.name).toLowerCase()]) return false;
        } else if (_zwSanRwcXhtmlBlocklistK401[String(t.name).toLowerCase()]) {
          return false;
        }
      } else if (t.namespace !== _zwSanNsSvg && t.namespace !== _zwSanNsMathml) {
        return false;
      }
    }
    if (cfg.comments !== true) {
      if (str.indexOf('<!--') >= 0 || str.indexOf('<?') >= 0 || str.indexOf('<![') >= 0) return false;
    }
    // 刀k401：负判据（见上注）——基线剥除元素/事件处理器属性在席即回落。
    if (_zwSanRwcHazardTagReK401.test(str) || _zwSanRwcHazardAttrReK401.test(str)) return false;
    if (/(&[a-zA-Z0-9#]+;)|javascript:/i.test(str)) return false;
    return true;
  }

  function _zwSanRwcTargetsJson(rwc) {
    var out = [];
    for (var i = 0; i < rwc.length; i++) {
      out.push([rwc[i].namespace === _zwSanNsXhtml ? null : rwc[i].namespace, String(rwc[i].name)]);
    }
    return JSON.stringify(out);
  }

  function _zwSanSetHtmlImpl(sel, handle, target, value, options, safe, isShadow) {
    // 刀k342 script-safe 门（whatwg/html#12753——positional-html-into-script-safe
    // 页 direct_methods 矩阵，仅 safe 面）：setHTML 接收者是 script 元素
    //（localName 'script'——任意 ns/前缀含 x:script、SVG script）→ 静默 no-op
    //（undefined 返回语义由调用面持有；此处零变异零执行，options 不审）。
    // mock 域 target 直读（live localName）；sel/handle 域的门在 part04 setHTML
    // 闭包（引擎 proxy 接收者 target=null 形——live wrapper 读，不经 _zwTagFast
    // 缓存——跨测试句柄键复用毒化实证：DIV 控件误杀）。
    if (safe !== false) {
      try {
        if (target != null && target.nodeType === 1) {
          var _tnK342 = String(target.localName || '').toLowerCase();
          if (_tnK342 === 'script' || _tnK342.lastIndexOf(':script') === _tnK342.length - 7) {
            // ns 域收窄（刀k342，pos1 script-safe 页 §7 对照案定谳）：HTML/SVG ns
            // 才是门域；自定义 ns 的 'script' 形元素正常落位。
            var _nsK342 = null;
            try { _nsK342 = target.namespaceURI; } catch (_eK342ns) { _nsK342 = null; }
            if (_nsK342 == null || _nsK342 === ''
                || _nsK342 === 'http://www.w3.org/1999/xhtml'
                || _nsK342 === 'http://www.w3.org/2000/svg') return;
          }
        }
      } catch (_eK342sf) {}
    }
    var san = _zwSanResolveOptions(options, safe);
    // 刀k280：runScripts 门（#12495 setHTMLUnsafe options.runScripts）——仅 Unsafe
    // face 读取（setHTML/parseHTMLUnsafe 恒不读，「runScripts is ignored when not
    // Unsafe」判据面保持）；safe 面永不执行。
    // https://github.com/whatwg/html/pull/12495
    var _rs280 = !safe && options && typeof options === 'object' && options.runScripts === true;
    if (target) {
      var kids = target.childNodes;
      // 刀k280 r2（xml 面）：仅缺 kid 容器早退——空容器（XML/SVG 文档根等 plain
      // MEl 首写）此前整写静默丢（probeX2 out=''/cn=0 实证形）；空 removed 走
      // 下方 slice/splice 自然成立。缺册（undefined）仍早退。
      if (!kids) return;
      // DOMString 强转（setHTML 语料：undefined→"undefined"、{}→"[object Object]"）。
      var strS = String(value);
      // 刀k280 order 案：mock 域写窗同款 CE 抑制旗（build+push 窗旗立，try/finally
      // 收旗——sel/handle 域同语义在 impl 内直跑）。
      if (_rs280) { try { globalThis.__zwSetHtmlUnsafeCeDefer280 = true; } catch (_e280mf) {} }
      var addedS;
      // 刀k366b2：html 接收者真实 context 解析——target mock 域旧恒 body 上下文，
      // 对 HTML 文档的 html 元素接收者（createHTMLDocument 产物等 MEl plain 世界）
      // 写 `<head>/<body>` 骨架串时骨架被 body 上下文剥除，`doc.body` getter null
      //（positional-methods「setHTMLUnsafe on an html element succeeds」P2F 回归，
      // 刀k366b 电池 dp 腿判读暴露）。ctxTag 第 5 参走 s10k60 真实 context 片段
      // 路径（html context 的 head/body 骨架由 host 解析器保留＝BASE innerHTML
      // 语义）。contentType 门复用 part03 `get body` HTML 判定形——XML/xhtml
      // 文档的 html 根保持 body 上下文（刀k280 xml 面零扰动）。
      // https://html.spec.whatwg.org/multipage/parsing.html#html-fragment-parsing-algorithm
      var _tgtTagK366b = '';
      try {
        if (target.nodeType === 1
            && String(target.namespaceURI || '') === 'http://www.w3.org/1999/xhtml'
            && String(target.localName || '').toLowerCase() === 'html') {
          var _ctK366b = null;
          try { _ctK366b = target.ownerDocument ? target.ownerDocument.contentType : null; } catch (_eK366bct) { _ctK366b = null; }
          if (typeof _ctK366b !== 'string'
              || (_ctK366b.indexOf('html') >= 0 && _ctK366b !== 'application/xhtml+xml')) {
            _tgtTagK366b = 'html';
          }
        }
      } catch (_eK366btt) { _tgtTagK366b = ''; }
      try {
        // 刀k395：quirks 传播——target node document compatMode（spec fragment
        // parsing algorithm 步骤 4；quirks 下 in-body `<table>` 不闭 p，
        // sethtml-quirks-mode setHTML/setHTMLUnsafe 四脸根因面）。
        var _qk395 = '0';
        try {
          _qk395 = (target && target.ownerDocument && target.ownerDocument.compatMode === 'BackCompat') ? '1' : '0';
        } catch (_eQk395) {}
        var _k398tree = (_zwSanBridge && _zwSanBridge.buildBodyTree)
          ? _zwSanBridge.buildBodyTree(strS, '', undefined, true, _tgtTagK366b, _qk395) : null;
        addedS = _k398tree ? _k398tree.childNodes : [];
        // k398：顶层 owner＝builder body mock（直装面无 serialize 回环，但
        // 后续 innerHTML 读面序列化同判 parentNode——reparent 同口径）。
        if (san && addedS.length) _zwSanFilterList(addedS, san, safe, undefined, _k398tree);
        // 刀k547（wptfyi-html）：declarative partial updates mock 域 setter 面——
        // 解析片段内 template[for] 即席补丁（html-setters iframe body.setHTMLUnsafe /
        // ShadowRoot.setHTMLUnsafe 语料形）。filter 后、splice 前应用（marker PI 的
        // 存活判决先于补丁命中）；scope=解析片段伪根（目标树既有 marker 不可及＝
        // innerHTML-ambiguous 钉面同纪律）；docOverride 跟随 target 文档（SR 域
        // 回落 host 文档；body 视图缺 own ownerDocument 时降级主文档工厂——补丁
        // 内容读面 nodeType duck-typing 跨域安全）。regex 预门零成本快路径。
        // spec: https://github.com/WICG/declarative-partial-updates
        if (addedS.length && /<template[^>]*\sfor\s*=/i.test(strS)
            && typeof globalThis.__zwDpuApplyScoped === 'function') {
          var _k547DocM = null;
          try { _k547DocM = target.ownerDocument || null; } catch (_eK547odM) { _k547DocM = null; }
          if (!_k547DocM) {
            try { _k547DocM = (target.host && target.host.ownerDocument) || null; } catch (_eK547odM2) { _k547DocM = null; }
          }
          try {
            globalThis.__zwDpuApplyScoped({ nodeType: 11, childNodes: addedS }, _k547DocM || undefined);
          } catch (_eK547DpuM) {}
        }
        // 刀k280：移除侧 CE 断开＋runScripts 执行臂（#12495）——mock 域经
        // `__zwSanBridge.unsafePostWrite` 桥（sel/handle 域同语义在 impl 内直跑）。
        // host sel/handle 透传（连接态派发判据——SR 域连接沿 host 判）。
        var removedS280 = kids.slice();
        kids.length = 0;
        for (var i = 0; i < addedS.length; i++) if (addedS[i]) kids.push(addedS[i]);
        // 刀k280 r2（xml 面）：解析子 ownerDocument 继承（MEl innerHTML setter R181
        // 同款语义——spec fragment 解析子属本 doc）。R5004 XML 序列化门读
        // `ownerDocument.contentType` 分型（非 html 走 `_zwXMLSerialize` xmlns 声明），
        // 缺继承则 XML/SVG 文档元素子落 HTML 序列化形（setHTMLUnsafe-xml 2F 实证形）。
        // https://html.spec.whatwg.org/multipage/parsing.html#parsing-html-fragments
        var _todS280 = null;
        try { _todS280 = target.ownerDocument || null; } catch (_e280tod) { _todS280 = null; }
        if (_todS280) {
          for (var _odi280 = 0; _odi280 < addedS.length; _odi280++) {
            if (!addedS[_odi280] || addedS[_odi280].nodeType !== 1) continue;
            try {
              Object.defineProperty(addedS[_odi280], 'ownerDocument', {
                get: function () { return _todS280; },
                set: function () {},
                configurable: true,
              });
            } catch (_e280od) {}
          }
        }
        var _hSel280 = null, _hHdl280 = null;
        try {
          var _hS280 = target.host;
          if (_hS280) {
            _hSel280 = (_hS280.__zwSelector != null) ? _hS280.__zwSelector : null;
            _hHdl280 = (_hS280.__zwHandle != null) ? _hS280.__zwHandle : null;
          }
        } catch (_e280hh) {}
        try {
          if (_zwSanBridge && typeof _zwSanBridge.unsafePostWrite === 'function') {
            _zwSanBridge.unsafePostWrite(removedS280, addedS, _rs280, _hSel280, _hHdl280);
          }
        } catch (_e280m) {}
      } finally {
        if (_rs280) { try { globalThis.__zwSetHtmlUnsafeCeDefer280 = false; } catch (_e280mo) {} }
      }
      return;
    }
    // safe context check：script 类容器恒产出空（先于消毒——抛 TypeError 面
    // 目标保持原状，语料断言目标本空）。刀k342 ns 划界见 `_zwSanScriptLikeNs`。
    if (safe && _zwSanIsScriptLike(sel, handle) && _zwSanScriptLikeNs(sel, handle)) {
      _zwSanBridge.setHtmlUnsafeImpl(sel, handle, '');
      return;
    }
    var str = String(value);
    // 刀k400：树构建期 rwc 路由分派——资格门全中才走引擎 parse-time 面
    //（SanUnwrapCfg 经 DomMutation rwc_targets 线入 html5ever-local/DomBuilder
    // pop splice）；任一不确定回落既有 mock 管线（filter 标记＋serialize 回环），
    // 字节安全。script-safe 早退、target mock 域均在本分派上游不受扰动。
    // 刀k404：isShadow 由写臂按 `_shadowHandles[handle]` 透传（影子面 parse-time
    // 管线缺失＝门内表族窄域回 mock）。
    // https://wicg.github.io/sanitizer-api/#dom-element-sethtmlunsafe
    // 刀k547：DPU 门——template[for] 输入改走下方 string-face filter+scoped 补丁
    // 管道（引擎 parse-time rwc 臂不识 template[for]，补丁会丢；string-face 的
    // unwrap 标记经 DPU native 重建 attr 回放保形＝sanitizer-config
    // replaceWithChildrenElements 仍补判据）。
    if (san && _zwSanRwcEligible(san, str, isShadow)
        && !/<template[^>]*\sfor\s*=/i.test(str)) {
      _zwSanBridge.setHtmlUnsafeImpl(sel, handle, str, _rs280,
        _zwSanRwcTargetsJson(san.__zwSanCfg.replaceWithChildrenElements));
      return;
    }
    // 无消毒面（safe=false 且 options 无 sanitizer → san=null）：过滤恒等，直通
    // 既有 unsafe 写链。serialize+reparse 中转对声明式 shadow root 视图**有损**——
    // mock 影子字段（__zwDeclarativeSR）不进 light 序列化，template 在中转消失
    //（ShadowRoot-init-declarative setHTMLUnsafe 残 1F 根因，s10 刀⑤）。
    // https://wicg.github.io/sanitizer-api/#dom-element-sethtmlunsafe
    if (!san) {
      _zwSanBridge.setHtmlUnsafeImpl(sel, handle, str, _rs280);
      return;
    }
    // 刀k548：rwc 资格面视图同源——宿主 unwrap 目标（shadowrootmode-not-attached
    // T7「host replaced with its children」形）在视图解析即幻影化（k400/k401
    // 树构建期路由），宿主不入树＝SR 物化无宿主可挂、shadowrootmode 模板随子代
    // 重定向升至片段顶层（后续 DPU 面可命中补丁）。非资格面 undefined＝既有
    // 视图解析字节不变（filter-unwrap 管线照旧）。
    // https://wicg.github.io/sanitizer-api/#dom-element-sethtmlunsafe
    var _k548rwcJ = (san && _zwSanRwcEligible(san, str, isShadow))
      ? _zwSanRwcTargetsJson(san.__zwSanCfg.replaceWithChildrenElements) : undefined;
    var added = (_zwSanBridge && _zwSanBridge.fragmentAddedUnsafe)
      ? _zwSanBridge.fragmentAddedUnsafe(str, handle, undefined, _k548rwcJ) : [];
    // s10k66（刀54）：string-face 传 deferRwc——unwrap 标记保形序列化，写后真树
    // 移位 pass 收口（`_zwSanRwcPostPass` 桥导出，sel/handle 双域）。
    // k398：顶层 owner＝过滤前首子 parentNode（builder body mock；handle 域
    // fragmentAddedUnsafe 已重挂宿主容器 proxy——非 rawtext 名，同安全）。
    var _k398ow = (added.length && added[0]) ? added[0].parentNode : null;
    if (san && added.length) _zwSanFilterList(added, san, safe, true, _k398ow);
    // 刀k547（wptfyi-html）：declarative partial updates sanitizer string 面——
    // filter 后、serialize 前对片段补丁（marker PI 经 filter 判决存活后才可被
    // template[for] 命中＝sanitizer-config not-patched 判据；rwc unwrap 标记随
    // DPU native 重建 attr 回放保形、写后 rwcPostPass 收口）。regex 预门零成本
    // 快路径。刀k548：shadowrootmode 门撤——视图解析（物化臂）已作出 SR attach
    // 判决（宿主资格/幻影化），视图内存活模板＝attach 已拒形，恰为 spec
    // 「falls through to the for steps」面（k547 旧门整域跳过＝T7 unwrap 宿主
    // 形漏补丁）；attach 成功形模板已随物化消费＝收集器不可见，control
    // 「shadowrootmode wins」语义不受扰。scope=合成 fragment 父（splice 实
    // 方法）——顶层面 marker PI 的插入/摘除落本数组（朴素伪根无实方法＝插入
    // 静默失败，part05 _k547Fr 同机械）。
    // spec: https://github.com/WICG/declarative-partial-updates
    // https://github.com/whatwg/html/issues/13075
    if (added.length && /<template[^>]*\sfor\s*=/i.test(str)
        && typeof globalThis.__zwDpuApplySyntheticKids === 'function') {
      try {
        globalThis.__zwDpuApplySyntheticKids(added);
      } catch (_eK548DpuS) {}
    }
    var clean = '';
    for (var j = 0; j < added.length; j++) {
      if (added[j]) clean += _zwSanBridge.serialize(added[j]);
    }
    clean = _zwSanPlaintextTailStrip(clean, added);
    _zwSanBridge.setHtmlUnsafeImpl(sel, handle, clean, _rs280);
    if (added.length && _zwSanBridge && typeof _zwSanBridge.rwcPostPass === 'function') {
      _zwSanBridge.rwcPostPass(sel, handle);
    }
  }
  // Document.parseHTML/parseHTMLUnsafe（#dom-document-parsehtml——materialize-
  // then-filter 净串走既有 `Document.parseHTMLUnsafe` 写机器（s180/gethtml，
  // part03：detached doc + `write` 全文档解析）。
  // FIXME（文档级消毒微刀，2026-11-23 勘验记档）：语料期望树含 html/head/body
  // 骨架管控（elements 不含 head → head 删；不含 html → 空文档）——片段过滤+
  // write 重组绕开骨架，26 案 "Additional nodes" 域。write 后真实树过滤臂已试
  //（probe12 实证）死面：detached doc 产物 proxy 的 attributes **读**正常
  //（len/idx/item 三通）而 `removeAttribute`/PI `remove()` **静默失败**（注释
  // `remove()` 同机器却工作——写面按节点类型分机器），骨架过滤需先修 detached
  // doc 写机器或走引擎臂，另立微刀。
  function _zwSanParseHtmlImpl(html, options, safe) {
    var san = _zwSanResolveOptions(options, safe);
    // 刀⑩：直通目标优先取包装前原始实现（`_zwSanLegacyUnsafe`，var 提升同闭包
    // 可见）——公共 `parseHTMLUnsafe` 名已被 TT/消毒包装占据，净串经它回环会在
    // enforced＋default policy inject 面上无限递归（钉测 p8 爆栈实证）。
    var legacy = (typeof _zwSanLegacyUnsafe === 'function')
      ? _zwSanLegacyUnsafe
      : (globalThis.Document && globalThis.Document.parseHTMLUnsafe);
    if (typeof legacy !== 'function' || !san) {
      // 无消毒面（unsafe 无 options）或机器缺失：直通既有实现。
      return typeof legacy === 'function' ? legacy(html) : null;
    }
    // 刀k389：文档级解析＋全树过滤臂。既有管线 = body 域片段解析
    //（buildBodyTree `<body>` 包裹）——head 内容/文档级注释/html·body 属性/
    // frameset 骨架对过滤域不可见（骨架管控只能靠 k14 写后骨架步，26 案
    // "Additional nodes" 域根因，s180 FIXME 记档）。本臂：host
    // `__zw_parse_html_document_deep`（scripting '0'）全文档建树（k120 底座）
    // → 过滤域升格为文档级 kids（html/head/body 进 verdict 域——rWC head/body
    // 就地换子成期望树、elements/removeElements 方向在真树上裁决，同 k14 骨架
    // 语义）→ 空骨架 `legacy('')` 上 `__zwK389Graft` 嫁接（站恒等面＋真实属性）。
    // host 回调缺席／shadowrootmode 物化域／嫁接钩子缺失回落既有管线零变化。
    // serialize→legacy(clean) 串回环在这里不可用：rWC head/body 解包后子挂在
    // html 级，body 域重组会重新吞进 body（tc8/20/21/22 期望树形状）。
    // https://wicg.github.io/sanitizer-api/#parse-html
    if (typeof globalThis.__zwK389BuildDocKids === 'function' && typeof legacy === 'function') {
      var _k389doc = null;
      try {
        var _k389parts = globalThis.__zwK389BuildDocKids(String(html));
        if (_k389parts) {
          var _k389kids = _k389parts.kids;
          if (_k389kids.length) {
            // k398：顶层 owner＝builder 文档容器（过滤前首子 parentNode）。
            var _k398ow = _k389kids[0] ? _k389kids[0].parentNode : null;
            _zwSanFilterList(_k389kids, san, safe, undefined, _k398ow);
            _zwSanCoalesceTexts(_k389kids);
          }
          var _k389Html = null;
          for (var _k389i = 0; _k389i < _k389kids.length; _k389i++) {
            var _k389n = _k389kids[_k389i];
            if (_k389n && _k389n.nodeType === 1
                && String(_k389n.localName || '').toLowerCase() === 'html') { _k389Html = _k389n; break; }
          }
          // 空骨架复用 s180（k389 mount 臂对 '' 输入＝空嫁接，骨架站原样）。
          try { globalThis.__zwTtSinkGateBypass = true; } catch (_eK385c1) {}
          try {
            _k389doc = legacy('');
          } finally {
            try { globalThis.__zwTtSinkGateBypass = false; } catch (_eK385c2) {}
          }
          if (_k389doc && typeof _k389doc.__zwK389Graft === 'function') {
            // 有序嫁接：docKids＝过滤后全表（html kid 在位或被移除——移除时
            // docEl 不挂，doc 级仅存 extras＝k14 「html remove→空文档」语义）。
            _k389doc.__zwK389Graft({
              doctype: (typeof globalThis.__zwK14ExtractDoctype === 'function')
                ? globalThis.__zwK14ExtractDoctype(String(html)) : null,
              htmlEl: _k389Html,
              docKids: _k389kids,
              htmlKids: _k389Html ? (_k389Html.childNodes || []) : [],
              htmlAttrs: _k389Html ? (_k389Html.attributes || null) : null,
            });
          } else {
            _k389doc = null; // 嫁接钩子缺失（装配序异常）→ 落既有管线。
          }
        }
      } catch (_eK389any) { _k389doc = null; }
      if (_k389doc) return _k389doc;
    }
    var added = (_zwSanBridge && _zwSanBridge.buildBodyTree)
      ? _zwSanBridge.buildBodyTree(String(html), '', undefined, true).childNodes : [];
    // s10k64（刀52）：共享过滤臂 safe 面已 marks 化（comments 按 raw 显式真值
    // 判——{} 形 canon comments=true 是 get() 钉面不进 runtime；data-* 按 raw
    // 显式真值/方向印记判，canon 补写真值不进 runtime）——刀⑭ 时代的
    // _zwK14StripComments 预剥离与局部 dataAttributes 覆写失去消费臂，删除
    //（parseHTML tc3 注释剥除/tc2 {attributes:['id']} data-xyz 同剥语义由共享
    // 臂承接；unsafe 路径配置面走 canon 布尔保留不变）。
    // k398：顶层 owner＝builder 容器 mock（过滤前首子 parentNode）。
    var _k398ow = (added.length && added[0]) ? added[0].parentNode : null;
    if (added.length) _zwSanFilterList(added, san, safe, undefined, _k398ow);
    var clean = '';
    for (var i = 0; i < added.length; i++) {
      if (added[i]) clean += _zwSanBridge.serialize(added[i]);
    }
    clean = _zwSanPlaintextTailStrip(clean, added);
    // 刀k385：净化中间串是管线内部产物——经 legacy（part03 sink 门）回环时置
    // `__zwTtSinkGateBypass` 窗旗免二次 TT 转换（旧形在 enforced＋createHTML-only
    // 政策面误唤 default createHTML／误派违规——parseHTMLUnsafe「allowed」族
    // （empty sanitizer config / TrustedHTMLParserOptions / vetted config）红根
    // 因；unvetted 输入在包装 strict 审门已抛，永不达此臂）。同步窗无重入
    //（k342 `__zwSanPoChainBypass` 同纪律）。
    try { globalThis.__zwTtSinkGateBypass = true; } catch (_eK385b1) {}
    var doc;
    try {
      doc = legacy(clean);
    } finally {
      try { globalThis.__zwTtSinkGateBypass = false; } catch (_eK385b2) {}
    }
    // 刀⑭（s10k14）：文档级骨架过滤＋DOCTYPE 注入。骨架走 _zwSanElementVerdict
    // 同源语义（elements 定义但未列→remove＝tc1/3/5/6/7/8 期望的 head-less/
    // html-only/空文档形；html remove→整文档清空）；safe 基线表不含
    // html/head/body（骨架缺省保留）。DOCTYPE 从原始输入提取（body 域净化串
    // 不含）——full-document tc 期望首子。
    // https://wicg.github.io/sanitizer-api/#parse-html
    try {
      var _k14docEl = doc && doc.documentElement;
      if (_k14docEl) {
        var _k14htmlVd = _zwSanElementVerdict(_k14docEl, san.__zwSanCfg, safe);
        if (_k14htmlVd.v === 'remove') {
          doc.childNodes.length = 0;
        } else {
          var _k14dk = _k14docEl.childNodes;
          for (var _k14i = _k14dk.length - 1; _k14i >= 0; _k14i--) {
            var _k14sn = _k14dk[_k14i];
            if (_k14sn && _k14sn.nodeType === 1
                && _zwSanElementVerdict(_k14sn, san.__zwSanCfg, safe).v === 'remove') {
              _k14dk.splice(_k14i, 1);
            }
          }
          var _k14dt = (typeof globalThis.__zwK14ExtractDoctype === 'function')
            ? globalThis.__zwK14ExtractDoctype(String(html)) : null;
          if (_k14dt) {
            // 刀89-B：doctype 产物 R128 已接线 DocumentType.prototype（→Node 链），
            // parentNode 升级形 set:undefined＝赋值静默丢——own 直落。
            Object.defineProperty(_k14dt, 'parentNode', { value: doc, writable: true, enumerable: true, configurable: true });
            doc.childNodes.unshift(_k14dt);
          }
        }
      }
    } catch (_eK14doc) {}
    return doc;
  }
  // ===== 全局注册（window===globalThis 单点——part06 同款双访问形态覆盖）=====
  Object.defineProperty(globalThis, 'Sanitizer', {
    value: Sanitizer, writable: true, enumerable: false, configurable: true
  });
  // late-bound 接线（part04 trap / part03 ShadowRoot 原型消费）。
  globalThis.__zwSanSetHtml = _zwSanSetHtmlImpl;
  // 刀⑩：default policy createParserOptions 链＋串级净化导出（part04 setter 面 /
  // part03 ShadowRoot 原型 / part06 ccf 消费——跨 part globalThis 契约纪律）。
  globalThis.__zwSanProcessParserOptions = _zwSanProcessParserOptions;
  globalThis.__zwSanSanitizeString = _zwSanSanitizeString;
  // 事件处理器名单导出（part14 TT 属性 sink 判定消费——on* 名单精确匹配，
  // 语料负例 ondoesnotexist 实证前缀匹配不可用）。
  globalThis.__zwSanEventHandlers = _zwSanEventHandlers;
  try {
    if (globalThis.Document) {
      // 静态成员（partial interface Document { static ... }——首轮探针挂
      // prototype 致 "Document.parseHTML is not a function"，改挂接口对象）。
      if (!globalThis.Document.parseHTML) {
        // 刀140：static op spec 形（idlharness do_member_operation_asserts 2346-2394——
        // own data {w:true,e:true,c:true}＋length 1（minOverloadLength）＋'parseHTML'
        // 名牌；too-few 2990/3000 经 obj.constructor[name] 解析后 0 参调用须 throw
        // TypeError。options 改走尾参 arguments[1]——sanitizer 臂入参语义零变）。
        var _zw140Ph = function (html) {
          if (html === undefined) {
            throw new TypeError("Failed to execute 'parseHTML' on 'Document': 1 argument required, but only 0 present.");
          }
          return _zwSanParseHtmlImpl(html, arguments[1], true);
        };
        try { Object.defineProperty(_zw140Ph, 'name', { value: 'parseHTML', configurable: true }); } catch (_e140PhN) {}
        Object.defineProperty(globalThis.Document, 'parseHTML', {
          value: _zw140Ph, writable: true, enumerable: true, configurable: true
        });
      }
      // parseHTMLUnsafe（part03 s180 已有单参实现）：包装两参形——sanitizer
      // options 缺省/null 直通既有实现（s180 语义零变化），带 options 走过滤臂
      //（unsafe 面＝仅用户配置，无安全基线）。
      if (!globalThis.Document.__zwSanUnsafeWrapped && typeof globalThis.Document.parseHTMLUnsafe === 'function') {
        var _zwSanLegacyUnsafe = globalThis.Document.parseHTMLUnsafe;
        globalThis.Document.parseHTMLUnsafe = function (html) {
          // 刀140：length 钉 1（minOverloadLength，idlharness 2370-2373）＋0 参
          // too-few throw（2990/3000）；options 尾参 arguments[1] 透传，语义零变。
          if (html === undefined) {
            throw new TypeError("Failed to execute 'parseHTMLUnsafe' on 'Document': 1 argument required, but only 0 present.");
          }
          var options = arguments[1];
          // 刀⑩：enforced 时 default policy createParserOptions 链（caller 无
          // options 传 {}——parsehtmlunsafe 语料「can inject a sanitizer config」
          // 无第二参脸；返回值校验 TypeError；TrustedParserOptions 印直通）。
          // 非 enforcement 页零变化。
          // 刀k385：lenient 换 strict 审门（`__zwPosVetParserOptions`）——
          // unvetted 需审面＝违规＋TypeError（sample "Document parseHTMLUnsafe|"；
          // 旧形 throw 实为净化中间串二次门，sample 带载荷＝语料 sample 断言红）；
          // 第 4 参 vetRunScripts=false（hasRunScripts=false sink——runScripts 非
          // 本接口字典成员，「as runScripts is not an option」免审直通）。
          // viaPolicy 政策通道置 `__zwTtSinkGateBypass` 窗旗（part03 sink 门
          // 消费）：direct-legacy 臂对 raw 输入免二次 TT 转换（#615 vetted
          // options satisfies 语义——prevent-createHTML 断言面）。净化臂内部
          // 串的旗窗在 `_zwSanParseHtmlImpl` 自置（不依赖 viaPolicy——vetting-free
          // {sanitizer:{}} 净化产物同样合法直落）。
          // https://w3c.github.io/trusted-types/dist/spec/#get-trusted-type-compliant-parser-options-algorithm
          // 刀k495 stage-2：RO 页同入审链（vetting/viaPolicy 由
          // __zwPosVetParserOptions RO 臂处置——见 part15 _processOptions）。
          var _p10Enf = (typeof globalThis.__zwTtEnforced === 'function' && globalThis.__zwTtEnforced())
            || (typeof globalThis.__zwTtRoActive === 'function' && globalThis.__zwTtRoActive());
          var _p10Via = false;
          if (_p10Enf && typeof globalThis.__zwPosVetParserOptions === 'function') {
            var _prK385pu = globalThis.__zwPosVetParserOptions(options, 'Document parseHTMLUnsafe', false, false);
            options = _prK385pu.options;
            _p10Via = _prK385pu.viaPolicy === true;
          }
          var s = (options !== null && typeof options === 'object') ? options.sanitizer : undefined;
          if (_p10Via) { try { globalThis.__zwTtSinkGateBypass = true; } catch (_eK385bp) {} }
          try {
            if (s === undefined || s === null) return _zwSanLegacyUnsafe(html);
            // 刀k385 r2：s-set 分支（净化管线）不经 part03 sink 门——raw 串的
            // TT 转换须在管线前显式补（enforced＋审门在座＋非政策通道）：语料
            // 「string with an empty sanitizer config is converted by createHTML」
            // 断言 createHTMLCalls===1；管线内部 legacy(clean) 已在
            // _zwSanParseHtmlImpl 旗窗内直通（k385 旗纪律），不再二次转换。
            // 审门缺席回退旧形（管线内部二次门），零漂移。
            if (_p10Enf && !_p10Via
                && typeof globalThis.__zwPosVetParserOptions === 'function'
                && typeof globalThis.__zwTtSinkValue === 'function') {
              html = String(globalThis.__zwTtSinkValue('TrustedHTML', html, 'Document parseHTMLUnsafe'));
            }
            return _zwSanParseHtmlImpl(html, options, false);
          } finally {
            if (_p10Via) { try { globalThis.__zwTtSinkGateBypass = false; } catch (_eK385bp2) {} }
          }
        };
        try { Object.defineProperty(globalThis.Document.parseHTMLUnsafe, 'name', { value: 'parseHTMLUnsafe', configurable: true }); } catch (_e140UnN) {}
        try { globalThis.Document.__zwSanUnsafeWrapped = true; } catch (_eWrap) {}
      }
    }
  } catch (_eSanDoc) {}
  // DC-2 切片 7（wptfyi-dom，2026-11-23）：桥扩展——part15 位置方法族（链尾件，
  // 只走 globalThis 契约域）消费消毒底座两原语。桥本体在 part05 建（早于本件
  // 装配），此处原地补键；对象在席守卫防装配序倒置。
  if (globalThis.__zwSanBridge) {
    globalThis.__zwSanBridge.resolveOptions = _zwSanResolveOptions;
    globalThis.__zwSanBridge.filterList = _zwSanFilterList;
    // k358（wptfyi-dom）：流式会话 per-op 消毒判读——part15 flat op 流消费面。
    // filterList 的数组三态读回对**扁平 op**（子级未到、unwrap 提升源空）无
    // unwrap/remove 区分形；判读直读＋keep 臂属性就地过滤，shim 按判读分流
    //（unwrap 子级并位 redirect / remove 子级经 liveMap miss 静默丢）。判定域与
    // _zwSanFilterList 单元素臂同源（verdict + attrs 两站；注释/PI 判定同款门）。
    globalThis.__zwSanBridge.sanOpVerdict = function (mock, san, safe) {
      if (!mock || typeof mock.nodeType !== 'number') return 'keep';
      var cfgO = san && san.__zwSanCfg ? san.__zwSanCfg : null;
      if (!cfgO) return 'keep';
      if (mock.nodeType === 1) {
        var vdO = _zwSanElementVerdict(mock, cfgO, safe);
        if (vdO.v === 'keep') {
          try { _zwSanFilterElementAttrs(mock, cfgO, safe, vdO.entry); } catch (_eSovA) {}
        }
        return String(vdO.v || 'keep');
      }
      if (mock.nodeType === 8) {
        return (safe ? !cfgO.__zwCommentsExplicitTrue : !cfgO.comments) ? 'remove' : 'keep';
      }
      if (mock.nodeType === 7) {
        return _zwSanPiAllowed(mock, cfgO, safe) ? 'keep' : 'remove';
      }
      return 'keep';
    };
    // k358 DSR 三门消费面（part15 SR op／内联 sr 挂载前调用）。SR 视图 nodes
    // 为 op 形深条目（{k:'E',tag,attrs:[{n,v}],children}）——真树过滤臂不可达
    //（engine close 物化先于 shim 逐 op 判读＝sr 子树 attrs 恒 raw 形，
    // 「remove-internal」面 forbidden 残留实证）。view 适配
    // _zwSanFilterElementAttrs 的 removeAttribute 消费形；过滤后回写 attrs。
    // unwrap 臂＝SR 树内并位（子级不上出 shadow root——与 sanMockTreeS 模板
    // contents 围栏同语义，上提域＝SR 子树内部）。
    globalThis.__zwSanBridge.sanSrNodesFilter = function (nodes, san, safe) {
      var cfgO = san && san.__zwSanCfg ? san.__zwSanCfg : null;
      if (!cfgO || !nodes || !nodes.length) return nodes;
      var mkViewO = function (tagO, attrsO) {
        var listO = [];
        try {
          var raO = attrsO || [];
          for (var jO = 0; jO < raO.length; jO++) {
            listO.push({ name: String(raO[jO].n), value: raO[jO].v == null ? '' : String(raO[jO].v), namespaceURI: null });
          }
        } catch (_eSrA) { listO = []; }
        return {
          nodeType: 1, tagName: tagO, localName: tagO, namespaceURI: null,
          attributes: listO,
          removeAttribute: function (qO) {
            var qlO = String(qO).toLowerCase();
            for (var rO = listO.length - 1; rO >= 0; rO--) {
              if (String(listO[rO].name).toLowerCase() === qlO) listO.splice(rO, 1);
            }
          }
        };
      };
      var walkO = function (listW) {
        var outW = [];
        for (var iW = 0; iW < listW.length; iW++) {
          var ndW = listW[iW];
          if (!ndW) continue;
          if (ndW.k !== 'E') { outW.push(ndW); continue; }
          var viewW = mkViewO(ndW.tag, ndW.attrs);
          var vdW = { v: 'keep', entry: null };
          try { vdW = _zwSanElementVerdict(viewW, cfgO, safe); } catch (_eSrV) { vdW = { v: 'keep', entry: null }; }
          if (vdW.v === 'remove') continue;
          if (vdW.v === 'keep') {
            try { _zwSanFilterElementAttrs(viewW, cfgO, safe, vdW.entry); } catch (_eSrF) {}
          }
          var kidsW = walkO(ndW.children || []);
          if (vdW.v === 'unwrap') {
            for (var uW = 0; uW < kidsW.length; uW++) outW.push(kidsW[uW]);
            continue;
          }
          ndW.attrs = viewW.attributes.map(function (mW) { return { n: mW.name, v: mW.value }; });
          ndW.children = kidsW;
          outW.push(ndW);
        }
        return outW;
      };
      try { return walkO(nodes); } catch (_eSrWk) { return nodes; }
    };
    // shadowrootmode 剥离探测（removeAttributes 配置命中＝DSR 视同 plain
    // template——engine close 物化不知 shim 消毒面，SR op/sr 字段照达＝挂载
    // 前按配置重判；「remove-shadow-root」面 expected null 门）。probe mock
    // 走真过滤臂（元素判读 remove 同样视为不存活）。**中性 tag**：template
    // 命中 fence/unwrap 专项判读（verdict 面非 attr 面——probe9 rs/ri 倒置实
    // 证），attr 存活问的是配置方向，须用无专项语义的元素名探测。
    // https://wicg.github.io/sanitizer-api/#sanitizerconfig-removeattributes
    globalThis.__zwSanBridge.sanAttrSurvives = function (tag, attrName, san, safe) {
      var cfgO = san && san.__zwSanCfg ? san.__zwSanCfg : null;
      if (!cfgO) return true;
      var attrsS = [{ name: String(attrName), value: 'open', namespaceURI: null }];
      var viewS = {
        nodeType: 1, tagName: tag, localName: tag, namespaceURI: null,
        attributes: attrsS,
        removeAttribute: function (qS) {
          var qlS = String(qS).toLowerCase();
          for (var rS = attrsS.length - 1; rS >= 0; rS--) {
            if (String(attrsS[rS].name).toLowerCase() === qlS) attrsS.splice(rS, 1);
          }
        }
      };
      try {
        var vdS = _zwSanElementVerdict(viewS, cfgO, safe);
        if (vdS.v === 'remove') return false;
        if (vdS.v === 'keep') _zwSanFilterElementAttrs(viewS, cfgO, safe, vdS.entry);
      } catch (_eSrS2) { return true; }
      return attrsS.length > 0;
    };
  }
})();
