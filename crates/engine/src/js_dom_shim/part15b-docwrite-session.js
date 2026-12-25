// part15b（刀k301，wptfyi-html）：document.write 隐式写流会话臂。head 写流
// 接 k358 HtmlStreamSession 底座（html5ever Parser 跨 write 持活——开元素栈/
// RAWTEXT/foster 上下文/文本合并天然跨写，逐写批全新解析的 R5001 追加臂只接
// body 写流维持既有口径）。语义差（对旧追加臂）：
//   1. 写入 markup 与未解析静态尾在 tokenizer 级合并——产物按解析树落位，非
//      「基线重放＋beforeend 追加」；流起点扣留 body 静态内容（真实解析中写
//      脚本执行期源解析器停在脚本位，其后的静态内容未解析不入树——断言期
//      body 只见产物，001 textContent 恰 "PASS" 的根因修复；交付毕
//      __zwDocWriteSessSettle 按源序回挂＝源解析复行），产物 appendChild 流容
//      器尾插即 token 序。
//   2. 逐 op 管线复用 k358 会话协议（feed→`{"ops","pop"}`、close→EOF 弹栈＋
//      popEof 册；op 协议 E/T/C/ap/SR＋to/fid/p/f 元数据），script/template
//      整装 stash（pop 点物化＝spec 执行点），物化复用 `__zwP15Materialize`
//      导出域（part15 文件尾导出）。
//   3. 写入脚本执行面沿用 s97 face（part06 `__zwDocWriteRunFace`）——产物脚本
//      经 face 水位线/阻塞链/嵌套链记账执行（引擎 scripting=false inert 物化，
//      执行单门在 face，零双执行）。face 收集分支走 `__zwDocWriteProductRoots`
//      产物根（part06 收集处按 `__zwDwSActive` 分流）。
// 刀k325（wptfyi-html，2026-12-15）：body 写流入会话臂（049/050/051 plaintext·
// \r\n 写流族勘根三段形——旧臂 insertAdjacentHTML 走 `_zwMBuildBodyTree` 的
// `'<body>'+inner+'</body>'` 包裹全文档解析，PLAINTEXT 态吞包裹尾 `</body>` 进
// 文本；close 旧臂 `innerHTML = 缓冲` 替换 body 清掉 div#log/writer/源尾；拍间
// 探测环 PAGE_SOURCE 被序列化串覆盖后二级切片把 `<plaintext>…` 起点段重解析
// 灌回——`</plaintext></body></html>` 进文本）。body 写流与 head 写流的本质差
// =「流起点扣留界」：writer 之前的兄弟已入树（保留），writer 之后的静态尾
// （真实语义在写流后解析）建仓期摘除（withheld 同制——tailMerge 页由源尾重解
// 析产物取代，非 tailMerge 页交付毕 appendChild 回挂＝writer 后源序），streaming
// 期 body 尾＝产物流尾，产物 appendChild 即 token 序（foster/父解析位不受影响）。
// 显式 open/close 周期（PW setContent R5001 契约）仍不走会话臂——资格门在途
// 会话判先于 body 分流。
// FIXME(k301): head 写流中 head 目的地写（title/base/meta）落 body（语料 0 形）；
// 流内 foster 产物根物化序=token 序非文档序（face 槽位序随，语料 0 形）；pop
// 整装在 payload 全量处理后（spec 执行点=闭标签 token 处理点——s353 停车把
// script 闭合切在 feed 界，语料面无差）；body 脚本写加入在途 head 会话沿流尾
// 追加（真实语义=该脚本解析位，语料 0 形）。
(function () {
  // 会话状态（单文档单流——runner 逐页世界隔离，全局槽即文档槽）。
  //   sid      k358 会话注册表句柄（__zw_html_stream_* 通道）
  //   withheld 流起点扣留的 body 静态内容（交付毕 settle 按源序回挂——见序 1）
  //   liveMap  fid → 活节点（跨 feed 共享——引擎 seen/text_len 同寿命）
  //   stash   fid → {mock, root, rf, plc}（script/template 整装面）
  //   fed     已喂入缓冲位（part06 s353 visLen 停车账的会话侧镜像）
  //   done    close/drop 幕后旗（幂等防重入）
  //   popEof  close 终轮 EOF 弹栈册（词法未闭 script——永不物化＝不入执行点）
  var stGet = function () { return globalThis.__zwDwS || null; };

  var drop = function () {
    var st = stGet();
    if (st && st.sid) {
      try {
        if (typeof globalThis.__zw_html_stream_drop === 'function') {
          globalThis.__zw_html_stream_drop(st.sid);
        }
      } catch (_eSessDr) {}
    }
    globalThis.__zwDwS = null;
    globalThis.__zwDwSActive = false;
    globalThis.__zwDocWriteProductRoots = null;
  };
  globalThis.__zwDocWriteSessDrop = drop;

  // 可见边界（s353 同口径——下一阻塞外链闭合后停车；扫描器 part06 提供）。
  var visBoundary = function (st) {
    var buf = globalThis.__zwDocWriteBuffer;
    var vis = (typeof buf === 'string') ? buf.length : 0;
    try {
      if (typeof globalThis.__zwDocWriteFindBlockingClose === 'function') {
        var found = globalThis.__zwDocWriteFindBlockingClose(buf, st.fed);
        if (found >= 0 && found < vis) vis = found;
      }
    } catch (_eSessFb) {}
    if (vis < st.fed) vis = st.fed;
    return vis;
  };

  var feedPay = function (st, chunk) {
    sessBodyizeScan(st, chunk);
    try {
      if (typeof globalThis.__zw_html_stream_feed === 'function') {
        return globalThis.__zw_html_stream_feed(st.sid, chunk) || '';
      }
    } catch (_eSessFd) {}
    return '';
  };

  // stash 清仓（根记录＋子记录——rf 回指根）＋占位撤除（k324：popEof/豁免
  // 路径不留孤儿占位注释）。
  var stashDropPh = function (rec) {
    try {
      if (rec && rec.ph && rec.ph.parentNode) {
        rec.ph.parentNode.removeChild(rec.ph);
      }
    } catch (_eSessPh2) {}
  };
  var stashClear = function (st, fid) {
    var subs = [];
    for (var k in st.stash) {
      if (st.stash[k] && st.stash[k].rf === fid) subs.push(k);
    }
    delete st.stash[fid];
    for (var i = 0; i < subs.length; i++) delete st.stash[subs[i]];
  };

  // k326：head 会话根产物分容器集——spec「in head」处理集元素落真 head；
  // 其余（in-head anything-else＝body 化元素）维持 body 尾插。
  // https://html.spec.whatwg.org/multipage/parsing.html#the-in-head-insertion-mode
  var HEAD_SESS_TAGS = {
    BASE: true, BASEFONT: true, BGSOUND: true, LINK: true, META: true,
    NOFRAMES: true, NOSCRIPT: true, SCRIPT: true, STYLE: true,
    TEMPLATE: true, TITLE: true,
  };
  // k326：RAWTEXT 体集（体内容不作标记扫描——script 源码内 `<body` 字面等）。
  var SESS_RAWTEXT_TAGS = {
    SCRIPT: true, STYLE: true, TEXTAREA: true, TITLE: true, XMP: true,
    IFRAME: true, NOEMBED: true, NOFRAMES: true, NOSCRIPT: true,
  };
  // k326：head 会话 body 化转换哨——写流串内首个非 in-head 处理集 start tag
  //（spec in-head anything-else → pop head → after head → body）起真 body 相
  // 位，转换后 head 法定元素产物亦归真 body（037/018：`<body>` 写入后源尾重
  // 解析 script/comment 落 body；script_013：svg 前写流 script 归 head）。逐
  // 写累积串全量重扫（037 逐字符写流跨 chunk 拼标签；触发须完整尾界字——部分
  // 标签等待）；注释区/doctype/RAWTEXT 体/属性引号域跳过（s353 扫描器同款卫
  // 生规则）。FIXME(spec-gap)：属性值内 `<body` 字面、`</head>` 后仅文本续接、
  // plaintext 未闭等病态形状不作 token 级识别（语料 0 形）。
  // https://html.spec.whatwg.org/multipage/parsing.html#the-in-head-insertion-mode
  var sessBodyizeScan = function (st, chunk) {
    if (!st || !st.headSess) return;
    st.scanBuf = String(st.scanBuf || '') + String(chunk || '');
    var low = st.scanBuf.toLowerCase();
    var len = low.length;
    var i = 0;
    var guard = 0;
    while (i < len && guard++ < 8192) {
      var lt = low.indexOf('<', i);
      if (lt < 0) break;
      if (low.charAt(lt + 1) === '!') {
        if (low.slice(lt, lt + 4) === '<!--') {
          var ce = low.indexOf('-->', lt + 4);
          if (ce < 0) break;
          i = ce + 3;
        } else {
          var ge = low.indexOf('>', lt);
          if (ge < 0) break;
          i = ge + 1;
        }
        continue;
      }
      var isEnd = low.charAt(lt + 1) === '/';
      var ns = lt + (isEnd ? 2 : 1);
      var ne = ns;
      while (ne < len && /[a-z0-9]/.test(low.charAt(ne))) ne++;
      var name = low.slice(ns, ne).toUpperCase();
      var bc = ne < len ? low.charAt(ne) : '';
      var complete = bc === '>' || bc === '/' || (bc !== '' && /\s/.test(bc));
      if (!name || !complete) break;
      if (!isEnd && SESS_RAWTEXT_TAGS[name]) {
        var re = low.indexOf('</' + name.toLowerCase(), ne);
        while (re >= 0) {
          var nc = low.charAt(re + 2 + name.length);
          if (nc === '>' || nc === '/' || /\s/.test(nc)) break;
          re = low.indexOf('</' + name.toLowerCase(), re + 2 + name.length);
        }
        if (re < 0) break;
        i = re + 2 + name.length;
        continue;
      }
      if (!isEnd && !HEAD_SESS_TAGS[name]) {
        st.headSess = false;
        st.scanBuf = '';
        return;
      }
      var q = '';
      var j = ne;
      while (j < len) {
        var ch = low.charAt(j);
        if (q !== '') {
          if (ch === q) q = '';
        } else if (ch === '"' || ch === "'") {
          q = ch;
        } else if (ch === '>') {
          break;
        }
        j++;
      }
      if (j >= len) break;
      i = j + 1;
    }
  };
  // 根位落置（流容器尾插——head 写流静态尾全扣留、k325 body 写流 writer 后静
  // 态尾全扣留，两形 streaming 期 body 尾＝产物流尾，appendChild 即 token 序；
  // foster/父解析位优先）。
  var place = function (st, body, live, foster, parent) {
    try {
      if (foster) {
        var fp = foster.parentNode || null;
        if (!fp) return false;
        fp.insertBefore(live, foster);
        return true;
      }
      if (parent) { parent.appendChild(live); return true; }
      // k326：head 会话根产物分容器——fragment ctx='head' 会话树不表达
      // head→body 转换，根产物按元素类分置：in-head 法定元素归真 head
      //（script_013：写流 script 归 head，svg 起 body 化产物归 body 首子）；
      // 注释（k324 script/template stash 占位，in-head comment token 本位
      // 即 head）随分容器占位，pop 物化原位替换即落 head。
      if (st && st.headSess && live
        && (live.nodeType === 8
          || (live.nodeType === 1
            && HEAD_SESS_TAGS[String(live.tagName || '').toUpperCase()]))) {
        var hdK = null;
        try { hdK = globalThis.document.head || null; } catch (_eSessHdK) { hdK = null; }
        if (hdK) { hdK.appendChild(live); return true; }
      }
      body.appendChild(live);
      return true;
    } catch (_eSessPi) { return false; }
  };

  // k324 stash 根原位落位（pop 物化）：建仓期占位注释在树即走 insertBefore
  // 原位替换；无占位（place 失败/历史形）回落尾插。返同 place 布尔。
  var placeStash = function (st, body, live, rec, plc) {
    try {
      if (rec.ph && rec.ph.parentNode) {
        rec.ph.parentNode.insertBefore(live, rec.ph);
        rec.ph.parentNode.removeChild(rec.ph);
        rec.ph = null;
        return true;
      }
    } catch (_eSessPsPh) {}
    return place(st, body, live, plc.foster || null, plc.parent || null);
  };

  // stash 整装物化（pop 点＝闭标签观测点＝spec 执行点）：DSR 形嵌套豁免同
  // part15 flushStashesS（SR 观测面经宿主 sr 字段/SR op 下发）；popEof 册成员
  // 永不物化（词法未闭 script 停滞不入执行点——close payload pop 清单恒空，
  // 本路径经 close 终轮显式出清）。
  var mockHasDsr = function (mk) {
    try {
      var ats = mk && mk.attributes;
      if (ats && ats.length) {
        for (var i = 0; i < ats.length; i++) {
          var a = ats[i];
          var nm = a ? (a.name != null ? a.name : a.n) : null;
          if (nm != null && String(nm).toLowerCase() === 'shadowrootmode') return true;
        }
      }
    } catch (_eSessDsr) {}
    return false;
  };

  // k554（wptfyi-html）：DSR template mock → attachSrView sr 条目（op-form 深条
  // 目形——stream_session.rs doc_entry_deep 同构最小实现；_zwMBuildDeepTreeNode
  // nodes 消费面）。属性 {name}/{n} 双形读（mockHasDsr 同式）、值 {value}/{v}
  // 双形。mode 小写化后精确门（s173 预变换喂入 Open/Close 形——attachSrView 的
  // m 门为全小写比较，大写 Close 形直传会误映射 open）。
  // https://dom.spec.whatwg.org/#dom-element-attachshadow
  var _zwSessSrEntryFromMock = function (mk) {
    var am = {};
    var ats = (mk && mk.attributes) || [];
    for (var i = 0; i < ats.length; i++) {
      var a = ats[i];
      var nm = a ? (a.name != null ? a.name : a.n) : null;
      if (nm != null) am[String(nm).toLowerCase()] = String(a.value != null ? a.value : (a.v == null ? '' : a.v));
    }
    var modeRaw = String(am['shadowrootmode'] == null ? '' : am['shadowrootmode']).toLowerCase();
    if (modeRaw !== 'open' && modeRaw !== 'closed') return null;
    return {
      m: modeRaw,
      d: am['shadowrootdelegatesfocus'] != null,
      c: am['shadowrootclonable'] != null,
      s: am['shadowrootserializable'] != null,
      sa: String(am['shadowrootslotassignment'] == null ? '' : am['shadowrootslotassignment']).toLowerCase() === 'manual' ? 'manual' : 'named',
      rt: am['shadowrootreferencetarget'] != null ? am['shadowrootreferencetarget'] : null,
      asas: am['shadowrootadoptedstylesheets'] != null ? am['shadowrootadoptedstylesheets'] : null,
      r: am['shadowrootcustomelementregistry'] != null,
      nodes: _zwSessMockKidsToOp(mk)
    };
  };
  // 内容 mock → op-form 深条目数组（T/C/E 三形；无 token 序 meta——close
  // authoritative 面重挂覆盖）。元素子内嵌 DSR 平铺为普通 template（引擎 deep
  // walk 的 child entry 内联 sr 形未镜像——close SR op 覆盖补齐）。
  // FIXME: 镜像 doc_entry_deep 内联 sr 字段（嵌套 DSR 同步窗口可见性）。
  var _zwSessMockKidsToOp = function (mn) {
    var out = [];
    var kids = null;
    try { kids = (mn.childNodes && mn.childNodes.length) ? mn.childNodes : (mn._zwTplContentKids || null); } catch (_eK554Kd) { kids = null; }
    if (!kids) return out;
    for (var i = 0; i < kids.length; i++) {
      var k = kids[i];
      if (!k) continue;
      var nt = 0;
      try { nt = k.nodeType; } catch (_eK554nt) { continue; }
      if (nt === 3) {
        var tv = '';
        try { tv = String(k.data != null ? k.data : (k.textContent || '')); } catch (_eK554tv) { tv = ''; }
        out.push({ k: 'T', v: tv });
      } else if (nt === 8) {
        var cv = '';
        try { cv = String(k.data != null ? k.data : ''); } catch (_eK554cv) { cv = ''; }
        out.push({ k: 'C', v: cv });
      } else if (nt === 1) {
        var ats2 = [];
        try {
          var mas = (k.attributes && k.attributes.length) ? k.attributes : [];
          for (var ai = 0; ai < mas.length; ai++) {
            var ma = mas[ai];
            var mn2 = ma ? (ma.name != null ? ma.name : ma.n) : null;
            if (mn2 != null) ats2.push({ n: String(mn2), v: String(ma.value != null ? ma.value : (ma.v == null ? '' : ma.v)) });
          }
        } catch (_eK554at) {}
        var ln2 = '';
        try { ln2 = String(k.localName || k.tagName || 'div'); } catch (_eK554ln) { ln2 = 'div'; }
        var ent2 = { k: 'E', tag: ln2, attrs: ats2, children: _zwSessMockKidsToOp(k) };
        try {
          if (k.namespaceURI != null && k.namespaceURI !== 'http://www.w3.org/1999/xhtml') ent2.ns = String(k.namespaceURI);
        } catch (_eK554ns) {}
        out.push(ent2);
      }
    }
    return out;
  };

  var flushStash = function (st, body, roots, fid) {
    var rec = st.stash[fid] || null;
    if (!rec || rec.root !== true) return;
    if (st.popEof && st.popEof[fid]) { stashDropPh(rec); stashClear(st, fid); return; }
    var plc = rec.plc || {};
    if (mockHasDsr(rec.mock) && (plc.parent || plc.foster)) {
      // k554（wptfyi-html）：flush 时点立即挂 SR 视图——真实页
      // declarative-shadow-dom-opt-in.html MW 案 document.write 后**同步**
      // assert_dsd(host,true)（probe5 D 定谳同步窗口 template/SR 双空；close
      // SR op 在全部同步脚本之后才到，defer 语义只满足 close 后读面）。镜像
      // engine 物化门（crates/dom/src/document/shadow.rs
      // materialize_declarative_shadow_roots）：mode 合法＋宿主 valid shadow
      // host 名单（attachShadow safelist 同式——part03 :3276/part05 _attachShadow
      // 镜像形）；不过门回落既有丢弃臂（引擎树模板保持普通形，close 不补发
      // SR op，两态一致）。视图走 close SR op 同一消费面（attachSrView＋
      // transferDeclarativeSR——procOp SR 臂同款）；sr 条目由 template mock
      // 构建（_zwSessSrEntryFromMock）。close SR op 随后重挂覆盖（attachSrView
      // defineProperty 重定义＝引擎树 authoritative 内容重置，含嵌套内联 sr）。
      // https://dom.spec.whatwg.org/#valid-shadow-host-name
      var _dsrHostK = plc.foster ? (plc.foster.parentNode || plc.parent) : plc.parent;
      var _dsrEntryK = null;
      try { _dsrEntryK = _zwSessSrEntryFromMock(rec.mock); } catch (_eK554Se) { _dsrEntryK = null; }
      if (_dsrHostK && _dsrEntryK && globalThis.__zwSanBridge
          && typeof globalThis.__zwSanBridge.attachSrView === 'function') {
        var _dsrLnK = '';
        try { _dsrLnK = String(_dsrHostK.localName || _dsrHostK.nodeName || '').toLowerCase(); } catch (_eK554Ln) {}
        var _dsrOkK = !!_dsrLnK
          && (/^(article|aside|blockquote|body|div|footer|h1|h2|h3|h4|h5|h6|header|main|nav|p|section|span)$/.test(_dsrLnK)
            || (_dsrLnK.indexOf('-') >= 0 && /^[a-z][a-z0-9._-]*$/.test(_dsrLnK)));
        if (_dsrOkK) {
          try { globalThis.__zwSanBridge.attachSrView(_dsrHostK, _dsrEntryK, false); } catch (_eK554At) {}
          try {
            if (typeof globalThis.__zwSanBridge.transferDeclarativeSR === 'function') {
              globalThis.__zwSanBridge.transferDeclarativeSR(_dsrHostK, _dsrHostK);
            }
          } catch (_eK554Td) {}
        }
      }
      stashDropPh(rec);
      stashClear(st, fid);
      return;
    }
    if (st.liveMap[fid]) { stashDropPh(rec); stashClear(st, fid); return; }
    var mock = rec.mock;
    // src 读面走 mock 属性表（物化产物属性 place 接线后才可见——face 门读面同
    // 证；_zwMEl.attributes = [{name, value}] 直读免物化时序依赖）。
    var sessAttrsK = null;
    try {
      var _maK = (mock && mock.attributes) || [];
      sessAttrsK = {};
      for (var _miK = 0; _miK < _maK.length; _miK++) {
        if (_maK[_miK] && _maK[_miK].name != null) {
          sessAttrsK[String(_maK[_miK].name)] = String(_maK[_miK].value == null ? '' : _maK[_miK].value);
        }
      }
    } catch (_eSessMaK) { sessAttrsK = null; }
    stashClear(st, fid);
    var live = null;
    try {
      live = (typeof globalThis.__zwP15Materialize === 'function')
        ? globalThis.__zwP15Materialize(mock, body, false) : null;
    } catch (_eSessFs) { live = null; }
    if (!live) return;
    // already-started 章先于落位——引擎插入臂对入树 script 自动执行（k356 P2
    // ran:2 直证形；part15 flushStashS 同序先例，probe d1 双执行 ORDER=[1,1,2,3]
    // 定谳）。执行单门在 face（part06 RunFace 内联 __zwNativeEval 直评——章门
    // 只挡插入期自动执行，不挡 face 走查）。
    // https://html.spec.whatwg.org/multipage/scripting.html#prepare-the-script-element
    var tagFs = '';
    try { tagFs = String(live.tagName || '').toUpperCase(); } catch (_eSessFsTg) { tagFs = ''; }
    if (tagFs === 'SCRIPT') {
      // 刀k324（037 断言脚本游离直证）：豁免①产物为无柄 mock（k342 r3 重建豁
      // 免形——innerHTML/textContent 读面在，引擎插入 wire 全键 __zwHandle，无
      // 柄 insertBefore 静默失位＝落位不达、face 仍执行）。script 产物统一重建
      // 为引擎注册形：createElement＋属性照抄＋非空源文本照抄（k301 返修③空体
      // 形并入——空体零文本照抄即原语义，s117 后设 .src 触发链不变；非空体补
      // 文本＝落位面修复）。src 分支 BuildCopy 以重建后 live 为源（属性/文本同
      // 面等价），落位/章门/face 读面三收于此。
      // https://html.spec.whatwg.org/multipage/scripting.html#prepare-the-script-element
      try {
        if (live.__zwHandle == null && typeof globalThis.document !== 'undefined'
            && globalThis.document.createElement) {
          var rebK = globalThis.document.createElement('script');
          var _maR = (mock && mock.attributes) || [];
          for (var _miR = 0; _miR < _maR.length; _miR++) {
            var _atR = _maR[_miR];
            if (_atR && _atR.name != null) {
              try { rebK.setAttribute(String(_atR.name), String(_atR.value == null ? '' : _atR.value)); } catch (_eSessSaR) {}
            }
          }
          var _txR = '';
          try { _txR = String(live.textContent || ''); } catch (_eSessTxR) { _txR = ''; }
          if (_txR.length > 0) {
            try { rebK.textContent = _txR; } catch (_eSessTx2R) {}
          }
          live = rebK;
        }
      } catch (_eSessRebK) {}
      // 刀k301 返修（script_005-013 外链形）：src 载荷原体盖章落位后，R368 盖
      // handle 章点把章转移 run-once 表（already-started 语义）且 R387b 被 frag
      // 门短路——face 走查 PREP already-started 让位＝零取回零阻塞链（p9 双二
      // 进制定谳：base POSTW inflight=1 vs new undefined）。修形＝原体盖章落位
      //（DOM 形保真、inert），执行走 detached 副本（BuildCopy 新 handle 免
      // run-once 表）经 _zwPrepareSrcScript 发起——发起窗置 PendingSlot 哨兵
      //（s355 交付排水挂起豁免＋face 阻塞锚：face 槽位清单不含 src 载荷
      //（roots 排除），哨兵驻留期 face 于外链在飞期停车，settle cb 清锚→续
      // face→链泵下一——与 base 面 face PREP 发起同一时序形）。多外链经
      // st.srcQueue 链泵串行（spec classic in-order）；inline 载荷维持章门
      //（face 单门执行，d1 定谳）。返修②见下方 src 分支内注（副本先行序）。
      // https://html.spec.whatwg.org/multipage/scripting.html#prepare-the-script-element
      var sessSrcK = '';
      try {
        sessSrcK = String((sessAttrsK && (sessAttrsK['src']
          || sessAttrsK['href'] || sessAttrsK['xlink:href'])) || '');
      } catch (_eSessSrcK) { sessSrcK = ''; }
      if (sessSrcK.replace(/^[\t\n\x0C\r ]+|[\t\n\x0C\r ]+$/g, '') !== '') {
        // 刀k541（wptfyi-html）：写入 defer 外链改道——spec：parser-inserted
        // defer 外链解析期并行取回（prepare-the-script-element 插入时发起）、
        // the-end 相位依文档序执行（先于 DCL）。会话链泵（下方 srcQueue/pumpSrc）
        // 无 defer 分类，defer 写入按阻塞链执行抢在后续页面内联脚本前（096 got
        // 形）。改道镜像 part06 写面 s114 臂：写时建副本写时取回（全 prepare
        // 面），求值经 s110 队列哨位压到 `__zwSchedRegister('defer')` 排水相位
        //（interactive 后排水、同任务派 DCL；刀xmsp9 形——臂内注）。async 在场
        // 维持阻塞链泵既有口径；nomodule/type blocked 不改道（链泵既有门）。
        // https://html.spec.whatwg.org/multipage/scripting.html#the-end
        var _dwDefK541 = false, _dwAsyK541 = false;
        try { _dwDefK541 = sessAttrsK ? sessAttrsK['defer'] !== undefined : false; } catch (_eSessDefK) {}
        try { _dwAsyK541 = sessAttrsK ? sessAttrsK['async'] !== undefined : false; } catch (_eSessAsyK) {}
        if (_dwDefK541 && !_dwAsyK541 && typeof globalThis.__zwSchedRegister === 'function') {
          var _dwDefBlkK541 = false;
          try {
            _dwDefBlkK541 = (sessAttrsK['nomodule'] !== undefined)
              || (typeof globalThis._zwScriptTypeClassify === 'function'
                && globalThis._zwScriptTypeClassify(live) === 'blocked');
          } catch (_eSessDefBk) {}
          if (!_dwDefBlkK541) {
            // 刀xmsp9（wptfyi-network）：改道执行形（镜像 part06 写面 s114 臂同刀）
            // ——写时建 handle 域副本（属性快照，先行于 place——k301 返修②同序：
            // place 落位 R368 盖 handle 章后 BuildCopy 守卫恒假）盖 parser-inserted
            // 快照章，**写时**走 _zwPrepareSrcScript 全 prepare 面（script 车道
            // check_script 门＝strict-dynamic SPV 派发、classic/module 管线、执行窗
            // currentScript）。取回发起自写时（spec prepare-the-script-element 于
            // 插入时发起 fetch）；求值压到 defer 排水相位：副本按 s110 表登记
            // force-async=false 入 in-order FIFO，gate 调用前押永不就绪哨位 entry
            // 封队头（settle 排水头阻塞停车＝不提前求值），排水单元移哨位后
            // _zwDrainInOrderScriptQueue 放行（多写入序＝哨位序）。旧裸 fetch＋代码
            // 串队＋裸 eval 排水无 CSP 检查点且 currentScript 恒 null
            //（strict-dynamic parser-inserted 两页 defer 双测页级 Timeout 根因）。
            // FIXME(spec-gap): 解析中止面哨位滞留队列（part06 同形）。
            // https://html.spec.whatwg.org/multipage/scripting.html#the-end
            var copyK541 = null;
            try {
              copyK541 = (typeof globalThis.__zwDocWriteBuildCopy === 'function')
                ? globalThis.__zwDocWriteBuildCopy(live, sessSrcK) : null;
            } catch (_eSessBcK541) { copyK541 = null; }
            // 刀sdprop3：会话写流产物 parser-inserted 盖章（document.write 写入时
            // parser 在执行——strict-dynamic 丢弃语义阻断；章随副本经 prepare 面
            // 车道检查读快照；part06 刀sdprop2 同契约）。
            // https://html.spec.whatwg.org/multipage/dynamic-markup-insertion.html#document-write-steps
            try { if (copyK541) copyK541.__zwCspParserInserted = true; } catch (_eSessPiK541) {}
            // s110：副本登记 force-async=false（parser-inserted defer 同 s95 投递
            // 臂口径）——gate 据此入 in-order FIFO（异步直执臂不查哨位）。
            // https://html.spec.whatwg.org/multipage/scripting.html#concept-script-force-async
            try {
              if (copyK541 && copyK541.__zwHandle != null && typeof _elKey === 'function') {
                var _faKeyK541 = _elKey(copyK541.__zwSelector, copyK541.__zwHandle);
                if (_faKeyK541 != null) {
                  if (!globalThis._zwScriptForceAsync) globalThis._zwScriptForceAsync = {};
                  globalThis._zwScriptForceAsync[_faKeyK541] = false;
                }
              }
            } catch (_eSessFaK541) {}
            if (copyK541 && typeof globalThis._zwPrepareSrcScript === 'function') {
              // 哨位 entry：永不就绪——封队头使 settle 排水停车（取回先行不提前
              // 求值）；排水单元移哨位后放行（part06 s114 臂同形）。
              var _sentinelK541 = { ready: false, failed: false, code: '', url: '', el: null, cb: null };
              try {
                if (!globalThis._zwInOrderScriptQueue) globalThis._zwInOrderScriptQueue = [];
                globalThis._zwInOrderScriptQueue.push(_sentinelK541);
              } catch (_eSessSqK541) {}
              globalThis.__zwSchedRegister('defer', 0, function () {
                try {
                  var _qiK541 = globalThis._zwInOrderScriptQueue;
                  if (_qiK541) {
                    var _siK541 = _qiK541.indexOf(_sentinelK541);
                    if (_siK541 >= 0) _qiK541.splice(_siK541, 1);
                  }
                  if (typeof globalThis._zwDrainInOrderScriptQueue === 'function') {
                    globalThis._zwDrainInOrderScriptQueue();
                  }
                } catch (_eSessDr541) {}
              });
              try {
                globalThis._zwPrepareSrcScript(copyK541, function () {});
              } catch (_eSessPwK541) {}
            }
          }
          // 落位原体盖 already-started 章（同下方 src 分支面）：章先于落位——
          // 引擎插入臂对入树 script 自动执行（096 双执行定谳：无章则插入臂
          // rogue prepare 取回 ev-slot=-1 一次＋改道单元排水一次）。
          try { live.__zwFragNoExec = true; } catch (_eSessFsSt3K) {}
          if (!placeStash(st, body, live, rec, plc)) return;
          st.liveMap[fid] = live;
          return;
        }
        // 刀k301 返修②（v5 实测判读）：副本先行于 place——place 落位即 R368 盖
        // handle 章＋s118 把 FragNoExec 章同步转移 run-once 表，BuildCopy 的
        // `!_el.__zwHandle` 守卫其后恒假（v5 script_005 ORDER 仍缺 3＝原体带
        // already-started 章被 s355 门拒发起、cb 同步回帐零取回）。raw inert 产
        // 物（__zwP15Materialize 豁免①返回原体）此刻无柄——副本即 handle 域新
        // 柄免 run-once 表；place 照旧（原体 DOM 形保真 inert）。p9 双二进制
        // （base inflight=1 vs new undefined）定谳根因即本序。
        var copyK = null;
        try {
          copyK = (typeof globalThis.__zwDocWriteBuildCopy === 'function')
            ? globalThis.__zwDocWriteBuildCopy(live, sessSrcK) : null;
        } catch (_eSessBcK) { copyK = null; }
        // 刀sdprop3（wptfyi-network Step B 续）：会话写流产物 parser-inserted 盖章
        // ——document.write 写入时 parser 在执行，产物 script 元素（classic/module
        // 皆然、defer/async 变体同语义）按 spec 是 parser-inserted：strict-dynamic
        // 丢弃语义阻断（传播不救）。章随副本经 _zwPrepareSrcScript 门（classic
        // fetch 旗标段/module 臂检查块读快照；part06 显式写面同章刀sdprop2）。
        // https://html.spec.whatwg.org/multipage/dynamic-markup-insertion.html#document-write-steps
        try { if (copyK) copyK.__zwCspParserInserted = true; } catch (_eSessPiK) {}
        try { live.__zwFragNoExec = true; } catch (_eSessFsSt2) {}
        if (!placeStash(st, body, live, rec, plc)) return;
        st.liveMap[fid] = live;
        if (copyK) {
          if (!st.srcQueue) { st.srcQueue = []; st.srcBusy = false; }
          st.srcQueue.push(copyK);
          pumpSrc(st);
        }
        return;
      }
      // inline 臂章门只对非空体 script（s354 语义：无 src＋空体走空性早退不置
      // already-started——后设 .src/追加文本仍可触发，runner 单测 s117
      // script_src_set_after_docwrite_empty 判据；空体无执行点，章门无意义）。
      // k301 返修③空体真元素重建并入上方统一重建（createElement 新柄＋属性照
      // 抄；插入期空性早退零自动执行同语义）。
      // https://html.spec.whatwg.org/multipage/scripting.html#prepare-the-script-element
      var sessBodyK = '';
      try { sessBodyK = String(live.textContent || ''); } catch (_eSessBdK) { sessBodyK = ''; }
      if (sessBodyK.length > 0) {
        try { live.__zwFragNoExec = true; } catch (_eSessFsSt) {}
      }
    }
    if (!placeStash(st, body, live, rec, plc)) return;
    st.liveMap[fid] = live;
    if (!plc.foster && !plc.parent) roots.push(live);
  };

  // 外链链泵（spec classic in-order 串行——写流 src 载荷逐个发起；face 阻塞锚
  // PendingSlot=0 于在飞期驻留，settle cb 清锚→续 face→泵下一）。锚位只在他锚
  // 未驻留时置放/清撤（他锚在驻＝写1 face 自发起 src 在飞——清撤权归其 cb，防
  // 跨写互踩）。发起静默失败（门 bail 无同步出口形）以 srcBusy 帐面回滚续泵，
  // 防哨兵死锁。
  var pumpSrc = function (st) {
    if (st.srcBusy) return;
    var nx = (st.srcQueue && st.srcQueue.length) ? st.srcQueue.shift() : null;
    if (!nx) return;
    st.srcBusy = true;
    var infK0 = 0;
    try { infK0 = globalThis._zwScriptFetchInFlight || 0; } catch (_eK301i0) { infK0 = 0; }
    var mineK = false;
    if (!(globalThis.__zwDocWritePendingSlot >= 0)) {
      globalThis.__zwDocWritePendingSlot = 0;
      mineK = true;
    }
    try {
      if (typeof globalThis._zwPrepareSrcScript === 'function') {
        globalThis._zwPrepareSrcScript(nx, function () {
          st.srcBusy = false;
          if (mineK && globalThis.__zwDocWritePendingSlot === 0) globalThis.__zwDocWritePendingSlot = -1;
          // k326：先泵下一外链再续 face——队列非空时哨兵随泵重新驻留
          //（pend=0），face 排水续流见 pend≥0 让位（spec：pending
          // parsing-blocking script 在途时 parser 不越过其 start tag，其后
          // 停车段待本外链求值毕由其 cb 续放——script_011/012 多外链链内
          // 写入形：前置外链 cb 先排水会把后链外链闭合后的标记提前物化）。
          // 队列空时泵为 no-op，face 排水按既有口径立即续流（script_005-010
          // 单外链形不变）。
          // https://html.spec.whatwg.org/multipage/parsing.html#pending-parsing-blocking-script
          pumpSrc(st);
          try {
            if (typeof globalThis.__zwDocWriteRunFace === 'function') globalThis.__zwDocWriteRunFace();
          } catch (_eSessKc) {}
        });
      } else {
        st.srcBusy = false;
        if (mineK && globalThis.__zwDocWritePendingSlot === 0) globalThis.__zwDocWritePendingSlot = -1;
        return;
      }
    } catch (_eSessPs) {
      st.srcBusy = false;
    }
    // 发起静默失败守卫（cb 同步出口已自回帐时 srcBusy 已 false，跳过）。
    if (st.srcBusy) {
      var infK1 = null;
      try { infK1 = globalThis._zwScriptFetchInFlight; } catch (_eK301i1) { infK1 = null; }
      if (infK1 == null || infK1 <= infK0) {
        st.srcBusy = false;
        if (mineK && globalThis.__zwDocWritePendingSlot === 0) globalThis.__zwDocWritePendingSlot = -1;
        pumpSrc(st);
      }
    }
  };

  // 逐 op 管线（part15 procOpS 同构单副本——无消毒配置域（document.write
  // unsafe 语义），判读/redirect 链省略；foster 解位/父解析/to 序/defer 重扫/
  // 幂等防重/DSR 挂载同制）。
  var procOp = function (st, body, roots, inPay, dropF, op) {
    if (!op) return true;
    // SR op（close 终轮补发——宿主 feed 期已物化的 plain template 挂声明式根
    // 观测面；unsafe 流语义无 safe 门）。
    if (op.k === 'SR') {
      var hostS = st.liveMap[op.host] || null;
      try {
        if (hostS && op.sr && globalThis.__zwSanBridge
            && typeof globalThis.__zwSanBridge.attachSrView === 'function') {
          globalThis.__zwSanBridge.attachSrView(hostS, op.sr, false);
          if (typeof globalThis.__zwSanBridge.transferDeclarativeSR === 'function') {
            globalThis.__zwSanBridge.transferDeclarativeSR(hostS, hostS);
          }
        }
      } catch (_eSessSr) {}
      return true;
    }
    // ap 增量段（既有文本节点跨 feed 生长——stash 子记录 mock 优先）。
    if (op.k === 'T' && op.v === undefined && op.ap !== undefined) {
      var recA = st.stash[op.fid] || null;
      var tn = recA ? recA.mock : (st.liveMap[op.fid] || null);
      if (!tn || tn.nodeType !== 3) {
        if (op.fid != null) dropF[op.fid] = true;
        return true;
      }
      try {
        if (typeof tn.appendData === 'function') tn.appendData(String(op.ap));
        else tn.data = String((tn.data || '') + op.ap);
      } catch (_eSessAp) {}
      return true;
    }
    var fS = (op.f != null) ? op.f : null;
    var pS = (op.p != null) ? op.p : 0;
    var fidS = (op.fid != null) ? op.fid : null;
    // foster 解位（target 本 payload 后至＝defer 次轮；流域逃逸静默丢——
    // container.contains 判读同 part15 k358 v7 修正形）。
    var foster = null;
    if (fS != null) {
      foster = st.liveMap[fS] || null;
      if (!foster) {
        if (inPay[fS] && !dropF[fS]) return false;
        if (fidS != null) dropF[fidS] = true;
        return true;
      }
      var inBody = false;
      try { inBody = !!(body.contains && body.contains(foster)); } catch (_eSessCt) {}
      if (!inBody) {
        if (fidS != null) dropF[fidS] = true;
        return true;
      }
    }
    // 幂等防重（close 终轮撞已物化——防御臂零成本）。
    if (fidS != null && st.liveMap[fidS]) return true;
    // 父解析（p=0＝流容器根位次锚；stash 父优先——script/template 开元素期
    // 子级入整装面；liveMap miss＝祖先未至（defer）/判死（drop））。
    var stashP = (!foster && pS !== 0) ? (st.stash[pS] || null) : null;
    var parent = (!foster && pS !== 0 && !stashP) ? (st.liveMap[pS] || null) : null;
    if (!foster && pS !== 0 && !stashP && !parent) {
      if (inPay[pS] && !dropF[pS]) return false;
      if (fidS != null) dropF[fidS] = true;
      return true;
    }
    var mock = null;
    try {
      mock = (globalThis.__zwSanBridge && typeof globalThis.__zwSanBridge.buildFlatOp === 'function')
        ? globalThis.__zwSanBridge.buildFlatOp(op, stashP ? stashP.mock : null) : null;
    } catch (_eSessMb) { mock = null; }
    if (!mock) {
      if (fidS != null) dropF[fidS] = true;
      return true;
    }
    if (stashP) {
      // 开元素期子级入 stash mock（整装面——pop 边界物化）。
      var rootF = (stashP.root === true) ? pS : stashP.rf;
      try {
        stashP.mock.childNodes.push(mock);
        if (fidS != null) st.stash[fidS] = { mock: mock, root: false, rf: rootF };
      } catch (_eSessPs) {}
      return true;
    }
    var tagM = '';
    try { tagM = String(mock.tagName || mock.localName || '').toUpperCase(); } catch (_eSessTg) {}
    // script/template 整装 stash（pop 点物化＝spec 执行点；face 执行单门——
    // 引擎 scripting=false inert 物化零双执行）。
    if (fidS != null && (tagM === 'SCRIPT' || tagM === 'TEMPLATE')) {
      st.stash[fidS] = { mock: mock, root: true, rf: null, plc: { foster: foster, parent: parent } };
      // 刀k324 token 序占位：同 payload 普通兄弟 op 即时尾插，stash 根推迟到
      // pop 物化＝尾插次序颠倒（037 断言脚本须居 body[0]）。占位注释建仓期按
      // 解析位即时落位，pop 物化原位替换（popEof/豁免路径 stashDropPh 撤）。
      try {
        var phK = (globalThis.document && globalThis.document.createComment)
          ? globalThis.document.createComment('') : null;
        if (phK && place(st, body, phK, foster, parent)) {
          st.stash[fidS].ph = phK;
        }
      } catch (_eSessPh) {}
      return true;
    }
    var live = null;
    try {
      live = (typeof globalThis.__zwP15Materialize === 'function')
        ? globalThis.__zwP15Materialize(mock, body, false) : null;
    } catch (_eSessMat) { live = null; }
    if (!live) {
      if (fidS != null) dropF[fidS] = true;
      return true;
    }
    if (!place(st, body, live, foster, parent)) {
      if (fidS != null) dropF[fidS] = true;
      return true;
    }
    if (fidS != null) st.liveMap[fidS] = live;
    // 刀rpcsp-ss2：docwrite 物化 style 计数登记（queue 缺省纯查询判读——SPV/文本
    // 剥离所有权在宿主 re-extract 门，双查双派形；被阻不入表——
    // injected-inline-style-blocked 语料 length 0 判据；放行入表——allowed 语料
    // styleSheets.length==2 同步判据，drain 前查询臂不可见）。
    if (tagM === 'STYLE' && typeof globalThis._zwDynStyleGate === 'function') {
      var _dgLSel = null;
      var _dgLH = null;
      try { _dgLSel = live.__zwSelector || null; } catch (_eSessDgS) { _dgLSel = null; }
      try { _dgLH = !_dgLSel ? (live.__zwHandle || null) : null; } catch (_eSessDgH) { _dgLH = null; }
      try { globalThis._zwDynStyleGate(_dgLSel, _dgLH, false); } catch (_eSessDg) {}
    }
    // E op 内联 sr 字段消费（close 终轮补物化的宿主声明式根观测面）。
    try {
      if (op.sr && globalThis.__zwSanBridge
          && typeof globalThis.__zwSanBridge.attachSrView === 'function') {
        globalThis.__zwSanBridge.attachSrView(live, op.sr, false);
        if (typeof globalThis.__zwSanBridge.transferDeclarativeSR === 'function') {
          globalThis.__zwSanBridge.transferDeclarativeSR(live, live);
        }
      }
    } catch (_eSessSri) {}
    return true;
  };

  // 单 payload 处理（to 序稳定排序＋defer 重扫＋pop 整装——part15 F2 序修正
  // 同构；无进展轮残余按 drop 出清防死循环）。
  var procPayload = function (st, pay) {
    var pj = null;
    try { pj = JSON.parse(pay); } catch (_eSessPj) { pj = null; }
    if (!pj) return;
    var ops = (pj.ops && pj.ops.length) ? pj.ops : [];
    var pops = (pj.pop && pj.pop.length) ? pj.pop : [];
    if (pj.popEof && pj.popEof.length) {
      for (var ei = 0; ei < pj.popEof.length; ei++) st.popEof[pj.popEof[ei]] = true;
    }
    if (!ops.length && !pops.length) return;
    var body = null;
    try { body = globalThis.document.body; } catch (_eSessBd) {}
    if (!body) return;
    var roots = (globalThis.__zwDocWriteProductRoots && globalThis.__zwDocWriteProductRoots.length)
      ? globalThis.__zwDocWriteProductRoots : (globalThis.__zwDocWriteProductRoots = []);
    ops.sort(function (a, b) {
      var av = (a && a.k === 'SR') ? Number.MAX_SAFE_INTEGER : ((a && a.to) || 0);
      var bv = (b && b.k === 'SR') ? Number.MAX_SAFE_INTEGER : ((b && b.to) || 0);
      return av - bv;
    });
    var inPay = {};
    for (var ii = 0; ii < ops.length; ii++) {
      var oi = ops[ii];
      if (oi && oi.fid != null) inPay[oi.fid] = true;
    }
    var dropF = {};
    var work = ops;
    var pass = 0;
    var again = true;
    while (work.length && pass++ < 8 && again) {
      again = false;
      var next = [];
      for (var wi = 0; wi < work.length; wi++) {
        if (procOp(st, body, roots, inPay, dropF, work[wi]) === false) {
          next.push(work[wi]);
          again = true;
        }
      }
      work = next;
    }
    for (var gi = 0; gi < work.length; gi++) {
      var og = work[gi];
      if (og && og.fid != null) dropF[og.fid] = true;
    }
    // pop 整装（payload 全量处理后——子树 stash 齐备；pop 序＝token 序）。
    for (var pi = 0; pi < pops.length; pi++) flushStash(st, body, roots, pops[pi]);
  };

  // 区段喂入（[from, to) 缓冲切片；fed 推进）。
  var feedRange = function (st, from, to) {
    var buf = globalThis.__zwDocWriteBuffer;
    if (typeof buf !== 'string') return;
    if (to > buf.length) to = buf.length;
    if (to <= from) return;
    var chunk = buf.slice(from, to);
    st.fed = to;
    procPayload(st, feedPay(st, chunk));
  };

  // write() 会话臂（part06 write 停车决策后调用——visLen 已含本写定界）。
  // 返真＝已接管（旧臂重放块短路）；返假＝资格门外回落旧臂零变化。
  globalThis.__zwDocWriteSessWrite = function () {
    var st = stGet();
    var buf = globalThis.__zwDocWriteBuffer;
    if (typeof buf !== 'string') return false;
    // 显式 open/close 周期不入（PW setContent R5001 契约原样；会话在途即弃）。
    if (globalThis.__zwDocWriteOpen === true) {
      if (st) drop();
      return false;
    }
    var body = null;
    try { body = globalThis.document.body; } catch (_eSessWb) {}
    if (!body) return false;
    if (!st) {
      // 流起点资格：写脚本父为 head（隐式头写流——真实解析位置在 head，产物
      // 先于静态 body 内容）或 body（k325——写流位=writer 紧后，产物锚定插入）。
      var writer = null;
      try { writer = globalThis.document.currentScript || null; } catch (_eSessCs) { writer = null; }
      var ptag = '';
      try {
        ptag = String((writer && writer.parentNode
          && (writer.parentNode.localName || writer.parentNode.tagName)) || '').toLowerCase();
      } catch (_eSessPt) { ptag = ''; }
      if (ptag !== 'head' && ptag !== 'body') return false;
      var isBody = ptag === 'body';
      var ctxQ = '0';
      try {
        ctxQ = (isBody && globalThis.document
          && globalThis.document.compatMode === 'BackCompat') ? '1' : '0';
      } catch (_eSessQk) { ctxQ = '0'; }
      var sid = 0;
      try {
        sid = (typeof globalThis.__zw_html_stream_create === 'function')
          ? globalThis.__zw_html_stream_create('http://www.w3.org/1999/xhtml',
              isBody ? 'body' : 'head', '0', ctxQ) : 0;
      } catch (_eSessCr) { sid = 0; }
      if (!sid) return false;
      st = globalThis.__zwDwS = {
        sid: sid,
        headSess: !isBody,
        withheld: [],
        liveMap: {},
        stash: {},
        fed: 0,
        done: false,
        popEof: {},
      };
      if (isBody) {
        // k325 body 写流：writer 之前的兄弟已入树（真实解析序在写流前，保留）；
        // writer 之后的静态尾在真实解析中位于写流之后（源序）——建仓期摘除，
        // 断言期 body 只见 [既有前缀…writer…产物]；交付毕 settle 回挂（非
        // tailMerge 形＝源序尾 appendChild 恰 writer 后序；tailMerge 形由源尾
        // 重解析产物取代，withheld 丢弃）。摘除循 writer 视图链（body 尾全出
        // ＝streaming 期 appendChild 即 token 序，place 无需另设锚）。
        try {
          var wn = writer.nextSibling;
          while (wn) {
            var wnx = wn.nextSibling;
            try { st.withheld.push(body.removeChild(wn)); } catch (_eSessWhB) { break; }
            wn = wnx;
          }
        } catch (_eSessWhB2) {}
      } else {
        // 静态尾扣留（真实解析写脚本执行期源解析器停在脚本位——其后静态内容未
        // 解析不入树，断言期 body 只见产物；交付毕 settle 回挂）。head 写流起点
        // 先于全部静态 body 内容（源序），扣留全体即扣留静态尾。
        try {
          while (body.firstChild) {
            st.withheld.push(body.removeChild(body.firstChild));
          }
        } catch (_eSessWh) {}
      }
      globalThis.__zwDwSActive = true;
      globalThis.__zwDocWriteProductRoots = [];
      // 基线台账置串——write() 侧 _dwbFirst init 块每写重跑（水位线清零＝产物
      // 脚本重执行）防挂；旧臂重放块经本臂接管短路永不触。
      globalThis.__zwDocWriteBase = '';
      // 刀k324 源码尾合并（tokenizer 级）：真实浏览器写流 markup 半截（`<i`/
      // `&not`）与写脚本后源尾在解析流内拼成完整标记——静态解析已完整消费源，
      // 会话臂以「写脚本后源尾切片重喂」补齐。定位走 probe 全文匹配（宿主侧
      // 装载原文块扫描 first-match——交付形 cached_html 是再序列化快照，序号
      // 空间不可靠）；抑制界序号 = s365 解析期序表（sel→文档序，与宿主 extract
      // script_index 同空间）。任一环节失配 fail-closed 回空＝现行扣留回挂臂
      // 零变化。
      st.tailMerge = null;
      try {
        var writerSel = (writer && writer.__zwSelector != null) ? String(writer.__zwSelector) : '';
        var selMap = globalThis.__zwParseScriptSelMap;
        var writerOrd = (writerSel !== '' && selMap && typeof selMap[writerSel] === 'number')
          ? selMap[writerSel] : -1;
        var probe = '';
        try { probe = String(writer.textContent || ''); } catch (_eSessTp) { probe = ''; }
        if (writerOrd >= 0 && probe.length > 0 && probe.length < 131072
            && typeof globalThis.__zw_page_source_tail_after_probe === 'function') {
          var tailSrc = globalThis.__zw_page_source_tail_after_probe(probe);
          if (typeof tailSrc === 'string' && tailSrc.length > 0) {
            st.tailMerge = { src: tailSrc, writerOrd: writerOrd };
            // 尾脚本交付抑制（spec：解析位执行后 tokenizer 停驻，其后源随解析流
            // 继续——独立交付即断言脚本双执行 async_test done() ×2 FAIL；尾合并
            // 重解析替代执行）。
            try {
              if (typeof globalThis.__zw_docwrite_suppress_from === 'function') {
                globalThis.__zw_docwrite_suppress_from(String(writerOrd + 1));
              }
            } catch (_eSessSup) { st.tailMerge = null; }
          }
        }
      } catch (_eSessTail) { st.tailMerge = null; }
    }
    if (st.done) return false;
    // 可见前缀喂入（part06 s353 停车账沿用——本臂消费 [fed, visLen)）。
    var vis = (typeof globalThis.__zwDocWriteVisLen === 'number')
      ? globalThis.__zwDocWriteVisLen : 0;
    if (vis > buf.length) vis = buf.length;
    if (vis > st.fed) feedRange(st, st.fed, vis);
    // 嵌套链新旧槽位分界快照（旧臂重放块同位快照——face s352 嵌套 pass 消费）
    // ＋写入脚本执行面＋物化旗标（s10k24 写流上下文旗）。
    globalThis.__zwDocWriteNewFrom = (typeof globalThis.__zwDocWriteSlotCount === 'number')
      ? globalThis.__zwDocWriteSlotCount : 0;
    try {
      if (typeof globalThis.__zwDocWriteRunFace === 'function') globalThis.__zwDocWriteRunFace();
    } catch (_eSessWf) {}
    globalThis.__zwDocWriteMaterialized = true;
    return true;
  };

  // 停车段续流（part06 VisExtend 会话分支——只喂入＋物化，face 由调用方续跑，
  // 旧臂 insertAdjacentHTML 同位语义）。
  globalThis.__zwDocWriteSessFeedRange = function (from, to) {
    var st = stGet();
    if (!st || st.done) return;
    feedRange(st, from, to);
  };

  // writeln '\n' 后置管道泵（spec 步骤 5 在写入后——'\n' 即时入解析流；停车
  // 界不动：无阻塞闭合时 '\n' 随下段喂入）。
  globalThis.__zwDocWriteSessPump = function () {
    var st = stGet();
    if (!st || st.done) return;
    var vis = visBoundary(st);
    if (vis > st.fed) feedRange(st, st.fed, vis);
  };

  // 刀k324 尾合并 settle（交付毕无显式 close 流终）：源尾续流→EOF 弹栈→face
  // 执行尾脚本→流终记账。withheld 不回挂——静态尾已被重解析产物取代（原体
  // 扣留节点丢弃，重解析 fresh 元素免双执行）。
  // 刀sdw4（wptfyi-network Step B 续）：终轮 face 前移到 EOF 之前、done 后移到
  // 走查毕——重喂源尾的 inline 脚本在本走查段同步执行，其 document.write 是
  // parser 执行中的合法写入（spec：write 追加解析输入流，产物 script 按
  // parser-inserted 治理）。旧序两处断链：① done 先置→写入门拒绝落旧缓冲路
  // 物化 inert（v6 判据面 done=true 零 gate）；② EOF/close/drop 先行→走查期
  // 写入喂死流（v9 判据面 fed 推进零产物零泵）。产物 script 经 srcQueue 链泵
  // 照常 gate/fetch/SPV。st.settling 防重入（走查期重入 settle/close 双喂源尾
  // ——旧 done-first 形的防双走语义由本守卫承接）；EOF 弹栈余量（尾未闭标记
  // 等）在走查毕补物化，不再回走查面（尾 inline 已全部执行毕，spec 流序EOF
  // 后无脚本执行点）。
  // https://html.spec.whatwg.org/multipage/dynamic-markup-insertion.html#document-write-steps
  var sessTailMergeSettle = function (st) {
    if (st.done || st.settling) return;
    st.settling = true;
    try {
      if (st.tailMerge && st.tailMerge.src && st.tailMerge.src.length > 0) {
        procPayload(st, feedPay(st, st.tailMerge.src));
      }
    } catch (_eSessTmF) {}
    try {
      if (typeof globalThis.__zwDocWriteRunFace === 'function') globalThis.__zwDocWriteRunFace();
    } catch (_eSessTmF2) {}
    var fin = '';
    try {
      fin = (typeof globalThis.__zw_html_stream_close === 'function')
        ? globalThis.__zw_html_stream_close(st.sid) : '';
    } catch (_eSessTmC) { fin = ''; }
    procPayload(st, fin);
    if (typeof globalThis.__zw_html_stream_drop === 'function') {
      try { globalThis.__zw_html_stream_drop(st.sid); } catch (_eSessTmD) {}
    }
    st.done = true;
    st.withheld = null;
    // 流终记账（SessClose 同款 teardown——tailMerge 页 settle 即流终）。
    globalThis.__zwDwS = null;
    globalThis.__zwDwSActive = false;
    globalThis.__zwDocWriteProductRoots = null;
    try {
      globalThis.__zwDocWriteBuffer = null;
      globalThis.__zwDocWriteOpen = false;
      globalThis.__zwDocWriteBase = null;
      globalThis.__zwDocWriteVisLen = 0;
    } catch (_eSessTmTe) {}
  };

  // 交付毕静态尾回挂（part03 __zwFlushDrainPendingSrc 宿主页脚本交付循环毕
  // 调用——源解析复行序：产物先、静态尾按源序回挂其后；幂等）。load 事件前
  // 生效——testharness completion/getOutput 经 div#log 取结果面不受扣留影响。
  globalThis.__zwDocWriteSessSettle = function () {
    var st = stGet();
    if (!st) return;
    // 刀k324 尾合并臂：交付毕源尾续流替代扣留回挂（close() 显式流终路径由
    // SessClose 先喂尾再 EOF，本臂 st.done 早退不双走）。
    if (st.tailMerge) { sessTailMergeSettle(st); return; }
    if (!st.withheld) return;
    var wl = st.withheld;
    st.withheld = null;
    var body = null;
    try { body = globalThis.document.body; } catch (_eSessStB) { body = null; }
    if (!body) return;
    for (var wi = 0; wi < wl.length; wi++) {
      try { body.appendChild(wl[wi]); } catch (_eSessStA) {}
    }
  };

  // close() 会话臂（spec document close steps：parser imply EOF——余量全量喂入
  // ＋EOF 弹栈终轮＋popEof 册生效；旧臂缓冲一次性 innerHTML 应用为显式流语义，
  // 会话流内容已逐写物化不再整缓冲重放）。
  globalThis.__zwDocWriteSessClose = function () {
    var st = stGet();
    // 刀sdw4：st.settling＝尾合并 settle 喂入期——重入 close 会双喂源尾（旧
    // done-first 形由 settle 先置 done 挡住，喂入前置后改由本守卫承接）。
    if (!st || st.done || st.settling) return false;
    st.done = true;
    var buf = globalThis.__zwDocWriteBuffer;
    if (typeof buf === 'string' && buf.length > st.fed) {
      feedRange(st, st.fed, buf.length);
    }
    // 刀k324 尾合并：源尾属流内前缀——EOF 前续喂（spec 流序：写脚本后源先于
    // parser EOF；喂毕清 src，settle 的 st.done 早退防双走）。
    if (st.tailMerge && st.tailMerge.src && st.tailMerge.src.length > 0) {
      try { procPayload(st, feedPay(st, st.tailMerge.src)); } catch (_eSessClT) {}
      st.tailMerge.src = '';
    }
    var fin = '';
    try {
      fin = (typeof globalThis.__zw_html_stream_close === 'function')
        ? globalThis.__zw_html_stream_close(st.sid) : '';
    } catch (_eSessCl) { fin = ''; }
    // EOF 弹栈 op＋popEof 册（词法未闭 script 标记——本 payload pop 清单恒空，
    // flushStash 不触；册内 stash 留仓永不物化）。
    procPayload(st, fin);
    if (typeof globalThis.__zw_html_stream_drop === 'function') {
      try { globalThis.__zw_html_stream_drop(st.sid); } catch (_eSessDp) {}
    }
    // 终轮 face（Active 仍在——产物根分支收 EOF 弹栈补物化的执行点）。
    try {
      if (typeof globalThis.__zwDocWriteRunFace === 'function') globalThis.__zwDocWriteRunFace();
    } catch (_eSessCf) {}
    // 静态尾回挂（流终即复行——close 后源解析继续；幂等，交付毕 settle 对
    // 已空 withheld 面二次 no-op）。
    globalThis.__zwDocWriteSessSettle();
    // 流终记账（face 退出根分支——后续 face 调用按 bufTop 分支守卫 no-op）。
    globalThis.__zwDwS = null;
    globalThis.__zwDwSActive = false;
    globalThis.__zwDocWriteProductRoots = null;
    try {
      globalThis.__zwDocWriteBuffer = null;
      globalThis.__zwDocWriteOpen = false;
      globalThis.__zwDocWriteBase = null;
      globalThis.__zwDocWriteVisLen = 0;
    } catch (_eSessCr2) {}
    return true;
  };
})();
