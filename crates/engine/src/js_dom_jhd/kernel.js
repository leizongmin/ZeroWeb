// JHD 内核 P0（js-heap-dom-rfc.md §5.1/§5.5）：类层次 + bootstrap 装载 + D1 树读 +
// D2 attributes 最小面 + D3 getElementById。字段序即 hidden class 链——构造时全量
// 初始化、运行期只写不增不删（RFC §5.1 纪律）。
// 写路径：同步入 DomMutation 队列（复用既有 __zw_set_attr wire 回调——直接 push
// mutations，与 shim 写通道同契约，renderer drain apply 消费面不变）。
// 身份键 __zwSel：id 优先（#id），否则位置路径（parent>tag:nth-child(k)）——
// 结构性变更时子树重派生（§5.3 双世界桥的 legacy wire 寻址依赖）。
(function () {
  'use strict';

  var __idIndex = null; // JhdDocument 挂载后指向其 idIndex（便捷闭包）
  var __doc = null;

  function deriveSel(node) {
    // unique selector（P0 简化形）：#id 优先；否则 parentSel>tag:nth-child(k)。
    // 语义对齐 host unique_selector_for_node（drain apply 的 find_by_selector 消费面）。
    if (node.nodeType === 9) return '';
    if (node.id) return '#' + node.id;
    var p = node.parentNode;
    if (!p || p.nodeType === 9) {
      return node.localName;
    }
    var k = 0;
    var cs = p.childNodes;
    for (var i = 0; i < cs.length; i++) {
      if (cs[i].nodeType === 1) { k++; if (cs[i] === node) break; }
    }
    var ps = deriveSel(p);
    return ps ? ps + '>' + node.localName + ':nth-child(' + k + ')' : node.localName + ':nth-child(' + k + ')';
  }

  function reselSubtree(node) {
    // 结构性变更后子树重派生（O(子树)——与 host unique_selector_for_node 同复杂度）
    if (node.nodeType === 1) node.__zwSel = deriveSel(node);
    var cs = node.childNodes;
    for (var i = 0; i < cs.length; i++) reselSubtree(cs[i]);
  }

  function reindexId(node) {
    // id 索引维护：JHD 树内唯一权威（getElementById O(1) 表）
    // document(9) 同样递归 childNodes（修复：此前 9 直返致全树索引空）
    if (node.nodeType === 1 && node.id && __idIndex) __idIndex.set(node.id, node);
    var cs = node.childNodes;
    for (var i = 0; i < cs.length; i++) reindexId(cs[i]);
  }

  class JhdNode {
    constructor(kind, nodeName) {
      this.nodeType = kind;
      this.nodeName = nodeName;
      this.parentNode = null;
      this.childNodes = [];
      this.firstChild = null;
      this.lastChild = null;
      this.previousSibling = null;
      this.nextSibling = null;
      this.ownerDocument = null;
      this.__zwSel = '';
      this.__zwHandle = null;
      this.__zwListeners = null;
    }
    hasChildNodes() { return this.childNodes.length > 0; }
    get children() {
      // 元素子集（P0：快照数组；live collection 语义挂 D3/D9 域）
      var out = [];
      var cs = this.childNodes;
      for (var i = 0; i < cs.length; i++) if (cs[i].nodeType === 1) out.push(cs[i]);
      return out;
    }
    _link(parent) {
      // 挂链（内部）：双链表 + childNodes 同步维护
      this.parentNode = parent;
      this.ownerDocument = parent.ownerDocument || (parent.nodeType === 9 ? parent : null);
    }
  }

  class JhdText extends JhdNode {
    constructor(text) {
      super(3, '#text');
      this.data = String(text);
      this.localName = undefined;
      this.id = '';
    }
  }

  class JhdComment extends JhdNode {
    constructor(text) {
      super(8, '#comment');
      this.data = String(text);
      this.localName = undefined;
      this.id = '';
    }
  }

  class JhdElement extends JhdNode {
    constructor(tagName) {
      super(1, String(tagName).toUpperCase());
      this.tagName = this.nodeName;
      this.localName = String(tagName).toLowerCase();
      this.attributes = new Map();   // name(lower) -> value
      this.attrOrder = [];           // 插入序（outerHTML 序列化面）
      this.className = '';
      this.id = '';
      this.textContent = '';
      this.innerHTMLCache = null;
      this.styleMap = null;
    }
    getAttribute(name) {
      // OPTIMIZATION：热路径先精确查（页面属性读绝大多数已是小写字面量）——
      // 跳过 toLowerCase 的每调用字符串分配（bench 主成本项）；miss 再 ASCII 折曲。
      var n = String(name);
      var v = this.attributes.get(n);
      if (v !== undefined) return v;
      n = n.toLowerCase();
      v = this.attributes.get(n);
      return v !== undefined ? v : null;
    }
    setAttribute(name, value) {
      var n = String(name).toLowerCase();
      var v = value == null ? '' : String(value);
      if (!this.attributes.has(n)) this.attrOrder.push(n);
      this.attributes.set(n, v);
      if (n === 'id') {
        if (this.id && __idIndex && __idIndex.get(this.id) === this) __idIndex.delete(this.id);
        this.id = v;
        if (__idIndex) __idIndex.set(v, this);
        this.__zwSel = deriveSel(this);
        reselSubtree(this);
      } else if (n === 'class') {
        this.className = v;
      }
      // 写路径：既有 wire 回调直入 mutations 队列（drain apply 消费面不变）
      if (typeof __zw_set_attr === 'function') __zw_set_attr(deriveSel(this), n, v);
    }
    removeAttribute(name) {
      var n = String(name).toLowerCase();
      this.attributes.delete(n);
      var oi = this.attrOrder.indexOf(n);
      if (oi >= 0) this.attrOrder.splice(oi, 1);
      if (typeof __zw_remove_attr === 'function') __zw_remove_attr(deriveSel(this), n);
    }
    // D3 子树查询（本地走查；spec descendants-only 不含自身）
    querySelector(sel) {
      var a = __jhdQueryAll(this, String(sel), false);
      return a && a.length ? a[0] : (a === null ? null : null);
    }
    querySelectorAll(sel) {
      var a = __jhdQueryAll(this, String(sel), true);
      return a === null ? [] : a;
    }
  }

  class JhdDocument extends JhdNode {
    constructor() {
      super(9, '#document');
      this.documentElement = null;
      this.body = null;
      this.head = null;
      this.idIndex = new Map();
    }
    getElementById(id) {
      return this.idIndex.get(String(id)) || null;
    }
    createElement(tag) {
      return new JhdElement(String(tag));
    }
    createTextNode(text) {
      return new JhdText(text);
    }
    // D3 查询（本地走查，零往返）：compound 形态 tag/#id/.class/[attr]/[attr=v]
    //（与 legacy _queryTreeByCompound 同形态范围；组合器/伪类挂后续域）。
    querySelector(sel) {
      var a = __jhdQueryAll(this, String(sel), false);
      return a.length ? a[0] : null;
    }
    querySelectorAll(sel) {
      return __jhdQueryAll(this, String(sel), true);
    }
  }

  // compound 解析 + 匹配（P1 形态；解析失败返 null = caller 回落 legacy 通道挂账）
  function __jhdParseCompound(sel) {
    var comp = { tag: '*', id: null, classes: [], attrs: [] };
    var re = /([a-zA-Z][\w-]*|\*)|#([\w-]+)|\.([\w-]+)|\[([^\]=~^$*|]+)(?:([~^$*|]?=)"([^"]*)"|([~^$*|]?=)'([^']*)'|([~^$*|]=)([^\]]*))?\]/g;
    var m;
    var matched = false;
    while ((m = re.exec(sel)) !== null) {
      matched = true;
      if (m[1] !== undefined) comp.tag = m[1];
      else if (m[2] !== undefined) comp.id = m[2];
      else if (m[3] !== undefined) comp.classes.push(m[3]);
      else if (m[4] !== undefined) {
        var name = m[4].trim();
        var val = m[6] !== undefined ? m[6] : (m[8] !== undefined ? m[8] : (m[10] !== undefined ? m[10] : null));
        var op = m[5] || m[7] || m[9];
        if (op === undefined || op === '') op = null;
        else if (op === '=') op = '=';
        else return null; // ~=^=$=*=| 不在 P1 形态（caller 回落）
        comp.attrs.push({ name: name.toLowerCase(), op: op, value: val });
      }
    }
    return matched ? comp : null;
  }

  function __jhdCompoundMatch(el, comp) {
    if (comp.tag !== '*' && el.localName !== comp.tag.toLowerCase()) return false;
    if (comp.id !== null && el.id !== comp.id) return false;
    for (var ci = 0; ci < comp.classes.length; ci++) {
      var have = ' ' + el.className.replace(/\s+/g, ' ').trim() + ' ';
      if (have.indexOf(' ' + comp.classes[ci] + ' ') < 0) return false;
    }
    for (var ai = 0; ai < comp.attrs.length; ai++) {
      var a = comp.attrs[ai];
      var v = el.attributes.get(a.name);
      if (v === undefined) return false;
      if (a.op === '=') { if (v !== a.value) return false; }
    }
    return true;
  }

  function __jhdQueryAll(root, sel, all) {
    var comp = __jhdParseCompound(sel);
    if (!comp) return null; // caller 回落 legacy 通道（挂账域）
    var out = [];
    (function walk(n) {
      var cs = n.childNodes;
      for (var i = 0; i < cs.length; i++) {
        var c = cs[i];
        if (c.nodeType !== 1) continue;
        if (__jhdCompoundMatch(c, comp)) {
          out.push(c);
          if (!all) return;
        }
        walk(c);
        if (!all && out.length) return;
      }
    })(root);
    return out;
  }

  // ── bootstrap 装载：JSON deep 树（__zw_parse_html_document_deep 产物）→ JHD 树 ──
  // 条目形态（host deep_entry_json）：
  //   元素 {"k":"E","tag":local,"attrs":[...],"children":[...]}
  //   文本 {"k":"T","v":str} / 注释 {"k":"C","v":str} / DOCTYPE {"k":"D",...}
  // attrs 条目：{"n":限定名,"v":值}（host deep_attr_entry_json）
  function buildFromEntry(e, parent) {
    if (e.k === 'T') {
      var t = new JhdText(e.v);
      t._link(parent);
      return t;
    }
    if (e.k === 'C') {
      var c = new JhdComment(e.v);
      c._link(parent);
      return c;
    }
    if (e.k !== 'E') return null; // P0：DOCTYPE/其余跳过
    var el = new JhdElement(e.tag);
    el._link(parent);
    var attrs = e.attrs || [];
    for (var i = 0; i < attrs.length; i++) {
      var n = String(attrs[i].n).toLowerCase();
      var v = attrs[i].v == null ? '' : String(attrs[i].v);
      el.attributes.set(n, v);
      el.attrOrder.push(n);
      if (n === 'id') { el.id = v; }
      else if (n === 'class') { el.className = v; }
    }
    var kids = e.children || [];
    for (var j = 0; j < kids.length; j++) {
      var child = buildFromEntry(kids[j], el);
      if (child) el.childNodes.push(child);
    }
    linkSiblings(el);
    return el;
  }

  function linkSiblings(el) {
    // 元素子链 + firstChild/lastChild（文本/注释已入 childNodes——此处按 childNodes 全列重建链）
    var cs = el.childNodes;
    for (var i = 0; i < cs.length; i++) {
      cs[i].previousSibling = i > 0 ? cs[i - 1] : null;
      cs[i].nextSibling = i < cs.length - 1 ? cs[i + 1] : null;
      cs[i].parentNode = el;
    }
    el.firstChild = cs.length ? cs[0] : null;
    el.lastChild = cs.length ? cs[cs.length - 1] : null;
  }

  globalThis.__jhdBootstrap = function (htmlText) {
    var deep = JSON.parse(__zw_parse_html_document_deep(htmlText, '1'));
    var doc = new JhdDocument();
    doc.ownerDocument = doc;
    __idIndex = doc.idIndex;
    __doc = doc;
    for (var i = 0; i < deep.length; i++) {
      var e = deep[i];
      if (e.k !== 'E') continue;
      var el = buildFromEntry(e, doc);
      if (!el) continue;
      doc.childNodes.push(el);
      if (el.localName === 'html') {
        doc.documentElement = el;
        for (var j = 0; j < el.childNodes.length; j++) {
          var c = el.childNodes[j];
          if (c.localName === 'head') doc.head = c;
          if (c.localName === 'body') doc.body = c;
        }
      }
    }
    reselSubtree(doc);
    reindexId(doc);
    globalThis.document = doc;
    return doc;
  };

  // P0 测试/诊断面
  globalThis.__jhdDoc = function () { return __doc; };
  // 测试/迁移面：类构造器暴露（bench/钉测直接建树；不进页面 API 面）
  globalThis.__jhdExpose = { JhdNode: JhdNode, JhdText: JhdText, JhdComment: JhdComment, JhdElement: JhdElement, JhdDocument: JhdDocument, deriveSel: deriveSel };

  // 影子装载入口（RFC §5.5 迁移期并存形态）：host 快照 → JHD 树。
  // 每次快照换代由 renderer 调用（apply_dom_snapshot_arm），页面仍用 shim document。
  globalThis.__jhdBootstrapFromHost = function () {
    if (typeof __zw_jhd_snapshot_html !== 'function') return null;
    return __jhdBootstrap(__zw_jhd_snapshot_html());
  };
})();
