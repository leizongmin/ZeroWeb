// JHD 内核 P1（js-heap-dom-rfc.md §5.1/§5.3/§5.5）：类层次 + bootstrap 装载 +
// D1 树写（双树物化协议）+ D2 attributes + D3 本地查询。
// 字段序即 hidden class 链——构造时全量初始化、运行期只写不增不删（RFC §5.1）。
// 写路径：同步入 DomMutation 队列（复用既有 __zw_* wire 回调，renderer drain
// apply 消费面不变）。身份键 __zwSel/__zwHandle：双世界桥（未迁移 legacy 域经
// wire 通道寻址）。
(function () {
  'use strict';

  var __idIndex = null; // JhdDocument 挂载后指向其 idIndex（便捷闭包）
  var __doc = null;

  function deriveSel(node) {
    // unique selector（P1 简化形）：#id 优先；否则 parentSel>tag:nth-child(k)。
    // 语义对齐 host unique_selector_for_node（drain apply 的 find_by_selector 消费面）。
    if (node.nodeType === 9) return '';
    if (node.id) return '#' + node.id;
    var p = node.parentNode;
    if (!p || p.nodeType === 9) return node.localName;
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
    // document(9) 同样递归 childNodes（9 直返会使全树索引空——P0 修）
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
      this.__zwAttrDirty = null; // Set<string>——未挂树期 deferred 属性名（appendChild 补记账）
    }
    hasChildNodes() { return this.childNodes.length > 0; }
    get children() {
      // 元素子集（P1：快照数组；live collection 语义挂 D3/D9 域）
      var out = [];
      var cs = this.childNodes;
      for (var i = 0; i < cs.length; i++) if (cs[i].nodeType === 1) out.push(cs[i]);
      return out;
    }
    get firstElementChild() {
      var cs = this.childNodes;
      for (var i = 0; i < cs.length; i++) if (cs[i].nodeType === 1) return cs[i];
      return null;
    }
    get lastElementChild() {
      var cs = this.childNodes;
      for (var i = cs.length - 1; i >= 0; i--) if (cs[i].nodeType === 1) return cs[i];
      return null;
    }
    _link(parent) {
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
      this.innerHTMLCache = null;
      this.styleMap = null;             // style 声明 Map 缓存（parseStyleDecls 产物）
      this.styleFace = null;            // style Proxy face 实例（spec 身份缓存）
      this.classListObj = null;    // classList 身份缓存（spec el.classList === el.classList）
      // textContent 为 prototype accessor（D1）——实例不持字段
    }
    getAttribute(name) {
      // OPTIMIZATION：热路径先精确查（页面属性读绝大多数已是小写字面量）——
      // 跳过 toLowerCase 的每调用字符串分配；miss 再 ASCII 折曲。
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
      var oldVal = this.attributes.has(n) ? this.attributes.get(n) : null; // 变更前抓取（miss=null，spec oldValue））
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
      // 写路径：挂树 → 既有 wire 回调直入队列；未挂树 → deferred（appendChild
      // 补记账，drain 序 CreateElement→AppendChild→SetAttr 保证 host 侧先挂后设）。
      var attached = false;
      for (var anc = this; anc; anc = anc.parentNode) if (anc.nodeType === 9) { attached = true; break; }
      if (attached && typeof __zw_set_attr === 'function') {
        __zw_set_attr(deriveSel(this), n, v);
      } else {
        if (!this.__zwAttrDirty) this.__zwAttrDirty = new Set();
        this.__zwAttrDirty.add(n);
      }
      if (typeof __zwMoNotify === 'function') __zwMoNotify('attributes', this, { name: n, oldValue: oldVal });
      if (__zwCeIsCustom && __zwCeIsCustom(this)) {
        var oa = __zwCeObserved(this.constructor);
        if (oa && oa.indexOf(n) >= 0 && this.attributeChangedCallback) {
          try { this.attributeChangedCallback(n, oldVal, v); } catch (_eAc) { /* 页面回调异常不中断 */ }
        }
      }
    }
    removeAttribute(name) {
      var n = String(name).toLowerCase();
      this.attributes.delete(n);
      var oi = this.attrOrder.indexOf(n);
      if (oi >= 0) this.attrOrder.splice(oi, 1);
      if (typeof __zw_remove_attr === 'function') __zw_remove_attr(deriveSel(this), n);
      if (typeof __zwMoNotify === 'function') __zwMoNotify('attributes', this, { name: n, oldValue: null });
    }
    // D3 子树查询（本地走查；spec descendants-only 不含自身）
    querySelector(sel) {
      var a = __jhdQueryAll(this, String(sel), false);
      return a && a.length ? a[0] : null;
    }
    querySelectorAll(sel) {
      var a = __jhdQueryAll(this, String(sel), true);
      return a === null ? [] : a;
    }
    // D1 树写（spec dom-node-pre-insert 语义；范围分支见注释）
    appendChild(child) {
      if (child === this) throw new Error('HierarchyRequestError: node is self');
      var p = child.parentNode;
      if (p) p.removeChild(child);
      child._link(this);
      this.childNodes.push(child);
      linkSiblings(this);
      reselSubtree(child);
      reindexId(child);
      _zwInvalidateHtml(this);
      // 记账（host 侧同构）：child 为 handle 世界（createElement 产物）才可跨树；
      // bootstrap 节点移动挂 D4/D9（host Remove+Append 语义需整子树重建协议）。
      if (child.__zwHandle) {
        if (this.__zwHandle && typeof __zw_append_child_handle === 'function') {
          __zw_append_child_handle(this.__zwHandle, child.__zwHandle);
        } else if (typeof __zw_append_child === 'function') {
          __zw_append_child(deriveSel(this), child.__zwHandle);
        }
        // deferred attrs 补记账（挂树后 sel 有效；drain 序 AppendChild→SetAttr）
        if (child.__zwAttrDirty && child.__zwAttrDirty.size && typeof __zw_set_attr === 'function') {
          var csel = deriveSel(child);
          child.__zwAttrDirty.forEach(function (n) {
            __zw_set_attr(csel, n, child.getAttribute(n));
          });
          child.__zwAttrDirty = null;
        }
      }
      if (__zwCeIsCustom && __zwCeIsCustom(child) && child.connectedCallback) __zwCeLifecycle(child, 'connectedCallback');
      if (typeof __zwMoNotify === 'function') __zwMoNotify('childList', child, { parent: this, added: [child] });
      return child;
    }
    removeChild(child) {
      var i = this.childNodes.indexOf(child);
      if (i < 0) throw new Error('NotFoundError: child not found');
      var sel = deriveSel(child); // sel 先取（摘链后位置无效）
      this.childNodes.splice(i, 1);
      linkSiblings(this);
      _zwInvalidateHtml(this);
      if (typeof __zw_remove === 'function') __zw_remove(sel);
      if (__zwCeIsCustom && __zwCeIsCustom(child) && child.disconnectedCallback) __zwCeLifecycle(child, 'disconnectedCallback');
      if (typeof __zwMoNotify === 'function') __zwMoNotify('childList', child, { parent: this, removed: [child] });
      return child;
    }
    get textContent() {
      // 纯文本子拼接（元素子树序列化挂 D4）
      var out = '';
      var cs = this.childNodes;
      for (var i = 0; i < cs.length; i++) if (cs[i].nodeType === 3) out += cs[i].data;
      return out;
    }
    set textContent(v) {
      var t = v == null ? '' : String(v);
      if (typeof __zw_set_text === 'function') __zw_set_text(deriveSel(this), t);
      this.childNodes.length = 0;
      this.firstChild = null;
      this.lastChild = null;
      if (t !== '') {
        var txt = new JhdText(t);
        txt._link(this);
        this.childNodes.push(txt);
      }
      _zwInvalidateHtml(this);
      if (typeof __zwMoNotify === 'function') {
        if (this.nodeType === 3) __zwMoNotify('characterData', this, { oldValue: null });
        else __zwMoNotify('childList', this, { parent: this });
      }
    }
    // D4 text/HTML（innerHTML 双 parse 物化：host SetInnerHtml drain parse 与
    // JHD `__zw_jhd_parse_fragment` 同源同引擎 → 两侧子树同构）
    get innerHTML() {
      if (this.innerHTMLCache !== null) return this.innerHTMLCache;
      var out = '';
      var cs = this.childNodes;
      for (var i = 0; i < cs.length; i++) out += __jhdSerialize(cs[i]);
      this.innerHTMLCache = out;
      return out;
    }
    set innerHTML(v) {
      var html = v == null ? '' : String(v);
      // 记账（host SetInnerHtml drain 自 parse 建同构子树）
      if (typeof __zw_set_inner_html === 'function') __zw_set_inner_html(deriveSel(this), html);
      // JHD 侧物化：host fragment deep parse → JSON deep → JHD 子树
      this.childNodes.length = 0;
      this.firstChild = null;
      this.lastChild = null;
      this.innerHTMLCache = html;
      if (html !== '' && typeof __zw_jhd_parse_fragment === 'function') {
        var deep = JSON.parse(__zw_jhd_parse_fragment(html, this.localName));
        for (var i = 0; i < deep.length; i++) {
          var c = buildFromEntry(deep[i], this);
          if (c) this.childNodes.push(c);
        }
        linkSiblings(this);
        reselSubtree(this);
        reindexId(this);
      }
    }
  }

  function __jhdSerialize(node) {
    // P2 序列化（元素/文本/注释；DOCTYPE/PI 挂 D8 域）
    if (node.nodeType === 3) {
      // spec：文本序列化转义 & < >（textContent 数据面 → markup 面）
      return node.data.replace(/&/g, '&amp;').replace(/</g, '&lt;').replace(/>/g, '&gt;');
    }
    if (node.nodeType === 8) return '<!--' + node.data + '-->';
    if (node.nodeType !== 1) return '';
    var out = '<' + node.localName;
    var order = node.attrOrder;
    for (var i = 0; i < order.length; i++) {
      var n = order[i];
      var v = node.attributes.get(n);
      out += ' ' + n + '="' + String(v == null ? '' : v).replace(/&/g, '&amp;').replace(/"/g, '&quot;') + '"';
    }
    out += '>';
    var cs = node.childNodes;
    for (var j = 0; j < cs.length; j++) out += __jhdSerialize(cs[j]);
    out += '</' + node.localName + '>';
    return out;
  }

  class JhdDocument extends JhdNode {
    constructor() {
      super(9, '#document');
      this.documentElement = null;
      this.body = null;
      this.head = null;
      this.idIndex = new Map();   // id -> JhdElement（getElementById O(1)；mutation 维护）
    }
    getElementById(id) {
      return this.idIndex.get(String(id)) || null;
    }
    createElement(tag) {
      var name = String(tag).toLowerCase();
      var ctor = __zwCeLookup(name);
      var el;
      if (ctor) {
        // CE upgrade（D7）：Reflect.construct(ctor, [], JhdElement)——页面 ctor 的
        // super()（spec 要求必调）落 JhdElement 基座（无参 → 缺省 tag），实例
        // prototype 链 = ctor.prototype（instanceof HTMLElement/X 语义 ✓）；随后
        // 重赋 tag 三字段（值赋不换 shape——hidden class 纪律保持）。
        el = Reflect.construct(ctor, []);
        el.nodeName = name.toUpperCase();
        el.tagName = name.toUpperCase();
        el.localName = name;
      } else {
        el = new JhdElement(name);
      }
      // D1 双树物化：host CreateElement 同步记账（队列 FIFO 保序，drain apply 按
      // handle 建同构节点）——handle 存 __zwHandle（AppendChildByHandle 寻址依赖）。
      if (typeof __zw_create_element === 'function') {
        el.__zwHandle = __zw_create_element(el.localName);
      }
      return el;
    }
    createTextNode(text) {
      return new JhdText(text);
    }
    querySelector(sel) {
      var a = __jhdQueryAll(this, String(sel), false);
      return a.length ? a[0] : null;
    }
    querySelectorAll(sel) {
      return __jhdQueryAll(this, String(sel), true);
    }
  }

  // ── D7 MutationObserver 基础面（childList/attributes/characterData 记录 +
  // subtree/attributeOldValue 过滤 + 微任务 flush/takeRecords/disconnect）──
  // CE（customElements registry + 升级链）挂 D7 后期（本轮 MO 先行——bilibili
  // 框架懒加载/布局观察的常用面）。flush 生产接线（事件循环泵）挂 P3 后期，
  // 当前经 __zwMoFlushNow 手动 flush（钉测/影子对照面）。
  var __zwMoRegistry = []; // {callback, target, options, records:[]}

  function __zwMoCovering(observer, node) {
    // 订阅范围：target === node 或 subtree 且 node 在 target 子树内
    if (observer.target === node) return true;
    if (!observer.options.subtree) return false;
    for (var anc = node.parentNode; anc; anc = anc.parentNode) {
      if (anc === observer.target) return true;
    }
    return false;
  }

  function __zwMoNotify(kind, node, detail) {
    // kind: 'childList' | 'attributes' | 'characterData'
    if (!__zwMoRegistry.length) return;
    for (var i = 0; i < __zwMoRegistry.length; i++) {
      var ob = __zwMoRegistry[i];
      var opt = ob.options;
      if (!__zwMoCovering(ob, node)) continue;
      var rec = null;
      if (kind === 'childList' && opt.childList) {
        rec = { type: 'childList', target: detail.parent, addedNodes: detail.added || [], removedNodes: detail.removed || [] };
      } else if (kind === 'attributes' && opt.attributes) {
        rec = {
          type: 'attributes',
          target: node,
          attributeName: detail.name,
          oldValue: opt.attributeOldValue && detail.oldValue !== undefined ? detail.oldValue : null,
        };
      } else if (kind === 'characterData' && opt.characterData) {
        rec = { type: 'characterData', target: node, oldValue: opt.characterDataOldValue && detail.oldValue !== undefined ? detail.oldValue : null };
      }
      if (rec) {
        ob.records.push(rec);
        __zwMoScheduleFlush();
      }
    }
  }

  var __zwMoFlushQueued = false;
  function __zwMoScheduleFlush() {
    // 生产 flush 挂事件循环泵（P3 后期）；当前微任务可用的环境走 Promise 队列
    if (__zwMoFlushQueued) return;
    __zwMoFlushQueued = true;
    if (typeof Promise === 'function') {
      Promise.resolve().then(function () { __zwMoFlushQueued = false; __zwMoFlushNow(); });
    } else {
      __zwMoFlushQueued = false;
    }
  }

  globalThis.__zwMoFlushNow = function () {
    for (var i = 0; i < __zwMoRegistry.length; i++) {
      var ob = __zwMoRegistry[i];
      if (!ob.records.length) continue;
      var batch = ob.records;
      ob.records = [];
      try { ob.callback(batch, ob); } catch (_eMo) { /* observer 异常不中断其余（spec 语义近似） */ }
    }
  };

  class JhdMutationObserver {
    constructor(callback) {
      this.callback = callback;
      this.__zwReg = null;
    }
    observe(target, options) {
      // 同 observer 重复 observe 同 target：spec 为替换 options + 保留 records
      if (this.__zwReg) {
        this.__zwReg.options = options || {};
        return;
      }
      var reg = { callback: this.callback, target: target, options: options || {}, records: [], observer: this };
      this.__zwReg = reg;
      __zwMoRegistry.push(reg);
    }
    disconnect() {
      var i = __zwMoRegistry.indexOf(this.__zwReg);
      if (i >= 0) __zwMoRegistry.splice(i, 1);
      this.__zwReg = null;
    }
    takeRecords() {
      if (!this.__zwReg) return [];
      var batch = this.__zwReg.records;
      this.__zwReg.records = [];
      return batch;
    }
  }

  // ── D6 style-classList（CSSOM face + DOMTokenList）──
  // style 写统一走 setAttribute('style', 串)（D2 记账通道复用——单通道零双记账，
  // host SetStyle 粒度记账由 drain 语义等价覆盖）。classList 写走 setAttribute
  // ('class', joined)（className 反射 + idIndex 同步全复用）。
  function parseStyleDecls(str) {
    var m = new Map();
    var parts = String(str).split(';');
    for (var i = 0; i < parts.length; i++) {
      var seg = parts[i];
      var ci = seg.indexOf(':');
      if (ci > 0) {
        var name = seg.slice(0, ci).trim().toLowerCase();
        var val = seg.slice(ci + 1).trim();
        if (name && val) m.set(name, val);
      }
    }
    return m;
  }

  function serializeStyleDecls(m) {
    var out = '';
    m.forEach(function (v, k) {
      if (v !== '') out += k + ': ' + v + '; ';
    });
    return out;
  }

  function styleDeclsOf(el) {
    if (!el.styleMap) el.styleMap = parseStyleDecls(el.getAttribute('style') || '');
    return el.styleMap;
  }

  function camelToKebab(name) {
    // cssFloat/cssFloat→float 特例（RFC D6 语义面：vendor prefix 挂账）
    if (name === 'cssFloat' || name === 'styleFloat') return 'float';
    return String(name).replace(/[A-Z]/g, function (c) { return '-' + c.toLowerCase(); });
  }

  function buildStyleFace(el) {
    // 局部 Proxy（RFC R1：少数对象局部 Proxy——style face 理想候选；身份缓存
    // 在 el.styleMap 实例字段，spec el.style === el.style）
    var face = {
      getPropertyValue: function (name) {
        return styleDeclsOf(el).get(String(name).toLowerCase()) || '';
      },
      setProperty: function (name, value) {
        var m = styleDeclsOf(el);
        var n = String(name).toLowerCase();
        var v = value == null ? '' : String(value);
        if (v === '') m.delete(n); else m.set(n, v);
        el.styleMap = m;
        el.setAttribute('style', serializeStyleDecls(m));
      },
      removeProperty: function (name) {
        var m = styleDeclsOf(el);
        var n = String(name).toLowerCase();
        var old = m.get(n) || '';
        m.delete(n);
        el.setAttribute('style', serializeStyleDecls(m));
        return old;
      },
      item: function (i) {
        var keys = [...styleDeclsOf(el).keys()];
        return keys[i] || '';
      },
      get length() {
        return styleDeclsOf(el).size;
      },
      get cssText() {
        return serializeStyleDecls(styleDeclsOf(el));
      },
      set cssText(v) {
        el.setAttribute('style', v == null ? '' : String(v));
      },
    };
    return new Proxy(face, {
      get: function (t, prop) {
        if (prop in t) return t[prop];
        var n = String(prop);
        if (n === 'cssFloat' || n === 'styleFloat') n = 'float';
        // camelCase 直读 face 方法名之外的属性名 → kebab 查询
        var kebab = n.replace(/[A-Z]/g, function (c) { return '-' + c.toLowerCase(); });
        return styleDeclsOf(el).get(kebab) || '';
      },
      set: function (t, prop, value) {
        var n = String(prop);
        if (n === 'cssFloat' || n === 'styleFloat') n = 'float';
        var kebab = n.replace(/[A-Z]/g, function (c) { return '-' + c.toLowerCase(); });
        var m = styleDeclsOf(el);
        var v = value == null ? '' : String(value);
        if (v === '') m.delete(kebab); else m.set(kebab, v);
        el.setAttribute('style', serializeStyleDecls(m));
        return true;
      },
    });
  }

  function classTokensOf(el) {
    var c = el.className || '';
    return c.trim() ? c.trim().split(/\s+/) : [];
  }

  function buildClassList(el) {
    var tokens = classTokensOf(el);
    var obj = {
      contains: function (t) { return classTokensOf(el).indexOf(String(t)) >= 0; },
      item: function (i) { var t = classTokensOf(el); return t[i] || null; },
      add: function () {
        var t = classTokensOf(el);
        for (var i = 0; i < arguments.length; i++) {
          var tok = String(arguments[i]);
          if (tok === '') throw new Error('SyntaxError: empty token');
          if (t.indexOf(tok) < 0) t.push(tok);
        }
        el.setAttribute('class', t.join(' '));
      },
      remove: function () {
        var t = classTokensOf(el);
        for (var i = 0; i < arguments.length; i++) {
          var tok = String(arguments[i]);
          var idx = t.indexOf(tok);
          while (idx >= 0) { t.splice(idx, 1); idx = t.indexOf(tok); }
        }
        el.setAttribute('class', t.join(' '));
      },
      toggle: function (t, force) {
        var toks = classTokensOf(el);
        var name = String(t);
        var has = toks.indexOf(name) >= 0;
        var want = force === undefined ? !has : Boolean(force);
        if (want && !has) toks.push(name);
        else if (!want && has) { var idx = toks.indexOf(name); while (idx >= 0) { toks.splice(idx, 1); idx = toks.indexOf(name); } }
        el.setAttribute('class', toks.join(' '));
        return want;
      },
      replace: function (oldT, newT) {
        var toks = classTokensOf(el);
        var idx = toks.indexOf(String(oldT));
        if (idx < 0) return false;
        toks[idx] = String(newT);
        el.setAttribute('class', toks.join(' '));
        return true;
      },
      toString: function () { return el.className || ''; },
      // live 语义：length/item/value 每次 classTokensOf 派生
    };
    Object.defineProperty(obj, 'length', { get: function () { return classTokensOf(el).length; } });
    Object.defineProperty(obj, 'value', { get: function () { return el.className || ''; }, set: function (v) { el.setAttribute('class', v == null ? '' : String(v)); } });
    return obj;
  }

  // Element face getters（身份缓存——spec el.style === el.style / el.classList === el.classList）
  Object.defineProperty(JhdElement.prototype, 'style', {
    get: function () {
      if (!this.styleFace) this.styleFace = buildStyleFace(this);
      return this.styleFace;
    },
    configurable: true,
  });
  Object.defineProperty(JhdElement.prototype, 'classList', {
    get: function () {
      if (!this.classListObj) this.classListObj = buildClassList(this);
      return this.classListObj;
    },
    configurable: true,
  });

  // ── D5 events（Event 基类 + EventTarget 三方法；合成事件手动派发全链）──
  // UI 事件子类（MouseEvent/KeyboardEvent 等）与真实输入源挂 D5 后期（本轮：
  // Event 基类语义面 + dispatchEvent 捕获/冒泡两相——spec dom-event-dispatch 核心序）。
  class JhdEvent {
    constructor(type, opts) {
      var o = opts || {};
      this.type = String(type);
      this.bubbles = o.bubbles === true;
      this.cancelable = o.cancelable === true;
      this.composed = o.composed === true;
      this.target = null;
      this.currentTarget = null;
      this.eventPhase = 0; // 0 none / 1 CAPTURE / 2 AT_TARGET / 3 BUBBLE
      this.defaultPrevented = false;
      this.isTrusted = false;
      this.timeStamp = Date.now();
      this.__zwStopProp = false;
      this.__zwStopImm = false;
    }
    preventDefault() {
      if (this.cancelable) this.defaultPrevented = true;
    }
    stopPropagation() { this.__zwStopProp = true; }
    stopImmediatePropagation() { this.__zwStopProp = true; this.__zwStopImm = true; }
  }

  function __zwListenersOf(node) {
    if (!node.__zwListeners) node.__zwListeners = new Map();
    return node.__zwListeners;
  }

  function __zwAddEventListener(type, fn, opts) {
    var t = String(type);
    var o = typeof opts === 'boolean' ? { capture: opts } : (opts || {});
    var capture = o.capture === true;
    var list = __zwListenersOf(this).get(t) || [];
    // 去重（spec event-target-addEventListener：同 type/fn/capture 重复注册幂等）
    for (var i = 0; i < list.length; i++) {
      if (list[i].fn === fn && list[i].capture === capture) return;
    }
    list.push({ fn: fn, capture: capture, once: o.once === true, passive: o.passive === true, removed: false });
    __zwListenersOf(this).set(t, list);
  }

  function __zwRemoveEventListener(type, fn, opts) {
    var t = String(type);
    var o = typeof opts === 'boolean' ? { capture: opts } : (opts || {});
    var capture = o.capture === true;
    var list = __zwListenersOf(this).get(t);
    if (!list) return;
    for (var i = 0; i < list.length; i++) {
      if (list[i].fn === fn && list[i].capture === capture) {
        list.splice(i, 1);
        if (!list.length) __zwListenersOf(this).delete(t);
        return;
      }
    }
  }

  function __zwDispatchEvent(ev) {
    var node = this;
    ev.target = node;
    // 祖先链（target 自身不含——capture 相倒序、bubble 相正序）
    var chain = [];
    for (var anc = node.parentNode; anc; anc = anc.parentNode) chain.push(anc);
    var invoke = function (n, phase, captureOnly) {
      var list = n.__zwListeners && n.__zwListeners.get(ev.type);
      if (!list || !list.length) return;
      var isTarget = n === node;
      // target 阶段：capture/非 capture 均按注册序（spec dispatch 两相在 target 合并）
      var run = list.filter(function (l) { return isTarget || l.capture === captureOnly; });
      ev.eventPhase = isTarget ? 2 : (captureOnly ? 1 : 3);
      for (var i = 0; i < run.length; i++) {
        if (ev.__zwStopImm) return;
        var l = run[i];
        if (l.removed) continue;
        if (l.once) __zwRemoveEventListener.call(n, ev.type, l.fn, l.capture);
        ev.currentTarget = n;
        try { l.fn.call(n, ev); } catch (_eL) { /* listener 异常不中断派发（spec：报告后继续）——错误面挂 D5 后期 */ }
        if (ev.__zwStopProp && !isTarget) { /* 剪枝由外层循环判 */ }
      }
    };
    // capture 相：root → parent（倒序 chain）
    for (var ci = chain.length - 1; ci >= 0; ci--) {
      if (ev.__zwStopProp) break;
      invoke(chain[ci], 1, true);
    }
    // target 相（capture 与非 capture 合并按注册序——重排序：同节点两列表序保持）
    if (!ev.__zwStopProp) {
      invoke(node, 2, false);
      ev.currentTarget = node;
    }
    // bubble 相：parent → root（仅非 capture；bubbles 才冒泡）
    if (ev.bubbles && !ev.__zwStopProp) {
      for (var bi = 0; bi < chain.length; bi++) {
        if (ev.__zwStopProp) break;
        invoke(chain[bi], 3, false);
      }
    }
    ev.currentTarget = null;
    ev.eventPhase = 0;
    return !ev.defaultPrevented;
  }

  // EventTarget 面挂 JhdNode prototype（全部 JHD 节点可注册/派发）
  JhdNode.prototype.addEventListener = __zwAddEventListener;
  JhdNode.prototype.removeEventListener = __zwRemoveEventListener;
  JhdNode.prototype.dispatchEvent = __zwDispatchEvent;

  // ── D3 compound 解析 + 匹配（P1 形态；组合器/伪类返 null = caller 回落挂账）──
  function __jhdParseCompound(sel) {
    // P1 形态边界：含空白（组合器）或伪类记号的 sel 返 null——caller 回落 legacy
    // 通道挂账（complex/伪类域与 legacy _queryTreeByCompound 同范围边界）。
    if (/\s|:/.test(sel)) return null;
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
        else return null;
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
    if (!comp) return null;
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
    if (e.k !== 'E') return null; // P1：DOCTYPE/其余跳过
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

  function _zwInvalidateHtml(node) {
    // 子树写 → 本节点及祖先链 innerHTMLCache 失效（序列化面一致性）
    for (var n = node; n; n = n.parentNode) n.innerHTMLCache = null;
  }

  function linkSiblings(el) {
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

  // P1 测试/诊断面 + 类暴露（bench/钉测直接建树）
  globalThis.__jhdDoc = function () { return __doc; };
  // ── D8 Range（P2 范围：元素级边界 + whole-node 文本；文本内 offset 挂账）──
  class JhdDocumentFragment extends JhdNode {
    constructor() {
      super(11, '#document-fragment');
    }
  }

  class JhdRange {
    constructor(doc) {
      this.ownerDocument = doc;
      this.startContainer = doc;
      this.startOffset = 0;
      this.endContainer = doc;
      this.endOffset = 0;
      this.collapsed = true;
    }
    _set(sc, so, ec, eo) {
      this.startContainer = sc; this.startOffset = so;
      this.endContainer = ec; this.endOffset = eo;
      this.collapsed = sc === ec && so === eo;
    }
    selectNodeContents(n) {
      this._set(n, 0, n, n.childNodes.length);
    }
    selectNode(n) {
      var p = n.parentNode;
      if (!p) throw new Error('InvalidNodeTypeError');
      var idx = p.childNodes.indexOf(n);
      this._set(p, idx, p, idx + 1);
    }
    collapse(toStart) {
      this._set(this.startContainer, this.startOffset, this.startContainer, this.startOffset);
    }
    get commonAncestorContainer() {
      if (this.startContainer === this.endContainer ||
          (this.startContainer.contains && this.startContainer.contains(this.endContainer))) return this.startContainer;
      for (var a = this.endContainer; a; a = a.parentNode) {
        if (this.startContainer.contains && this.startContainer.contains(a)) return a;
      }
      return this.startContainer.ownerDocument || this.startContainer;
    }
    // 区间内 whole-node 集合（P2：start/end 同父或边界在节点边缘；跨层挂账）。
    // 返回 {nodes: [...被完全覆盖的子], partial: null}——partial（文本内截断）挂账。
    _coveredNodes() {
      var sc = this.startContainer, ec = this.endContainer;
      if (sc !== ec) return null; // 跨层：挂账（caller 抛/回落）
      var cs = sc.childNodes;
      var from = this.startOffset, to = this.endOffset;
      var nodes = [];
      for (var i = from; i < to && i < cs.length; i++) nodes.push(cs[i]);
      return { nodes: nodes, parent: sc };
    }
    deleteContents() {
      var cov = this._coveredNodes();
      if (!cov) throw new Error('NotSupportedError: cross-level range（挂账）');
      var cs = cov.parent.childNodes;
      for (var i = cov.nodes.length - 1; i >= 0; i--) {
        var n = cov.nodes[i];
        var idx = cs.indexOf(n);
        if (idx >= 0) cs.splice(idx, 1);
        if (typeof __zw_remove === 'function') {
          var sel = (n.nodeType === 1 && n.id) ? '#' + n.id : deriveSel(n);
          __zw_remove(sel);
        }
        if (typeof __zwMoNotify === 'function') __zwMoNotify('childList', n, { parent: cov.parent, removed: [n] });
      }
      linkSiblings(cov.parent);
      _zwInvalidateHtml(cov.parent);
      this.collapse(true);
    }
    extractContents() {
      var cov = this._coveredNodes();
      if (!cov) throw new Error('NotSupportedError: cross-level range（挂账）');
      var frag = new JhdDocumentFragment();
      frag.ownerDocument = this.ownerDocument;
      var cs = cov.parent.childNodes;
      for (var i = 0; i < cov.nodes.length; i++) {
        var n = cov.nodes[i];
        var idx = cs.indexOf(n);
        if (idx >= 0) cs.splice(idx, 1);
        frag.childNodes.push(n);
        n._link(frag);
        if (typeof __zw_remove === 'function') {
          var sel = (n.nodeType === 1 && n.id) ? '#' + n.id : deriveSel(n);
          __zw_remove(sel);
        }
        if (typeof __zwMoNotify === 'function') __zwMoNotify('childList', n, { parent: cov.parent, removed: [n] });
      }
      linkSiblings(frag);
      linkSiblings(cov.parent);
      _zwInvalidateHtml(cov.parent);
      this.collapse(true);
      return frag;
    }
    cloneContents() {
      var cov = this._coveredNodes();
      if (!cov) throw new Error('NotSupportedError: cross-level range（挂账）');
      var frag = new JhdDocumentFragment();
      frag.ownerDocument = this.ownerDocument;
      for (var i = 0; i < cov.nodes.length; i++) {
        frag.childNodes.push(__jhdCloneNode(cov.nodes[i], true));
      }
      linkSiblings(frag);
      return frag;
    }
    insertNode(node) {
      if (node.nodeType === 9 || node.nodeType === 11 && node === undefined) { /* noop guard */ }
      var sc = this.startContainer;
      sc.childNodes.splice(Math.min(this.startOffset, sc.childNodes.length), 0, node);
      node._link(sc);
      linkSiblings(sc);
      reselSubtree(node);
      reindexId(node);
      _zwInvalidateHtml(sc);
      if (node.__zwHandle && typeof __zw_append_child === 'function') {
        __zw_append_child(deriveSel(sc), node.__zwHandle);
      }
    }
  }

  function __jhdCloneNode(node, deep) {
    var copy;
    if (node.nodeType === 3) copy = new JhdText(node.data);
    else if (node.nodeType === 8) copy = new JhdComment(node.data);
    else {
      copy = new JhdElement(node.localName);
      node.attrOrder.forEach(function (n) {
        copy.attributes.set(n, node.attributes.get(n));
        copy.attrOrder.push(n);
        if (n === 'id') copy.id = node.id;
        else if (n === 'class') copy.className = node.className;
      });
    }
    copy._link(node.parentNode);
    if (deep) {
      var cs = node.childNodes;
      for (var i = 0; i < cs.length; i++) {
        var cc = __jhdCloneNode(cs[i], true);
        cc._link(copy);
        copy.childNodes.push(cc);
      }
      linkSiblings(copy);
    }
    return copy;
  }

  JhdDocument.prototype.createRange = function () {
    return new JhdRange(this);
  };
  JhdDocument.prototype.createDocumentFragment = function () {
    return new JhdDocumentFragment();
  };

  // ── D7 CE registry（customElements）+ D9 HTMLElement 接口层基座 ──
  // HTMLElement = JhdElement（页面 class X extends HTMLElement 可 extends；
  // instanceof HTMLElement 语义 ✓；具体接口 instanceof（HTMLDivElement 等）
  // 挂 D9 接口表）。observedAttributes 经 ctor 静态读。
  var __zwCeRegistry = new Map(); // name -> ctor

  function __zwCeLookup(name) {
    var c = __zwCeRegistry.get(String(name).toLowerCase());
    return c || null;
  }

  function __zwCeIsCustom(el) {
    return el.localName && __zwCeRegistry.has(el.localName);
  }

  function __zwCeObserved(ctor) {
    try {
      var oa = ctor.observedAttributes;
      return oa ? oa.map(function (x) { return String(x).toLowerCase(); }) : null;
    } catch (_eOa) { return null; }
  }

  function __zwCeLifecycle(el, method, arg) {
    // 生命周期派发：方法存在性检查（页面未实现即跳过）
    try {
      if (el[method]) el[method](arg === undefined ? undefined : arg);
    } catch (_eLc) { /* 页面回调异常不中断树操作（spec：报告后继续） */ }
  }

  globalThis.customElements = {
    define: function (name, ctor) {
      var n = String(name).toLowerCase();
      if (__zwCeRegistry.has(n)) throw new Error('NotSupportedError: name already defined');
      __zwCeRegistry.set(n, ctor);
      // 定义后升级已存在（未升级标记）的同名元素——P2 记账：当前树内扫描升级
      // 挂 D4 物化升级（ createElement 路径已覆盖主场景）
    },
    get: function (name) { return __zwCeRegistry.get(String(name).toLowerCase()) || undefined; },
    getName: function (ctor) {
      var found = null;
      __zwCeRegistry.forEach(function (c, n) { if (c === ctor && found === null) found = n; });
      return found;
    },
  };

  globalThis.HTMLElement = JhdElement;

  // 生命周期派发挂点（D1 树写方法内经 __zwCeIsCustom 检查调用——见 appendChild/
  // removeChild 补丁；setAttribute 经 observedAttributes 交集）

  globalThis.__jhdExpose = { JhdNode: JhdNode, JhdText: JhdText, JhdComment: JhdComment, JhdElement: JhdElement, JhdDocument: JhdDocument, JhdEvent: JhdEvent, JhdMutationObserver: JhdMutationObserver, JhdRange: JhdRange, JhdDocumentFragment: JhdDocumentFragment, deriveSel: deriveSel };

  // 影子装载入口（RFC §5.5 迁移期并存形态）：host 快照 → JHD 树。
  globalThis.__jhdBootstrapFromHost = function () {
    if (typeof __zw_jhd_snapshot_html !== 'function') return null;
    return __jhdBootstrap(__zw_jhd_snapshot_html());
  };
})();
