// ============================================================================
// part28-a11y-role-accname.js — W3C WAI-ARIA 1.2 / HTML-AAM 1.0 / AccName 1.2
// https://w3c.github.io/aria/
// https://w3c.github.io/html-aam/
// https://w3c.github.io/accname/
// ============================================================================
// 提供 test_driver.get_computed_role 后端 `globalThis.__zwComputedRole(el)`，
// 并增强 `globalThis.__zwComputedLabel(el)`（在兼容既有 k236/k237 aria-labelledby /
// ariaLabelledByElements / <label> 路径的基础上补齐 aria-label、host-language、
// embedded control、name-from-content 与 tooltip 计算）。
(function () {
  // WAI-ARIA 1.2 具体非抽象角色集合（https://w3c.github.io/aria/#role_definitions）
  var CONCRETE_ROLES = {
    'alert': true, 'alertdialog': true, 'application': true, 'article': true,
    'banner': true, 'blockquote': true, 'button': true, 'caption': true,
    'cell': true, 'checkbox': true, 'code': true, 'columnheader': true,
    'combobox': true, 'complementary': true, 'contentinfo': true, 'definition': true,
    'deletion': true, 'dialog': true, 'directory': true, 'document': true,
    'emphasis': true, 'feed': true, 'figure': true, 'form': true,
    'generic': true, 'grid': true, 'gridcell': true, 'group': true,
    'heading': true, 'img': true, 'image': true, 'insertion': true,
    'link': true, 'list': true, 'listbox': true, 'listitem': true,
    'log': true, 'main': true, 'mark': true, 'marquee': true,
    'math': true, 'menu': true, 'menubar': true, 'menuitem': true,
    'menuitemcheckbox': true, 'menuitemradio': true, 'meter': true, 'navigation': true,
    'none': true, 'note': true, 'option': true, 'paragraph': true,
    'presentation': true, 'progressbar': true, 'radio': true, 'radiogroup': true,
    'region': true, 'row': true, 'rowgroup': true, 'rowheader': true,
    'scrollbar': true, 'search': true, 'searchbox': true, 'separator': true,
    'slider': true, 'spinbutton': true, 'status': true, 'strong': true,
    'subscript': true, 'suggestion': true, 'superscript': true, 'switch': true,
    'tab': true, 'table': true, 'tablist': true, 'tabpanel': true,
    'term': true, 'textbox': true, 'time': true, 'timer': true,
    'toolbar': true, 'tooltip': true, 'tree': true, 'treegrid': true,
    'treeitem': true,
    // Graphics ARIA / DPUB-ARIA 常见具体角色
    'graphics-document': true, 'graphics-object': true, 'graphics-symbol': true,
    'doc-abstract': true, 'doc-acknowledgments': true, 'doc-afterword': true,
    'doc-appendix': true, 'doc-backlink': true, 'doc-biblioentry': true,
    'doc-bibliography': true, 'doc-biblioref': true, 'doc-chapter': true,
    'doc-colophon': true, 'doc-conclusion': true, 'doc-cover': true,
    'doc-credit': true, 'doc-credits': true, 'doc-dedication': true,
    'doc-endnote': true, 'doc-endnotes': true, 'doc-epigraph': true,
    'doc-epilogue': true, 'doc-errata': true, 'doc-example': true,
    'doc-footnote': true, 'doc-foreword': true, 'doc-glossary': true,
    'doc-glossref': true, 'doc-index': true, 'doc-introduction': true,
    'doc-noteref': true, 'doc-notice': true, 'doc-pagebreak': true,
    'doc-pagefooter': true, 'doc-pageheader': true, 'doc-pagelist': true,
    'doc-part': true, 'doc-preface': true, 'doc-prologue': true,
    'doc-pullquote': true, 'doc-qna': true, 'doc-subtitle': true,
    'doc-tip': true, 'doc-toc': true
  };

  // 禁止命名的角色（https://w3c.github.io/aria/#namefromprohibited）
  var NAME_PROHIBITED_ROLES = {
    'caption': true, 'code': true, 'deletion': true, 'emphasis': true,
    'generic': true, 'insertion': true, 'mark': true, 'none': true,
    'paragraph': true, 'presentation': true, 'strong': true,
    'subscript': true, 'suggestion': true, 'superscript': true
  };

  // 允许 Name From Content 的角色（https://w3c.github.io/aria/#namefromcontent）
  var NAME_FROM_CONTENT_ROLES = {
    'button': true, 'cell': true, 'checkbox': true, 'columnheader': true,
    'gridcell': true, 'heading': true, 'link': true, 'menuitem': true,
    'menuitemcheckbox': true, 'menuitemradio': true, 'option': true,
    'radio': true, 'row': true, 'rowheader': true, 'switch': true,
    'tab': true, 'tooltip': true, 'treeitem': true, 'doc-backlink': true,
    'doc-biblioref': true, 'doc-glossref': true, 'doc-noteref': true
  };

  // 禁止被 role="presentation"/"none" 覆盖的全局 ARIA 属性检查
  var GLOBAL_ARIA_ATTRS = [
    'aria-atomic', 'aria-busy', 'aria-controls', 'aria-current',
    'aria-describedby', 'aria-description', 'aria-details', 'aria-dropeffect',
    'aria-flowto', 'aria-grabbed', 'aria-haspopup', 'aria-hidden',
    'aria-keyshortcuts', 'aria-label', 'aria-labelledby', 'aria-live',
    'aria-owns', 'aria-relevant', 'aria-roledescription'
  ];

  // HTML-AAM 1.0 简单标签→隐式角色映射表（https://w3c.github.io/html-aam/#html-element-role-mappings）
  var TAG_SIMPLE_ROLE = {
    'article': 'article',
    'aside': 'complementary',
    'blockquote': 'blockquote',
    'button': 'button',
    'caption': 'caption',
    'code': 'code',
    'datalist': 'listbox',
    'dd': 'definition',
    'del': 'deletion',
    'details': 'group',
    'dfn': 'term',
    'dt': 'term',
    'dialog': 'dialog',
    'em': 'emphasis',
    'fieldset': 'group',
    'figure': 'figure',
    'h1': 'heading', 'h2': 'heading', 'h3': 'heading',
    'h4': 'heading', 'h5': 'heading', 'h6': 'heading',
    'hgroup': 'group',
    'hr': 'separator',
    'html': 'document',
    'ins': 'insertion',
    'main': 'main',
    'mark': 'mark',
    'math': 'math',
    'menu': 'list',
    'meter': 'meter',
    'nav': 'navigation',
    'ol': 'list',
    'optgroup': 'group',
    'option': 'option',
    'output': 'status',
    'p': 'paragraph',
    'progress': 'progressbar',
    's': 'deletion',
    'search': 'search',
    'strong': 'strong',
    'sub': 'subscript',
    'summary': 'button',
    'sup': 'superscript',
    'svg': 'graphics-document',
    'table': 'table',
    'tbody': 'rowgroup',
    'textarea': 'textbox',
    'tfoot': 'rowgroup',
    'thead': 'rowgroup',
    'time': 'time',
    'tr': 'row',
    'ul': 'list',
    'div': 'generic',
    'span': 'generic'
  };

  function _tag(el) {
    if (!el || !el.tagName) return '';
    return String(el.tagName).toLowerCase();
  }

  function _attr(el, name) {
    try {
      var v = el.getAttribute(name);
      return v === null || v === undefined ? null : String(v);
    } catch (_e) {
      return null;
    }
  }

  function _hasAttr(el, name) {
    try {
      return Boolean(el.hasAttribute(name));
    } catch (_e) {
      return _attr(el, name) !== null;
    }
  }

  function _hasAccessibleNameFromAttr(el) {
    var al = _attr(el, 'aria-label');
    if (al && al.trim() !== '') return true;
    var alb = _attr(el, 'aria-labelledby');
    if (alb && alb.trim() !== '') {
      var ids = alb.trim().split(/\s+/);
      for (var i = 0; i < ids.length; i++) {
        var ref = globalThis.document ? globalThis.document.getElementById(ids[i]) : null;
        if (ref) {
          var txt = _computeAccName(ref, [el], true, false);
          if (txt && txt.trim() !== '') return true;
        }
      }
    }
    var t = _attr(el, 'title');
    if (t && t.trim() !== '') return true;
    return false;
  }

  function _svgChildTitleText(el) {
    var kids = el ? (el.children || []) : [];
    for (var i = 0; i < kids.length; i++) {
      if (_tag(kids[i]) === 'title') {
        var txt = _normalizeWs(kids[i].textContent || '');
        if (txt !== '') return txt;
      }
    }
    return '';
  }

  function _isSvgElement(el) {
    if (!el) return false;
    if (el.namespaceURI && String(el.namespaceURI).indexOf('svg') !== -1) return true;
    var t = _tag(el);
    if (t === 'svg') return true;
    if (t === 'circle' || t === 'ellipse' || t === 'g' || t === 'line' || t === 'path' ||
        t === 'polygon' || t === 'polyline' || t === 'rect' || t === 'use' || t === 'image' ||
        t === 'foreignobject' || t === 'symbol' || t === 'text' || t === 'tspan') {
      return Boolean(_ancestorHasTag(el, { 'svg': true }));
    }
    return false;
  }

  function _hasSvgName(el) {
    if (_hasAccessibleNameFromAttr(el)) return true;
    if (_svgChildTitleText(el) !== '') return true;
    var xt = _attr(el, 'xlink:title');
    if (xt && xt.trim() !== '') return true;
    return false;
  }

  function _isFocusable(el) {
    var ti = _attr(el, 'tabindex');
    if (ti !== null && ti.trim() !== '' && !isNaN(Number(ti))) return true;
    if (_hasAttr(el, 'contenteditable') && _attr(el, 'contenteditable') !== 'false') return true;
    var tag = _tag(el);
    if ((tag === 'a' || tag === 'area') && _hasAttr(el, 'href')) return true;
    if ((tag === 'button' || tag === 'input' || tag === 'select' || tag === 'textarea') && !_hasAttr(el, 'disabled')) {
      return !(tag === 'input' && (_attr(el, 'type') || '').toLowerCase() === 'hidden');
    }
    return false;
  }

  function _hasGlobalAria(el) {
    for (var i = 0; i < GLOBAL_ARIA_ATTRS.length; i++) {
      var v = _attr(el, GLOBAL_ARIA_ATTRS[i]);
      if (v !== null && v.trim() !== '') return true;
    }
    return false;
  }

  function _ancestorHasTag(el, tagsMap) {
    var cur = el ? el.parentElement : null;
    while (cur) {
      if (tagsMap[_tag(cur)]) return cur;
      cur = cur.parentElement;
    }
    return null;
  }

  function _implicitRole(el) {
    var tag = _tag(el);
    if (!tag) return '';
    // SVG-AAM 1.0 (https://w3c.github.io/svg-aam/#mapping_role_table)
    if (_isSvgElement(el)) {
      if (tag === 'svg') return 'graphics-document';
      if (tag === 'a') return (_hasAttr(el, 'href') || _hasAttr(el, 'xlink:href')) ? 'link' : 'generic';
      if (tag === 'image') return (_hasSvgName(el) || _isFocusable(el) || _hasGlobalAria(el)) ? 'img' : 'none';
      if (tag === 'g') return (_hasSvgName(el) || _isFocusable(el) || _hasGlobalAria(el)) ? 'group' : 'generic';
      if (tag === 'circle' || tag === 'ellipse' || tag === 'line' || tag === 'path' ||
          tag === 'polygon' || tag === 'polyline' || tag === 'rect' || tag === 'use') {
        return (_hasSvgName(el) || _isFocusable(el) || _hasGlobalAria(el)) ? 'graphics-symbol' : 'none';
      }
      if (tag === 'foreignobject') return (_hasSvgName(el) || _isFocusable(el) || _hasGlobalAria(el)) ? 'group' : 'generic';
      if (tag === 'text') return 'generic';
      return '';
    }
    if (tag === 'a' || tag === 'area') {
      return _hasAttr(el, 'href') ? 'link' : 'generic';
    }
    if (tag === 'aside') {
      // HTML-AAM el-aside (https://w3c.github.io/html-aam/#el-aside):
      // scoped to body or main -> complementary; nested in sectioning content -> generic unless named
      var curA = el.parentElement;
      while (curA) {
        var ptA = _tag(curA);
        if (ptA === 'article' || ptA === 'aside' || ptA === 'nav') {
          return _hasAccessibleNameFromAttr(el) ? 'complementary' : 'generic';
        }
        if (ptA === 'section') {
          if (_hasAccessibleNameFromAttr(curA)) {
            return _hasAccessibleNameFromAttr(el) ? 'complementary' : 'generic';
          }
          // Un-named section: per HTML-AAM, aside nested in sectioning content without accessible name -> generic
          return _hasAccessibleNameFromAttr(el) ? 'complementary' : 'generic';
        }
        if (ptA === 'main' || ptA === 'body') break;
        curA = curA.parentElement;
      }
      return 'complementary';
    }
    if (tag === 'img') {
      var alt = _attr(el, 'alt');
      if (alt === '' && !_hasGlobalAria(el) && !_isFocusable(el)) return 'none';
      return 'img';
    }
    if (tag === 'input') {
      var type = (_attr(el, 'type') || 'text').toLowerCase();
      if (type === 'button' || type === 'image' || type === 'reset' || type === 'submit') return 'button';
      if (type === 'checkbox') return _hasAttr(el, 'switch') ? 'switch' : 'checkbox';
      if (type === 'radio') return 'radio';
      if (type === 'range') return 'slider';
      if (type === 'number') return 'spinbutton';
      if (type === 'search') return _hasAttr(el, 'list') ? 'combobox' : 'searchbox';
      if (type === 'text' || type === 'tel' || type === 'url' || type === 'email' || type === '') {
        return _hasAttr(el, 'list') ? 'combobox' : 'textbox';
      }
      if (type === 'hidden') return '';
      if (type === 'color' || type === 'date' || type === 'datetime-local' ||
          type === 'file' || type === 'month' || type === 'time' || type === 'week') {
        return '';
      }
      return 'textbox';
    }
    if (tag === 'select') {
      var mult = _hasAttr(el, 'multiple');
      var sz = parseInt(_attr(el, 'size') || '1', 10);
      return (mult || (sz > 1)) ? 'listbox' : 'combobox';
    }
    if (tag === 'header' || tag === 'footer') {
      var sectioning = { 'article': true, 'aside': true, 'main': true, 'nav': true, 'section': true };
      var ancHf = el.parentElement;
      while (ancHf) {
        var atHf = _tag(ancHf);
        var arHf = (_attr(ancHf, 'role') || '').trim().toLowerCase();
        if (sectioning[atHf] || arHf === 'article' || arHf === 'complementary' ||
            arHf === 'main' || arHf === 'navigation' || arHf === 'region') {
          return 'generic';
        }
        ancHf = ancHf.parentElement;
      }
      return tag === 'header' ? 'banner' : 'contentinfo';
    }
    if (tag === 'section') {
      return _hasAccessibleNameFromAttr(el) ? 'region' : 'generic';
    }
    if (tag === 'form') {
      return _hasAccessibleNameFromAttr(el) ? 'form' : 'generic';
    }
    if (tag === 'address') {
      return 'group';
    }
    if (tag === 'dir') {
      return 'list';
    }
    if (tag === 'li') {
      var lp = el.parentElement;
      var lpt = lp ? _tag(lp) : '';
      var lpr = lp ? (_attr(lp, 'role') || '').trim().toLowerCase() : '';
      if (lpr === 'none' || lpr === 'presentation') return 'generic';
      if (lpt === 'ul' || lpt === 'ol' || lpt === 'menu' || lpt === 'dir' || lpr === 'list') return 'listitem';
      return 'generic';
    }
    if (tag === 'summary') {
      var sp = el.parentElement;
      if (sp && _tag(sp) === 'details') {
        var skids = sp.children || [];
        for (var ski = 0; ski < skids.length; ski++) {
          if (_tag(skids[ski]) === 'summary') {
            return skids[ski] === el ? 'button' : 'generic';
          }
        }
      }
      return 'generic';
    }
    if (tag === 'td') {
      var tbl = _ancestorHasTag(el, { 'table': true });
      if (tbl) {
        var tr = (_attr(tbl, 'role') || '').trim().toLowerCase();
        if (tr === 'none' || tr === 'presentation') return 'generic';
        if (tr === 'grid' || tr === 'treegrid') return 'gridcell';
      }
      return 'cell';
    }
    if (tag === 'th') {
      var tblH = _ancestorHasTag(el, { 'table': true });
      if (tblH) {
        var trH = (_attr(tblH, 'role') || '').trim().toLowerCase();
        if (trH === 'none' || trH === 'presentation') return 'generic';
      }
      var scope = (_attr(el, 'scope') || '').toLowerCase();
      if (scope === 'row' || scope === 'rowgroup') return 'rowheader';
      if (scope === 'col' || scope === 'colgroup') return 'columnheader';
      // HTML-AAM: th in a row containing only th cells -> columnheader; otherwise if first cell/no sibling th -> rowheader
      var trEl = el.parentElement;
      if (trEl && _tag(trEl) === 'tr') {
        var hasTd = false;
        var rowKids = trEl.children || [];
        for (var rki = 0; rki < rowKids.length; rki++) {
          if (_tag(rowKids[rki]) === 'td') { hasTd = true; break; }
        }
        if (hasTd) return 'rowheader';
      }
      return 'columnheader';
    }
    if (tag === 'tr' || tag === 'thead' || tag === 'tbody' || tag === 'tfoot') {
      var tblR = _ancestorHasTag(el, { 'table': true });
      if (tblR) {
        var trR = (_attr(tblR, 'role') || '').trim().toLowerCase();
        if (trR === 'none' || trR === 'presentation') return 'generic';
      }
    }
    if (tag === 'caption') {
      var cp = el.parentElement;
      if (!cp || _tag(cp) !== 'table') return 'generic';
      var cpr = (_attr(cp, 'role') || '').trim().toLowerCase();
      if (cpr === 'none' || cpr === 'presentation') return 'generic';
      return 'caption';
    }
    if (Object.prototype.hasOwnProperty.call(TAG_SIMPLE_ROLE, tag)) {
      return TAG_SIMPLE_ROLE[tag];
    }
    return '';
  }

  function _computedRole(el) {
    if (!el || typeof el !== 'object') return '';
    // 1. 显式 role 属性（WAI-ARIA 1.2 §role attribute：按空白切分取首个合法具体角色）
    var rawRole = _attr(el, 'role');
    if (rawRole !== null && rawRole.trim() !== '') {
      var tokens = rawRole.trim().split(/\s+/);
      for (var i = 0; i < tokens.length; i++) {
        var tok = tokens[i].toLowerCase();
        if (!CONCRETE_ROLES[tok]) continue;
        // image 为 img 的同义角色（ARIA 1.3）
        if (tok === 'image') tok = 'img';
        // Presentational Role Conflict Resolution (https://w3c.github.io/aria/#conflict_resolution_presentation_none)
        if (tok === 'presentation' || tok === 'none') {
          if (_isFocusable(el) || _hasGlobalAria(el)) {
            return _implicitRole(el);
          }
          return 'none';
        }
        return tok;
      }
    }
    return _implicitRole(el);
  }

  globalThis.__zwComputedRole = function (elOrSel) {
    try {
      var el = (elOrSel && typeof elOrSel === 'object')
        ? elOrSel
        : (globalThis.document ? globalThis.document.querySelector(String(elOrSel || '')) : null);
      if (!el || typeof el !== 'object') return '';
      return _computedRole(el);
    } catch (_e) {
      return '';
    }
  };

  // ==========================================================================
  // AccName 1.2 完整计算（增强 globalThis.__zwComputedLabel）
  // https://w3c.github.io/accname/
  // ==========================================================================
  var _prevComputedLabel = typeof globalThis.__zwComputedLabel === 'function'
    ? globalThis.__zwComputedLabel
    : null;

  function _normalizeWs(str) {
    // AccName 仅折叠/裁剪 ASCII 空白（\t \n \r \f space），保留 NBSP (\u00A0)
    return String(str || '')
      .replace(/[\t\n\r\f ]+/g, ' ')
      .replace(/^[\t\n\r\f ]+|[\t\n\r\f ]+$/g, '');
  }

  function _isHidden(el) {
    if (!el || el.nodeType !== 1) return false;
    if (_hasAttr(el, 'hidden')) return true;
    var ah = _attr(el, 'aria-hidden');
    if (ah && ah.toLowerCase() === 'true') return true;
    // HTML-AAM: <area> elements inside <map> have UA display:none yet remain accessible
    if (_tag(el) === 'area') return false;
    try {
      if (el.style) {
        if (el.style.display === 'none' || el.style.visibility === 'hidden') return true;
      }
      if (typeof globalThis.getComputedStyle === 'function') {
        var cs = globalThis.getComputedStyle(el);
        if (cs) {
          if (cs.display === 'none' || cs.visibility === 'hidden') return true;
        }
      }
    } catch (_e) {}
    return false;
  }

  // 刀k543：RT 公共面链式解析（accname 2B labelledby 消费臂专用）。closed 根页影
  // getter null 不可达（spec），交 k236 注册表回落臂；open 根经 SR 公共视图三态
  // 消费——语义同 part03 _zwRtConsumerTarget（命中→内目标链式多层、未设→host
  // 本身、''/dangling→null 无效）。
  // https://dom.spec.whatwg.org/#shadowroot-reference-target
  function _k543RtHostTarget(start) {
    var cur = start, guard = 0;
    while (cur && guard++ < 16) {
      var sr = null;
      try { sr = cur.shadowRoot; } catch (_e543sr) { return cur; }
      if (!sr || typeof sr !== 'object' || sr.nodeType !== 11) return cur;
      var rtId = null;
      try { rtId = sr.referenceTarget; } catch (_e543rt) { return cur; }
      if (rtId == null) return cur;
      if (String(rtId) === '') return null;
      var inner = null;
      try {
        inner = (typeof sr.getElementById === 'function') ? sr.getElementById(String(rtId)) : null;
      } catch (_e543g) { inner = null; }
      if (!inner || typeof inner !== 'object') return null;
      cur = inner;
    }
    return null;
  }

  // 刀k543：shadow 树内判定（accname 2D 原生 label 关联 RT 承接臂的门）——
  // parentNode 链上行遇 ShadowRoot（nodeType 11）即真；guard 16 防环。light DOM
  // 控件不经此臂（part28 既有 document 走查语义零变化）。
  function _k543InShadowTree(node) {
    var cur = node, guard = 0;
    while (cur && guard++ < 16) {
      try { cur = cur.parentNode; } catch (_e543pn) { return false; }
      if (!cur || typeof cur !== 'object') return false;
      if (cur.nodeType === 11) return true;
    }
    return false;
  }

  function _computeAccName(node, visited, inLabelledBy, isRoot) {
    if (!node || typeof node !== 'object') return '';
    if (node.nodeType === 3) {
      return String(node.nodeValue || '');
    }
    if (node.nodeType !== 1) return '';

    // 防止循环引用
    if (visited.indexOf(node) !== -1) return '';

    // Step 2A: 隐藏节点不贡献名称（除非是直接被 aria-labelledby 引用的节点或其后代）
    if (!inLabelledBy && _isHidden(node)) return '';

    var role = _computedRole(node);
    var tag = _tag(node);
    var nextVisited = visited.concat([node]);

    // Step 2B: aria-labelledby（仅根节点或非已在 labelledby 递归内时生效）
    if (!inLabelledBy) {
      var lb = _attr(node, 'aria-labelledby');
      if (lb && lb.trim() !== '') {
        var ids = lb.trim().split(/\s+/);
        var parts = [];
        for (var i = 0; i < ids.length; i++) {
          var ref = globalThis.document ? globalThis.document.getElementById(ids[i]) : null;
          if (!ref) continue;
          // 允许自引用（ref === node）：跳过 2B 直接继续 2C/2D/2F
          var refVisited = (ref === node) ? visited : nextVisited;
          var txt = _computeAccName(ref, refVisited, true, false);
          // 刀k543（wptfyi-html）：ref 为 shadow host 时名称经 reference target
          // 解析（shadowrootreferencetarget 声明面与 attachShadow init 命令面同读
          // SR 公共视图）。2B 递归只走 light DOM——host light 子被声明式模板消费后
          // 恒空，名称住在 SR 内 RT 元素（reference-target dom-mutation host1→label1
          // 面），light flatten 空＝假空标签。closed 根页影 getter null 不可达，沿
          // 下方 reflection 回落臂（k236 注册表通道）承接，不在此重复。三态语义同
          // part03 _zwRtConsumerTarget：命中→内目标（链式多层）、未设→host 本身
          // （不重算）、''/dangling→该源无效（维持空 txt 剔除）。
          // https://w3c.github.io/accname/#step-2B
          // https://dom.spec.whatwg.org/#shadowroot-reference-target
          if (!txt) {
            var rtEl = _k543RtHostTarget(ref);
            if (rtEl && rtEl !== ref) {
              txt = _computeAccName(rtEl, refVisited, true, false);
            }
          }
          if (txt) parts.push(txt);
        }
        var joined = _normalizeWs(parts.join(' '));
        if (joined !== '') return joined;
      }
      // 保留 k236 ariaLabelledByElements（Shadow DOM / reflection 路径）
      if (isRoot && _prevComputedLabel) {
        var arr = null;
        try { arr = node.ariaLabelledByElements; } catch (_eA) {}
        if (Array.isArray(arr) && arr.length > 0) {
          var prevRes = _prevComputedLabel(node);
          if (prevRes) return prevRes;
        }
      }
    }

    // Step 2C: aria-label（禁止命名角色在根处忽略 aria-label）
    var ariaLabel = _attr(node, 'aria-label');
    if (ariaLabel !== null && ariaLabel.trim() !== '') {
      if (!isRoot || !NAME_PROHIBITED_ROLES[role]) {
        return _normalizeWs(ariaLabel);
      }
    }

    // Step 2D: Host language label
    // (0) SVG-AAM: child <title> element & xlink:title (https://w3c.github.io/svg-aam/#mapping_additional_nd)
    if (_isSvgElement(node)) {
      var svgTitle = _svgChildTitleText(node);
      if (svgTitle !== '') return svgTitle;
      var xlinkTitle = _attr(node, 'xlink:title');
      if (xlinkTitle !== null && xlinkTitle.trim() !== '') return _normalizeWs(xlinkTitle);
    }
    // (1) img / area / input[type=image] 的 alt 属性
    if (tag === 'img' || tag === 'area' || (tag === 'input' && (_attr(node, 'type') || '').toLowerCase() === 'image')) {
      var alt = _attr(node, 'alt');
      if (alt !== null) {
        if (alt.trim() !== '') return _normalizeWs(alt);
        if (alt === '' && tag !== 'input') return '';
      }
      if (tag === 'input' && (_attr(node, 'type') || '').toLowerCase() === 'image') {
        var imgVal = _attr(node, 'value');
        if (imgVal !== null && imgVal.trim() !== '') return _normalizeWs(imgVal);
        var imgTitle = _attr(node, 'title');
        if (imgTitle !== null && imgTitle.trim() !== '') return _normalizeWs(imgTitle);
        if (alt === '') return '';
        return 'Submit Query';
      }
    }
    // (1b) optgroup label attribute (HTML-AAM)
    if (tag === 'optgroup') {
      var ogLbl = _attr(node, 'label');
      if (ogLbl !== null && ogLbl.trim() !== '') return _normalizeWs(ogLbl);
    }
    // (2) input[type=button|submit|reset] 的 value（或默认 Submit/Reset）
    if (tag === 'input') {
      var itype = (_attr(node, 'type') || 'text').toLowerCase();
      if (itype === 'button' || itype === 'submit' || itype === 'reset') {
        var val = _attr(node, 'value');
        if (val !== null && val.trim() !== '') return _normalizeWs(val);
        if (itype === 'submit') return 'Submit';
        if (itype === 'reset') return 'Reset';
      }
      // (3) 关联 <label>（for= 或祖先包裹）
      if (isRoot) {
        var lblText = _collectHtmlLabels(node, nextVisited);
        if (lblText !== '') return lblText;
        // 刀k543（wptfyi-html）：shadow 树内控件的原生 label 关联承接——label[for=host]
        // /包裹 label 经 reference target 链把关联落在 SR 内 labelable 控件上
        //（label-for/label-descendant computed name 面：RT 目标 input/button 等
        // get_computed_label 应得 label 文本）。本臂 document 走查不含 RT 透传，
        // 关联域语义复用 k237 RT 链式共享核心（_zwK237LabelsOf——.labels 关联域
        // 既有绿面同源），经 k236 转发 shim（_prevComputedLabel）消费；light DOM
        // 不进此臂零变化。
        // https://html.spec.whatwg.org/multipage/forms.html#the-label-element
        // https://dom.spec.whatwg.org/#shadow-host-reference-target（tentative）
        if (_k543InShadowTree(node) && _prevComputedLabel) {
          var prevLbl = _prevComputedLabel(node);
          if (prevLbl) return prevLbl;
        }
      }
    }
    if (isRoot && (tag === 'textarea' || tag === 'select' || tag === 'meter' || tag === 'output' || tag === 'progress' || tag === 'button')) {
      var ctrlLbl = _collectHtmlLabels(node, nextVisited);
      if (ctrlLbl !== '') return ctrlLbl;
      // 刀k543：同上——shadow 树内七 labelable tag 的 RT 关联承接（fancy-host→
      // button/select/textarea 等 label-descendant 面）。
      // https://dom.spec.whatwg.org/#shadow-host-reference-target（tentative）
      if (_k543InShadowTree(node) && _prevComputedLabel) {
        var prevLbl2 = _prevComputedLabel(node);
        if (prevLbl2) return prevLbl2;
      }
    }
    if (tag === 'fieldset') {
      var kids = node.children || [];
      for (var fi = 0; fi < kids.length; fi++) {
        if (_tag(kids[fi]) === 'legend') {
          var lt = _collectSubtreeText(kids[fi], nextVisited, inLabelledBy);
          if (lt) return _normalizeWs(lt);
          break;
        }
      }
    }
    if (tag === 'table') {
      var tkids = node.children || [];
      for (var ti = 0; ti < tkids.length; ti++) {
        if (_tag(tkids[ti]) === 'caption') {
          var ct = _collectSubtreeText(tkids[ti], nextVisited, inLabelledBy);
          if (ct) return _normalizeWs(ct);
          break;
        }
      }
    }
    if (tag === 'figure') {
      var fkids = node.children || [];
      for (var gi = 0; gi < fkids.length; gi++) {
        if (_tag(fkids[gi]) === 'figcaption') {
          var ft = _collectSubtreeText(fkids[gi], nextVisited, inLabelledBy);
          if (ft) return _normalizeWs(ft);
          break;
        }
      }
    }

    // Step 2E: Embedded control（当不是根节点、处于计算父级文本内容过程中）
    if (!isRoot) {
      if (tag === 'input') {
        var etype = (_attr(node, 'type') || 'text').toLowerCase();
        if (etype === 'text' || etype === 'search' || etype === 'tel' || etype === 'url' || etype === 'email' || etype === 'number' || etype === 'range') {
          var ev = node.value !== undefined && node.value !== '' ? String(node.value) : (_attr(node, 'value') || '');
          if (ev.trim() !== '') return _normalizeWs(ev);
        }
      } else if (tag === 'textarea') {
        var tv = node.value !== undefined && node.value !== '' ? String(node.value) : String(node.textContent || '');
        if (tv.trim() !== '') return _normalizeWs(tv);
      } else if (tag === 'select') {
        var opts = node.querySelectorAll ? node.querySelectorAll('option') : (node.options || []);
        var selOpt = null;
        for (var oi = 0; oi < opts.length; oi++) {
          if (opts[oi].selected || _hasAttr(opts[oi], 'selected')) { selOpt = opts[oi]; break; }
        }
        if (!selOpt && opts.length > 0) selOpt = opts[0];
        if (selOpt) {
          return _normalizeWs(selOpt.text || selOpt.textContent || '');
        }
      } else if (role === 'textbox') {
        var tbv = _normalizeWs(node.textContent || '');
        if (tbv !== '') return tbv;
      } else if (role === 'combobox' || role === 'listbox') {
        var selEl = node.querySelector ? node.querySelector('[aria-selected="true"]') : null;
        if (selEl) {
          var st = _normalizeWs(selEl.textContent || '');
          if (st !== '') return st;
        }
        var cv = _attr(node, 'value') || (node.value !== undefined ? String(node.value) : '');
        if (cv.trim() !== '') return _normalizeWs(cv);
      } else if (role === 'slider' || role === 'spinbutton' || role === 'progressbar' || role === 'meter') {
        var vt = _attr(node, 'aria-valuetext') || _attr(node, 'aria-valuenow');
        if (vt) return _normalizeWs(vt);
      }
    }

    // Step 2F: Name from content（对根节点仅当角色允许 nameFrom:contents，或非根节点递归拼接）
    var allowContent = !isRoot || inLabelledBy || Boolean(NAME_FROM_CONTENT_ROLES[role]) ||
      tag === 'label' || tag === 'legend' || tag === 'figcaption' || tag === 'caption' || tag === 'summary';
    if (allowContent) {
      var subText = _collectSubtreeText(node, nextVisited, inLabelledBy);
      var norm = _normalizeWs(subText);
      if (norm !== '') return norm;
    }

    // Step 2I: Tooltip（title 属性，以及文本类控件的 placeholder 回退）
    var title = _attr(node, 'title');
    if (title !== null && title.trim() !== '') {
      if (!isRoot || !NAME_PROHIBITED_ROLES[role] || tag === 'abbr') {
        return _normalizeWs(title);
      }
    }
    if (isRoot && (tag === 'input' || tag === 'textarea')) {
      var ph = _attr(node, 'placeholder');
      if (ph !== null && ph.trim() !== '') return _normalizeWs(ph);
    }

    return '';
  }

  function _collectHtmlLabels(ctrl, visited) {
    var labels = [];
    var id = _attr(ctrl, 'id');
    // Walk DOM tree directly via childNodes/children rather than document.querySelectorAll('label')
    // to avoid duplicate entries when innerHTML-inserted labels appear in both snapshot and pending views.
    function _walkLabels(node) {
      if (!node || node.nodeType !== 1) return;
      if (_tag(node) === 'label') {
        var f = _attr(node, 'for');
        if (f !== null) {
          if (id && f === id) labels.push(node);
        } else if (typeof node.contains === 'function' && node.contains(ctrl)) {
          labels.push(node);
        }
      }
      var ch = node.children || [];
      for (var i = 0; i < ch.length; i++) _walkLabels(ch[i]);
    }
    var root = (globalThis.document && (globalThis.document.body || globalThis.document.documentElement)) || null;
    if (root) _walkLabels(root);
    if (labels.length === 0) return '';
    var parts = [];
    for (var j = 0; j < labels.length; j++) {
      var txt = _collectSubtreeText(labels[j], visited.concat([ctrl]), false);
      if (txt) parts.push(txt);
    }
    return _normalizeWs(parts.join(' '));
  }

  function _collectSubtreeText(el, visited, inLabelledBy) {
    var out = '';
    var kids = el.childNodes || [];
    for (var i = 0; i < kids.length; i++) {
      var child = kids[i];
      if (child.nodeType === 3) {
        out += String(child.nodeValue || '');
      } else if (child.nodeType === 1) {
        if (visited.indexOf(child) !== -1) continue;
        if (!inLabelledBy && _isHidden(child)) continue;
        var ctag = _tag(child);
        if (ctag === 'script' || ctag === 'style' || ctag === 'template') continue;
        var piece = _computeAccName(child, visited, inLabelledBy, false);
        if (piece) {
          var isBlockOrCtrl = (ctag === 'div' || ctag === 'p' || ctag === 'li' || ctag === 'br' ||
            ctag === 'h1' || ctag === 'h2' || ctag === 'h3' || ctag === 'h4' || ctag === 'h5' || ctag === 'h6' ||
            ctag === 'input' || ctag === 'select' || ctag === 'textarea');
          if (out && !/[\t\n\r\f ]$/.test(out) && !/^[\t\n\r\f ]/.test(piece) && isBlockOrCtrl) {
            out += ' ';
          }
          out += piece;
          if (isBlockOrCtrl && !/[\t\n\r\f ]$/.test(out)) {
            out += ' ';
          }
        }
      }
    }
    return out;
  }

  globalThis.__zwComputedLabel = function (elOrSel) {
    try {
      var el = (elOrSel && typeof elOrSel === 'object')
        ? elOrSel
        : (globalThis.document ? globalThis.document.querySelector(String(elOrSel || '')) : null);
      if (!el || typeof el !== 'object') return '';
      return _computeAccName(el, [], false, true);
    } catch (_e) {
      return _prevComputedLabel ? _prevComputedLabel(elOrSel) : '';
    }
  };
})();
