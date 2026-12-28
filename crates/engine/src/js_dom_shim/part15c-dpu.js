// part15c（2026-12-13 wptfyi-html 刀k303）：WICG declarative-partial-updates
// 声明式臂——`<template for="name">` 在解析位应用 marker 区（`<?start name=X?>…
// <?end?>` 区域 / `<?marker name=X?>` 点位），模板消费后自摘。形制：链尾 IIFE +
// globalThis 契约（part12/13/14/15 同制——外层 shim IIFE 锁顶层函数，链尾件只走
// globalThis）。
// spec：https://github.com/WICG/declarative-partial-updates（patching explainer，
// 正式算法文本未发布）——语义 ground truth = html/dom/partial-updates/tentative
// 语料断言面（replace/prepend/append/multiple/case-sensitive/title/shadow 等）。
//
// 交付形态近似（已知取舍，FIXME 挂账）：spec 应用时机 = parser 遇 `</template>`
// 即时；本引擎全解析先行的交付形态下树在页面脚本阶段起点已全量物化，应用点
// 近似为——①每个阻塞 classic 脚本投递前（part06 `__zw_set_current_script` 钩子，
// 树序先于该脚本的未决模板逐个应用——script-eval 面「patch script 先于后继页
// 脚本执行」判据）；②页面脚本交付循环毕（part03 `__zwFlushDrainPendingSrc` 钩子
// 全量应用——load/testharness completion 前落位）。写流（document.write 分批）
// 与 innerHTML 插入面不在本刀（streaming 子集挂账 k304+；innerHTML 子集待兄弟流
// k364 mxss 刀落地面后接线，避免 part04 set trap 同写面碰撞）。
//
// 引擎变异语义（zz-k303-j/n/o/p 探针矩阵实证，本臂设计约束）：
//   - 直接子表变异（replaceChild/removeChild/insertBefore，目标是带 name 属性的
//     PI）＝位置精确，**同父带 data 的 PI 兄弟存活为活 PI**（n1/n3/n5/r2/r4）；
//     无 data 裸 PI（`<?end?>` 形）即位降级为 **comment 节点**（nodeType 8），
//     data 两种 regime：解析期形 `"?end"`（zz-k303-c mid-page dump 实证）、变异
//     重建期形 `"?end?"`（r1/r3 实证——均非 text），位置不变。
//   - **外来节点（脱体 tmp parse 产物）转植规则**（o/p 矩阵）：外来 text 于
//     insertBefore(elem-ref) 落位但**摧毁同父兄弟 PI**（o1）；外来节点于
//     replaceChild / PI-ref insertBefore **静默不落**（o2/o5）；外来 void 形
//     （meta）进 head 不落（o3）；**原生节点（createElement/createTextNode 产物）
//     全通道落位且不伤 PI**（k1/n6/p3/p4）。故补内容一律**原生重建**（元素
//     shell＋attributes 逐项拷贝（p2 集合可迭代）＋子树递归原生化），脱体 tmp
//     只作 innerHTML 解析缓冲；已消费模板自摘推迟到整个应用遍毕（遍中零 body
//     级变异——n7 body 变异重建子树丢兄弟 PI）。
//   - 遍内同父多补丁按队列序逐个应用，序内索引算术取区域界（swap 1:1 不移位）。
//
// 语义要点（语料实证矩阵）：
//   - 匹配名 = `for` 属性值**逐字节大小写敏感**；PI target 必须恰为小写
//     start/marker/end（case-sensitive.html：<?Start/?><?MARKER/?> 不参与匹配）；
//     name 属性名大小写敏感（`Name="d"` 非无名标记）；值大小写敏感（for="E" 只
//     中 name="E" 不中 name="e"）。`#` 为名字字面量（empty-hash.html：for="ph#"
//     中 name="ph#"）。
//   - target-first 规则（reverse.html 判据）：marker 树序必须**先于**模板——流式
//     语义「不可补丁尚未见过的目标」；模板先于 marker 时永不匹配（模板留 DOM）。
//   - 同名多 marker 取树序**首个**（multiple-cases「only replaces first one」期望）。
//   - 区域（start…end，同父）：先摘区域子、后于 start 位插补内容、再摘 start/end
//     PI 与模板自身。start 无 end → 区域延至父尾（append-element 面）。end 界
//     走「活 end PI 或已降级 `?end…?` text」双通道（前序补丁降级裸 end 后仍可界）。
//   - 点位（marker）：补内容插于 marker 位，摘 marker PI 与模板。
//   - 无匹配/for 空串：模板按普通模板留 DOM（invalid/empty 面；parsing-only 的
//     DOM API 创建面不经本臂——应用钩子只在页面脚本阶段触发，测试体内动态创建
//     者不可达）。
//   - 作用域 = 模板所在 shadow-inclusive 树（shadow.html：shadow 树模板只中同树
//     marker，light DOM 隔离）；收集走 document + 逐声明式 shadow root。
//   - 补内容 script：搬移前置 `__zwFragNoExec` 章门（挡 childList 汇流钩子的
//     maybeStartDynamic 自动臂防双执），落位后按文档序 indirect eval 显式执行
//     （part15 eval 原语同制），执行事实入 `_zwRanScripts` run-once 表（R387）。
//   - buffer IDL（HTMLTemplateElement.buffer 布尔反射）在 part04 get/set trap
//     对称臂，不在本件。
//
// k327（2026-12-15）流式分段应用臂（取代整帧一次性应用体）：模板补内容按
// 顶层 script 节点分段——段内容先落位、段后 script 即席执行（move-start/
// move-marker/move-end expected 数组全序实证的语义），段间游标随 PI 现位
// 重解析：marker 点位随 marker PI 当前位（同父才随，脱原父落原父尾插——
// move-marker seg5/seg7 fallback 实证）；region 随 end PI 现位（无 end 面
// 恒原父尾插——move-start seg4 start 前移后内容仍沿尾实证）；游标 PI 断链
// （remove/移出原父）一律回落原父尾插。finalize（全段落位毕）摘 start+end
// （region）/marker（point）——与 bulk 形终态同构。零 script 模板分段循环
// 退化为一次性应用（终态同构，既有 62 绿文件不变）。gradual-append 根因
// ＝补内容 div 内饰解析产活 PI（nodeType 7）被 _dpuNativeNode `t!==1`
// 丢弃——移植 marker 全丢后续模板永不命中（'A' 恒值探针 p1 实证），PI 移
// 植臂见 _dpuNativeNode。move-while expected 数组与任何顺序执行模型矛盾
//（s2.step1 先于其自身 prepend 行——corpus 内部不一致），挂账不修。
(function () {
  'use strict';
  // 重入卫门：应用过程内 insertBefore/removeChild 触发的 childList 汇流钩子可能
  // 间接触发脚本执行/事件派发，其回调若再读 currentScript 投递钩子会重入应用域
  //（队列 iteration 中途变异）。域级 boolean 锁，应用全程持有。
  var _dpuInApply = false;
  // 刀k591：DPU 曾真实应用旗标。应用（模板摘除＋marker 区内容落位）后宿主
  // 原生模板存在性面（__zw_has_template_fast 快照 / gETB 长度 / shadow 三级
  // 短路）现丢失窗——JS 树仍在的模板被判不存在（zz-k591 探针27 steps 铁证：
  // 第 4 次 applyAll 零收集标记＝gETB length===0 短路；探针18 tags＝walk
  // 本身可见模板）。旗标置位后三级短路全失权，收集直走完整 _dpuWalk（JS
  // 树 childNodes 面可靠）。无 DPU 应用的大页（bilibili 等）旗标恒 false，
  // 既有优化零变化。
  var _dpuAppliedOnce = false;
  // 刀k591：src 消费状态按 for-name 键模块级登记——wrapper 翻转免疫。
  // zz-k591 探针19 铁证：兄弟模板应用变异后 walk 递出 fresh wrapper，附着
  // expando（__zwDpuSrcState/Text）读 undefined → state 门 null → 重 kick
  // fetch 死循环永不收敛；getAttribute('for') 在 fresh wrapper 读面完好＝
  // 稳定键。条目 {state, text, pol}（pol＝kick 时快照的 sanitize 属性——
  // 响应落地时原 wrapper 可能已失位，属性读面同理不可跨 task 依赖）。
  var _dpuSrcByKey = {};
  // 刀k594：嵌套 src 模板继承注册表（for-name 键→{pass,san,ssafe,exec}）——
  // 外层消费面净化落位前按净内容扫描登记，内层消费臂 probe 优先序
  // inherit→stream（sanitize-nested#3「safe outer template src 内 attr unsafe
  // 仍净化」判据——stream probe 容器 safe=false 会给出 passthrough 弱策略）。
  var _dpuInhPol = {};
  // 页面脚本阶段状态：queue = {doc, list:[tpl…], ords:WeakMap}——stamp 钩子
  //（part06 __zw_stamp_parser_scripts）每阶段复位；首应用钩子惰性收集。
  var _state = null;

  // ── PI data 伪属性严格文法（刀k532）────────────────────────────────────
  // 文法（template-for-malformed-marker / template-for-marker-malformed-
  // attributes 语料 + Chrome --enable-experimental-web-platform-features 实测
  // 矩阵定谳）：data = 空白分隔伪属性序列；伪属性 = Name S* '=' S* Value。
  // Name 须 XML Name 形（ASCII 近似：[A-Za-z_:] 起始、[A-Za-z0-9._:-] 续——
  // `1x`/`-x`/`><lol` 起始即错）；Value 须带引号（"…"/'…'）或 k329 裸值形
  // （非空白非问号非空序列——corpus stream-append-positional `name=content`
  // 面保持；Chrome 严格拒裸值但语料该脸期望命中＝前瞻形，从语料）；'=' 两侧
  // 空白可（Chrome 实测 name = "p" 命中）；伪属性间必须恰有空白
  //（`name="n"other="1"` 无空白＝错）。任一畸形（重复名、裸名无值、非 XML
  // Name 名、 junk 前后缀、引号未闭合）→ 整 data 报错返 null＝无 name 不匹配
  //（duplicate/trailing-junk/leading-junk/no-space/duplicate-on-start 六脸 +
  // createProcessingInstruction `name="a" ><lol` 族四脸）。额外良构伪属性
  //（任意 XML Name 名＋带值）不阻止匹配（well-formed 控制脸）。
  function _dpuPiAttrs(s) {
    var attrs = {};
    var i = 0;
    var n = s.length;
    var guard = 0;
    var wsRe = /\s/;
    var nameStartRe = /[A-Za-z_:]/;
    var nameChRe = /[A-Za-z0-9._:\-]/;
    while (i < n) {
      if (++guard > 200) return null;
      while (i < n && wsRe.test(s.charAt(i))) i++;
      if (i >= n) break;
      if (!nameStartRe.test(s.charAt(i))) return null;
      var j = i + 1;
      while (j < n && nameChRe.test(s.charAt(j))) j++;
      var name = s.slice(i, j);
      i = j;
      while (i < n && wsRe.test(s.charAt(i))) i++;
      if (s.charAt(i) !== '=') return null; // 裸名无值＝junk
      i++;
      while (i < n && wsRe.test(s.charAt(i))) i++;
      var q = s.charAt(i);
      var val;
      if (q === '"' || q === "'") {
        var k = s.indexOf(q, i + 1);
        if (k < 0) return null; // 引号未闭合
        val = s.slice(i + 1, k);
        i = k + 1;
      } else {
        // k329 裸值形：止于空白/问号（降级 comment 尾问号不吞），非空。
        var k2 = i;
        while (k2 < n && !wsRe.test(s.charAt(k2)) && s.charAt(k2) !== '?') k2++;
        if (k2 === i) return null; // `name=` 空裸值
        val = s.slice(i, k2);
        i = k2;
      }
      if (Object.prototype.hasOwnProperty.call(attrs, name)) return null; // 重复名
      attrs[name] = val;
      // 伪属性间必须空白或串尾（`name="n"other="1"` 紧贴＝错）。
      if (i < n && !wsRe.test(s.charAt(i))) return null;
    }
    return attrs;
  }

  // ── PI data 的 name 属性解析（大小写敏感——`Name=`/`NAME=` 不计）──────
  // 前缀 regime：主解析流/变异重建 PI 与降级 comment data 带 `?target ` 前缀
  //（zz-k303-c/r1 实证），JS 流/innerHTML 解析 PI data 无前缀（zz-k327 p5）、
  // DOM API data 原样可含 '>'——前缀剥后同文法。变异期尾问号剥一枚
  //（`?>` 终结符残留；引号值尾 `?` 不受扰——`name="p?"` 尾字符是引号）。
  // 无名（裸 target、无 name 伪属性、文法错）返回 undefined（不参与命名匹配）。
  function _dpuPiName(data) {
    var s = String(data == null ? '' : data);
    if (s.length > 1 && s.charAt(s.length - 1) === '?') s = s.slice(0, -1);
    var m = /^\?(start|marker|end)(?=[\s])/.exec(s);
    if (m) s = s.slice(m[0].length);
    else if (/^\?(start|marker|end)$/.test(s)) s = '';
    var attrs = _dpuPiAttrs(s);
    if (!attrs) return undefined;
    return Object.prototype.hasOwnProperty.call(attrs, 'name')
      ? attrs['name'] : undefined;
  }

  // ── 降级 end 界识别：无 data 裸 PI 即位降级为 comment（nodeType 8）────
  // 两种降级 regime 并存（zz-k303-c mid-page dump / r1 实证）：解析期降级形
  // data `"?end"`（无尾问号），变异重建期降级形 `"?end?"`——尾问号可选中；
  // "?endx?" 不匹配（end 后须紧跟串尾或空白）。命名 end 降级形同口径双收。
  function _dpuIsDegradedEnd(data) {
    var s = String(data == null ? '' : data);
    return /^\?end(?:\s[^\?]*)?\??$/.test(s);
  }

  // ── 迭代式 pre-order DFS（显式栈——深树不爆栈；part04:10219 同款风格）────
  // descendShadow：'all' = 收集面（document + 逐声明式 shadow root 全下探）；
  // 'scope' = 区域搜索面（只下探**恰为 scope 根宿主**的 shadow root——嵌套
  // shadow 树隔离）。
  function _dpuWalk(root, visit, shadowMode, scopeRoot) {
    var stack = [root];
    var guard = 0;
    while (stack.length && guard < 200000) {
      guard++;
      var nd = stack.pop();
      if (!nd) continue;
      if (visit(nd) === false) return;
      var sr = null;
      if (nd.nodeType === 1) {
        try { sr = nd.shadowRoot; } catch (_eDpuSr) { sr = null; }
      }
      // shadow root 本体先入栈（其子树属 shadow 树——scope 面仅当恰为目标域）。
      if (sr && (shadowMode === 'all' || sr === scopeRoot)) {
        // 声明式根镜像惰性构建（R2928 查询入口首触——part05
        // _zwDeclarativeShadowEnsureMirrors）：walk 的 childNodes 读不经查询路径，
        // 未触发镜像时 sr.childNodes 恒 0（zz-k303-s 探针实证：页面查询后 =3）。
        // 收集面先 querySelectorAll('*') 幂等触发再下探。
        if (shadowMode === 'all') {
          try { sr.querySelectorAll('*'); } catch (_eDpuMir) {}
        }
        stack.push(sr);
      }
      var kids = null;
      try { kids = nd.childNodes; } catch (_eDpuKc) { kids = null; }
      if (kids && kids.length) {
        // 逆序入栈保 pre-order（元素子在前、shadow 树最后——shadow 内容树序在
        // Chrome 实测为宿主元素位之后；语料无 shadow 内外混序钉面，取直观序）。
        for (var i = kids.length - 1; i >= 0; i--) stack.push(kids[i]);
      }
    }
  }

  // ── 收集：全树 stamp `__zwDpuOrd`（doc 序）+ template[for] 队列─────────
  // **每应用边界重收集**（非阶段一次）：声明式 shadow root 内容物化晚于首轮
  // 边界（宿主 feed close 终轮补发——zz-k303-s 探针：首轮边界 sr.childNodes=0，
  // 页面脚本期 =3），收集一次会永久漏 shadow 树模板；未匹配模板逐边界重试直至
  // 命中或 drain 兜底，已消费者经 expando 去重不重入队。big page 每 script 一次
  // O(n) walk 可承受（stamp 站点本就全树枚举 script×2 同阶）。
  function _dpuEnsureCollected() {
    var doc = globalThis.document;
    if (!doc) return null;
    // OPTIMIZATION：无模板页（bilibili 等）跳过全文档 gETB('template')
    //（_zwDocAllElements 全量枚举 ~2.9ms/次 × 每 script 边界 ≈47ms）。仅当 pending
    // 增删为空且 host 选区查询无 template 时快速返回空队列；有模板/有 pending 回落
    // 原 gETB + 全树收集，DPU 语义不变。
    // 刀k591：_dpuAppliedOnce 后整块失权——fast/qall/shadow 三级短路都问
    // 原生快照存在性，DPU 变异后同失真（见旗标注）。
    if (!_dpuAppliedOnce
        && typeof __zw_query_all === 'function'
        && (typeof _zwPendingAdded === 'undefined' || !_zwPendingAdded || _zwPendingAdded.length === 0)
        && (typeof _zwPendingRemoved === 'undefined' || !_zwPendingRemoved || _zwPendingRemoved.length === 0)) {
      // OPTIMIZATION：pending 空时先问宿主原生已解析 DOM 源的 template 存在性
      //（worker 快照换代已 parse，免 __zw_query_all('template') 按视图代际重 parse
      // 整页；bilibili 每 script 边界约 0.9ms）。'0'=无模板直接空队列；'1'=有模板
      // 继续下方完整收集；空串=pending 非空/无原生源回落既有视图查询。
      var _dpuTplFast = '';
      try {
        if (typeof __zw_has_template_fast === 'function') {
          _dpuTplFast = String(__zw_has_template_fast() || '');
        }
      } catch (_eDpuFastTpl) { _dpuTplFast = ''; }
      if (_dpuTplFast === '0') {
        _state = { collected: true, list: [] };
        return _state;
      }
      if (_dpuTplFast !== '1') {
        var _dpuQallMiss = false;
        try {
          _dpuQallMiss = !String(__zw_query_all('template') || '');
        } catch (_eDpuFastTpl) { _dpuQallMiss = false; }
        // 刀k553（wptfyi-html）：light 视图查询对 shadow 树内 template[for]
        // 盲（R2928 封装面）——qall 空≠无模板，问原生 shadow 包含存在性兜底
        //（__zw_has_template_shadow 三值）；'0' 才短路，'1'/native 缺席落完整
        // walk（shadowMode='all' 下探面可达 shadow 内模板）。
        // https://github.com/WICG/declarative-partial-updates
        if (_dpuQallMiss) {
          var _dpuSRTpl = '';
          try {
            if (typeof __zw_has_template_shadow === 'function') {
              _dpuSRTpl = String(__zw_has_template_shadow() || '');
            }
          } catch (_eDpuSrTpl) { _dpuSRTpl = ''; }
          if (_dpuSRTpl === '0') {
            _state = { collected: true, list: [] };
            return _state;
          }
        }
      }
    }
    // 快速路径：无任何 <template> 元素时不存在可应用的 declarative partial
    // updates 模板，跳过全树 DFS/stamp（现代大页每 script 边界 O(n) walk 的
    // DOM 代理访问是脚本执行前的固定成本；有模板才走完整收集）。
    var templates = null;
    try {
      templates = (typeof doc.getElementsByTagName === 'function') ? doc.getElementsByTagName('template') : null;
    } catch (_eDpuTpl) {
      templates = null;
    }
    // 刀k591：appliedOnce 后 gETB 长度短路同失权——DPU 应用变异（模板摘除＋
    // marker 落位）后宿主 gETB 视图存在模板丢失窗（zz-k591 探针27 steps 铁证：
    // 第 4 次 applyAll 零 coll 标记＝walk 未启动＝length===0 短路＋shadow 检查
    // 同面 '0'；同刻 registry ready、childNodes walk 可见模板——探针18 tags）。
    // 失权后直走完整 _dpuWalk 收集（JS 树 childNodes 面可靠）。
    if (!_dpuAppliedOnce && templates && templates.length === 0) {
      // 刀k553（wptfyi-html）：light gETB 空≠无模板——shadow 树内 template[for]
      // 不入 light 收集域，问原生 shadow 包含存在性（三值）后再裁决短路。
      // https://github.com/WICG/declarative-partial-updates
      var _dpuSrTpl2 = '';
      try {
        if (typeof __zw_has_template_shadow === 'function') {
          _dpuSrTpl2 = String(__zw_has_template_shadow() || '');
        }
      } catch (_eDpuSrTpl2) { _dpuSrTpl2 = ''; }
      if (_dpuSrTpl2 !== '1') {
        _state = { collected: true, list: [] };
        return _state;
      }
    }
    var counter = 0;
    var list = [];
    _state = { collected: true, list: list };
    _dpuWalk(doc, function (nd) {
      try { nd.__zwDpuOrd = counter++; } catch (_eDpuOrd) {}
      if (nd.nodeType !== 1) return;
      var tag = '';
      try { tag = String(nd.tagName || ''); } catch (_eDpuTag) {}
      if (tag !== 'TEMPLATE') return;
      var f = null;
      try { f = nd.getAttribute('for'); } catch (_eDpuGa) { f = null; }
      // for 空串按普通模板（empty.html 判据）——不入队列。
      if (f == null || f === '') return;
      // 刀k590（wptfyi-html）：sanitize 属性不再入收集门——上游 partial-updates
      // 语料换代（sanitize-regular 现行版钉面）后 inline 模板的 sanitize 属性被
      // 无视（消毒语义仅 template src 流式面消费，runner 未实现挂账）：带属性
      // 模板照常入队应用、script 照跑。k304 时代整臂跳过所防的 streaming/嵌套
      // 升级误触源（旧 sanitize-* 静态形语料）已随上游换代整体退场。shadow
      // 补列（k553）、k552 嵌套门、scoped 臂（k329）同门同步放开。
      // https://github.com/WICG/declarative-partial-updates
      // 已消费模板不重入队（重收集去重；expando 落底层节点——fresh wrapper 可见，
      // sweep 实证）。
      var done = false;
      try { done = nd.__zwDpuConsumed === true; } catch (_eDpuDed) {}
      if (done) return;
      var conn = true;
      try { conn = nd.isConnected !== false; } catch (_eDpuCn) {}
      if (!conn) {
        // 刀k591：isConnected 面在应用变异后漂移（zz-k591 探针19：fresh
        // wrapper 对同一在树模板读 boolean false——假阴性弃收＝后续收集恒
        // 空应用死）。刀k591b 兜底升级：应用落地变异后 walk wrapper 的
        // isConnected 与 parentNode 链面**同失真**（zz-k591-mime2 铁证：
        // fragment 应用后 charset 活模板 isConnected 读 false 且链上溯不达
        // doc＝drop-conn 弃收，src-mime-type 页 ready 态应用静默死 TO 根因；
        // flag-on 探针的原生 getter 读面隐式再同步＝既往插桩疗伤机制）。
        // 兜底改问宿主 light 视图同在性：gETB('template') 现存项与本节点
        // 同一（wrapper 恒等强判）或同 for 名（弱判——同页同名共存由消费
        // 面 PI 摘除兜底：幽灵模板自身 PI 已被首轮应用消费替换，tgt 搜索
        // 落空即拒，重应用结构性不可达）；链上溯降末位（全 stale 代理仍拒）。
        try {
          var lb591 = (typeof doc.getElementsByTagName === 'function') ? doc.getElementsByTagName('template') : null;
          if (lb591 && lb591.length) {
            for (var li591 = 0; li591 < lb591.length; li591++) {
              var it591 = null;
              try { it591 = lb591[li591]; } catch (_eK591Li) { it591 = null; }
              if (!it591) continue;
              var same591 = false;
              try { same591 = (it591 === nd); } catch (_eK591Sm) { same591 = false; }
              if (!same591) {
                var if591 = null;
                try { if591 = it591.getAttribute('for'); } catch (_eK591If) { if591 = null; }
                same591 = (if591 != null && if591 === f);
              }
              if (same591) { conn = true; break; }
            }
          }
        } catch (_eK591Lb) {}
      }
      if (!conn) {
        // 链上溯末位兜底：walk 自 document 出发本就只访 document 可达节点，
        // 链可达即真连通；light 视图对 shadow 树盲，shadow 内模板 isConnected
        // 恒 true（zz-k553 探针2）不落此臂。
        var anc591 = nd;
        var g591 = 0;
        while (anc591 && g591 < 500) {
          g591++;
          if (anc591 === doc) { conn = true; break; }
          var ap591 = null;
          try { ap591 = anc591.parentNode; } catch (_eK591Anc) { ap591 = null; }
          anc591 = ap591;
        }
      }
      if (!conn) return;
      list.push(nd);
    }, 'all', null);
    // 刀k553（wptfyi-html）：shadow 树内 template[for] 直取补列——light 收集域
    //（gETB + walk 'all' 下探）对 shadow 树盲/依赖 R2928 惰性镜像触发时序
    //（zz-k553-probe5/6 半镜像两态皆漏；scoped 臂全链可达 probe7 实证）。问引擎
    // shadow root 登记面取宿主唯一选择器，页面查询域拿 host → shadowRoot →
    // querySelector('template[for]') 补列（过滤门同 walk cb：for 非空、
    // 未消费、connected——shadow 内模板 isConnected=true 探针2
    // 实证；indexOf 去重防 walk 触发面偶达双计；sanitize 门刀k590 放开）。FIXME: shadow 模板补列在
    // light 之后，light+shadow 混排页的 doc 序与 spec 解析序可能错位（语料
    // 无混排钉面）。
    // https://github.com/WICG/declarative-partial-updates
    var _dpuSrs = '';
    try {
      if (typeof __zw_shadow_root_host_sels === 'function') {
        _dpuSrs = String(__zw_shadow_root_host_sels() || '');
      }
    } catch (_eDpuSrs) { _dpuSrs = ''; }
    if (_dpuSrs) {
      var _dpuSra = _dpuSrs.split('\x1f');
      for (var _dpuSri = 0; _dpuSri < _dpuSra.length; _dpuSri++) {
        var _dpuSel = _dpuSra[_dpuSri];
        if (!_dpuSel) continue;
        var _dpuHost = null;
        try { _dpuHost = doc.querySelector(_dpuSel); } catch (_eDpuHq) { _dpuHost = null; }
        if (!_dpuHost) continue;
        var _dpuR = null;
        try { _dpuR = _dpuHost.shadowRoot; } catch (_eDpuRg) { _dpuR = null; }
        if (!_dpuR) continue;
        // 镜像触发先行（k303 收集面同款 '*' 全查——R2928 惰性构建填直读面；
        // 后续 _dpuApplyOne 的 _dpuScopeRoot/_dpuFindTarget walk 直读
        // sr.childNodes，查询面供位不回填——zz-k553-probe8 tq=1 而 walk 直读
        // 0 的分裂面）。
        try { _dpuR.querySelectorAll('*'); } catch (_eDpuMir2) {}
        var _dpuTl = null;
        try { _dpuTl = _dpuR.querySelectorAll('template[for]'); } catch (_eDpuTq) { _dpuTl = null; }
        if (!_dpuTl || !_dpuTl.length) continue;
        for (var _dpuTli = 0; _dpuTli < _dpuTl.length; _dpuTli++) {
          var _dpuTpl = _dpuTl[_dpuTli];
          var _dpuDup = false;
          for (var _dpuDli = 0; _dpuDli < list.length; _dpuDli++) {
            if (list[_dpuDli] === _dpuTpl) { _dpuDup = true; break; }
          }
          if (_dpuDup) continue;
          try { _dpuTpl.__zwDpuOrd = counter++; } catch (_eDpuOrd2) {}
          var _dpuTf = null;
          try { _dpuTf = _dpuTpl.getAttribute('for'); } catch (_eDpuTf2) { _dpuTf = null; }
          if (_dpuTf == null || _dpuTf === '') continue;
          // 刀k590：sanitize 门放开（静态臂同注——shadow 面 inline 模板属性被
          // 无视，消毒语义仅 src 流式消费）。
          var _dpuTdone = false;
          try { _dpuTdone = _dpuTpl.__zwDpuConsumed === true; } catch (_eDpuTdone2) {}
          if (_dpuTdone) continue;
          var _dpuTconn = true;
          try { _dpuTconn = _dpuTpl.isConnected !== false; } catch (_eDpuTconn2) {}
          if (!_dpuTconn) continue;
          list.push(_dpuTpl);
        }
      }
    }
    return _state;
  }

  globalThis.__zwDpuReset = function () {
    _state = null;
  };

  // ── 作用域根：模板所在 shadow-inclusive 树────────────────────────────
  // 上溯 parentNode 命中 ShadowRoot（nodeType 11）→ 该根；否则 document。
  function _dpuScopeRoot(tpl) {
    var nd = tpl;
    var guard = 0;
    while (nd && guard < 500) {
      guard++;
      if (nd.nodeType === 11) return nd; // ShadowRoot（含声明式根视图）
      var p = null;
      try { p = nd.parentNode; } catch (_eDpuPn) { p = null; }
      if (!p) break;
      nd = p;
    }
    return globalThis.document;
  }

  // ── 节点在父 childNodes 中的索引（identity 比对；未命中返 -1）─────────
  function _dpuChildIndex(parent, nd) {
    var kids = null;
    try { kids = parent.childNodes; } catch (_eDpuCi) { kids = null; }
    if (!kids || !kids.length) return -1;
    for (var i = 0; i < kids.length; i++) {
      if (kids[i] === nd) return i;
    }
    return -1;
  }

  // ── 降级 PI 等价识别：shadow 根首层内容物化走 serialize/re-parse 回环，直排
  // PI 全量降级为 comment（zz-k303-v 实证：nodeType 8 data `"?marker name=\"a\""`／
  // `"?start name=\"c\""`／`"?end"`——解析期形无尾问号；变异期形 `"?end?"` 带尾
  // 问号同族——r1）。findTarget 同通道认作目标（end 界既有双通道已在案）。
  // 真注释碰撞面（语料无同形注释）已知取舍。
  function _dpuDegradedPi(nd) {
    if (nd.nodeType !== 8) return null;
    var d = null;
    try { d = String(nd.data == null ? '' : nd.data); } catch (_eDpiDg) { return null; }
    var m = /^\?(start|marker|end)(?:\s([^\?]*))?\??$/.exec(d);
    if (!m) return null;
    return { target: m[1], data: m[2] == null ? '' : m[2] };
  }

  // ── 补靶 namespace 上下文（刀k533，template-for 外来靶面）──────────────
  // whatwg/html PR 13389 explainer「Patching into SVG and MathML」：模板内容按
  // patch target 的 namespace 解析。SVG/MathML 普通元素＝外来上下文（tag/attr
  // adjustments、CDATA、非 rawtext style 随 native 解析器）；SVG HTML
  // integration point（foreignObject/desc/title）与非外来/未知 ns 靶＝HTML
  // 上下文；MathML annotation-xml（任意 encoding）与 MathML 文本集成点
  //（mi/mo/mn/ms/mtext）禁补（模板留 DOM、marker PI 保留）。
  // https://github.com/WICG/declarative-partial-updates
  function _dpuPatchCtx(parent) {
    var ns = '';
    try { ns = String(parent.namespaceURI || ''); } catch (_eDpuPcNs) { ns = ''; }
    var tag = '';
    try { tag = String(parent.localName || '').toLowerCase(); } catch (_eDpuPcTg) {}
    if (!tag) {
      try { tag = String(parent.nodeName || '').toLowerCase(); } catch (_eDpuPcTn) {}
    }
    if (!ns || ns === 'http://www.w3.org/1999/xhtml') return { kind: 'html' };
    if (ns === 'http://www.w3.org/2000/svg') {
      if (tag === 'foreignobject' || tag === 'desc' || tag === 'title') return { kind: 'html' };
      return { kind: 'foreign', ns: ns, tag: tag };
    }
    if (ns === 'http://www.w3.org/1998/Math/MathML') {
      if (tag === 'annotation-xml' || tag === 'mi' || tag === 'mo' ||
          tag === 'mn' || tag === 'ms' || tag === 'mtext') return { kind: 'disallowed' };
      return { kind: 'foreign', ns: ns, tag: tag };
    }
    // 其他/自定义 ns 靶（语料 custom-host example.com/ns）按 PR 语义走 HTML 解析。
    return { kind: 'html' };
  }

  // ── 外来 breakout 开始标签预剥（刀k533）───────────────────────────────
  // 标准 HTML breakout 集＋font color/face/size（spec foreign content
  // 「any other start tag」表）。explainer「Foreign HTML breakout tokens」：
  // 补根场景（最近 foreign content scope marker 是非 HTML template）breakout
  // 被忽略——不闭合开放外来元素、子内容原位继续解析（语料 div/p/br/font 全形
  // 钉面）。剥开始标签后交 native 真实外来 context 解析：unmatched end 标签
  // native 层安全忽略（zz-k533-probe2 C1 定谳）故 end 一律不剥。
  // https://github.com/WICG/declarative-partial-updates
  function _dpuIsForeignBreakoutTag(tag, attrStr) {
    switch (tag) {
      case 'b': case 'big': case 'blockquote': case 'body': case 'br':
      case 'center': case 'code': case 'dd': case 'div': case 'dl':
      case 'dt': case 'em': case 'embed': case 'h1': case 'h2': case 'h3':
      case 'h4': case 'h5': case 'h6': case 'head': case 'hr': case 'i':
      case 'img': case 'li': case 'listing': case 'menu': case 'meta':
      case 'nobr': case 'ol': case 'p': case 'pre': case 'ruby':
      case 's': case 'small': case 'span': case 'strong': case 'strike':
      case 'sub': case 'sup': case 'table': case 'tt': case 'u': case 'ul':
      case 'var':
        return true;
      case 'font':
        return /(?:^|\s)(color|face|size)(?:\s*=|\s|$)/i.test(attrStr);
      default:
        return false;
    }
  }

  var _dpuForeignVoidSet = {
    area: 1, base: 1, br: 1, col: 1, embed: 1, hr: 1, img: 1, input: 1,
    link: 1, meta: 1, param: 1, source: 1, track: 1, wbr: 1
  };
  // HTML 上下文（IP 帧内）rawtext/RCDATA 集——内容不产标签 token，标签态扫描
  // 跳过至配对 end（外来层 svg style 非 rawtext，native 与本扫描一致不跳）。
  var _dpuHtmlRawtextSet = {
    script: 1, style: 1, textarea: 1, title: 1, xmp: 1, iframe: 1,
    noembed: 1, noframes: 1, plaintext: 1
  };
  // HTML integration point（外来层 HTML 规则帧）——SVG fo/desc/title；
  // MathML 文本点 mi/mo/mn/ms/mtext（rootNs=MathML 时）。test 10 形
  // `<mi><svg><p>` ——p 在 mi IP 帧内是合法 HTML 子元素，无 IP 帧会被
  // breakout 剥除（p.parentElement!==mi）。annotation-xml 按 encoding 判定
  // 不在此（ stripper 无属性通道，patch 靶在 _dpuPatchCtx 分诊）。
  // https://html.spec.whatwg.org/multipage/parsing.html#html-integration-point
  function _dpuIsForeignIpTag(tag, ns) {
    if (ns === 'http://www.w3.org/2000/svg') {
      return tag === 'foreignobject' || tag === 'desc' || tag === 'title';
    }
    if (ns === 'http://www.w3.org/1998/Math/MathML') {
      return tag === 'mi' || tag === 'mo' || tag === 'mn' ||
             tag === 'ms' || tag === 'mtext';
    }
    return false;
  }

  function _dpuStripForeignBreakouts(content, rootNs) {
    if (!content || content.indexOf('<') < 0) return content;
    var out = '';
    var pos = 0;
    var len = content.length;
    var stack = []; // { tag, ip }——IP 帧计数即 foreign-ness（ipDepth===0 外来）
    var ipDepth = 0;
    while (pos < len) {
      var lt = content.indexOf('<', pos);
      if (lt < 0) { out += content.slice(pos); break; }
      out += content.slice(pos, lt);
      pos = lt;
      var rest = content.slice(pos);
      if (rest.slice(0, 4) === '<!--') {
        var ce = content.indexOf('-->', pos + 4);
        ce = ce < 0 ? len : ce + 3;
        out += content.slice(pos, ce);
        pos = ce;
        continue;
      }
      if (rest.slice(0, 2) === '<!' || rest.slice(0, 2) === '<?') {
        // DOCTYPE/CDATA 字面/PI——原样透传（native 重解析按 context 处理）。
        var ge = content.indexOf('>', pos + 2);
        ge = ge < 0 ? len : ge + 1;
        out += content.slice(pos, ge);
        pos = ge;
        continue;
      }
      if (rest.charAt(1) === '/') {
        var ee = content.indexOf('>', pos + 2);
        if (ee < 0) { out += content.slice(pos); break; }
        var etag = content.slice(pos + 2, ee).replace(/[\s\/].*$/, '').toLowerCase();
        // 刀k533：breakout end 连剥——对应开始标签已被剥（不入栈），流出 end
        // 在外来层无匹配：native 任意-other-end-tag 回 HTML 规则重放，
        // `</p>`/`</br>` 在 button scope 无 p/br 时插幻影空 p/br（test 12
        // childNodes 脸）。开始标签被剥故外来层栈顶不可能同名；IP 帧内
        // （ipDepth>0）end 归 HTML 规则不剥。font end 无属性不属 breakout 集，
        // 维持既有同名弹栈/忽略面。
        // https://github.com/whatwg/html/pull/13389
        if (ipDepth === 0 && etag && _dpuIsForeignBreakoutTag(etag, '') &&
            !(stack.length && stack[stack.length - 1].tag === etag)) {
          pos = ee + 1;
          continue;
        }
        out += content.slice(pos, ee + 1);
        pos = ee + 1;
        // 栈回退：IP 帧内按 HTML 恢复（回退至同名）；外来层同名顶弹、余者忽略
        //（native 外来 unmatched end 忽略——probe2 C1）。
        if (ipDepth > 0) {
          var hit = -1;
          for (var bi = stack.length - 1; bi >= 0; bi--) {
            if (stack[bi].tag === etag) { hit = bi; break; }
          }
          if (hit >= 0) {
            for (var bj = stack.length - 1; bj >= hit; bj--) {
              if (stack[bj].ip) ipDepth--;
            }
            stack.length = hit;
          }
        } else if (stack.length && stack[stack.length - 1].tag === etag) {
          if (stack[stack.length - 1].ip) ipDepth--;
          stack.pop();
        }
        continue;
      }
      // 开始标签解析。
      var me = content.indexOf('>', pos + 1);
      if (me < 0) { out += content.slice(pos); break; }
      var rawTag = content.slice(pos + 1, me);
      var trimmed = rawTag.replace(/\/\s*$/, '');
      var selfClose = trimmed !== rawTag;
      var mnm = /^\s*([^\s\/>]+)/.exec(trimmed);
      var tag = mnm ? mnm[1].toLowerCase() : '';
      var attrStr = mnm ? trimmed.slice(mnm[1].length) : '';
      var inHtml = ipDepth > 0;
      if (!inHtml && tag && _dpuIsForeignBreakoutTag(tag, attrStr)) {
        // 剥：开始标签不入输出（开放外来元素不闭合，内容原位续解析）。
        pos = me + 1;
        continue;
      }
      out += content.slice(pos, me + 1);
      pos = me + 1;
      if (!tag || selfClose || _dpuForeignVoidSet[tag]) continue;
      if (inHtml && _dpuHtmlRawtextSet[tag]) {
        // HTML rawtext/RCDATA：内容原样透传至配对 end（plaintext 吞到尾）。
        if (tag === 'plaintext') { out += content.slice(pos); break; }
        var lower = content.slice(pos).toLowerCase();
        var probe = pos;
        var endAt = -1;
        while (probe < len) {
          var ci = lower.indexOf('</' + tag, probe - pos);
          if (ci < 0) break;
          var nxt = lower.charAt(ci + tag.length + 2);
          if (nxt === '' || nxt === ' ' || nxt === '\t' || nxt === '\n' || nxt === '\r' || nxt === '\f' || nxt === '/' || nxt === '>') {
            endAt = pos + ci;
            break;
          }
          probe = pos + ci + 2;
        }
        if (endAt < 0) { out += content.slice(pos); break; }
        out += content.slice(pos, endAt);
        pos = endAt;
        continue;
      }
      stack.push({ tag: tag, ip: !inHtml && _dpuIsForeignIpTag(tag, rootNs) });
      if (!inHtml && stack[stack.length - 1].ip) ipDepth++;
    }
    return out;
  }

  // ── 外来补内容通道（刀k533）───────────────────────────────────────────
  // 模板内容按补靶 namespace 经 host 真实 context 片段解析（`__zw_parse_html_
  // subtree` 深条目 JSON——tag/attr adjustments、CDATA、非 rawtext style 全随
  // native 解析器），逐条目**原生重建**（createElementNS＋attr ns setAttributeNS）。
  // 原生重建是硬约束非优化：o 矩阵实证脱体 parse 产物（mock 节点）经 PI-ref
  // insertBefore/replaceChild 静默不落（o2/o5）——DPU 游标恰是 marker PI。
  // CDATA 保真形（tokenizer 刀k533 门产 `[CDATA[...]]` 全幅注释）重建字面
  // CDATA 节，外来解析产 text（test2 svg/math 脸判据 nt=3）。
  // FIXME(k533挂账): docOverride（detached/iframe 域）外来靶无语料钉面——工厂
  // 跟随 docOverride（同 _dpuNativeNode），待 detached 外来形语料再定。
  function _dpuNativeForeignEntry(entry, budget, docOverride, ctxNs) {
    if (!entry || budget.count <= 0) return null;
    var dn = (docOverride && typeof docOverride.createElementNS === 'function')
      ? docOverride : globalThis.document;
    if (entry.k === 'T') {
      var tv = '';
      try { tv = String(entry.v == null ? '' : entry.v); } catch (_eDpuFeT) {}
      try { return dn.createTextNode(tv); } catch (_eDpuFeT2) { return null; }
    }
    if (entry.k === 'C') {
      var cv = '';
      try { cv = String(entry.v == null ? '' : entry.v); } catch (_eDpuFeCv) {}
      // bogus '?' 形态转 PI 视图（_zwMBuildDeepTreeNode 同款守卫）。
      if (cv.charAt(0) === '?') {
        var piInner = cv.slice(1, cv.length >= 1 && cv.charAt(cv.length - 1) === '?' ? -1 : undefined);
        var piSp = piInner.indexOf(' ');
        if ((piSp > 0 && /^[A-Za-z_:][-A-Za-z0-9_:.]*$/.test(piInner.slice(0, piSp)))
            || (piSp < 0 && /^[A-Za-z_:][-A-Za-z0-9_:.]*$/.test(piInner))) {
          var piT = piSp > 0 ? piInner.slice(0, piSp) : piInner;
          var piD = piSp > 0 ? piInner.slice(piSp + 1) : '';
          try { return dn.createProcessingInstruction(piT, piD); } catch (_eDpuFeP) { return null; }
        }
      }
      try { return dn.createComment(cv); } catch (_eDpuFeC) { return null; }
    }
    var tag = '';
    try { tag = String(entry.tag || ''); } catch (_eDpuFeTg) {}
    if (!tag) return null;
    // deep 条目 ns：SVG/MathML 真实 ns；HTML ns 缺省（host 深臂约定——兜底
    // XHTML 而非 ctxNs，IP 帧内 HTML 子元素（fo 内 td/div）ns 判据面）。
    var ns = '';
    try { ns = String(entry.ns || 'http://www.w3.org/1999/xhtml'); } catch (_eDpuFeNs) {}
    if (!ns) ns = String(ctxNs || 'http://www.w3.org/1999/xhtml');
    var el = null;
    try { el = dn.createElementNS(ns, tag); } catch (_eDpuFeE) { return null; }
    budget.count--;
    var ats = Array.isArray(entry.attrs) ? entry.attrs : [];
    for (var ai = 0; ai < ats.length && ai < 200; ai++) {
      var s = ats[ai];
      if (!s || !s.n) continue;
      var av = '';
      try { av = String(s.v == null ? '' : s.v); } catch (_eDpuFeAv) { continue; }
      try {
        if (s.ans != null) {
          var aln = String(s.al != null ? s.al : s.n);
          var qn = (s.ap != null) ? (String(s.ap) + ':' + aln) : aln;
          el.setAttributeNS(String(s.ans), qn, av);
        } else {
          el.setAttribute(String(s.n), av);
        }
      } catch (_eDpuFeA) {}
    }
    var kids = Array.isArray(entry.children) ? entry.children : [];
    for (var ci = 0; ci < kids.length; ci++) {
      if (budget.count <= 0) break;
      var cn = null;
      try { cn = _dpuNativeForeignEntry(kids[ci], budget, docOverride, ns); } catch (_eDpuFeR) { cn = null; }
      if (cn) {
        try { el.appendChild(cn); } catch (_eDpuFeA2) {}
      }
    }
    return el;
  }

  function _dpuBuildForeignNodes(tpl, pc, docOverride, srcText591) {
    var p5fn = globalThis.__zw_parse_html_subtree;
    if (typeof p5fn !== 'function') return null;
    var content = '';
    try {
      // 刀k591：src 面内容源覆盖（取回文本经参数传入——状态按 for-name 键
      // 登记，wrapper 附着 expando 不可跨 task 依赖，registry 注）；消毒已
      // 在响应落地臂完成。
      content = (srcText591 != null) ? String(srcText591) : String(tpl.innerHTML);
    } catch (_eDpuFf) { return null; }
    // 模板内容 CDATA 保真注释 `[CDATA[...]]` → 字面 CDATA 节（序列化回环重建）。
    content = content.replace(/<!--\[CDATA\[([\s\S]*?)\]\]-->/g, '<![CDATA[$1]]>');
    content = _dpuStripForeignBreakouts(content, pc.ns);
    var qk = '0';
    try {
      qk = (tpl.ownerDocument && tpl.ownerDocument.compatMode === 'BackCompat') ? '1' : '0';
    } catch (_eDpuFq) {}
    var entries = null;
    try {
      entries = JSON.parse(p5fn(content, 'body', String(pc.ns), '1', String(pc.tag), qk));
    } catch (_eDpuFp) { entries = null; }
    if (!Array.isArray(entries)) return null;
    var budget = { count: 20000 };
    var outNodes = [];
    for (var i = 0; i < entries.length; i++) {
      var nn = null;
      try { nn = _dpuNativeForeignEntry(entries[i], budget, docOverride, pc.ns); } catch (_eDpuFeN) { nn = null; }
      if (nn) outNodes.push(nn);
    }
    return outNodes;
  }

  // ── 区域/点位目标解析（scoped DFS 单次遍历，target-first 位置制）─────────
  // 返回 {kind:'region', pi, parent, idx, endIdx} | {kind:'point', pi, parent, idx}
  // | null。idx = PI 在 parent.childNodes 中的即时索引（遍毕同 tick 内无其他变异
  // 时对 swap 1:1 保持）；region 另记 endIdx = start 后首个 end 界（活 end PI 或
  // 已降级 `?end…?` comment），无则 -1（区域延至父尾）。target-first + 同名首中：
  // 先于模板的首个同名 marker 为 pending（同树序首个——multiple-cases「only
  // replaces first one」期望）；模板先至者后续 marker 一律无视。
  function _dpuFindTarget(scopeRoot, tpl, name) {
    var pending = null;
    var tplSeen = false;
    var hit = null;
    _dpuWalk(scopeRoot, function (nd) {
      if (hit) return false;
      if (nd === tpl) {
        if (pending) { hit = pending; return false; }
        tplSeen = true;
        return;
      }
      if (tplSeen) return;
      // 活 PI（nodeType 7 target start/marker）或降级 comment 等价（shadow 根
      // 首层回环形——上注）双通道。
      var t = '';
      var piData = null;
      if (nd.nodeType === 7) {
        try { t = String(nd.target || ''); } catch (_eDpuTg) { t = ''; }
        if (t !== 'start' && t !== 'marker') return;
        piData = nd.data;
      } else {
        var dg = _dpuDegradedPi(nd);
        if (!dg) return;
        t = dg.target;
        if (t !== 'start' && t !== 'marker') return;
        piData = dg.data;
      }
      var nm = _dpuPiName(piData);
      if (nm !== name) return;
      var parent = null;
      try { parent = nd.parentNode; } catch (_eDpuPa) { parent = null; }
      if (!parent) return;
      if (pending) return; // 同名首中——后续同名 marker 不覆写
      var idx = _dpuChildIndex(parent, nd);
      if (idx < 0) return;
      if (t === 'marker') {
        pending = { kind: 'point', pi: nd, parent: parent, idx: idx };
        return;
      }
      // region：start 后首个 end 界（活 end PI 或降级 `?end`/`?end?` comment——
      // 解析期/变异期双 regime，r1 与 zz-k303-v 实证；区域同父）。endRef＝end
      // 节点本体（k327 流式游标随其现位重解析——分段间 script 可搬移 end）。
      var kids = null;
      try { kids = parent.childNodes; } catch (_eDpuRk) { kids = null; }
      var endIdx = -1;
      var endRef = null;
      if (kids && kids.length) {
        // 刀k511：region end 界定栈式化（template-for multiple-cases 四族 72 脸
        // 语义刀）——end 一律关栈顶不看名（语料 Interleaved(a)/(b) 同 placeholder
        // 约束对：`<?end name="a">` 不关同名 region-a 而关栈顶 region）；start 形
        // PI 任何名含空名（bare `<?start>`）压栈。单层场景 depth 首减零 end＝旧
        // 「线性首扫」逐点重合（现绿形零回归：Interleaved(b)/Nested-inner/
        // Simple/tail 族）；行为变化域＝嵌套/交错红域本体。marker 形 point 无
        // region 不压栈。unclosed＝扫尽无 depth-0 end（endIdx=-1，下游延伸臂
        // 不变）。
        // https://github.com/WICG/declarative-partial-updates
        var _k511depth = 1; // start 自身占一层
        for (var i = idx + 1; i < kids.length; i++) {
          var kn = kids[i];
          var knT = '';
          if (kn.nodeType === 7) {
            try { knT = String(kn.target || ''); } catch (_eDpuKt) { knT = ''; }
          } else {
            var knDg = _dpuDegradedPi(kn);
            if (knDg) knT = knDg.target;
          }
          if (knT === 'start') { _k511depth++; continue; }
          if (knT === 'end') {
            _k511depth--;
            if (_k511depth === 0) { endIdx = i; endRef = kn; break; }
          }
        }
      }
      pending = { kind: 'region', pi: nd, parent: parent, idx: idx, endIdx: endIdx, endRef: endRef };
    }, 'scope', scopeRoot);
    // 刀k533：跨树 scope——tpl 不在本 scope 树（k121 close 双树形：写入流
    // 模板在新 doc、DOM API 写入体目标在旧 doc）时 walk 遇不到 tpl＝pending
    // 永不提升。tpl 缺席视为位于全树之后（任何首中 marker 皆可补）；同树
    // tplSeen 面零变化（marker 在 tpl 之后不补的 doc 序约束保持）。
    // https://github.com/WICG/declarative-partial-updates
    if (!hit && pending && !tplSeen) hit = pending;
    return hit;
  }

  // ── 补内容 script 收集与显式执行（文档序）────────────────────────────
  // 搬移前置章（__zwFragNoExec）挡自动臂；落位后 indirect eval（part15 原语
  // 同制——(0, eval).call(globalThis, …) 全局域直译）；执行事实入 R387 run-once
  // 表防后续移动重触发。src 外链与 module 型不在本刀（FIXME 挂账，part15 同口径）。
  function _dpuCollectScripts(roots) {
    var out = [];
    for (var r = 0; r < roots.length; r++) {
      _dpuWalk(roots[r], function (nd) {
        if (nd.nodeType !== 1) return;
        var tag = '';
        try { tag = String(nd.tagName || ''); } catch (_eDpuSt) {}
        if (tag === 'SCRIPT') out.push(nd);
      }, 'none', null);
    }
    return out;
  }

  function _dpuIsClassicInline(sc) {
    var src = null, ty = '';
    try { src = sc.getAttribute('src'); } catch (_eDpuAs) { src = null; }
    try { ty = String(sc.getAttribute('type') || '').toLowerCase(); } catch (_eDpuAt) { ty = ''; }
    if (src) return false;
    if (ty === '') return true;
    // classic 集合（part03 _zwScriptTypeClassify 的常用子集——补丁语料仅空 type）。
    return ty === 'text/javascript' || ty === 'application/javascript' ||
      ty === 'application/x-javascript' || ty === 'module' ? ty !== 'module' : false;
  }

  function _dpuRunScripts(scripts) {
    for (var i = 0; i < scripts.length; i++) {
      var sc = scripts[i];
      if (!_dpuIsClassicInline(sc)) continue;
      var code = '';
      try { code = String(sc.textContent || ''); } catch (_eDpuTx) { code = ''; }
      if (!code) continue;
      try {
        (0, eval).call(globalThis, code);
      } catch (_eDpuEv) {
        if (typeof globalThis._zwReportListenerError === 'function') {
          try { globalThis._zwReportListenerError(_eDpuEv, null); } catch (_eDpuRp) {}
        }
      }
      // run-once 记账（R387 表——handle 形；无 handle 者章门已在身，移挂免再执）。
      try {
        var h = null;
        try { h = sc.__zwHandle; } catch (_eDpuHd) { h = null; }
        if (h != null) {
          if (!globalThis._zwRanScripts) globalThis._zwRanScripts = {};
          globalThis._zwRanScripts[h] = true;
        }
      } catch (_eDpuRo) {}
    }
  }

  // ── 补内容 style 补扫：body 域 swap/摘除序列重建子树后 style sheet 注册
  // 被丢（zz-k303-u 探针：patch 后 style 在树、text 完整而 computed 恒 0 色；
  // appendChild/insertBefore 直插面无此症——t-probe 实证）。textContent 自写
  // 回触发引擎 style-scan 补采纳（u-probe nudge 臂 rgb(101,0,101) 实证；
  // re-append 臂无效）。补内容落位毕对 inserted 集逐 style 补扫。
  // FIXME(k303挂账): body 域 sheet 注册面尚有残余缺口——单行 rgb/rgba 部分形
  // （y-v2 arm1/2、y-v3 c1/c2）自写回后仍不采纳而多声明/4 参形采纳（u-page、
  // y-v3 c3/c4、in-head 面全过），注册序敏感、内容语法不构成干净分界，JS 侧
  // 已尽（x/y/z 探针矩阵见 evidence/2026-12-13-k303-dpu.md），根因在引擎 body
  // 域 sheet 注册面，需 Rust 侧追踪，另开勘形。
  function _dpuNudgeStyles(roots) {
    for (var i = 0; i < roots.length; i++) {
      _dpuWalk(roots[i], function (nd) {
        if (nd.nodeType !== 1) return;
        var tag = '';
        try { tag = String(nd.tagName || ''); } catch (_eDpuNg) {}
        if (tag !== 'STYLE') return;
        try { nd.textContent = nd.textContent; } catch (_eDpuNt) {}
      }, 'none', null);
    }
  }

  // ── 单模板应用────────────────────────────────────────────────────────
  // 返 true = 已消费（入 consumed，遍毕统一自摘）；false = 无匹配（模板留 DOM、
  // 留队列）。遍内只用直接子表变异（swap 1:1 / removeChild / insertBefore）——
  // body 级变异会重建子树丢兄弟 PI（n7 实证），故补内容解析走脱体 tmp（n6：
  // 转植可落、id 可达），模板自摘由调用方遍毕执行。
  // ── 节点摘除（现父存在才摘——游标 PI 可能被段间 script 搬移/移除）──────
  function _dpuDetachNode(nd) {
    var p = null;
    try { p = nd.parentNode; } catch (_eDpuDn) { p = null; }
    if (!p) return;
    try { p.removeChild(nd); } catch (_eDpuDn2) {}
  }

  // ── 区域初清（k327 流式：start 后至 end 界/父尾的既有子摘除，start/end 本
  // 体不动——流式期 start 是脚本搬移对象、end 是游标；findTarget 同 tick 直后
  // 调用，idx/endIdx 无漂移）────────────────────────────────────────────
  // 刀k534：逐节点移除循环按 spec 语义——先快照 removedNodes（findTarget 后
  // 一次收齐），随后逐节点「parent 非空才移除」（移除可派 pagehide，处理器可
  // 变异 DOM；不查父身份，仍有父即移除）；每个被移除子树内的活 iframe 逐个派
  // pagehide。
  // https://html.spec.whatwg.org/multipage/scripting.html#prepare-content-patching
  function _dpuClearRegion(tgt) {
    var kids = null;
    try { kids = tgt.parent.childNodes; } catch (_eDpuCr) { kids = null; }
    if (!kids || !kids.length) return;
    var killTo = tgt.endIdx >= 0 ? tgt.endIdx : kids.length;
    var doomed = [];
    for (var j = tgt.idx + 1; j < killTo && j < kids.length; j++) doomed.push(kids[j]);
    for (var r = 0; r < doomed.length; r++) {
      var _dp534 = null;
      try { _dp534 = doomed[r].parentNode; } catch (_eDpuCrP) { _dp534 = null; }
      if (!_dp534) continue;
      try {
        if (typeof globalThis.__zwFireIframePagehideForNode === 'function') {
          globalThis.__zwFireIframePagehideForNode(doomed[r]);
        }
      } catch (_eDpuCrPh) {}
      try { _dp534.removeChild(doomed[r]); } catch (_eDpuCr2) {}
    }
  }

  // ── 刀k549 流式 prepare（write face 流式模板接入——prepare content patching
  // 的移除半段；内容插入/PI 摘除由调用方承载）────────────────────────────
  // scopeRoot 内 findTarget（复用 k511 栈式 end 界定；tpl 为解析产物虚元素，
  // 恒不在活树 → k533 跨树补面首中 marker 即补）。point 形零移除零 counter
  //（spec start is end 提前返回真）；region 形先双文档 counter 置位
  //（scopeDocument＝region 父 node document——跨文档移动后 scope 跟随移入文
  // 档；parserDocument 不同再抬）再 _dpuClearRegion（pagehide 先派后摘），
  // finally 逆序递减。miss / region 无 endRef 返 null（模板按普通模板处理）。
  // https://html.spec.whatwg.org/multipage/scripting.html#prepare-content-patching
  globalThis.__zwDpuK549Prepare = function (scopeRoot, tpl, name, parserDoc) {
    // 刀k549 门序对齐 apply face（part15c:955 臂同源）——隔离臂
    // zz-k549-arm 复现 P2F 定谳：helper 直调 _dpuFindTarget 绕过两道门致
    // MathML annotation-xml 禁补面与 customized built-in is 门失守
    //（template-for-namespace/-customized-builtin 2F）。
    // ① k533 is 门：有效 is= 定制内建（registry 有 ctor）不 patch。
    var _k549Is = null;
    try { _k549Is = tpl.getAttribute('is'); } catch (_eK549IsG) { _k549Is = null; }
    if (_k549Is && typeof globalThis.__zwCeResolveRegistryOf === 'function') {
      var _k549IsReg = null;
      try { _k549IsReg = globalThis.__zwCeResolveRegistryOf(tpl); } catch (_eK549IsR) { _k549IsReg = null; }
      var _k549IsCtor = null;
      try { _k549IsCtor = _k549IsReg ? _k549IsReg.get(_k549Is) : null; } catch (_eK549IsC) { _k549IsCtor = null; }
      if (typeof _k549IsCtor === 'function') return null;
    }
    var tgt = null;
    try { tgt = _dpuFindTarget(scopeRoot, tpl, name); } catch (_eK549Ft) { tgt = null; }
    if (!tgt) return null;
    // ② k533 补靶 namespace 分诊：disallowed（MathML annotation-xml/文本集成
    // 点）禁补；foreign（SVG/MathML 普通元素）须 namespace 化解析通道——本面
    // 内容路由为 HTML 解析产物，直插毁 ns 断言 → prepare miss 留给 close 面
    // legacy 通道（模板+content 入树，k121 重建后 bulk 走 _dpuBuildForeignNodes）。
    var _k549Pc = null;
    try { _k549Pc = _dpuPatchCtx(tgt.parent); } catch (_eK549PcE) { _k549Pc = null; }
    if (_k549Pc && (_k549Pc.kind === 'disallowed' || _k549Pc.kind === 'foreign')) return null;
    if (tgt.kind === 'point') return tgt;
    if (tgt.kind !== 'region' || !tgt.endRef) return null;
    var scopeDoc = null;
    try { scopeDoc = tgt.parent && tgt.parent.ownerDocument; } catch (_eK549Od) { scopeDoc = null; }
    var bump549 = function (d) {
      if (!d) return;
      try { d._zwThrowOnDynK118 = (Number(d._zwThrowOnDynK118) || 0) + 1; } catch (_eK549Bi) {}
    };
    var drop549 = function (d) {
      if (!d) return;
      try { d._zwThrowOnDynK118 = (Number(d._zwThrowOnDynK118) || 0) - 1; } catch (_eK549Bd) {}
    };
    var _k549Diff = false;
    try { _k549Diff = !!(parserDoc && scopeDoc && parserDoc !== scopeDoc); } catch (_eK549Df) { _k549Diff = false; }
    bump549(scopeDoc);
    if (_k549Diff) bump549(parserDoc);
    try {
      _dpuClearRegion(tgt);
    } finally {
      if (_k549Diff) drop549(parserDoc);
      drop549(scopeDoc);
    }
    return tgt;
  };

  // ── 外来节点 → 原生节点重建（o/p 矩阵：原生节点全通道落位不伤 PI）────
  // text/comment → createTextNode/createComment；元素 → createElement shell +
  // attributes 逐项 setAttribute（p2 实证集合可迭代）+ 子树递归重建（p5 深树
  // 可全量走原生）。预算守卫防病态深广（非信任边界——补内容来自本页模板）。
  function _dpuNativeNode(nd, budget, docOverride) {
    // k329：scoped 面节点工厂跟随目标树文档（docOverride）——detached mock 树
    // 内落主文档 createElement 产物＝序列化面空（outerHTML ''→_queryTreeByCompound
    // abort 落 JSON 往返 ghost，zz-k329 t12 定谳）；mock 世界用 mock 工厂产品。
    var dn = (docOverride && typeof docOverride.createElement === 'function')
      ? docOverride : globalThis.document;
    var t = 0;
    try { t = nd.nodeType; } catch (_eDpuNn) { return null; }
    if (t === 3) {
      var d = '';
      try { d = String(nd.data); } catch (_eDpuNd) { d = ''; }
      try { return dn.createTextNode(d); } catch (_eDpuNt) { return null; }
    }
    if (t === 8) {
      var cd = '';
      try { cd = String(nd.data); } catch (_eDpuNc) { cd = ''; }
      try { return dn.createComment(cd); } catch (_eDpuNm) { return null; }
    }
    if (t === 7) {
      // k327：PI 移植臂——补内容经脱体 div innerHTML 解析产**活 PI**（nodeType 7，
      // target 小写无问号、data 原样——zz-k327 p5 探针实证；注释形源串亦同产活 PI，
      // p3 实证），旧 `t !== 1` 假设丢弃之＝gradual-append 链移植 start/marker 全
      // 丢、后继模板永不命中（p1 'A' 恒值实证）。原生重建走 createProcessing-
      // Instruction（原生节点全通道落位不伤 PI——k303 k1/n6/p3/p4 矩阵口径延及
      // PI 直插探针 d2 落位实证）；非法 target 抛错按无移植降级（丢该节点）。
      var piT = '', piD = '';
      try { piT = String(nd.target == null ? '' : nd.target); } catch (_eDpuPt) { return null; }
      try { piD = nd.data == null ? '' : String(nd.data); } catch (_eDpuPd) { piD = ''; }
      try { return dn.createProcessingInstruction(piT, piD); }
      catch (_eDpuPi) { return null; }
    }
    if (t !== 1) return null;
    if (budget.count <= 0) return null;
    var tag = '';
    try { tag = String(nd.tagName || ''); } catch (_eDpuNg) { tag = ''; }
    if (!tag) return null;
    // HTML 序列化面：createElement 用小写名（引擎 innerHTML 序列化按创建名原样
    // 回显——probe-a `Some<SPAN>` 形）；SVG/MathML 外来内容不在本刀（FIXME 挂账）。
    tag = tag.toLowerCase();
    var el = null;
    try { el = dn.createElement(tag); } catch (_eDpuNe) { return null; }
    budget.count--;
    try {
      var at = nd.attributes;
      if (at && at.length) {
        for (var i = 0; i < at.length && i < 200; i++) {
          var an = '', av = '';
          try { an = String(at[i].name); av = String(at[i].value); } catch (_eDpuNa) { continue; }
          try { el.setAttribute(an, av); } catch (_eDpuNs) {}
        }
      }
    } catch (_eDpuAa) {}
    // 刀k552（wptfyi-html）：template 重建槽路由——parsed 模板源内容驻 content
    // 槽（light childNodes 恒空，zz-k552-tpl-probe 实证 contentKids=1/lightKids=0）
    // ＝源侧读光子级恒空、嵌套模板补内容零丢失面；重建壳 el.appendChild 落光子级
    //（rebContentKids=0/rebInnerHTML='' 实证），落位改 content 槽 appendChild
    //（getter 读面同槽——zz-k552-tpl-probe afterTransplant 实证）。
    // 非模板路径（源读光子级、落位 appendChild）零变化。
    // https://github.com/WICG/declarative-partial-updates
    var kids = null;
    try { kids = nd.childNodes; } catch (_eDpuNk) { kids = null; }
    var slotT552 = null, srcK552 = kids;
    if (tag === 'template') {
      try { slotT552 = el.content || null; } catch (_eDpuSl) { slotT552 = null; }
      var ckT552 = null;
      try { ckT552 = nd.content ? nd.content.childNodes : null; } catch (_eDpuCk) { ckT552 = null; }
      if (ckT552 && ckT552.length) srcK552 = ckT552;
    }
    if (srcK552 && srcK552.length) {
      for (var j = 0; j < srcK552.length; j++) {
        if (budget.count <= 0) break;
        var cn = null;
        try { cn = _dpuNativeNode(srcK552[j], budget, docOverride); } catch (_eDpuNr) { cn = null; }
        if (cn) {
          try { (slotT552 || el).appendChild(cn); } catch (_eDpuNc2) {}
        }
      }
    }
    return el;
  }

  // ── 刀k591（wptfyi-html）：template src 消费基建（fetch 单发整体交付近似）──
  // 现行面＝declarative-partial-updates template src 流式（上游 18 页中 15 页
  // 消费该面；k590 语料换代后账面 11TO+2F 的存活红域）。消费链＝收集臂命中
  // template[for][src] → fetch（funnel 异步落位）→ MIME 门（只收 text/fragment、
  // 参数忽略——src-mime-type 钉面 text/html、text/plain 拒）→ sanitize 策略
  //（缺省/bare/非法值 → default safe 串级净化（script 剥除＋事件属性剥除＋
  // data-* 保留——sanitize-default 钉面）；'unsafe' ASCII ci 放行原串，chunk
  // script 即席执行走既有 k327 分段机械——sanitize-unsafe 钉面 'UnSaFe'）→
  // 状态按 for-name 键模块级登记（wrapper 翻转免疫——_dpuSrcByKey 注）供给
  // _dpuApplyOne 内容源覆盖（HTML tmp-div 与 foreign namespace 化双通道）＋
  // __zwDpuApplyAll 重触发；src-cancel 的移除弃消费语义由收集臂结构性保持
  //（模板已摘＝不收集＝不应用）。
  // 近似（挂账）：上游为逐块流式（chunk1→delay→chunk2 逐块落位）；本臂整体
  // 交付后 k327 分段保块间相对序，分块墙钟时序断言（src-streaming stash
  // 协作）与真逐块落位面不在本刀。delay 参数折叠不 sleep（trickle 臂同款）。
  // https://github.com/WICG/declarative-partial-updates
  // src 面默认 safe＝语料钉面策略（sanitize-default/src-mime-type）：script
  // 元素剥除＋事件处理器属性（on*）剥除，其余属性（id/data-*/class…）保留。
  // 与 Sanitizer API 默认配置异形——其属性允许清单剥 id（zz-k591 探针8 铁证：
  // `<span id="p-rel-safe">` 净化串坍缩 `<span>RELSAFE</span>`，语料 #id
  // await 悬挂成 TO）——两钉面互斥，本面按语料期望直实现不走该管道。
  // fail-closed：解析/过滤链任何异常返回空串（不回放未净化的网络内容）。
  function _dpuSrcSafeFilter(nd) {
    var kids = null;
    try { kids = nd.childNodes; } catch (_eK591Kc) { kids = null; }
    if (!kids || !kids.length) return;
    for (var i = kids.length - 1; i >= 0; i--) {
      var c = kids[i];
      var t = 0;
      try { t = Number(c.nodeType) || 0; } catch (_eK591Nt) { t = 0; }
      if (t !== 1) continue;
      var tag = '';
      try { tag = String(c.tagName || '').toUpperCase(); } catch (_eK591Tg) { tag = ''; }
      if (tag === 'SCRIPT') {
        try { nd.removeChild(c); } catch (_eK591Rm) {}
        continue;
      }
      var am = null;
      try { am = c.attributes; } catch (_eK591Am) { am = null; }
      if (am) {
        var doomed = [];
        for (var a = 0; a < am.length; a++) {
          var an = '';
          try { an = String(am[a].name || '').toLowerCase(); } catch (_eK591An) { an = ''; }
          if (an.indexOf('on') === 0) doomed.push(an);
        }
        for (var d2 = 0; d2 < doomed.length; d2++) {
          try { c.removeAttribute(doomed[d2]); } catch (_eK591Ra) {}
        }
      }
      _dpuSrcSafeFilter(c);
    }
  }
  // 刀k594：嵌套 src 模板继承登记——扫净内容里 template[src] 按 for-name
  // 预登记外层有效落位策略（passthrough 外层＝嵌套同权 raw；滤过外层＝
  // 嵌套继承 {san,ssafe}＋exec 权）。走查用 _dpuWalk（mock 解析树安全——
  // querySelectorAll 对 mock 子树盲，diag t100 script 未剥铁证）。幂等。
  function _k594RegisterNested(outerEnt, fragRoot, passThrough) {
    try {
      if (!fragRoot) return;
      _dpuWalk(fragRoot, function (nd) {
        if (!nd || nd.nodeType !== 1) return;
        var tag = '';
        try { tag = String(nd.tagName || ''); } catch (_eK594Tg) { return; }
        if (tag !== 'TEMPLATE') return;
        var hasSrc = null;
        try { hasSrc = nd.getAttribute('src'); } catch (_eK594Gs) { hasSrc = null; }
        if (hasSrc == null || hasSrc === '') return;
        var nm = '';
        try { nm = String(nd.getAttribute('for') || ''); } catch (_eK594N) { nm = ''; }
        if (nm === '') return;
        _dpuInhPol[nm] = {
          pass: passThrough === true,
          san: (outerEnt && outerEnt.san != null) ? outerEnt.san : null,
          ssafe: !(outerEnt && outerEnt.ssafe === false),
          exec: !(outerEnt && outerEnt.exec === false)
        };
      }, 'none', null);
    } catch (_eK594RN) {}
  }
  function _dpuSrcSanitizeFor(ent, text, nameKey) {
    var txt = String(text);
    // 刀k593：流上下文落位矩阵——attr unsafe 分叉：流外（k591 在案）与流内
    // 无封闭 sanitizer（unsafe#2「nothing is stripped」——script 元素保留、
    // 执行由 k327 exec 门封）＝passthrough；流内有封闭 sanitizer＝被覆盖
    //（nested#1「inherits the safe sanitizer」——attr unsafe 失效，按配置滤）。
    // 其余流内形按封闭 sanitizer 配置滤＋belt；无配置＝belt（nested#2
    // removeUnsafe 默认形）。
    var _k593AttrU = !!(ent && ent.pol != null && String(ent.pol).toLowerCase() === 'unsafe');
    // 刀k594：迟到登记补读——外层净化串的 tmp parse 经 html-setter DPU 即席
    // 臂触发嵌套模板 kick（diag 铁证事件序 probe:inner 先于 reg），其 ent 盖
    // 章时登记表尚空；登记恒先于内层自身 fetch task（任务序），净化时点对
    // 空策略 ent 补查继承面（仅 mode===''-kick 形——stream/inherit 在案不扰）。
    if (nameKey != null && ent && !ent.spolMode) {
      var _k594Late = null;
      try { _k594Late = _dpuInhPol[nameKey] || null; } catch (_eK594Lg) { _k594Late = null; }
      if (_k594Late != null) {
        ent.spolMode = 'inherit';
        ent.inhPass = _k594Late.pass === true;
        ent.san = (_k594Late.san != null) ? _k594Late.san : null;
        ent.ssafe = _k594Late.ssafe !== false;
        ent.exec = _k594Late.exec !== false;
      }
    }
    var _k593Mode = (ent && ent.spolMode) || '';
    var _k593San = (ent && ent.san != null) ? ent.san : null;
    if (_k593AttrU) {
      var _k593Ptd = !_k593Mode ||
        (_k593Mode === 'stream' && !_k593San) ||
        (_k593Mode === 'inherit' && ent.inhPass === true);
      if (_k593Ptd) {
        // 刀k594：passthrough 外层的嵌套登记——scratch 只读解析（不回放）。
        try {
          var _k594Ds = globalThis.document;
          if (_k594Ds && typeof _k594Ds.createElement === 'function') {
            var _k594Scr = _k594Ds.createElement('div');
            _k594Scr.innerHTML = txt;
            _k594RegisterNested(ent, _k594Scr, true);
          }
        } catch (_eK594Sc) {}
        return txt;
      }
    }
    try {
      var d = globalThis.document;
      if (!d || typeof d.createElement !== 'function') return '';
      var tmp = d.createElement('div');
      tmp.innerHTML = txt;
      // 刀k593：封闭 sanitizer 配置滤（sanOpVerdict 判读——remove 摘除、
      // unwrap 提子；keep 臂属性就地滤）。顶层快照遍历有界（子级不递归判——
      // 语料 chunk 面全为顶层元素形）。
      if ((_k593Mode === 'stream' || _k593Mode === 'inherit') && _k593San != null && globalThis.__zwSanBridge
          && typeof globalThis.__zwSanBridge.sanOpVerdict === 'function') {
        var _k593Kids = [];
        try {
          var _k593Ck = tmp.childNodes;
          for (var _k593I = 0; _k593I < _k593Ck.length; _k593I++) {
            if (_k593Ck[_k593I]) _k593Kids.push(_k593Ck[_k593I]);
          }
        } catch (_eK593Ck) { _k593Kids = []; }
        for (var _k593J = 0; _k593J < _k593Kids.length; _k593J++) {
          var _k593Nd = _k593Kids[_k593J];
          var _k593Vd = 'keep';
          try {
            _k593Vd = String(globalThis.__zwSanBridge.sanOpVerdict(_k593Nd, _k593San, ent.ssafe !== false));
          } catch (_eK593Vd) { _k593Vd = 'keep'; }
          if (_k593Vd === 'remove') {
            try { if (_k593Nd.parentNode === tmp) tmp.removeChild(_k593Nd); } catch (_eK593Rm) {}
          } else if (_k593Vd === 'unwrap') {
            try {
              var _k593Gk = [];
              var _k593Cc = _k593Nd.childNodes;
              for (var _k593Q = 0; _k593Q < _k593Cc.length; _k593Q++) {
                if (_k593Cc[_k593Q]) _k593Gk.push(_k593Cc[_k593Q]);
              }
              for (var _k593W = 0; _k593W < _k593Gk.length; _k593W++) {
                try { tmp.insertBefore(_k593Gk[_k593W], _k593Nd); } catch (_eK593In) {}
              }
              try { if (_k593Nd.parentNode === tmp) tmp.removeChild(_k593Nd); } catch (_eK593Rm2) {}
            } catch (_eK593Uw) {}
          }
        }
      }
      _dpuSrcSafeFilter(tmp);
      // 刀k594：滤过外层的嵌套登记——净内容即落位面（滤除的嵌套模板不登记）。
      _k594RegisterNested(ent, tmp, false);
      return String(tmp.innerHTML);
    } catch (_eK591Sf) { return ''; }
  }
  function _dpuSrcFetchStart(key591, ent591, url) {
    var F = globalThis.fetch;
    var fail591 = function () {
      try { ent591.state = 'failed'; } catch (_eK591F) {}
    };
    if (typeof F !== 'function') { fail591(); return; }
    var pr = null;
    try { pr = F.call(globalThis, url); } catch (_eK591C) { pr = null; }
    if (!pr || typeof pr.then !== 'function') { fail591(); return; }
    pr.then(function (resp) {
      var ct = '';
      try {
        ct = String((resp && resp.headers && typeof resp.headers.get === 'function'
          && resp.headers.get('content-type')) || '');
      } catch (_eK591H) { ct = ''; }
      if (ct.split(';')[0].toLowerCase() !== 'text/fragment') { fail591(); return; }
      if (!resp || typeof resp.text !== 'function') { fail591(); return; }
      return resp.text();
    }).then(function (text) {
      if (text == null) return;
      // 刀k591b：响应消费整体推迟到 task（setTimeout 0）——双根因同修：
      // ①消毒桥 parse 会话门——mid-parse 微任务排水点 fragmentAddedUnsafe
      //   返回空集致净化串坍缩 ''（空内容 apply 消费＋自摘＝zz-k591 探针3
      //   模板被摘零落位铁证）；task 落点恒在文档 parse 完成后，桥会话空闲。
      // ②parser-blocking 钉面序——chunk script 落位执行须晚于主文档内联
      //   script（探针2「mainScriptRan undefined」＝微任务臂先于主 script
      //   执行的时序反证；task 臂主 script 先跑）。
      // 连通性不在 task 门（摘除面）：收集臂自 document 走查本就只收在树
      // 模板——src-cancel 的移除弃消费语义结构性保持（模板已摘＝不收集＝
      // 不应用）；连通面跨 task 判读不可靠（探针19 fresh wrapper conn 漂移），
      // 勿在此复检。
      setTimeout(function () {
        var clean = _dpuSrcSanitizeFor(ent591, String(text), key591);
        try { ent591.text = clean; ent591.state = 'ready'; } catch (_eK591W2) { fail591(); return; }
        if (typeof globalThis.__zwDpuApplyAll === 'function') {
          try { globalThis.__zwDpuApplyAll(); } catch (_eK591Re) {}
        }
      }, 0);
    }).catch(function () { fail591(); });
  }

  // 刀k593：外层流策略探测——part15-positional 流创建时容器钉
  // __zwPosStreamPolMap（{safe,rs,san}；close/abort 不删——消费落地晚于
  // close），本臂沿祖先链有界上溯（64 跳）。rs 流（caller runScripts 显式
  // 真）不覆盖 attr 语义（调用侧 rs!==true 门自筛——sanitize-unsafe#3 在案
  // 绿）。
  function _dpuStreamPolProbe(tpl) {
    try {
      var _k593Map = globalThis.__zwPosStreamPolMap;
      if (!_k593Map || typeof _k593Map.get !== 'function') return null;
      var _k593Cur = null;
      try { _k593Cur = tpl.parentNode || null; } catch (_eK593P) { _k593Cur = null; }
      for (var _k593H = 0; _k593Cur != null && _k593H < 64; _k593H++) {
        var _k593Hit = null;
        try { _k593Hit = _k593Map.get(_k593Cur) || null; } catch (_eK593G) { _k593Hit = null; }
        if (_k593Hit != null) return _k593Hit;
        var _k593Nx = null;
        try { _k593Nx = _k593Cur.parentNode || null; } catch (_eK593P2) { _k593Nx = null; }
        _k593Cur = _k593Nx;
      }
    } catch (_eK593T) {}
    return null;
  }

  function _dpuApplyOne(tpl, consumed, scopeOverride, docOverride) {
    var name = null;
    try { name = tpl.getAttribute('for'); } catch (_eDpuGf) { name = null; }
    if (name == null || name === '') return false;
    // 刀k533：customized built-in（已注册 is 值）禁补——模板留 DOM、marker PI
    // 保留（explainer「Patching」防混淆四禁之一；未注册 is 值照常补）。
    // https://github.com/WICG/declarative-partial-updates
    var _k533Is = '';
    try { _k533Is = String(tpl.getAttribute('is') || ''); } catch (_eK533Is) {}
    if (_k533Is && typeof globalThis.__zwCeResolveRegistryOf === 'function') {
      var _k533IsReg = null;
      try { _k533IsReg = globalThis.__zwCeResolveRegistryOf(tpl); } catch (_eK533IsR) {}
      var _k533IsCtor = null;
      try { _k533IsCtor = _k533IsReg ? _k533IsReg.get(_k533Is) : null; } catch (_eK533IsC) {}
      if (typeof _k533IsCtor === 'function') return false;
    }
    // 刀k591：template src 消费臂——src 在场时内容改走取回面（未取回/失败
    // 留队列，state 门防重 kick；取回文本落 _dpuSrcByKey 供下方双通道覆盖）。
    // 状态按 for-name 键登记（registry 注——wrapper 翻转丢 expando 铁证）；
    // sanitize 属性 kick 时快照入条目（跨 task 属性读面不可靠）。
    var _k591Src = '';
    try { _k591Src = String(tpl.getAttribute('src') || ''); } catch (_eK591G) { _k591Src = ''; }
    var _k591Txt = null;
    if (_k591Src !== '') {
      var _k591Ent = null;
      try { _k591Ent = _dpuSrcByKey[name] || null; } catch (_eK591Sa) { _k591Ent = null; }
      if (_k591Ent == null) {
        var _k591Pol = '';
        try { _k591Pol = String(tpl.getAttribute('sanitize') || ''); } catch (_eK591Sp) { _k591Pol = ''; }
        _k591Ent = { state: 'fetching', text: null, pol: _k591Pol };
        // 刀k594：继承优先——外层消费面净化落位前已按净内容登记 nested 模板
        // 有效策略（_dpuInhPol）；先于 stream probe 命中（nested#3「safe outer
        // template src 内 attr unsafe 仍净化」——stream probe 容器 safe=false
        // 会给出 passthrough 弱策略，继承面收紧）。
        var _k594Inh = null;
        try { _k594Inh = _dpuInhPol[name] || null; } catch (_eK594Ih) { _k594Inh = null; }
        if (_k594Inh != null) {
          _k591Ent.spolMode = 'inherit';
          _k591Ent.inhPass = _k594Inh.pass === true;
          _k591Ent.san = (_k594Inh.san != null) ? _k594Inh.san : null;
          _k591Ent.ssafe = _k594Inh.ssafe !== false;
          _k591Ent.exec = _k594Inh.exec !== false;
        } else {
          // 刀k593：外层流上下文覆盖（rs 流不钉不覆盖）——safe/no-rs 流内模板
          // sanitize 属性失效（nested#1 判据），落位按 {san,safe} 配置滤
          // （sanOpVerdict），script 执行权收归流（exec=false——k327 两处
          // _dpuRunScripts 门消费；unsafe#2「keeps but does not run」判据）。
          var _k593Sp = _dpuStreamPolProbe(tpl);
          if (_k593Sp != null && _k593Sp.rs !== true) {
            _k591Ent.spolMode = 'stream';
            _k591Ent.san = (_k593Sp.san != null) ? _k593Sp.san : null;
            _k591Ent.ssafe = _k593Sp.safe !== false;
            _k591Ent.exec = false;
          }
        }
        try { _dpuSrcByKey[name] = _k591Ent; } catch (_eK591Sb) {}
        try { _dpuSrcFetchStart(name, _k591Ent, _k591Src); } catch (_eK591Sc) {}
      }
      try { _k591Txt = (_k591Ent.text != null) ? String(_k591Ent.text) : null; } catch (_eK591Sd) { _k591Txt = null; }
      if (_k591Txt == null) return false;
    }
    // 刀k593：script 执行权门——流上下文消费（exec=false）不即席执行（k327
    // 两处 _dpuRunScripts 消费；unsafe#2 判据）；流外/inline 臂缺省 true 不受扰。
    var _k593Exec = !(_k591Ent && _k591Ent.exec === false);
    // k329：scoped 面（__zwDpuApplyScoped）显式传域——fragment/detached 树
    // 上溯 parentNode 恒 null（_dpuScopeRoot 回落 globalThis.document 会把
    // light-DOM 同名 marker 拉入搜索域＝innerHTML-ambiguous 语料钉面破形）。
    var scope = scopeOverride || _dpuScopeRoot(tpl);
    var tgt = _dpuFindTarget(scope, tpl, name);
    if (!tgt) return false;
    // 刀k533：补靶 namespace 上下文分诊——MathML annotation-xml/文本集成点
    // 禁补（模板留 DOM、PI 保留——test5/15 判据）；SVG/MathML 普通元素走外来
    // 内容通道（namespace 化解析）；SVG IP/HTML/未知 ns 维持 HTML 通道。
    var pc = _dpuPatchCtx(tgt.parent);
    if (pc.kind === 'disallowed') return false;
    // 刀k592：src 面非 HTML 靶拒消费——fragment include 取回流只落 HTML 命名
    // 空间靶（WPT src-non-html-target：svg/math 靶 marker PI 与原文保留、模板
    // 留 DOM、不落补元素；上游 12-01 dcbbc29d05 立门、12-11 f9972ee0b8 只回撤
    // inline 面——inline namespace 化通道为在案行为不受此门，k533 判据保持）。
    // https://github.com/WICG/declarative-partial-updates
    var _k592SrcForeign = (_k591Src !== '' && pc.kind === 'foreign');
    if (_k592SrcForeign) return false;
    // 补内容搬运：解析期模板 content 子为 parsed-subtree 代理，insertBefore/
    // cloneNode 转植不落（k303 探针 A/B 实证）；content 视图亦无 innerHTML getter
    //（探针 E）。通道 = 脱体 tmp div `innerHTML` 解析缓冲（只作 parse 空间——
    // 挂体触发子树重建丢兄弟 PI，n7）+ 逐节点**原生重建**（o 矩阵：外来 text
    // 落位毁 PI、外来节点 replaceChild/PI-ref 不落、外来 meta 进 head 不落——
    // 原生节点全通道落位不伤 PI，k1/n6/p3/p4 实证；PI 活节点移植臂 k327）。
    // 刀k533：外来靶改走 namespace 化通道（_dpuBuildForeignNodes——mock 节点
    // 直插，k336 先例；HTML 通道不变）。
    var moving = [];
    if (pc.kind === 'foreign') {
      var fk = null;
      try { fk = _dpuBuildForeignNodes(tpl, pc, docOverride, _k591Txt); } catch (_eDpuFb) { fk = null; }
      if (fk) moving = fk;
    } else {
      var tmp = null;
      try {
        tmp = (docOverride && typeof docOverride.createElement === 'function')
          ? docOverride.createElement('div') : globalThis.document.createElement('div');
        // 刀k591：src 面内容源覆盖（取回文本优先——消毒在响应落地臂完成）。
        tmp.innerHTML = (_k591Txt != null) ? _k591Txt : tpl.innerHTML;
      } catch (_eDpuTp) { tmp = null; }
      if (tmp) {
        var tk = null;
        try { tk = tmp.childNodes; } catch (_eDpuTk) { tk = null; }
        if (tk && tk.length) {
          var budget = { count: 20000 };
          for (var i = 0; i < tk.length; i++) {
            var nn = null;
            try { nn = _dpuNativeNode(tk[i], budget, docOverride); } catch (_eDpuNn2) { nn = null; }
            if (nn) moving.push(nn);
          }
        }
      }
    }
    // 搬移前章：挡 childList 汇流钩子 maybeStartDynamic 自动臂（防双执）。
    var scripts = _dpuCollectScripts(moving);
    for (var s = 0; s < scripts.length; s++) {
      try { scripts[s].__zwFragNoExec = true; } catch (_eDpuFs) {}
    }
    // k329b：点目标＋零 script＋内容尾同名 marker PI——复用原游标 PI（内容
    // PI 不插入、finalize 不摘原 PI）。终态树形与「插内容 PI＋摘原 PI」恒等
    //（同名同位），但免除重建 PI 的 insertBefore＋removeChild 双变异——b8
    // 时间线实证：第二轮起该双变异致容器内先前插入 span 计算样式整体转 ''
    //（裸流/静态 PI 单轮对照 b6/b7 全正常＝主文档样式注册面 PI 换位特有）。
    // 含 script 内容不适用（段间即席执行可搬移原游标——move-marker 语义面
    // 保持既有行为零扰动）。
    var reuseCursor = false;
    if (tgt.kind === 'point' && scripts.length === 0 && moving.length > 1) {
      var lastMv = moving[moving.length - 1];
      if (lastMv.nodeType === 7) {
        var ltMv = '';
        var lnMv;
        try { ltMv = String(lastMv.target || ''); } catch (_eK329Lg) { ltMv = ''; }
        try { lnMv = _dpuPiName(lastMv.data); } catch (_eK329Ln) { lnMv = undefined; }
        if (ltMv === 'marker' && lnMv === name) {
          moving.length = moving.length - 1;
          reuseCursor = true;
        }
      }
    }
    // k327 流式分段：顶层 script 节点为界切段（段=内容节点组｜单 script）。
    // 段序执行＝内容段落位→script 段即席执行（move-start/move-marker/move-end
    // expected 全序实证语义；script 落位在身——script-eval/script-replace 终态
    // 断言 script 元素在区域）。零 script 模板退化为连续内容段（终态同 bulk）。
    var segs = [];
    var segNodes = [];
    for (var v = 0; v < moving.length; v++) {
      var mv = moving[v];
      var mvTag = '';
      try { if (mv.nodeType === 1) mvTag = String(mv.tagName || ''); } catch (_eDpuMv) {}
      if (mvTag === 'SCRIPT') {
        if (segNodes.length) { segs.push({ nodes: segNodes }); segNodes = []; }
        segs.push({ script: mv });
      } else {
        segNodes.push(mv);
      }
    }
    if (segNodes.length) segs.push({ nodes: segNodes });
    // buffer 面（declarative fragment 缓冲语义——原子终插，script 落位毕全体才
    // 执行）：收单帧，段界失效（buffer-targeted 语料「target2 should be present
    // during script execution」判据；k327 分段臂曾破坏该面 P2F 实证）。script 元
    // 素并入内容帧落位后统一执行（同 bulk 形）。
    var buffered = false;
    try { buffered = tpl.getAttribute('buffer') != null; } catch (_eDpuBuf) {}
    if (buffered) {
      var flat = [];
      for (var fb = 0; fb < segs.length; fb++) {
        if (segs[fb].nodes) flat = flat.concat(segs[fb].nodes);
        else flat.push(segs[fb].script);
      }
      segs = [{ nodes: flat }];
    }
    // 游标：point=marker PI；region=end PI（无 end→尾插面）。段间 script 可搬移
    // 游标 PI——每段落位前重读 parentNode：仍在原父＝随其现位插（move-marker
    // seg4 d 随 #b.before 后位、move-end seg6 F 随 end 复挂位实证）；脱原父/断链
    // ＝回落原父尾插（move-marker seg5 E / seg7 G、move-start seg5 e 实证）。
    var origParent = tgt.parent;
    var cursorRef = tgt.kind === 'point' ? tgt.pi : (tgt.endRef || null);
    if (tgt.kind === 'region') {
      // 刀k534：移除循环在 throw-on-dynamic-markup-insertion counter 置位窗内
      // 跑——scope 的 node document 抬升（fragment 案 parserDocument 是惰性
      // fragment parser 文档，本实现无对应可达对象不抬）。pagehide 处理器内
      // document.open/write/close 即抛 InvalidStateError（part03/part06 各面
      // k118 门消费同名字段）。
      // https://html.spec.whatwg.org/multipage/scripting.html#prepare-content-patching
      // https://html.spec.whatwg.org/multipage/dynamic-markup-insertion.html#throw-on-dynamic-markup-insertion-counter
      var _sd534 = null;
      try { _sd534 = (scope && scope.nodeType === 9) ? scope : ((scope && scope.ownerDocument) || null); } catch (_e534sd) { _sd534 = null; }
      if (!_sd534 && typeof globalThis.document !== 'undefined') _sd534 = globalThis.document;
      if (_sd534) {
        _sd534._zwThrowOnDynK118 = (Number(_sd534._zwThrowOnDynK118) || 0) + 1;
        try { _dpuClearRegion(tgt); } finally {
          _sd534._zwThrowOnDynK118 = (Number(_sd534._zwThrowOnDynK118) || 0) - 1;
        }
      } else {
        _dpuClearRegion(tgt);
      }
    }
    for (var seg = 0; seg < segs.length; seg++) {
      var sg = segs[seg];
      if (sg.script) {
        // script 段：落位（游标位）→ 即席执行（章门已在身，自动臂必 bail；
        // k593 exec 门——流上下文消费落位不执行）。
        _dpuCursorInsert(origParent, cursorRef, [sg.script]);
        if (_k593Exec) _dpuRunScripts([sg.script]);
      } else {
        _dpuCursorInsert(origParent, cursorRef, sg.nodes);
        // 段内嵌套 script（元素子树内，顶层 script 已切段）随段执行。
        var segScripts = _dpuCollectScripts(sg.nodes);
        if (segScripts.length && _k593Exec) _dpuRunScripts(segScripts);
      }
    }
    // 刀k552（wptfyi-html）：嵌套 template[for] 插入后即席递归——spec parser
    // 逢 `<template for>` start tag 即席 prepare，嵌套形（补内容内 template[for]
    // 随补内容落树）在本臂落位后须即席处理（nested-patch 语料三法共断言面：
    // 内层 marker 随补内容落区、内层模板落树零处理＝PI 残留根因）。收集域＝
    // moving 落位产物（_dpuNativeNode 重建树），scope＝本臂 scope（共享 target
    // 形——内层 marker 在 scope 子树内可及）。收集门与 __zwDpuApplyScoped 同形
    //（for 非空、未消费——sanitize 门刀k590 放开）；registered is 值禁补由 _dpuApplyOne
    // k533 自带。深度由树界（内层补内容再含模板＝递归自行展开）。
    // https://github.com/WICG/declarative-partial-updates
    (function _k552NestedApply(roots) {
      var _k552List = [];
      function _k552Collect(root) {
        var tg0 = '';
        try { tg0 = String(root.tagName || '').toUpperCase(); } catch (_e552tg0) { tg0 = ''; }
        if (tg0 === 'TEMPLATE') {
          var fv0 = null, dn0 = false;
          try { fv0 = root.getAttribute('for'); } catch (_e552gf0) { fv0 = null; }
          try { dn0 = root.__zwDpuConsumed === true; } catch (_e552dc0) {}
          // 刀k590：sanitize 门放开（静态臂同注——嵌套 inline 模板属性被无视）。
          if (fv0 != null && fv0 !== '' && !dn0) {
            _k552List.push(root);
            return;
          }
        }
        var kids = null;
        try { kids = root.childNodes; } catch (_e552kc) { kids = null; }
        if (!kids || !kids.length) return;
        for (var kc = 0; kc < kids.length; kc++) {
          var nd = kids[kc];
          if (!nd || nd.nodeType !== 1) continue;
          _k552Collect(nd);
        }
      }
      for (var _k552r = 0; _k552r < roots.length; _k552r++) _k552Collect(roots[_k552r]);
      for (var _k552i = 0; _k552i < _k552List.length; _k552i++) {
        // 重建壳内容转植：_dpuNativeNode 重建的 template 子驻 light childNodes
        //（mock 模板 appendChild 无 contents 路由），_dpuApplyOne 补内容源
        // `tmp.innerHTML = tpl.innerHTML` 读 contents 槽恒空＝零内容补、marker
        // 仍摘（nested-patch got "beforeafter" 形）。contents 槽可写时把 light
        // 子移入（appendChild 移动语义），getter 读面即恢复。
        var _k552Tpl = _k552List[_k552i];
        try {
          var _k552Lk = _k552Tpl.childNodes;
          var _k552Empty = false;
          try { _k552Empty = String(_k552Tpl.innerHTML || '') === ''; } catch (_e552ih) { _k552Empty = false; }
          if (_k552Lk && _k552Lk.length && _k552Empty && _k552Tpl.content
              && typeof _k552Tpl.content.appendChild === 'function') {
            var _k552Guard = 0;
            while (_k552Lk.length && _k552Guard++ < 1000) {
              _k552Tpl.content.appendChild(_k552Lk[0]);
            }
          }
        } catch (_e552tr) {}
        try { _dpuApplyOne(_k552Tpl, null, scope, docOverride); } catch (_e552ap) {}
      }
    })(moving);
    // finalize（全段落位毕）：摘 PI——region 摘 start+end（end 可能被脚本搬走，
    // 现父存在才摘）；point 摘 marker（k329b 复用臂保原 PI 作续轮游标——树形
    // 恒等见上注）。终态与 bulk 形同构（区域内容在 start 位、PI 不残留）。
    if (!reuseCursor) _dpuDetachNode(tgt.pi);
    if (tgt.kind === 'region' && tgt.endRef) _dpuDetachNode(tgt.endRef);
    // 补内容 style 补扫（body 域 swap 序列重建丢 sheet 注册——见本函数上注）。
    _dpuNudgeStyles(moving);
    // 消费标记：自摘走遍毕 fresh-walk（collect 期 wrapper 在遍内 body 变异后
    // 可能成 stale 代理——held-proxy removeChild 静默失财，probe-c 计数 3 实证）。
    try { tpl.__zwDpuConsumed = true; } catch (_eDpuCs) {}
    // 刀k591：真实应用过（模板摘除＋marker 落位）即失权收集 fast 短路
    //（旗标注——原生快照 template 存在性自此不可信；本函数为 static/scoped/
    // k533 全臂共用应用原语，一处置位全覆盖）。
    _dpuAppliedOnce = true;
    return true;
  }

  // ── k327 游标插入：ref 仍挂原父→随其现位插；否则原父尾插───────────────
  function _dpuCursorInsert(parent, ref, nodes) {
    var useRef = false;
    if (ref) {
      var rp = null;
      try { rp = ref.parentNode; } catch (_eDpuCi2) { rp = null; }
      useRef = rp === parent;
    }
    for (var i = 0; i < nodes.length; i++) {
      try {
        if (useRef) parent.insertBefore(nodes[i], ref);
        else parent.appendChild(nodes[i]);
      } catch (_eDpuCi3) {}
    }
  }

  // ── 遍毕已消费模板清扫：fresh walk 收集（wrapper 新鲜、identity 可达）────
  function _dpuSweepConsumed() {
    var doc = globalThis.document;
    if (!doc) return;
    var doomed = [];
    _dpuWalk(doc, function (nd) {
      if (nd.nodeType !== 1) return;
      var tag = '';
      try { tag = String(nd.tagName || ''); } catch (_eDpuSw) {}
      if (tag !== 'TEMPLATE') return;
      var c = false;
      try { c = nd.__zwDpuConsumed === true; } catch (_eDpuSc) { c = false; }
      if (c) doomed.push(nd);
    }, 'all', null);
    for (var i = 0; i < doomed.length; i++) {
      try {
        var dt = doomed[i];
        if (typeof dt.remove === 'function') dt.remove();
        else { var dp = dt.parentNode; if (dp) dp.removeChild(dt); }
      } catch (_eDpuSr) {}
    }
  }

  // ── 应用遍共享体：队列序逐个应用，已消费模板遍毕统一自摘────────────────
  // 自摘集中到遍尾（body 级变异推迟）——遍中零 body 变异保同父/异父未决 PI 存活。
  function _dpuRunPass(st, list) {
    _dpuInApply = true;
    try {
      var remain = [];
      for (var i = 0; i < list.length; i++) {
        var applied = false;
        try { applied = _dpuApplyOne(list[i], null); } catch (_eDpuAp) {
          applied = false;
        }
        if (!applied) remain.push(list[i]); // 无匹配留队列（marker 后至面容错）
      }
      st.list = remain;
    } finally {
      _dpuInApply = false;
    }
    // 遍毕统一自摘（此时已无未决 PI 依赖——残留无名 PI 降级不影响 textContent
    // 断言面：PI 不进 textContent，降级残留仅 innerHTML 序列化形差异，挂账）。
    _dpuSweepConsumed();
  }

  // ── 投递界钩子：树序先于 scriptEl 的未决模板逐个应用───────────────────
  // scriptEl 无 ord（动态产物）→ 放行零应用（解析模板已由前序脚本投递界覆盖）。
  globalThis.__zwDpuApplyBefore = function (scriptEl) {
    if (_dpuInApply || !scriptEl) return;
    var st = _dpuEnsureCollected();
    if (!st || !st.list.length) return;
    var sOrd = -1;
    try { sOrd = scriptEl.__zwDpuOrd; } catch (_eDpuSo) { sOrd = -1; }
    if (sOrd < 0) return;
    var due = [];
    for (var i = 0; i < st.list.length; i++) {
      var o = -1;
      try { o = st.list[i].__zwDpuOrd; } catch (_eDpuQo) { o = -1; }
      if (o >= 0 && o < sOrd) due.push(st.list[i]);
    }
    if (!due.length) return;
    _dpuRunPass(st, due);
  };

  // ── 交付毕全量应用（part03 flush 钩子）───────────────────────────────
  globalThis.__zwDpuApplyAll = function () {
    if (_dpuInApply) return;
    var st = _dpuEnsureCollected();
    if (!st || !st.list.length) return;
    _dpuRunPass(st, st.list);
  };

  // ── k329 scoped 应用面：非主文档解析流的 template[for] 即席应用──────
  // 域 = 调用方给定子树根（innerHTML fragment 伪根 / detached doc 写流树根 /
  // stream 方法落位容器）：收集、目标搜索、清扫全限本根。与静态臂（
  // __zwDpuApplyBefore/All——globalThis.document 收集）解耦——fragment 内
  // light-DOM 同名 marker 不可及（innerHTML-ambiguous 钉面）；consumed 去重章
  // 与静态臂共享（跨面防双应用）；_dpuInApply 重入卫门同臂。应用体 _dpuApplyOne
  // 原样复用（native 重建插入通道；对解析树 mock 父的混合子读面 = R83
  // childNodes 融合常态）。spec: https://github.com/WICG/declarative-partial-updates
  // 刀k533：第三参 scopeOverride——目标搜索域与收集域解耦（k121 close 重建
  // 双树形：写入流模板在新 doc、DOM API 写入体目标在旧 doc——收集 root＝
  // 新 doc body、scope＝旧 doc body）。缺省回落 root（既有两参调用零变化）。
  // https://github.com/WICG/declarative-partial-updates
  globalThis.__zwDpuApplyScoped = function (root, docOverride, scopeOverride) {
    if (_dpuInApply || !root) return;
    var list = [];
    _dpuWalk(root, function (nd) {
      if (nd.nodeType !== 1) return;
      var tag = '';
      try { tag = String(nd.tagName || ''); } catch (_eK329Ct) { return; }
      if (tag !== 'TEMPLATE') return;
      var f = null;
      try { f = nd.getAttribute('for'); } catch (_eK329Cf) { f = null; }
      if (f == null || f === '') return;
      // 刀k590：sanitize 门放开（静态臂同注——scoped 面 inline 模板属性被无视）。
      var done = false;
      try { done = nd.__zwDpuConsumed === true; } catch (_eK329Cd) {}
      if (done) return;
      list.push(nd);
    }, 'none', null);
    if (!list.length) return;
    _dpuInApply = true;
    try {
      for (var i = 0; i < list.length; i++) {
        try { _dpuApplyOne(list[i], null, scopeOverride || root, docOverride); } catch (_eK329Ap) {}
      }
    } finally {
      _dpuInApply = false;
    }
    // scoped 清扫：消费模板自摘限本根（parentNode 在 → removeChild；顶层
    // fragment 子 parentNode 恒 null → 根 childNodes splice——innerHTML/写流
    // 面模板即顶层解析产物常态）。
    var doomed = [];
    _dpuWalk(root, function (nd) {
      if (nd.nodeType !== 1) return;
      var tag = '';
      try { tag = String(nd.tagName || ''); } catch (_eK329St) { return; }
      if (tag !== 'TEMPLATE') return;
      var c = false;
      try { c = nd.__zwDpuConsumed === true; } catch (_eK329Sc) {}
      if (c) doomed.push(nd);
    }, 'none', null);
    for (var j = 0; j < doomed.length; j++) {
      var dt = doomed[j];
      // k506：fragment 域清扫三通道互备——parse 视图父子链可能不一致（dt.parentNode
      // 回报容器但其子表不含 dt，removeChild 抛 NotFoundError「not a child of this
      // node」，zz-k506 trace 探针实证：innerHTML/template 两通道 mark=true 后
      // sweep removeChild 必抛）——异常曾吞掉 splice/dt.remove() 后备（同一 try），
      // 模板滞留解析树被整体插入＝消费模板残留在输出（multiple-cases 家族
      // innerHTML/template 两通道主根因）。逐分支独立 try＋成功即止：
      // ①父 removeChild；②root 子表恒等 splice（fragment 解析树顶层面常态）；
      // ③dt.remove()。
      var dp = null;
      try { dp = dt.parentNode; } catch (_eK329Sp) { dp = null; }
      var _k506rm = false;
      if (dp && typeof dp.removeChild === 'function') {
        try { dp.removeChild(dt); _k506rm = true; } catch (_eK506rc) {}
      }
      if (!_k506rm) {
        try {
          var _k506arr = root.childNodes;
          if (_k506arr && typeof _k506arr.indexOf === 'function') {
            var _k506ix = _k506arr.indexOf(dt);
            if (_k506ix >= 0) { _k506arr.splice(_k506ix, 1); _k506rm = true; }
          }
        } catch (_eK506sp) {}
      }
      if (!_k506rm && typeof dt.remove === 'function') {
        try { dt.remove(); } catch (_eK506rm2) {}
      }
    }
  };

  // ── 刀k548：片段顶层合成 fragment 父应用（part13 string-face 面 T7 形）────
  // scope=合成 fragment 父（childNodes 即传入数组＋splice 实方法），顶层面
  // marker PI 的插入/摘除直接落数组——朴素伪根（无实方法）插入静默失败
  //（_dpuCursorInsert 走 parent 方法，probe part13 分域实证）。临时重挂顶层
  // 集合 parentNode→合成父、遍毕按 identity 对账恢复（DPU 新插 payload 不在
  // 原集＝保合成父）——part05 _zwSetHtmlUnsafeImpl 的 _k547Fr 同机械抽用形。
  // spec: https://github.com/WICG/declarative-partial-updates
  globalThis.__zwDpuApplySyntheticKids = function (added) {
    if (!added || !added.length
        || typeof globalThis.__zwDpuApplyScoped !== 'function') return;
    var fr = { nodeType: 11, childNodes: added };
    fr.insertBefore = function (n, ref) {
      var ix = added.indexOf(ref);
      if (ix < 0) ix = added.length;
      added.splice(ix, 0, n);
      try { n.parentNode = fr; } catch (_eK548Ib) {}
      return n;
    };
    fr.appendChild = function (n) {
      added.push(n);
      try { n.parentNode = fr; } catch (_eK548Ab) {}
      return n;
    };
    fr.removeChild = function (n) {
      var ix = added.indexOf(n);
      if (ix >= 0) added.splice(ix, 1);
      try { n.parentNode = null; } catch (_eK548Rc) {}
      return n;
    };
    var _k548OrN = [];
    var _k548OrP = [];
    for (var _k548i = 0; _k548i < added.length; _k548i++) {
      var _k548nd = added[_k548i];
      _k548OrN.push(_k548nd);
      var _k548op = null;
      try { _k548op = _k548nd.parentNode || null; } catch (_eK548op2) { _k548op = null; }
      _k548OrP.push(_k548op);
      try { _k548nd.parentNode = fr; } catch (_eK548hg) {}
    }
    try {
      globalThis.__zwDpuApplyScoped(fr);
    } catch (_eK548Ap) {}
    for (var _k548j = 0; _k548j < added.length; _k548j++) {
      var _k548nd2 = added[_k548j];
      var _k548oi = _k548OrN.indexOf(_k548nd2);
      if (_k548oi >= 0) {
        try { _k548nd2.parentNode = _k548OrP[_k548oi]; } catch (_eK548rs) {}
      }
    }
  };
})();
